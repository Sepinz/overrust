use super::*;
use crate::goal::Goal;
use overrust_syntax::Diagnostics;
use overrust_workshop::sim::scenario::ScenarioSet;
use std::cell::Cell;

fn parse(src: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

const VARS: &str =
    "variables { global: 0: a 1: b 2: x 3: y 4: z 5: go 6: k 7: m 8: _tmp0 9: d 10: e 11: g 12: n 13: go2 }
        subroutines { 0: s 1: t }
        rule(\"s\") { event { Subroutine; s; } actions { Global.go = 1; } }
";

/// A program: the shared variables and the rules `rules`.
fn program(rules: &str) -> Program {
    parse(&format!("{VARS}{rules}"))
}

/// A setup rule that waits `wait` seconds and sets `go` to 1, and a rule
/// that runs `body` in a loop of `n` when `go == gate`.
fn late_loop(wait: &str, gate: u8, n: u32, body: &str) -> Program {
    program(&format!(
            "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{ Wait({wait}, Ignore Condition); Global.go = 1; }} }}
            rule(\"hot\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == {gate}; }} actions {{ For Global Variable(_tmp0, 0, {n}, 1); {body} End; Wait(0.016, Ignore Condition); Loop If Condition Is True; }} }}"
        ))
}

const INVARIANT: &str = "If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;";
const REPEATED: &str = "Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y; Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y; Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y;";

/// One rule that waits `wait` seconds, then loops three times over the
/// product of two variables, and takes the product again after the loop
/// (the reviewer's `late_worse`: the five-second decision hoists it).
fn worse(wait: &str) -> Program {
    program(&format!(
            "rule(\"r0\") {{ event {{ Ongoing - Global; }} actions {{
                Wait({wait}, Ignore Condition);
                For Global Variable(_tmp0, 0, 3, 1);
                    Global.y += Global.g * Global.e;
                    Global.x = (((Global.d + Global.b) - 1) * ((Global.a * Global.k) - 1)) + Global._tmp0;
                    If((((Global.d + Global.b) - 1) * ((Global.a * Global.k) - 1)) > 13);
                        Global.y += Global.g * Global.e;
                    End;
                End;
                Global.x = Global.g * Global.e;
                Wait(0.25, Ignore Condition);
                Loop If Condition Is True; }} }}"
        ))
}

fn worlds() -> Vec<&'static overrust_workshop::sim::scenario::Scenario> {
    ScenarioSet::default().list()
}

fn short(p: &Program) -> Vec<Profile> {
    crate::profile_scenarios(p, &worlds(), false, None, true, crate::PROFILE_TICKS)
}

/// The runner of `Run`, counting the longer runs it is asked for.
fn runner(longer: &Cell<u32>) -> impl Fn(&Program, u32) -> Vec<Profile> + use<'_> {
    move |p: &Program, ticks: u32| {
        if ticks == LONGEST {
            longer.set(longer.get() + 1);
        }
        crate::profile_scenarios(p, &worlds(), false, None, true, ticks)
    }
}

fn measured(ps: (&Program, &Program), ticks: u32) -> Option<(f64, f64)> {
    crate::measure_work(ps, &worlds(), ticks)
}

/// Hoists `p` as [`hoist`] does with the real measure; the number of
/// longer profiles taken, and whether the result is the extended one.
fn hoisted(p: &mut Program, goal: Goal) -> (u32, bool) {
    let longer = Cell::new(0);
    let run = runner(&longer);
    let ps = short(p);
    let (_, _, extended) = hoist(p, ps, goal, (&run, &measured));
    (longer.get(), extended)
}

/// What the first profile alone decides for `p`.
fn first_decision(p: &Program, goal: Goal) -> Program {
    let mut q = p.clone();
    crate::hoist::hoist(&mut q, envelope_of(&short(p)).as_ref(), goal);
    q
}

/// A move in a loop that starts after the first profile makes the
/// program profile 60 seconds; a loop that starts in time, a start that
/// is out of reach, and one that nothing starts do not.
#[test]
fn hoisting_looks_further_only_for_code_that_waits_for_its_start() {
    // (wait, gate, runs of the longer profile, whether it is hoisted)
    for (wait, gate, runs, moved) in [
        ("1", 1, 0, true),
        ("8", 1, 1, true),
        ("90", 1, 0, false),
        // Too few seconds of it would be profiled.
        ("57", 1, 0, false),
        ("50", 1, 1, true),
        // `go` is set to 1, never to 2: the rule is not started.
        ("8", 2, 0, false),
    ] {
        let mut p = late_loop(wait, gate, 60, INVARIANT);
        let start = p.rules.clone();
        let (n, extended) = hoisted(&mut p, Goal::Speed);
        let what = format!("wait {wait}, gate {gate}");
        assert_eq!(n, runs, "{what}");
        assert_eq!(extended, runs > 0, "{what}");
        assert_eq!(p.rules != start, moved, "{what}");
    }
}

