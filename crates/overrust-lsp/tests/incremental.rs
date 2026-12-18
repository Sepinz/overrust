//! Semantic diagnostics without the wait: the first change after a pause is
//! checked at once, a burst of changes is checked once more when it ends,
//! and whatever the changes were, what stays on screen is the diagnostics of
//! the last text, as `overrust check` reports them.
//!
//! These run the server in real time, on a pipe that stays open.

mod common;

use common::{scratch, uri};
use overrust_compiler::{Options, analysis::Level, compile_str};
use overrust_json::{Json, obj, parse};
use overrust_lsp::Config;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Shared(Arc<Mutex<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What the server published: the file, the version of its text, and the
/// diagnostics.
type Published = (String, Option<u32>, Vec<Json>);

/// A client that talks to a running server as it goes.
struct Live {
    tx: std::io::PipeWriter,
    out: Arc<Mutex<Vec<u8>>>,
    server: std::thread::JoinHandle<bool>,
}

impl Live {
    fn start(debounce: Duration) -> Live {
        Live::start_slow(debounce, Duration::ZERO, Arc::new(AtomicUsize::new(0)))
    }

    /// A server whose every check takes `delay` longer, counting the checks
    /// in `checks`.
    fn start_slow(debounce: Duration, delay: Duration, checks: Arc<AtomicUsize>) -> Live {
        let (rx, tx) = std::io::pipe().unwrap();
        let out = Arc::new(Mutex::new(Vec::new()));
        let sink = Shared(out.clone());
        let server = std::thread::spawn(move || {
            let config = Config {
                debounce,
                hook: Some(Box::new(move |m| {
                    if m == "publishDiagnostics" {
                        checks.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(delay);
                    }
                })),
                ..Config::default()
            };
            overrust_lsp::run_configured(std::io::BufReader::new(rx), sink, None, config).unwrap()
        });
        let mut l = Live { tx, out, server };
        l.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("id", 1u32.into()),
            ("method", "initialize".into()),
            ("params", obj([("capabilities", obj([]))])),
        ]));
        l
    }

    fn send(&mut self, m: &Json) {
        self.tx.write_all(common::frame(m).as_bytes()).unwrap();
    }

    fn notify(&mut self, method: &str, params: Json) {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("method", method.into()),
            ("params", params),
        ]));
    }

    fn open(&mut self, uri: &str, text: &str, version: u32) {
        let doc = obj([
            ("uri", uri.into()),
            ("languageId", "overrust".into()),
            ("version", version.into()),
            ("text", text.into()),
        ]);
        self.notify("textDocument/didOpen", obj([("textDocument", doc)]));
    }

    fn change(&mut self, uri: &str, text: &str, version: u32) {
        self.notify(
            "textDocument/didChange",
            obj([
                (
                    "textDocument",
                    obj([("uri", uri.into()), ("version", version.into())]),
                ),
                (
                    "contentChanges",
                    Json::Arr(vec![obj([("text", text.into())])]),
                ),
            ]),
        );
    }

    /// A request about the document, which keeps the change before it from
    /// being dropped as superseded.
    fn notify_request(&mut self, uri: &str) {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("id", 7u32.into()),
            ("method", "textDocument/documentSymbol".into()),
            (
                "params",
                obj([("textDocument", obj([("uri", uri.into())]))]),
            ),
        ]));
    }

    fn close(&mut self, uri: &str) {
        self.notify(
            "textDocument/didClose",
            obj([("textDocument", obj([("uri", uri.into())]))]),
        );
    }

    /// Everything published so far, in order (a frame still being written is
    /// left out).
    fn published(&self) -> Vec<Published> {
        let bytes = self.out.lock().unwrap().clone();
        let s = String::from_utf8_lossy(&bytes);
        let mut rest: &str = &s;
        let mut list = Vec::new();
        while let Some(i) = rest.find("Content-Length: ") {
            let after = &rest[i + 16..];
            let Some((n, body)) = after.split_once("\r\n\r\n") else {
                break;
            };
            let n: usize = n.trim().parse().unwrap();
            if body.len() < n {
                break;
            }
            let m = parse(&body[..n]).unwrap();
            rest = &body[n..];
            if m.get("method").as_str() == Some("textDocument/publishDiagnostics") {
                list.push((
                    m.at(&["params", "uri"]).as_str().unwrap().to_string(),
                    m.at(&["params", "version"]).as_u32(),
                    m.at(&["params", "diagnostics"]).as_arr().to_vec(),
                ));
            }
        }
        list
    }

    /// The first publication for `uri` with `version`, within `within`.
    fn wait_for(&self, uri: &str, version: u32, within: Duration) -> Option<Vec<Json>> {
        let start = Instant::now();
        loop {
            if let Some(p) = self
                .published()
                .into_iter()
                .find(|p| p.0 == uri && p.1 == Some(version))
            {
                return Some(p.2);
            }
            if start.elapsed() > within {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Waits until nothing has been published for `quiet`.
    fn settle(&self, quiet: Duration) -> Vec<Published> {
        let mut seen = self.published().len();
        let mut since = Instant::now();
        let start = Instant::now();
        while since.elapsed() < quiet && start.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(10));
            let now = self.published().len();
            if now != seen {
                seen = now;
                since = Instant::now();
            }
        }
        self.published()
    }

    /// Ends the session; what waited for a quiet moment is dropped or done
    /// at once, as the server decides.
    fn finish(mut self) -> Vec<Published> {
        self.send(&obj([
            ("jsonrpc", "2.0".into()),
            ("id", 99u32.into()),
            ("method", "shutdown".into()),
        ]));
        self.notify("exit", Json::Null);
        let Live { tx, out, server } = self;
        drop(tx);
        assert!(server.join().unwrap());
        let live = Live {
            tx: std::io::pipe().unwrap().1,
            out,
            server: std::thread::spawn(|| true),
        };
        live.published()
    }
}

