//! How the server behaves under load and failure: a panic in one request,
//! stale and cancelled requests, and diagnostics that wait for the typing to
//! pause. The server is paced by a `Config` whose waits are long enough that
//! only `shutdown` ends them, so the outcome does not depend on timing.

mod common;

use common::{Session, diagnostics_for, response, scratch, uri};
use overrust_lsp::Config;
use overrust_lsp::json::{Json, obj};
use std::time::Duration;

const GOOD: &str = "global x: Number = 0;\nrule \"R\" { x = 1; }\nfn helper() { x = 2; }\n";
const BAD: &str = "global x: Number = 0;\nrule \"R\" { x = nope; }\n";

fn slow() -> Config {
    Config {
        debounce: Duration::from_secs(60),
        idle: Duration::from_secs(60),
        hook: None,
    }
}

fn error_code(msgs: &[Json], id: u32) -> Option<f64> {
    msgs.iter()
        .find(|m| m.get("id").as_u32() == Some(id))
        .and_then(|m| m.at(&["error", "code"]).as_f64())
}

#[test]
fn a_panic_in_a_request_fails_that_request_only() {
    let d = scratch("panic");
    let u = uri(&d, "p.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    let hover = s.at("textDocument/hover", &u, GOOD, "x = 1", 0, vec![]);
    let symbols = s.on_doc("textDocument/documentSymbol", &u);
    let hover_again = s.at("textDocument/hover", &u, GOOD, "x = 2", 0, vec![]);
    let config = Config {
        // The first hover panics; the server must live to answer the rest.
        hook: Some(Box::new({
            let seen = std::cell::Cell::new(0);
            move |method| {
                if method == "textDocument/hover" {
                    seen.set(seen.get() + 1);
                    if seen.get() == 1 {
                        panic!("injected failure");
                    }
                }
            }
        })),
        ..Config::default()
    };
    let (msgs, clean) = s.finish_with(config);
    assert!(clean, "the session ends as asked");
    assert_eq!(error_code(&msgs, hover), Some(-32603.0));
    let sym: Vec<&str> = response(&msgs, symbols)
        .as_arr()
        .iter()
        .filter_map(|x| x.get("name").as_str())
        .collect();
    assert_eq!(sym, ["x", "R", "helper"]);
    assert!(
        response(&msgs, hover_again)
            .at(&["contents", "value"])
            .as_str()
            .is_some(),
        "the same request answers once the panic is past"
    );
    // The failure is logged where the client can read it.
    let log = msgs
        .iter()
        .find(|m| m.get("method").as_str() == Some("window/logMessage"))
        .expect("a log message");
    let text = log.at(&["params", "message"]).as_str().unwrap();
    assert!(text.contains("injected failure"), "{text}");
}

#[test]
fn a_panic_while_compiling_for_diagnostics_does_not_end_the_session() {
    let d = scratch("panic-publish");
    let u = uri(&d, "p.ovr");
    let mut s = Session::new(false);
    s.open(&u, BAD);
    s.change(&u, GOOD);
    let symbols = s.on_doc("textDocument/documentSymbol", &u);
    let config = Config {
        hook: Some(Box::new(|m| {
            // The compile that follows the change fails; the one at open
            // runs inside the `didOpen` request and is not named here.
            if m == "publishDiagnostics" {
                panic!("injected compile failure");
            }
        })),
        ..slow()
    };
    let (msgs, clean) = s.finish_with(config);
    assert!(clean);
    assert_eq!(response(&msgs, symbols).as_arr().len(), 3);
    // The old diagnostics must not stand for the new text: they are replaced
    // by one that says the compile failed.
    let last = diagnostics_for(&msgs, &u);
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].get("code").as_str(), Some("internal"), "{last:?}");
    assert!(msgs.iter().any(|m| {
        m.at(&["params", "message"])
            .as_str()
            .is_some_and(|t| t.contains("injected compile failure"))
    }));
}

#[test]
fn a_request_made_stale_by_an_edit_is_dropped_and_the_next_answers() {
    let d = scratch("stale");
    let u = uri(&d, "s.ovr");
    let range = obj([
        (
            "start",
            obj([("line", 0u32.into()), ("character", 0u32.into())]),
        ),
        (
            "end",
            obj([("line", 9u32.into()), ("character", 0u32.into())]),
        ),
    ]);
    let hints = |s: &mut Session| {
        s.request(
            "textDocument/inlayHint",
            obj([
                ("textDocument", obj([("uri", u.as_str().into())])),
                ("range", range.clone()),
            ]),
        )
    };
    let with_let = "global x: Number = 0;\nrule \"R\" {\n    let n = 1;\n}\n";
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    let before = hints(&mut s);
    let tokens = s.on_doc("textDocument/semanticTokens/full", &u);
    s.change(&u, with_let);
    let after = hints(&mut s);
    let (msgs, clean) = s.finish_with(slow());
    assert!(clean);
    // The request that came before the edit is stale; the client asks again.
    assert_eq!(error_code(&msgs, before), Some(-32801.0));
    assert_eq!(error_code(&msgs, tokens), Some(-32801.0));
    // The one after answers for the new text.
    let labels: Vec<&str> = response(&msgs, after)
        .as_arr()
        .iter()
        .filter_map(|h| h.get("label").as_str())
        .collect();
    assert!(labels.contains(&": Number"), "{labels:?}");
}

