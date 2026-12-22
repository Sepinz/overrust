//! A move out of a loop that costs elements pays only in the work it saves,
//! which the hoisting pass reads from a simulation of the whole program.
//! The default goal skips that simulation, and leaves the move out, only
//! when what is at stake is small and the loop is not likely to be hot:
//!
//! * all such moves together cost at most 1% of the program's elements
//!   (so in any program of 200 elements or more, one 2-element move is
//!   skipped; a program of fewer elements profiles it);
//! * none sits two loops deep or more (a rule-level `loop` counts), and no
//!   loop with constant bounds saves 20 evaluations per entry.
//!
//! A move costs 2 elements however large its expression, so the elements
//! say nothing about the work: the hot loops below, in programs of 2,000
//! elements and more, are still decided by simulating, and the work is
//! what leaving the move out would have cost. A higher exchange rate and
//! `--goal speed` always simulate.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::simulate;

const TICKS: u32 = 120;

/// A loop that runs once, with a bound that is not constant and an
/// expression that does not change in it: one copy, so moving it out costs
/// two elements.
const COLD: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "cold" {
    for i in 0..count_of(all_players()) { small_message(all_players(), a * 3 + b * 5 + i); }
}
"#;

/// A loop that runs forty times, per entry of the rule, and the rule
/// again every tick.
const FLAT: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "hot" {
    loop {
        for i in 0..40 { small_message(all_players(), a * 3 + b * 5 + i); }
        wait(0.016);
    }
}
"#;

/// Loops nested twenty by twenty in a rule that runs every tick.
const NEST: &str = r#"
global a: Number = 3;
global b: Number = 4;
global out: Array<Number> = [];
rule "hot" {
    loop {
        for i in 0..20 {
            for j in 0..20 {
                out[j] = distance_between(vector(a, b, a * b), vector(b, a, a + b)) * (a * 3 + b * 5) + i + j;
            }
        }
        wait(0.016);
    }
}
"#;

/// A loop over all players in a rule that runs for each player.
const EACH: &str = r#"
global a: Number = 3;
global b: Number = 4;
player acc: Number = 0;
rule "hot" on ongoing_each_player {
    loop {
        for p in all_players() {
            acc += distance_between(vector(a, b, a * b), vector(b, a, a + b)) * (a * 3 + b * 5) + distance_between(event_player(), p);
        }
        wait(0.016);
    }
}
"#;

/// A loop with constant bounds that runs often enough per entry, and the
/// rule once.
const TRIPS: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "trips" {
    for i in 0..60 { small_message(all_players(), a * 3 + b * 5 + i); }
}
"#;

/// `body` among `n` rules that each run once and have nothing to hoist.
fn padded(body: &str, n: u32) -> String {
    let mut src = String::from(body);
    for k in 0..n {
        src.push_str(&format!(
            "rule \"pad{k}\" {{ small_message(all_players(), a * {} + b - {}); }}
",
            k + 11,
            k + 5
        ));
    }
    src
}

fn compile(src: &str, goal: Goal) -> (String, u32) {
    let opts = Options {
        goal,
        ..Options::default()
    };
    let (c, _) = compile_str("stake.ovr", src, opts);
    let out = c
        .output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list));
    (out, c.counts.elements)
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

/// Simulated actions and values (a value counts a quarter, as hoisting
/// prices it) over `TICKS`, summed over the default scenarios.
fn work(ow: &str) -> f64 {
    let mut d = Diagnostics::new();
    let p = parse_workshop(ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    ScenarioSet::default()
        .list()
        .into_iter()
        .map(|s| {
            let c = simulate(&p, &s.config(TICKS)).cost;
            c.actions as f64 + c.values as f64 * 0.25
        })
        .sum()
}

/// A program of a few elements profiles even a cold loop: two elements are
/// far over 1% of it.
#[test]
fn a_small_program_is_profiled_and_the_hot_loop_is_hoisted() {
    let (out, _) = compile(FLAT, Goal::Balanced);
    assert!(out.contains("Global._hoist"), "{out}");
}

/// Few elements at stake and a cold loop: left out, as `--goal size`
/// leaves it, with no simulation.
#[test]
fn a_cold_loop_in_a_large_program_stays_unmoved() {
    let src = padded(COLD, 120);
    let (out, elements) = compile(&src, Goal::Balanced);
    assert!(elements > 200, "{elements}");
    assert!(!out.contains("_hoist"), "{out}");
    let (size, size_elements) = with_long_steps(compile(&src, Goal::Size));
    assert_eq!(out, size);
    assert_eq!(elements, size_elements);
}

/// The loops a guard sends to the simulation, in programs of 2,000 elements
/// and more where 2 elements are 0.1%: the move is made, and the work is
/// the work with the move, not the work without it.
#[test]
fn hot_loops_in_large_programs_are_still_decided_by_simulating() {
    // How much of the work the move must save: the loops that run once
    // save less of a program that is mostly rules that run once.
    for (name, body, saved) in [
        ("flat", FLAT, 0.8),
        ("nest", NEST, 0.8),
        ("each", EACH, 0.8),
        ("trips", TRIPS, 0.99),
    ] {
        let src = padded(body, 400);
        let (out, elements) = compile(&src, Goal::Balanced);
        assert!(elements > 2000, "{name}: {elements}");
        assert!(out.contains("Global._hoist"), "{name}: not hoisted");
        let (size, size_elements) = with_long_steps(compile(&src, Goal::Size));
        assert!(
            work(&out) < work(&size) * saved,
            "{name}: {} against {} with the move left out",
            work(&out),
            work(&size)
        );
        // What the move costs in elements.
        assert!(
            elements > size_elements && elements - size_elements <= 4,
            "{name}"
        );
    }
}

/// A higher rate and the speed goal decide by simulating also where the
/// default does not: never more work than the default's, and the size
/// differs by less than the 1% that is skipped.
#[test]
fn a_higher_rate_or_the_speed_goal_still_decide_by_simulating() {
    let src = padded(COLD, 120);
    let (balanced, base) = compile(&src, Goal::Balanced);
    for goal in [Goal::Rate(1.0), Goal::Speed] {
        let (out, elements) = compile(&src, goal);
        assert!(work(&out) <= work(&balanced), "{goal:?}");
        assert!(elements.abs_diff(base) * 100 <= base, "{goal:?}");
    }
}