/// A loop that cannot be hoisted for want of work to save (two trips),
/// a hoist in an action that ran, one that saves elements outright:
/// none of them is priced by late work, so none takes a longer profile.
#[test]
fn only_moves_that_late_work_could_decide_take_a_longer_profile() {
    // Two trips: not a loop that is likely to run often (M15).
    let mut p = late_loop("8", 1, 2, INVARIANT);
    assert_eq!(hoisted(&mut p, Goal::Speed).0, 0, "two trips");
    // A loop of unknown length in a loop that may run once: nested, but
    // not known to run often (what `hot` takes, and `counted` does not).
    let mut p = program(
        "rule(\"start\") { event { Ongoing - Global; } actions {
                Wait(8, Ignore Condition);
                While(True);
                    For Global Variable(_tmp0, 0, Global.n, 1);
                        Global.b += ((Global.k * Global.m) + 3);
                    End;
                    Wait(0.1, Ignore Condition);
                End; } }",
    );
    assert_eq!(hoisted(&mut p, Goal::Speed).0, 0, "unknown trips");
    // The loop is in an action of the rule that ran (an `if` never
    // taken), not in one after the wait (M16).
    let mut p = program(
        "rule(\"start\") { event { Ongoing - Global; } actions {
                If(Global.go == 2);
                    For Global Variable(_tmp0, 0, 60, 1);
                        If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;
                    End;
                End;
                Wait(8, Ignore Condition); Global.go = 1; } }",
    );
    assert_eq!(hoisted(&mut p, Goal::Speed).0, 0, "branch not taken");
    // Three copies in the loop: moving it saves elements, and costs
    // work only the profile could price, which a few elements do not
    // pay a longer profile for.
    let e = "((Global.k * Global.m) + 3)";
    let mut p = program(&format!(
        "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(8, Ignore Condition);
                For Global Variable(_tmp0, 0, 60, 1);
                    Global.b += {e}; Global.a += {e}; Global.x += {e};
                End; }} }}"
    ));
    assert_eq!(
        hoisted(&mut p, Goal::Speed).0,
        0,
        "saves elements, costs work"
    );
    // Five copies of the value, four of them outside the loop: moving
    // it saves elements and work, and needs no profile (M17).
    let e = "((Global.k * Global.m) + 3)";
    let mut p = program(&format!(
        "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(8, Ignore Condition);
                Global.x = {e}; Global.y = {e}; Global.z = {e}; Global.a = {e};
                For Global Variable(_tmp0, 0, 60, 1); Global.b += {e}; End; }} }}"
    ));
    assert_eq!(hoisted(&mut p, Goal::Speed).0, 0, "saves elements");
    // One copy in the loop: moving it costs elements,
    // so late work decides.
    let mut p = program(&format!(
        "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(8, Ignore Condition);
                For Global Variable(_tmp0, 0, 60, 1); Global.b += {e}; End; }} }}"
    ));
    assert_eq!(hoisted(&mut p, Goal::Speed).0, 1, "costs elements");
}

/// A tail behind a `while` is not sure to be reached: no longer profile.
#[test]
fn a_tail_behind_a_loop_that_may_not_end_is_not_late() {
    let mut p = program(
        "rule(\"poll\") { event { Ongoing - Global; } actions {
                While(Global.n >= 0); Global.n += 1; Wait(0.1, Ignore Condition); End;
                For Global Variable(_tmp0, 0, 60, 1);
                    If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;
                End; } }",
    );
    assert_eq!(hoisted(&mut p, Goal::Speed).0, 0);
    // The same behind a `for`, which ends.
    let mut p = program(
        "rule(\"poll\") { event { Ongoing - Global; } actions {
                For Global Variable(_tmp0, 0, 4, 1); Global.n += 1; Wait(2, Ignore Condition); End;
                For Global Variable(_tmp0, 0, 60, 1);
                    If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;
                End; } }",
    );
    assert_eq!(hoisted(&mut p, Goal::Speed).0, 1);
}

/// The merge changes no decision for the worse: the extended profile's
/// hoisting does no more work than the first profile's, whatever the
/// wait (the counts of the loop's body keep their ratio to its entries,
/// which scaling each by 1/10 and rounding did not).
#[test]
fn the_merged_profile_decides_no_worse_than_the_first() {
    for wait in [
        "5.5", "6", "7", "8", "9", "10", "11", "12", "15", "20", "30",
    ] {
        let p = worse(wait);
        let reference = first_decision(&p, Goal::Speed);
        let ps = short(&p);
        let blind =
            crate::hoist::hoist(&mut p.clone(), envelope_of(&ps).as_ref(), Goal::Speed).blind;
        let longer = Cell::new(0);
        let run = runner(&longer);
        let more = extended(&p, &ps, &blind, &run).expect("late");
        let mut q = p.clone();
        crate::hoist::hoist(&mut q, envelope_of(&more).as_ref(), Goal::Speed);
        let (a, b) = measured((&reference, &q), 1500).unwrap();
        assert!(b <= a + 1e-9, "wait {wait}: {a:?} then {b:?}");
    }
}

/// The longer decision is kept only when it does no more work than the
/// first, measured: one that does more is dropped (here by a measure
/// that says so), and so is one that cannot be measured.
#[test]
fn the_extended_decision_is_kept_only_if_it_is_not_worse() {
    let p = worse("8");
    let reference = first_decision(&p, Goal::Speed);
    assert_ne!(reference.rules, p.rules, "the first profile hoists");
    for (first, later, extended) in [
        (Some(2.0), Some(1.0), true),
        (Some(1.0), Some(2.0), false),
        (None, Some(1.0), false),
        (Some(2.0), None, false),
    ] {
        let work = |_: (&Program, &Program), _: u32| first.zip(later);
        let longer = Cell::new(0);
        let run = runner(&longer);
        let mut q = p.clone();
        let ps = short(&q);
        let (done, _, got) = hoist(&mut q, ps, Goal::Speed, (&run, &work));
        let what = format!("{first:?} {later:?}");
        assert_eq!(got, extended, "{what}");
        assert_eq!(longer.get(), 1, "{what}");
        if !extended {
            assert_eq!(q.rules, reference.rules, "{what}");
            assert!(done.moved > 0 && q.rules != p.rules, "{what}");
        }
    }
}

