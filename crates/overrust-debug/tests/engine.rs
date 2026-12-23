//! The debugger, driven as a front end drives it: breakpoints, stepping,
//! variables, watchpoints, exception stops and reverse execution, on
//! small programs whose behaviour is worked out by hand.

use overrust_compiler::MemLoader;
use overrust_debug::engine::{
    BreakpointSpec, Event, Exception, Query, Reason, Reply, Resume, Stopped, VarOut,
};
use overrust_debug::prepare::{Target, prepare};
use overrust_debug::session::Session;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const ADDS: &str = "\
global score: Number = 0;

fn add(n: Number) {
    let doubled = n * 2;
    score += doubled;
}

#[test]
fn adds() {
    add(3);
    let k = score + 1;
    wait(0.1);
    add(k);
    assert_eq(score, 20);
}
";

struct Driver {
    s: Session,
    ev: Receiver<Event>,
    output: Vec<String>,
}

fn start(src: &str, target: Target, bps: &[u32]) -> Driver {
    start_with(src, target, |s| {
        let specs = bps
            .iter()
            .map(|&line| BreakpointSpec {
                line,
                ..Default::default()
            })
            .collect();
        s.set_breakpoints("t.ovr", specs);
    })
}

fn start_with(src: &str, target: Target, setup: impl FnOnce(&Session)) -> Driver {
    let p = prepare("t.ovr", src.to_string(), &MemLoader::default(), &target)
        .unwrap_or_else(|e| panic!("{e}"));
    let (tx, rx) = channel();
    let s = Session::start(p.launch, move |e| {
        let _ = tx.send(e);
    });
    setup(&s);
    s.begin();
    Driver {
        s,
        ev: rx,
        output: Vec::new(),
    }
}

fn test(name: &str) -> Target {
    Target {
        test: Some(name.into()),
        ..Default::default()
    }
}

impl Driver {
    /// The next stop; `None` when the run ends first.
    fn stop(&mut self) -> Option<Stopped> {
        loop {
            match self
                .ev
                .recv_timeout(Duration::from_secs(20))
                .expect("an event")
            {
                Event::Stopped(s) => return Some(s),
                Event::Ended(_) => return None,
                Event::Output(o) => self.output.push(o),
                Event::Thread { .. } => {}
            }
        }
    }

    fn go(&mut self, how: Resume) -> Option<Stopped> {
        self.s.resume(how);
        self.stop()
    }

    fn line(s: &Option<Stopped>) -> u32 {
        s.as_ref().and_then(|s| s.at.as_ref()).map_or(0, |a| a.line)
    }

    fn stack(&self, thread: u32) -> Vec<(String, u32)> {
        match self.s.query(Query::Stack { thread }) {
            Reply::Stack(f) => f
                .into_iter()
                .map(|f| (f.name, f.at.map_or(0, |a| a.line)))
                .collect(),
            r => panic!("{r:?}"),
        }
    }

    /// Variables of a scope of the top frame.
    fn scope(&self, thread: u32, name: &str) -> Vec<VarOut> {
        let Reply::Stack(frames) = self.s.query(Query::Stack { thread }) else {
            panic!()
        };
        let Reply::Scopes(scopes) = self.s.query(Query::Scopes {
            frame: frames[0].id,
        }) else {
            panic!()
        };
        let sc = scopes
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("no scope {name} in {scopes:?}"));
        match self.s.query(Query::Variables {
            reference: sc.reference,
        }) {
            Reply::Variables(v) => v,
            r => panic!("{r:?}"),
        }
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
}

#[test]
fn a_breakpoint_stops_each_time_its_line_runs() {
    let mut d = start(ADDS, test("adds"), &[5]);
    let s = d.stop();
    assert_eq!(Driver::line(&s), 5, "{s:?}");
    assert!(matches!(s.as_ref().unwrap().reason, Reason::Breakpoint(_)));
    assert_eq!(d.eval("score"), "0");
    let s = d.go(Resume::Continue);
    assert_eq!(Driver::line(&s), 5, "{s:?}");
    assert_eq!(d.eval("score"), "6");
    assert!(d.go(Resume::Continue).is_none(), "the test then ends");
}

#[test]
fn the_stack_shows_inlined_calls_as_frames() {
    let mut d = start(ADDS, test("adds"), &[5]);
    let s = d.stop().unwrap();
    let stack = d.stack(s.thread);
    assert_eq!(stack[0], ("add".to_string(), 5), "{stack:?}");
    assert_eq!(stack[1], ("adds".to_string(), 10), "{stack:?}");
    let s = d.go(Resume::Continue).unwrap();
    let stack = d.stack(s.thread);
    assert_eq!(stack[1], ("adds".to_string(), 13), "{stack:?}");
}

#[test]
fn locals_are_the_names_in_scope() {
    let mut d = start(ADDS, test("adds"), &[5, 14]);
    let s = d.stop().unwrap();
    let locals = d.scope(s.thread, "Locals");
    let doubled = locals.iter().find(|v| v.name == "doubled");
    assert_eq!(doubled.map(|v| v.value.as_str()), Some("6"), "{locals:?}");
    // `k` belongs to the caller: not in scope in `add`.
    assert!(locals.iter().all(|v| v.name != "k"), "{locals:?}");
    d.go(Resume::Continue);
    let s = d.go(Resume::Continue).unwrap();
    assert_eq!(Driver::line(&Some(s.clone())), 14);
    let locals = d.scope(s.thread, "Locals");
    let k = locals.iter().find(|v| v.name == "k");
    assert_eq!(k.map(|v| v.value.as_str()), Some("7"), "{locals:?}");
    assert_eq!(d.eval("k * 2 + score"), "34");
}

