//! The protocol loop: messages in and out, open documents, projects.

use crate::cache::{Cache, Deps, MISSING, hash_of, hash_text};
use crate::text::{Encoding, normal, offset, path_of_uri, position, uri_of_path};
use overrust_compiler::{
    Analysis, FileLoader, Options, PackageInfo, PackageSource, analyze, compile, overpy,
};
use overrust_json::{Json, obj};
use overrust_syntax::diag::Severity;
use overrust_syntax::{Diagnostic, Diagnostics, FileId, SourceMap, Span};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

/// Elements by `(file, 1-based line)` (see `srcmap::line_costs`).
pub struct Costs {
    pub optimised: BTreeMap<(String, u32), u32>,
    pub plain: BTreeMap<(String, u32), u32>,
}

/// Largest message accepted (bytes).
const MAX_MESSAGE: usize = 64 << 20;
/// Longest header line kept (bytes); the rest of a longer one is dropped.
const MAX_HEADER: usize = 4096;

pub struct Doc {
    pub uri: String,
    pub text: String,
    /// The version the client gave the text, sent back with its diagnostics
    /// so that the client can tell a late answer from a current one.
    pub version: Option<i64>,
}

pub struct Server<W: Write> {
    pub(crate) out: W,
    /// Open documents by name: the normal path for `file:` URIs, the URI
    /// itself otherwise.
    pub docs: HashMap<String, Doc>,
    pub enc: Encoding,
    /// Files each project last published diagnostics for, by root.
    pub(crate) published: HashMap<String, Vec<String>>,
    pub(crate) shutdown: bool,
    /// Element costs by root file, cached like the projects.
    pub(crate) costs: RefCell<Cache<Costs>>,
    /// The root file of each file asked about: finding it reads the folder,
    /// so it is remembered until a notification says a folder may differ
    /// (`didChangeWatchedFiles`, a save, a file opened or closed, or a
    /// `mod` declaration edited).
    pub(crate) roots: RefCell<HashMap<String, String>>,
    /// Finds a program's packages; without it, programs have none.
    pub(crate) packages: Option<PackageSource>,
    pub(crate) config: Config,
    /// Analysed programs, by root file (see [`crate::cache`]).
    pub(crate) projects: RefCell<Cache<Project>>,
    /// Compiled programs with their diagnostics, by root file.
    pub(crate) compiled: RefCell<Cache<Compiled>>,
    /// Programs whose diagnostics wait for a quiet moment: root file, the
    /// document to publish for, and when the compile is due.
    pub(crate) pending: BTreeMap<String, (String, Instant)>,
    /// Open documents (by name) whose published diagnostics include syntax
    /// errors, so that fixing them is published at once (see
    /// [`Server::publish_syntax`]).
    pub(crate) syntax_dirty: HashSet<String>,
    /// The diagnostics of each open document's last full check that found
    /// no syntax error in it: what to show again when its syntax is fixed,
    /// until the next full check.
    pub(crate) last_clean: HashMap<String, Vec<Json>>,
    /// When each program last had a document opened or changed, by root
    /// file: an edit after a pause is checked at once (see
    /// `Server::leads`).
    pub(crate) last_edit: HashMap<String, Instant>,
    /// How long each program's last immediate check took: a program whose
    /// check is as slow as the debounce is not checked at once again.
    pub(crate) lead_cost: HashMap<String, Duration>,
    /// Diagnostics published so far (a count, to tell whether a step
    /// published anything).
    pub(crate) sent: u64,
    /// Whether each open document's text had syntax errors when it was
    /// parsed, with `changes` at that time: the check that follows need not
    /// parse the text again to tell.
    pub(crate) syntax_known: HashMap<String, (u64, bool)>,
    /// The size (bytes) of each program's source at its last compile, by
    /// root file: what a compile costs depends on all of it.
    pub(crate) sizes: RefCell<HashMap<String, usize>>,
    /// Whole-document requests waiting for a quiet moment.
    pub(crate) deferred: Vec<Deferred>,
    /// Counts the changes that make an answer stale (open, change, close).
    pub(crate) changes: u64,
    /// `changes` at each program's last change, by root file.
    pub(crate) touched: HashMap<String, u64>,
    /// `changes` at the last change that may have touched any program.
    pub(crate) touched_all: u64,
    /// The workspace's folders, for the symbols of files not open.
    pub folders: Vec<PathBuf>,
}

/// With `OVERRUST_LSP_TRACE` set, says on standard error how long a piece of
/// work took (`overrust-lsp: KIND MS ms`), for the latency example, which
/// adds them up as the server's CPU time.
pub(crate) fn trace(what: &str, since: Instant) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("OVERRUST_LSP_TRACE").is_some()) {
        eprintln!(
            "overrust-lsp: {what} {:.2} ms",
            since.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// A function the server calls before it does a piece of work.
pub type Hook = Box<dyn Fn(&str)>;

/// How the server paces itself, and a way for tests to break it.
pub struct Config {
    /// How long after a document's last change its program is compiled
    /// again for diagnostics. Compiling at every keystroke of a fast typist
    /// only makes the answers that matter wait.
    pub debounce: Duration,
    /// How long a whole-document request (semantic tokens, hints, folding)
    /// waits for the client to be quiet: a request made stale by a later
    /// change is then dropped instead of computed.
    pub idle: Duration,
    /// Called with a request's method (or `publishDiagnostics`) before the
    /// server does the work. A test makes it panic to see the server live.
    pub hook: Option<Hook>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            debounce: Duration::from_millis(120),
            idle: Duration::from_millis(30),
            hook: None,
        }
    }
}