/// A longer run that lost a scenario, or that gave nothing, leaves the
/// first decision whole: the moves the first profile made are still
/// there, and not the extended one.
#[test]
fn a_longer_run_that_lost_a_scenario_leaves_the_first_decision() {
    let p = worse("8");
    let reference = first_decision(&p, Goal::Speed);
    let all = |_: (&Program, &Program), _: u32| Some((0.0, 0.0));
    for take in [0, 1, worlds().len() - 1] {
        let run = |q: &Program, t: u32| -> Vec<Profile> {
            let mut v = crate::profile_scenarios(q, &worlds(), false, None, true, t);
            v.truncate(take);
            v
        };
        let mut q = p.clone();
        let ps = short(&q);
        let (done, _, got) = hoist(&mut q, ps, Goal::Speed, (&run, &all));
        assert!(!got, "{take}");
        assert_eq!(q.rules, reference.rules, "{take}");
        assert!(done.moved > 0, "{take}");
    }
}

/// Outlining: the same. A loop that runs 62 times a second is not worth
/// the calls, at once or late; one that nothing starts never runs, and
/// is outlined at no cost.
#[test]
fn outlining_looks_further_only_for_code_that_waits_for_its_start() {
    for (wait, gate, runs, outlined) in [("1", 1, 0, false), ("8", 1, 1, false), ("8", 2, 0, true)]
    {
        let longer = Cell::new(0);
        let run = runner(&longer);
        let mut p = late_loop(wait, gate, 60, REPEATED);
        let before = p.rules.len();
        let ps = short(&p);
        outline(&mut p, ps, crate::goal::BALANCED_RATE, (&run, &measured));
        let what = format!("wait {wait}, gate {gate}");
        assert_eq!(longer.get(), runs, "{what}");
        assert_eq!(p.rules.len() > before, outlined, "{what}");
    }
}

/// An outlining that does more work than the first is dropped: here the
/// first outlines a loop whose calls it prices as free, the longer
/// profile does not.
#[test]
fn a_worse_outlining_is_dropped() {
    // A tie in work keeps the first: the longer one declines the outlining,
    // and costs elements.
    for (first, later, kept) in [(2.0, 1.0, false), (1.0, 2.0, true), (1.0, 1.0, true)] {
        let longer = Cell::new(0);
        let run = runner(&longer);
        let work = |_: (&Program, &Program), _: u32| Some((first, later));
        let mut p = late_loop("8", 1, 60, REPEATED);
        let before = p.rules.len();
        let ps = short(&p);
        outline(&mut p, ps, crate::goal::BALANCED_RATE, (&run, &work));
        assert_eq!(longer.get(), 1);
        // Kept: the first outlining, with its subroutine.
        assert_eq!(p.rules.len() > before, kept, "{first} {later}");
    }
}

/// `fill_unreached` on counts made by hand: every count of the first
/// profile times the whole number of its durations that fit from the
/// late code's start to the end of the longer; the late rules' actions
/// that no scenario counted from the longer, times the whole number of
/// the rule's own seconds that go into that window; nothing else.
#[test]
fn the_merge_scales_the_first_counts_and_fills_only_late_actions() {
    let prof = |counts: Vec<Vec<u64>>, seconds: f64| Profile {
        low: counts.clone(),
        counts,
        seconds,
        ..Profile::default()
    };
    let short = [
        prof(vec![vec![3, 0, 0, 0], vec![0, 0], vec![0, 0]], 5.0),
        prof(vec![vec![3, 2, 0, 0], vec![0, 0], vec![0, 0]], 5.0),
    ];
    let long = [
        prof(vec![vec![30, 20, 7, 9], vec![5, 5], vec![8, 9]], 60.0),
        prof(vec![vec![31, 21, 8, 10], vec![6, 6], vec![8, 9]], 60.0),
    ];
    // Rule 0 starts at 10 s, rule 1 is not late, rule 2 starts at 38 s.
    let starts = [Some(10.0), None, Some(38.0)];
    let merged = fill_unreached(&short, &long, &starts, 10.0);
    // (60 - 10) / 5 = 10 durations; rule 2: 50 / 22 = 2.3 times its seconds.
    assert_eq!(
        merged[0].counts,
        vec![vec![30, 0, 7, 9], vec![0, 0], vec![16, 18]]
    );
    assert_eq!(
        merged[1].counts,
        vec![vec![30, 20, 8, 10], vec![0, 0], vec![16, 18]]
    );
    assert_eq!(merged[0].low, merged[0].counts);
    assert_eq!(merged[0].seconds, 50.0);
    // From the start: 12.
    let merged = fill_unreached(&short, &long, &starts, 0.0);
    assert_eq!(merged[1].counts[0][0], 36);
    assert_eq!(merged[1].seconds, 60.0);
    // 48 / 5 = 9.6 durations: nine and a half is ten, not nine.
    let merged = fill_unreached(&short, &long, &starts, 12.0);
    assert_eq!(merged[0].counts[0][0], 30);
}

