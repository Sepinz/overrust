//! The debugger, driven as a front end drives it: breakpoints, stepping,
//! variables, watchpoints, exception stops and reverse execution, on
//! small programs whose behaviour is worked out by hand.

use overrust_compiler::MemLoader;
use overrust_compiler::goal::Goal;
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
        self.scope_of(thread, 0, name)
    }

    /// [`Self::scope`] of the frame `at` calls up.
    fn scope_of(&self, thread: u32, at: usize, name: &str) -> Vec<VarOut> {
        let Reply::Stack(frames) = self.s.query(Query::Stack { thread }) else {
            panic!()
        };
        let Reply::Scopes(scopes) = self.s.query(Query::Scopes {
            frame: frames[at].id,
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

/// The statement after the copy is in a loop that changes `gb`: at its
/// second turn `val` is not what `gb` holds.
#[test]
fn a_local_written_straight_to_a_variable_is_not_shown_in_a_loop_after_it() {
    let src = "\
global ga: Number = 1;
global gb: Number = 0;
global gc: Number = 0;
rule \"r\" {
    wait(1);
    let mut val = ga * 3;
    if ga > 0 {
        val = ga * 7;
    }
    gc += 1; // before
    gb = val;
    for i in 0..2 {
        gc = gb; // turn
        gb = gc + 5;
    }
}
";
    let cases = [
        ("before", "val", Some("7")),
        ("turn", "val", None),
        ("turn", "val", None),
    ];
    shows(src, &cases);
}

/// `val` is read in `ga`, and `more` in `gc`, which it was given: each shows
/// until that variable changes, and then not the new value.
const COPIED: &str = "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 4;
fn keep(given: Number, more: Number) {
    gb = given + more;
    gc = gb * 9;
    gb += 1;
}
rule \"r\" {
    wait(0.5);
    let val = ga;
    gb = val;
    gb += 1;
    ga = 59;
    gb += 2;
    keep(gb, gc);
}
";

#[test]
fn a_name_read_in_a_variable_shows_until_that_changes() {
    for optimize in [true, false] {
        let target = Target {
            optimize,
            ..Target::default()
        };
        let mut d = start(COPIED, target, &[5, 7, 13, 15]);
        for (line, name, want) in [
            (13, "val", Some("3")),
            (15, "val", None),
            (5, "more", Some("4")),
            (7, "more", None),
        ] {
            let s = d.stop().expect("a stop");
            assert_eq!(s.at.as_ref().unwrap().line, line);
            let v = named(&d.scope(s.thread, "Locals"), name).value.clone();
            match want {
                Some(w) => assert_eq!(v, w, "{optimize} {line}"),
                None => assert!(v.contains("not live"), "{optimize} {line}: {v}"),
            }
            d.s.resume(Resume::Continue);
        }
    }
}

/// `dead-temp` takes `kept`, which leaves `back` one read: `inline-locals`
/// takes it too, and it is `ga` until the loop changes that. `top` holds
/// its id in a local set twice, as `std::entity::checked_text` did until
/// 2026-12-26; with the library's own the local may show, and then with
/// its own value.
#[test]
fn a_local_taken_after_a_removed_read_does_not_show_a_later_value() {
    let held = "fn top(line: fn() -> Any) -> Hud { let before = text_count(); let mut id: Any = null; \
         if before < 128 { create_hud_text(visible_to: all_players(), header: line()); \
         if text_count() == before + 1 { id = last_text_id(); } } Hud { id: id } }";
    for (top, held) in [(held, true), ("use std::ui::top;", false)] {
        let src = format!(
            "\
use std::entity::Hud;
{top}
global ga: Number = 3;
global gb: Number = 0;
global hud: Hud = Hud::none();
rule \"r\" {{
    for turn in 0..2 {{
        hud = top(|| format!(\"{{}}\", gb));
        let back = ga;
        ga = back;
        for i in 0..2 {{
            ga += 5;
        }}
        let mut kept = back;
        wait(0.3);
    }}
}}
"
        );
        let target = Target {
            optimize: true,
            ..Target::default()
        };
        let mut d = start(&src, target, &[12, 15]);
        for (line, own) in [
            (12, "3"),
            (12, "3"),
            (15, "3"),
            (12, "13"),
            (12, "13"),
            (15, "13"),
        ] {
            let s = d.stop().expect("a stop");
            assert_eq!(s.at.as_ref().unwrap().line, line);
            let v = named(&d.scope(s.thread, "Locals"), "back").value.clone();
            println!("{held} {line}: {v}");
            assert!(
                v.contains("not live") || (!held && v == own),
                "{line}: {v}, its own value is {own}"
            );
            d.s.resume(Resume::Continue);
        }
    }
}

/// What the debugger shows for the names of `cases`, `(mark, name, value)`:
/// at each stop on the line ending in `// mark`, in the frame of the
/// function called there or, with `mark^`, in its caller's. `None`: not live.
fn shows(src: &str, cases: &[(&str, &str, Option<&str>)]) {
    shows_at(Goal::default(), src, cases);
}

fn shows_at(goal: Goal, src: &str, cases: &[(&str, &str, Option<&str>)]) {
    let line = |mark: &str| {
        let end = format!("// {}", mark.trim_end_matches('^'));
        src.lines().position(|l| l.ends_with(&end)).unwrap() as u32 + 1
    };
    let mut lines: Vec<u32> = cases.iter().map(|c| line(c.0)).collect();
    lines.sort_unstable();
    lines.dedup();
    let target = Target {
        optimize: true,
        goal,
        ..Target::default()
    };
    let mut d = start(src, target, &lines);
    for &(mark, name, want) in cases {
        let s = d.stop().expect(mark);
        assert_eq!(s.at.as_ref().unwrap().line, line(mark), "{mark}");
        let v = d.scope_of(s.thread, usize::from(mark.ends_with('^')), "Locals");
        let v = &named(&v, name).value;
        match want {
            Some(w) => assert_eq!(v, w, "{mark}: {name}"),
            None => assert!(v.contains("not live"), "{mark}: {name} = {v}"),
        }
        d.s.resume(Resume::Continue);
    }
}

#[test]
fn a_wait_ends_what_another_rule_may_change() {
    shows(
        "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 4;
rule \"r\" {
    let val = ga;
    gb = val;
    let same = gc;
    gb = same;
    gb += 1; // before
    wait(0.3);
    gb += 2; // changed
    gb += 3; // kept
}
rule \"other\" {
    wait(0.1);
    ga = 7;
}
",
        &[
            ("before", "val", Some("3")),
            ("changed", "val", None),
            ("kept", "same", Some("4")),
        ],
    );
}