#[test]
fn stepping_over_into_and_out() {
    let mut d = start(ADDS, test("adds"), &[10]);
    // `add` is inlined: its first action is on line 5. The breakpoint on
    // the call stops at the call, in the test's frame.
    let call = d.stop().unwrap();
    assert_eq!(call.at.as_ref().unwrap().line, 10);
    assert_eq!(d.stack(call.thread), [("adds".to_string(), 10)]);
    // Into `add`, running nothing.
    let s = d.go(Resume::StepIn).unwrap();
    assert_eq!(s.at.as_ref().unwrap().line, 5, "{s:?}");
    assert_eq!(s.actions, call.actions);
    assert_eq!(d.stack(s.thread).len(), 2);
    // Out of it: the next line of the test.
    let s = d.go(Resume::Next);
    assert_eq!(Driver::line(&s), 11, "{s:?}");
    // Over the wait.
    let s = d.go(Resume::Next);
    assert_eq!(Driver::line(&s), 12, "{s:?}");
    let s = d.go(Resume::Next);
    assert_eq!(Driver::line(&s), 13, "{s:?}");
    assert!(s.as_ref().unwrap().tick > 0, "after the wait");
    // Into the second call (its `let` needs a variable now), then out.
    let s = d.go(Resume::StepIn);
    assert_eq!(Driver::line(&s), 4, "{s:?}");
    let s = d.go(Resume::StepOut);
    assert_eq!(Driver::line(&s), 14, "{s:?}");
}

#[test]
fn next_stops_at_each_turn_of_a_loop() {
    let src = "\
global total: Number = 0;

#[test]
fn sums() {
    for i in 0..3 {
        total += i;
    }
    assert_eq(total, 3);
}
";
    let mut d = start(src, test("sums"), &[6]);
    let mut lines = vec![Driver::line(&d.stop())];
    while let Some(s) = d.go(Resume::Next) {
        lines.push(s.at.map_or(0, |a| a.line));
    }
    // The body, then the loop's head, for each turn.
    assert_eq!(lines.iter().filter(|&&l| l == 6).count(), 3, "{lines:?}");
    assert!(lines.contains(&8), "{lines:?}");
}

/// A loop whose body is one line and whose `End` is its only other action:
/// each turn is still a new line to step to, forwards and back.
#[test]
fn each_turn_of_a_one_line_loop_is_a_step() {
    let src = "\
global total: Number = 0;

fn add(n: Number) {
    total += n;
}

#[test]
fn sums() {
    for i in 0..3 {
        add(i);
    }
    assert_eq(total, 3);
}
";
    // Optimised, `add(i)` is one action on line 4: the loop is that
    // action and its `End`.
    let target = Target {
        optimize: true,
        ..test("sums")
    };
    let mut d = start(src, target, &[4]);
    let first = d.stop().unwrap();
    assert_eq!(d.eval("n"), "0");
    let s = d.go(Resume::Next).unwrap();
    assert_eq!(s.at.as_ref().map(|a| a.line), Some(4), "{s:?}");
    assert_eq!(d.eval("n"), "1");
    let s = d.go(Resume::Next).unwrap();
    assert_eq!(d.eval("n"), "2", "{s:?}");
    // Back one turn at a time, to where it began.
    let s = d.go(Resume::StepBack).unwrap();
    assert_eq!(s.at.as_ref().map(|a| a.line), Some(4), "{s:?}");
    assert_eq!((d.eval("n"), d.eval("total")), ("1".into(), "0".into()));
    let s = d.go(Resume::StepBack).unwrap();
    assert_eq!(s.actions, first.actions, "{s:?}");
    assert_eq!(d.eval("n"), "0");
}

/// A step from where there is no source (the rule the compiler adds to
/// set globals' initial values) goes to the first line run; a step off
/// the end of a thread goes to the next line run, in any thread.
#[test]
fn steps_go_on_across_threads() {
    let src = "\
global a: Number = 5;
global b: Number = 0;

rule \"First\" {
    b = a;
}

rule \"Second\" {
    wait(0.1);
    b += 1;
}
";
    let target = Target {
        stop_on_entry: true,
        ..Target::default()
    };
    let mut d = start(src, target, &[]);
    let entry = d.stop().unwrap();
    assert!(matches!(entry.reason, Reason::Entry), "{entry:?}");
    assert_eq!(entry.at, None, "the entry is in the compiler's rule");
    let s = d.go(Resume::StepIn).expect("a line");
    assert_eq!(s.at.as_ref().map(|a| a.line), Some(5), "{s:?}");
    // Off the end of `First`: the next line run is `Second`'s.
    let s = d.go(Resume::Next).expect("a line");
    assert_eq!(s.at.as_ref().map(|a| a.line), Some(9), "{s:?}");
    let s = d.go(Resume::Next).expect("a line");
    assert_eq!(s.at.as_ref().map(|a| a.line), Some(10), "{s:?}");
    assert_eq!(d.eval("b"), "5");
}

#[test]
fn stepping_back_returns_to_the_same_state() {
    let mut d = start(ADDS, test("adds"), &[11]);
    let first = d.stop().unwrap();
    assert_eq!(d.eval("score"), "6");
    let s = d.go(Resume::Next).unwrap();
    assert_eq!(s.at.as_ref().unwrap().line, 12);
    let back = d.go(Resume::StepBack).unwrap();
    assert_eq!(back.at, first.at, "{back:?}");
    assert_eq!(back.actions, first.actions);
    assert_eq!(d.eval("score"), "6");
    // Forward again, the same way.
    let s = d.go(Resume::Next).unwrap();
    assert_eq!(s.at.as_ref().unwrap().line, 12);
}

