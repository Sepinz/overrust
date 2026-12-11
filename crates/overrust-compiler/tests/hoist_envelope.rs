//! The hoisting pass under `--goal speed` takes a temporary for an
//! expensive argument an expression function reads twice, also when the
//! scenarios run the rule different numbers of times, and every move it
//! makes does no more work in any default scenario than leaving the
//! expression where it is.

use overrust_compiler::goal::Goal;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::simulate;

/// The pass's exchange rate between values and actions
/// (`hoist::VALUE_WEIGHT`).
const VALUE_WEIGHT: f64 = 0.25;
/// What profile-guided decisions simulate (`PROFILE_TICKS`).
const TICKS: u32 = 313;

/// `x` is read twice in `sq`; the argument counts the players near the
/// event player, run once per player, so the scenarios enter the rule
/// different numbers of times.
const SQUARE: &str = r#"
fn sq(x: Number) -> Number { x * x }
rule "p" on each_player {
    let s = sq(count_of(all_players().filter(|p| is_alive(p) && distance_between(p, event_player()) < 10)));
    small_message(all_players(), s);
}
"#;

/// The same expression in two statements, with an `Abort If` between
/// them: the second may run fewer times than the first.
const ABORT_BETWEEN: &str = r#"
rule "p" on each_player {
    small_message(all_players(), count_of(all_players().filter(|p| is_alive(p) && distance_between(p, event_player()) < 10)));
    if is_alive(event_player()) { return; }
    small_message(all_players(), count_of(all_players().filter(|p| is_alive(p) && distance_between(p, event_player()) < 10)));
}
"#;

/// The same with a `Skip If` between the copies: the second runs only
/// when the skip is not taken (here never). A rule that jumps by
/// counting actions keeps its layout (`Special::counted_jumps`), so the
/// pass never moves anything in it; `exits` lists `Skip` as well, in case
/// that changes.
const SKIP_BETWEEN: &str = r#"
player xs: [Number] = [];
rule "p" on each_player {
    xs = [random_integer(0, 9), random_integer(0, 9), random_integer(0, 9), random_integer(0, 9)];
    small_message(all_players(), count_of(xs.filter(|x| x > 3 && x < 8)) * count_of(xs.filter(|x| x > 3 && x < 8)));
    skip_if(xs[0] < 100, 1);
    small_message(all_players(), count_of(xs.filter(|x| x > 3 && x < 8)) * count_of(xs.filter(|x| x > 3 && x < 8)));
}
"#;

/// A clamp: the argument is read in the condition, and again in branches
/// of `If-Then-Else` that are evaluated only when taken (here never:
/// the value is always below the range).
const CLAMP: &str = r#"
player n: Number = 0;
player falloff: Number = 0;
fn clamp_to(x: Number, lo: Number) -> Number {
    if x < lo { lo } else if x > 1 { 1 } else { x }
}
rule "p" on each_player {
    n = random_real(2, 3);
    falloff = clamp_to(n * 0.35 + (1 - n), 0.35);
}
"#;

fn compile(src: &str, hoist: bool) -> String {
    let opts = Options {
        goal: Goal::Speed,
        passes: if hoist {
            Passes::default()
        } else {
            Passes::default().without("hoist")
        },
        ..Options::default()
    };
    let (c, _) = compile_str("hoist.ovr", src, opts);
    c.output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list))
}

fn parse(ow: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// Simulated work per default scenario: actions and weighted values.
fn work(ow: &str) -> Vec<(&'static str, f64)> {
    let p = parse(ow);
    ScenarioSet::default()
        .list()
        .into_iter()
        .map(|s| {
            let c = simulate(&p, &s.config(TICKS)).cost;
            (s.name, c.actions as f64 + c.values as f64 * VALUE_WEIGHT)
        })
        .collect()
}

fn never_more_work(src: &str) {
    let with = work(&compile(src, true));
    let without = work(&compile(src, false));
    for ((name, a), (_, b)) in with.iter().zip(&without) {
        assert!(a <= b, "{name}: {a} with hoisting, {b} without");
    }
}

#[test]
fn speed_takes_a_temporary_for_a_twice_read_argument() {
    let ow = compile(SQUARE, true);
    assert_eq!(ow.matches("Count Of(Filtered Array").count(), 1, "{ow}");
    assert!(ow.contains("Global._hoist0 * Global._hoist0"), "{ow}");
    never_more_work(SQUARE);
}

#[test]
fn speed_hoisting_never_adds_work_for_a_clamp() {
    never_more_work(CLAMP);
}

#[test]
fn speed_hoisting_never_adds_work_across_an_abort() {
    never_more_work(ABORT_BETWEEN);
}

/// Nor across a `Skip If`.
#[test]
fn speed_hoisting_never_adds_work_across_a_skip() {
    never_more_work(SKIP_BETWEEN);
}

/// Hoisting changes no behaviour: the messages are the same.
#[test]
fn speed_hoisting_keeps_behaviour() {
    for src in [SQUARE, ABORT_BETWEEN, SKIP_BETWEEN, CLAMP] {
        for s in ScenarioSet::default().list() {
            let cfg = s.config(TICKS);
            let msgs = |ow: &str| -> Vec<String> {
                simulate(&parse(ow), &cfg)
                    .effects
                    .iter()
                    .map(|e| {
                        e.args
                            .iter()
                            .map(|a| a.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .collect()
            };
            assert_eq!(
                msgs(&compile(src, true)),
                msgs(&compile(src, false)),
                "{}",
                s.name
            );
        }
    }
}
