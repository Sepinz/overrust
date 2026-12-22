//! The work analysis (W0602) against the paths of the rule's own graph:
//! what the walk over the statements reports is at least the work of every
//! path, and in a list without loops hardly more than the heaviest one.

use super::super::{Ctx, Options, analyze};
use crate::ir::Program;
use crate::parse_workshop;
use crate::sim::exec::Ins;
use overrust_syntax::Diagnostics;

fn parse(actions: &str) -> Program {
    let src = format!(
        "variables {{ global: 0: x 1: b 2: c 3: i 4: j }}\nrule(\"r\") {{ event {{ Ongoing - Global; }} actions {{\n{actions}}} }}"
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{src}", d.list);
    p
}

fn work(actions: &str) -> f64 {
    analyze(&parse(actions), &Options::default()).stretches[0].work
}

/// A small generator (a fixed sequence: a failure repeats).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % n
    }
}

/// Random actions with skips of every kind. `over` counts what the walk may
/// add to a path: it prices an `If`'s `End` and each condition whether or
/// not the path meets them.
fn block(r: &mut Rng, depth: u32, loops: bool, over: &mut f64) -> String {
    let mut s = String::new();
    for _ in 0..=r.below(4) {
        if loops && r.below(10) == 0 {
            s += match r.below(5) {
                0 => "Loop;\n",
                1 => "Loop If(Global.b == 2);\n",
                2 => "Loop If(False);\n",
                3 => "Loop If Condition Is False;\n",
                _ => "Wait(0.016, Ignore Condition);\nLoop;\n",
            };
            continue;
        }
        match r.below(if depth == 0 { 8 } else { 12 }) {
            0 | 1 => s += "Global.x = Global.b + 1;\n",
            2 => s += "Wait(0.016, Ignore Condition);\n",
            3 => s += "Wait Until(Global.b == 1, 1);\n",
            4 => s += &format!("Skip({});\n", r.below(9)),
            5 => s += &format!("Skip If(Global.b == 2, {});\n", r.below(9)),
            6 => s += "Skip If(Global.b == 2, True);\n",
            7 if r.below(4) == 0 => s += "Skip(Global.c);\n",
            7 => s += "Global.b = 3;\n",
            8 | 9 if loops => {
                let v = if depth == 2 { "i" } else { "j" };
                let body = block(r, depth - 1, loops, over);
                s += &format!("For Global Variable({v}, 0, 3, 1);\n{body}End;\n");
            }
            _ => {
                let body = block(r, depth - 1, loops, over);
                s += &format!("If(Global.b == 4);\n{body}");
                *over += 3.0;
                if r.below(3) == 0 {
                    let body = block(r, depth - 1, loops, over);
                    s += &format!("Else If(Global.b == 5);\n{body}");
                    *over += 2.0;
                }
                if r.below(3) == 0 {
                    let body = block(r, depth - 1, loops, over);
                    s += &format!("Else;\n{body}");
                }
                s += "End;\n";
            }
        }
    }
    s
}

/// Each node's own work, and whether a stretch may end and must end there.
fn nodes(cx: &Ctx<'_>) -> Vec<(f64, bool, bool)> {
    let body = cx.bodies[0].as_ref().expect("enabled");
    let v = |e| f64::from(cx.f.values(e)) * 0.25;
    body.ins
        .iter()
        .map(|i| match *i {
            Ins::If { cond, .. } => (1.0 + v(cond), false, false),
            Ins::Act { id, args } => (
                1.0 + args.iter().map(|&e| v(e)).sum::<f64>(),
                id == cx.a.wait || id == cx.a.wait_until,
                id == cx.a.wait,
            ),
            Ins::For {
                start, stop, step, ..
            } => (1.0 + v(start) + v(stop) + v(step), false, false),
            _ => (1.0, false, false),
        })
        .collect()
}