#[test]
fn reverse_continue_finds_the_previous_hit() {
    let mut d = start(ADDS, test("adds"), &[5]);
    let a = d.stop().unwrap();
    let b = d.go(Resume::Continue).unwrap();
    assert!(b.actions > a.actions);
    let r = d.go(Resume::ReverseContinue).unwrap();
    assert_eq!(r.actions, a.actions, "{r:?}");
    assert_eq!(d.eval("score"), "0");
}

#[test]
fn a_watchpoint_stops_after_the_change() {
    let mut d = start(ADDS, test("adds"), &[10]);
    let s = d.stop().unwrap();
    let Reply::Watch(Some(w)) = d.s.query(Query::WatchExpr {
        text: "score".into(),
        frame: None,
    }) else {
        panic!()
    };
    d.s.set_watches(vec![w]);
    let s2 = d.go(Resume::Continue).unwrap();
    match &s2.reason {
        Reason::Watch { name, old, new, by } => {
            assert_eq!(
                (name.as_str(), old.as_str(), new.as_str()),
                ("score", "0", "6")
            );
            assert_eq!(by.as_deref(), Some("t.ovr:5"));
        }
        r => panic!("{r:?}"),
    }
    assert!(s2.actions > s.actions);
    let s3 = d.go(Resume::Continue).unwrap();
    assert!(
        matches!(&s3.reason, Reason::Watch { new, .. } if new == "20"),
        "{s3:?}"
    );
}

#[test]
fn a_failed_assert_stops_the_run() {
    let src = ADDS.replace("assert_eq(score, 20)", "assert_eq(score, 21)");
    let mut d = start(&src, test("adds"), &[]);
    let s = d.stop().unwrap();
    assert!(
        matches!(s.reason, Reason::Exception(Exception::AssertFailed, _)),
        "{s:?}"
    );
    assert_eq!(s.at.as_ref().unwrap().line, 14);
}

#[test]
fn conditions_hit_counts_and_logpoints() {
    let mut d = start_with(ADDS, test("adds"), |s| {
        s.set_breakpoints(
            "t.ovr",
            vec![
                BreakpointSpec {
                    line: 5,
                    log_message: Some("n is {n}, score {score}".into()),
                    ..Default::default()
                },
                BreakpointSpec {
                    line: 5,
                    condition: Some("doubled > 10".into()),
                    ..Default::default()
                },
            ],
        );
    });
    let s = d.stop().unwrap();
    assert_eq!(d.eval("doubled"), "14", "{s:?}");
    assert_eq!(d.output.len(), 2, "{:?}", d.output);
    assert!(
        d.output[0].ends_with("t.ovr:5: n is 3, score 0\n"),
        "{:?}",
        d.output
    );
    assert!(
        d.output[1].ends_with("t.ovr:5: n is 7, score 6\n"),
        "{:?}",
        d.output
    );
    assert!(d.go(Resume::Continue).is_none());

    let mut d = start_with(ADDS, test("adds"), |s| {
        s.set_breakpoints(
            "t.ovr",
            vec![BreakpointSpec {
                line: 5,
                hit_condition: Some("2".into()),
                ..Default::default()
            }],
        );
    });
    d.stop().unwrap();
    assert_eq!(d.eval("score"), "6");
}

#[test]
fn breakpoints_move_to_the_next_line_with_code() {
    let d = start(ADDS, test("adds"), &[]);
    let out = d.s.set_breakpoints(
        "t.ovr",
        vec![
            BreakpointSpec {
                line: 2,
                ..Default::default()
            },
            BreakpointSpec {
                line: 5,
                ..Default::default()
            },
        ],
    );
    assert!(out.iter().all(|b| b.verified), "{out:?}");
    assert_eq!(out[1].line, 5);
    assert!(out[0].line > 2, "{out:?}");
    let none = d.s.set_breakpoints(
        "other.ovr",
        vec![BreakpointSpec {
            line: 1,
            ..Default::default()
        }],
    );
    assert!(!none[0].verified);
}

/// Lines count from 1: a breakpoint on line 0 binds nowhere (it used to
/// move silently to the first line with code), and neither does one past
/// the end of the file.
#[test]
fn breakpoints_outside_the_file_are_refused() {
    let mut d = start(ADDS, test("adds"), &[]);
    let lines = ADDS.lines().count() as u32;
    let out = d.s.set_breakpoints(
        "t.ovr",
        [0, lines + 1, 1000]
            .iter()
            .map(|&line| BreakpointSpec {
                line,
                ..Default::default()
            })
            .collect(),
    );
    for b in &out {
        assert!(!b.verified, "{out:?}");
        assert!(
            b.message.as_deref().is_some_and(|m| m.contains("line")),
            "{out:?}"
        );
    }
    assert!(
        out[0].message.as_deref().unwrap().contains("from 1"),
        "{out:?}"
    );
    // None of them stops the run.
    assert!(d.stop().is_none(), "stopped on a refused breakpoint");
}

#[test]
fn restart_and_goto_replay_deterministically() {
    let mut d = start(ADDS, test("adds"), &[13]);
    let a = d.stop().unwrap();
    let s = d.go(Resume::Restart).unwrap();
    assert_eq!(s.reason, Reason::Entry);
    let b = d.go(Resume::Continue).unwrap();
    assert_eq!((a.actions, a.tick, &a.at), (b.actions, b.tick, &b.at));
    let g = d.go(Resume::Goto(a.actions - 1)).unwrap();
    assert_eq!(g.actions, a.actions - 1);
    assert_eq!(g.reason, Reason::Goto);
}

