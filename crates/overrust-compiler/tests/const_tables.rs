//! Constant tables (Phase II B6, `--experimental const-tables`): a constant
//! array written more than once is set once in a global at the start of
//! the globals' initialisation rule and read there, when that saves
//! elements. The behaviour is checked by running every behaviour program
//! with each flag (tests/simulate.rs, `behaviour/const_tables.ovr` among
//! them); these tests pin the shape and the decision.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_str};

fn compile(src: &str, tables: bool) -> overrust_compiler::Compilation {
    let opts = Options {
        experimental: if tables {
            Experimental::only("const-tables")
        } else {
            Experimental::default()
        },
        ..Options::default()
    };
    let (c, _) = compile_str("tables.ovr", src, opts);
    let errs: Vec<String> = (c.diags.list.iter())
        .filter(|d| d.code.starts_with('E'))
        .map(|d| format!("{d:?}"))
        .collect();
    assert!(errs.is_empty(), "{errs:?}");
    c
}

fn output(src: &str, tables: bool) -> String {
    compile(src, tables).output.expect("output")
}

/// The actions of rule `name`, trimmed.
fn actions_of(out: &str, name: &str) -> Vec<String> {
    let from = out
        .find(&format!("rule(\"{name}\")"))
        .unwrap_or_else(|| panic!("no rule {name} in\n{out}"));
    let body = &out[from..];
    let start = body.find("actions").expect("actions");
    let end = body[start..].find("\n}").map_or(body.len(), |e| start + e);
    body[start..end]
        .lines()
        .skip(2)
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "}")
        .map(String::from)
        .collect()
}

/// The names in the output's `variables { global: .. }` block.
fn global_names(out: &str) -> Vec<String> {
    let start = out.find("global:").expect("global variables");
    let end = out[start..].find('}').map_or(out.len(), |e| start + e);
    out[start..end]
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':').map(|(_, n)| n.trim().to_string()))
        .filter(|n| !n.is_empty())
        .collect()
}

const PRICES: &str = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number = 0;
global pick: Number = 2;
rule "a" { total = total + PRICES[pick]; }
rule "b" { wait(1); total = total + PRICES[pick + 1]; }
rule "c" { wait(2); if array_contains(PRICES, 40) { total = total + 1; } }
"#;

#[test]
fn off_by_default() {
    let out = output(PRICES, false);
    assert!(!out.contains("_table"), "{out}");
    assert_eq!(
        Experimental::default().enabled(),
        Vec::<&str>::new(),
        "no experimental flag is on by default"
    );
}

#[test]
fn a_table_is_set_first_and_read_everywhere() {
    let off = compile(PRICES, false);
    let on = compile(PRICES, true);
    let out = on.output.as_deref().expect("output");
    let init = actions_of(out, "OverRust: initialize globals");
    assert!(
        init[0].starts_with("Global._table")
            && init[0].ends_with("= Array(10, 25, 40, 60, 85, 120);"),
        "{init:?}"
    );
    // The array is written once: in the table's assignment.
    assert_eq!(
        out.matches("Array(10, 25, 40, 60, 85, 120)").count(),
        1,
        "{out}"
    );
    assert!(
        on.counts.elements < off.counts.elements,
        "{} !< {}",
        on.counts.elements,
        off.counts.elements
    );
}

/// The options of `Workshop Setting Combo` must be written as an array
/// literal: the game refused them read from a table (sitting of
/// 2026-12-10, U3, "The Options parameter of Workshop Setting Combo value
/// must be set to a non-empty Array of Custom Strings").
#[test]
fn a_workshop_setting_s_options_are_never_a_table() {
    let mut src = String::new();
    for i in 0..6 {
        src.push_str(&format!("global c{i}: Number = 0;\n"));
    }
    src.push_str("rule \"S\" {\n");
    for i in 0..6 {
        src.push_str(&format!(
            "    c{i} = workshop_setting_combo(\"cat\", \"n{i}\", 0, [\"Every Round\", \"Only Round One\", \"Never At All\", \"Sometimes Maybe\"]);\n"
        ));
    }
    src.push_str("}\n");
    let out = output(&src, true);
    assert!(!out.contains("_table"), "{out}");
    assert_eq!(out.matches("Workshop Setting Combo(").count(), 6, "{out}");
    assert_eq!(
        out.matches("Custom String(\"Every Round\")").count(),
        6,
        "{out}"
    );
}

