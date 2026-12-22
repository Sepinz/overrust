//! Under `--goal size`, hoisting never makes the output larger than it is
//! without hoisting, for the same set of subroutines. Hoisting prices a move
//! by the elements of the rule it is made in, and outlining runs after it:
//! copies of a sequence that hoisting rewrites in some rules only no longer
//! match, and outlining loses more than hoisting saved. The size goal
//! finishes the program without hoisting too, and with hoisting after
//! outlining, and keeps the smallest (`fewest_hoisted` in `lib.rs`; the
//! ranking itself is unit-tested there, `pick`).
//!
//! Every program here sets its inputs to distinct values that are not zero
//! and runs each of its rules, which add to what they write: a hoisted value
//! computed wrongly changes what the program ends with, and `compare` sees
//! it (`wrong_hoist`).

use overrust_compiler::goal::Goal;
use overrust_compiler::passes::Passes;
use overrust_compiler::{FsLoader, Options, compile, compile_program, compile_str};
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

/// Another such value.
const F: &str = "Vector(Global.y * 6, Global.z * 8, Global.x * 10)";

const VARIABLES: &str = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: c\n\t\t3: d\n\
    \t\t4: e\n\t\t5: x\n\t\t6: y\n\t\t7: z\n\t\t8: f\n\t\t9: g\n\t\t10: h\n}\n\n";

/// An `Ongoing - Global` rule with these actions and no condition: it runs
/// once, at the start, after the rules before it.
fn rule(name: &str, actions: &[String]) -> String {
    let body: String = actions.iter().map(|a| format!("\t\t{a}\n")).collect();
    format!(
        "rule(\"{name}\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\
         \tactions\n\t{{\n{body}\t}}\n}}\n\n"
    )
}

/// The variables, and a first rule that sets the inputs (`x`, `y`, `z`)
/// and starts the sums that hold vectors at vectors (a vector added to a
/// number is the number).
fn head() -> String {
    let init = [
        "Global.x = 3;",
        "Global.y = 5;",
        "Global.z = 7;",
        "Global.a = Vector(1, 2, 3);",
        "Global.f = Vector(4, 5, 6);",
        "Global.g = Vector(7, 8, 9);",
        "Global.h = Vector(1, 1, 1);",
    ]
    .map(String::from);
    format!("{VARIABLES}{}", rule("init", &init))
}

/// Four rules with the same five actions, the first of which adds `E`.
/// In the first two, `extra` more actions after them add `E` again; the
/// last two end with an action that does not.
fn rules(extra: usize) -> String {
    let same = [
        format!("Global.a = Global.a + {E};"),
        "Global.b = Global.b + Global.y * 7 + Global.z * 9;".into(),
        "Global.c = Global.c * Global.x + Global.z * 11 - Global.y;".into(),
        "Global.d = Global.d + Global.x * Global.y + 13;".into(),
        "Global.e = Global.e - Global.z * Global.y + 17;".into(),
    ];
    let mut text = head();
    for i in 0..4 {
        let mut acts = same.to_vec();
        if i < 2 {
            acts.push(format!(
                "Global.f = Global.f + {E} + Vector({}, 0, 0);",
                i + 1
            ));
            if extra > 1 {
                acts.push(format!("Global.g = Global.g + {E} * {};", i + 2));
            }
        } else {
            acts.push(format!("Global.f = Global.f + Vector({}, 0, 0);", i + 1));
        }
        text += &rule(&format!("r{i}"), &acts);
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

/// What `compare` says of the two outputs in every default scenario.
fn difference(a: &str, b: &str) -> Option<String> {
    let worlds = ScenarioSet::default().list();
    compare(&parse(a), &parse(b), &worlds, 300).map(|(w, d)| format!("{w}: {d}"))
}

/// The two outputs do the same in every default scenario.
fn same_behaviour(a: &str, b: &str) {
    let d = difference(a, b);
    assert!(d.is_none(), "{d:?}\n{a}\n{b}");
}

/// `out` with `E` computed wrongly (`Global.x * 9` for `Global.x * 2`)
/// where it is set in a temporary of hoisting: there must be one.
fn wrong_hoist(out: &str) -> String {
    let mut n = 0;
    let text: Vec<String> = out
        .lines()
        .map(|l| {
            let set = l.trim_start().starts_with("Global._hoist") && l.contains(" = ");
            if set && l.contains("Global.x * 2") {
                n += 1;
                l.replace("Global.x * 2", "Global.x * 9")
            } else {
                l.to_string()
            }
        })
        .collect();
    assert!(n > 0, "no hoisted `E` in\n{out}");
    text.join("\n")
}

/// A hoisted value computed wrongly is seen: the behaviour checks above
/// would fail on it.
fn wrong_hoist_is_seen(with: &str, without: &str) {
    let wrong = wrong_hoist(with);
    assert!(
        difference(&wrong, without).is_some(),
        "a wrong hoisted value went unseen\n{wrong}"
    );
}

/// The lines of rule `name` (to its closing brace).
fn rule_text<'a>(out: &'a str, name: &str) -> &'a str {
    let at = out
        .find(&format!("rule(\"{name}\")"))
        .unwrap_or_else(|| panic!("no rule {name} in\n{out}"));
    let body = &out[at..];
    &body[..body.find("\n}").unwrap_or(body.len())]
}

