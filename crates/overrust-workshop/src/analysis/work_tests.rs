//! The work analysis (W0602) against the paths of the rule's own graph:
//! what the walk over the statements reports is at least the work of every
//! path, and in a list without loops hardly more than the heaviest one.

use super::super::{Ctx, Options, analyze};
use crate::ir::{Expr, Program};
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
fn block(r: &mut Rng, depth: u32, over: &mut f64) -> String {
    let mut s = String::new();
    for _ in 0..=r.below(4) {
        match r.below(if depth == 0 { 8 } else { 12 }) {
            0 | 1 => s += "Global.x = Global.b + 1;\n",
            2 => s += "Wait(0.016, Ignore Condition);\n",
            3 => s += "Wait Until(Global.b == 1, 1);\n",
            4 => s += &format!("Skip({});\n", r.below(9)),
            5 => s += &format!("Skip If(Global.b == 2, {});\n", r.below(9)),
            6 => s += "Skip If(Global.b == 2, True);\n",
            7 if r.below(4) == 0 => s += "Skip(Global.c);\n",
            7 => s += "Global.b = 3;\n",
            _ => {
                let body = block(r, depth - 1, over);
                s += &format!("If(Global.b == 4);\n{body}");
                *over += 3.0;
                if r.below(3) == 0 {
                    let body = block(r, depth - 1, over);
                    s += &format!("Else If(Global.b == 5);\n{body}");
                    *over += 2.0;
                }
                if r.below(3) == 0 {
                    let body = block(r, depth - 1, over);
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
        let text = block(&mut r, 3, &mut over);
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

/// Every action that moves control, in `For`s and `While`s, in the rule
/// and in a subroutine it calls.
fn control(r: &mut Rng, depth: u32, sub: bool) -> String {
    let mut s = String::new();
    for _ in 0..=r.below(4) {
        // A condition or count that is the same every time, now and then.
        let fixed = ["True", "False"][r.below(2) as usize];
        match r.below(if depth == 0 { 20 } else { 30 }) {
            0..=2 => s += "Global.x = Global.b + 1;\n",
            3 => s += "Wait(0.016, Ignore Condition);\n",
            4 => s += "Wait Until(Global.b == 1, 1);\n",
            5 => s += &format!("Skip({});\n", r.below(9)),
            6 => s += &format!("Skip If(Global.b == 2, {});\n", r.below(9)),
            7 if r.below(2) == 0 => s += "Skip(Global.c);\n",
            7 => match r.below(5) {
                0 => s += "Skip(2000);\n",
                1 => s += &format!("Skip If({fixed}, {});\n", r.below(9)),
                2 => s += &format!("Loop If({fixed});\n"),
                3 => s += &format!("Abort If({fixed});\n"),
                _ => s += "disabled Wait(1, Ignore Condition);\n",
            },
            8 | 9 => s += "Break;\n",
            10 | 11 => s += "Continue;\n",
            12 => s += "Loop;\n",
            13 => s += "Loop If(Global.b == 2);\n",
            14 => s += "Loop If Condition Is False;\n",
            15 => s += "Loop If Condition Is True;\n",
            16 => s += "Abort If(Global.b == 2);\n",
            17 if r.below(2) == 0 => s += "Abort;\n",
            17 => s += "Abort If Condition Is True;\n",
            18 => s += "Abort If Condition Is False;\n",
            19 if !sub => s += "Call Subroutine(sub);\n",
            19 => s += "Start Rule(sub, Restart Rule);\n",
            20..=22 => {
                // Each list its own variables: a body that writes its
                // loop's variable is not modelled.
                let v = match (sub, depth) {
                    (true, _) => "m",
                    (false, 2) => "i",
                    (false, _) => "j",
                };
                let stop = ["Global.c", "3", "3", "3", "1", "0", "5"][r.below(7) as usize];
                let start = if r.below(6) == 0 { 2 } else { 0 };
                let body = control(r, depth - 1, sub);
                s += &format!("For Global Variable({v}, {start}, {stop}, 1);\n{body}End;\n");
            }
            23 | 24 => {
                let c = ["True", "False", "Global.b == 6", "Global.b == 6"][r.below(4) as usize];
                let body = control(r, depth - 1, sub);
                s += &format!("While({c});\n{body}End;\n");
            }
            _ => {
                let body = control(r, depth - 1, sub);
                let c = if r.below(8) == 0 {
                    fixed
                } else {
                    "Global.b == 4"
                };
                s += &format!("If({c});\n{body}");
                if r.below(3) == 0 {
                    let body = control(r, depth - 1, sub);
                    s += &format!("Else If(Global.b == 5);\n{body}");
                }
                if r.below(2) == 0 {
                    let body = control(r, depth - 1, sub);
                    s += &format!("Else;\n{body}");
                    // A second `Else` is an action that goes to the `End`.
                    if r.below(3) == 0 {
                        let body = control(r, depth - 1, sub);
                        s += &format!("Else;\n{body}");
                    }
                }
                s += "End;\n";
            }
        }
    }
    s
}

/// A rule and the subroutine it may call. The condition, if any, reads a
/// variable nothing writes.
fn with_subroutine(actions: &str, sub: &str, conditions: bool) -> Program {
    let c = if conditions {
        "conditions { Global.k == 0; }"
    } else {
        ""
    };
    let src = format!(
        "variables {{ global: 0: x 1: b 2: c 3: i 4: j 5: k 6: m }}\nsubroutines {{ 0: sub }}\nrule(\"r\") {{ event {{ Ongoing - Global; }} {c} actions {{\n{actions}}} }}\nrule(\"s\") {{ event {{ Subroutine; sub; }} actions {{\n{sub}}} }}"
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{src}", d.list);
    p
}

/// One run of the flattened lists by the rules of the game, not by the
/// graph the analysis reads: the most work between two waits it does.
/// Conditions are picked at random; a `For` of unknown stop turns at most
/// once.
fn run(cx: &Ctx<'_>, r: &mut Rng, seen: &mut [u32; 4]) -> f64 {
    let v = |e| f64::from(cx.f.values(e)) * 0.25;
    let num = |e| super::super::facts::number(cx.p, e);
    let conditions = !cx.p.rules[0].conditions.is_empty();
    let (mut at, mut back): ((usize, usize), Option<usize>) = ((0, 0), None);
    let (mut since, mut most, mut waited) = (0.0f64, 0.0f64, false);
    let mut vars = [0.0f64; 8];
    let stop_of_unknown = r.below(2) as f64;
    for _ in 0..600 {
        let (rule, pc) = at;
        let ins = &cx.bodies[rule].as_ref().expect("enabled").ins;
        let Some(&i) = ins.get(pc) else {
            match back.take() {
                Some(to) => at = (0, to),
                None => break,
            }
            continue;
        };
        let mut truth = |e| match cx.p.expr(e) {
            Expr::Value(..) if num(e).is_some() => num(e) != Some(0.0),
            _ => r.below(2) == 0,
        };
        let abort = ins.len();
        let (cost, next) = match i {
            Ins::If { cond, mut next } => {
                let to = if truth(cond) {
                    pc + 1
                } else {
                    loop {
                        match ins[next] {
                            Ins::ElseIf { cond, next: n, .. } if !truth(cond) => next = n,
                            _ => break next + 1,
                        }
                    }
                };
                (1.0 + v(cond), to)
            }
            Ins::ElseIf { end, .. } | Ins::Else { end } => (1.0, end + 1),
            Ins::End { back: None } => (1.0, pc + 1),
            Ins::End { back: Some(h) } => match ins[h] {
                Ins::For { var, stop, .. } => {
                    let x = &mut vars[usize::from(var.0)];
                    *x += 1.0;
                    let stop = num(stop).unwrap_or(stop_of_unknown);
                    (1.0, if *x < stop { h + 1 } else { pc + 1 })
                }
                _ => (1.0, h),
            },
            Ins::While { cond, end } => (1.0 + v(cond), if truth(cond) { pc + 1 } else { end + 1 }),
            Ins::For {
                var,
                start,
                stop,
                step,
                end,
                ..
            } => {
                let first = num(start).expect("constant");
                vars[usize::from(var.0)] = first;
                let enters = num(stop).unwrap_or(stop_of_unknown) > first;
                (
                    1.0 + v(start) + v(stop) + v(step),
                    if enters { pc + 1 } else { end + 1 },
                )
            }
            Ins::Break(Some(h)) => {
                seen[0] += 1;
                let (Ins::For { end, .. } | Ins::While { end, .. }) = ins[h] else {
                    panic!("a loop")
                };
                (1.0, end + 1)
            }
            Ins::Continue(Some(h)) => {
                seen[1] += 1;
                match ins[h] {
                    Ins::For { end, .. } => (1.0, end),
                    _ => (1.0, h),
                }
            }
            Ins::Break(None) | Ins::Continue(None) => (1.0, pc + 1),
            // A skip counts it; it does no work.
            Ins::Disabled => (0.0, pc + 1),
            Ins::Act { id, args } => {
                let a = cx.a;
                // For `Loop If`, `Abort If` and `Skip If`, whose condition
                // is their first argument.
                let tested = [a.loop_if, a.abort_if, a.skip_if].contains(&id);
                let passes = tested && truth(args[0]);
                // The rule's conditions: true until something else runs.
                let held = !conditions || !waited || r.below(2) == 0;
                let to = if id == a.abort
                    || (id == a.abort_if && passes)
                    || (id == a.abort_if_true && held)
                    || (id == a.abort_if_false && !held)
                {
                    seen[2] += 1;
                    abort
                } else if id == a.r#loop
                    || (id == a.loop_if && passes)
                    || (id == a.loop_if_true && held)
                    || (id == a.loop_if_false && !held)
                {
                    seen[3] += 1;
                    0
                } else if id == a.skip {
                    let n = num(args[0]).unwrap_or_else(|| r.below(9) as f64);
                    pc + 1 + n as usize
                } else if id == a.skip_if && passes {
                    pc + 1 + num(args[1]).expect("constant") as usize
                } else {
                    pc + 1
                };
                (1.0 + args.iter().map(|&e| v(e)).sum::<f64>(), to)
            }
        };
        since += cost;
        most = most.max(since);
        at = (rule, next);
        if let Ins::Act { id, args } = i {
            if id == cx.a.wait || (id == cx.a.wait_until && r.below(2) == 0) {
                (since, waited) = (0.0, true);
            }
            if id == cx.a.call && cx.sub_of(args).is_some() {
                (at, back) = ((1, 0), Some(next));
            }
        }
    }
    most
}

#[test]
fn no_run_of_a_rule_does_more_than_reported() {
    let mut r = Rng(4_506);
    let mut seen = [0u32; 4];
    let (mut programs, mut bounded, mut under) = (0u32, 0u32, Vec::new());
    let mut once = 0u32;
    for _ in 0..20_000 {
        let main = control(&mut r, 2, false);
        let sub = control(&mut r, 1, true);
        let p = with_subroutine(&main, &sub, r.below(3) == 0);
        // A budget small enough for these rules to pass.
        let o = Options {
            tick_budget: 40.0,
            ..Options::default()
        };
        let cx = Ctx::new(&p, &o);
        let report = analyze(&p, &o);
        let mut got = report.stretches[0].work;
        programs += 1;
        if got.is_infinite() {
            if report.findings.iter().any(|f| f.code == "W0601") {
                continue;
            }
            // Without W0601 only where a `For` has no known length, or a
            // constant condition leaves code that never runs (which is
            // priced all the same).
            let text = format!("{main}{sub}");
            assert!(
                ["Global.c, 1);", "(True)", "(False)"]
                    .iter()
                    .any(|x| text.contains(x)),
                "unbounded and not reported:\n{main}--\n{sub}"
            );
            once += 1;
            // No run does more than the budget, or than the floor W0602
            // gives (in whole units).
            got = report
                .findings
                .iter()
                .find(|f| f.code == "W0602")
                .map_or(o.tick_budget, |f| {
                    let n = f.message.split_once("at least ").expect("a floor").1;
                    let n = n.split_once(' ').expect("its unit").0;
                    n.parse::<f64>().expect("a number") + 0.5
                });
        }
        bounded += 1;
        let most = (0..30)
            .map(|_| run(&cx, &mut r, &mut seen))
            .fold(0.0, f64::max);
        if most > got {
            under.push((
                main.len() + sub.len(),
                got,
                most,
                format!("{main}--\n{sub}"),
            ));
        }
    }
    under.sort_by_key(|u| u.0);
    assert!(
        under.is_empty(),
        "{} of {programs} under-reported; the shortest: {} for {}\n{}",
        under.len(),
        under[0].1,
        under[0].2,
        under[0].3
    );
    assert!(bounded > 8_000, "{bounded} of {programs}");
    assert!(once < programs / 20, "{once} of {programs}");
    assert!(seen.iter().all(|&n| n > 1_000), "{seen:?}");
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

/// `--goal size` writes the step 1 of a `For` as `True`: the turns are
/// counted, and the loop is as bounded, as with the 1.
#[test]
fn a_for_by_true_is_bounded_as_by_1() {
    for (start, stop, body) in [
        ("0", "5", "Global.x += 1;"),
        ("0", "100", "Global.x = 1;"),
        ("2", "Count Of(All Players(All Teams))", "Global.x += 1;"),
        ("0", "Global.b", "Wait(0.016, Ignore Condition);"),
    ] {
        let run = |step: &str| {
            let text = format!("For Global Variable(i, {start}, {stop}, {step});\n{body}\nEnd;\n");
            let out = analyze(&parse(&text), &Options::default());
            let found: Vec<String> = (out.findings.iter())
                .map(|f| format!("{} {}", f.code, f.message))
                .collect();
            (out.stretches.first().map(|s| s.work), found)
        };
        let by_one = run("1");
        assert_eq!(by_one, run("True"), "{start} {stop}");
        if body.starts_with("Global.x") && stop.len() < 4 {
            assert!(by_one.0.is_some_and(f64::is_finite), "{by_one:?}");
        }
    }
}