/// What `overrust check` reports for `text`: code and message of each
/// diagnostic (the editor's diagnostics are the same compile, with the
/// heuristic findings).
fn expected(text: &str) -> Vec<(String, String)> {
    let o = Options {
        analysis: Level::All,
        ..Options::default()
    };
    let (c, _) = compile_str("x.ovr", text, o);
    let mut v: Vec<(String, String)> = c
        .diags
        .list
        .iter()
        .map(|d| (d.code.to_string(), d.message.clone()))
        .collect();
    v.sort();
    v
}

/// Whether `got` (the editor's diagnostics) are those of `overrust check`.
fn same_as_check(got: &[Json], text: &str) -> bool {
    let want = expected(text);
    let mut have: Vec<(String, String)> = got
        .iter()
        .map(|d| {
            (
                d.get("code").as_str().unwrap_or("").to_string(),
                d.get("message").as_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    have.sort();
    // The editor appends the label, notes and help to the message.
    have.len() == want.len()
        && have
            .iter()
            .zip(&want)
            .all(|(h, w)| h.0 == w.0 && h.1.starts_with(&w.1))
}

/// A program of `n` rules, the first of which is written by `first`.
fn program(n: usize, first: &str) -> String {
    let mut s = String::from("global x: Number = 0;\n");
    s.push_str(&format!("rule \"R0\" {{ {first} }}\n"));
    for i in 1..n {
        s.push_str(&format!("rule \"R{i}\" {{ x = {i}; wait(1); }}\n"));
    }
    s
}

const GOOD: &str = "x = 1;";
const SYNTAX: &str = "x = ;";
const SEMANTIC: &str = "x = nope;";
const TWO: &str = "x = nope; x = also_nope;";
const WARNED: &str = "loop { x += 1; }";
const KINDS: [&str; 5] = [GOOD, SYNTAX, SEMANTIC, TWO, WARNED];

#[test]
fn the_first_change_after_a_pause_is_checked_at_once() {
    let d = scratch("lead");
    let u = uri(&d, "a.ovr");
    // A small program waits a quarter of the debounce: 4 s.
    let mut l = Live::start(Duration::from_secs(16));
    l.open(&u, &program(3, GOOD), 1);
    assert!(l.wait_for(&u, 1, Duration::from_secs(10)).is_some());
    std::thread::sleep(Duration::from_millis(4300));
    let text = program(3, SEMANTIC);
    l.change(&u, &text, 2);
    let got = l
        .wait_for(&u, 2, Duration::from_secs(3))
        .expect("the change after a pause waited for the debounce");
    assert!(same_as_check(&got, &text), "{got:?}");
    // The next change comes at once, as typing does: it waits.
    let fixed = program(3, GOOD);
    l.change(&u, &fixed, 3);
    assert!(l.wait_for(&u, 3, Duration::from_millis(600)).is_none());
    // The session's end does what waits.
    let all = l.finish();
    let last = all.iter().rfind(|p| p.0 == u).unwrap();
    assert_eq!(last.1, Some(3));
    assert!(same_as_check(&last.2, &fixed));
}

#[test]
fn a_syntax_error_after_a_pause_is_published_at_once() {
    let d = scratch("lead-syntax");
    let u = uri(&d, "s.ovr");
    let mut l = Live::start(Duration::from_secs(16));
    l.open(&u, &program(3, GOOD), 1);
    assert!(l.wait_for(&u, 1, Duration::from_secs(10)).is_some());
    std::thread::sleep(Duration::from_millis(4300));
    let text = program(3, SYNTAX);
    l.change(&u, &text, 2);
    let got = l.wait_for(&u, 2, Duration::from_secs(3)).unwrap();
    assert!(same_as_check(&got, &text), "{got:?}");
    // The check that follows the debounce says the same.
    let all = l.finish();
    for p in all.iter().filter(|p| p.1 == Some(2)) {
        assert!(same_as_check(&p.2, &text), "{:?}", p.2);
    }
}

/// The text of edit `k`: a program of 30 rules, the first written as one of
/// the kinds, chosen by a fixed pseudo-random sequence.
fn edit(k: u32) -> (String, u32) {
    let mut x = k.wrapping_mul(2_654_435_761).wrapping_add(12345);
    x ^= x >> 13;
    let kind = (x % KINDS.len() as u32) as usize;
    (program(30, KINDS[kind]), kind as u32)
}

#[test]
fn rapid_edits_end_with_the_diagnostics_of_the_last_text() {
    // Each run ends on another kind of text, after 60 edits 2 ms apart (a
    // typist's burst, faster) and short pauses between groups of them.
    for (last, kind) in KINDS.iter().enumerate() {
        let d = scratch(&format!("rapid{last}"));
        let u = uri(&d, "r.ovr");
        // A pause of 100 ms (a quarter of 400) starts a burst; 2 ms
        // sleeps, even at the timer's 15 ms, stay well inside one.
        let mut l = Live::start(Duration::from_millis(400));
        l.open(&u, &program(30, GOOD), 1);
        let mut version = 1;
        for k in 0..60 {
            version += 1;
            let text = edit(k + last as u32 * 7).0;
            l.change(&u, &text, version);
            std::thread::sleep(Duration::from_millis(if k % 15 == 14 { 180 } else { 2 }));
        }
        version += 1;
        let text = program(30, kind);
        l.change(&u, &text, version);
        // The answer for the last text first (a check may wait up to the
        // 400 ms debounce, and run long on a loaded machine), then any
        // late answer for an older text.
        assert!(
            l.wait_for(&u, version, Duration::from_secs(20)).is_some(),
            "kind {last}: no answer for the last text"
        );
        let all = l.settle(Duration::from_millis(400));
        let mine: Vec<&Published> = all.iter().filter(|p| p.0 == u).collect();
        let final_one = mine.last().unwrap();
        assert_eq!(final_one.1, Some(version), "kind {last}");
        assert!(
            same_as_check(&final_one.2, &text),
            "kind {last}: {:?}",
            final_one.2
        );
        // No answer for an older text comes after one for a newer.
        let versions: Vec<u32> = mine.iter().filter_map(|p| p.1).collect();
        assert!(versions.windows(2).all(|w| w[0] <= w[1]), "{versions:?}");
        l.finish();
    }
}

#[test]
fn a_change_checked_at_once_is_answered_for_its_own_version() {
    // Edits a pause apart, each answered, in order, for its own text.
    let d = scratch("versions");
    let u = uri(&d, "v.ovr");
    let mut l = Live::start(Duration::from_millis(80));
    l.open(&u, &program(5, GOOD), 1);
    assert!(l.wait_for(&u, 1, Duration::from_secs(10)).is_some());
    for (i, kind) in [SEMANTIC, GOOD, TWO, SYNTAX, WARNED].iter().enumerate() {
        std::thread::sleep(Duration::from_millis(150));
        let version = i as u32 + 2;
        let text = program(5, kind);
        l.change(&u, &text, version);
        l.wait_for(&u, version, Duration::from_secs(5))
            .unwrap_or_else(|| panic!("no answer for version {version}"));
        // What stays is the check's: a fixed syntax error does not bring
        // back the last check's diagnostics before it.
        let all = l.settle(Duration::from_millis(100));
        let first = all.iter().find(|p| p.1 == Some(version)).unwrap();
        assert!(same_as_check(&first.2, &text), "{kind}: {:?}", first.2);
    }
    l.finish();
}

#[test]
fn closing_a_document_after_a_checked_change_clears_its_diagnostics() {
    let d = scratch("close");
    let u = uri(&d, "c.ovr");
    let mut l = Live::start(Duration::from_millis(80));
    l.open(&u, &program(3, GOOD), 1);
    assert!(l.wait_for(&u, 1, Duration::from_secs(10)).is_some());
    std::thread::sleep(Duration::from_millis(150));
    l.change(&u, &program(3, SEMANTIC), 2);
    assert!(l.wait_for(&u, 2, Duration::from_secs(5)).is_some());
    l.change(&u, &program(3, TWO), 3);
    l.close(&u);
    let all = l.settle(Duration::from_millis(400));
    let last = all.iter().rfind(|p| p.0 == u).unwrap();
    assert!(last.2.is_empty(), "{:?}", last.2);
    // Nothing for the closed document follows.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(l.published().len(), all.len());
    l.finish();
}

#[test]
fn a_module_edited_after_a_pause_is_checked_at_once() {
    let d = scratch("modules");
    std::fs::write(d.join("main.ovr"), "mod util;\nrule \"R\" { bump(); }\n").unwrap();
    std::fs::write(d.join("util.ovr"), "pub fn bump() { wait(1); }\n").unwrap();
    let (um, uu) = (uri(&d, "main.ovr"), uri(&d, "util.ovr"));
    let mut l = Live::start(Duration::from_millis(100));
    l.open(&uu, "pub fn bump() { wait(1); }\n", 1);
    assert!(l.wait_for(&uu, 1, Duration::from_secs(10)).is_some());
    std::thread::sleep(Duration::from_millis(200));
    l.change(&uu, "pub fn bump() { wait(nope); }\n", 2);
    let got = l.wait_for(&uu, 2, Duration::from_secs(5)).unwrap();
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].get("message").as_str().unwrap().contains("nope"));
    // The program's other file has none, and is not named for this version.
    assert!(
        l.published()
            .iter()
            .filter(|p| p.0 == um)
            .all(|p| p.2.is_empty())
    );
    std::thread::sleep(Duration::from_millis(200));
    l.change(&uu, "pub fn bump() { wait(2); }\n", 3);
    let got = l.wait_for(&uu, 3, Duration::from_secs(5)).unwrap();
    assert!(got.is_empty(), "{got:?}");
    l.finish();
}

#[test]
fn a_burst_behind_a_slow_check_is_not_checked_at_every_change() {
    let d = scratch("slow");
    let u = uri(&d, "w.ovr");
    let checks = Arc::new(AtomicUsize::new(0));
    // A quarter of 200 ms is 50 ms; every check takes 150 ms.
    let mut l = Live::start_slow(
        Duration::from_millis(200),
        Duration::from_millis(150),
        checks.clone(),
    );
    l.open(&u, &program(3, GOOD), 1);
    assert!(l.wait_for(&u, 1, Duration::from_secs(10)).is_some());
    std::thread::sleep(Duration::from_millis(300));
    let before = checks.load(Ordering::SeqCst);
    // Ten changes, each with a request after it so none is dropped as
    // superseded: they queue up behind the first change's check.
    for v in 2..12 {
        l.change(&u, &program(3, if v % 2 == 0 { SEMANTIC } else { TWO }), v);
        l.notify_request(&u);
        std::thread::sleep(Duration::from_millis(5));
    }
    let last = program(3, SEMANTIC);
    l.change(&u, &last, 12);
    let all = l.settle(Duration::from_millis(800));
    let n = checks.load(Ordering::SeqCst) - before;
    assert!((1..=3).contains(&n), "{n} checks for one burst");
    let end = all.iter().rfind(|p| p.0 == u).unwrap();
    assert_eq!(end.1, Some(12));
    assert!(same_as_check(&end.2, &last));
    l.finish();
}