/// `a` and `c` share a variable (their live ranges do not overlap: the
/// compiler gives them one); `a` stays in scope after its last use.
const SHARED: &str = "global g: Number = 2;

#[test]
fn shared() {
    let a = g + 1;
    g = a * 10;
    if g > 5 {
        let b = g + 7;
        g = b;
    }
    let c = g + 2;
    g = c;
    assert_eq(g, 39);
}
";

#[test]
fn a_local_past_its_last_use_shows_no_other_locals_value() {
    let target = Target {
        optimize: false,
        ..test("shared")
    };
    let mut d = start(SHARED, target, &[12]);
    let s = d.stop().unwrap();
    assert_eq!(s.at.as_ref().unwrap().line, 12);
    assert_eq!(d.eval("c"), "39");
    let a = d.eval("a");
    assert!(a.contains("not live"), "`a` must not show `c`'s value: {a}");
    let locals = d.scope(s.thread, "Locals");
    let a = locals
        .iter()
        .find(|v| v.name == "a")
        .map(|v| v.value.clone());
    assert!(
        a.as_deref().is_some_and(|v| v.contains("not live")),
        "{locals:?}"
    );
    // Where `a` is live it shows its value.
    let mut d = start(
        SHARED,
        Target {
            optimize: false,
            ..test("shared")
        },
        &[6],
    );
    d.stop().unwrap();
    assert_eq!(d.eval("a"), "3");
}

#[test]
fn a_breakpoint_on_an_if_with_an_else_stops_once() {
    let src = "global g: Number = 2;

#[test]
fn branches() {
    if g == 2 {
        g = 3;
    } else {
        g = 4;
    }
    g = 5;
}
";
    let mut d = start(src, test("branches"), &[5]);
    let s = d.stop().unwrap();
    assert_eq!(s.at.as_ref().unwrap().line, 5);
    assert!(
        d.go(Resume::Continue).is_none(),
        "the `if` runs once: one stop"
    );
    // Stepping from the `if`: into the branch, then past the `else`.
    let mut d = start(src, test("branches"), &[5]);
    d.stop().unwrap();
    let lines: Vec<u32> = std::iter::from_fn(|| {
        let s = d.go(Resume::Next);
        s.map(|s| s.at.map_or(0, |a| a.line))
    })
    .collect();
    // 11: the test's end (it reports that it passed).
    assert_eq!(lines, [6, 10, 11], "{lines:?}");
}

#[test]
fn a_player_out_of_range_is_an_error() {
    let mut d = start(ADDS, test("adds"), &[5]);
    d.stop().unwrap();
    for k in ["99", "-1", "1.5", "1e30"] {
        let v = d.eval(&format!("players[{k}].score"));
        assert!(v.starts_with("error"), "players[{k}]: {v}");
    }
    // The session still answers.
    assert_eq!(d.eval("score"), "0");
}

#[test]
fn hit_counts_start_again_in_each_run() {
    let mut d = start_with(ADDS, test("adds"), |s| {
        s.set_breakpoints(
            "t.ovr",
            vec![BreakpointSpec {
                line: 5,
                hit_condition: Some("2".into()),
                ..Default::default()
            }],
        );
    });
    let a = d.stop().unwrap();
    assert_eq!(d.eval("score"), "6");
    assert_eq!(d.go(Resume::Restart).unwrap().reason, Reason::Entry);
    let b = d.go(Resume::Continue).unwrap();
    assert_eq!(
        (a.actions, &a.at),
        (b.actions, &b.at),
        "the second hit again"
    );
    assert_eq!(d.eval("score"), "6");
    // The first time the line ran did not meet the hit condition: going
    // back finds no stop before this one, so it goes to the start.
    let r = d.go(Resume::ReverseContinue);
    assert_eq!(r.as_ref().map(|r| &r.reason), Some(&Reason::Entry), "{r:?}");
}

#[test]
fn replays_do_not_log_again() {
    let mut d = start_with(ADDS, test("adds"), |s| {
        s.set_breakpoints(
            "t.ovr",
            vec![
                BreakpointSpec {
                    line: 5,
                    log_message: Some("score {score}".into()),
                    ..Default::default()
                },
                BreakpointSpec {
                    line: 11,
                    ..Default::default()
                },
            ],
        );
    });
    d.stop().unwrap();
    assert_eq!(d.output.len(), 1, "{:?}", d.output);
    d.go(Resume::StepBack).unwrap();
    d.go(Resume::StepBack).unwrap();
    let s = d.go(Resume::Goto(1)).unwrap();
    assert_eq!(s.reason, Reason::Goto);
    assert_eq!(d.output.len(), 1, "replays are quiet: {:?}", d.output);
}

#[test]
fn going_to_a_hit_then_on_stops_at_the_next_hit() {
    let mut d = start(ADDS, test("adds"), &[5]);
    let a = d.stop().unwrap();
    let b = d.go(Resume::Continue).unwrap();
    let g = d.go(Resume::Goto(a.actions)).unwrap();
    assert_eq!(g.actions, a.actions);
    let n = d.go(Resume::Continue).unwrap();
    assert_eq!(n.actions, b.actions, "{n:?}");
}

