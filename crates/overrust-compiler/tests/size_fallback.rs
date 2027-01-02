//! The fallback of a program over the element limit (W0502): the default
//! goal's output is optimised again for size, and the size goal's De
//! Morgan split runs there (review of phase3/m3-filters, MEDIUM-1). A
//! program within the limit is made at the default goal as before.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::SCENARIOS;
use overrust_workshop::sim::{Value, simulate};

/// `n` rules `(a || b) == False` that each add to `h`, and a rule that
/// sets `a`, then `b`, for half a second each, over and over.
fn program(n: usize) -> String {
    let mut s = String::from(
        "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: h\n}\n\n\
         rule(\"drive\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\
         \t\tWait(0.5, Ignore Condition);\n\t\tGlobal.a = True;\n\t\tWait(0.5, Ignore Condition);\n\
         \t\tGlobal.a = False;\n\t\tGlobal.b = True;\n\t\tWait(0.5, Ignore Condition);\n\
         \t\tGlobal.b = False;\n\t\tLoop;\n\t}\n}\n\n",
    );
    for i in 0..n {
        s.push_str(&format!(
            "rule(\"r{i}\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\
             \tconditions\n\t{{\n\t\t(Global.a || Global.b) == False;\n\t}}\n\n\
             \tactions\n\t{{\n\t\tGlobal.h += {i};\n\t}}\n}}\n\n"
        ));
    }
    s
}

fn parse(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// The output at the default goal, and whether it took the fallback.
fn default_build(text: &str) -> (String, bool) {
    let c = compile_program(parse(text), Options::default());
    let fell_back = c.diags.list.iter().any(|d| d.code == "W0502");
    let out = c
        .output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list));
    (out, fell_back)
}

/// Repeated code over the limit: the fallback does not share it, so the error
/// names the goal that does (review of the 1.0 plan, M1).
#[test]
fn an_error_over_the_limit_names_the_size_goal_where_it_can_help() {
    let steps: String = (0..12)
        .map(|k| format!("n[{k}] = n[{k}] * 3 + n[{}] / 7 - 1; ", (k + 1) % 12))
        .collect();
    let rules: String = (0..150)
        .map(|i| format!("rule \"r{i}\" {{ {steps} }}\n"))
        .collect();
    let text = format!("global n: Array<Number> = [1];\n{rules}");
    let build = |goal| {
        compile_str(
            "t.ovr",
            &text,
            Options {
                goal,
                ..Options::default()
            },
        )
        .0
    };
    let helps = |goal| {
        let c = build(goal);
        let d = c.diags.list.iter().find(|d| d.code == "E0501");
        d.map(|d| format!("{d:?}").contains("try `--goal size`"))
    };
    assert_eq!(helps(Goal::Balanced), Some(true));
    assert_eq!(helps(Goal::Speed), Some(true));
    assert!(build(Goal::Size).output.is_some());
}

#[test]
fn a_program_over_the_limit_is_split_as_the_size_goal_splits_and_behaves_the_same() {
    // 8 elements a rule at the default goal (33,612 in all: E0501 before
    // the split), 7 split.
    let text = program(4200);
    let (out, fell_back) = default_build(&text);
    assert!(fell_back, "no W0502");
    assert_eq!(out.matches("Global.a == False;").count(), 4200);
    assert_eq!(out.matches("Global.b == False;").count(), 4200);
    assert!(!out.contains("||"), "a condition kept its Or");
    // The output does what the input does.
    let (want, got) = (parse(&text), parse(&out));
    for s in SCENARIOS.iter().take(2) {
        let cfg = s.config(200);
        let (a, b) = (simulate(&want, &cfg), simulate(&got, &cfg));
        // Every rule fired at least twice (`a` and `b` both false at the
        // start and after each pass of the driver).
        let h = a.globals.iter().find(|g| g.0 == "h").map(|g| &g.1);
        assert!(
            matches!(h, Some(Value::Num(n)) if *n >= 2.0 * (4199.0 * 4200.0 / 2.0)),
            "{}: {h:?}",
            s.name
        );
        if let Some(d) = difference(&a, &b) {
            panic!("{}: {d}", s.name);
        }
    }
}

#[test]
fn a_program_within_the_limit_is_not_split_at_the_default_goal() {
    let (out, fell_back) = default_build(&program(300));
    assert!(!fell_back);
    assert_eq!(out.matches("(Global.a || Global.b) == False;").count(), 300);
}

/// A source program of `n` rules `(a || b) == false`, beside one rule with
/// an id nobody keeps (`dead-temp`) and one that copies a made text's id
/// (`copy-coalesce`).
fn source(n: usize) -> String {
    let mut s = String::from(
        "use std::entity::Hud;\nuse std::ui::top;\n\
         global a: Bool = false;\nglobal b: Bool = false;\nglobal h: Number = 0;\n\
         global k: Number = 0;\nglobal line: Hud;\n\
         rule \"drive\" { wait(0.5); a = true; wait(0.5); a = false; b = true; wait(0.5); \
         b = false; loop_if_condition_is_true(); }\n\
         rule \"show\" { if k < 20 { let _ = top(|| format!(\"line {}\", k)); } k += 1; \
         wait(0.25); loop_if_condition_is_true(); }\n\
         rule \"remake\" { line.destroy(); line = top(|| format!(\"pass {}\", k)); \
         wait(0.25); loop_if_condition_is_true(); }\n",
    );
    for i in 0..n {
        s.push_str(&format!(
            "rule \"r{i}\" when (a || b) == false {{ h += {i}; }}\n"
        ));
    }
    s
}

#[test]
fn a_program_that_takes_the_fallback_has_no_needless_temporaries() {
    // The temporaries passes run before the fallback is known, at every
    // goal, so a program optimised again for size has had them too.
    let (c, _) = compile_str("t.ovr", &source(4200), Options::default());
    assert!(
        c.diags.list.iter().any(|d| d.code == "W0502"),
        "no W0502: {:?}",
        c.diags.list
    );
    let out = c
        .output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list));
    // "remake" keeps its id, straight in `line_id`; "show" keeps none.
    assert_eq!(out.matches("Last Text ID").count(), 1, "dead-temp");
    assert!(
        !out.contains("Global.line_id = Global._tmp"),
        "copy-coalesce"
    );
    // At the size goal, both run.
    let (c, _) = compile_str(
        "t.ovr",
        &source(10),
        Options {
            goal: Goal::Size,
            ..Options::default()
        },
    );
    let out = c.output.expect("compiles");
    assert_eq!(out.matches("Last Text ID").count(), 1, "{out}");
    assert!(!out.contains("Global.line_id = Global._tmp"), "{out}");
}
