//! Constant tables (Phase II B6, `--experimental const-tables`): a constant
//! array written more than once is set once in a global at the start of
//! the globals' initialisation rule and read there, when that saves
//! elements. The behaviour is checked by running every behaviour program
//! with each flag (tests/simulate.rs, `behaviour/const_tables.ovr` among
//! them); these tests pin the shape and the decision.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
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
/// checked equal here). These fail if the off path changes at all.
#[test]
fn without_the_flag_the_output_is_the_base_output() {
    let pins = [
        (include_str!("behaviour/const_tables.ovr"), PIN_TABLES),
        (include_str!("behaviour/places.ovr"), PIN_PLACES),
        (include_str!("behaviour/eval_order.ovr"), PIN_EVAL_ORDER),
    ];
    for (src, pin) in pins {
        assert_eq!(fnv(&output(src, false)), pin);
    }
    // And the flag does change a program with a table to make.
    assert_ne!(
        fnv(&output(include_str!("behaviour/const_tables.ovr"), true)),
        PIN_TABLES
    );
}

const PIN_TABLES: u64 = 0x2b51b764963eb5a9;
const PIN_PLACES: u64 = 0xb53b58317cc465a1;
const PIN_EVAL_ORDER: u64 = 0x2cfe8b56fff78aeb;

const NEST: &str = "Count Of(Filtered Array(Global.v0, Count Of(Filtered Array(Global.v1, Current Array Element > 2)) > 0))";
const ARR: &str = "Array(10, 25, 40, 60, 85, 120)";