#[test]
fn stepping_back_from_the_end_shows_the_last_action() {
    let mut d = start(ADDS, test("adds"), &[]);
    assert!(d.stop().is_none(), "no stops: the run ends");
    let last = d.go(Resume::StepBack).expect("back from the end");
    assert_eq!(d.eval("score"), "20", "{last:?}");
    let before = d.go(Resume::StepBack).unwrap();
    assert!(before.actions < last.actions, "{before:?} then {last:?}");
}

#[test]
fn values_set_in_the_debugger_hold_in_replays() {
    let mut d = start(ADDS, test("adds"), &[11, 14]);
    let s = d.stop().unwrap();
    let globals = d.scope(s.thread, "Globals");
    assert!(globals.iter().any(|v| v.name == "score"), "{globals:?}");
    let Reply::Stack(frames) = d.s.query(Query::Stack { thread: s.thread }) else {
        panic!()
    };
    let Reply::Scopes(scopes) = d.s.query(Query::Scopes {
        frame: frames[0].id,
    }) else {
        panic!()
    };
    let g = scopes.iter().find(|s| s.name == "Globals").unwrap();
    let r = d.s.query(Query::SetVariable {
        reference: g.reference,
        name: "score".into(),
        value: "100".into(),
    });
    assert!(matches!(r, Reply::Value(_)), "{r:?}");
    assert_eq!(d.eval("score"), "100");
    let next = d.go(Resume::Next).unwrap();
    assert_eq!(next.at.as_ref().unwrap().line, 12);
    assert_eq!(d.eval("score"), "100");
    // Back before the change, and forward again: it is made again.
    let back = d.go(Resume::StepBack).unwrap();
    assert_eq!(back.at, s.at);
    assert_eq!(d.eval("score"), "100");
    let again = d.go(Resume::Next).unwrap();
    assert_eq!(again.actions, next.actions);
    assert_eq!(d.eval("score"), "100");
}

const ZONES: &str = "\
struct Zone { center: Vector, radius: Number }
global zones: Array<Zone> = [];
global one: Zone = Zone { center: vector(1, 2, 3), radius: 4 };
global bonus: Number = 9;

#[test]
fn regions() {
    zones.push(Zone { center: vector(0, 0, 0), radius: 5 });
    zones.push(Zone { center: vector(1, 0, 0), radius: 7 });
    let local_zones: Array<Zone> = zones;
    assert_eq(local_zones[1].radius + one.radius + bonus, 20);
}
";

impl Driver {
    fn children(&self, v: &VarOut) -> Vec<VarOut> {
        assert!(v.reference != 0, "{} has no children: {v:?}", v.name);
        match self.s.query(Query::Variables {
            reference: v.reference,
        }) {
            Reply::Variables(v) => v,
            r => panic!("{r:?}"),
        }
    }
}

fn named<'a>(vars: &'a [VarOut], name: &str) -> &'a VarOut {
    vars.iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("no {name} in {vars:?}"))
}

#[test]
fn struct_globals_show_by_their_source_name() {
    for optimize in [false, true] {
        let target = Target {
            optimize,
            ..test("regions")
        };
        let mut d = start(ZONES, target, &[11]);
        let s = d.stop().expect("a stop on line 11");
        let globals = d.scope(s.thread, "Globals");
        let names: Vec<&str> = globals.iter().map(|v| v.name.as_str()).collect();
        // One entry per struct variable, not one per field's variable.
        for want in ["zones", "one", "bonus"] {
            assert!(names.contains(&want), "optimize {optimize}: {names:?}");
        }
        for leaf in ["zones_center", "zones_radius", "one_center", "one_radius"] {
            assert!(!names.contains(&leaf), "optimize {optimize}: {names:?}");
        }

        let zones = named(&globals, "zones");
        assert_eq!(zones.value, "[Zone] (2 elements)");
        let elems = d.children(zones);
        let names: Vec<&str> = elems.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["[0]", "[1]"]);
        assert_eq!(elems[1].evaluate.as_deref(), Some("zones[1]"));
        let second = d.children(&elems[1]);
        assert_eq!(named(&second, "radius").value, "7");
        assert_eq!(
            named(&second, "radius").evaluate.as_deref(),
            Some("zones[1].radius")
        );

        let one = d.children(named(&globals, "one"));
        assert_eq!(named(&one, "radius").value, "4");
    }
}

#[test]
fn arrays_of_structs_evaluate_by_element_and_field() {
    let mut d = start(ZONES, test("regions"), &[11]);
    d.stop().expect("a stop on line 11");
    assert_eq!(d.eval("zones[1].radius"), "7");
    assert_eq!(d.eval("zones[0].radius + one.radius"), "9");
    assert_eq!(d.eval("local_zones[0].radius"), "5");
    assert_eq!(d.eval("zones[5].radius"), "null");
    let whole = d.eval("zones");
    assert!(whole.contains("name an element's field"), "{whole}");
    assert!(whole.contains("zones[0].center"), "{whole}");
    let one = d.eval("one");
    assert!(one.contains("is a struct"), "{one}");
}

#[test]
fn a_local_array_of_structs_lists_its_elements() {
    let mut d = start(ZONES, test("regions"), &[11]);
    let s = d.stop().expect("a stop on line 11");
    let locals = d.scope(s.thread, "Locals");
    let l = named(&locals, "local_zones");
    assert_eq!(l.value, "[Zone] (2 elements)", "{locals:?}");
    let elems = d.children(l);
    let first = d.children(&elems[0]);
    assert_eq!(named(&first, "radius").value, "5");
}

const POOLED: &str = "\
global out: Number = 0;

#[subroutine(global)]
fn inner(y: Number) {
    out += y;
}

