//! The MCP tools and resources.

use crate::debugging::{RunTarget, load};
use overrust_debug::prepare::Target;
use overrust_debug::repl::Repl;
use overrust_debug::session::Session;
use overrust_json::{Json, obj};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A tool call that runs longer is stopped.
const TIME_LIMIT: Duration = Duration::from_secs(120);
/// Text returned to the agent is cut to this many bytes (its head and
/// tail), to keep its context usable.
const MAX_TEXT: usize = 60_000;
/// Debugging sessions open at once; the oldest closes for a new one.
const MAX_SESSIONS: usize = 8;
/// Trace entries an agent gets unless it asks for more, and at most.
const TRACE_LIMIT: u32 = 400;
const TRACE_MAX: u32 = 20_000;
/// A child's output read in all (each stream); the rest is discarded.
const MAX_READ: u64 = 16 << 20;
/// Source text an agent can pass.
const MAX_SOURCE: usize = 4 << 20;
/// The files a tool reads.
const EXTENSIONS: [&str; 4] = ["ovr", "ow", "opy", "txt"];

/// The documents served as resources (and by `overrust_docs`).
const DOCS: [(&str, &str, &str); 9] = [
    (
        "language",
        "The OverRust language",
        include_str!("../../../../docs/language.md"),
    ),
    (
        "getting-started",
        "Getting started",
        include_str!("../../../../docs/getting-started.md"),
    ),
    (
        "testing",
        "Writing and running tests",
        include_str!("../../../../docs/testing.md"),
    ),
    (
        "debugging",
        "Debugging and tracing",
        include_str!("../../../../docs/debugging.md"),
    ),
    (
        "diagnostics",
        "Every diagnostic, with examples",
        include_str!("../../../../docs/diagnostics.md"),
    ),
    (
        "source-maps",
        "Source maps",
        include_str!("../../../../docs/source-maps.md"),
    ),
    (
        "actions",
        "Workshop actions (reference)",
        include_str!("../../../../docs/reference/actions.md"),
    ),
    (
        "values",
        "Workshop values (reference)",
        include_str!("../../../../docs/reference/values.md"),
    ),
    (
        "constants",
        "Workshop constants (reference)",
        include_str!("../../../../docs/reference/constants.md"),
    ),
];

pub(crate) struct Server {
    exe: PathBuf,
    dir: Option<PathBuf>,
    files: u32,
    sessions: BTreeMap<u32, Repl>,
    next_session: u32,
}

impl Server {
    pub(crate) fn new() -> Server {
        Server::with_exe(std::env::current_exe().unwrap_or_else(|_| PathBuf::from("overrust")))
    }

    /// A server whose tools run `exe` (tests run the built binary).
    pub(crate) fn with_exe(exe: PathBuf) -> Server {
        Server {
            exe,
            dir: None,
            files: 0,
            sessions: BTreeMap::new(),
            next_session: 1,
        }
    }