/// A late rule that starts later than the earliest is rated over its own
/// seconds, not the earliest's: `l1` starts at 6 s and `l2`, which has the
/// move that is priced, at 50 s. Rated over 54 s, `l2`'s loop would look
/// five times colder than it is and its hoist would be declined; and `l1`,
/// which has none, must not be hoisted because of it.
#[test]
fn a_rule_that_starts_later_is_rated_from_its_own_start() {
    let src = "variables { global: 0: xs 1: k 2: m 3: z 4: y 5: go 6: go2 7: nn 8: i }
        rule(\"init\") { event { Ongoing - Global; } actions {
            Global.k = 2; Global.m = 3; Global.nn = 3; Wait(6, Ignore Condition); Global.go = 1; } }
        rule(\"init2\") { event { Ongoing - Global; } actions { Wait(50, Ignore Condition); Global.go2 = 1; } }
        rule(\"l1\") { event { Ongoing - Global; } conditions { Global.go == 1; } actions {
            For Global Variable(i, 0, Global.nn, 1);
                If(((Global.k * Global.m) + 3) > 4); Global.z += Global.xs[Global.i]; End;
            End;
            Wait(1, Ignore Condition); Loop If Condition Is True; } }
        rule(\"l2\") { event { Ongoing - Global; } conditions { Global.go2 == 1; } actions {
            For Global Variable(i, 0, 40, 1);
                If(((Global.k + Global.m) * 7) > 4); Global.y += Global.xs[Global.i]; End;
            End;
            Wait(1, Ignore Condition); Loop If Condition Is True; } }";
    let mut p = parse(src);
    let before = p.rules.clone();
    let longer = Cell::new(0);
    let run = runner(&longer);
    let ps = short(&p);
    let (_, _, extended) = hoist(&mut p, ps, Goal::Balanced, (&run, &measured));
    assert!(extended && longer.get() == 1);
    assert_ne!(p.rules[3], before[3], "l2's loop is hoisted");
    assert_eq!(p.rules[2], before[2], "l1's is left as it was");
}

