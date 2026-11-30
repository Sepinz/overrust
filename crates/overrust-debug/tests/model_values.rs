//! What the debugger shows, against an independent model.
//!
//! The random v0.3 programs of the compiler's `structs_differential` test
//! end each rule with checks whose expected values come from a model of
//! Rust's semantics that shares nothing with the compiler. Stopped on a
//! rule's first check, every global and top-level local is live and has
//! its final value, so the debugger must show exactly the value each check
//! states: a wrong variable for a local (slot sharing, inlining, struct
//! fields flattened into variables) shows up as a wrong number.

use overrust_compiler::MemLoader;
use overrust_debug::engine::{BreakpointSpec, Event, Query, Reply, Resume};
use overrust_debug::prepare::{Target, prepare};
use overrust_debug::session::Session;
use std::sync::mpsc::channel;
use std::time::Duration;

#[path = "../../overrust-compiler/tests/v03/mod.rs"]
#[allow(dead_code)]
mod v03;

/// `check(EXPR == V, ...)` lines after each rule's header: (line, EXPR, V).
fn checks(text: &str) -> Vec<(u32, Vec<(String, f64)>)> {
    let mut out: Vec<(u32, Vec<(String, f64)>)> = Vec::new();
    let mut in_rule = false;
    for (i, l) in text.lines().enumerate() {
        if l.starts_with("rule \"R0\"") || l.starts_with("rule \"R1\"") {
            in_rule = true;
            out.push((0, Vec::new()));
            continue;
        }
        if l.starts_with('}') {
            in_rule = false;
        }
        let Some(rest) = l.trim().strip_prefix("check(") else {
            continue;
        };
        if !in_rule {
            continue;
        }
        let Some((cmp, _)) = rest.rsplit_once(", \"") else {
            continue;
        };
        let Some((lhs, rhs)) = cmp.split_once(" == ") else {
            continue;
        };
        // `.len()` is not in the debugger's expression language, and
        // elements of arrays of structs are not shown yet (each field is
        // an array of its own).
        if lhs.ends_with(".len()") || (lhs.contains('[') && lhs.contains("].")) {
            continue;
        }
        let v: f64 = rhs.trim_matches(|c| c == '(' || c == ')').parse().unwrap();
        let last = out.last_mut().unwrap();
        if last.0 == 0 {
            last.0 = i as u32 + 1;
        }
        last.1.push((lhs.to_string(), v));
    }
    out
}

/// Runs `text` in the debugger, stopping at each rule's first check, and
/// returns every value that differs from the check's.
fn audit(text: &str, optimize: bool) -> Vec<String> {
    let target = Target {
        optimize,
        seconds: Some(9.0),
        ..Target::default()
    };
    let p = match prepare("p.ovr", text.to_string(), &MemLoader::default(), &target) {
        Ok(p) => p,
        Err(e) => return vec![format!("prepare: {e}")],
    };
    let expected = checks(text);
    let (tx, ev) = channel();
    let s = Session::start(p.launch, move |e| {
        let _ = tx.send(e);
    });
    let specs: Vec<BreakpointSpec> = expected
        .iter()
        .map(|(line, _)| BreakpointSpec {
            line: *line,
            ..BreakpointSpec::default()
        })
        .collect();
    s.set_breakpoints("p.ovr", specs);
    s.begin();
    let mut bad = Vec::new();
    let mut stops = 0;
    loop {
        let e = ev.recv_timeout(Duration::from_secs(60)).expect("an event");
        let stopped = match e {
            Event::Stopped(st) => st,
            Event::Ended(_) => break,
            _ => continue,
        };
        stops += 1;
        let line = stopped.at.as_ref().map_or(0, |a| a.line);
        match expected.iter().find(|(l, _)| *l == line) {
            None => bad.push(format!("stopped at line {line}, not at a check")),
            Some((_, vals)) => {
                for (expr, want) in vals {
                    let got = match s.query(Query::Evaluate {
                        text: expr.clone(),
                        frame: None,
                    }) {
                        Reply::Value(v) => v.value,
                        Reply::Error(e) => format!("error: {e}"),
                        other => format!("{other:?}"),
                    };
                    let ok = got
                        .trim()
                        .parse::<f64>()
                        .is_ok_and(|g| (g - want).abs() < 1e-6);
                    if !ok {
                        bad.push(format!("line {line}: {expr} shows {got}, model {want}"));
                    }
                }
            }
        }
        if stops > 20 {
            bad.push("more than 20 stops".into());
            break;
        }
        s.resume(Resume::Continue);
    }
    if stops == 0 {
        bad.push("never stopped at a check".into());
    }
    s.halt();
    bad
}

#[test]
fn debugger_shows_what_the_model_computes() {
    let programs: u64 = std::env::var("DEBUG_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(40);
    let mut failures = Vec::new();
    let mut seed = 0u64;
    let mut done = 0;
    while done < programs {
        seed += 1;
        let p = v03::generate::program(seed);
        let Ok(Some(text)) = std::panic::catch_unwind(|| v03::render::render(&p)) else {
            continue;
        };
        done += 1;
        for optimize in [false, true] {
            for b in audit(&text, optimize) {
                failures.push(format!("seed {seed} (optimize {optimize}): {b}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
