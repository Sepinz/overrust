//! Under `--goal size`, hoisting never makes the output larger than it is
//! without hoisting. Hoisting prices a move by the elements of the rule it
//! is made in, and outlining runs after it: copies of a sequence that
//! hoisting rewrites in some rules only no longer match, and outlining
//! loses more than hoisting saved. The size goal finishes the program
//! without hoisting too, and with hoisting after outlining, and keeps the
//! smallest (`fewest_hoisted` in `lib.rs`).

use overrust_compiler::goal::Goal;
use overrust_compiler::passes::Passes;
use overrust_compiler::{FsLoader, Options, compile, compile_program};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::Program;
use overrust_workshop::count::count;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::compare;
use overrust_workshop::sim::scenario::ScenarioSet;
use std::path::Path;

/// The value the rules have in common: large enough that hoisting it pays
/// in a rule that reads it twice.
const E: &str = "Vector(Global.x * 2, Global.y * 3, Global.z * 4)";

/// Four rules with the same five actions, the first of which reads `E`.
/// In the first two, `extra` more actions after them read `E` again;
/// the last two end with an action that does not.
fn rules(extra: usize) -> String {
    let same = [
        format!("Global.a = {E};"),
        "Global.b = Global.b + Global.y * 7 + Global.z * 9;".into(),
        "Global.c = Global.c * Global.x + Global.z * 11 - Global.y;".into(),
        "Global.d = Global.d + Global.x * Global.y + 13;".into(),
        "Global.e = Global.e - Global.z * Global.y + 17;".into(),
    ];
    let mut text = String::from(
        "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: c\n\t\t3: d\n\t\t4: e\n\
         \t\t5: x\n\t\t6: y\n\t\t7: z\n\t\t8: f\n\t\t9: g\n}\n\n",
    );
    for i in 0..4 {
        let mut acts = same.to_vec();
        if i < 2 {
            acts.push(format!("Global.f = {E} + Vector({}, 0, 0);", i + 1));
            if extra > 1 {
                acts.push(format!("Global.g = {E} * {};", i + 2));
            }
        } else {
            acts.push(format!("Global.f = Vector({}, 0, 0);", i + 1));
        }
        let body: String = acts.iter().map(|a| format!("\t\t{a}\n")).collect();
        text += &format!(
            "rule(\"r{i}\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\
             \tconditions\n\t{{\n\t\tGlobal.x == {i};\n\t}}\n\n\
             \tactions\n\t{{\n{body}\t}}\n}}\n\n"
        );
    }
    text
}

fn parse(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

fn size(hoist: bool) -> Options {
    Options {
        goal: Goal::Size,
        passes: if hoist {
            Passes::default()
        } else {
            Passes::default().without("hoist")
        },
        ..Options::default()
    }
}

/// Workshop text compiled at size, with or without hoisting.
fn build(text: &str, hoist: bool) -> String {
    let c = compile_program(parse(text), size(hoist));
    c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list))
}

fn elements(out: &str) -> u32 {
    count(&parse(out)).elements
}

/// The two outputs do the same in every default scenario.
fn same_behaviour(a: &str, b: &str) {
    let worlds = ScenarioSet::default().list();
    let d = compare(&parse(a), &parse(b), &worlds, 300);
    assert!(d.is_none(), "{d:?}\n{a}\n{b}");
}

/// The subroutines that rule `name` calls.
fn calls_in(out: &str, name: &str) -> Vec<String> {
    let at = out.find(&format!("rule(\"{name}\")")).expect("rule");
    let body = &out[at..];
    let body = &body[..body.find("\n}").unwrap_or(body.len())];
    body.lines()
        .filter_map(|l| l.trim().strip_prefix("Call Subroutine("))
        .map(|l| l.trim_end_matches(");").to_string())
        .collect()
}

#[test]
fn hoisting_never_makes_the_size_output_larger() {
    // Hoisting `E` in the first two rules saves elements there, but the
    // four copies of the five actions then differ, and outlining makes
    // two subroutines of them instead of one: more than hoisting saved.
    let text = rules(1);
    let with = build(&text, true);
    let without = build(&text, false);
    assert!(
        elements(&with) <= elements(&without),
        "hoisted {} > not hoisted {}\n{with}",
        elements(&with),
        elements(&without)
    );
    same_behaviour(&with, &without);
}

#[test]
fn a_sequence_hoisting_rewrote_in_some_rules_is_still_outlined() {
    // Here hoisting first does pay against not hoisting at all, but
    // hoisting after outlining pays more: the five actions are one
    // subroutine called by every rule, and `E`, read twice after the call
    // in the first two rules, is hoisted there.
    let text = rules(2);
    let with = build(&text, true);
    let without = build(&text, false);
    assert!(elements(&with) < elements(&without), "{with}\n{without}");
    let all: Vec<Vec<String>> = (0..4).map(|i| calls_in(&with, &format!("r{i}"))).collect();
    let shared = all[0].iter().find(|s| all.iter().all(|c| c.contains(s)));
    assert!(
        shared.is_some(),
        "no subroutine shared by all four: {all:?}\n{with}"
    );
    assert!(with.contains("_hoist"), "{with}");
    same_behaviour(&with, &without);
}

#[test]
fn hoisting_still_pays_where_nothing_is_outlined() {
    // One rule reading `E` three times: hoisting saves elements, and no
    // outlining is lost by it.
    let text = format!(
        "variables\n{{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: c\n\t\t5: x\n\t\t6: y\n\t\t7: z\n}}\n\n\
         rule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n\
         \t\tGlobal.a = {E};\n\t\tGlobal.b = {E} * 2;\n\t\tGlobal.c = {E} * 3;\n\t}}\n}}\n"
    );
    let with = build(&text, true);
    let without = build(&text, false);
    assert!(with.contains("_hoist"), "{with}");
    assert!(elements(&with) < elements(&without), "{with}\n{without}");
    same_behaviour(&with, &without);
}

#[test]
fn no_example_is_larger_at_size_for_hoisting() {
    // `examples/flagship` was 29 elements larger hoisted (2,966 against
    // 2,937) before hoisting was weighed after outlining.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut progs: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .map(|p| if p.is_dir() { p.join("main.ovr") } else { p })
        .filter(|p| p.extension().is_some_and(|x| x == "ovr"))
        .collect();
    progs.sort();
    assert!(progs.iter().any(|p| p.ends_with("flagship/main.ovr")));
    for path in progs {
        let n = |hoist: bool| {
            let src = std::fs::read_to_string(&path).unwrap();
            let mut sm = SourceMap::new();
            let root = sm.add(path.to_string_lossy().into_owned(), src);
            let c = compile(&mut sm, root, &FsLoader, size(hoist));
            c.output.as_deref().map(elements).expect("compiles")
        };
        let (with, without) = (n(true), n(false));
        assert!(with <= without, "{}: {with} > {without}", path.display());
    }
}
