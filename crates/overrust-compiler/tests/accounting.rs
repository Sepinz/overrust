//! Resource accounting (Phase III P7, D0.3): where the elements and the
//! variables of a program go. Report only, so the first test is that
//! asking for it changes nothing; the others are that what it reports
//! adds up.

use overrust_compiler::account::{Kind, by_function};
use overrust_compiler::goal::Goal;
use overrust_compiler::{Compilation, Options, compile_str};
use std::path::{Path, PathBuf};

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn accounted(name: &str, src: &str) -> (Compilation, overrust_syntax::SourceMap) {
    let opts = Options {
        account: true,
        ..Options::default()
    };
    compile_str(name, src, opts)
}

/// Inlined functions (two copies of one, a call chain), an expression
/// function, a subroutine, a struct, std, locals across a wait, and a
/// global's initial value.
const MIXED: &str = r#"
use std::timer::Countdown;
use std::math::clamp;

struct Pt { x: Number, y: Number }

global clock: Countdown = Countdown::done();
global spot: Pt = Pt { x: 1, y: 2 };
global total: Number = 5 * 3;
player kills: Number = 0;

fn double(n: Number) -> Number { n * 2 }

fn bump(n: Number) {
    kills += n;
    spot.x = clamp(spot.x + double(n), 0, 10);
}

fn bump_twice(n: Number) {
    bump(n);
    bump(n + 1);
}

#[subroutine]
fn heavy(a: Number) -> Number {
    let t = a * 2;
    wait(1);
    t + kills
}

rule "A" on each_player {
    bump_twice(1);
    let keep = kills + 1;
    wait(1);
    let h = heavy(3);
    clock.start(5);
    if clock.is_done() { kills = h + keep; }
}

rule "B" {
    clock.show("Time");
}
"#;

fn programs() -> Vec<(String, String)> {
    let mut out = vec![("mixed.ovr".to_string(), MIXED.to_string())];
    for p in [
        "bench/modes/koth/koth.ovr",
        "verify/verify.ovr",
        "verify/calls.ovr",
        "verify/arrays.ovr",
        "verify/entities.ovr",
        "examples/hello.ovr",
        "examples/streaks.ovr",
        "crates/overrust-compiler/tests/cases/tour.ovr",
        "crates/overrust-compiler/tests/cases/features.ovr",
    ] {
        if let Ok(text) = std::fs::read_to_string(repo(p)) {
            out.push((p.to_string(), text));
        }
    }
    out
}

#[test]
fn asking_for_the_accounting_changes_nothing() {
    for (name, src) in programs() {
        let (plain, _) = compile_str(&name, &src, Options::default());
        let (with, _) = accounted(&name, &src);
        assert_eq!(plain.output, with.output, "{name}: the text differs");
        assert_eq!(plain.counts, with.counts, "{name}");
        assert_eq!(plain.alloc.declared_global, with.alloc.declared_global);
        assert_eq!(plain.alloc.player_slots, with.alloc.player_slots);
        assert!(plain.account.is_none() && with.account.is_some());
    }
}

#[test]
fn elements_by_function_add_up_to_the_program() {
    for (name, src) in programs() {
        let (c, sm) = accounted(&name, &src);
        let Some(r) = by_function(&c, &sm) else {
            assert!(c.output.is_none(), "{name}: compiled, but no report");
            continue;
        };
        assert_eq!(r.total, c.counts.elements, "{name}");
        assert_eq!(
            r.attributed() + r.glue.total(),
            c.counts.elements,
            "{name}: own elements and glue are the program"
        );
        assert_eq!(r.glue.unreconciled, 0, "{name}: every element is counted");
        for row in &r.rows {
            assert!(row.total >= row.own, "{name}: {}", row.name);
        }
        // A rule's total is every element in it: the rows of the rules
        // add up to the elements that are in a rule at all.
        let rules: u32 = r
            .rows
            .iter()
            .filter(|x| x.kind == Kind::Rule)
            .map(|x| x.total)
            .sum();
        let subs: u32 = r
            .rows
            .iter()
            .filter(|x| {
                matches!(
                    x.kind,
                    Kind::Subroutine | Kind::Outlined | Kind::Initialiser
                )
            })
            .map(|x| x.total)
            .sum();
        assert_eq!(
            rules + subs + r.glue.total(),
            c.counts.elements,
            "{name}: rules, subroutines and initial values hold everything but the glue"
        );
    }
}

