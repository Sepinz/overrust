//! `continue` inside an `if` nested in another branch, in the debugger.
//!
//! The compiler rewrites `if c { a } else { b } rest`, where a branch
//! continues, into `if c { a rest } else { b rest }`. Two changes meet
//! there: `rest` joins each branch before the branch is rewritten, so it
//! does not run after a nested `continue` (v0.3), and the rewritten `if`
//! keeps the line of the `if` it came from, for breakpoints, stepping and
//! source maps (v0.5). These tests need both: the program's values, the
//! lines the debugger stops on, and how often, in both compile modes.

use overrust_compiler::MemLoader;
use overrust_debug::engine::{BreakpointSpec, Event, Query, Reply, Resume, Stopped};
use overrust_debug::prepare::{Target, prepare};
use overrust_debug::session::Session;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// i = 0, 1, 2 fall through; 3 and 5 continue in the `else`, 4 in the
/// nested `if` of the `then` branch. `rest` runs three times.
const NESTED: &str = "\
global total: Number = 0;
global seen: Array<Number> = [];

#[test]
fn split() {
    for i in 0..6 {
        if i % 2 == 0 {
            if i == 4 {
                continue;
            }
        } else {
            if i > 2 {
                continue;
            }
        }
        seen.push(i);
        total += i;
    }
    assert_eq(total, 3);
    assert_eq(seen.len(), 3);
}
";

/// The same through `match`, with the `continue` two `if`s deep.
const MATCHED: &str = "\
global total: Number = 0;

#[test]
fn matched() {
    for i in 0..8 {
        match i % 3 {
            0 => {
                if i > 0 {
                    if i < 5 {
                        continue;
                    }
                }
            }
            _ => {}
        }
        total += i;
    }
    assert_eq(total, 25);
}
";

struct Driver {
    s: Session,
    ev: Receiver<Event>,
}

fn line_of(src: &str, text: &str) -> u32 {
    src.lines()
        .position(|l| l.contains(text))
        .unwrap_or_else(|| panic!("no line with {text}")) as u32
        + 1
}

fn start(src: &str, name: &str, optimize: bool, bps: &[u32]) -> Driver {
    let target = Target {
        test: Some(name.into()),
        optimize,
        ..Default::default()
    };
    let p = prepare("t.ovr", src.to_string(), &MemLoader::default(), &target)
        .unwrap_or_else(|e| panic!("{e}"));
    let (tx, rx) = channel();
    let s = Session::start(p.launch, move |e| {
        let _ = tx.send(e);
    });
    let specs = bps
        .iter()
        .map(|&line| BreakpointSpec {
            line,
            ..Default::default()
        })
        .collect();
    s.set_breakpoints("t.ovr", specs);
    s.begin();
    Driver { s, ev: rx }
}

impl Driver {
    fn stop(&mut self) -> Option<Stopped> {
        loop {
            match self
                .ev
                .recv_timeout(Duration::from_secs(20))
                .expect("an event")
            {
                Event::Stopped(s) => return Some(s),
                Event::Ended(_) => return None,
                _ => {}
            }
        }
    }

    fn go(&mut self, how: Resume) -> Option<Stopped> {
        self.s.resume(how);
        self.stop()
    }

    fn eval(&self, text: &str) -> String {
        match self.s.query(Query::Evaluate {
            text: text.into(),
            frame: None,
        }) {
            Reply::Value(v) => v.value,
            Reply::Error(e) => format!("error: {e}"),
            r => panic!("{r:?}"),
        }
    }

    /// Every stop until the run ends: (line, value of `expr` there).
    fn all_stops(&mut self, expr: &str) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        let mut s = self.stop();
        while let Some(st) = s {
            let line = st.at.as_ref().map_or(0, |a| a.line);
            out.push((line, self.eval(expr)));
            assert!(out.len() < 100, "too many stops: {out:?}");
            s = self.go(Resume::Continue);
        }
        out
    }
}

fn line(s: &Option<Stopped>) -> u32 {
    s.as_ref().and_then(|s| s.at.as_ref()).map_or(0, |a| a.line)
}