#[test]
fn without_loops_the_heaviest_path_is_found() {
    let mut r = Rng(20_261_222);
    let mut with_both = 0;
    for _ in 0..4000 {
        let mut over = 0.0;
        let text = block(&mut r, 3, false, &mut over);
        let p = parse(&text);
        let o = Options::default();
        let cx = Ctx::new(&p, &o);
        let own = nodes(&cx);
        let g = &cx.bodies[0].as_ref().expect("enabled").g;
        // Every edge goes forward: the most work since the last wait.
        let mut at = vec![f64::NEG_INFINITY; own.len() + 1];
        at[0] = 0.0;
        let mut most: f64 = 0.0;
        for (pc, &(cost, _, must)) in own.iter().enumerate() {
            if at[pc] < 0.0 {
                continue;
            }
            let here = at[pc] + cost;
            most = most.max(here);
            let next = if must { 0.0 } else { here };
            for &t in &g.succ[pc] {
                at[t as usize] = at[t as usize].max(next);
            }
        }
        let got = work(&text);
        assert!(got >= most, "{got} is less than a path's {most}:\n{text}");
        assert!(got <= most + over, "{got}, the paths {most}:\n{text}");
        with_both += u32::from(text.contains("Skip") && text.contains("Wait("));
    }
    assert!(with_both > 500, "{with_both}");
}

/// Walks random paths, each `For` counted by its variable as the game
/// does. A path that goes round a `Loop` without waiting grows until it
/// passes any finite bound, so such a rule must be reported as unbounded,
/// and an unbounded one as W0601.
#[test]
fn with_loops_no_path_does_more_than_reported() {
    let mut r = Rng(4_506);
    let (mut jumped_in, mut restarted, mut bounded_loops) = (0, 0, 0);
    for _ in 0..6000 {
        let text = block(&mut r, 2, true, &mut 0.0);
        let p = parse(&text);
        let o = Options::default();
        let cx = Ctx::new(&p, &o);
        let own = nodes(&cx);
        let body = cx.bodies[0].as_ref().expect("enabled");
        let report = analyze(&p, &o);
        let got = report.stretches[0].work;
        if got.is_infinite() {
            assert!(
                report.findings.iter().any(|f| f.code == "W0601"),
                "unbounded and not reported:\n{text}"
            );
        }
        bounded_loops += u32::from(got.is_finite() && text.contains("Loop"));
        for _ in 0..40 {
            let (mut pc, mut since, mut steps) = (0, 0.0, 0);
            let mut vars = [0.0f64; 256];
            while let Some(&(cost, may, must)) = own.get(pc) {
                since += cost;
                assert!(got >= since, "{got} is less than a path's {since}:\n{text}");
                if must || (may && r.below(2) == 0) {
                    since = 0.0;
                }
                let to = &body.g.succ[pc];
                pc = match body.ins[pc] {
                    // The rule has no conditions: they are always true.
                    Ins::Act { id, .. } if id == cx.a.loop_if_false => pc + 1,
                    Ins::For { var, .. } => {
                        vars[usize::from(var.0)] = 0.0;
                        pc + 1
                    }
                    Ins::End { back: Some(h) } => match body.ins[h] {
                        Ins::For { var, .. } => {
                            let x = &mut vars[usize::from(var.0)];
                            *x += 1.0;
                            if *x < 3.0 { h + 1 } else { pc + 1 }
                        }
                        _ => h,
                    },
                    _ => {
                        let t = to[r.below(to.len() as u64) as usize] as usize;
                        jumped_in += u32::from(body.ins.iter().enumerate().any(|(h, i)| {
                            matches!(*i, Ins::For { end, .. } if pc < h && t > h && t <= end)
                        }));
                        restarted += u32::from(t == 0 && pc > 0);
                        t
                    }
                };
                steps += 1;
                // Only a rule that waits between restarts goes on for ever.
                if steps == 2_000 {
                    break;
                }
            }
        }
    }
    assert!(jumped_in > 500, "{jumped_in}");
    assert!(restarted > 500, "{restarted}");
    assert!(bounded_loops > 300, "{bounded_loops}");
}