/// A late rule that starts after the limit is not filled (it would be
/// rated from a few seconds), whatever else is.
#[test]
fn a_rule_that_starts_after_the_limit_is_not_filled() {
    let two = program(&format!(
        "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); For Global Variable(_tmp0, 0, 60, 1); {INVARIANT} End; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}
        rule(\"b\") {{ event {{ Ongoing - Global; }} actions {{ Wait(57, Ignore Condition); For Global Variable(_tmp0, 0, 60, 1); {INVARIANT} End; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}"
    ));
    let ps = short(&two);
    let longer = Cell::new(0);
    let run = runner(&longer);
    let more = extended(&two, &ps, &[1, 2], &run).expect("late");
    // Past the `Wait`, which every rule ran at the start.
    let seen = |m: &Profile, i: usize| m.counts[i][1..].iter().any(|&n| n > 0);
    assert!(seen(&more[0], 1));
    assert!(!seen(&more[0], 2));
}

/// A gate is open if one of the numbers written to a variable makes its
/// condition true.
#[test]
fn a_gate_is_open_at_the_numbers_written() {
    let late = |p: &Program| late_rules(p, &short(p));
    let open = late(&late_loop("8", 1, 60, INVARIANT));
    let shut = late(&late_loop("8", 2, 60, INVARIANT));
    assert_eq!(open[1].map(|s| s.round()), Some(8.0), "the waiting rule");
    assert_eq!(open[2].map(|s| s.round()), Some(8.0), "go == 1 is started");
    assert_eq!(shut[2], None, "go == 2 is not");
}

/// What starts a rule: a condition on no variable that is false shuts
/// it; a call in the tail brings in what the subroutine writes; a rule
/// that already ran is not late; a rule that never ran has no tail.
#[test]
fn what_starts_a_rule() {
    let late = |p: &Program| late_rules(p, &short(p));
    let rule = |cond: &str, wait_call: &str| {
        program(&format!(
                "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); {wait_call} }} }}
                rule(\"hot\") {{ event {{ Ongoing - Global; }} conditions {{ {cond} }} actions {{ Global.x = 1; Wait(1, Ignore Condition); Loop If Condition Is True; }} }}"
            ))
    };
    // Index 0 is the subroutine's rule.
    let open = late(&rule("Global.go == 1;", "Global.go = 1;"));
    assert_eq!(open[2].map(|s| s.round()), Some(8.0));
    // A condition on no variable, false: shut (M07); true: open.
    let shut = late(&rule("Global.go == 1; 1 == 2;", "Global.go = 1;"));
    assert_eq!(shut[2], None);
    let still = late(&rule("Global.go == 1; 1 == 1;", "Global.go = 1;"));
    assert!(still[2].is_some());
    // The tail calls the subroutine that writes `go` (M08).
    let called = late(&rule("Global.go == 1;", "Call Subroutine(s);"));
    assert_eq!(called[0].map(|s| s.round()), Some(8.0), "the subroutine");
    assert_eq!(called[2].map(|s| s.round()), Some(8.0), "what it starts");
    // A rule that ran already (`go` is set at the start) is not late
    // (M09).
    let ran = late(&rule("Global.go == 1;", "Global.go = 1;"));
    assert!(ran[2].is_some());
    let ran = program(
            "rule(\"start\") { event { Ongoing - Global; } actions { Global.go = 1; Wait(8, Ignore Condition); Global.go = 1; } }
            rule(\"hot\") { event { Ongoing - Global; } conditions { Global.go == 1; } actions { Global.x = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }",
        );
    assert_eq!(late(&ran)[2], None);
    // A rule that never ran has no tail: it has no action after one
    // that ran (M13).
    let never = ran.rules[2].clone();
    assert!(tail_of(&never, |_| false).is_none());
}

/// Several scenarios park a rule at different seconds: it starts at the
/// soonest (M14), and the longer profile covers the earliest start
/// (M25).
#[test]
fn the_earliest_start_counts() {
    let p = late_loop("8", 1, 60, INVARIANT);
    let mut ps = short(&p);
    // Rule 0 is the subroutine's, rule 1 waits.
    ps[0].parked = vec![(1, 8.0)];
    ps[1].parked = vec![(1, 12.0)];
    assert_eq!(late_rules(&p, &ps)[1], Some(8.0));
    // Two late rules, starting at 8 and 20 s: the merged profile is in
    // 10 first-profile durations (60 - 8), not 8 (60 - 20).
    let two = program(&format!(
            "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); For Global Variable(_tmp0, 0, 60, 1); {INVARIANT} End; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}
            rule(\"b\") {{ event {{ Ongoing - Global; }} actions {{ Wait(20, Ignore Condition); For Global Variable(_tmp0, 0, 60, 1); {INVARIANT} End; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}"
        ));
    let ps = short(&two);
    let longer = Cell::new(0);
    let run = runner(&longer);
    let more = extended(&two, &ps, &[1, 2], &run).expect("late");
    let f = (more[0].seconds / ps[0].seconds).round();
    assert_eq!(f, 10.0);
}

/// A rule in a `Wait Until` is not parked (M20): an event may end it at
/// any time, not a known one.
#[test]
fn a_wait_until_is_not_parked() {
    let p = program(
            "rule(\"w\") { event { Ongoing - Global; } actions { Wait Until(Global.go == 1, 99999); Global.x = 1; } }
            rule(\"t\") { event { Ongoing - Global; } actions { Wait(8, Ignore Condition); Global.x = 1; } }",
        );
    let ps = short(&p);
    for pr in &ps {
        assert_eq!(
            pr.parked.iter().map(|x| x.0).collect::<Vec<_>>(),
            [2],
            "{:?}",
            pr.parked
        );
    }
}

/// A tie in work keeps whichever decision has fewer elements, which is the
/// first when the later costs more; less work wins at any size.
#[test]
fn a_tie_in_work_goes_to_the_fewer_elements() {
    let p = late_loop("8", 1, 60, INVARIANT);
    let mut fewer = p.clone();
    fewer.rules[2].actions.pop();
    let mut more = p.clone();
    let extra = more.rules[2].actions[0].clone();
    more.rules[2].actions.push(extra);
    let tie = |_: (&Program, &Program), _: u32| Some((1.0, 1.0));
    let less = |_: (&Program, &Program), _: u32| Some((2.0, 1.0));
    assert!(not_worse(&p, &fewer, &tie), "same work, fewer elements");
    assert!(!not_worse(&p, &more, &tie), "same work, more elements");
    assert!(not_worse(&p, &more, &less), "less work");
    assert!(!not_worse(&p, &p.clone(), &tie) || p.rules == p.clone().rules);
}

/// Starts: the soonest of the writers opens a gate (a), the latest of the
/// gates a rule reads starts it (b); a modification, a `for` counter and a
/// call each open a gate whatever the numbers (c); a subroutine rule is
/// not started by a variable, and a rule that is already running is not
/// late.
#[test]
fn starts_of_gated_rules() {
    let late = |p: &Program| late_rules(p, &short(p));
    let at = |s: Option<f64>| s.map(f64::round);
    // (a) Two rules write `go`, at 8 and at 20 s: the rule gated by it
    // starts at 8.
    let p = program(
        "rule(\"a\") { event { Ongoing - Global; } actions { Wait(8, Ignore Condition); Global.go = 1; } }
        rule(\"b\") { event { Ongoing - Global; } actions { Wait(20, Ignore Condition); Global.go = 1; } }
        rule(\"c\") { event { Ongoing - Global; } conditions { Global.go == 1; } actions { Global.x = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }",
    );
    assert_eq!(at(late(&p)[3]), Some(8.0));
    // (b) `go` is written at 8 s and `go2` at 20: a rule on both starts at 20.
    let p = program(
        "rule(\"a\") { event { Ongoing - Global; } actions { Wait(8, Ignore Condition); Global.go = 1; } }
        rule(\"b\") { event { Ongoing - Global; } actions { Wait(20, Ignore Condition); Global.go2 = 1; } }
        rule(\"c\") { event { Ongoing - Global; } conditions { Global.go == 1; Global.go2 == 1; } actions { Global.x = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }",
    );
    assert_eq!(at(late(&p)[3]), Some(20.0));
    // (c) Writes that are not of a number.
    for tail in ["Global.go += 1;", "For Global Variable(go, 0, 3, 1); End;"] {
        let p = program(&format!(
            "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); {tail} }} }}
            rule(\"c\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == 1; }} actions {{ Global.x = 1; Wait(1, Ignore Condition); Loop If Condition Is True; }} }}"
        ));
        assert_eq!(at(late(&p)[2]), Some(8.0), "{tail}");
    }
    // A subroutine rule is not started by a variable, however it reads one.
    let p = parse(
        "variables { global: 0: go 1: x }
        subroutines { 0: s }
        rule(\"s\") { event { Subroutine; s; } conditions { Global.go == 1; } actions { Global.x = 1; } }
        rule(\"a\") { event { Ongoing - Global; } actions { Wait(8, Ignore Condition); Global.go = 1; } }",
    );
    assert_eq!(late_rules(&p, &short(&p))[0], None);
}

/// The tail of a rule: the actions after the last that ran, not disabled
/// ones, and not behind a `Loop`.
#[test]
fn the_tail_of_a_rule() {
    let rule = |actions: &str| {
        program(&format!(
            "rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}"
        ))
        .rules[1]
            .clone()
    };
    let ran_two = |at: usize| at < 2;
    let ends = rule("Global.x = 1; Wait(8, Ignore Condition); disabled Global.y = 1;");
    assert!(tail_of(&ends, ran_two).is_none(), "only a disabled action");
    let looped = rule("Wait(8, Ignore Condition); Loop If Condition Is True; Global.y = 1;");
    assert!(tail_of(&looped, ran_two).is_none(), "behind a Loop");
    let open = rule("Global.x = 1; Wait(8, Ignore Condition); Global.y = 1;");
    assert_eq!(tail_of(&open, ran_two).map(|t| t.len()), Some(1));
    assert!(tail_of(&open, |_| false).is_none(), "a rule that never ran");
}

/// Hoisting's blind rules, read from the pass: a candidate under a rule
/// action that never ran (any depth, `top_unseen`), and not under one that
/// ran, whichever rule and nesting came before.
#[test]
fn the_pass_names_the_rules_it_priced_in_the_dark() {
    let loop_ = "For Global Variable(_tmp0, 0, 60, 1); If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End; End;";
    let blind = |src: &str| {
        let p = program(src);
        let ps = short(&p);
        let mut rules =
            crate::hoist::hoist(&mut p.clone(), envelope_of(&ps).as_ref(), Goal::Speed).blind;
        rules.dedup();
        rules
    };
    // Rule 1 is late and its loop unseen; rule 2 has the same loop in an
    // `if` that ran and never took. Only the first is blind (H04: the
    // value from rule 1 is not carried into rule 2).
    let src = format!(
        "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); {loop_} }} }}
        rule(\"b\") {{ event {{ Ongoing - Global; }} actions {{
            If(Global.go == 2); {loop_} End; Wait(8, Ignore Condition); Global.go2 = 1; }} }}"
    );
    assert_eq!(blind(&src), [1]);
    // Two levels down (H12): an `if` that ran, an `if` inside it that
    // did not, the loop in that. The inner `if`'s own count is not the
    // action's.
    let src = format!(
        "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{
            If(Global.go == 2); If(Global.go == 3); {loop_} End; End; Wait(8, Ignore Condition); Global.go2 = 1; }} }}"
    );
    assert!(blind(&src).is_empty());
    // And the same loop under an action that never ran, two levels down.
    let src = format!(
        "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{
            Wait(8, Ignore Condition); If(Global.go == 2); If(Global.go == 3); {loop_} End; End; }} }}"
    );
    assert_eq!(blind(&src), [1]);
}

/// A sequence that is seen once and again in late code is priced free in
/// the second place: it counts, though the first occurrence ran (O01).
#[test]
fn a_later_unseen_occurrence_counts() {
    let seq = "Global.x = Global.a + 1; Global.y = Global.b * 2; Global.z = Global.x + Global.y;";
    let p = program(&format!(
        "rule(\"early\") {{ event {{ Ongoing - Global; }} actions {{ {seq} }} }}
        rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); Global.go = 1; }} }}
        rule(\"hot\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == 1; }} actions {{
            For Global Variable(_tmp0, 0, 60, 1); {seq} End; Wait(0.016, Ignore Condition); Loop If Condition Is True; }} }}"
    ));
    let longer = Cell::new(0);
    let run = runner(&longer);
    let mut q = p.clone();
    let ps = short(&q);
    outline(&mut q, ps, crate::goal::BALANCED_RATE, (&run, &measured));
    assert_eq!(longer.get(), 1);
}