/// The subroutines that rule `name` calls.
fn calls_in(out: &str, name: &str) -> Vec<String> {
    rule_text(out, name)
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Call Subroutine("))
        .map(|l| l.trim_end_matches(");").to_string())
        .collect()
}

#[test]
fn hoisting_never_makes_the_size_output_larger() {
    // Hoisting `E` in the first two rules saves elements there (194
    // elements in all before it was weighed), but the four copies of the
    // five actions then differ, and outlining makes two subroutines of them
    // instead of one: more than hoisting saved. Not hoisting is kept (178).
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
    // Every rule adds `E` once: computed wrongly anywhere, it is seen.
    let wrong = with.replacen("Global.x * 2", "Global.x * 9", 1);
    assert!(difference(&wrong, &without).is_some(), "{wrong}");
}

#[test]
fn a_sequence_hoisting_rewrote_in_some_rules_is_still_outlined() {
    // Here hoisting first does pay against not hoisting at all (210
    // against 222), but hoisting after outlining pays more (198): the five
    // actions are one subroutine called by every rule, and `E`, added
    // twice after the call in the first two rules, is hoisted there.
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
    assert!(rule_text(&with, "r0").contains("Global._hoist"), "{with}");
    same_behaviour(&with, &without);
    wrong_hoist_is_seen(&with, &without);
}

/// Four rules that run the same six actions, which add `E` twice and `F`
/// once; the first two add `F` again after them. Hoisted first, `F` is
/// hoisted in the first two rules only and the copies differ (305
/// elements); not hoisted, the six are one subroutine (205); hoisted after
/// outlining, `E` is hoisted inside that subroutine (193).
fn hoisted_in_a_subroutine() -> String {
    let same = [
        format!("Global.a = Global.a + {E};"),
        "Global.b = Global.b + Global.y * 7 + Global.z * 9;".into(),
        format!("Global.h = Global.h + {F};"),
        "Global.c = Global.c * Global.x + Global.z * 11 - Global.y;".into(),
        format!("Global.d = Global.d + {E} * 2;"),
        "Global.e = Global.e - Global.z * Global.y + 17;".into(),
    ];
    let mut text = head();
    for i in 0..4 {
        let mut acts = same.to_vec();
        acts.push(if i < 2 {
            format!("Global.f = Global.f + {F} * {};", i + 2)
        } else {
            format!("Global.f = Global.f + Vector({}, 0, 0);", i + 1)
        });
        text += &rule(&format!("r{i}"), &acts);
    }
    text
}

#[test]
fn a_value_is_hoisted_inside_an_outlined_subroutine() {
    let text = hoisted_in_a_subroutine();
    let with = build(&text, true);
    let without = build(&text, false);
    assert!(elements(&with) < elements(&without), "{with}\n{without}");
    let subs = calls_in(&with, "r0");
    let inside = subs
        .iter()
        .find(|s| s.starts_with("_outline") && rule_text(&with, s).contains("Global._hoist"));
    assert!(inside.is_some(), "nothing hoisted in {subs:?}\n{with}");
    same_behaviour(&with, &without);
    wrong_hoist_is_seen(&with, &without);
}

#[test]
fn the_analysis_reads_the_program_hoisted_first() {
    // Whichever program is kept, the analysis reads the program hoisted
    // first, before outlining (as before the three were weighed): no
    // outlined subroutine, and `E` computed once in each rule, so the work
    // between waits it measures is less than without hoisting.
    let work = |hoist: bool| {
        let opts = Options {
            stretches: true,
            ..size(hoist)
        };
        let c = compile_program(parse(&hoisted_in_a_subroutine()), opts);
        assert!(c.output.is_some(), "{:?}", c.diags.list);
        let s = &c.analysis.stretches;
        assert!(
            s.iter().all(|r| !r.0.starts_with("_outline")),
            "outlined code analysed: {s:?}"
        );
        s.iter()
            .find(|r| r.0 == "r0")
            .map(|r| r.1)
            .unwrap_or_else(|| panic!("{s:?}"))
    };
    let (with, without) = (work(true), work(false));
    assert!(with < without, "{with} >= {without}");
}

/// Four rules with the same loop that never waits (W0601) in a sequence
/// that is outlined, and `E` hoisted in that subroutine after outlining;
/// `#[allow(W0601)]` on rule `allow`, if any.
fn a_finding_in_every_rule(allow: Option<usize>) -> String {
    let e = "vector(x * 2, y * 3, z * 4)";
    let f = "vector(y * 6, z * 8, x * 10)";
    let mut src = String::from(
        "global x: Number = 3;\nglobal y: Number = 5;\nglobal z: Number = 7;\n\
         global nn: Number = 0;\nglobal bee: Number;\nglobal cee: Number;\n\
         global eee: Number;\nglobal va: Vector = vector(1, 2, 3);\n\
         global dee: Vector = vector(1, 2, 3);\nglobal eff: Vector = vector(1, 2, 3);\n\
         global hh: Vector = vector(1, 2, 3);\n",
    );
    for i in 0..4 {
        let last = if i < 2 {
            format!("eff = eff + {f} * {};", i + 2)
        } else {
            format!("eff = eff + vector({}, 0, 0);", i + 1)
        };
        if allow == Some(i) {
            src += "#[allow(W0601)]\n";
        }
        src += &format!(
            "rule \"r{i}\" {{\n    va = va + {e};\n    bee = bee + y * 7 + z * 9;\n    \
             hh = hh + {f};\n    cee = cee * x + z * 11 - y;\n    \
             while x > 2 {{ nn += 1; }}\n    dee = dee + {e} * 2;\n    \
             eee = eee - z * y + 17;\n    {last}\n}}\n"
        );
    }
    src
}

#[test]
fn findings_in_rules_that_share_an_outlined_subroutine_keep_their_places() {
    // Each rule's loop is reported at its own place, and `#[allow]` on a
    // rule silences its own only, though the four loops are one outlined
    // subroutine in the output.
    for allow in [None, Some(0), Some(1)] {
        let src = a_finding_in_every_rule(allow);
        let c = compile_str("t.ovr", &src, size(true)).0;
        let out = c
            .output
            .as_deref()
            .unwrap_or_else(|| panic!("{:?}", c.diags.list));
        let outlined_hoist = out
            .split("rule(\"")
            .any(|r| r.starts_with("_outline") && r.contains("Global._hoist"));
        assert!(outlined_hoist, "not hoisted after outlining:\n{out}");
        // Where each rule's loop starts, in the source, but the silenced.
        let mut want: Vec<u32> = src
            .match_indices("while x > 2")
            .map(|(at, _)| at as u32)
            .enumerate()
            .filter(|&(i, _)| allow != Some(i))
            .map(|(_, at)| at)
            .collect();
        want.sort_unstable();
        let mut got: Vec<(&str, u32, u32)> = c
            .diags
            .list
            .iter()
            .map(|d| (d.code, d.span.lo, d.span.hi))
            .collect();
        got.sort_unstable();
        assert_eq!(
            got.iter().map(|g| (g.0, g.1)).collect::<Vec<_>>(),
            want.iter().map(|&w| ("W0601", w)).collect::<Vec<_>>(),
            "allow {allow:?}: {:#?}",
            c.diags.list
        );
        // Four places, not one place said four times.
        let mut spans: Vec<_> = got.iter().map(|g| (g.1, g.2)).collect();
        spans.dedup();
        assert_eq!(spans.len(), want.len(), "{got:?}");
    }
}

#[test]
fn hoisting_still_pays_where_nothing_is_outlined() {
    // One rule reading `E` three times: hoisting saves elements (64
    // against 90), and no outlining is lost by it.
    let text = head()
        + &rule(
            "r",
            &[
                format!("Global.a = {E};"),
                format!("Global.b = {E} * 2;"),
                format!("Global.c = {E} * 3;"),
            ],
        );
    let with = build(&text, true);
    let without = build(&text, false);
    assert!(with.contains("Global._hoist"), "{with}");
    assert!(elements(&with) < elements(&without), "{with}\n{without}");
    same_behaviour(&with, &without);
    wrong_hoist_is_seen(&with, &without);
}

/// A source compiled at size, with or without hoisting.
fn source(src: &str, opts: Options) -> String {
    let c = compile_str("t.ovr", src, opts).0;
    c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list))
}