#[test]
fn a_chase_may_change_a_variable_no_rule_assigns() {
    shows(
        "\
global ga: Number = 0;
global gb: Number = 0;
rule \"r\" {
    let val = ga;
    gb = val;
    gb += 1; // before
    chase_global_var_at_rate(ga, 10, 1, None);
    wait(1);
    gb += 2; // after
}
",
        &[("before", "val", Some("0")), ("after", "val", None)],
    );
}

#[test]
fn a_loop_comes_round_to_the_lines_before_a_change() {
    shows(
        "\
global ga: Number = 3;
global gb: Number = 0;
fn add(given: Number) {
    gb += given;
    gb += 1; // given
}
rule \"r\" {
    let old = ga;
    gb = old;
    for i in 0..2 {
        gb += 3; // old
        ga += 1;
    }
    for i in 0..2 {
        let new = ga;
        gb = new;
        gb += 4; // new
        ga += 1;
    }
    for i in 0..2 {
        add(i);
    }
}
",
        &[
            ("old", "old", None),
            ("old", "old", None),
            ("new", "new", Some("5")),
            ("new", "new", Some("6")),
            ("given", "given", Some("0")),
            ("given", "given", Some("1")),
        ],
    );
}

/// The caller is at its call while the subroutine runs, waits or not, and
/// while it calls itself.
#[test]
fn a_caller_s_name_ends_when_a_subroutine_may_change_it() {
    shows(
        "\
global ga: Number = 3;
global gb: Number = 0;
#[subroutine]
fn bump() {
    ga = 59;
    gb += 2; // bump
}
#[subroutine]
fn slow() {
    wait(1);
    gb += 2; // slow
}
rule \"r\" {
    let val = ga;
    gb = val;
    gb += 1; // before
    bump();
    gb += 1;
    bump();
    let two = ga;
    gb = two;
    slow();
    gb += 1; // after
    slow();
}
rule \"other\" {
    wait(0.5);
    ga = 7;
}
",
        &[
            ("before", "val", Some("3")),
            ("bump^", "val", None),
            ("bump^", "val", None),
            ("slow^", "two", None),
            ("after", "two", None),
        ],
    );
    shows(
        "\
global ga: Number = 3;
global gb: Number = 0;
#[subroutine]
fn rec(n: Number) {
    let given = ga;
    gb += given;
    gb += 1; // down
    if n > 0 {
        rec(n - 1);
        gb += 1; // up
    } else {
        ga = 59;
        gb += 1; // base
    }
}
rule \"r\" {
    rec(1);
}
",
        &[
            ("down", "given", Some("3")),
            ("down", "given", Some("3")),
            ("base^", "given", None),
            ("up", "given", None),
        ],
    );
}

/// A rule that waits at the end of an `if` is shown at the `if`, whose `End`
/// comes next: before the wait in the source, after it in time.
#[test]
fn a_rule_that_waits_in_an_if_does_not_show_a_later_value() {
    let src = "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 1;
rule \"w\" {
    let val = ga;
    gb = val;
    if gc > 0 {
        if gc > 5 {
            gb += 1;
        } else {
            gb += 2;
            wait(1);
        }
    }
    gb += 3;
}
rule \"o\" {
    wait(0.3);
    ga = 7;
    gb += 100;
}
";
    let target = Target {
        optimize: true,
        ..Target::default()
    };
    let mut d = start(src, target, &[19]);
    let stopped = d.stop().expect("a stop").thread;
    let Reply::Threads(threads) = d.s.query(Query::Threads) else {
        panic!()
    };
    let waiting = threads.iter().find(|t| t.id != stopped).expect("rule w");
    let locals = d.scope(waiting.id, "Locals");
    let v = &named(&locals, "val").value;
    assert!(v.contains("not live"), "{v}");
}

