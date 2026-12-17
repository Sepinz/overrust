//! Syntax errors are published at once, before the debounce that waits for
//! the typing to pause, and carry the version of the text they are for. The
//! waits are long enough that only the end of the session ends them, and the
//! session ends with `exit`, which drops the compile that waits: what a
//! change published is exactly what was published before the debounce.

mod common;

use common::{Session, scratch, uri};
use overrust_lsp::Config;
use overrust_lsp::json::{Json, obj};
use std::time::Duration;

const GOOD: &str = "global x: Number = 0;\nrule \"R\" { x = 1; }\n";
/// A syntax error: the expression is missing.
const SYNTAX: &str = "global x: Number = 0;\nrule \"R\" { x = ; }\n";
/// Two checking errors: the program parses.
const TWO: &str = "global x: Number = 0;
rule \"R\" { x = nope; x = nope2; }
";
/// A checking error only: the program parses.
const SEMANTIC: &str = "global x: Number = 0;\nrule \"R\" { x = nope; }\n";

fn slow() -> Config {
    Config {
        debounce: Duration::from_secs(60),
        idle: Duration::from_secs(60),
        hook: None,
    }
}

fn change(s: &mut Session, uri: &str, version: u32, text: &str) {
    s.notify(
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

/// A request between two changes keeps the first from being dropped as
/// superseded.
fn barrier(s: &mut Session, uri: &str) {
    s.on_doc("textDocument/documentSymbol", uri);
}

/// What was published for `uri`, in order: error count and version.
fn published(s: Session, uri: &str) -> Vec<(usize, Option<u32>)> {
    let mut s = s;
    s.notify("exit", Json::Null);
    let mut out = Vec::new();
    overrust_lsp::run_configured(s.input.as_bytes(), &mut out, None, slow()).unwrap();
    common::messages(&out)
        .iter()
        .filter(|m| {
            m.get("method").as_str() == Some("textDocument/publishDiagnostics")
                && m.at(&["params", "uri"]).as_str() == Some(uri)
        })
        .map(|m| {
            (
                m.at(&["params", "diagnostics"]).as_arr().len(),
                m.at(&["params", "version"]).as_u32(),
            )
        })
        .collect()
}

#[test]
fn a_syntax_error_is_published_before_the_debounce() {
    let d = scratch("syntax-first");
    let u = uri(&d, "s.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    change(&mut s, &u, 2, SYNTAX);
    // The open's compile, then the change's syntax error: the full compile
    // of the change waits 60 s and is dropped by `exit`.
    assert_eq!(published(s, &u), [(0, Some(1)), (1, Some(2))]);
}

#[test]
fn fixing_a_syntax_error_is_published_at_once() {
    let d = scratch("syntax-fixed");
    let u = uri(&d, "f.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    change(&mut s, &u, 2, SYNTAX);
    barrier(&mut s, &u);
    change(&mut s, &u, 3, GOOD);
    // Each version is published with its own diagnostics, in order.
    assert_eq!(published(s, &u), [(0, Some(1)), (1, Some(2)), (0, Some(3))]);
}

#[test]
fn fixing_a_syntax_error_brings_back_the_last_checks_diagnostics() {
    let d = scratch("syntax-restored");
    let u = uri(&d, "g.ovr");
    let mut s = Session::new(false);
    s.open(&u, TWO);
    change(&mut s, &u, 2, SYNTAX);
    barrier(&mut s, &u);
    change(&mut s, &u, 3, TWO);
    // Not an empty list until the next full check: the two errors the
    // last check found are shown again at once.
    assert_eq!(published(s, &u), [(2, Some(1)), (1, Some(2)), (2, Some(3))]);
}

#[test]
fn a_change_without_a_version_publishes_nothing_early() {
    let d = scratch("syntax-unversioned");
    let u = uri(&d, "v.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    s.change(&u, SYNTAX);
    assert_eq!(published(s, &u), [(0, Some(1))]);
}

#[test]
fn a_program_that_parses_waits_for_the_full_check() {
    let d = scratch("syntax-none");
    let u = uri(&d, "n.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    change(&mut s, &u, 2, SEMANTIC);
    barrier(&mut s, &u);
    change(&mut s, &u, 3, GOOD);
    // Nothing is published for the changes: the diagnostics of the last
    // full check stay on screen until the next one replaces them.
    assert_eq!(published(s, &u), [(0, Some(1))]);
}

#[test]
fn the_full_check_replaces_the_syntax_errors_with_the_current_version() {
    let d = scratch("syntax-full");
    let u = uri(&d, "r.ovr");
    let mut s = Session::new(false);
    s.open(&u, GOOD);
    change(&mut s, &u, 2, SYNTAX);
    barrier(&mut s, &u);
    change(&mut s, &u, 3, SEMANTIC);
    let (msgs, clean) = s.finish_with(slow());
    assert!(clean);
    let list: Vec<(usize, Option<u32>)> = msgs
        .iter()
        .filter(|m| m.at(&["params", "uri"]).as_str() == Some(u.as_str()))
        .map(|m| {
            (
                m.at(&["params", "diagnostics"]).as_arr().len(),
                m.at(&["params", "version"]).as_u32(),
            )
        })
        .collect();
    // Shutdown does what was waiting: the last full check is for version 3,
    // and no older version is published after a newer one.
    assert_eq!(list.last(), Some(&(1, Some(3))), "{list:?}");
    let versions: Vec<u32> = list.iter().filter_map(|(_, v)| *v).collect();
    assert!(versions.windows(2).all(|w| w[0] <= w[1]), "{versions:?}");
}