/// A request waiting to be served when the client is quiet.
pub(crate) struct Deferred {
    pub(crate) msg: Json,
    /// The program it asks about, and `changes` when it came.
    pub(crate) root: String,
    pub(crate) seen: u64,
    pub(crate) at: Instant,
}

/// Requests about the whole document, which a client repeats after every
/// edit: they wait for a quiet moment, and an edit in the meantime makes
/// them stale.
pub(crate) const DEFERRED: &[&str] = &[
    "textDocument/semanticTokens/full",
    "textDocument/inlayHint",
    "textDocument/codeLens",
    "textDocument/foldingRange",
    "textDocument/documentSymbol",
];

/// A request cancelled by the client (`$/cancelRequest`).
pub(crate) const REQUEST_CANCELLED: i32 = -32800;
/// An answer that the document's change made useless.
pub(crate) const CONTENT_MODIFIED: i32 = -32801;

/// A program compiled as the editor shows it: every diagnostic, heuristic
/// findings included.
pub struct Compiled {
    pub sm: SourceMap,
    pub list: Vec<Diagnostic>,
}

/// A program as the compiler sees it: its files and their analysis.
pub struct Project {
    pub sm: SourceMap,
    pub root: FileId,
    pub analysis: Analysis,
}

impl Project {
    /// The file of `name` in this project.
    pub fn file(&self, name: &str) -> Option<FileId> {
        self.sm
            .files()
            .find(|(_, f)| f.name == name)
            .map(|(id, _)| id)
    }
}

/// Reads files from open documents first, then from disk, and lists the
/// program's packages.
struct Overlay<'a> {
    docs: &'a HashMap<String, Doc>,
    packages: Vec<PackageInfo>,
    root_deps: Vec<String>,
}

impl FileLoader for Overlay<'_> {
    fn load(&self, path: &Path) -> io::Result<String> {
        let key = normal(path).to_string_lossy().into_owned();
        match self.docs.get(&key) {
            Some(d) => Ok(d.text.clone()),
            None => std::fs::read_to_string(path),
        }
    }
    fn packages(&self) -> Vec<PackageInfo> {
        self.packages.clone()
    }
    fn root_deps(&self) -> Vec<String> {
        self.root_deps.clone()
    }
}

/// Notes each file the compiler reads, with the hash of what it got: what a
/// cached result depends on.
struct Recorder<'a> {
    inner: &'a Overlay<'a>,
    seen: RefCell<Vec<(String, u64)>>,
}

impl<'a> Recorder<'a> {
    fn new(inner: &'a Overlay<'a>) -> Recorder<'a> {
        Recorder {
            inner,
            seen: RefCell::new(Vec::new()),
        }
    }
}

impl FileLoader for Recorder<'_> {
    fn load(&self, path: &Path) -> io::Result<String> {
        let r = self.inner.load(path);
        let state = r.as_ref().map_or(MISSING, |t| hash_text(t));
        let key = normal(path).to_string_lossy().into_owned();
        self.seen.borrow_mut().push((key, state));
        r
    }
    fn packages(&self) -> Vec<PackageInfo> {
        self.inner.packages()
    }
    fn root_deps(&self) -> Vec<String> {
        self.inner.root_deps()
    }
}

/// What identifies a program's packages in a cached result.
fn sig_of(overlay: &Overlay<'_>, unresolved: &Option<String>) -> u64 {
    hash_of(&format!(
        "{:?}{:?}{unresolved:?}",
        overlay.packages, overlay.root_deps
    ))
}

/// Whether `d` says there is no such package, as a `use` or a path of any
/// package does while the packages are not ready.
fn is_missing_package(d: &Diagnostic) -> bool {
    d.code == "E0510" && d.help.iter().any(|h| h.contains("overrust add"))
}

/// Whether a document is OverPy source (`.opy`).
pub fn is_overpy(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("opy"))
}

/// Name of a document: see [`Server::docs`].
pub fn name_of_uri(uri: &str) -> String {
    path_of_uri(uri).map_or_else(|| uri.to_string(), |p| p.to_string_lossy().into_owned())
}

/// The module a line declares: `mod <name>;` (spacing free, `pub` allowed).
pub fn mod_decl(line: &str) -> Option<&str> {
    let l = line.trim_start();
    let l = l
        .strip_prefix("pub")
        .filter(|r| r.starts_with(char::is_whitespace))
        .unwrap_or(l);
    let rest = l.trim_start().strip_prefix("mod")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let end = rest
        .find(|c: char| !(c == '_' || c.is_alphanumeric()))
        .unwrap_or(rest.len());
    (end > 0 && rest[end..].trim_start().starts_with(';')).then_some(&rest[..end])
}

/// Whether a line declares `mod <stem>;`.
pub fn declares_mod(line: &str, stem: &str) -> bool {
    mod_decl(line) == Some(stem)
}

/// The modules a text declares.
fn mod_names(text: &str) -> Vec<&str> {
    // Most texts have no line to look at: one search says so.
    if !text.contains("mod") {
        return Vec::new();
    }
    text.lines().filter_map(mod_decl).collect()
}

/// Runs the server until `exit`. Returns whether `shutdown` came first.
pub fn run(input: impl BufRead + Send, output: impl Write) -> io::Result<bool> {
    run_with(input, output, None)
}

/// [`run`], with a way to find each program's packages.
pub fn run_with(
    input: impl BufRead + Send,
    output: impl Write,
    packages: Option<PackageSource>,
) -> io::Result<bool> {
    run_configured(input, output, packages, Config::default())
}