#[test]
fn an_array_used_once_stays_written_out() {
    let src = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number = 0;
global pick: Number = 2;
rule "a" { total = total + PRICES[pick]; }
"#;
    assert_eq!(output(src, true), output(src, false));
}

#[test]
fn a_small_table_that_saves_nothing_is_not_made() {
    // Two reads of a one-element array: the assignment and the reads cost
    // as much as the copies, so nothing is gained.
    let src = r#"
const AB: [Number] = [7];
global total: Number = 5;
global pick: Number = 0;
rule "a" { total = total + AB[pick]; }
rule "b" { wait(1); total = total + AB[pick + 1]; }
"#;
    assert_eq!(output(src, true), output(src, false));
}

#[test]
fn without_initialisers_the_rule_is_made_first() {
    let src = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number;
global pick: Number;
rule "a" { total = total + PRICES[pick]; }
rule "b" { wait(1); total = total + PRICES[pick + 1]; }
"#;
    assert!(!output(src, false).contains("OverRust: initialize globals"));
    let out = output(src, true);
    let first = out.find("rule(").expect("a rule");
    assert!(
        out[first..].starts_with("rule(\"OverRust: initialize globals\")"),
        "{out}"
    );
    let init = actions_of(&out, "OverRust: initialize globals");
    assert_eq!(init.len(), 1, "{init:?}");
}

#[test]
fn a_user_variable_named_like_a_table_keeps_its_name() {
    // Every slot below the table's is taken, one of them by `_table2`.
    let src = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number = 0;
global pick: Number = 2;
global _table2: Number = 0;
rule "a" { total = total + PRICES[pick] + _table2; }
rule "b" { wait(1); total = total + PRICES[pick + 1]; }
rule "c" { wait(2); if array_contains(PRICES, 40) { total = total + 1; } }
"#;
    let out = output(src, true);
    let names = global_names(&out);
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(names.len(), unique.len(), "{names:?}");
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("_table") && n != "_table2"),
        "{names:?}"
    );
}

#[test]
fn equal_array_literals_share_one_table() {
    // Not a `const`: the same literal written in three rules is one node.
    let src = r#"
global total: Number = 0;
global pick: Number = 2;
rule "a" { total = total + [10, 25, 40, 60, 85, 120][pick]; }
rule "b" { wait(1); total = total + [10, 25, 40, 60, 85, 120][pick + 1]; }
rule "c" { wait(2); if array_contains([10, 25, 40, 60, 85, 120], 40) { total = total + 1; } }
"#;
    let out = output(src, true);
    assert_eq!(
        out.matches("Array(10, 25, 40, 60, 85, 120)").count(),
        1,
        "{out}"
    );
}

fn output_with(src: &str, x: Experimental) -> String {
    let opts = Options {
        experimental: x,
        ..Options::default()
    };
    let (c, _) = compile_str("tables.ovr", src, opts);
    assert!(
        !c.diags.list.iter().any(|d| d.code.starts_with('E')),
        "{:?}",
        c.diags.list
    );
    c.output.expect("output")
}

/// The names of the rules, in order.
fn rule_names(out: &str) -> Vec<String> {
    out.match_indices("rule(\"")
        .map(|(i, _)| {
            let rest = &out[i + 6..];
            rest[..rest.find('"').unwrap()].to_string()
        })
        .collect()
}

const PLAYER_ONLY: &str = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
global total: Number;
global pick: Number;
player score: Number = 3;
rule "a" { total = total + PRICES[pick]; }
rule "b" { wait(1); total = total + PRICES[pick + 1]; }
"#;

#[test]
fn the_table_rule_comes_before_the_player_initialiser() {
    let out = output(PLAYER_ONLY, true);
    let names = rule_names(&out);
    assert_eq!(names[0], "OverRust: initialize globals", "{names:?}");
    assert_eq!(
        names[1], "OverRust: initialize player variables",
        "{names:?}"
    );
}