#[subroutine(global)]
fn outer(x: Number) {
    out += x;
    inner(out + 100);
}

#[test]
fn pooled() {
    outer(1);
    outer(2);
    assert_eq(out, 308);
}
";

/// The locals of frame `index` (0 is the innermost) as `name = value`.
fn frame_locals(d: &Driver, thread: u32, index: usize) -> Vec<(String, String)> {
    let Reply::Stack(frames) = d.s.query(Query::Stack { thread }) else {
        panic!()
    };
    let Reply::Scopes(scopes) = d.s.query(Query::Scopes {
        frame: frames[index].id,
    }) else {
        panic!()
    };
    let sc = scopes.iter().find(|s| s.name == "Locals").expect("Locals");
    match d.s.query(Query::Variables {
        reference: sc.reference,
    }) {
        Reply::Variables(v) => v.into_iter().map(|v| (v.name, v.value)).collect(),
        r => panic!("{r:?}"),
    }
}

#[test]
fn a_callers_parameter_never_shows_a_pooled_callees_value() {
    // Neither subroutine waits, so their parameter slots are pooled:
    // `x` is dead before the call, and `inner`'s `y` reuses its slot. Paused in `inner`, `outer`'s frame must show `x` as it
    // was, or as not live, never `y`'s value.
    for optimize in [false, true] {
        let target = Target {
            optimize,
            ..test("pooled")
        };
        let mut d = start(POOLED, target, &[5]);
        for (x, y) in [(1, 101), (2, 204)] {
            let s = d.stop().unwrap_or_else(|| panic!("a stop for x = {x}"));
            let stack = d.stack(s.thread);
            assert_eq!(stack[0].0, "inner", "{stack:?}");
            assert_eq!(stack[1].0, "outer", "{stack:?}");
            let inner = frame_locals(&d, s.thread, 0);
            assert!(
                inner.contains(&("y".to_string(), y.to_string())),
                "{inner:?}"
            );
            let outer = frame_locals(&d, s.thread, 1);
            let shown = outer.iter().find(|(n, _)| n == "x").map(|(_, v)| v.clone());
            assert!(
                shown
                    .as_deref()
                    .is_none_or(|v| v == x.to_string() || v.contains("not live")),
                "optimize {optimize}: `x` shows {shown:?} (y = {y}): {outer:?}"
            );
            d.s.resume(Resume::Continue);
        }
    }
}

const SPILL: &str = "\
global one: Number = 0;
global out: Number = 0;

#[subroutine(global)]
fn fact(n: Number) -> Number {
    if n <= one {
        return one;
    }
    let r = fact(n - one);
    n * r
}

#[test]
fn spill() {
    one = 1;
    out = fact(3);
    assert_eq(out, 6);
}
";

/// The value of local `name` in frame `index` of the stop's thread.
fn local_of(d: &Driver, thread: u32, index: usize, name: &str) -> Option<String> {
    let locals = frame_locals(d, thread, index);
    locals.into_iter().find(|(n, _)| n == name).map(|(_, v)| v)
}

#[test]
fn outer_recursive_frames_show_the_values_their_call_saved() {
    // `fact`'s `n` is live across the call back into `fact`, so each call
    // saves it on the stack (A3) and the callee's `n` overwrites the
    // variable. Paused at the base case, frame k out shows `n = k + 1`.
    for optimize in [false, true] {
        let target = Target {
            optimize,
            ..test("spill")
        };
        let mut d = start(SPILL, target, &[7]);
        let s = d.stop().expect("a stop at the base case");
        let stack = d.stack(s.thread);
        let names: Vec<&str> = stack.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, ["fact", "fact", "fact", "spill"], "{stack:?}");
        for (k, n) in [(0, "1"), (1, "2"), (2, "3")] {
            assert_eq!(
                local_of(&d, s.thread, k, "n").as_deref(),
                Some(n),
                "optimize {optimize}: frame {k}: {:?}",
                frame_locals(&d, s.thread, k)
            );
        }
        // Evaluated in an outer frame, `n` is the saved value too.
        let Reply::Stack(frames) = d.s.query(Query::Stack { thread: s.thread }) else {
            panic!()
        };
        match d.s.query(Query::Evaluate {
            text: "n * 10".into(),
            frame: Some(frames[2].id),
        }) {
            Reply::Value(v) => assert_eq!(v.value, "30", "optimize {optimize}"),
            r => panic!("optimize {optimize}: {r:?}"),
        }
    }
}

#[test]
fn a_frame_restoring_its_values_reads_them_from_the_stack() {
    // Stepping out of the base case returns into `fact(2)` before it has
    // popped its saved `n`: the variable still holds the callee's 1, and
    // the frame must show 2. Its caller, `fact(3)`, shows 3.
    for optimize in [false, true] {
        let target = Target {
            optimize,
            ..test("spill")
        };
        let mut d = start(SPILL, target, &[7]);
        let _ = d.stop().expect("a stop at the base case");
        let s = d.go(Resume::StepOut).expect("a stop in the caller");
        assert_eq!(Driver::line(&Some(s.clone())), 9, "optimize {optimize}");
        let stack = d.stack(s.thread);
        assert_eq!(stack.len(), 3, "{stack:?}");
        assert_eq!(
            local_of(&d, s.thread, 0, "n").as_deref(),
            Some("2"),
            "optimize {optimize}: {:?}",
            frame_locals(&d, s.thread, 0)
        );
        assert_eq!(local_of(&d, s.thread, 1, "n").as_deref(), Some("3"));
    }
}