#[test]
fn a_statement_is_attributed_to_its_function_and_every_caller() {
    let (c, sm) = accounted("mixed.ovr", MIXED);
    let r = by_function(&c, &sm).expect("compiles");
    let row = |name: &str| {
        r.rows
            .iter()
            .find(|x| x.name == name)
            .unwrap_or_else(|| panic!("no row `{name}`: {:?}", r.rows))
    };
    // `bump` is inlined twice, by `bump_twice`.
    let bump = row("bump");
    assert_eq!(bump.calls, 2);
    assert!(bump.own > 0);
    let twice = row("bump_twice");
    assert_eq!(twice.calls, 1);
    assert_eq!(twice.total, twice.own + bump.own, "its callee's statements");
    let a = row("rule \"A\"");
    assert!(
        a.total >= a.own + twice.total,
        "the rule holds what it calls"
    );
    // The subroutine's body is emitted once, with its own row.
    let heavy = row("heavy");
    assert_eq!(heavy.kind, Kind::Subroutine);
    assert!(heavy.own > 0);
    // std functions are rows too, by their qualified name.
    let start = row("std::timer::Countdown::start");
    assert_eq!(start.package, "std::timer");
    assert_eq!(start.calls, 1);
    // An expression function is inlined into its caller's statement: it
    // has calls and no elements of its own.
    let double = row("double");
    assert!(double.calls > 0);
    assert_eq!(double.own, 0);
    // The global's initial value is code the rules do not hold.
    assert!(r.glue.total() > 0);
}

#[test]
fn no_report_without_the_request_or_text() {
    let (c, sm) = compile_str("mixed.ovr", MIXED, Options::default());
    assert!(by_function(&c, &sm).is_none());
    let (c, sm) = accounted("bad.ovr", "rule \"x\" { nothing_here(); }");
    assert!(c.output.is_none() && by_function(&c, &sm).is_none());
}

fn split_adds_up(name: &str, src: &str) -> Compilation {
    let (c, _) = compile_str(name, src, Options::default());
    assert!(c.output.is_some(), "{name}: {:?}", c.diags.list);
    let a = &c.alloc;
    assert_eq!(a.global.total(), a.global_slots, "{name}: global variables");
    assert_eq!(a.player.total(), a.player_slots, "{name}: player variables");
    assert_eq!(
        a.global_slots + a.hoisted_global,
        a.declared_global,
        "{name}: the optimiser adds only its hoists"
    );
    c
}

#[test]
fn variable_categories_add_up_on_every_program() {
    for (name, src) in programs() {
        let (c, _) = compile_str(&name, &src, Options::default());
        if c.output.is_none() {
            continue;
        }
        let a = &c.alloc;
        assert_eq!(a.global.total(), a.global_slots, "{name}");
        assert_eq!(a.player.total(), a.player_slots, "{name}");
        assert_eq!(
            a.global_slots + a.hoisted_global,
            a.declared_global,
            "{name}"
        );
    }
}

#[test]
fn declared_variables_are_counted_apart_from_locals() {
    let c = split_adds_up(
        "declared.ovr",
        "global a: Number = 0;\nglobal b: Number = 0;\nplayer p: Number = 0;\n\
         rule \"r\" on each_player { a = b + 1; p = 2; }\n",
    );
    let a = c.alloc;
    assert_eq!((a.global.declared, a.player.declared), (2, 1));
    assert_eq!(a.global.struct_fields + a.player.struct_fields, 0);
    assert_eq!(a.global.total(), 2);
    assert_eq!(a.player.total(), 1);
}

#[test]
fn struct_fields_are_variables_of_their_own() {
    let c = split_adds_up(
        "structs.ovr",
        "struct Zone { x: Number, y: Number, r: Number }\n\
         global z: Zone = Zone { x: 1, y: 2, r: 3 };\n\
         global n: Number = 0;\n\
         rule \"r\" { n = z.x + z.y + z.r; z.r = 4; }\n",
    );
    let g = c.alloc.global;
    assert_eq!(g.struct_fields, 3);
    assert_eq!(g.struct_vars, 1);
    assert_eq!(g.declared, 1);
    assert_eq!(g.total(), 4);
}