#[test]
fn with_inspector_off_the_table_is_still_set_first() {
    // `inspector-off` puts its action in the first rule, or in a new first
    // rule; the table's assignment must come before any read either way.
    let mut x = Experimental::only("const-tables");
    x.enable("inspector-off");
    for src in [PRICES, PLAYER_ONLY] {
        let out = output_with(src, x);
        let names = rule_names(&out);
        assert_eq!(names[0], "OverRust: initialize globals", "{names:?}");
        let init = actions_of(&out, "OverRust: initialize globals");
        let set = init.iter().position(|l| l.starts_with("Global._table"));
        assert!(set.is_some(), "{init:?}");
        // Nothing before it reads the table.
        assert!(
            init[..set.unwrap()].iter().all(|l| !l.contains("_table")),
            "{init:?}"
        );
        assert!(out.contains("Disable Inspector Recording"), "{out}");
    }
}

#[test]
fn two_tables_get_two_variables() {
    let src = r#"
const PRICES: [Number] = [10, 25, 40, 60, 85, 120];
const SIZES: [Number] = [1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5];
global total: Number = 0;
global pick: Number = 2;
rule "a" { total = total + PRICES[pick] + SIZES[pick]; }
rule "b" { wait(1); total = total + PRICES[pick + 1] + SIZES[pick + 1]; }
rule "c" { wait(2); total = total + PRICES[pick + 2] + SIZES[pick + 2]; }
"#;
    let out = output(src, true);
    let init = actions_of(&out, "OverRust: initialize globals");
    let sets: Vec<&String> = init
        .iter()
        .filter(|l| l.starts_with("Global._table"))
        .collect();
    assert_eq!(sets.len(), 2, "{init:?}");
    // The two assignments come before everything else in the rule.
    assert!(init[0].starts_with("Global._table") && init[1].starts_with("Global._table"));
    let names = global_names(&out);
    let tables: Vec<&String> = names.iter().filter(|n| n.starts_with("_table")).collect();
    assert_eq!(tables.len(), 2, "{names:?}");
    assert_ne!(tables[0], tables[1]);
    assert_eq!(out.matches("Array(10, 25, 40, 60, 85, 120)").count(), 1);
    assert_eq!(
        out.matches("Array(1.500, 2.500").count() + out.matches("Array(1.5, 2.5").count(),
        1,
        "{out}"
    );
}

#[test]
fn an_array_that_reads_a_variable_is_not_a_table() {
    let src = r#"
global total: Number = 0;
global pick: Number = 2;
global x: Number = 7;
rule "a" { total = total + [x, 25, 40, 60, 85, 120][pick]; }
rule "b" { wait(1); total = total + [x, 25, 40, 60, 85, 120][pick + 1]; }
rule "c" { wait(2); total = total + [x, 25, 40, 60, 85, 120][pick + 2]; }
"#;
    assert_eq!(output(src, true), output(src, false));
}

#[test]
fn the_output_is_the_same_every_time() {
    let src = include_str!("behaviour/const_tables.ovr");
    let first = output(src, true);
    for _ in 0..4 {
        assert_eq!(output(src, true), first);
    }
}

/// A constant array read twice in one rule, in a program with no
/// initialiser rule. Hoisting shares it through a temporary of that rule
/// anyway, so a table would only add the initialisation rule.
const HOISTED_ANYWAY: &str = r#"
const KEYS: [Button] = [Button::Ability1, Button::Ability2, Button::Ultimate];
global a: Bool;
global b: Bool;
global c: Bool;
rule "pressed" {
    a = array_contains(KEYS, Button::Interact);
    b = array_contains(KEYS, Button::Melee);
    c = array_contains(KEYS, Button::Jump);
}
"#;

#[test]
fn a_table_hoisting_would_share_anyway_is_not_made() {
    let off = compile(HOISTED_ANYWAY, false);
    let on = compile(HOISTED_ANYWAY, true);
    assert!(
        on.counts.elements <= off.counts.elements,
        "{} > {}\n{}",
        on.counts.elements,
        off.counts.elements,
        on.output.as_deref().unwrap_or_default()
    );
    assert_eq!(on.output, off.output);
}