/// As [`SPILL`], but `n` is read before the call: the compiler saves that
/// read, a temporary, and `n` itself is dead across the call.
const SPILL_TEMP: &str = "global one: Number = 0;
global out: Number = 0;

#[subroutine(global)]
fn fact(n: Number) -> Number {
    if n <= one {
        return one;
    }
    n * fact(n - one)
}

#[test]
fn spill() {
    one = 1;
    out = fact(3);
    assert_eq(out, 6);
}
";

#[test]
fn a_value_saved_through_a_copy_shows_in_outer_frames() {
    // `n * fact(n - one)` saves the compiler's copy of `n`, not `n`
    // (`DebugSpilled::copy_of`): the outer frames show it as `n`.
    for optimize in [false, true] {
        let target = Target {
            optimize,
            ..test("spill")
        };
        let mut d = start(SPILL_TEMP, target, &[7]);
        let s = d.stop().expect("a stop at the base case");
        let ns: Vec<_> = (0..3).map(|k| local_of(&d, s.thread, k, "n")).collect();
        assert_eq!(
            ns,
            [Some("1".into()), Some("2".into()), Some("3".into())],
            "optimize {optimize}"
        );
    }
}

/// The saved value is computed from `n`, not a copy of it.
const SPILL_COMPUTED: &str = "global one: Number = 0;
global two: Number = 0;
global out: Number = 0;

#[subroutine(global)]
fn fact2(n: Number) -> Number {
    if n <= one {
        return one;
    }
    (n * two) * fact2(n - one)
}

#[test]
fn spill() {
    one = 1;
    two = 2;
    out = fact2(3);
    assert_eq(out, 24);
}
";

#[test]
fn a_local_dead_across_a_recursive_call_is_not_shown_as_the_callees() {
    for optimize in [false, true] {
        let target = Target {
            optimize,
            ..test("spill")
        };
        let mut d = start(SPILL_COMPUTED, target, &[8]);
        let s = d.stop().expect("a stop at the base case");
        assert_eq!(local_of(&d, s.thread, 0, "n").as_deref(), Some("1"));
        for k in [1, 2] {
            let n = local_of(&d, s.thread, k, "n");
            assert!(
                n.as_deref().is_some_and(|v| v.contains("not live")),
                "optimize {optimize}: frame {k} shows n = {n:?}"
            );
        }
    }
}

const SPILL_MORE: &str = "\
global zero: Number = 0;
global one: Number = 0;
global walked: Number = 0;
player mine: Number = 0;
player summed: Number = 0;

struct P {
    x: Number,
    y: Number,
}

#[subroutine(global)]
fn walk(n: Number) -> Number {
    if n == zero {
        return zero;
    }
    let p = P { x: n, y: n * 2 };
    let r = walk(n - one);
    r + p.x * 10 + p.y
}

#[subroutine(player)]
fn psum(n: Number) -> Number {
    if n == zero {
        return zero;
    }
    let k = n * mine;
    let r = psum(n - one);
    k + r
}

rule \"Setup\" {
    zero = 0;
    one = 1;
}

rule \"Walk\" {
    wait(0.1);
    walked = walk(2);
}

rule \"Players\" on each_player(team: All, player: All) {
    wait(0.2);
    mine = slot_of(event_player()) + one;
    summed = psum(2);
}
";

#[test]
fn saved_struct_fields_and_player_stacks_show_in_outer_frames() {
    for optimize in [false, true] {
        // Semantics test, not join timing: the players join 0.96 s in, so
        // the run is long enough for the Players rule's wait after that.
        let target = Target {
            optimize,
            seconds: Some(2.0),
            ..Default::default()
        };
        // Both base cases: `return zero;` of walk (line 15) and of psum
        // (line 25).
        let mut d = start(SPILL_MORE, target, &[15, 25]);
        // walk(0): frame 1 is walk(1), frame 2 walk(2); `p` saved field by
        // field.
        let s = d.stop().expect("walk's base case");
        assert_eq!(d.stack(s.thread)[0].0, "walk");
        let Reply::Stack(frames) = d.s.query(Query::Stack { thread: s.thread }) else {
            panic!()
        };
        for (k, x, y) in [(1, "1", "2"), (2, "2", "4")] {
            for (e, want) in [("p.x", x), ("p.y", y)] {
                match d.s.query(Query::Evaluate {
                    text: e.into(),
                    frame: Some(frames[k].id),
                }) {
                    Reply::Value(v) => {
                        assert_eq!(v.value, want, "optimize {optimize}: frame {k} {e}")
                    }
                    r => panic!("optimize {optimize}: frame {k} {e}: {r:?}"),
                }
            }
        }
        d.s.resume(Resume::Continue);
        // psum(0) of some player: frame 1 is psum(1) with k = mine, frame
        // 2 psum(2) with k = 2 * mine, read from that player's stack.
        let s = d.stop().expect("psum's base case");
        assert_eq!(d.stack(s.thread)[0].0, "psum");
        let k1: f64 = local_of(&d, s.thread, 1, "k")
            .expect("k")
            .parse()
            .expect("a number");
        let k2: f64 = local_of(&d, s.thread, 2, "k")
            .expect("k")
            .parse()
            .expect("a number");
        assert!(
            k1 >= 1.0 && k2 == 2.0 * k1,
            "optimize {optimize}: k {k1}, {k2}"
        );
    }
}

/// Packed structs (A5): a global, a local, and a local dead across a
/// recursive call (one live across it is refused: E0464), each one array
/// variable.
const PACKED: &str = "#[packed]
struct P {
    x: Number,
    y: Number,
}
global g: P = P { x: 1, y: 2 };
global zero: Number = 0;
global one: Number = 0;
global out: Number = 0;