    pub(crate) fn close(&mut self) {
        for (_, r) in std::mem::take(&mut self.sessions) {
            r.close();
        }
        if let Some(d) = self.dir.take() {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// Runs a tool: an MCP `CallToolResult`.
    pub(crate) fn call(&mut self, name: &str, args: &Json) -> Json {
        let one = |r: Result<(String, bool), String>| r.map(|(text, error)| (vec![text], error));
        let r = match name {
            "overrust_debug_start" => one(self.debug_start(args)),
            "overrust_debug_command" => one(self.debug_command(args)),
            "overrust_debug_stop" => one(self.debug_stop(args)),
            "overrust_docs" => one(docs(args)),
            _ => match command_line(name, args) {
                Some(Ok(cl)) => self.run_tool(cl, args),
                Some(Err(e)) => Err(e),
                None => Err(format!("unknown tool `{name}` (tools/list lists them)")),
            },
        };
        match r {
            Ok((texts, error)) => result(&texts, error),
            Err(e) => result(&[format!("error: {e}")], true),
        }
    }

    /// The file a tool works on: `path` (made absolute, so it never reads
    /// as an option), or `source` written to a file of this server's
    /// (`.ow` for Workshop text), which the call removes when done.
    fn input(&mut self, args: &Json, key: &str) -> Result<Input, String> {
        let source_key = if key == "path" {
            "source".to_string()
        } else {
            format!("{key}_source")
        };
        if let Some(p) = args.get(key).as_str() {
            let p = std::fs::canonicalize(p).map_err(|e| format!("`{p}` is not a file ({e})"))?;
            if !p.is_file() {
                return Err(format!("`{}` is not a file", p.display()));
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                return Err(format!(
                    "`{}`: OverRust reads .ovr, .ow, .opy and .txt files",
                    p.display()
                ));
            }
            return Ok(Input {
                path: p,
                temporary: false,
            });
        }
        let Some(src) = args.get(&source_key).as_str() else {
            return Err(format!(
                "give `{key}` (a file) or `{source_key}` (its text)"
            ));
        };
        if src.len() > MAX_SOURCE {
            return Err(format!(
                "`{source_key}` is over {} MB: pass a `{key}` instead",
                MAX_SOURCE >> 20
            ));
        }
        let dir = self.work_dir()?;
        self.files += 1;
        let ext = if overrust_debug::prepare::is_workshop("", src) {
            "ow"
        } else {
            "ovr"
        };
        let name = args.get("file_name").as_str().filter(|n| {
            !n.is_empty()
                && n.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
        });
        let file = match name {
            Some(n) => dir.join(format!("{}-{n}", self.files)),
            None => dir.join(format!("input{}.{ext}", self.files)),
        };
        std::fs::write(&file, src).map_err(|e| format!("cannot write the source: {e}"))?;
        Ok(Input {
            path: file,
            temporary: true,
        })
    }

    /// This server's folder for source text: new (not one that was there),
    /// with a name no other process picks, readable by this user only.
    fn work_dir(&mut self) -> Result<PathBuf, String> {
        if let Some(d) = &self.dir {
            return Ok(d.clone());
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let base = std::env::temp_dir();
        for attempt in 0..16u32 {
            let d = base.join(format!(
                "overrust-mcp-{}-{nanos:x}-{attempt}",
                std::process::id()
            ));
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut b = std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
            match b.create(&d) {
                Ok(()) => {
                    self.dir = Some(d.clone());
                    return Ok(d);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("cannot make a work folder: {e}")),
            }
        }
        Err("cannot make a work folder".into())
    }

    /// The tool's texts, and whether they report an error. What standard
    /// error says follows in the first text, but beside a JSON object it is
    /// a text of its own: after the object it would make that no JSON.
    fn run_tool(&mut self, cl: CommandLine, args: &Json) -> Result<(Vec<String>, bool), String> {
        let json = cl.flags.iter().any(|f| f == "--json");
        let mut argv: Vec<String> = vec![cl.cmd.to_string()];
        let mut stdin = None;
        let mut inputs = Vec::new();
        for f in cl.files {
            let input = match self.input(args, f) {
                Ok(i) => i,
                Err(e) => {
                    inputs.iter().for_each(Input::remove);
                    return Err(e);
                }
            };
            let p = &input.path;
            if cl.stdin {
                let text = std::fs::read_to_string(p)
                    .map_err(|e| format!("cannot read `{}`: {e}", p.display()));
                match text {
                    Ok(t) => stdin = Some(t),
                    Err(e) => {
                        input.remove();
                        inputs.iter().for_each(Input::remove);
                        return Err(e);
                    }
                }
                argv.push("-".into());
            } else {
                argv.push(p.to_string_lossy().into_owned());
            }
            inputs.push(input);
        }
        argv.extend(cl.flags);
        let ran = self.run(&argv, stdin.as_deref());
        inputs.iter().for_each(Input::remove);
        let (code, out, err) = ran?;
        let mut text = out;
        let mut beside = None;
        if json && code == 0 && !err.trim().is_empty() {
            beside = Some(err);
        } else if !err.trim().is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&err);
        }
        if text.trim().is_empty() {
            text = "(no output)".into();
        }
        let failed = code != 0;
        if failed {
            text.push_str(&format!("\n(exit code {code}: {})\n", cl.failure));
        }
        let texts = std::iter::once(text).chain(beside).collect();
        Ok((texts, failed && cl.failure_is_error))
    }

    /// Runs this executable; (exit code, stdout, stderr).
    fn run(&self, argv: &[String], stdin: Option<&str>) -> Result<(i32, String, String), String> {
        let mut child = Command::new(&self.exe)
            .args(argv)
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("NO_COLOR", "1")
            .spawn()
            .map_err(|e| format!("cannot run `{}`: {e}", self.exe.display()))?;
        if let (Some(text), Some(mut w)) = (stdin, child.stdin.take()) {
            let text = text.to_string();
            std::thread::spawn(move || {
                let _ = w.write_all(text.as_bytes());
            });
        }
        let reader = |r: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut s = Vec::new();
                if let Some(mut r) = r {
                    let _ = r.by_ref().take(MAX_READ).read_to_end(&mut s);
                    // Past the cap: keep the pipe drained (so the child
                    // does not block), keep nothing.
                    let cut = std::io::copy(&mut r, &mut std::io::sink()).unwrap_or(0);
                    if cut > 0 {
                        s.extend_from_slice(
                            format!("\n... ({cut} bytes more not read)\n").as_bytes(),
                        );
                    }
                }
                String::from_utf8_lossy(&s).into_owned()
            })
        };
        let out = reader(
            child
                .stdout
                .take()
                .map(|r| Box::new(r) as Box<dyn Read + Send>),
        );
        let err = reader(
            child
                .stderr
                .take()
                .map(|r| Box::new(r) as Box<dyn Read + Send>),
        );
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if start.elapsed() > TIME_LIMIT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "stopped after {} s: narrow the run (fewer --seconds, a filter)",
                        TIME_LIMIT.as_secs()
                    ));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => return Err(format!("the command failed: {e}")),
            }
        };
        let out = out.join().unwrap_or_default();
        let err = err.join().unwrap_or_default();
        Ok((status.code().unwrap_or(-1), out, err))
    }

    fn debug_start(&mut self, args: &Json) -> Result<(String, bool), String> {
        let input = self.input(args, "path")?;
        let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            start_session(&input.path, args)
        }));
        input.remove();
        let (repl, text) = match started {
            Ok(r) => r?,
            Err(_) => {
                return Err(
                    "the debugger failed to start (an internal error): please report it".into(),
                );
            }
        };
        while self.sessions.len() >= MAX_SESSIONS {
            if let Some((_, old)) = self.sessions.pop_first() {
                old.close();
            }
        }
        let id = self.next_session;
        self.next_session += 1;
        self.sessions.insert(id, repl);
        Ok((
            format!(
                "session {id}\n{text}(next: overrust_debug_command with session {id} and commands like \"print x\", \"next\", \"locals\", \"stack\", \"continue\", \"back\")\n"
            ),
            false,
        ))
    }
}