/// FNV-1a, 64 bits.
fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Without the flag the output is what phase2/main `5bd6247` wrote (the
/// hashes were taken from that build's `overrust compile`, `-o` text, and
/// checked equal here). These fail if the off path changes at all, but for
/// the 0s and 1s `short-numbers` writes at every goal since: left out here.
#[test]
fn without_the_flag_the_output_is_the_base_output() {
    let pins = [
        (include_str!("behaviour/const_tables.ovr"), PIN_TABLES),
        (include_str!("behaviour/places.ovr"), PIN_PLACES),
        (include_str!("behaviour/eval_order.ovr"), PIN_EVAL_ORDER),
    ];
    for (src, pin) in pins {
        let opts = Options {
            passes: Passes::default().without("short-numbers"),
            ..Options::default()
        };
        let (c, _) = compile_str("tables.ovr", src, opts);
        assert_eq!(fnv(&c.output.expect("output")), pin);
    }
    // And the flag does change a program with a table to make.
    assert_ne!(
        fnv(&output(include_str!("behaviour/const_tables.ovr"), true)),
        PIN_TABLES
    );
}

const PIN_TABLES: u64 = 0x2b51b764963eb5a9;
const PIN_PLACES: u64 = 0x0878d72b0593d262;
const PIN_EVAL_ORDER: u64 = 0x2cfe8b56fff78aeb;

/// Near the 128-global limit hoisting and the nesting pass compete for the
/// free slots, and a table takes one. For every count of declared globals,
/// the flag must not turn a program that compiles into one that does not,
/// nor give it more elements.
#[test]
fn near_the_global_limit_the_flag_never_breaks_a_program() {
    for n in 100..=127 {
        let names: String = (0..n)
            .map(|i| {
                format!(
                    "		{i}: v{i}
"
                )
            })
            .collect();
        let nest = "Count Of(Filtered Array(Global.v0, Count Of(Filtered Array(Global.v1, Current Array Element > 2)) > 0))";
        let arr = "Array(10, 25, 40, 60, 85, 120)";
        let text = format!(
            "variables
{{
	global:
{names}}}

             rule(\"a\")
{{
	event
	{{
		Ongoing - Global;
	}}

	actions
	{{
             		Global.v2 = {nest};
             		Global.v3 = Array Contains({arr}, Global.v0);
             		Global.v4 = Array Contains({arr}, Global.v1 + 1);
             		Global.v5 = Global.v0 * Global.v1 + 7;
             		Global.v6 = Global.v0 * Global.v1 + 7;
             	}}
}}

             rule(\"b\")
{{
	event
	{{
		Ongoing - Global;
	}}

	actions
	{{
             		Global.v7 = Index Of Array Value({arr}, Global.v2);
             	}}
}}
"
        );
        let run = |tables: bool| {
            let mut d = overrust_syntax::Diagnostics::new();
            let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
            assert!(!d.has_errors(), "{:?}", d.list);
            let opts = Options {
                experimental: if tables {
                    Experimental::only("const-tables")
                } else {
                    Experimental::default()
                },
                ..Options::default()
            };
            overrust_compiler::compile_program(p, opts)
        };
        let (off, on) = (run(false), run(true));
        let failed = |c: &overrust_compiler::Compilation| {
            c.diags.list.iter().any(|d| d.code.starts_with('E'))
        };
        if failed(&off) {
            continue;
        }
        assert!(!failed(&on), "{n} globals: the flag broke the program");
        assert!(
            on.counts.elements <= off.counts.elements,
            "{n} globals: {} > {}",
            on.counts.elements,
            off.counts.elements
        );
        // With room to spare a table is made and kept (77 to 66 elements
        // when this was written), so the test does not pass by the flag
        // doing nothing.
        if n <= 110 {
            assert!(
                on.counts.elements < off.counts.elements,
                "{n} globals: no table was kept ({} elements both ways)",
                on.counts.elements
            );
        }
    }
}