/// A run the simulator stops is not measured: a rule that never waits
/// does not end, and its work is not work to compare.
#[test]
fn a_stopped_run_is_not_measured() {
    let spin = program(
        "rule(\"spin\") { event { Ongoing - Global; } actions { While(True); Global.x += 1; End; } }",
    );
    let fine = worse("8");
    assert!(crate::measure_work((&fine, &fine), &worlds(), 300).is_some());
    assert!(crate::measure_work((&fine, &spin), &worlds(), 300).is_none());
    assert!(crate::measure_work((&spin, &fine), &worlds(), 300).is_none());
}

/// A gate variable written inside an `if` in the tail starts the rule that
/// reads it: the write may not happen, and nothing is lost by looking.
#[test]
fn a_gate_written_in_an_if_in_the_tail_is_found() {
    let p = program(
        "rule(\"a\") { event { Ongoing - Global; } actions {
            Wait(8, Ignore Condition);
            If(Count Of(All Players(All Teams)) > 6); Global.go = 1; End; } }
        rule(\"c\") { event { Ongoing - Global; } conditions { Global.go == 1; } actions {
            Global.x = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }",
    );
    assert_eq!(late_rules(&p, &short(&p))[2].map(f64::round), Some(8.0));
}

/// What the slice keeps. Roots: rule 1 (`late`, on `go`).
#[test]
fn the_slice_is_what_the_late_rules_depend_on() {
    let rules = |extra: &str| {
        program(&format!(
            "rule(\"late\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == 1; }} actions {{
                For Global Variable(_tmp0, 0, 12, 1); Global.y += Global.g * Global.e; End; Wait(0.25, Ignore Condition); Loop If Condition Is True; }} }}
            rule(\"init\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); Global.go = 1; }} }}
            rule(\"early\") {{ event {{ Ongoing - Global; }} actions {{ Global.n += 1; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}
            {extra}"
        ))
    };
    let kept = |p: &Program| slice::of(p, &[1]);
    // The writers of `go` are kept (the subroutine of `program`, and
    // `init`), a rule that touches nothing it reads not.
    assert_eq!(kept(&rules("")), [true, true, true, false]);
    // A writer of what the late rule reads in its loop.
    let k = kept(&rules(
        "rule(\"w\") { event { Ongoing - Global; } actions { Global.g = 3; } }",
    ));
    assert!(k[4], "a writer of `g`");
    // A chase moves a variable too.
    let k = kept(&rules(
        "rule(\"c\") { event { Ongoing - Global; } actions { Chase Global Variable Over Time(g, 5, 2, Destination and Duration); } }",
    ));
    assert!(k[4], "a chase of `g`");
    // A rule that calls a subroutine the late rule calls, and one called.
    let p = program(
        "rule(\"s\") { event { Subroutine; s; } actions { Global.y = 1; } }
        rule(\"late\") { event { Ongoing - Global; } conditions { Global.go == 1; } actions { Call Subroutine(s); Wait(1, Ignore Condition); Loop If Condition Is True; } }
        rule(\"other\") { event { Ongoing - Global; } actions { Call Subroutine(s); Wait(1, Ignore Condition); Loop If Condition Is True; } }",
    );
    // Rule 0 is the program's own subroutine `s`; the one above is rule 1.
    assert_eq!(slice::of(&p, &[2]), [true, true, true, true]);
    // The world: a late rule that reads it keeps every rule that changes it;
    // one that does not, does not.
    let reads = "rule(\"late\") { event { Ongoing - Global; } conditions { Is Alive(Host Player); } actions { Global.y = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }";
    let moves = "rule(\"kill\") { event { Ongoing - Global; } actions { Kill(Host Player, Null); Wait(1, Ignore Condition); Loop If Condition Is True; } }";
    let p = program(&format!("{reads} {moves}"));
    assert_eq!(slice::of(&p, &[1]), [false, true, true]);
    let p = program(&format!(
        "{} {moves}",
        reads.replace("Is Alive(Host Player)", "Global.go == 1")
    ));
    assert_eq!(slice::of(&p, &[1]), [true, true, false]);
    // The random generator: a late rule that draws keeps the rules that draw.
    let p = program(
        "rule(\"late\") { event { Ongoing - Global; } actions { Global.y = Random Integer(0, 9); Wait(1, Ignore Condition); Loop If Condition Is True; } }
        rule(\"draws\") { event { Ongoing - Global; } actions { Global.z = Random Integer(0, 9); Wait(1, Ignore Condition); Loop If Condition Is True; } }
        rule(\"calm\") { event { Ongoing - Global; } actions { Global.n = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }",
    );
    assert_eq!(slice::of(&p, &[1]), [false, true, true, false]);
}

/// The counts of a late rule are the same in the slice as in the whole
/// program: the slice is exact for what it is for.
#[test]
fn the_counts_of_a_late_rule_are_the_same_in_the_slice() {
    let early: String = (0..30)
        .map(|i| format!("rule(\"e{i}\") {{ event {{ Ongoing - Global; }} actions {{ Global.n += {i}; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}"))
        .collect();
    let p = program(&format!(
        "{early}
        rule(\"init\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); Global.go = 1; }} }}
        rule(\"late\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == 1; }} actions {{
            For Global Variable(_tmp0, 0, 12, 1); Global.y += Global.g * Global.e; End; Wait(0.25, Ignore Condition); Loop If Condition Is True; }} }}"
    ));
    let late = p.rules.len() - 1;
    let keep = slice::of(&p, &[late]);
    assert_eq!(slice::size(&p, &keep), 3);
    let whole = crate::profile_scenarios(&p, &worlds(), false, None, true, LONGEST);
    let cut = crate::profile_scenarios(
        &slice::without(&p, &keep),
        &worlds(),
        false,
        None,
        true,
        LONGEST,
    );
    assert_eq!(whole.len(), cut.len());
    for (w, c) in whole.iter().zip(&cut) {
        assert!(w.counts[late].iter().any(|&n| n > 0));
        assert_eq!(w.counts[late], c.counts[late]);
        assert_eq!(w.counts[late - 1], c.counts[late - 1]);
    }
}

/// A slice that is too big to simulate over the longer time is not: no
/// longer profile, and no measurement (the first decision stands).
#[test]
fn what_is_too_big_to_simulate_is_not() {
    let many: String = (0..300)
        .map(|i| format!("rule(\"w{i}\") {{ event {{ Ongoing - Global; }} actions {{ Global.k = {i}; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}"))
        .collect();
    // 300 writers of what the late rule reads.
    let p = program(&format!(
        "{many}
        rule(\"init\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); Global.go = 1; }} }}
        rule(\"late\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == 1; }} actions {{
            For Global Variable(_tmp0, 0, 60, 1); {INVARIANT} End; Wait(0.25, Ignore Condition); Loop If Condition Is True; }} }}"
    ));
    let late = p.rules.len() - 1;
    let ps = short(&p);
    let longer = Cell::new(0);
    let run = runner(&longer);
    assert!(extended(&p, &ps, &[late], &run).is_none());
    assert_eq!(longer.get(), 0);
    let mut q = p.clone();
    q.rules[late].disabled = false;
    q.rules[late].actions.pop();
    let any = |_: (&Program, &Program), _: u32| Some((2.0, 1.0));
    assert!(!not_worse(&p, &q, &any));
    // Without the writers it is small, and goes through.
    let p = late_loop("8", 1, 60, INVARIANT);
    let ps = short(&p);
    assert!(extended(&p, &ps, &[2], &run).is_some());
}

