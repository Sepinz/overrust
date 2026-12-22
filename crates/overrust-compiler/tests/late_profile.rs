//! Code that first runs after the profile's 5 seconds is unknown, not cold.
//!
//! Hoisting and outlining price their moves from a simulation of the first
//! 5 seconds. A payload loop behind a long `wait`, or a mode with a setup
//! phase, runs no entry in it: its statements count zero, and priced from
//! zero a loop looks free to call and not worth a temporary. When a move is
//! priced by such code, and a rule is parked in a timed wait that will start
//! it (see `late.rs`), the passes profile 60 seconds (as long as `overrust
//! cost`) and decide again: code the first profile ran is decided as
//! before, the code it never reached from the longer one. A loop that
//! nothing starts, or that starts after the 60 seconds, is left as it was;
//! a program with no such move never simulates the longer time.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::simulate;

/// 60 seconds.
const TICKS: u32 = 3750;

/// A loop-invariant condition in a 40-iteration loop, which starts after
/// `start` seconds. Hoisting it costs 2 elements and saves a quarter of
/// the loop's work.
fn invariant_loop(start: &str) -> String {
    r#"
global xs: Array<Number>;
global total: Number;
global k: Number;
global m: Number;
global go: Number;

rule "init" {
    xs = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
          21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40];
    k = 1;
    m = 2;
    wait(START);
    go = 1;
}

rule "work" when go == 1 {
    total = 0;
    for i in 0..40 {
        if k * m + 3 > 4 && m != 7 {
            total += xs[i];
        }
    }
    wait(0.5);
    loop_if_condition_is_true();
}
"#
    .replace("START", start)
}

/// A sequence of three assignments repeated three times in a loop of 60
/// iterations, which starts after `START` seconds and runs every tick
/// (`q2_outline_late_start` of the optimiser study).
fn outline_loop(start: &str) -> String {
    let body = "x = a + i; y = b * 2; z = x + y;";
    format!(
        r#"
global a: Number;
global b: Number;
global x: Number;
global y: Number;
global z: Number;
global go: Number;

rule "start" {{
    wait({start});
    go = 1;
}}

rule "hot" when go == 1 {{
    for i in 0..60 {{
        {body}
        {body}
        {body}
    }}
    wait(0.016);
    loop_if_condition_is_true();
}}
"#
    )
}

fn build(src: &str, goal: Goal, outline: bool) -> (String, u32) {
    let opts = Options {
        goal,
        experimental: Experimental {
            outline,
            ..Experimental::default()
        },
        ..Options::default()
    };
    let (c, _) = compile_str("late.ovr", src, opts);
    let out = c
        .output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list));
    (out, c.counts.elements)
}

