//! How long the language server takes to publish diagnostics after an edit,
//! measured over stdio against a real `overrust lsp` process (build it with
//! `--release`), and what typing costs it.
//!
//! ```text
//! cargo build --release -p overrust-cli -p overrust-lsp --examples
//! target/release/examples/edit_latency target/release/overrust FILE [N]
//! ```
//!
//! For each kind of edit (a syntax error; a checking error, an unknown
//! name), `N` times: the time from `didChange` to the `publishDiagnostics`
//! for that version, median and p90. Then 20 characters typed at 50 ms
//! intervals into the same place: the server's total check time (it reports
//! each check on standard error when `OVERRUST_LSP_TRACE` is set), the
//! number of checks, and the time from the last key to the final answer.

use overrust_lsp::json::{Json, obj, parse};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

const URI: &str = "untitled:latency.ovr";
const KEYS: usize = 20;
const KEY_INTERVAL: Duration = Duration::from_millis(50);
/// Quiet time that means the server has finished everything it was going to
/// publish for an edit.
const SETTLE: Duration = Duration::from_millis(500);

struct Client {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    msgs: Receiver<(Instant, Json)>,
    trace: Receiver<(String, f64)>,
    version: u32,
}

fn frame(m: &Json) -> String {
    let b = m.to_string();
    format!("Content-Length: {}\r\n\r\n{b}", b.len())
}

fn read_frame(r: &mut impl BufRead) -> Option<String> {
    let mut len = 0usize;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    String::from_utf8(body).ok()
}