#[test]
fn locals_that_live_across_no_wait_share_a_pool() {
    let c = split_adds_up(
        "pool.ovr",
        "global out: Number = 0;\n\
         rule \"one\" { let a = out + 1; let b = a * 2; out = a + b; }\n\
         rule \"two\" { let c = out + 3; let d = c * 5; out = c + d; }\n",
    );
    let g = c.alloc.global;
    assert!(g.locals_pooled + g.locals_removed >= 2, "{g:?}");
    assert_eq!(g.rule_locals, 0, "nothing lives across a wait");
    assert!(g.pooled <= 2, "the rules share their slots: {g:?}");
}

#[test]
fn locals_across_a_wait_and_subroutines_take_slots_of_their_own() {
    let c = split_adds_up(
        "own.ovr",
        "global out: Number = 0;\n\
         #[subroutine(global)]\nfn slow(x: Number) -> Number {\n    let kept = x * 2;\n    wait(0.1);\n    kept + x\n}\n\
         rule \"busy\" {\n    let a = out + 1;\n    let b = out + 2;\n    wait(0.5);\n    out = a + b + slow(a);\n}\n",
    );
    let g = c.alloc.global;
    assert!(g.rule_locals >= 2, "a and b live across the wait: {g:?}");
    assert!(g.subroutine >= 1, "the subroutine's own slots: {g:?}");
    assert!(g.locals_exclusive >= 3, "{g:?}");
}

#[test]
fn hoisted_temporaries_are_counted_apart() {
    // A repeated costly value is hoisted into a temporary.
    let src = "global out: Number = 0;\nglobal v: Vector = vector(1, 2, 3);\n\
         rule \"r\" on each_player {\n    out = distance_between(position_of(event_player()), v) \
         + distance_between(position_of(event_player()), v);\n    wait(1);\n    \
         out = distance_between(position_of(event_player()), v) \
         + distance_between(position_of(event_player()), v);\n}\n";
    let c = split_adds_up("hoist.ovr", src);
    // Whether this program hoists is the optimiser's business: what is
    // asked is that a hoist, when there is one, is not in another count.
    let a = c.alloc;
    assert_eq!(
        a.global.total() + a.hoisted_global,
        a.declared_global,
        "{:?}",
        a.global
    );
    let koth = std::fs::read_to_string(repo("bench/modes/koth/koth.ovr")).expect("koth");
    let (k, _) = compile_str("koth.ovr", &koth, Options::default());
    assert!(
        k.alloc.hoisted_global > 0,
        "koth hoists: the category is exercised ({:?})",
        k.alloc
    );
    assert_eq!(
        k.alloc.global.total() + k.alloc.hoisted_global,
        k.alloc.declared_global
    );
}

// ---------------------------------------------------------------- std table

#[test]
fn every_std_function_is_measured() {
    let missing = overrust_compiler::stdcosts::unmeasured();
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn a_std_call_costs_what_the_table_says() {
    // `clamp` as an operand: `Min(Max(a, lo), hi)`: 4 value nodes and 3
    // variable reads of 2 elements.
    let table = overrust_compiler::stdcosts::render();
    let row = table
        .lines()
        .find(|l| l.contains("fn clamp("))
        .expect("clamp is in the table");
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    assert_eq!(cells[2], "8", "{row}");
    // Written out as `out = clamp(a, b, c)` against `out = a`: the table's
    // figure is the call as an operand, 2 more than the read it replaces.
    let src = "global a: Number = 1;\nglobal b: Number = 1;\nglobal c: Number = 1;\n\
               global out: Number = 0;\n\
               rule \"p\" { out = std::math::clamp(a, b, c); }\n";
    let (c, _) = compile_str("clamp.ovr", src, Options::default());
    let with = i64::from(c.counts.elements);
    let (c, _) = compile_str(
        "clamp0.ovr",
        &src.replace("std::math::clamp(a, b, c)", "a"),
        Options::default(),
    );
    assert_eq!(with - i64::from(c.counts.elements), 8 - 2);
}

#[test]
fn the_cost_table_is_up_to_date() {
    let table = overrust_compiler::stdcosts::render();
    let path = repo("docs/std-costs.md");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&path, &table).expect("write docs/std-costs.md");
    }
    let have = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        have == table,
        "docs/std-costs.md is out of date: regenerate it with \
         `cargo run -p overrust-compiler --example std_costs` (or BLESS=1)"
    );
}