#[test]
fn rest_stops_only_on_the_turns_that_fall_through() {
    let push = line_of(NESTED, "seen.push");
    for optimize in [false, true] {
        let mut d = start(NESTED, "split", optimize, &[push]);
        let stops = d.all_stops("i");
        let want: Vec<(u32, String)> = ["0", "1", "2"]
            .iter()
            .map(|i| (push, i.to_string()))
            .collect();
        assert_eq!(stops, want, "optimize {optimize}");
    }
}

#[test]
fn the_rewritten_if_keeps_its_line() {
    let outer = line_of(NESTED, "if i % 2 == 0");
    let inner = line_of(NESTED, "if i == 4");
    let other = line_of(NESTED, "if i > 2");
    for optimize in [false, true] {
        let mut d = start(NESTED, "split", optimize, &[outer, inner, other]);
        let stops = d.all_stops("i");
        // Every turn stops on the outer `if`, then on the `if` of the
        // branch it takes: never on a line of the copied `rest`.
        let mut want = Vec::new();
        for i in 0..6 {
            want.push((outer, i.to_string()));
            want.push((if i % 2 == 0 { inner } else { other }, i.to_string()));
        }
        assert_eq!(stops, want, "optimize {optimize}");
    }
}

#[test]
fn stepping_from_a_continue_skips_the_rest() {
    let inner = line_of(NESTED, "if i == 4");
    let push = line_of(NESTED, "seen.push");
    let total = line_of(NESTED, "total += i");
    for optimize in [false, true] {
        let mut d = start(NESTED, "split", optimize, &[inner]);
        // Stops for i = 0, 2 and 4: run to the turn that continues.
        let mut s = d.stop();
        while d.eval("i") != "4" {
            s = d.go(Resume::Continue);
            assert!(s.is_some(), "optimize {optimize}: never reached i = 4");
        }
        assert_eq!(line(&s), inner, "optimize {optimize}: {s:?}");
        d.s.set_breakpoints("t.ovr", Vec::new());
        // Step until the next turn starts: `rest` must not be stepped on.
        let mut lines = Vec::new();
        loop {
            let s = d.go(Resume::Next);
            assert!(s.is_some(), "optimize {optimize}: ended after {lines:?}");
            let l = line(&s);
            lines.push(l);
            assert!(
                l != push && l != total,
                "optimize {optimize}: stepped to the rest at line {l} after continue: {lines:?}"
            );
            if d.eval("i") == "5" || lines.len() > 10 {
                break;
            }
        }
        assert_eq!(d.eval("i"), "5", "optimize {optimize}: {lines:?}");
        assert_eq!(d.eval("total"), "3");
    }
}

/// A `continue` the rewrite removed compiles to no action. Moving a
/// breakpoint on it to the next line with code would stop in the other
/// branch, on turns that never reach the `continue`, so it is refused.
#[test]
fn a_breakpoint_on_a_removed_continue_is_refused() {
    let cont = line_of(NESTED, "if i == 4") + 1;
    let other = line_of(NESTED, "if i > 2") + 1;
    for optimize in [false, true] {
        let mut d = start(NESTED, "split", optimize, &[]);
        let out = d.s.set_breakpoints(
            "t.ovr",
            [cont, other]
                .iter()
                .map(|&line| BreakpointSpec {
                    line,
                    ..Default::default()
                })
                .collect(),
        );
        for b in &out {
            assert!(!b.verified, "optimize {optimize}: {out:?}");
            assert!(
                b.message
                    .as_deref()
                    .is_some_and(|m| m.contains("`continue`")),
                "optimize {optimize}: {out:?}"
            );
        }
        assert_eq!(d.all_stops("i"), Vec::new(), "optimize {optimize}");
    }
}

#[test]
fn match_arms_continue_two_ifs_deep() {
    let add = line_of(MATCHED, "total += i");
    for optimize in [false, true] {
        let mut d = start(MATCHED, "matched", optimize, &[add]);
        let stops = d.all_stops("i");
        // 3 continues; every other turn adds: 0+1+2+4+5+6+7 = 25.
        let want: Vec<(u32, String)> = [0, 1, 2, 4, 5, 6, 7]
            .iter()
            .map(|i| (add, i.to_string()))
            .collect();
        assert_eq!(stops, want, "optimize {optimize}");
    }
}