/// A watchpoint stops at the action after the change: here the `End` of the
/// `if`, whose line comes before the change.
#[test]
fn a_watchpoint_at_the_end_of_an_if_does_not_show_a_later_value() {
    let src = "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 1;
rule \"w\" {
    let val = ga;
    gb = val;
    gb += 1;
    if gc > 0 {
        ga = 7;
    }
    gb += 3;
}
";
    let target = Target {
        optimize: true,
        ..Target::default()
    };
    let mut d = start(src, target, &[7]);
    let s = d.stop().expect("the breakpoint");
    assert_eq!(named(&d.scope(s.thread, "Locals"), "val").value, "3");
    let Reply::Watch(Some(w)) = d.s.query(Query::WatchExpr {
        text: "ga".into(),
        frame: None,
    }) else {
        panic!("ga can be watched")
    };
    d.s.set_watches(vec![w]);
    let s = d.go(Resume::Continue).expect("the watchpoint");
    assert_eq!(s.at.as_ref().unwrap().line, 8);
    let locals = d.scope(s.thread, "Locals");
    let v = &named(&locals, "val").value;
    assert!(v.contains("not live"), "{v}");
}

/// `--goal size` puts `set`, called once, into the rule: what it changes
/// ends the ranges of its own names and of the caller's.
#[test]
fn a_subroutine_put_into_its_caller_ends_the_caller_s_ranges() {
    let src = "\
global ga: Number = 3;
global gb: Number = 0;
#[subroutine]
fn set() {
    let own = ga;
    gb = own;
    gb += 1; // own
    ga = 59;
    gb += 2; // changed
}
rule \"one\" {
    wait(0.5);
    let val = ga;
    gb = val;
    gb += 3; // before
    set();
    gb += 4; // after
}
";
    let cases = [
        ("before", "val", Some("3")),
        ("own", "own", Some("3")),
        ("changed", "own", None),
        ("after", "val", None),
    ];
    shows_at(Goal::Size, src, &cases);
}

/// The function called first in a rule has the call's own position.
#[test]
fn a_parameter_shows_in_the_first_call_of_a_rule() {
    shows(
        "\
global ga: Number = 3;
global gb: Number = 0;
fn set(given: Number) {
    gb += given; // in
    gb += 1; // still
    ga = 59;
    gb += 2; // out
}
rule \"r\" {
    set(ga);
    let val = ga;
    gb = val;
    gb += 1; // before
    set(1);
    gb += 1;
}
",
        &[
            ("in", "given", Some("3")),
            ("still", "given", Some("3")),
            ("out", "given", None),
            ("before", "val", Some("59")),
            ("in^", "val", None),
            ("still^", "val", None),
            ("out^", "val", None),
        ],
    );
}

/// The line that calls `bump` still adds its result after `bump` changed
/// `ga`, and is the caller's line meanwhile.
#[test]
fn a_call_that_changes_the_variable_ends_the_range() {
    shows(
        "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 0;
fn bump(given: Number) -> Number {
    gb += given; // in
    ga = 59;
    gb += 2; // out
    return gb * 2;
}
rule \"r\" {
    let val = ga;
    gc = val;
    gc += 1; // before
    gc += bump(ga);
    gc += 1; // after
}
",
        &[
            ("before", "val", Some("3")),
            ("in", "given", Some("3")),
            ("out^", "val", None),
            ("after", "val", None),
        ],
    );
}

/// An inlined body reuses the variable of a caller's local that is not
/// needed any more: the caller's frame must not show the body's value
/// (C7-3).
#[test]
fn a_callers_local_ends_where_the_body_takes_its_variable() {
    shows(
        "\
global ga: Number = 3;
global gb: Number = 0;
fn deep() {
    gb += 1; // early
    let own = ga * 7 + gb;
    gb += own;
    gb += own; // late
}
rule \"r\" {
    let kept = ga + 4;
    let old = ga + 2;
    gb += old;
    gb += old;
    deep();
    gb += kept;
    gb += kept;
}
",
        &[("early^", "old", Some("5")), ("late^", "old", None)],
    );
}

/// A watchpoint can stop on the `End` of an `if`, which has the line of its
/// head: the body has run by then (C7-4).
#[test]
fn a_stop_at_the_end_of_a_block_is_after_its_body() {
    for (head, optimize) in [
        ("if ga > 2 {", true),
        ("if ga > 2 {", false),
        ("if ga > 5 { gb += 2; } else {", true),
        ("if ga > 5 { gb += 2; } else {", false),
    ] {
        let src = format!(
            "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 0;
rule \"r\" {{
    let kept = ga + 4;
    let old = ga + 2;
    gb += old;
    gb += old;
    {head}
        gb += 1;
        let own = ga * 7;
        gb += own;
        gb += own;
        gc += 1;
    }}
    gb += kept;
    gb += kept;
}}
"
        );
        let target = Target {
            optimize,
            ..Target::default()
        };
        let mut d = start(&src, target, &[7]);
        d.stop().expect("the breakpoint");
        let Reply::Watch(Some(w)) = d.s.query(Query::WatchExpr {
            text: "gc".into(),
            frame: None,
        }) else {
            panic!("gc can be watched");
        };
        d.s.set_watches(vec![w]);
        let s = d.go(Resume::Continue).expect("the write of gc");
        assert_eq!(s.at.as_ref().unwrap().line, 9, "{head} {optimize}");
        let v = d.scope(s.thread, "Locals");
        let old = &named(&v, "old").value;
        assert!(old.contains("not live"), "{head} {optimize}: old = {old}");
        assert_eq!(named(&v, "kept").value, "7", "{head} {optimize}");
    }
}