impl Client {
    fn start(bin: &str) -> Client {
        let mut child = Command::new(bin)
            .arg("lsp")
            .env("OVERRUST_LSP_TRACE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("cannot start the server");
        let stdin = child.stdin.take().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let err = BufReader::new(child.stderr.take().unwrap());
        let (tx, msgs) = channel();
        std::thread::spawn(move || {
            while let Some(body) = read_frame(&mut out) {
                if let Ok(m) = parse(&body) {
                    let _ = tx.send((Instant::now(), m));
                }
            }
        });
        let (ttx, trace) = channel();
        std::thread::spawn(move || {
            for line in err.lines().map_while(Result::ok) {
                let Some(rest) = line
                    .strip_prefix("overrust-lsp: ")
                    .and_then(|r| r.strip_suffix(" ms"))
                else {
                    continue;
                };
                if let Some((kind, ms)) = rest.rsplit_once(' ')
                    && let Ok(ms) = ms.parse::<f64>()
                {
                    let _ = ttx.send((kind.to_string(), ms));
                }
            }
        });
        let mut c = Client {
            child,
            stdin,
            msgs,
            trace,
            version: 0,
        };
        c.send(Some(0), "initialize", obj([]));
        c
    }

    fn send(&mut self, id: Option<u32>, method: &str, params: Json) {
        let mut kv = vec![("jsonrpc".to_string(), Json::from("2.0"))];
        if let Some(i) = id {
            kv.push(("id".into(), i.into()));
        }
        kv.push(("method".into(), method.into()));
        kv.push(("params".into(), params));
        let f = frame(&Json::Obj(kv));
        self.stdin.write_all(f.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
    }

    fn open(&mut self, text: &str) {
        self.version = 1;
        let doc = obj([
            ("uri", URI.into()),
            ("version", 1u32.into()),
            ("text", text.into()),
        ]);
        self.send(None, "textDocument/didOpen", obj([("textDocument", doc)]));
    }

    /// Replaces the document's text; returns the new version and when it was
    /// sent.
    fn change(&mut self, text: &str) -> (u32, Instant) {
        self.version += 1;
        let params = obj([
            (
                "textDocument",
                obj([("uri", URI.into()), ("version", self.version.into())]),
            ),
            (
                "contentChanges",
                Json::Arr(vec![obj([("text", text.into())])]),
            ),
        ]);
        let at = Instant::now();
        self.send(None, "textDocument/didChange", params);
        (self.version, at)
    }

    /// Waits for the diagnostics of `version`; returns when they arrived and
    /// how many there were.
    fn wait_for(&self, version: u32) -> (Instant, usize) {
        loop {
            let (t, m) = self
                .msgs
                .recv_timeout(Duration::from_secs(30))
                .expect("no diagnostics for the edit");
            if m.get("method").as_str() == Some("textDocument/publishDiagnostics")
                && m.at(&["params", "version"]).as_u32() == Some(version)
            {
                return (t, m.at(&["params", "diagnostics"]).as_arr().len());
            }
        }
    }

    /// Waits until the server has been quiet for [`SETTLE`]; returns the
    /// diagnostics count of the last publication, if any.
    fn settle(&self) -> Option<usize> {
        let mut last = None;
        loop {
            match self.msgs.recv_timeout(SETTLE) {
                Ok((_, m)) => {
                    if m.get("method").as_str() == Some("textDocument/publishDiagnostics") {
                        last = Some(m.at(&["params", "diagnostics"]).as_arr().len());
                    }
                }
                Err(RecvTimeoutError::Timeout) => return last,
                Err(RecvTimeoutError::Disconnected) => panic!("the server has gone"),
            }
        }
    }

    fn drain_trace(&self) -> Vec<(String, f64)> {
        // The trace line follows the check by a moment.
        std::thread::sleep(Duration::from_millis(50));
        self.trace.try_iter().collect()
    }
}

/// The edit site: the byte range of the right-hand side of an assignment in
/// the second half of the text.
fn site(text: &str) -> (usize, usize) {
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if pos > text.len() / 2
            && line.starts_with(' ')
            && !t.starts_with("let ")
            && !t.starts_with("//")
            && t.trim_end().ends_with(';')
            && let Some(eq) = line.find(" = ")
        {
            let lo = pos + eq + 3;
            let hi = pos + line.trim_end().len() - 1;
            if lo < hi {
                return (lo, hi);
            }
        }
        pos += line.len();
    }
    panic!("no assignment to edit");
}

fn with_rhs(text: &str, (lo, hi): (usize, usize), rhs: &str) -> String {
    format!("{}{rhs}{}", &text[..lo], &text[hi..])
}

fn stats(mut v: Vec<f64>) -> (f64, f64) {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v[((v.len() as f64 * q).ceil() as usize).clamp(1, v.len()) - 1];
    (at(0.5), at(0.9))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let bin = args.next().expect("usage: edit_latency OVERRUST FILE [N]");
    let path = args.next().expect("usage: edit_latency OVERRUST FILE [N]");
    let n: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(20);
    let text = std::fs::read_to_string(&path).unwrap();
    let at = site(&text);

    let mut c = Client::start(&bin);
    c.open(&text);
    let base = c.settle().expect("no diagnostics for the open");
    println!("{path}: {} bytes, {base} diagnostics as opened", text.len());

    for (kind, rhs) in [("syntax edit  ", ""), ("semantic edit", "nope_name")] {
        let bad = with_rhs(&text, at, rhs);
        let mut ms = Vec::new();
        let mut fixes = Vec::new();
        let mut found = 0;
        for _ in 0..n {
            let (v, sent) = c.change(&bad);
            let (got, count) = c.wait_for(v);
            ms.push(got.duration_since(sent).as_secs_f64() * 1000.0);
            found = count;
            c.settle();
            // Undoing the edit: the answer is the program's own diagnostics.
            let (v, sent) = c.change(&text);
            let (got, _) = c.wait_for(v);
            fixes.push(got.duration_since(sent).as_secs_f64() * 1000.0);
            c.settle();
        }
        let (med, p90) = stats(ms);
        let (fmed, fp90) = stats(fixes);
        println!(
            "{kind}: median {med:7.1} ms   p90 {p90:7.1} ms   ({found} diagnostics, {n} edits); undoing it: median {fmed:.1} ms   p90 {fp90:.1} ms"
        );
    }

    // Typing: the name grows a letter at a time.
    c.drain_trace();
    let name = "nope_name_typed_slowly";
    let mut last = None;
    for i in 1..=KEYS {
        let typed = with_rhs(&text, at, &name[..i.min(name.len())]);
        last = Some(c.change(&typed));
        std::thread::sleep(KEY_INTERVAL);
    }
    let (v, sent_last) = last.unwrap();
    let (got, count) = c.wait_for(v);
    let after_last = got.saturating_duration_since(sent_last).as_secs_f64() * 1000.0;
    c.settle();
    let work = c.drain_trace();
    let sum = |kind: &str| -> (usize, f64) {
        let v: Vec<f64> = work
            .iter()
            .filter(|(k, _)| k == kind)
            .map(|(_, m)| *m)
            .collect();
        (v.len(), v.iter().sum())
    };
    let (checks, check_ms) = sum("check");
    let (_, syntax_ms) = sum("syntax");
    let (_, json_ms) = sum("json");
    let (_, store_ms) = sum("store");
    let total = check_ms + syntax_ms + json_ms + store_ms;
    println!(
        "typing {KEYS} keys at {} ms: {checks} full checks, {check_ms:.1} ms of checking; all work {total:.1} ms ({:.2} ms per key: checks {check_ms:.1}, syntax {syntax_ms:.1}, json {json_ms:.1}, store {store_ms:.1}); final answer {after_last:.1} ms after the last key ({count} diagnostics)",
        KEY_INTERVAL.as_millis(),
        total / KEYS as f64,
    );
    c.send(Some(99), "shutdown", Json::Null);
    c.send(None, "exit", Json::Null);
    let _ = c.child.wait();
}
