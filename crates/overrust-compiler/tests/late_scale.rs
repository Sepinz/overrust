//! Compile time must not grow faster than the program.
//!
//! One late rule, with a loop that costs elements to hoist, makes a program
//! take the 60 s profile (see `late.rs`). Run over the whole program, that
//! simulates every rule 3,750 ticks, three times: at 2,000 rules the default
//! compile took 3 s against 0.14 s. The longer profile and the measurement
//! of the decisions now run only what the late rule depends on, and not at
//! all if that is too much.
//!
//! The programs are Session 2's scale probe (`gen_scale.py` of the
//! qualification of 89b99c17): `n` early rules that each count in an array
//! element, `wait(8); go = 1`, and one rule `when go == 1` with a counted
//! loop. Times are the least of three compiles, and the bounds leave room:
//! linear growth doubles with the rules, the failure grew 6-fold from 400 to
//! 2,000 rules and 40-fold against a compile with no profile at all.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use std::fmt::Write;
use std::time::Instant;

fn scale_program(n: usize) -> String {
    let mut s = String::from("global xs: Array<Number>;\n");
    for v in "abcdefghxyz".chars() {
        let _ = writeln!(s, "global {v}: Number;");
    }
    s.push_str("global go: Number;\nglobal k: Array<Number>;\nrule \"init\" {\n");
    let xs: Vec<String> = (1..=20).map(|i| i.to_string()).collect();
    let _ = writeln!(s, "    xs = [{}];", xs.join(", "));
    s.push_str("    a = 0; b = 8; c = 7; d = 4; e = 7; f = 4; g = 5; h = 8;\n");
    s.push_str("    k = [];\n    wait(8);\n    go = 1;\n}\n");
    for i in 0..n {
        let _ = write!(
            s,
            "rule \"e{i}\" when k[{i}] < 100 {{\n    k[{i}] += {};\n    wait(0.5);\n    loop_if_condition_is_true();\n}}\n",
            i % 7 + 1
        );
    }
    s.push_str(
        "rule \"late\" when go == 1 {\n    for i in 0..12 {\n        y += (g * e);\n        x = (((d + b) - 1) * ((a * f) - 1)) + xs[i];\n        z += (((d + b) - 1) * ((a * f) - 1)) * (h - c);\n    }\n    wait(0.25);\n    loop_if_condition_is_true();\n}\n",
    );
    s
}

/// The least time of three compiles (seconds) and the output.
fn compile(n: usize, goal: Goal) -> (f64, String) {
    compile_src(&scale_program(n), goal)
}

fn compile_src(src: &str, goal: Goal) -> (f64, String) {
    let mut least = f64::MAX;
    let mut out = String::new();
    for _ in 0..3 {
        let opts = Options {
            goal,
            ..Options::default()
        };
        let t = Instant::now();
        let (c, _) = compile_str("scale.ovr", src, opts);
        least = least.min(t.elapsed().as_secs_f64());
        out = c.output.expect("compiles");
    }
    (least, out)
}

/// The rule-ticks a compile simulated for the longer profile and the
/// measured decisions, in this process (the two tests share it).
fn simulated_by(f: impl FnOnce()) -> u64 {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let before = overrust_compiler::late_simulated_rule_ticks();
    f();
    overrust_compiler::late_simulated_rule_ticks() - before
}

/// What is simulated does not grow with the early rules: a few rules, not
/// the thousands. The failure simulated every rule 3,750 ticks, three
/// times, 22 million rule-ticks at 2,000 rules; the late rule and what it
/// depends on are a few rules. A count, where a time is noisy.
#[test]
fn a_late_rule_makes_the_compile_simulate_its_own_rules_only() {
    for goal in [Goal::Balanced, Goal::Speed] {
        for n in [400, 2000] {
            let src = scale_program(n);
            let ticks = simulated_by(|| {
                let opts = Options {
                    goal,
                    ..Options::default()
                };
                let (c, _) = compile_str("scale.ovr", &src, opts);
                assert!(c.output.is_some());
            });
            // The late rule, the rule that starts it and the program's
            // subroutine, for the profile and the two decisions: under 40
            // rules' worth of 60 s, at any size.
            assert!(ticks > 0, "{goal:?}, {n} rules: the longer profile ran");
            assert!(
                ticks <= 40 * 3750,
                "{goal:?}, {n} rules: {ticks} rule-ticks simulated"
            );
        }
    }
}

/// A loose check of the time as well, at the size where the failure was
/// 25 times and noise is 2 or 3: the same program with the loop starting
/// at once has the same first profile and nothing late.
#[test]
fn a_late_rule_does_not_make_the_compile_far_slower() {
    let n = 2000;
    let at_once = scale_program(n).replace("wait(8);", "wait(0.1);");
    let (early, _) = compile_src(&at_once, Goal::Balanced);
    let (late, _) = compile(n, Goal::Balanced);
    assert!(
        late <= early * 4.0 + 0.1,
        "{late} s against {early} s with nothing late"
    );
}

/// The late loop is still priced, at any size: the longer profile is not
/// skipped for the programs it was measured to ruin.
#[test]
fn the_late_loop_is_hoisted_at_every_size() {
    for n in [100, 2000] {
        let (_, out) = compile(n, Goal::Balanced);
        let (_, size) = compile(n, Goal::Size);
        // The loop's own invariants, on top of the ones that save elements.
        assert!(
            out.matches("_hoist").count() > size.matches("_hoist").count(),
            "{n} rules"
        );
    }
}