fn program(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// Actions and values (a value counts a quarter) over 60 seconds, summed
/// over the default scenarios.
fn work(ow: &str) -> f64 {
    let p = program(ow);
    ScenarioSet::default()
        .list()
        .into_iter()
        .map(|s| {
            let c = simulate(&p, &s.config(TICKS)).cost;
            c.actions as f64 + c.values as f64 * 0.25
        })
        .sum()
}

/// Both builds do the same in every default scenario, for 60 seconds.
fn same_behaviour(a: &str, b: &str) {
    let (a, b) = (program(a), program(b));
    for s in ScenarioSet::default().list() {
        let cfg = s.config(TICKS);
        let (x, y) = (simulate(&a, &cfg), simulate(&b, &cfg));
        assert_eq!(difference(&x, &y), None, "world {}", s.name);
    }
}

/// The move out of the late loop is made, as it is out of the same loop
/// starting at once: both goals that profile.
#[test]
fn a_loop_after_the_profile_is_hoisted() {
    for goal in [Goal::Balanced, Goal::Speed] {
        let (early, early_elements) = build(&invariant_loop("0.5"), goal, false);
        let (late, late_elements) = build(&invariant_loop("8"), goal, false);
        assert!(early.contains("Global._hoist"), "{goal:?}: early\n{early}");
        assert!(late.contains("Global._hoist"), "{goal:?}: late\n{late}");
        assert_eq!(late_elements, early_elements, "{goal:?}");
        let (size, size_elements) = build(&invariant_loop("8"), Goal::Size, false);
        assert!(late_elements > size_elements, "{goal:?}");
        assert!(work(&late) < work(&size), "{goal:?}");
        same_behaviour(&size, &late);
    }
}

/// A build of the size goal with the step of each `For Global Variable`
/// written `1` again, as the other goals write it (one element more each:
/// `read_slots`), so that what is left to compare is the moves.
fn with_long_steps((out, elements): (String, u32)) -> (String, u32) {
    let mut steps = 0;
    let lines: Vec<String> = out
        .split('\n')
        .map(|l| match l.strip_suffix(", True);") {
            Some(head) if l.trim_start().starts_with("For Global Variable(") => {
                steps += 1;
                format!("{head}, 1);")
            }
            _ => l.to_string(),
        })
        .collect();
    (lines.join("\n"), elements + steps)
}

/// Past the longer profile too, a loop stays cold: the same program with a
/// start after 60 seconds is decided as before, with no move.
#[test]
fn a_loop_after_the_longer_profile_stays_cold() {
    let (out, elements) = build(&invariant_loop("90"), Goal::Speed, false);
    let (size, size_elements) = with_long_steps(build(&invariant_loop("90"), Goal::Size, false));
    assert!(!out.contains("_hoist"), "{out}");
    assert_eq!((out, elements), (size, size_elements));
}

/// Calls in the late loop are priced: the experimental outline declines
/// what it declines when the loop starts at once, and outlines what it
/// outlines then, in the early and the late shape alike.
#[test]
fn outlining_prices_a_late_loop() {
    let (plain, plain_elements) = build(&outline_loop("8"), Goal::Balanced, false);
    let (late, late_elements) = build(&outline_loop("8"), Goal::Balanced, true);
    let (early, early_elements) = build(&outline_loop("0.5"), Goal::Balanced, true);
    assert!(!early.contains("_outline"), "early:\n{early}");
    assert!(!late.contains("_outline"), "late:\n{late}");
    assert_eq!(late_elements, plain_elements);
    assert_eq!(late_elements, early_elements);
    assert_eq!(late, plain);
    // `--goal size` takes the elements and the calls.
    let (size, size_elements) = build(&outline_loop("8"), Goal::Size, true);
    assert!(size.contains("_outline"));
    assert!(size_elements < late_elements);
    assert!(work(&size) > work(&late) * 1.1);
    same_behaviour(&plain, &late);
}

/// Hoisting a product that the first profile hoists, in code that starts at
/// 8 s or 10 s, must not do more work than leaving it out (the review's
/// `late_worse`, and a fuzzed program of two late rules): the counts of the
/// late loop's body kept their ratio to its entries, and the extended
/// decision is measured. Under `--goal speed` both are hoisted and cost less
/// than the `--goal size` build.
#[test]
fn a_late_hoist_does_not_cost_work() {
    let worse = include_str!("data/late_worse.ovr");
    for (name, src) in [
        ("late_worse 10", worse.to_string()),
        ("late_worse 8", worse.replace("wait(10)", "wait(8)")),
        ("late_worse 20", worse.replace("wait(10)", "wait(20)")),
        (
            "two rules",
            include_str!("data/late_wait10_loop.ovr").to_string(),
        ),
    ] {
        let (speed, _) = build(&src, Goal::Speed, false);
        let (size, _) = build(&src, Goal::Size, false);
        assert!(speed.contains("Global._hoist"), "{name}");
        assert!(
            work(&speed) <= work(&size),
            "{name}: {} {}",
            work(&speed),
            work(&size)
        );
    }
}