/// The rest of a statement runs after the call in it returns: what the body
/// put in the caller's variables is there (C7-3).
#[test]
fn a_statement_resumed_after_its_call_is_after_the_body() {
    for (stmt, optimize) in [
        ("if pick() > 0 { gb += 1; }", true),
        ("if pick() > 0 { gb += 1; }", false),
        ("gb = pick() + kept;", true),
        ("gb = pick() + kept;", false),
        ("gb = twice() + kept;", true),
        ("gb = twice() + kept;", false),
    ] {
        let src = format!(
            "\
global ga: Number = 3;
global gb: Number = 0;
rule \"r\" {{
    let kept = ga + 4;
    let old = ga + 2;
    gb += old;
    gb += old;
    {stmt}
    gb += kept;
    gb += kept;
}}
fn pick() -> Number {{
    gb += 1;
    let own = ga * 7 + gb;
    gb += own;
    gb += own;
    return gb;
}}
fn twice() -> Number {{
    gb += 2;
    gb += pick();
    return gb;
}}
"
        );
        let target = Target {
            optimize,
            ..Target::default()
        };
        let mut d = start(&src, target, &[16]);
        let mut s = d.stop().expect("the last line of `pick`");
        while s.at.as_ref().unwrap().line != 8 {
            // The rule's frame is the outermost.
            let depth = d.stack(s.thread).len() - 1;
            let v = d.scope_of(s.thread, depth, "Locals");
            let old = &named(&v, "old").value;
            assert!(old.contains("not live"), "{stmt} {optimize}: old = {old}");
            s = d.go(Resume::StepOut).expect("the caller");
        }
        let v = d.scope(s.thread, "Locals");
        let old = &named(&v, "old").value;
        assert!(old.contains("not live"), "{stmt} {optimize}: old = {old}");
        assert_eq!(named(&v, "kept").value, "7", "{stmt} {optimize}");
    }
}

/// A loop comes back to its head, and to the lines before the change, after
/// its body gave a finished local's variable to one of its own (C7-4).
#[test]
fn a_later_pass_of_a_loop_is_after_its_body() {
    let own = [
        ("let own = ga * 7 + gb; wait(0.1); gb += own;", ""),
        (
            "gb += pick();",
            "fn pick() -> Number { let own = ga * 7 + gb; wait(0.1); gb += own; own }",
        ),
    ];
    for (body, pick) in own {
        for optimize in [true, false] {
            let src = format!(
                "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 0;
rule \"r\" {{
    let old = ga + 2;
    wait(0.1);
    gb += old;
    gb += old;
    gb += 100;
    while gc < 3 {{
        gb += 1;
        {body}
        gc += 1;
    }}
    gb += 1;
}}
{pick}
"
            );
            let target = Target {
                optimize,
                ..Target::default()
            };
            let mut d = start(&src, target, &[9, 10, 11]);
            let mut seen = Vec::new();
            for _ in 0..6 {
                let s = d.stop().expect("a stop");
                let v = named(&d.scope(s.thread, "Locals"), "old").value.clone();
                seen.push((s.at.as_ref().unwrap().line, v));
                d.s.resume(Resume::Continue);
            }
            let right = |v: &str| v == "5";
            // The first pass still has it.
            for (line, v) in &seen[..3] {
                assert!(right(v), "{body} {optimize}: line {line}: {seen:?}");
            }
            for (line, v) in &seen[3..] {
                assert!(
                    v.contains("not live"),
                    "{body} {optimize}: line {line}: {seen:?}"
                );
            }
        }
    }
}

/// A `for` goes on to its next pass at its `End`: that
/// writes the counter too, which may start with the finished local's value.
#[test]
fn a_counter_that_goes_on_takes_the_variable() {
    for body in ["gc += i;", "if i > 5 { continue; } gc += i;"] {
        for optimize in [true, false] {
            let src = format!(
                "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 0;
rule \"r\" {{
    let old = ga + 2;
    wait(0.1);
    gb += old;
    gb += old;
    gb += 100;
    while gb < 1000 {{
        gb += 1;
        for i in 5..8 {{
            wait(0.1);
            {body}
        }}
        gb += 200;
    }}
}}
"
            );
            let target = Target {
                optimize,
                ..Target::default()
            };
            let mut d = start(&src, target, &[10]);
            for pass in 0..3 {
                let s = d.stop().expect("the head of the loop");
                let v = named(&d.scope(s.thread, "Locals"), "old").value.clone();
                if pass == 0 {
                    assert_eq!(v, "5", "{body} {optimize}");
                } else {
                    assert!(v.contains("not live"), "{body} {optimize}: {v}");
                }
                d.s.resume(Resume::Continue);
            }
        }
    }
}

/// `loop-builtins` puts one assignment, with the loop's position, in place
/// of the loop: the debugger still knows whose variable it writes.
#[test]
fn a_write_a_pass_moved_takes_the_variable() {
    for own in [
        "let mut own = false; for x in [gb, 2] { if x == 2 { own = true; } }",
        "let mut own = 0; for x in [gb, 2] { if x == 2 { own += 1; } }",
    ] {
        for goal in [Goal::Balanced, Goal::Speed, Goal::Size] {
            let src = format!(
                "\
global ga: Number = 3;
global gb: Number = 0;
global gc: Number = 0;
global keep: Any = 0;
rule \"r\" {{
    let old = ga + 2;
    wait(0.1);
    gb += old;
    gb += old;
    gb += 100;
    while gc < 3 {{
        gb += 1;
        {own}
        wait(0.1);
        keep = [own as Any, own as Any];
        gc += 1;
    }}
}}
"
            );
            let target = Target {
                optimize: true,
                goal,
                ..Target::default()
            };
            let mut d = start(&src, target, &[12]);
            for pass in 0..3 {
                let s = d.stop().expect("the first line of the body");
                let v = named(&d.scope(s.thread, "Locals"), "old").value.clone();
                if pass == 0 {
                    assert_eq!(v, "5", "{own} {goal:?}");
                } else {
                    assert!(v.contains("not live"), "{own} {goal:?}: {v}");
                }
                d.s.resume(Resume::Continue);
            }
        }
    }
}

