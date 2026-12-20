//! The fallback of a program over the element limit (W0502): the default
//! goal's output is optimised again for size, and the size goal's De
//! Morgan split runs there (review of phase3/m3-filters, MEDIUM-1). A
//! program within the limit is made at the default goal as before.

use overrust_compiler::{Options, compile_program};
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