#[test]
fn the_table_prices_closures_texts_and_entities() {
    let table = overrust_compiler::stdcosts::render();
    let line = |needle: &str| {
        table
            .lines()
            .find(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no row {needle}"))
            .to_string()
    };
    assert!(line("fn count_where(").ends_with("| fixed |"));
    // A HUD with a text: one string, one text of the text pool, and no
    // effect, beam or icon.
    let hud = line("fn team_scores(");
    let cells: Vec<&str> = hud.split('|').map(str::trim).collect();
    assert_eq!((cells[4], cells[5], cells[6]), ("1", "1", "0"), "{hud}");
    // An effect: no text, one entity.
    let ring = line("fn Circle::show(");
    let cells: Vec<&str> = ring.split('|').map(str::trim).collect();
    assert_eq!((cells[5], cells[6]), ("0", "1"), "{ring}");
    assert!(hud.contains("fixed"));
    // A pure arithmetic function creates nothing.
    let clamp = line("fn clamp(");
    let cells: Vec<&str> = clamp.split('|').map(str::trim).collect();
    assert_eq!(
        (cells[3], cells[4], cells[5], cells[6]),
        ("0", "0", "0", "0"),
        "{clamp}"
    );
}

// ------------------------------------------------- exact counts, by hand

fn rows(src: &str, goal: Goal) -> overrust_compiler::account::Report {
    let opts = Options {
        account: true,
        goal,
        ..Options::default()
    };
    let (c, sm) = compile_str("hand.ovr", src, opts);
    by_function(&c, &sm).unwrap_or_else(|| panic!("no report: {:?}", c.diags.list))
}

fn row<'a>(
    r: &'a overrust_compiler::account::Report,
    name: &str,
) -> &'a overrust_compiler::account::Row {
    r.rows
        .iter()
        .find(|x| x.name == name)
        .unwrap_or_else(|| panic!("no row `{name}` in {:?}", r.rows))
}

#[test]
fn a_called_function_and_its_rule_by_hand() {
    // `Global.g += n` is 2 elements (the action, the number), and so are
    // `Wait(1, Ignore Condition)` and `Global.g = 0`; the rule is 1.
    let r = rows(
        "global g: Number = 0;\nfn add(n: Number) { g += n; }\n\
         rule \"R\" { add(1); add(2); wait(1); g = 0; }\n",
        Goal::Balanced,
    );
    let add = row(&r, "add");
    assert_eq!((add.calls, add.own, add.total), (2, 2 + 2, 4));
    let rule = row(&r, "rule \"R\"");
    assert_eq!((rule.own, rule.total), (1 + 2 + 2, 9));
    assert_eq!((r.total, r.glue.total(), r.rows.len()), (9, 0, 2));
}

#[test]
fn initial_values_are_their_own_row_and_the_header_is_glue() {
    // `Global.g = 5`: 2; `Global.v = Vector(1, 2, 3)`: 1 + a Vector (1 + 3
    // numbers of 2 = 7) less 1 for being a top-level argument = 7 -> the
    // action is 1 + 6 = 7. The first rule's header is 1. `g += 1`: 2.
    let r = rows(
        "global g: Number = 5;\nglobal v: Vector = vector(1, 2, 3);\n\
         rule \"R\" { g += 1; }\n",
        Goal::Balanced,
    );
    let init = row(&r, "initial values of globals");
    assert_eq!(init.kind, Kind::Initialiser);
    assert_eq!(init.own, 2 + 7);
    assert_eq!(row(&r, "rule \"R\"").own, 1 + 2);
    assert_eq!(r.glue.generated, 1, "the header of the generated rule");
    assert_eq!(r.total, 9 + 3 + 1);
}

