//! A move out of a loop that costs elements pays only in the work it saves,
//! which the hoisting pass reads from a simulation of the whole program.
//! When all such moves together cost no more than 1% of the program's
//! elements, the default goal skips that simulation and leaves them out
//! (P3: it was most of the compile time of large programs). A small
//! program, a higher exchange rate and `--goal speed` still decide them
//! by simulating, and what the shortcut can change is bounded by the 1%.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};

/// A loop that runs forty times, four times a second, with an expression
/// that does not change in it: one copy, so moving it out costs two
/// elements and saves forty evaluations per entry.
const HOT: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "hot" {
    loop {
        for i in 0..40 { small_message(all_players(), a * 3 + b * 5 + i); }
        wait(0.25);
    }
}
"#;

/// `HOT` among `n` rules that each run once and have nothing to hoist.
fn padded(n: u32) -> String {
    let mut src = String::from(HOT);
    for k in 0..n {
        src.push_str(&format!(
            "rule \"pad{k}\" {{ small_message(all_players(), a * {} + b - {}); }}\n",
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

#[test]
fn a_small_program_is_profiled_and_the_hot_loop_is_hoisted() {
    // Two elements are far over 1% of this program.
    let (out, _) = compile(HOT, Goal::Balanced);
    assert!(out.contains("Global._hoist"), "{out}");
}

#[test]
fn a_large_program_leaves_the_move_out_when_little_is_at_stake() {
    let src = padded(120);
    let (out, elements) = compile(&src, Goal::Balanced);
    assert!(elements > 200, "{elements}");
    assert!(!out.contains("_hoist"), "{out}");
    // What size, which never simulates, makes of it.
    let (size, size_elements) = compile(&src, Goal::Size);
    assert_eq!(out, size);
    assert_eq!(elements, size_elements);
}

#[test]
fn a_higher_rate_or_the_speed_goal_still_decide_by_simulating() {
    let src = padded(120);
    let (balanced, base) = compile(&src, Goal::Balanced);
    for goal in [Goal::Rate(1.0), Goal::Speed] {
        let (out, elements) = compile(&src, goal);
        assert!(out.contains("Global._hoist"), "{goal:?}: {out}");
        assert_ne!(out, balanced);
        // What the shortcut can change in the size: the 1%.
        assert!(
            elements > base && (elements - base) * 100 <= base,
            "{goal:?}: {elements} against {base}"
        );
    }
}