/// A file a tool reads; one written from source text is removed after.
struct Input {
    path: PathBuf,
    temporary: bool,
}

impl Input {
    fn remove(&self) {
        if self.temporary {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Loads a program and runs it to its first stop.
fn start_session(path: &std::path::Path, args: &Json) -> Result<(Repl, String), String> {
    let watches: Vec<&str> = args
        .get("watch")
        .as_arr()
        .iter()
        .filter_map(Json::as_str)
        .collect();
    let entry = args.get("stop_on_entry").as_bool().unwrap_or(false);
    let run = RunTarget {
        input: path.to_path_buf(),
        target: Target {
            test: args.get("test").as_str().map(str::to_string),
            seconds: args.get("seconds").as_f64(),
            seed: args.get("seed").as_f64().map(|s| s as u64),
            // Watches name variables of the running program: set them at
            // the entry, then go on unless asked to stay there.
            stop_on_entry: entry || !watches.is_empty(),
            optimize: args.get("optimize").as_bool().unwrap_or(true),
            ..Target::default()
        },
    };
    let p = load(&run)?;
    let map = std::sync::Arc::clone(&p.launch.map);
    let (tx, rx) = std::sync::mpsc::channel();
    let s = Session::start(p.launch, move |e| {
        let _ = tx.send(e);
    });
    let mut repl = Repl::new(s, rx, map);
    let mut text = String::new();
    for w in &p.warnings {
        text.push_str(w);
        text.push('\n');
    }
    for b in args.get("breakpoints").as_arr() {
        if let Some(b) = b.as_str() {
            text.push_str(&repl.command(&format!("break {b}")).unwrap_or_default());
        }
    }
    let first = repl.command("run").unwrap_or_default();
    if watches.is_empty() || entry {
        text.push_str(&first);
    }
    for w in &watches {
        text.push_str(&repl.command(&format!("watch {w}")).unwrap_or_default());
    }
    if !watches.is_empty() && !entry {
        text.push_str(&repl.command("continue").unwrap_or_default());
    }
    Ok((repl, text))
}

impl Server {
    fn debug_command(&mut self, args: &Json) -> Result<(String, bool), String> {
        let id = args
            .get("session")
            .as_u32()
            .ok_or("`session` is missing: the number overrust_debug_start returned")?;
        let repl = self
            .sessions
            .get_mut(&id)
            .ok_or_else(|| format!("no session {id} (it may have ended)"))?;
        let mut cmds: Vec<String> = args
            .get("commands")
            .as_arr()
            .iter()
            .filter_map(|c| c.as_str().map(str::to_string))
            .collect();
        if let Some(c) = args.get("command").as_str() {
            cmds.insert(0, c.to_string());
        }
        if cmds.is_empty() {
            return Err("give `command` (or `commands`): e.g. \"next\", \"print score\"".into());
        }
        let mut text = String::new();
        let mut quit = false;
        let start = Instant::now();
        for (i, c) in cmds.iter().enumerate() {
            if start.elapsed() > TIME_LIMIT {
                text.push_str(&format!(
                    "(stopped after {} s: {} commands not run)\n",
                    TIME_LIMIT.as_secs(),
                    cmds.len() - i
                ));
                break;
            }
            text.push_str(&format!("> {c}\n"));
            match repl.command(c) {
                Some(t) => text.push_str(&t),
                None => {
                    quit = true;
                    break;
                }
            }
        }
        if quit && let Some(r) = self.sessions.remove(&id) {
            r.close();
            text.push_str("session closed\n");
        }
        Ok((text, false))
    }

    fn debug_stop(&mut self, args: &Json) -> Result<(String, bool), String> {
        let id = args.get("session").as_u32().ok_or("`session` is missing")?;
        match self.sessions.remove(&id) {
            Some(r) => {
                r.close();
                Ok((format!("session {id} closed\n"), false))
            }
            None => Err(format!("no session {id}")),
        }
    }
}

fn result(texts: &[String], error: bool) -> Json {
    let item = |t: &String| obj([("type", "text".into()), ("text", cut(t).into())]);
    obj([
        ("content", Json::Arr(texts.iter().map(item).collect())),
        ("isError", Json::Bool(error)),
    ])
}

/// The text, cut in its middle when too long.
fn cut(text: &str) -> String {
    if text.len() <= MAX_TEXT {
        return text.to_string();
    }
    let mut head = MAX_TEXT * 2 / 3;
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    let mut tail = text.len() - MAX_TEXT / 3;
    while !text.is_char_boundary(tail) {
        tail += 1;
    }
    format!(
        "{}\n... ({} bytes left out: narrow the request) ...\n{}",
        &text[..head],
        tail - head,
        &text[tail..]
    )
}

fn docs(args: &Json) -> Result<(String, bool), String> {
    match args.get("topic").as_str() {
        None | Some("") => {
            let mut t = String::from("topics:\n");
            for (name, title, _) in DOCS {
                t.push_str(&format!("  {name:<16} {title}\n"));
            }
            Ok((t, false))
        }
        Some(topic) => DOCS
            .iter()
            .find(|(n, _, _)| *n == topic)
            .map(|(_, _, text)| ((*text).to_string(), false))
            .ok_or_else(|| format!("no topic `{topic}` (call without a topic to list them)")),
    }
}

pub(crate) fn resources() -> Json {
    Json::Arr(
        DOCS.iter()
            .map(|(name, title, text)| {
                obj([
                    ("uri", format!("overrust://docs/{name}").into()),
                    ("name", (*name).into()),
                    ("title", (*title).into()),
                    ("mimeType", "text/markdown".into()),
                    ("size", Json::Num(text.len() as f64)),
                ])
            })
            .collect(),
    )
}

pub(crate) fn read_resource(uri: &str) -> Option<&'static str> {
    let name = uri.strip_prefix("overrust://docs/")?;
    DOCS.iter().find(|(n, _, _)| *n == name).map(|(_, _, t)| *t)
}

/// A stateless tool as a command line.
struct CommandLine {
    cmd: &'static str,
    /// Input keys (`path`, or `a` and `b`).
    files: &'static [&'static str],
    /// The input goes on stdin (`fmt -`).
    stdin: bool,
    flags: Vec<String>,
    /// What a non-zero exit means, said to the agent.
    failure: &'static str,
    /// A non-zero exit is a tool error (else a result to read).
    failure_is_error: bool,
}

fn flag(flags: &mut Vec<String>, args: &Json, key: &str, name: &str) {
    if args.get(key).as_bool() == Some(true) {
        flags.push(name.into());
    }
}

fn value(flags: &mut Vec<String>, args: &Json, key: &str, name: &str) {
    let v = args.get(key);
    let text = match v {
        Json::Str(s) => s.clone(),
        Json::Num(n) => n.to_string(),
        _ => return,
    };
    flags.push(name.into());
    flags.push(text);
}

fn command_line(name: &str, args: &Json) -> Option<Result<CommandLine, String>> {
    let mut flags = vec!["--color".to_string(), "never".to_string()];
    let cl = |cmd, failure, error| CommandLine {
        cmd,
        files: &["path"],
        stdin: false,
        flags: Vec::new(),
        failure,
        failure_is_error: error,
    };
    let mut c = match name {
        "overrust_check" => cl("check", "the program has errors", false),
        "overrust_compile" => cl("compile", "the program does not compile", false),
        "overrust_stats" => cl("stats", "the program does not compile", false),
        "overrust_analyze" => cl("analyze", "findings at or above --deny", false),
        "overrust_test" => cl("test", "a test failed or did not compile", false),
        "overrust_simulate" => cl("simulate", "the run failed", false),
        "overrust_cost" => cl("cost", "the run failed", false),
        "overrust_explain" => cl("explain", "the program does not compile", false),
        "overrust_trace" => cl("trace", "the program could not be traced", false),
        "overrust_decompile" => cl("decompile", "the text could not be read", false),
        "overrust_format" => CommandLine {
            stdin: true,
            ..cl("fmt", "the source could not be formatted", false)
        },
        "overrust_compare" => CommandLine {
            files: &["a", "b"],
            ..cl("compare", "the programs behave differently", false)
        },
        _ => return None,
    };
    match name {
        "overrust_compile" => {
            flag(&mut flags, args, "no_opt", "--no-opt");
            flag(&mut flags, args, "portable", "--portable");
            value(&mut flags, args, "test", "--test");
        }
        "overrust_check" | "overrust_stats" | "overrust_explain" => {
            flag(&mut flags, args, "no_opt", "--no-opt");
            if name == "overrust_stats" {
                flag(&mut flags, args, "optimise", "--optimise");
            }
        }
        "overrust_analyze" => {
            flag(&mut flags, args, "simulate", "--simulate");
            flag(&mut flags, args, "all", "--all");
            value(&mut flags, args, "seconds", "--seconds");
        }
        "overrust_test" => {
            value(&mut flags, args, "filter", "--filter");
            value(&mut flags, args, "seed", "--seed");
            flag(&mut flags, args, "ignored", "--ignored");
        }
        "overrust_simulate" | "overrust_cost" => {
            value(&mut flags, args, "seconds", "--seconds");
            value(&mut flags, args, "test", "--test");
            if name == "overrust_cost" {
                flag(&mut flags, args, "optimise", "--optimise");
            }
            if name == "overrust_simulate" {
                value(&mut flags, args, "scenario", "--scenario");
                flag(&mut flags, args, "json", "--json");
                value(&mut flags, args, "limit", "--limit");
            }
        }
        "overrust_compare" => {
            value(&mut flags, args, "seconds", "--seconds");
        }
        "overrust_trace" => {
            flags.clear();
            value(&mut flags, args, "test", "--test");
            value(&mut flags, args, "seconds", "--seconds");
            value(&mut flags, args, "seed", "--seed");
            for (key, name) in [("rule", "--rule"), ("line", "--line"), ("var", "--var")] {
                match args.get(key) {
                    Json::Arr(list) => {
                        for v in list.iter().filter_map(Json::as_str) {
                            flags.push(name.into());
                            flags.push(v.into());
                        }
                    }
                    _ => value(&mut flags, args, key, name),
                }
            }
            flag(&mut flags, args, "values", "--values");
            flag(&mut flags, args, "summary", "--summary");
            flag(&mut flags, args, "json", "--message-format");
            if flags.last().is_some_and(|f| f == "--message-format") {
                flags.push("json".into());
            }
            value(&mut flags, args, "from", "--from");
            let limit = args
                .get("limit")
                .as_u32()
                .unwrap_or(TRACE_LIMIT)
                .min(TRACE_MAX);
            flags.push("--limit".into());
            flags.push(limit.to_string());
        }
        "overrust_format" | "overrust_decompile" => flags.clear(),
        _ => {}
    }
    if matches!(name, "overrust_compare") {
        flags.retain(|f| f != "--color" && f != "never");
    }
    c.flags = flags;
    Some(Ok(c))
}

/// Every tool, as `tools/list` describes it.
pub(crate) fn list() -> Json {
    let path = || {
        [
            (
                "path",
                obj([
                    ("type", "string".into()),
                    (
                        "description",
                        "A source file (.ovr), Workshop text (.ow) or OverPy (.opy)".into(),
                    ),
                ]),
            ),
            (
                "source",
                obj([
                    ("type", "string".into()),
                    (
                        "description",
                        "The program's text, instead of `path`".into(),
                    ),
                ]),
            ),
            (
                "file_name",
                obj([
                    ("type", "string".into()),
                    (
                        "description",
                        "With `source`: a name such as main.ovr or mode.txt that settles whether the text is OverRust or Workshop text (letters, digits, `_`, `-`, `.`)".into(),
                    ),
                ]),
            ),
        ]
    };
    let s = |d: &str| obj([("type", "string".into()), ("description", d.into())]);
    let n = |d: &str| obj([("type", "number".into()), ("description", d.into())]);
    let b = |d: &str| obj([("type", "boolean".into()), ("description", d.into())]);
    let arr = |d: &str| {
        obj([
            ("type", "array".into()),
            ("items", obj([("type", "string".into())])),
            ("description", d.into()),
        ])
    };
    let tool = |name: &str,
                title: &str,
                desc: &str,
                props: Vec<(&str, Json)>,
                req: &[&str],
                read_only: bool| {
        let mut p: Vec<(String, Json)> = path()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        if name == "overrust_compare"
            || name.starts_with("overrust_debug_c")
            || name == "overrust_debug_stop"
            || name == "overrust_docs"
        {
            p.clear();
        }
        p.extend(props.into_iter().map(|(k, v)| (k.to_string(), v)));
        obj([
            ("name", name.into()),
            ("title", title.into()),
            ("description", desc.into()),
            (
                "inputSchema",
                obj([
                    ("type", "object".into()),
                    ("properties", Json::Obj(p)),
                    (
                        "required",
                        Json::Arr(req.iter().map(|r| (*r).into()).collect()),
                    ),
                ]),
            ),
            (
                "annotations",
                obj([
                    ("readOnlyHint", Json::Bool(read_only)),
                    ("openWorldHint", Json::Bool(false)),
                ]),
            ),
        ])
    };
    Json::Arr(vec![
        tool(
            "overrust_check",
            "Check",
            "Compile without output and report every diagnostic (errors, warnings, static analysis), with the source lines they point at. Run after every edit.",
            vec![("no_opt", b("Check the unoptimised build"))],
            &[],
            true,
        ),
        tool(
            "overrust_compile",
            "Compile",
            "Compile to Workshop text, ready to paste into the game (Workshop > Paste Rule Set). Diagnostics follow the text.",
            vec![
                ("no_opt", b("Do not optimise")),
                ("portable", b("Output other Workshop tools also read")),
                (
                    "test",
                    s("Compile this #[test] function in as a final rule"),
                ),
            ],
            &[],
            true,
        ),
        tool(
            "overrust_stats",
            "Element counts",
            "Report the resources a program consumes: element counts (the game's size limit), rules, conditions, actions, variables and subroutines declared and used, strings. Workshop text (.ow, or text that is Workshop text) is counted exactly as written, without optimising it; `optimise` reports what the optimiser makes of it instead. OverRust and OverPy source is compiled and its output counted. The first line, `mode`, says which: `as written`, `after optimisation` or `compiled`.",
            vec![(
                "optimise",
                b("For Workshop text: count it after the optimiser instead of as written"),
            )],
            &[],
            true,
        ),
        tool(
            "overrust_analyze",
            "Static analysis",
            "Find server crashes (too many actions per tick), infinite loops, leaked effects and texts, races and other hazards. `simulate` also runs the program in simulated games.",
            vec![
                ("simulate", b("Also run simulated games (W0650-W0654)")),
                ("all", b("Include findings of low confidence")),
                ("seconds", n("Seconds each simulated game runs")),
            ],
            &[],
            true,
        ),
        tool(
            "overrust_test",
            "Run tests",
            "Run the program's #[test] functions in the simulator. A failure names the failed assert's line and the last actions before it.",
            vec![
                ("filter", s("Run the tests whose names contain this")),
                ("seed", n("The random seed of every test")),
                ("ignored", b("Run #[ignore] tests too")),
            ],
            &[],
            true,
        ),
        tool(
            "overrust_simulate",
            "Simulate",
            "Run the program in the simulator and list what it does to the game (messages, effects, damage...), each with its source line, then the work it took (and a WARNING when a simulator cap cut the run short).",
            vec![
                ("seconds", n("Seconds of game (default 10)")),
                ("test", s("Run this #[test] build instead")),
                (
                    "scenario",
                    s(
                        "One world: skirmish, duel, full, brawl or bots (default: the plain world of four players, without deaths)",
                    ),
                ),
                (
                    "json",
                    b(
                        "The result as one JSON object (schema 2; `clipped` says whether a simulator cap cut the run short)",
                    ),
                ),
                (
                    "limit",
                    n(
                        "With `json`: at most this many effects are listed (`effects_total` counts all)",
                    ),
                ),
            ],
            &[],
            true,
        ),
        tool(
            "overrust_cost",
            "Profile",
            "Profile elements, simulated work per rule and server load: where the program spends its budget. A scenario a simulator cap cut short is flagged (WARNING: clipped; `clipped` in the JSON): its work figures are the cap's, not comparable.",
            vec![
                ("seconds", n("Seconds of game (default 60)")),
                ("test", s("Profile this #[test] build instead")),
                (
                    "optimise",
                    b("For Workshop text: profile it after the optimiser instead of as written"),
                ),
            ],
            &[],
            true,
        ),
        tool(
            "overrust_explain",
            "Explain optimisation",
            "Show what optimisation saved or spent on each source line.",
            vec![("no_opt", b("Compare against the unoptimised build"))],
            &[],
            true,
        ),
        tool(
            "overrust_trace",
            "Trace a run",
            "Record what a run does: each action with its source line and thread, each variable change (`var`), thread starts and ends; or with `summary`, where the work went (actions per line, per thread). Filter with rule/line/var/from to keep the result small.",
            vec![
                ("test", s("Trace this #[test] function, in the test world")),
                ("seconds", n("Seconds of game (default 60)")),
                ("seed", n("Random seed")),
                (
                    "rule",
                    arr("Only threads of rules whose name contains one of these"),
                ),
                (
                    "line",
                    arr("Only actions with a frame on one of these lines (FILE:LINE or LINE)"),
                ),
                ("var", arr("Variable changes to show (`*` for all)")),
                ("values", b("Show each action's argument values")),
                ("summary", b("Counts instead of entries")),
                ("from", n("Start at this many seconds")),
                ("limit", n("At most this many entries (default 400)")),
                ("json", b("JSON instead of text")),
            ],
            &[],
            true,
        ),
        tool(
            "overrust_format",
            "Format",
            "Format OverRust source; returns the formatted text (the file is not changed).",
            vec![],
            &[],
            true,
        ),
        tool(
            "overrust_decompile",
            "Decompile",
            "Turn Workshop text (as copied from the game) into OverRust source.",
            vec![],
            &[],
            true,
        ),
        tool(
            "overrust_compare",
            "Compare behaviour",
            "Run two programs in the simulator in several scenarios and report the first difference in what they do (e.g. before and after a refactor).",
            vec![
                ("a", s("The first program's file")),
                ("a_source", s("Or its text")),
                ("b", s("The second program's file")),
                ("b_source", s("Or its text")),
                ("seconds", n("Seconds each scenario runs")),
                (
                    "file_name",
                    s(
                        "With `a_source`/`b_source`: a name such as main.ovr that settles OverRust or Workshop text",
                    ),
                ),
            ],
            &[],
            true,
        ),
        tool(
            "overrust_debug_start",
            "Start debugging",
            "Start a debugging session: the program runs in the simulator until a breakpoint, a watched variable's change, a crash or a failed assert, and stops there. Returns the session number and where it stopped. Then use overrust_debug_command.",
            vec![
                ("test", s("Debug this #[test] function, in the test world")),
                ("seconds", n("Seconds of game (default 60)")),
                ("seed", n("Random seed")),
                (
                    "breakpoints",
                    arr("Breakpoints: \"LINE\", \"FILE:LINE\", or \"LINE if CONDITION\""),
                ),
                ("watch", arr("Variables to stop on when they change")),
                ("stop_on_entry", b("Stop before the first action")),
                ("optimize", b("Debug the optimised build (default true)")),
            ],
            &[],
            false,
        ),
        tool(
            "overrust_debug_command",
            "Debugger command",
            "Run debugger commands in a session: continue, next, step, finish, back (the previous line), rc (back to the previous breakpoint), goto N, restart, print EXPR, set NAME = EXPR, locals, globals, event, action, players, stack, threads, effects [N], list, break FILE:LINE [if COND], log FILE:LINE MESSAGE, delete, watch EXPR, catch KINDS, quit.",
            vec![
                ("session", n("The session number")),
                ("command", s("One command")),
                ("commands", arr("Several commands, run in order")),
            ],
            &["session"],
            false,
        ),
        tool(
            "overrust_debug_stop",
            "Stop debugging",
            "End a debugging session.",
            vec![("session", n("The session number"))],
            &["session"],
            false,
        ),
        tool(
            "overrust_docs",
            "Documentation",
            "OverRust's documentation: the language, tests, debugging, every diagnostic, and the Workshop reference. Without a topic, lists the topics.",
            vec![(
                "topic",
                s(
                    "language, getting-started, testing, debugging, diagnostics, source-maps, actions, values or constants",
                ),
            )],
            &[],
            true,
        ),
    ])
}