#[test]
fn outlined_code_is_a_row_with_its_callers() {
    // Three rules repeat `a = 1; b = 2; c = 3;` (6 elements). The size
    // goal makes it a subroutine: its header and 6 are the subroutine's;
    // each rule keeps its header, the call (1), the wait (`Wait(True)`
    // under that goal: 1 less than `Wait(1)`, so 1) and its own
    // assignment (2).
    let src = "global a: Number = 0;\nglobal b: Number = 0;\nglobal c: Number = 0;\n\
         rule \"one\" { a = 1; b = 2; c = 3; wait(1); a = 7; }\n\
         rule \"two\" { a = 1; b = 2; c = 3; wait(1); b = 7; }\n\
         rule \"three\" { a = 1; b = 2; c = 3; wait(1); c = 7; }\n";
    let r = rows(src, Goal::Size);
    let sub = row(&r, "_outline0");
    assert_eq!(sub.kind, Kind::Outlined);
    assert_eq!((sub.own, sub.total, sub.calls), (1 + 6, 7, 3));
    let mut callers = sub.callers.clone();
    callers.sort();
    assert_eq!(
        callers,
        [
            ("rule \"one\"".to_string(), 1),
            ("rule \"three\"".to_string(), 1),
            ("rule \"two\"".to_string(), 1)
        ]
    );
    for rule in ["one", "two", "three"] {
        assert_eq!(row(&r, &format!("rule \"{rule}\"")).own, 1 + 1 + 1 + 2);
    }
    assert_eq!((r.total, r.glue.total()), (7 + 15, 0));
    // Without the size goal nothing is outlined and the rules hold it.
    let plain = rows(src, Goal::Balanced);
    assert!(plain.rows.iter().all(|x| x.kind != Kind::Outlined));
    assert_eq!(row(&plain, "rule \"one\"").own, 1 + 6 + 2 + 2);
}

#[test]
fn a_program_over_the_limit_is_still_accounted() {
    // 800 rules of 20 assignments to 20 globals: about 33,000 elements.
    let mut src = String::new();
    for g in 0..20 {
        src.push_str(&format!("global g{g}: Number = 0;\n"));
    }
    for r in 0..800 {
        src.push_str(&format!("rule \"R{r}\" {{\n"));
        for g in 0..20 {
            src.push_str(&format!("    g{g} = {};\n", r * 20 + g + 1));
        }
        src.push_str("}\n");
    }
    let opts = Options {
        account: true,
        ..Options::default()
    };
    let (c, sm) = compile_str("big.ovr", &src, opts);
    assert!(c.output.is_none(), "over the limit: no text");
    assert!(c.counts.elements > 32_768);
    let r = by_function(&c, &sm).expect("accounted all the same");
    assert_eq!(r.total, c.counts.elements);
    assert_eq!(r.attributed() + r.glue.total(), r.total);
    assert_eq!(r.rows.iter().filter(|x| x.kind == Kind::Rule).count(), 800);
}

#[test]
fn packed_struct_variables_are_counted_apart_from_fields() {
    let src = concat!(
        "#[packed]\nstruct P { x: Number, y: Number }\n",
        "struct Q { x: Number, y: Number }\n",
        "global a: P = P { x: 1, y: 2 };\nglobal b: Q = Q { x: 3, y: 4 };\n",
        "rule \"r\" { a.x = b.y; }\n"
    );
    let (c, _) = compile_str("packed.ovr", src, Options::default());
    assert!(c.output.is_some(), "{:?}", c.diags.list);
    let g = c.alloc.global;
    assert_eq!((g.packed, g.struct_fields), (1, 2), "{g:?}");
    assert_eq!(g.total(), c.alloc.global_slots);
}

// ------------------------------------------------- fixed or depends

fn table_row(name: &str) -> String {
    overrust_compiler::stdcosts::render()
        .lines()
        .find(|l| l.contains(name))
        .unwrap_or_else(|| panic!("no row {name}"))
        .to_string()
}

#[test]
fn arguments_are_fixed_when_each_is_read_once() {
    for f in [
        "fn clamp(",
        "fn Countdown::start(",
        "fn Countdown::of(",
        "fn Circle::show(",
        "fn Cooldown::show_bar(",
        "fn count_where(",
        "fn sum_by(",
        "fn Round::new(",
    ] {
        assert!(table_row(f).ends_with("| fixed |"), "{}", table_row(f));
    }
}

#[test]
fn arguments_read_twice_depend() {
    let lerp = table_row("fn lerp(");
    assert!(
        lerp.contains("depends on arguments: reads `a` 2 times"),
        "{lerp}"
    );
    assert!(!lerp.contains("`b`") && !lerp.contains("`t`"), "{lerp}");
    let in_box = table_row("fn in_box(");
    assert!(in_box.contains("reads `p` 6 times"), "{in_box}");
    assert!(table_row("fn wrap(").contains("reads `n` 3 times"));
}