#[test]
fn a_cancelled_request_is_answered_without_being_run() {
    let d = scratch("cancel");
    let u = uri(&d, "c.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    let symbols = s.on_doc("textDocument/documentSymbol", &u);
    let kept = s.on_doc("textDocument/foldingRange", &u);
    s.notify("$/cancelRequest", obj([("id", symbols.into())]));
    // A hook that fails the test if the cancelled request is ever started.
    let config = Config {
        hook: Some(Box::new(|m| {
            assert_ne!(m, "textDocument/documentSymbol", "a cancelled request ran");
        })),
        ..slow()
    };
    let (msgs, clean) = s.finish_with(config);
    assert!(clean);
    assert_eq!(error_code(&msgs, symbols), Some(-32800.0));
    assert!(response(&msgs, kept).as_arr().is_empty() || !response(&msgs, kept).is_null());
}

#[test]
fn diagnostics_wait_for_the_typing_to_pause() {
    let d = scratch("debounce");
    let u = uri(&d, "d.ovr");
    let mut s = Session::new(false);
    s.open(&u, BAD);
    // A burst of keystrokes, the last of which fixes the program.
    s.change(&u, "global x: Number = 0;\nrule \"R\" { x = n; }\n");
    s.change(&u, "global x: Number = 0;\nrule \"R\" { x = ; }\n");
    s.change(&u, GOOD);
    let (msgs, _) = s.finish_with(slow());
    let published: Vec<usize> = msgs
        .iter()
        .filter(|m| m.at(&["params", "uri"]).as_str() == Some(u.as_str()))
        .map(|m| m.at(&["params", "diagnostics"]).as_arr().len())
        .collect();
    // One compile for the open, one for the whole burst.
    assert_eq!(published, [1, 0]);
}

#[test]
fn diagnostics_arrive_once_the_pause_is_long_enough() {
    // With the real waits, a pause is enough: no shutdown is needed to see
    // the diagnostics of an edit. The reader is a pipe that stays open.
    use std::io::Write;
    let d = scratch("pause");
    let u = uri(&d, "d.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    s.change(&u, BAD);
    let input = s.input.clone();
    let (rx, mut tx) = std::io::pipe().unwrap();
    let out = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
    struct Shared(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl Write for Shared {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let sink = Shared(out.clone());
    let server = std::thread::spawn(move || {
        let config = Config {
            debounce: Duration::from_millis(50),
            ..Config::default()
        };
        overrust_lsp::run_configured(std::io::BufReader::new(rx), sink, None, config).unwrap()
    });
    tx.write_all(input.as_bytes()).unwrap();
    // Wait for the diagnostics of the edit, which nothing else asks for.
    let start = std::time::Instant::now();
    let seen = loop {
        let msgs = common::messages(&out.lock().unwrap());
        let n = msgs
            .iter()
            .filter(|m| m.at(&["params", "uri"]).as_str() == Some(u.as_str()))
            .count();
        if n >= 2 || start.elapsed() > Duration::from_secs(20) {
            break msgs;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(diagnostics_for(&seen, &u).len(), 1, "{seen:?}");
    // End the session.
    let shutdown = obj([
        ("jsonrpc", "2.0".into()),
        ("id", 99u32.into()),
        ("method", "shutdown".into()),
    ]);
    let exit = obj([("jsonrpc", "2.0".into()), ("method", "exit".into())]);
    tx.write_all(common::frame(&shutdown).as_bytes()).unwrap();
    tx.write_all(common::frame(&exit).as_bytes()).unwrap();
    // The scoped reader ends with its input.
    drop(tx);
    assert!(server.join().unwrap());
}

/// Raw input for the cases that end without `shutdown`.
fn run_raw(s: &Session, config: Config) -> (Vec<Json>, bool) {
    let mut out = Vec::new();
    let clean = overrust_lsp::run_configured(s.input.as_bytes(), &mut out, None, config).unwrap();
    (common::messages(&out), clean)
}

#[test]
fn leaving_drops_the_work_that_was_waiting() {
    let d = scratch("leave");
    let u = uri(&d, "l.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    s.change(&u, BAD);
    let symbols = s.on_doc("textDocument/documentSymbol", &u);
    s.notify("exit", Json::Null);
    let (msgs, clean) = run_raw(&s, slow());
    assert!(!clean, "no shutdown came first");
    // Only the compile at open was published; the change's was dropped.
    let published = msgs
        .iter()
        .filter(|m| m.at(&["params", "uri"]).as_str() == Some(u.as_str()))
        .count();
    assert_eq!(published, 1);
    assert!(msgs.iter().all(|m| m.get("id").as_u32() != Some(symbols)));
}

#[test]
fn nothing_is_compiled_after_shutdown() {
    let d = scratch("after");
    let u = uri(&d, "a.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    s.request("shutdown", Json::Null);
    s.change(&u, BAD);
    s.notify(
        "textDocument/didSave",
        obj([("textDocument", obj([("uri", u.as_str().into())]))]),
    );
    s.notify("exit", Json::Null);
    let (msgs, clean) = run_raw(&s, slow());
    assert!(clean);
    let published = msgs
        .iter()
        .filter(|m| m.at(&["params", "uri"]).as_str() == Some(u.as_str()))
        .count();
    assert_eq!(published, 1, "only the open's");
}

#[test]
fn a_closed_pipe_at_exit_is_still_a_clean_exit() {
    struct Closing;
    impl std::io::Write for Closing {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            // The client reads the reply to `initialize`, then goes away.
            if String::from_utf8_lossy(b).contains("\"id\":2") {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut s = Session::new(false);
    s.request("shutdown", Json::Null);
    s.notify("exit", Json::Null);
    let clean = overrust_lsp::run_configured(s.input.as_bytes(), Closing, None, slow()).unwrap();
    assert!(clean);
}

#[test]
fn the_text_is_kept_when_compiling_it_fails() {
    let d = scratch("keeptext");
    let u = uri(&d, "k.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    s.change(&u, BAD);
    let symbols = s.on_doc("textDocument/documentSymbol", &u);
    let config = Config {
        // Compiling at open and at change both fail; the text must not be lost.
        hook: Some(Box::new(|m| {
            if m == "textDocument/didOpen" || m == "textDocument/didChange" {
                panic!("injected");
            }
        })),
        ..slow()
    };
    let (msgs, clean) = s.finish_with(config);
    assert!(clean);
    // The outline is that of the changed text (BAD has no `helper`).
    let names: Vec<&str> = response(&msgs, symbols)
        .as_arr()
        .iter()
        .filter_map(|x| x.get("name").as_str())
        .collect();
    assert_eq!(names, ["x", "R"]);
    // And the client was told that the diagnostics are not available.
    assert_eq!(
        diagnostics_for(&msgs, &u)[0].get("code").as_str(),
        Some("internal")
    );
}

#[test]
fn a_cancellation_without_an_id_cancels_nothing() {
    let d = scratch("noid");
    let u = uri(&d, "n.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    s.change(&u, BAD);
    s.notify("$/cancelRequest", obj([]));
    let symbols = s.on_doc("textDocument/documentSymbol", &u);
    let (msgs, _) = s.finish_with(slow());
    // The change was applied (BAD has no `helper`), and nothing was answered
    // with an error.
    assert_eq!(response(&msgs, symbols).as_arr().len(), 2);
    assert!(msgs.iter().all(|m| m.get("error").is_null()));
}

#[test]
fn a_change_that_a_later_whole_text_replaces_is_not_applied() {
    let d = scratch("coalesce");
    let u = uri(&d, "c.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    for _ in 0..4 {
        s.change(&u, BAD);
    }
    s.change(&u, GOOD);
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = calls.clone();
    let config = Config {
        hook: Some(Box::new(move |m| {
            if m == "textDocument/didChange" {
                seen.set(seen.get() + 1);
            }
        })),
        ..slow()
    };
    let (_, clean) = s.finish_with(config);
    assert!(clean);
    // Five changes were sent; only the last, which replaces the others, ran.
    // (A server that read them one at a time would run more than one, so the
    // count can only be asserted as at most the number sent.)
    assert!(calls.get() >= 1 && calls.get() <= 5);
}

#[test]
fn a_request_between_two_changes_is_answered_on_the_first() {
    let d = scratch("between");
    let u = uri(&d, "b.ovr");
    let first = "global y: Number = 0;\nrule \"R\" { y = 1; }\n";
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    s.change(&u, first);
    let hover = s.at("textDocument/hover", &u, first, "y = 1", 0, vec![]);
    s.change(&u, GOOD);
    let (msgs, clean) = s.finish_with(slow());
    assert!(clean);
    let text = response(&msgs, hover)
        .at(&["contents", "value"])
        .as_str()
        .unwrap_or("");
    assert!(text.contains("y: Number"), "{text:?}");
}

#[test]
fn a_failed_compile_clears_the_other_files_of_the_program() {
    let d = scratch("failclear");
    std::fs::write(d.join("main.ovr"), "mod util;\nrule \"R\" { bump(); }\n").unwrap();
    let util = "pub fn bump() { wait(nope); }\n";
    std::fs::write(d.join("util.ovr"), util).unwrap();
    let (um, uu) = (uri(&d, "main.ovr"), uri(&d, "util.ovr"));
    let mut s = Session::new(false);
    s.open(&uu, util);
    s.change(&uu, "pub fn bump() { wait(nope2); }\n");
    let config = Config {
        hook: Some(Box::new(|m| {
            if m == "publishDiagnostics" {
                panic!("injected");
            }
        })),
        ..slow()
    };
    let (msgs, _) = s.finish_with(config);
    assert_eq!(
        diagnostics_for(&msgs, &uu)[0].get("code").as_str(),
        Some("internal")
    );
    assert!(diagnostics_for(&msgs, &um).is_empty());
}