#[subroutine(global)]
fn walk(n: Number) -> Number {
    if n == zero {
        return zero;
    }
    let p = P { x: n, y: n * 2 };
    let t = p.x * 10 + p.y;
    let r = walk(n - one);
    r + t
}

#[test]
fn packed() {
    zero = 0;
    one = 1;
    let q = P { x: 5, y: 6 };
    out = q.x + g.y;
    out = out + q.y + walk(2);
}
";

/// The children of the variable `name` in scope `scope` of the top frame,
/// and that variable's own children reference.
fn fields_of(d: &Driver, thread: u32, scope: &str, name: &str) -> (u32, Vec<VarOut>) {
    let vars = d.scope(thread, scope);
    let v = named(&vars, name);
    (v.reference, d.children(v))
}

#[test]
fn packed_fields_show_and_can_be_set_on_their_own() {
    for optimize in [false, true] {
        let target = Target {
            optimize,
            ..test("packed")
        };
        let mut d = start(PACKED, target, &[27, 28]);
        let s = d.stop().expect("a stop on line 27");
        for (scope, name, x, y) in [("Globals", "g", "1", "2"), ("Locals", "q", "5", "6")] {
            let (r, fields) = fields_of(&d, s.thread, scope, name);
            assert_eq!(named(&fields, "x").value, x, "optimize {optimize}: {name}");
            assert_eq!(named(&fields, "y").value, y, "optimize {optimize}: {name}");
            // A field is set on its own: its sibling keeps its value.
            let set = d.s.query(Query::SetVariable {
                reference: r,
                name: "y".into(),
                value: "40".into(),
            });
            assert!(
                matches!(set, Reply::Value(_)),
                "optimize {optimize}: {name}: {set:?}"
            );
            let (_, fields) = fields_of(&d, s.thread, scope, name);
            assert_eq!(named(&fields, "x").value, x, "optimize {optimize}: {name}");
            assert_eq!(
                named(&fields, "y").value,
                "40",
                "optimize {optimize}: {name}"
            );
            // A watch is on a variable, and a field is not one.
            let w = d.s.query(Query::WatchTarget {
                reference: r,
                name: "y".into(),
            });
            assert!(
                matches!(w, Reply::Watch(None)),
                "optimize {optimize}: {name}: {w:?}"
            );
        }
        // The program sees the values set, and so does a replay.
        let next = d.go(Resume::Next).expect("line 28");
        assert_eq!(Driver::line(&Some(next)), 28);
        assert_eq!(d.eval("out"), "45", "optimize {optimize}");
        d.go(Resume::StepBack).expect("back to 27");
        d.go(Resume::Next).expect("28 again");
        assert_eq!(d.eval("out"), "45", "optimize {optimize}");
        assert_eq!(d.eval("q.y"), "40", "optimize {optimize}");
    }
}

#[test]
fn a_packed_local_in_an_outer_recursive_frame_is_not_the_callees() {
    for optimize in [false, true] {
        let target = Target {
            optimize,
            ..test("packed")
        };
        let mut d = start(PACKED, target, &[14]);
        let s = d.stop().expect("walk's base case");
        // Frame k out is walk(k): its `p` is dead across the call, so not
        // live there (the callee's `p` is in its variable), and `t` was
        // saved: 10k + 2k.
        for (k, t) in [(1, "12"), (2, "24")] {
            assert_eq!(
                local_of(&d, s.thread, k, "t").as_deref(),
                Some(t),
                "optimize {optimize}"
            );
            let Reply::Stack(frames) = d.s.query(Query::Stack { thread: s.thread }) else {
                panic!()
            };
            for e in ["p.x", "p.y"] {
                let got = match d.s.query(Query::Evaluate {
                    text: e.into(),
                    frame: Some(frames[k].id),
                }) {
                    Reply::Value(v) => v.value,
                    Reply::Error(e) => e,
                    r => panic!("{r:?}"),
                };
                assert!(
                    got.contains("not live"),
                    "optimize {optimize}: frame {k} {e} = {got}"
                );
            }
        }
    }
}

/// `val` is written straight to `gb`, and its copy on line 12 goes.
const STRAIGHT: &str = "\
global ga: Number = 1;
global gb: Number = 0;

rule \"r\" {
    wait(1);
    let mut val = 0;
    if ga > 0 {
        val = ga * 7;
    } else {
        val = ga + 5;
    }
    gb = val;
    gb += 1;
    let unused = val;
    ga = gb;
}
";

#[test]
fn a_local_written_straight_to_a_variable_shows_until_that_changes() {
    let target = Target {
        optimize: true,
        ..Target::default()
    };
    let mut d = start(STRAIGHT, target, &[8, 12, 15]);
    let at = |d: &mut Driver| {
        let s = d.stop().expect("a stop");
        let line = s.at.as_ref().unwrap().line;
        let v = named(&d.scope(s.thread, "Locals"), "val").value.clone();
        d.s.resume(Resume::Continue);
        (line, v)
    };
    assert_eq!(at(&mut d), (8, "0".to_string()));
    // The copy has no code left: the breakpoint is on the line after it.
    assert_eq!(at(&mut d), (13, "7".to_string()));
    // `gb` is 8 now, which `val` never was; `unused`, not in the program,
    // still reads it in the source.
    let (line, v) = at(&mut d);
    assert_eq!(line, 15);
    assert!(v.contains("not live"), "{v}");
}