/// [`run_with`], paced and hooked as `config` says.
pub fn run_configured(
    input: impl BufRead + Send,
    output: impl Write,
    packages: Option<PackageSource>,
    config: Config,
) -> io::Result<bool> {
    let mut s = Server::new(output);
    s.packages = packages;
    s.config = config;
    // The input is read on a thread of its own, so that the server sees what
    // has arrived while it works: a cancelled request is never started, and
    // a change that makes a request stale is known before the request is
    // served. The scope ends when the input does, which it always does for
    // a buffer; see `run_stdio` for the process's own input.
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        scope.spawn(move || read_all(input, &tx));
        s.serve(&rx)
    })
}

/// The server on the process's standard input, with the reading thread
/// detached: the process may leave at `exit` while the editor still holds
/// the pipe open.
pub fn run_stdio(output: impl Write, packages: Option<PackageSource>) -> io::Result<bool> {
    let mut s = Server::new(output);
    s.packages = packages;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || read_all(io::stdin().lock(), &tx));
    s.serve(&rx)
}

/// What the reading thread passes on.
pub(crate) enum Incoming {
    /// The body of a message.
    Msg(String),
    /// The input failed.
    Err(io::Error),
}

fn read_all(mut input: impl BufRead, tx: &Sender<Incoming>) {
    loop {
        let m = match read_message(&mut input) {
            Ok(Some(body)) => Incoming::Msg(body),
            Ok(None) => return,
            Err(e) => {
                let _ = tx.send(Incoming::Err(e));
                return;
            }
        };
        if tx.send(m).is_err() {
            return;
        }
    }
}

/// The text of a panic's payload.
pub(crate) fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| p.downcast_ref::<&str>().copied())
        .unwrap_or("a panic")
        .to_string()
}

/// Reads up to and including the next `\n` into `buf`, keeping at most
/// `max` bytes of the line: the rest of a longer line is read and dropped,
/// so a line without end costs no memory. Returns the bytes read (more than
/// `buf` holds when the line was cut), 0 at the end of the input.
pub fn read_line_capped(r: &mut impl BufRead, buf: &mut Vec<u8>, max: usize) -> io::Result<usize> {
    let mut read = 0;
    loop {
        let chunk = match r.fill_buf() {
            Ok(c) => c,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if chunk.is_empty() {
            return Ok(read);
        }
        let (n, end) = match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => (i + 1, true),
            None => (chunk.len(), false),
        };
        let room = max.saturating_sub(buf.len());
        buf.extend_from_slice(&chunk[..n.min(room)]);
        r.consume(n);
        read += n;
        if end {
            return Ok(read);
        }
    }
}