/// The builds whose subroutines stay subroutines.
fn calling_builds() -> [Target; 3] {
    [
        (false, Goal::Balanced),
        (true, Goal::Balanced),
        (true, Goal::Speed),
    ]
    .map(|(optimize, goal)| Target {
        optimize,
        goal,
        ..Target::default()
    })
}

/// A `#[subroutine]` may take the variable of a caller's local that is not
/// read again: the caller's frame shows that, during the call and after it.
#[test]
fn a_subroutine_that_takes_the_variable_ends_the_callers_local() {
    let src = "\
global ga: Number = 3;
global gb: Number = 0;
#[subroutine]
fn work() {
    wait(0.1);
    let other = 5000 + ga % 7;
    gb = other;
    gb += other;
}
fn outer(_given: Number) {
    work();
}
rule \"r\" {
    let mut own = 8000 + ga % 7;
    let more = 9000 + ga % 7;
    gb = own + more;
    own += 1;
    outer(7000 + ga % 7);
    gb = 3;
}
";
    let mut shared = 0;
    for target in calling_builds() {
        let mut d = start(src, target, &[8, 19]);
        let s = d.stop().expect("in `work`");
        assert_eq!(named(&d.scope(s.thread, "Locals"), "other").value, "5003");
        let own = named(&d.scope_of(s.thread, 2, "Locals"), "own")
            .value
            .clone();
        shared += usize::from(own != "8004");
        assert!(
            own == "8004" || own.contains("not live"),
            "in the call: {own}"
        );
        let s = d.go(Resume::Continue).expect("after the call");
        let own = named(&d.scope(s.thread, "Locals"), "own").value.clone();
        assert!(own == "8004" || own.contains("not live"), "after it: {own}");
    }
    assert!(
        shared > 0,
        "no build shares the variable: the test shows nothing"
    );
}

/// The caller writes a subroutine's parameter: it is the subroutine's.
#[test]
fn a_parameter_shows_the_value_the_caller_wrote() {
    let src = "\
global ga: Number = 3;
global gb: Number = 0;
#[subroutine]
fn work(given: Number) {
    gb += given;
    gb += given;
}
rule \"r\" {
    let handed = 6000 + ga % 7;
    gb = handed;
    work(handed);
    let next = 7000 + ga % 7;
    gb = next;
    work(next);
}
";
    for target in calling_builds() {
        let mut d = start(src, target, &[6]);
        for value in ["6003", "7003"] {
            let s = d.stop().expect("in `work`");
            assert_eq!(named(&d.scope(s.thread, "Locals"), "given").value, value);
            d.s.resume(Resume::Continue);
        }
    }
}

/// A local that is read once is shown in the variable a subroutine left its
/// result in, which the subroutine wrote.
#[test]
fn a_subroutines_result_is_still_the_locals() {
    let src = "\
global ga: Number = 3;
global gb: Number = 0;
#[subroutine]
fn give() -> Number {
    100 + ga
}
#[subroutine]
fn two(m: Number, n: Number) -> Number {
    gb += m + n;
    gb += m;
    m * n
}
rule \"r\" {
    let r = give();
    gb += r;
    let u = two(ga, 4);
    gb += u;
}
";
    for target in calling_builds() {
        let mut d = start(src, target, &[15, 17]);
        for (name, value) in [("r", "103"), ("u", "12")] {
            let s = d.stop().expect("a stop in the rule");
            assert_eq!(named(&d.scope(s.thread, "Locals"), name).value, value);
            d.s.resume(Resume::Continue);
        }
    }
}

/// The values a recursive call saves are found when it is not the first
/// call of its body.
#[test]
fn a_second_call_of_the_body_finds_its_saved_values() {
    let src = "\
global gb: Number = 0;
global gc: Number = 0;
#[subroutine]
fn helper(m: Number) {
    gb += m;
    gb += 1;
}
#[subroutine]
fn rec(n: Number) {
    helper(n);
    if n > 0 {
        rec(n - 1);
        gc += n;
    }
    gb += 1; // here
}
rule \"r\" {
    rec(2);
}
";
    let line = src.lines().position(|l| l.ends_with("// here")).unwrap() as u32 + 1;
    for target in calling_builds() {
        let mut d = start(src, target, &[line]);
        let s = d.stop().expect("in the innermost call");
        let n = |frame| {
            named(&d.scope_of(s.thread, frame, "Locals"), "n")
                .value
                .clone()
        };
        assert_eq!([n(0), n(1), n(2)], ["0", "1", "2"]);
    }
}