#[test]
fn hoisting_is_weighed_with_functions_made_subroutines() {
    // F2 makes `advance`, called from four rules, a subroutine (it
    // compares its sets of subroutines hoisted first, as before hoisting
    // was weighed); the output is then weighed as any other.
    let src = "global x: Number = 3;\nglobal y: Number = 5;\nglobal z: Number = 7;\n\
        global sum: Vector = vector(1, 2, 3);\nglobal bee: Number;\nglobal cee: Number;\n\
        global dee: Number;\nglobal eff: Vector = vector(4, 5, 6);\n\
        global gee: Vector = vector(7, 8, 9);\n\
        fn advance(k: Number) {\n\
            sum = sum + vector(x * 2, y * 3, z * 4) * k;\n\
            bee = bee + y * 7 + z * 9 * k;\n\
            cee = cee * x + z * 11 - y * k;\n\
            dee = dee + x * y + 13 * k;\n\
        }\n\
        rule \"r0\" { advance(1); eff = eff + vector(x * 2, y * 3, z * 4) + vector(1, 0, 0); \
            gee = gee + vector(x * 2, y * 3, z * 4) * 2; }\n\
        rule \"r1\" { advance(2); eff = eff + vector(x * 2, y * 3, z * 4) + vector(2, 0, 0); \
            gee = gee + vector(x * 2, y * 3, z * 4) * 3; }\n\
        rule \"r2\" { advance(3); eff = eff + vector(3, 0, 0); }\n\
        rule \"r3\" { advance(4); eff = eff + vector(4, 0, 0); }\n";
    let with = source(src, size(true));
    let without = source(src, size(false));
    for out in [&with, &without] {
        assert!(out.contains("Call Subroutine(advance);"), "{out}");
    }
    assert!(elements(&with) < elements(&without), "{with}\n{without}");
    same_behaviour(&with, &without);
    wrong_hoist_is_seen(&with, &without);
}

#[test]
fn a_test_s_build_is_weighed_too() {
    // `examples/streaks` is smaller at size for weighing (100 elements
    // before, 97 after); each of its tests' builds weighs its mode the
    // same way, and is no larger for hoisting either.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/streaks.ovr");
    let src = std::fs::read_to_string(&path).unwrap();
    let n = |test: usize, hoist: bool| {
        let opts = Options {
            test: Some(test),
            ..size(hoist)
        };
        let c = compile_str("streaks.ovr", &src, opts).0;
        assert_eq!(c.tests.len(), 2, "{:?}", c.diags.list);
        c.output
            .as_deref()
            .map(elements)
            .unwrap_or_else(|| panic!("{:?}", c.diags.list))
    };
    for test in 0..2 {
        let (with, without) = (n(test, true), n(test, false));
        assert!(with <= without, "test {test}: {with} > {without}");
    }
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