/// A `Loop` ends the path it is on: what follows is not part of its stretch.
#[test]
fn a_loop_ends_its_path() {
    const HEAVY: &str = "For Global Variable(i, 0, 100, 1);\nGlobal.x = 1;\nEnd;\n";
    let heavy = 1.75 + 100.0 * 2.25;
    let wait = "Wait(1, Ignore Condition);\n";
    // Behind the wait: round to the start, and on to the wait (1.25). What
    // is after the `Loop` never runs.
    assert_eq!(
        work(&format!("{HEAVY}{wait}Loop;\n{HEAVY}")),
        1.0 + heavy + 1.25
    );
    // The stretch from the last wait to the `Loop` runs on from the start.
    assert_eq!(
        work(&format!("{HEAVY}{wait}{HEAVY}Loop;\n")),
        heavy + 1.0 + heavy + 1.25
    );
}

#[test]
fn a_skip_counts_what_it_goes_past() {
    const HEAVY: &str = "For Global Variable(i, 0, 100, 1);\nGlobal.x = 1;\nEnd;\n";
    // The loop: its head 1.75, a turn 1 + 0.25 and its `End` 1.
    let heavy = 1.75 + 100.0 * 2.25;
    assert_eq!(work(HEAVY), heavy);
    // The wait never runs.
    assert_eq!(
        work(&format!(
            "{HEAVY}Skip(1);\nWait(1, Ignore Condition);\n{HEAVY}"
        )),
        2.0 * heavy + 1.25
    );
    // The work never runs.
    assert_eq!(work(&format!("Skip(3);\n{HEAVY}")), 1.25);
    // Past the end, and a count so large it must not wrap.
    for far in ["30", "1000000000000000000000"] {
        assert_eq!(work(&format!("Skip({far});\n{HEAVY}")), 1.25);
    }
    // Below 0 is 0, and so are False and Null.
    for zero in ["0", "-3", "False", "Null"] {
        assert_eq!(work(&format!("Skip({zero});\n{HEAVY}")), heavy + 1.25);
    }
    // A constant that is computed.
    assert_eq!(work(&format!("Skip(1 + 2);\n{HEAVY}")), 1.75);
}

/// A count the analysis cannot know may skip every wait after it.
#[test]
fn an_unknown_count_errs_towards_more_work() {
    const TURN: &str = "Global.x = 1;\nWait(1, Ignore Condition);\n";
    let text = format!("Global.x = 1;\nSkip(Global.c);\n{TURN}{TURN}Global.x = 1;\n");
    // On through the first action to the wait (1.25): more than any landing.
    assert_eq!(work(&text), 1.25 + 1.25 + 1.25 + 1.25);
    let text = format!(
        "Global.x = 1;\nSkip(Global.c);\nWait(1, Ignore Condition);\n{TURN}Global.x = 1;\n"
    );
    // Past the first wait, on through the second.
    assert_eq!(work(&text), 1.25 + 1.25 + 1.25 + 1.25);
}

/// Out of a loop on any turn, and into one: the turns before it, or the
/// rest, still count.
#[test]
fn skips_out_of_and_into_loops() {
    let out = work(
        "For Global Variable(i, 0, 100, 1);\nGlobal.x = 1;\nSkip If(Global.b == 1, 2);\nWait(1, Ignore Condition);\nEnd;\nFor Global Variable(j, 0, 9, 1);\nEnd;\n",
    );
    // Out on the first turn: the head, the assignment, the skip (its
    // condition is 3 values, its count 1), then the loop after it.
    assert_eq!(out, 1.75 + 1.25 + 2.0 + 1.75 + 9.0);
    // Into the first turn.
    let into = |start: u32| {
        work(&format!(
            "Skip(1);\nFor Global Variable(i, {start}, 100, 1);\nGlobal.x = 1;\nEnd;\n"
        ))
    };
    assert_eq!(into(0), 1.25 + 100.0 * 2.25);
    // The variable was never set: it counts from 0, not from 90.
    assert_eq!(into(90), 1.25 + 100.0 * 2.25);
}