/// A value a recursive call does not save, as nothing reads it after the
/// call, is not shown with an inner call's: not in the outer frame during
/// the call, and not in the frame itself after it.
#[test]
fn a_value_not_saved_is_not_an_inner_calls() {
    let src = "\
global gb: Number = 0;
#[subroutine]
fn rec(n: Number) {
    let v = 100 * n;
    gb = v;
    gb += v; // first
    if n > 0 {
        rec(n - 1);
    }
    gb += 1; // last
}
rule \"r\" {
    rec(1);
}
";
    let line = |mark: &str| src.lines().position(|l| l.ends_with(mark)).unwrap() as u32 + 1;
    for target in calling_builds() {
        let mut d = start(src, target, &["// first", "// last"].map(line));
        let show = |d: &Driver, s: &Stopped, frame, name: &str| {
            named(&d.scope_of(s.thread, frame, "Locals"), name)
                .value
                .clone()
        };
        let s = d.stop().expect("outer, first line");
        assert_eq!(show(&d, &s, 0, "n"), "1");
        assert_eq!(show(&d, &s, 0, "v"), "100");
        let s = d.go(Resume::Continue).expect("inner, first line");
        assert_eq!(show(&d, &s, 0, "n"), "0");
        assert_eq!(show(&d, &s, 0, "v"), "0");
        assert!(show(&d, &s, 1, "n").contains("not live"));
        assert!(show(&d, &s, 1, "v").contains("not live"));
        let s = d.go(Resume::Continue).expect("inner, last line");
        assert_eq!(show(&d, &s, 0, "n"), "0");
        let s = d.go(Resume::Continue).expect("outer, last line");
        assert!(show(&d, &s, 0, "n").contains("not live"));
        assert!(show(&d, &s, 0, "v").contains("not live"));
    }
}

/// Two rules that run one `#[subroutine]` at a time share its variables: a
/// run shows what it will read, which may be the other run's.
#[test]
fn overlapping_runs_show_the_shared_value() {
    let src = "\
global gb: Number = 0;
#[subroutine(global)]
fn work(n: Number) {
    let own = n * 3;
    wait(0.1);
    gb += own + n;
    gb += own;
}
rule \"r1\" {
    work(4);
}
rule \"r2\" {
    wait(0.05);
    work(9);
}
";
    for target in calling_builds() {
        let mut d = start(src, target, &[6]);
        let s = d.stop().expect("the first run, after its wait");
        assert_eq!(named(&d.scope(s.thread, "Locals"), "n").value, "9");
        assert_eq!(named(&d.scope(s.thread, "Locals"), "own").value, "27");
    }
}

/// Two recursive calls in one expression, and one in another's argument:
/// each frame shows its own parameter.
#[test]
fn calls_in_one_statement_keep_their_parameters() {
    for call in ["rec(n - 1) + rec(n - 2)", "rec(rec(n - 1) - 3)"] {
        let src = format!(
            "\
global gb: Number = 0;
#[subroutine]
fn rec(n: Number) -> Number {{
    gb += n;
    if n <= 0 {{
        return 1;
    }}
    let sum = {call} + n;
    gb += sum + n;
    return sum + n - n;
}}
rule \"r\" {{
    gb = rec(2);
}}
"
        );
        for target in calling_builds() {
            let mut d = start(&src, target, &[4]);
            let mut stops = 0;
            while let Some(s) = d.stop() {
                stops += 1;
                let depth = frames(&d, s.thread) - 1;
                let shown = |k| named(&d.scope_of(s.thread, k, "Locals"), "n").value.clone();
                assert_eq!(shown(depth - 1), "2", "{call}: the first call");
                if depth > 2 {
                    assert_eq!(shown(1), "1", "{call}: the second");
                }
                d.s.resume(Resume::Continue);
                if stops > 20 {
                    break;
                }
            }
            assert!(stops > 3, "{call}: {stops}");
        }
    }
}

fn frames(d: &Driver, thread: u32) -> usize {
    match d.s.query(Query::Stack { thread }) {
        Reply::Stack(f) => f.len(),
        r => panic!("{r:?}"),
    }
}

/// Both uses of `v` read the function's result, so its assignment is
/// dropped at the default goal: its variable still holds `first`.
#[test]
fn a_local_whose_assignment_is_dropped_is_not_an_earlier_one() {
    let src = "\
global tick: Number = 0;
global ga: Number = 0;
global gb: Number = 0;
#[subroutine]
fn give() -> Number {
    return 3000 + tick;
}
rule \"r\" {
    let first = 9000 + tick;
    ga = first;
    ga += first;
    let v = give();
    gb = v + 2;
    ga = v + 2;
    gb += 1;
}
";
    for target in calling_builds() {
        let mut d = start(src, target, &[13, 14]);
        for _ in 0..2 {
            let s = d.stop().expect("where `v` is read");
            let shown = named(&d.scope(s.thread, "Locals"), "v").value.clone();
            assert!(shown == "3000" || shown.contains("inlined"), "{shown}");
            d.s.resume(Resume::Continue);
        }
    }
}