/// Reads one `Content-Length` framed message (LSP and DAP frame alike):
/// `None` at the end of input.
pub fn read_message(r: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut len = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        if read_line_capped(r, &mut line, MAX_HEADER)? == 0 {
            return Ok(None);
        }
        // A header that is not UTF-8 or is too long is not one we know.
        let line = String::from_utf8_lossy(&line);
        let l = line.trim_end();
        if l.is_empty() {
            if len.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = l.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let n = len.unwrap_or(0);
    if n > MAX_MESSAGE {
        // Skipped, not read into memory; the empty body is answered as a
        // parse error and the session goes on.
        io::copy(&mut io::Read::take(&mut *r, n as u64), &mut io::sink())?;
        return Ok(Some(String::new()));
    }
    let mut buf = vec![0; n];
    r.read_exact(&mut buf)?;
    // Not UTF-8: answered as a parse error too.
    Ok(Some(String::from_utf8(buf).unwrap_or_default()))
}

impl<W: Write> Server<W> {
    pub fn new(out: W) -> Server<W> {
        Server {
            out,
            docs: HashMap::new(),
            enc: Encoding::Utf16,
            published: HashMap::new(),
            shutdown: false,
            costs: RefCell::new(Cache::default()),
            roots: RefCell::new(HashMap::new()),
            packages: None,
            config: Config::default(),
            projects: RefCell::new(Cache::default()),
            compiled: RefCell::new(Cache::default()),
            pending: BTreeMap::new(),
            syntax_dirty: HashSet::new(),
            last_clean: HashMap::new(),
            last_edit: HashMap::new(),
            lead_cost: HashMap::new(),
            sent: 0,
            syntax_known: HashMap::new(),
            sizes: RefCell::new(HashMap::new()),
            deferred: Vec::new(),
            changes: 0,
            touched: HashMap::new(),
            touched_all: 0,
            folders: Vec::new(),
        }
    }

    /// The loader for the program rooted at `root_name`, with its packages,
    /// and why they could not be found.
    fn overlay(&self, root_name: &str) -> (Overlay<'_>, Option<String>) {
        let mut o = Overlay {
            docs: &self.docs,
            packages: Vec::new(),
            root_deps: Vec::new(),
        };
        let found = match &self.packages {
            Some(f) if !is_overpy(root_name) && is_file_name(root_name) => f(Path::new(root_name)),
            _ => return (o, None),
        };
        match found {
            Ok((p, r)) => {
                o.packages = p;
                o.root_deps = r;
                (o, None)
            }
            Err(e) => (o, Some(e)),
        }
    }

    pub fn send(&mut self, msg: &Json) -> io::Result<()> {
        let body = msg.to_string();
        write!(self.out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
        self.out.flush()
    }

    pub(crate) fn reply(&mut self, id: &Json, result: Json) -> io::Result<()> {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("id", id.clone()),
            ("result", result),
        ]))
    }

    pub(crate) fn reply_error(&mut self, id: &Json, code: i32, message: &str) -> io::Result<()> {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("id", id.clone()),
            (
                "error",
                obj([("code", code.into()), ("message", message.into())]),
            ),
        ]))
    }

    pub(crate) fn notify(&mut self, method: &str, params: Json) -> io::Result<()> {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("method", method.into()),
            ("params", params),
        ]))
    }

    pub fn handle(&mut self, msg: &Json) -> io::Result<()> {
        let method = msg.get("method").as_str().unwrap_or("");
        if method == "workshop/didChangeWatchedFiles" || method == "workspace/didChangeWatchedFiles"
        {
            self.changes += 1;
            self.touched_all = self.changes;
            self.roots.borrow_mut().clear();
            self.schedule_outdated();
        }
        let id = msg.get("id");
        let p = msg.get("params");
        let is_request = !id.is_null();
        // A response to a request of ours (the server sends none yet).
        if msg.get("method").is_null() {
            return Ok(());
        }
        if self.shutdown && is_request && method != "shutdown" {
            return self.reply_error(id, -32600, "the server is shutting down");
        }
        match method {
            "initialize" => {
                let r = self.initialize(p);
                self.reply(id, r)
            }
            "initialized"
            | "$/cancelRequest"
            | "$/setTrace"
            | "workspace/didChangeConfiguration" => Ok(()),
            "shutdown" => {
                self.shutdown = true;
                self.reply(id, Json::Null)
            }
            "textDocument/didOpen" | "textDocument/didChange" => {
                let uri = self.store_doc(msg);
                self.after_doc(method == "textDocument/didOpen", &uri)
            }
            "textDocument/didSave" => {
                let uri = p
                    .at(&["textDocument", "uri"])
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                self.roots.borrow_mut().clear();
                self.unschedule(&uri);
                self.publish(&uri)
            }
            "textDocument/didClose" => {
                let uri = p
                    .at(&["textDocument", "uri"])
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                let name = name_of_uri(&uri);
                let root = self.root_of(&name);
                self.touch(&name);
                self.docs.remove(&name);
                self.schedule_dependents(&uri);
                self.syntax_dirty.remove(&name);
                self.syntax_known.remove(&name);
                self.last_clean.remove(&name);
                if !self.docs.keys().any(|k| self.root_of(k) == root) {
                    self.last_edit.remove(&root);
                    self.lead_cost.remove(&root);
                }
                self.roots.borrow_mut().clear();
                self.pending.remove(&root);
                // While another file of the program is open, its diagnostics
                // stay (now from the file on disk); otherwise they go.
                if self.docs.keys().any(|k| self.root_of(k) == root) {
                    return self.publish(&uri);
                }
                for u in self.published.remove(&root).unwrap_or_default() {
                    if self.speaks_for_itself(&name_of_uri(&u), &root) {
                        continue;
                    }
                    self.notify(
                        "textDocument/publishDiagnostics",
                        obj([("uri", u.into()), ("diagnostics", Json::Arr(Vec::new()))]),
                    )?;
                }
                self.notify(
                    "textDocument/publishDiagnostics",
                    obj([("uri", uri.into()), ("diagnostics", Json::Arr(Vec::new()))]),
                )
            }
            _ if is_request => match crate::features::request(self, method, p) {
                Some(Ok(r)) => self.reply(id, r),
                // RequestFailed: the client shows the message.
                Some(Err(why)) => self.reply_error(id, -32803, &why),
                None => self.reply_error(id, -32601, &format!("unsupported request `{method}`")),
            },
            _ => Ok(()),
        }
    }

    /// Applies a `didOpen` or `didChange` to the open documents, and returns
    /// the document's URI. This is separate from compiling so that a bug in
    /// the compile never loses the text.
    pub(crate) fn store_doc(&mut self, msg: &Json) -> String {
        let p = msg.get("params");
        let uri = p
            .at(&["textDocument", "uri"])
            .as_str()
            .unwrap_or("")
            .to_string();
        let name = name_of_uri(&uri);
        if msg.get("method").as_str() == Some("textDocument/didOpen") {
            let text = p
                .at(&["textDocument", "text"])
                .as_str()
                .unwrap_or("")
                .to_string();
            self.docs.insert(
                name.clone(),
                Doc {
                    uri: uri.clone(),
                    text,
                    version: p
                        .at(&["textDocument", "version"])
                        .as_f64()
                        .map(|v| v as i64),
                },
            );
            self.roots.borrow_mut().clear();
            self.touch(&name);
            return uri;
        }
        // The server asks for full synchronisation, but a change with a
        // range (an edit) is applied too, in order.
        let old: &str = self.docs.get(&name).map_or("", |d| d.text.as_str());
        let mut edited: Option<String> = None;
        for c in p.get("contentChanges").as_arr() {
            let Some(new) = c.get("text").as_str() else {
                continue;
            };
            let r = c.get("range");
            if r.is_null() {
                edited = Some(new.to_string());
                continue;
            }
            let text = edited.get_or_insert_with(|| old.to_string());
            let a = self.offset_in(text, r.get("start"));
            let b = self.offset_in(text, r.get("end"));
            let (lo, hi) = (a.min(b).min(text.len()), a.max(b).min(text.len()));
            if text.is_char_boundary(lo) && text.is_char_boundary(hi) {
                text.replace_range(lo..hi, new);
            }
        }
        let text = edited.unwrap_or_else(|| old.to_string());
        // Which file includes which changes only with a `mod` line.
        if mod_names(old) != mod_names(&text) {
            self.roots.borrow_mut().clear();
        }
        // A change without a version (the protocol requires one) leaves
        // the text's version unknown: it is not the previous one, which
        // would make a late answer pass for a current one.
        let version = p
            .at(&["textDocument", "version"])
            .as_f64()
            .map(|v| v as i64);
        self.docs.insert(
            name.clone(),
            Doc {
                uri: uri.clone(),
                text,
                version,
            },
        );
        self.touch(&name);
        uri
    }

    /// What follows a document's text being stored: an opened document is
    /// compiled now, a changed one when the typing pauses.
    pub(crate) fn after_doc(&mut self, opened: bool, uri: &str) -> io::Result<()> {
        if opened {
            self.unschedule(uri);
            self.note_edit(uri);
            self.publish(uri)?;
            // Its text may not be the one on disk, which others read.
            self.schedule_outdated();
            Ok(())
        } else {
            let leads = self.leads(uri);
            self.schedule(uri);
            self.schedule_dependents(uri);
            self.publish_syntax(uri, !leads)?;
            // The first change after a pause is checked at once: its answer
            // is not worth waiting for. Syntax errors have been published
            // already; the check that follows the debounce reports the
            // rest. The loop is single-threaded, so nothing else is served
            // (or stamped) while this check runs.
            let name = name_of_uri(uri);
            if leads && self.known_syntax(&name) != Some(true) {
                let before = self.sent;
                self.publish_guarded(uri)?;
                let root = self.root_of(&name);
                // Changes that queued up behind a slow check arrived during
                // it: the pause is measured from its end (and a check as
                // slow as the debounce does not lead, see `lead_cost`).
                self.last_edit.insert(root, Instant::now());
                if self.sent != before {
                    self.unschedule(uri);
                } else {
                    // Nothing came of it: the text's own syntax state, and
                    // the check after the debounce, stand.
                    self.publish_syntax(uri, true)?;
                }
            }
            Ok(())
        }
    }

    fn initialize(&mut self, p: &Json) -> Json {
        self.folders = p
            .get("workspaceFolders")
            .as_arr()
            .iter()
            .filter_map(|f| f.get("uri").as_str())
            .chain(p.get("rootUri").as_str())
            .filter_map(path_of_uri)
            .map(|p| normal(&p))
            .collect();
        let offered = p
            .at(&["capabilities", "general", "positionEncodings"])
            .as_arr();
        if offered.iter().any(|e| e.as_str() == Some("utf-8")) {
            self.enc = Encoding::Utf8;
        }
        let triggers = |cs: &[&str]| Json::Arr(cs.iter().map(|c| (*c).into()).collect());
        obj([
            (
                "capabilities",
                obj([
                    ("positionEncoding", self.enc.name().into()),
                    (
                        "textDocumentSync",
                        obj([
                            ("openClose", true.into()),
                            ("change", 1u32.into()),
                            ("save", obj([("includeText", false.into())])),
                        ]),
                    ),
                    ("hoverProvider", true.into()),
                    ("definitionProvider", true.into()),
                    ("referencesProvider", true.into()),
                    ("documentHighlightProvider", true.into()),
                    ("renameProvider", obj([("prepareProvider", true.into())])),
                    (
                        "completionProvider",
                        obj([("triggerCharacters", triggers(&[".", ":"]))]),
                    ),
                    (
                        "signatureHelpProvider",
                        obj([("triggerCharacters", triggers(&["(", ","]))]),
                    ),
                    ("documentFormattingProvider", true.into()),
                    ("documentSymbolProvider", true.into()),
                    ("inlayHintProvider", true.into()),
                    ("foldingRangeProvider", true.into()),
                    ("workspaceSymbolProvider", true.into()),
                    ("callHierarchyProvider", true.into()),
                    ("codeLensProvider", obj([("resolveProvider", false.into())])),
                    ("semanticTokensProvider", crate::semantic::provider()),
                    (
                        "codeActionProvider",
                        obj([("codeActionKinds", triggers(&["quickfix"]))]),
                    ),
                ]),
            ),
            (
                "serverInfo",
                obj([
                    ("name", "overrust".into()),
                    ("version", env!("CARGO_PKG_VERSION").into()),
                ]),
            ),
        ])
    }

    /// Text of a file: the open document, or the file on disk.
    pub fn text_of(&self, name: &str) -> Option<String> {
        match self.docs.get(name) {
            Some(d) => Some(d.text.clone()),
            None => std::fs::read_to_string(name).ok(),
        }
    }

    /// The URI to report a file under: the client's own spelling when the
    /// file is open.
    pub fn uri_of(&self, name: &str) -> String {
        match self.docs.get(name) {
            Some(d) => d.uri.clone(),
            None if Path::new(name).is_absolute() => uri_of_path(Path::new(name)),
            None => name.to_string(),
        }
    }

    /// The root file of the program `name` belongs to: a file in the same
    /// directory that declares `mod <name>;`, followed upwards.
    pub fn root_of(&self, name: &str) -> String {
        if !Path::new(name).is_absolute() {
            return name.to_string();
        }
        if let Some(r) = self.roots.borrow().get(name) {
            return r.clone();
        }
        let root = self.find_root(name);
        self.roots
            .borrow_mut()
            .insert(name.to_string(), root.clone());
        root
    }

    fn find_root(&self, name: &str) -> String {
        let mut cur = PathBuf::from(name);
        let mut seen = vec![cur.clone()];
        for _ in 0..16 {
            // A cycle of `mod`s has no root: stop where it closes.
            match self.parent_module(&cur) {
                Some(parent) if !seen.contains(&parent) => {
                    seen.push(parent.clone());
                    cur = parent;
                }
                _ => break,
            }
        }
        cur.to_string_lossy().into_owned()
    }

    fn parent_module(&self, file: &Path) -> Option<PathBuf> {
        let stem = file.file_stem()?.to_string_lossy().into_owned();
        let dir = file.parent()?;
        let mut candidates: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| normal(&e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "ovr") && p != file)
            .collect();
        for k in self.docs.keys() {
            let p = PathBuf::from(k);
            if p.parent() == Some(dir) && p != file && !candidates.contains(&p) {
                candidates.push(p);
            }
        }
        candidates.sort();
        candidates.into_iter().find(|c| {
            self.text_of(&c.to_string_lossy())
                .is_some_and(|t| t.split(['\n', '\r']).any(|l| declares_mod(l, &stem)))
        })
    }

    /// The state of a file a cached result was computed from: its text's
    /// hash, from the open document or else from disk.
    fn file_state(&self, name: &str) -> u64 {
        match self.docs.get(name) {
            Some(d) => hash_text(&d.text),
            None => std::fs::read_to_string(name).map_or(MISSING, |t| hash_text(&t)),
        }
    }

    /// Whether everything a result was computed from is as it was.
    fn deps_hold(&self, d: &Deps, sig: u64) -> bool {
        d.sig == sig && d.files.iter().all(|(f, h)| self.file_state(f) == *h)
    }

    /// Whether the program of `root_name` was checked as it is now.
    pub(crate) fn is_checked(&self, root_name: &str) -> bool {
        let (overlay, unresolved) = self.overlay(root_name);
        let sig = sig_of(&overlay, &unresolved);
        (self.compiled.borrow()).holds(root_name, |d| self.deps_hold(d, sig))
    }

    /// The project of a document, analysed. The result is cached while no
    /// file of the program changes (see [`crate::cache`]).
    pub fn project(&self, name: &str) -> Option<Rc<Project>> {
        // OverPy files get diagnostics only (see `publish`).
        if is_overpy(name) {
            return None;
        }
        let root_name = self.root_of(name);
        let (overlay, unresolved) = self.overlay(&root_name);
        let sig = sig_of(&overlay, &unresolved);
        let hit = self
            .projects
            .borrow_mut()
            .get(&root_name, |d| self.deps_hold(d, sig));
        if hit.is_some() {
            return hit;
        }
        let text = self.text_of(&root_name)?;
        let seen = Recorder::new(&overlay);
        let mut sm = SourceMap::new();
        let root = sm.add(root_name.clone(), text.clone());
        let analysis = analyze(&mut sm, root, &seen);
        let mut files = seen.seen.into_inner();
        files.push((root_name.clone(), hash_text(&text)));
        let p = Rc::new(Project { sm, root, analysis });
        self.projects
            .borrow_mut()
            .put(root_name, Deps { files, sig }, p.clone());
        Some(p)
    }

    /// The program rooted at `root_name` compiled as the editor shows it,
    /// diagnostics only. Cached like [`Server::project`].
    pub fn compiled(&self, root_name: &str) -> Option<Rc<Compiled>> {
        let (overlay, unresolved) = self.overlay(root_name);
        let sig = sig_of(&overlay, &unresolved);
        let hit = self
            .compiled
            .borrow_mut()
            .get(root_name, |d| self.deps_hold(d, sig));
        if hit.is_some() {
            return hit;
        }
        let text = self.text_of(root_name)?;
        let started = Instant::now();
        let seen = Recorder::new(&overlay);
        let mut sm = SourceMap::new();
        let root = sm.add(root_name.to_string(), text.clone());
        let diags = if is_overpy(root_name) {
            // An OverPy project: its main file and everything it includes.
            let mut d = Diagnostics::new();
            let mut load = |p: &Path| seen.load(p).map_err(|e| e.to_string());
            let prog = overpy::compile(&mut sm, root, Path::new(root_name), &mut load, &mut d);
            // What `check` reports of it as well: it compiles nothing
            // after an error.
            if !d.has_errors() {
                overrust_compiler::check_import(&prog, &mut d);
            }
            d
        } else {
            // Heuristic findings too: the editor shows them as hints.
            let o = Options {
                analysis: overrust_compiler::analysis::Level::All,
                ..Options::default()
            };
            let mut d = compile(&mut sm, root, &seen, o).diags;
            if let Some(e) = unresolved {
                // Every package is unknown then, listed or not.
                d.list.retain(|d| !is_missing_package(d));
                let base = sm.file(root).base;
                d.list.insert(
                    0,
                    Diagnostic::error(
                        "E0519",
                        format!("the project's packages are not ready: {e}"),
                        Span::new(base, base),
                    ),
                );
            }
            d
        };
        let mut files = seen.seen.into_inner();
        files.push((root_name.to_string(), hash_text(&text)));
        let size = sm
            .files()
            .filter(|(_, f)| !f.name.starts_with('<'))
            .map(|(_, f)| f.text.len())
            .sum();
        self.sizes.borrow_mut().insert(root_name.to_string(), size);
        trace("check", started);
        let c = Rc::new(Compiled {
            sm,
            list: diags.list,
        });
        self.compiled
            .borrow_mut()
            .put(root_name.to_string(), Deps { files, sig }, c.clone());
        Some(c)
    }

    /// The elements each source line costs in the program a document
    /// belongs to, optimised and unoptimised. Cached like [`Server::project`];
    /// `None` while the program does not compile.
    pub fn costs(&self, name: &str) -> Option<Rc<Costs>> {
        if is_overpy(name) {
            return None;
        }
        let root_name = self.root_of(name);
        let (overlay, unresolved) = self.overlay(&root_name);
        let sig = sig_of(&overlay, &unresolved);
        let hit = self
            .costs
            .borrow_mut()
            .get(&root_name, |d| self.deps_hold(d, sig));
        if hit.is_some() {
            return hit;
        }
        let text = self.text_of(&root_name)?;
        let seen = Recorder::new(&overlay);
        let build = |o: Options| {
            let mut sm = SourceMap::new();
            let root = sm.add(root_name.clone(), text.clone());
            let c = compile(&mut sm, root, &seen, o);
            overrust_compiler::srcmap::line_costs(&c, &sm)
        };
        let optimised = build(Options::default())?;
        let plain = build(Options {
            optimize: false,
            unshipped: true,
            ..Options::default()
        })?;
        let c = Rc::new(Costs { optimised, plain });
        let mut files = seen.seen.into_inner();
        files.push((root_name.clone(), hash_text(&text)));
        self.costs
            .borrow_mut()
            .put(root_name, Deps { files, sig }, c.clone());
        Some(c)
    }

    /// Compiles the program a document belongs to (or takes the cached
    /// compile) and publishes the diagnostics of each of its files.
    pub(crate) fn publish(&mut self, uri: &str) -> io::Result<()> {
        // A client that has shut the server down wants nothing more.
        if self.shutdown {
            return Ok(());
        }
        let name = name_of_uri(uri);
        let root_name = self.root_of(&name);
        let Some(compiled) = self.compiled(&root_name) else {
            return Ok(());
        };
        let sm = &compiled.sm;
        let mut by_file: HashMap<String, Vec<Json>> = sm
            .files()
            .map(|(_, f)| (f.name.clone(), Vec::new()))
            .collect();
        for d in &compiled.list {
            if let Some((file, j)) = self.diagnostic(sm, d) {
                by_file.entry(file).or_default().push(j);
            }
        }
        let mut uris = Vec::new();
        let mut files: Vec<(String, Vec<Json>)> = by_file.into_iter().collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (file, list) in files {
            let u = self.uri_of(&file);
            if self.speaks_for_itself(&file, &root_name) {
                uris.push(u);
                continue;
            }
            let has_errors = list.iter().any(|d| d.get("severity").as_u32() == Some(1));
            // Only a program with errors can have syntax errors; parsing
            // again tells whether these are.
            if has_errors && self.has_syntax_errors(&file) {
                self.syntax_dirty.insert(file.clone());
            } else {
                self.syntax_dirty.remove(&file);
                self.last_clean.insert(file.clone(), list.clone());
            }
            self.publish_list(&file, &u, list)?;
            uris.push(u);
        }
        // Files the project no longer includes lose their diagnostics.
        let stale: Vec<String> = self
            .published
            .get(&root_name)
            .map(|old| {
                old.iter()
                    .filter(|u| !uris.contains(u))
                    .filter(|u| !self.speaks_for_itself(&name_of_uri(u), &root_name))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        for u in stale {
            self.notify(
                "textDocument/publishDiagnostics",
                obj([("uri", u.into()), ("diagnostics", Json::Arr(Vec::new()))]),
            )?;
        }
        self.published.insert(root_name, uris);
        Ok(())
    }

    /// Sends a document's diagnostics, with the version of its text when it
    /// is open.
    fn publish_list(&mut self, name: &str, uri: &str, list: Vec<Json>) -> io::Result<()> {
        self.sent += 1;
        let mut fields = vec![("uri", uri.into()), ("diagnostics", Json::Arr(list))];
        if let Some(v) = self.docs.get(name).and_then(|d| d.version) {
            fields.push(("version", Json::Num(v as f64)));
        }
        self.notify(
            "textDocument/publishDiagnostics",
            overrust_json::obj_of(fields),
        )
    }

    /// What the last parse of the open document `name` found, if the text
    /// has not changed since.
    fn known_syntax(&self, name: &str) -> Option<bool> {
        let root = self.root_of(name);
        let stamp = self
            .touched
            .get(&root)
            .copied()
            .unwrap_or(0)
            .max(self.touched_all);
        self.syntax_known
            .get(name)
            .filter(|(at, _)| *at >= stamp)
            .map(|(_, bad)| *bad)
    }

    /// Whether the open document `name` has syntax errors: what the last
    /// parse of its text found, or else a parse now.
    fn has_syntax_errors(&mut self, name: &str) -> bool {
        if let Some(bad) = self.known_syntax(name) {
            return bad;
        }
        let bad = self.syntax_of(name).is_some_and(|(_, d)| d.has_errors());
        self.syntax_known
            .insert(name.to_string(), (self.changes, bad));
        bad
    }

    /// The syntax errors of one document, parsed alone, with the source map
    /// their spans belong to. `None` for what is not OverRust source.
    fn syntax_of(&self, name: &str) -> Option<(SourceMap, Diagnostics)> {
        if is_overpy(name) {
            return None;
        }
        let text = self.docs.get(name)?.text.clone();
        let mut sm = SourceMap::new();
        let id = sm.add(name.to_string(), text.clone());
        let base = sm.file(id).base;
        let mut d = Diagnostics::new();
        let mut ast = overrust_syntax::ast::Ast::default();
        let mut int = overrust_syntax::Interner::new();
        overrust_syntax::parser::parse_file(&text, base, &mut ast, &mut int, &mut d);
        overrust_syntax::expand::expand(&mut ast, 0, &mut int, &mut d);
        d.dedup();
        Some((sm, d))
    }

    /// Publishes the syntax errors of a changed document at once, without
    /// waiting for the full check: parsing one file takes a fraction of a
    /// compile. A program with a syntax error is checked no further, so its
    /// full check reports exactly these errors (each file's parse is its own:
    /// macro expansion reads only the file's own items). Nothing is
    /// published for a document that parses and had no syntax errors, so
    /// the diagnostics of the last full check do not flicker away at every
    /// keystroke; when a syntax error is fixed, those diagnostics come back
    /// until the full check follows the debounce and replaces them. Without
    /// a version for the text (a change that gave none) nothing is
    /// published early. Without `restore` a fixed document gets nothing:
    /// its full check is about to follow.
    pub(crate) fn publish_syntax(&mut self, uri: &str, restore: bool) -> io::Result<()> {
        if self.shutdown {
            return Ok(());
        }
        let name = name_of_uri(uri);
        if self.docs.get(&name).is_none_or(|d| d.version.is_none()) {
            return Ok(());
        }
        let started = Instant::now();
        let Some((sm, d)) = self.syntax_of(&name) else {
            return Ok(());
        };
        trace("syntax", started);
        self.syntax_known
            .insert(name.clone(), (self.changes, d.has_errors()));
        if !d.has_errors() && !(restore && self.syntax_dirty.contains(&name)) {
            // (A check that follows at once, `restore` unset, publishes
            // what the fixed text has, not what an older one had.)
            return Ok(());
        }
        let list: Vec<Json> = if d.has_errors() {
            self.syntax_dirty.insert(name.clone());
            d.list
                .iter()
                .filter_map(|d| self.diagnostic(&sm, d))
                .filter(|(f, _)| *f == name)
                .map(|(_, j)| j)
                .collect()
        } else {
            self.syntax_dirty.remove(&name);
            self.last_clean.get(&name).cloned().unwrap_or_default()
        };
        let u = self.uri_of(&name);
        self.publish_list(&name, &u, list)
    }

    fn diagnostic(&self, sm: &SourceMap, d: &Diagnostic) -> Option<(String, Json)> {
        let (file, range) = self.range(sm, d.span)?;
        let mut message = d.message.clone();
        if !d.label.is_empty() {
            message.push_str(&format!(" ({})", d.label));
        }
        for n in &d.notes {
            message.push_str(&format!("\nnote: {n}"));
        }
        for h in &d.help {
            message.push_str(&format!("\nhelp: {h}"));
        }
        let related: Vec<Json> = d
            .secondary
            .iter()
            .filter_map(|l| {
                let (f, r) = self.range(sm, l.span)?;
                Some(obj([
                    (
                        "location",
                        obj([("uri", self.uri_of(&f).into()), ("range", r)]),
                    ),
                    ("message", l.message.clone().into()),
                ]))
            })
            .collect();
        // A heuristic analysis finding is a hint: shown faintly, not listed
        // among the problems.
        let severity: u32 = match (d.severity, d.confidence) {
            (Severity::Error, _) => 1,
            (Severity::Warning, _) => 2,
            (Severity::Note, Some("heuristic")) => 4,
            (Severity::Note, _) => 3,
        };
        let mut fields = vec![
            ("range", range),
            ("severity", severity.into()),
            ("code", d.code.into()),
            ("source", "overrust".into()),
            ("message", message.into()),
            ("relatedInformation", Json::Arr(related)),
        ];
        let mut data = Vec::new();
        if let Some(c) = d.confidence {
            data.push(("confidence", c.into()));
        }
        let fixes = self.fixes_json(sm, d);
        if !fixes.is_empty() {
            data.push(("fixes", Json::Arr(fixes)));
        }
        if !data.is_empty() {
            fields.push(("data", overrust_json::obj_of(data)));
        }
        Some((
            file,
            Json::Obj(
                fields
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect(),
            ),
        ))
    }

    /// The fixes a diagnostic carries, as the client gets them in the
    /// diagnostic's `data`: a title, whether the fix is certain, and the
    /// edits with the document each applies to.
    fn fixes_json(&self, sm: &SourceMap, d: &Diagnostic) -> Vec<Json> {
        d.fixes
            .iter()
            .filter_map(|f| {
                let edits: Option<Vec<Json>> = f
                    .edits
                    .iter()
                    .map(|e| {
                        let (file, range) = self.range(sm, e.span)?;
                        Some(obj([
                            ("uri", self.uri_of(&file).into()),
                            ("range", range),
                            ("newText", e.text.clone().into()),
                        ]))
                    })
                    .collect();
                Some(obj([
                    ("title", f.title.clone().into()),
                    ("certain", f.certain.into()),
                    ("edits", Json::Arr(edits?)),
                ]))
            })
            .collect()
    }

    /// A span as (file name, protocol range).
    pub fn range(&self, sm: &SourceMap, span: Span) -> Option<(String, Json)> {
        let fid = sm.lookup(span.lo)?;
        let f = sm.file(fid);
        let lo = (span.lo - f.base) as usize;
        let hi = (span.hi.max(span.lo) - f.base) as usize;
        Some((f.name.clone(), self.range_in(&f.text, lo, hi)))
    }

    pub fn range_in(&self, text: &str, lo: usize, hi: usize) -> Json {
        let pos = |o: usize| {
            let (l, c) = position(text, o, self.enc);
            obj([("line", l.into()), ("character", c.into())])
        };
        obj([("start", pos(lo)), ("end", pos(hi))])
    }

    /// The byte offset of a protocol position in a document.
    pub fn offset_in(&self, text: &str, pos: &Json) -> usize {
        // Clients may send a huge column to mean the end of the line.
        let num = |k| {
            pos.get(k)
                .as_f64()
                .map_or(0, |n| n.clamp(0.0, f64::from(u32::MAX)) as u32)
        };
        let (line, col) = (num("line"), num("character"));
        offset(text, line, col, self.enc)
    }
}

/// Whether a document name is a file path (not an `untitled:` URI).
fn is_file_name(name: &str) -> bool {
    Path::new(name).is_absolute()
}