/// A Workshop program declaring `n` globals, one `Ongoing - Global` rule
/// per entry of `rules` (their actions).
fn workshop_rules(n: usize, rules: &[String]) -> overrust_workshop::Program {
    let names: String = (0..n).map(|i| format!("\t\t{i}: v{i}\n")).collect();
    let mut text = format!("variables\n{{\n\tglobal:\n{names}}}\n");
    for (i, actions) in rules.iter().enumerate() {
        text.push_str(&format!(
            "\nrule(\"r{i}\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n{actions}\t}}\n}}\n"
        ));
    }
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// A nest (two `Filtered Array`s in one another), a constant array read
/// three times and a repeated expression, in two rules: the hoisting and
/// nesting temporaries and a table compete for the free slots. Hoisting
/// shares the array in the first rule anyway, so a table takes the slot
/// that hoisting would have used and the count of globals is the same
/// either way.
fn near_limit(n: usize) -> overrust_workshop::Program {
    workshop_rules(
        n,
        &[
            format!(
                "\t\tGlobal.v2 = {NEST};
\t\tGlobal.v3 = Array Contains({ARR}, Global.v0);
\t\tGlobal.v4 = Array Contains({ARR}, Global.v1 + 1);
\t\tGlobal.v5 = Global.v0 * Global.v1 + 7;
\t\tGlobal.v6 = Global.v0 * Global.v1 + 7;
"
            ),
            format!("\t\tGlobal.v7 = Index Of Array Value({ARR}, Global.v2);\n"),
        ],
    )
}

/// The same array read once in each of three rules (hoisting shares
/// nothing across rules), and one nest: a table is one global more than
/// the plain program declares.
fn spread(n: usize) -> overrust_workshop::Program {
    workshop_rules(
        n,
        &[
            format!("\t\tGlobal.v2 = {NEST};\n\t\tGlobal.v3 = Array Contains({ARR}, Global.v0);\n"),
            format!("\t\tGlobal.v4 = Array Contains({ARR}, Global.v1 + 1);\n"),
            format!("\t\tGlobal.v7 = Index Of Array Value({ARR}, Global.v2);\n"),
        ],
    )
}

fn failed(c: &overrust_compiler::Compilation) -> bool {
    c.diags.list.iter().any(|d| d.code.starts_with('E'))
}

/// Compiles `near_limit(n)` with the given options.
fn near(n: usize, opts: Options) -> overrust_compiler::Compilation {
    overrust_compiler::compile_program(near_limit(n), opts)
}

fn spread_at(n: usize, opts: Options) -> overrust_compiler::Compilation {
    overrust_compiler::compile_program(spread(n), opts)
}

fn flag() -> Options {
    Options {
        experimental: Experimental::only("const-tables"),
        ..Options::default()
    }
}

/// The most globals `near_limit` can declare and still get a table: it
/// finishes with three more (hoisting and nesting temporaries), 112 in
/// all, the cap.
const LAST_WITH_TABLE: usize = overrust_compiler::TABLE_GLOBALS_CAP - 3;

/// The global variables the output declares.
fn declared(c: &overrust_compiler::Compilation) -> usize {
    global_names(c.output.as_deref().expect("output")).len()
}

/// Near the 128-global limit hoisting and the nesting pass compete for the
/// free slots, and a table takes one. For every count of declared globals,
/// the flag must not turn a program that compiles into one that does not,
/// nor give it more elements.
#[test]
fn near_the_global_limit_the_flag_never_breaks_a_program() {
    for n in 100..=127 {
        let (off, on) = (near(n, Options::default()), near(n, flag()));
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
        // doing nothing. The room is what the cap leaves (see
        // `the_variable_cap_stops_a_table_near_the_limit`).
        if n <= LAST_WITH_TABLE {
            assert!(
                on.counts.elements < off.counts.elements,
                "{n} globals: no table was kept ({} elements both ways)",
                on.counts.elements
            );
        }
    }
}

/// The cap on declared globals (`TABLE_GLOBALS_CAP`, 112) is judged on the
/// finished program, hoisting and nesting temporaries counted.
#[test]
fn the_variable_cap_stops_a_table_near_the_limit() {
    use overrust_compiler::TABLE_GLOBALS_CAP;
    assert_eq!(TABLE_GLOBALS_CAP, 112);
    // About 100 globals: the table is made, whatever the goal (the plain
    // program is compiled with the pass off, as goal size has it on).
    for goal in [Goal::Size, Goal::Balanced, Goal::Speed] {
        let (off, on) = (
            spread_at(
                100,
                Options {
                    goal,
                    passes: Passes::default().without("const-tables"),
                    ..Options::default()
                },
            ),
            spread_at(100, Options { goal, ..flag() }),
        );
        assert!(on.counts.elements < off.counts.elements, "{goal:?}");
        assert_eq!(declared(&on), declared(&off) + 1, "{goal:?}");
    }
    // The table that takes the finished program to exactly 112 is kept...
    let (off, on) = (spread_at(110, Options::default()), spread_at(110, flag()));
    assert_eq!(declared(&off), TABLE_GLOBALS_CAP - 1);
    assert_eq!(declared(&on), TABLE_GLOBALS_CAP);
    assert!(on.counts.elements < off.counts.elements);
    // ...and one more global (about 110 declared, a table would pass 112)
    // gets none: the output is the plain program's.
    let (off, on) = (spread_at(111, Options::default()), spread_at(111, flag()));
    assert_eq!(declared(&off), TABLE_GLOBALS_CAP);
    assert!(off.output.is_some() && !failed(&on));
    assert_eq!(on.output, off.output);
}

/// A plain program that already declares more than the cap gets no table,
/// even where the table would take no global of its own (it replaces a
/// hoisting temporary).
#[test]
fn a_program_already_over_the_cap_gets_no_table() {
    let (off, on) = (near(109, Options::default()), near(109, flag()));
    assert_eq!(declared(&off), 112);
    assert!(on.counts.elements < off.counts.elements, "109: a table");
    for n in 110..=125 {
        let (off, on) = (near(n, Options::default()), near(n, flag()));
        assert!(declared(&off) > 112, "{n}");
        assert_eq!(on.output, off.output, "{n}");
    }
}

/// Under `--goal size` tables are on without the flag; `--no-opt=const-tables`
/// (the pass off) restores the plain output.
#[test]
fn goal_size_makes_a_table_by_default() {
    let size = |passes: Passes, x: Experimental| Options {
        goal: Goal::Size,
        passes,
        experimental: x,
        ..Options::default()
    };
    let go = |o: Options| {
        let (c, _) = compile_str("tables.ovr", PRICES, o);
        assert!(!failed(&c), "{:?}", c.diags.list);
        c
    };
    let plain = go(size(
        Passes::default().without("const-tables"),
        Experimental::default(),
    ));
    assert!(!plain.output.as_deref().unwrap().contains("_table"));
    assert_eq!(
        plain.output.as_deref().map(fnv),
        Some(fnv(&output(PRICES, false))),
        "same as the base output"
    );
    let by_default = go(size(Passes::default(), Experimental::default()));
    let out = by_default.output.as_deref().unwrap();
    assert!(out.contains("_table"), "{out}");
    assert!(by_default.counts.elements < plain.counts.elements);
    // With the flag as well it is simply on; the flag wins over --no-opt=const-tables.
    let flagged = go(size(Passes::default(), Experimental::only("const-tables")));
    assert_eq!(flagged.output, by_default.output);
    let both = go(size(
        Passes::default().without("const-tables"),
        Experimental::only("const-tables"),
    ));
    assert_eq!(both.output, by_default.output);
    // The same under the same pass list for the other goals: off.
    for goal in [Goal::Balanced, Goal::Speed, Goal::Rate(0.5)] {
        let c = go(Options {
            goal,
            ..Options::default()
        });
        assert!(!c.output.as_deref().unwrap().contains("_table"), "{goal:?}");
        let c = go(Options { goal, ..flag() });
        assert!(c.output.as_deref().unwrap().contains("_table"), "{goal:?}");
    }
}

/// `--no-opt` (no list) turns every pass off, tables too.
#[test]
fn no_opt_turns_tables_off_under_size() {
    let (c, _) = compile_str(
        "tables.ovr",
        PRICES,
        Options {
            goal: Goal::Size,
            optimize: false,
            ..Options::default()
        },
    );
    assert!(!c.output.unwrap().contains("_table"));
}

/// Hashes taken from phase2/main `d2dd90d` with `--goal size`: with the
/// pass off, goal size is the base output.
#[test]
fn goal_size_without_tables_is_the_base_output() {
    let pins = [
        (include_str!("behaviour/const_tables.ovr"), PIN_TABLES),
        (include_str!("behaviour/places.ovr"), PIN_PLACES),
        (include_str!("behaviour/eval_order.ovr"), PIN_EVAL_ORDER),
    ];
    for (src, pin) in pins {
        let opts = Options {
            goal: Goal::Size,
            passes: Passes::default().without("const-tables"),
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", src, opts);
        assert_eq!(fnv(&c.output.unwrap()), pin);
    }
}

/// `n` rules, each with a loop that reads a 40-element constant array and
/// a loop-invariant value. Under `speed` hoisting moves the invariant out
/// of the loop and spends elements: about 110 a rule against 26 for size
/// with the table (106 without).
fn loops(n: usize) -> String {
    let big: Vec<String> = (0..40).map(|i| (i * 7 + 1).to_string()).collect();
    let mut src = format!(
        "const BIG: [Number] = [{}];\nglobal t: Number = 0;\nglobal k: Number = 0;\nglobal m: Number = 0;\n",
        big.join(", ")
    );
    for i in 0..n {
        let m = i + 2;
        src.push_str(&format!(
            "rule \"r{i}\" {{ for j in 0..4 {{ t = t + (k * 3 + m * {m}) + BIG[j]; }} }}\n"
        ));
    }
    src
}

fn has_w0502(c: &overrust_compiler::Compilation) -> bool {
    c.diags.list.iter().any(|d| d.code == "W0502")
}

/// A balanced or speed compile over the element limit is re-optimised for
/// size (W0502). That fallback does not turn tables on; with the flag it
/// uses them; `--goal size` itself makes them.
#[test]
fn the_w0502_fallback_does_not_turn_tables_on() {
    // 300 rules: speed spends the program over the limit (33000 elements),
    // and the size fallback fits (31800) only without help from tables.
    let src = loops(300);
    for goal in [Goal::Speed, Goal::Rate(1e6)] {
        let (c, _) = compile_str(
            "loops.ovr",
            &src,
            Options {
                goal,
                ..Options::default()
            },
        );
        assert!(has_w0502(&c), "{goal:?}: {:?}", c.diags.list);
        assert!(!failed(&c), "{goal:?}: {:?}", c.diags.list);
        let out = c.output.as_deref().unwrap();
        assert!(
            !out.contains("_table"),
            "{goal:?}: the fallback made a table"
        );
        assert_eq!(c.counts.elements, 31800, "{goal:?}");
    }
    // The goal size itself makes the table: a quarter of the elements.
    let (c, _) = compile_str(
        "loops.ovr",
        &src,
        Options {
            goal: Goal::Size,
            ..Options::default()
        },
    );
    assert!(!has_w0502(&c) && !failed(&c));
    assert!(c.output.as_deref().unwrap().contains("_table"));
    assert!(c.counts.elements < 8000, "{}", c.counts.elements);
}

#[test]
fn the_w0502_fallback_uses_tables_when_the_flag_was_given() {
    // 1250 rules: speed with tables is still over the limit (35083), the
    // fallback for size fits with them (32500) and not without.
    let src = loops(1250);
    let (c, _) = compile_str(
        "loops.ovr",
        &src,
        Options {
            goal: Goal::Speed,
            ..flag()
        },
    );
    assert!(has_w0502(&c), "{:?}", c.diags.list);
    assert!(!failed(&c), "{:?}", c.diags.list);
    assert!(c.output.as_deref().unwrap().contains("_table"));
    assert!(c.counts.elements <= 32768);
    // Without the flag the fallback has no table and the program is too big.
    let (c, _) = compile_str(
        "loops.ovr",
        &src,
        Options {
            goal: Goal::Speed,
            ..Options::default()
        },
    );
    assert!(has_w0502(&c) && failed(&c));
}