/// `--goal size` finishes several candidates and keeps one. What was
/// dropped only in another one is not gone from this one.
#[test]
fn a_candidate_build_does_not_hide_a_local() {
    let src = "\
global tick: Number = 0;
global ga: Number = 0;
global gb: Number = 0;
global gc: Number = 0;
global gv: Vector = vector(0, 0, 0);
struct P { x: Number, y: Number }
#[subroutine]
fn give() -> Number {
    tick += 1;
    return 3000 + tick;
}
#[subroutine]
fn inc(n: Number) -> Number {
    return n + 7;
}
#[subroutine]
fn sink(p: Number, q: Number) {
    gc += p;
    gc += q;
}
#[subroutine]
fn mk() -> P {
    return P { x: 500 + tick, y: 600 + tick };
}
fn dbl(n: Number) -> Number {
    n * 2 + tick
}
fn two(n: Number) {
    gb = n + 3;
    ga = n + 3;
}
fn get() -> Number {
    give()
}
fn twice() -> Number {
    let q = give();
    gb = q + 2;
    ga = q + 2;
    let z = inc(q);
    gc = z + 5;
    gb = z + 5;
    z
}
fn part(n: Number) -> P {
    let p = mk();
    gb = p.x + n;
    ga = p.x + n;
    p
}
rule \"r\" {
    let v1 = twice() + twice();
    gb = v1 + 2;
    ga = v1 + 2;
    let v2 = part(1);
    let v3 = part(1);
    sink(v3.x, inc(v2.x));
    if tick >= 0 {
        let v6 = give();
        gv = vector(v6 + 2, v6 + 2, 0); // read
        gb = v1 + 2;
        ga = v1 + 2;
    }
}
";
    shows_at(Goal::Size, src, &[("read", "v6", Some("3003"))]);
}

/// A `#[subroutine]`'s parameter, or a field of one, that the body never
/// reads is passed by no call: it has no value to show, not `null`.
#[test]
fn a_parameter_never_read_is_not_null() {
    let src = "\
global gb: Number = 0;
struct P { x: Number, y: Number }
#[subroutine]
fn work(n: Number, unused: Number, p: P, q: P, many: [P]) {
    gb += n;
    gb += p.x;
}
rule \"r\" {
    let p = P { x: 5 + gb, y: 6 + gb };
    work(4 + gb, 7 + gb, p, p, [p, p]);
    work(5 + gb, 8 + gb, p, p, [p]);
}
";
    for target in calling_builds() {
        let mut d = start(src, target, &[6]);
        let s = d.stop().expect("in the subroutine");
        let locals = d.scope(s.thread, "Locals");
        for name in ["unused", "q", "many"] {
            let shown = &named(&locals, name).value;
            assert_eq!(shown, "<never read: no call passes it>", "{name}");
        }
        assert_eq!(named(&locals, "n").value, "4");
        assert_eq!(d.eval("p.x"), "5");
        for (path, named) in [("unused", "unused"), ("p.y", "p.y"), ("q.x", "q")] {
            let said = d.eval(path);
            let want = format!("`{named}` is never read");
            assert!(said.contains(&want), "{path}: {said}");
        }
    }
}

/// Two calls back into `fa` in one statement save different values. At the
/// size goal `g` is written in place there: its call is gone, and each other
/// call still has its own values.
#[test]
fn a_call_written_in_place_does_not_shift_the_saved_values() {
    let src = "\
global w: Number = 0;
#[subroutine]
fn g(m: Number) -> Number {
    w = m;
    1000 + m * 100
}
#[subroutine]
fn fa(n: Number, p1: Number, p2: Number) -> Number {
    if n > 0 {
        let v = fa(n - 1, g(n - 1), fa(n - 1, 900 + n * 100, 1900 + n * 100) * 0 + 1900 + n * 100);
        w = p2;
    }
    w = p2 + p1;
    p1
}
rule \"r\" {
    let r = fa(3, 1300, 2300);
    w = r;
}
";
    let size = Target {
        optimize: true,
        goal: Goal::Size,
        ..Target::default()
    };
    for target in calling_builds().into_iter().chain([size]) {
        let goal = target.goal;
        let mut d = start(src, target, &[17]);
        let mut seen = 0;
        let mut last = d.stop();
        while let Some(s) = last {
            let locals = d.scope(s.thread, "Locals");
            let number = |name: &str| {
                let v = locals.iter().find(|v| v.name == name)?;
                v.value.parse::<f64>().ok()
            };
            if let (Some(n), Some(p1), Some(p2)) = (number("n"), number("p1"), number("p2")) {
                let want = (1000.0 + n * 100.0, 2000.0 + n * 100.0);
                assert_eq!((p1, p2), want, "{goal:?}: n = {n}, {}", s.text);
                seen += 1;
            }
            last = d.go(Resume::StepIn);
        }
        assert!(seen > 20, "{goal:?}: {seen}");
    }
}

/// A `#[subroutine]` with one call is written in place at the size goal: it
/// is still a frame, with its callers under it.
#[test]
fn a_subroutine_written_in_place_has_its_callers() {
    let src = "\
global w: Number = 0;
#[subroutine]
fn g(m: Number) {
    w = m;
    w = m + 1;
}
#[subroutine]
fn h(k: Number) {
    w = k;
    g(k * 2);
    w = k + 5;
}
rule \"r\" {
    h(3 + w);
    w = 9;
}
";
    let size = Target {
        optimize: true,
        goal: Goal::Size,
        ..Target::default()
    };
    for target in calling_builds().into_iter().chain([size]) {
        let goal = target.goal;
        let mut d = start(src, target, &[5]);
        let s = d.stop().expect("in g");
        let stack = d.stack(s.thread);
        let want = [("g", 5), ("h", 10), ("rule \"r\"", 14)];
        assert_eq!(stack.len(), 3, "{goal:?}: {stack:?}");
        for (f, (name, line)) in stack.iter().zip(want) {
            assert!(name.contains(&f.0) && f.1 == line, "{goal:?}: {f:?}");
        }
        assert_eq!(local_of(&d, s.thread, 0, "m").as_deref(), Some("6"));
        assert_eq!(local_of(&d, s.thread, 1, "k").as_deref(), Some("3"));
        // Out of `g`, then of `h`.
        let s = d.go(Resume::StepOut).expect("in h");
        assert_eq!(d.stack(s.thread).len(), 2, "{goal:?}");
        let s = d.go(Resume::StepOut).expect("in the rule");
        assert_eq!(d.stack(s.thread).len(), 1, "{goal:?}");
    }
}

