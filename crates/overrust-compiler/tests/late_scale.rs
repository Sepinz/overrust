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
//! loop. Times are the least of two compiles, and the bounds leave room:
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

/// The least time of two compiles (seconds) and the output.
fn compile(n: usize, goal: Goal) -> (f64, String) {
    compile_src(&scale_program(n), goal)
}

fn compile_src(src: &str, goal: Goal) -> (f64, String) {
    let mut least = f64::MAX;
    let mut out = String::new();
    for _ in 0..2 {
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

#[test]
fn a_late_rule_does_not_make_the_compile_grow_faster_than_the_program() {
    for goal in [Goal::Balanced, Goal::Speed] {
        for n in [400, 2000] {
            // The same program with the loop starting at once: the profile
            // of the first seconds (the part that is not this change's) is
            // as long, and nothing is late.
            let at_once = scale_program(n).replace("wait(8);", "wait(0.1);");
            let (early, _) = compile_src(&at_once, goal);
            let (late, _) = compile(n, goal);
            // The failure was 2.3 times at 100 rules and 21 at 2,000. The
            // allowance is for the work of finding that the loop is late
            // and measuring what it costs, some milliseconds.
            assert!(
                late <= early * 1.6 + 0.03,
                "{goal:?}, {n} rules: {late} s against {early} s"
            );
        }
    }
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