/// The guard runs every scenario: a rule that runs late in one scenario
/// only, seen early in another (so its counts there are not zero, and in
/// this one they are), is measured in the one it is late in. A decision
/// that does more work in a scenario with more players is not worse by
/// being fine in the others.
#[test]
fn the_guard_measures_the_scenario_where_a_rule_runs_late() {
    // The loop runs only when there are players enough (from the start in
    // some scenarios, never in others).
    let src = |extra: &str| {
        program(&format!(
            "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(8, Ignore Condition);
                If(Count Of(All Players(All Teams)) > 6);
                    For Global Variable(_tmp0, 0, 60, 1); Global.z += Global._tmp0; {extra} End;
                End;
                Wait(0.25, Ignore Condition); Loop If Condition Is True; }} }}"
        ))
    };
    let (first, later) = (
        src(""),
        src("Global.y += Global._tmp0 * 3; Global.y += Global._tmp0 * 5;"),
    );
    let (a, b) = measured((&first, &later), LONGEST).unwrap();
    assert!(
        b > a,
        "the later does more work where there are players: {a} {b}"
    );
    assert!(!not_worse(&first, &later, &measured));
    assert!(not_worse(&later, &first, &measured));
}

/// A rule started by a world event depends on the world, whatever it reads:
/// the rules that change the world are kept.
#[test]
fn a_rule_started_by_an_event_keeps_the_rules_that_change_the_world() {
    let p = program(
        "rule(\"late\") { event { Player Died; All; All; } actions { Global.y = 1; } }
        rule(\"kill\") { event { Ongoing - Global; } actions { Kill(Host Player, Null); Wait(1, Ignore Condition); Loop If Condition Is True; } }
        rule(\"calm\") { event { Ongoing - Global; } actions { Global.n = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }",
    );
    assert_eq!(slice::of(&p, &[1]), [false, true, true, false]);
}

/// Every late rule is simulated for its counts, not only the ones with a
/// move to price: here `c` starts with the rest and has no loop to hoist.
#[test]
fn the_slice_for_the_longer_profile_holds_every_late_rule() {
    let p = program(&format!(
        "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); For Global Variable(_tmp0, 0, 60, 1); {INVARIANT} End; Global.go = 1; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}
        rule(\"c\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == 1; }} actions {{ Global.x = 1; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}"
    ));
    let ps = short(&p);
    let longer = Cell::new(0);
    let run = runner(&longer);
    let more = extended(&p, &ps, &[1], &run).expect("late");
    assert!(more[0].counts[2].iter().any(|&n| n > 0), "rule c");
}

/// A rule for each player, with or without a filter, depends on who is
/// there and as what: the rules that add bots, force heroes or move players
/// are kept with it.
#[test]
fn a_rule_for_each_player_keeps_the_rules_that_change_the_players() {
    for header in [
        "Ongoing - Each Player; All; Ana;",
        "Ongoing - Each Player; All; All;",
    ] {
        let p = program(&format!(
            "rule(\"late\") {{ event {{ {header} }} actions {{ Wait(8, Ignore Condition); Global.y = 1; }} }}
            rule(\"bot\") {{ event {{ Ongoing - Global; }} actions {{ Create Dummy Bot(Hero(Ana), Team 1, 0, Null, Null); }} }}
            rule(\"force\") {{ event {{ Ongoing - Global; }} actions {{ Wait(10, Ignore Condition); Start Forcing Player To Be Hero(Host Player, Hero(Ana)); }} }}
            rule(\"team\") {{ event {{ Ongoing - Global; }} actions {{ Move Player To Team(Host Player, Team 2, 0); }} }}
            rule(\"calm\") {{ event {{ Ongoing - Global; }} actions {{ Global.n = 1; }} }}"
        ));
        assert_eq!(
            slice::of(&p, &[1]),
            [false, true, true, true, true, false],
            "{header}"
        );
    }
}

/// The guard's slice is the union of both programs': a writer that only
/// the later decision's differing rule reads is simulated (and `&&` of the
/// two would not).
#[test]
fn the_guard_keeps_what_either_decision_depends_on() {
    // Both programs are the same but for the first rule's action; the
    // later reads `k`, which `writer` writes.
    let text = |action: &str| {
        program(&format!(
            "rule(\"differ\") {{ event {{ Ongoing - Global; }} actions {{ {action} Wait(1, Ignore Condition); Loop If Condition Is True; }} }}
            rule(\"writer\") {{ event {{ Ongoing - Global; }} actions {{ Global.k = 2; Wait(1, Ignore Condition); Loop If Condition Is True; }} }}
            rule(\"other\") {{ event {{ Ongoing - Global; }} actions {{ Global.n = 1; Wait(1, Ignore Condition); Loop If Condition Is True; }} }}"
        ))
    };
    let first = text("Global.y = 1;");
    let mut later = first.clone();
    // `Global.y = Global.k;`: the value is a read of variable 6, `k`.
    let read = later.add(Expr::Global(overrust_workshop::ir::VarIdx(6)));
    if let Stmt::Action { args, .. } = &mut later.rules[1].actions[0] {
        args[1] = read;
    }
    assert_ne!(first.rules[1], later.rules[1]);
    let seen = std::cell::RefCell::new(Vec::new());
    let work = |(a, b): (&Program, &Program), _: u32| {
        *seen.borrow_mut() = [a, b]
            .iter()
            .map(|p| p.rules.iter().map(|r| r.disabled).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        Some((2.0, 1.0))
    };
    assert!(not_worse(&first, &later, &work));
    let seen = seen.borrow();
    // Rule 2 is `writer`: kept in both programs; rule 3, `other`, not.
    assert!(!seen[0][2] && !seen[1][2], "{seen:?}");
    assert!(seen[0][3] && seen[1][3], "{seen:?}");
}

/// The threshold: 266 rules over the longer time are simulated, 267 are not.
#[test]
fn the_cap_is_pinned() {
    let rules = |n: usize| -> Program {
        let one = "rule(\"r\") { event { Ongoing - Global; } actions { Global.n = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }";
        program(&one.repeat(n))
    };
    // `program` adds a subroutine rule: n + 1 rules are kept below.
    let at = |n: usize| {
        let p = rules(n - 1);
        let keep = vec![true; p.rules.len()];
        assert_eq!(slice::size(&p, &keep), n);
        affordable(&p, &keep)
    };
    assert!(at(266));
    assert!(!at(267));
}