const BUMPS: &str = "\
global w: Number = 0;
global t: Number = 0;
fn bump(n: Number) {
    w += n;
    t += w % 7;
    big_message(all_players(), w);
    small_message(all_players(), t);
    big_message(all_players(), t);
    small_message(all_players(), w);
}
rule \"one\" {
    for i in 0..2 {
        bump(1);
        wait(0.1);
    }
    bump(2);
}
rule \"two\" {
    wait(1);
    bump(3);
    bump(4);
}
";

/// Statements written once for several places (outlining, at the size goal)
/// are shown where the place that runs them has them: the stack, the
/// breakpoints and the parameter's value.
#[test]
fn shared_statements_are_those_of_the_place_that_runs() {
    let build = |goal, optimize| Target {
        optimize,
        goal,
        ..Target::default()
    };
    let mut shared = false;
    for target in [
        build(Goal::Balanced, false),
        build(Goal::Balanced, true),
        build(Goal::Size, true),
    ] {
        let goal = (target.goal, target.optimize);
        let mut d = start(BUMPS, target, &[8]);
        let calls = [
            (13, "one"),
            (13, "one"),
            (16, "one"),
            (20, "two"),
            (21, "two"),
        ];
        for (line, rule) in calls {
            let s = d.stop().expect("in bump");
            let stack = d.stack(s.thread);
            assert_eq!(stack.len(), 2, "{goal:?}: {stack:?}");
            assert!(stack[0].0.contains("bump") && stack[0].1 == 8, "{stack:?}");
            assert!(
                stack[1].0.contains(rule) && stack[1].1 == line,
                "{goal:?}: {stack:?}, not {rule}:{line}"
            );
            let s = d.go(Resume::Next).expect("the next line");
            assert_eq!(d.stack(s.thread)[0].1, 9, "{goal:?}");
            if line == 13 {
                let s = d.go(Resume::StepOut).expect("after the call");
                assert_eq!(d.stack(s.thread).len(), 1, "{goal:?}");
            }
            d.s.resume(Resume::Continue);
        }
        shared |= target_shares(BUMPS, goal);
    }
    assert!(shared, "the size goal should share the statements");
}

/// The lines and rules of every stop, at `--no-opt` and at the size goal,
/// which must share statements.
fn stops_alike(src: &str, bps: &[u32], how: Resume) -> Vec<(u32, String)> {
    let run = |target: Target| {
        let mut d = start(src, target, bps);
        let mut out = Vec::new();
        let mut at = d.stop();
        while let Some(s) = at {
            let stack = d.stack(s.thread);
            out.push((stack[0].1, stack.last().unwrap().0.clone()));
            assert!(out.len() < 100, "{out:?}");
            at = d.go(how);
        }
        out
    };
    assert!(target_shares(src, (Goal::Size, true)), "nothing is shared");
    let plain = run(Target::default());
    let size = run(Target {
        optimize: true,
        goal: Goal::Size,
        ..Target::default()
    });
    assert_eq!(size, plain, "breakpoints {bps:?}");
    size
}

/// A breakpoint on a call binds to that call's copy of shared statements,
/// and to no other's.
#[test]
fn a_breakpoint_on_a_call_is_not_hit_by_another_call() {
    for (line, rule, times) in [(13, "one", 2), (16, "one", 1), (21, "two", 1)] {
        let stops = stops_alike(BUMPS, &[line], Resume::Continue);
        assert_eq!(stops.len(), times, "{line}: {stops:?}");
        assert!(stops.iter().all(|s| s.1.contains(rule)), "{stops:?}");
    }
}

/// The first of the shared statements is an arrival on its line: the call
/// the compiler made for them has that line too, and is no action of the
/// source.
#[test]
fn a_breakpoint_on_the_first_shared_statement_stops() {
    let src = "\
global w: Number = 0;
rule \"r\" {
    wait(0.1);
    w += 1;
    big_message(all_players(), w);
    small_message(all_players(), w);
    w += 2;
    big_message(all_players(), w);
    small_message(all_players(), w);
    w += 3;
}
rule \"loops\" {
    wait(1);
    for i in 0..3 {
        big_message(all_players(), w);
        small_message(all_players(), w);
    }
}
";
    for (line, times) in [(5, 1), (6, 1), (8, 1), (9, 1), (15, 3), (16, 3)] {
        let stops = stops_alike(src, &[line], Resume::Continue);
        assert_eq!(stops.len(), times, "{line}: {stops:?}");
    }
    // Every line of `bump`, in each of its five runs.
    for line in 4..=9 {
        assert_eq!(stops_alike(BUMPS, &[line], Resume::Continue).len(), 5);
    }
}

/// Whether the build of `src` has shared statements.
fn target_shares(src: &str, (goal, optimize): (Goal, bool)) -> bool {
    let opts = overrust_compiler::Options {
        goal,
        optimize,
        unshipped: !optimize,
        ..Default::default()
    };
    let (c, _) = overrust_compiler::compile_str("t.ovr", src, opts);
    c.output.unwrap().contains("rule(\"_outline")
}
