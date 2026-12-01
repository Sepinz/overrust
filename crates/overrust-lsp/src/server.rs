//! The protocol loop: messages in and out, open documents, projects.

use crate::json::{Json, obj, parse};
use crate::text::{Encoding, normal, offset, path_of_uri, position, uri_of_path};
use overrust_compiler::{
    Analysis, FileLoader, Options, PackageInfo, PackageSource, analyze, compile, overpy,
};
use overrust_syntax::diag::Severity;
use overrust_syntax::{Diagnostic, Diagnostics, FileId, SourceMap, Span};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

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
}

pub struct Server<W: Write> {
    out: W,
    /// Open documents by name: the normal path for `file:` URIs, the URI
    /// itself otherwise.
    pub docs: HashMap<String, Doc>,
    pub enc: Encoding,
    /// Files each project last published diagnostics for, by root.
    published: HashMap<String, Vec<String>>,
    shutdown: bool,
    /// Counts document changes: cached results are valid while it stays.
    edits: u64,
    /// The last element costs computed: `(edits, root, costs)`.
    costs: RefCell<Option<(u64, String, Rc<Costs>)>>,
    /// Finds a program's packages; without it, programs have none.
    packages: Option<PackageSource>,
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

/// Whether a line declares `mod <stem>;` (spacing free, `pub` allowed).
pub fn declares_mod(line: &str, stem: &str) -> bool {
    let l = line.trim_start();
    let l = l
        .strip_prefix("pub")
        .filter(|r| r.starts_with(char::is_whitespace))
        .unwrap_or(l);
    let Some(rest) = l.trim_start().strip_prefix("mod") else {
        return false;
    };
    if !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let rest = rest.trim_start();
    rest.strip_prefix(stem)
        .is_some_and(|r| r.trim_start().starts_with(';'))
}

/// Runs the server until `exit`. Returns whether `shutdown` came first.
pub fn run(input: impl BufRead, output: impl Write) -> io::Result<bool> {
    run_with(input, output, None)
}

/// [`run`], with a way to find each program's packages.
pub fn run_with(
    input: impl BufRead,
    output: impl Write,
    packages: Option<PackageSource>,
) -> io::Result<bool> {
    let mut s = Server::new(output);
    s.packages = packages;
    let mut input = input;
    while let Some(body) = read_message(&mut input)? {
        let msg = match parse(&body) {
            Ok(m) => m,
            Err(e) => {
                s.send(&obj([
                    ("jsonrpc", "2.0".into()),
                    ("id", Json::Null),
                    (
                        "error",
                        obj([("code", (-32700).into()), ("message", e.into())]),
                    ),
                ]))?;
                continue;
            }
        };
        if msg.get("method").as_str() == Some("exit") {
            return Ok(s.shutdown);
        }
        // A bug in one request must not end the session: the panic is
        // reported for that request and the server goes on.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.handle(&msg)));
        match r {
            Ok(r) => r?,
            Err(_) => {
                let id = msg.get("id");
                if !id.is_null() {
                    s.reply_error(id, -32603, "internal error in the OverRust language server")?;
                }
            }
        }
    }
    Ok(s.shutdown)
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
            edits: 0,
            costs: RefCell::new(None),
            packages: None,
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

    fn reply(&mut self, id: &Json, result: Json) -> io::Result<()> {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("id", id.clone()),
            ("result", result),
        ]))
    }

    fn reply_error(&mut self, id: &Json, code: i32, message: &str) -> io::Result<()> {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("id", id.clone()),
            (
                "error",
                obj([("code", code.into()), ("message", message.into())]),
            ),
        ]))
    }

    fn notify(&mut self, method: &str, params: Json) -> io::Result<()> {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("method", method.into()),
            ("params", params),
        ]))
    }

    pub fn handle(&mut self, msg: &Json) -> io::Result<()> {
        let method = msg.get("method").as_str().unwrap_or("");
        if matches!(
            method,
            "textDocument/didOpen"
                | "textDocument/didChange"
                | "textDocument/didClose"
                | "textDocument/didSave"
                | "workspace/didChangeWatchedFiles"
        ) {
            self.edits += 1;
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
            "textDocument/didOpen" => {
                let uri = p
                    .at(&["textDocument", "uri"])
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                let text = p
                    .at(&["textDocument", "text"])
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                self.docs.insert(
                    name_of_uri(&uri),
                    Doc {
                        uri: uri.clone(),
                        text,
                    },
                );
                self.publish(&uri)
            }
            "textDocument/didChange" => {
                let uri = p
                    .at(&["textDocument", "uri"])
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                // The server asks for full synchronisation, but a change
                // with a range (an edit) is applied too, in order.
                let name = name_of_uri(&uri);
                let mut text = self
                    .docs
                    .get(&name)
                    .map(|d| d.text.clone())
                    .unwrap_or_default();
                for c in p.get("contentChanges").as_arr() {
                    let Some(new) = c.get("text").as_str() else {
                        continue;
                    };
                    let r = c.get("range");
                    if r.is_null() {
                        text = new.to_string();
                        continue;
                    }
                    let a = self.offset_in(&text, r.get("start"));
                    let b = self.offset_in(&text, r.get("end"));
                    let (lo, hi) = (a.min(b).min(text.len()), a.max(b).min(text.len()));
                    if text.is_char_boundary(lo) && text.is_char_boundary(hi) {
                        text.replace_range(lo..hi, new);
                    }
                }
                self.docs.insert(
                    name,
                    Doc {
                        uri: uri.clone(),
                        text,
                    },
                );
                self.publish(&uri)
            }
            "textDocument/didSave" => {
                let uri = p
                    .at(&["textDocument", "uri"])
                    .as_str()
                    .unwrap_or("")
                    .to_string();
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
                self.docs.remove(&name);
                // While another file of the program is open, its diagnostics
                // stay (now from the file on disk); otherwise they go.
                if self.docs.keys().any(|k| self.root_of(k) == root) {
                    return self.publish(&uri);
                }
                for u in self.published.remove(&root).unwrap_or_default() {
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

    fn initialize(&mut self, p: &Json) -> Json {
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
        let mut cur = PathBuf::from(name);
        if !cur.is_absolute() {
            return name.to_string();
        }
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

    /// The project of a document, analysed.
    pub fn project(&self, name: &str) -> Option<Project> {
        // OverPy files get diagnostics only (see `publish`).
        if is_overpy(name) {
            return None;
        }
        let root_name = self.root_of(name);
        let text = self.text_of(&root_name)?;
        let mut sm = SourceMap::new();
        let root = sm.add(root_name.clone(), text);
        let analysis = analyze(&mut sm, root, &self.overlay(&root_name).0);
        Some(Project { sm, root, analysis })
    }

    /// The elements each source line costs in the program a document
    /// belongs to, optimised and unoptimised. Cached until a document
    /// changes; `None` while the program does not compile.
    pub fn costs(&self, name: &str) -> Option<Rc<Costs>> {
        if is_overpy(name) {
            return None;
        }
        let root_name = self.root_of(name);
        if let Some((at, root, c)) = &*self.costs.borrow()
            && *at == self.edits
            && *root == root_name
        {
            return Some(c.clone());
        }
        let text = self.text_of(&root_name)?;
        let (overlay, _) = self.overlay(&root_name);
        let build = |o: Options| {
            let mut sm = SourceMap::new();
            let root = sm.add(root_name.clone(), text.clone());
            let c = compile(&mut sm, root, &overlay, o);
            overrust_compiler::srcmap::line_costs(&c, &sm)
        };
        let optimised = build(Options::default())?;
        let plain = build(Options {
            optimize: false,
            ..Options::default()
        })?;
        let c = Rc::new(Costs { optimised, plain });
        *self.costs.borrow_mut() = Some((self.edits, root_name, c.clone()));
        Some(c)
    }

    /// Compiles the program a document belongs to and publishes the
    /// diagnostics of each of its files.
    fn publish(&mut self, uri: &str) -> io::Result<()> {
        let name = name_of_uri(uri);
        let root_name = self.root_of(&name);
        let Some(text) = self.text_of(&root_name) else {
            return Ok(());
        };
        let mut sm = SourceMap::new();
        let root = sm.add(root_name.clone(), text);
        let (overlay, unresolved) = self.overlay(&root_name);
        let diags = if is_overpy(&root_name) {
            // An OverPy project: its main file and everything it includes.
            let mut d = Diagnostics::new();
            let mut load = |p: &Path| overlay.load(p).map_err(|e| e.to_string());
            overpy::compile(&mut sm, root, Path::new(&root_name), &mut load, &mut d);
            d
        } else {
            // Heuristic findings too: the editor shows them as hints.
            let o = Options {
                analysis: overrust_compiler::analysis::Level::All,
                ..Options::default()
            };
            let mut d = compile(&mut sm, root, &overlay, o).diags;
            if let Some(e) = unresolved {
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
        let mut by_file: HashMap<String, Vec<Json>> = sm
            .files()
            .map(|(_, f)| (f.name.clone(), Vec::new()))
            .collect();
        for d in &diags.list {
            if let Some((file, j)) = self.diagnostic(&sm, d) {
                by_file.entry(file).or_default().push(j);
            }
        }
        let mut uris = Vec::new();
        let mut files: Vec<(String, Vec<Json>)> = by_file.into_iter().collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (file, list) in files {
            let u = self.uri_of(&file);
            self.notify(
                "textDocument/publishDiagnostics",
                obj([("uri", u.clone().into()), ("diagnostics", Json::Arr(list))]),
            )?;
            uris.push(u);
        }
        // Files the project no longer includes lose their diagnostics.
        let stale: Vec<String> = self
            .published
            .get(&root_name)
            .map(|old| old.iter().filter(|u| !uris.contains(u)).cloned().collect())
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
        if let Some(c) = d.confidence {
            fields.push(("data", obj([("confidence", c.into())])));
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
