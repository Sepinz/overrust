//! What the game wants written once (sitting 2026-12-17, game
//! 2.26.0.1 - 156318.1): a subroutine defined by one rule (E0506), and a
//! Workshop setting (kind, category and name) written at one place
//! (E0507). Two different settings named alike ignoring case and spacing
//! are a warning (W0512): the game's message says they are refused, but
//! five of different kinds named alike imported on 2026-12-05. A repeat
//! with a disabled rule, action or condition is a warning (W0513), but for
//! the two forms the game was seen with on 2026-12-21: a subroutine's
//! disabled rule before its enabled one imports, and a setting repeated in
//! a disabled action of the same rule is refused (E0507). Checked for
//! Workshop text as read and as compiled, for OverPy, and for OverRust as
//! compiled: a setting written once in the source can still be written
//! twice by inlining.

use overrust_compiler::{Compilation, Options, compile_program, compile_str};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};
use std::path::Path;

fn codes(c: &Compilation) -> Vec<&'static str> {
    c.diags
        .list
        .iter()
        .filter(|d| d.severity == overrust_syntax::diag::Severity::Error)
        .map(|d| d.code)
        .collect()
}

fn warnings(c: &Compilation, code: &str) -> usize {
    c.diags.list.iter().filter(|d| d.code == code).count()
}

fn settings_in(out: &str) -> usize {
    out.matches("Workshop Setting ").count()
}

fn ovr(src: &str) -> Compilation {
    compile_str("t.ovr", src, Options::default()).0
}

fn ovr_with(src: &str, opts: Options) -> Compilation {
    compile_str("t.ovr", src, opts).0
}

fn ow(text: &str) -> Compilation {
    let mut d = Diagnostics::new();
    let prog = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    compile_program(prog, Options::default())
}

fn opy(src: &str) -> Compilation {
    let mut sm = SourceMap::new();
    let file = sm.add("main.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("nothing to include".into());
    let prog =
        overrust_compiler::overpy::compile(&mut sm, file, Path::new("main.opy"), &mut load, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    compile_program(prog, Options::default())
}

const SETTING: &str =
    r#"Workshop Setting Integer(Custom String("c"), Custom String("S1 value"), 5, 0, 100, 0)"#;

/// Workshop text: a `variables` block, the subroutine `f`, and `rules`.
fn text(rules: &str) -> String {
    format!(
        "variables\n{{\n\tglobal:\n\t\t0: a\n\t\t1: b\n}}\n\nsubroutines\n{{\n\t0: f\n}}\n\n{rules}"
    )
}

fn rule(name: &str, event: &str, conditions: &str, actions: &str) -> String {
    let conditions = if conditions.is_empty() {
        String::new()
    } else {
        format!("\n\tconditions\n\t{{\n{conditions}\n\t}}\n")
    };
    format!(
        "rule(\"{name}\")\n{{\n\tevent\n\t{{\n{event}\n\t}}\n{conditions}\n\tactions\n\t{{\n{actions}\n\t}}\n}}\n\n"
    )
}

const GLOBAL: &str = "\t\tOngoing - Global;";
const SUB_F: &str = "\t\tSubroutine;\n\t\tf;";

// --- Workshop text ---

/// The Z2 paste of 2026-12-17 defined `f3s1` in two rules; the game
/// refused it and rc.5 `check` passed it.
#[test]
fn a_subroutine_defined_by_two_rules_is_refused() {
    let t = text(&format!(
        "{}{}{}",
        rule("one", SUB_F, "", "\t\tGlobal.a = 1;"),
        rule("two", SUB_F, "", "\t\tGlobal.a = 2;"),
        rule("caller", GLOBAL, "", "\t\tCall Subroutine(f);"),
    ));
    let c = ow(&t);
    assert_eq!(codes(&c), ["E0506"], "{:?}", c.diags.list);
    assert!(c.output.is_none());
    let d = &c.diags.list[0];
    assert!(d.message.contains("`f`"), "{}", d.message);
    assert!(d.message.contains("\"one\" and \"two\""), "{}", d.message);
    // At the second rule's head, `rule("two")`.
    assert_eq!(&t[d.span.lo as usize..d.span.hi as usize], "rule(\"two\")");
    // A third rule is a second repeat.
    let t3 = text(&format!(
        "{}{}{}",
        rule("one", SUB_F, "", "\t\tGlobal.a = 1;"),
        rule("two", SUB_F, "", "\t\tGlobal.a = 2;"),
        rule("three", SUB_F, "", "\t\tGlobal.a = 3;"),
    ));
    assert_eq!(codes(&ow(&t3)), ["E0506", "E0506"]);
}

#[test]
fn one_rule_for_each_subroutine_is_taken() {
    let t = text(&format!(
        "{}{}",
        rule("one", SUB_F, "", "\t\tGlobal.a = 1;"),
        rule("caller", GLOBAL, "", "\t\tCall Subroutine(f);"),
    ));
    let c = ow(&t);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
}

/// The game refused two enabled rules; an enabled one and then a disabled
/// one was never tried: a warning, which says so.
#[test]
fn a_disabled_rule_defining_the_subroutine_again_is_a_warning() {
    let t = text(&format!(
        "{}disabled {}",
        rule("one", SUB_F, "", "\t\tGlobal.a = 1;"),
        rule("two", SUB_F, "", "\t\tGlobal.a = 2;"),
    ));
    let c = ow(&t);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert!(c.output.is_some());
    assert_eq!(warnings(&c, "W0513"), 1, "{:?}", c.diags.list);
    let d = c.diags.list.iter().find(|d| d.code == "W0513").unwrap();
    assert!(d.message.contains("`f`"), "{}", d.message);
    assert!(
        d.notes.iter().any(|n| n.contains("never tried")),
        "{:?}",
        d.notes
    );
    // A third, enabled rule after the disabled one is refused with the
    // first, enabled one.
    let t = text(&format!(
        "{}disabled {}{}",
        rule("one", SUB_F, "", "\t\tGlobal.a = 1;"),
        rule("two", SUB_F, "", "\t\tGlobal.a = 2;"),
        rule("three", SUB_F, "", "\t\tGlobal.a = 3;"),
    ));
    let c = ow(&t);
    assert_eq!(codes(&c), ["E0506"], "{:?}", c.diags.list);
    let e = c.diags.list.iter().find(|d| d.code == "E0506").unwrap();
    assert!(e.message.contains("\"one\" and \"three\""), "{}", e.message);
    assert_eq!(warnings(&c, "W0513"), 1);
}

/// Sitting 2026-12-21, paste e00a-w0513-sub: a disabled rule for the
/// subroutine, then an enabled one. The text imported, and the call ran the
/// enabled rule only.
#[test]
fn a_disabled_rule_before_the_enabled_one_is_taken() {
    let t = text(&format!(
        "disabled {}{}{}",
        rule("off", SUB_F, "", "\t\tGlobal.b += 1;"),
        rule("on", SUB_F, "", "\t\tGlobal.a += 1;"),
        rule("call", GLOBAL, "", "\t\tCall Subroutine(f);"),
    ));
    let c = ow(&t);
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    let mut d = Diagnostics::new();
    let p = parse_workshop(&c.output.unwrap(), 0, &mut d);
    let o = simulate(&p, &Config::default());
    let ran: Vec<_> = o.globals.iter().map(|(_, v)| v.to_string()).collect();
    assert_eq!(ran, ["1", "0"]);
}

/// Forms near that one which no paste tried stay warnings: two disabled
/// rules, with or without an enabled one between or after them.
#[test]
fn other_disabled_rules_for_a_subroutine_are_warnings() {
    let one = rule("one", SUB_F, "", "\t\tGlobal.a = 1;");
    let two = rule("two", SUB_F, "", "\t\tGlobal.a = 2;");
    let three = rule("three", SUB_F, "", "\t\tGlobal.a = 3;");
    for (t, rules) in [
        (format!("disabled {one}disabled {two}"), ["one", "two"]),
        (
            format!("disabled {one}disabled {two}{three}"),
            ["one", "two"],
        ),
        (
            format!("disabled {one}{two}disabled {three}"),
            ["two", "three"],
        ),
    ] {
        let c = ow(&text(&t));
        assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
        assert_eq!(warnings(&c, "W0513"), 1, "{:?}", c.diags.list);
        let d = c.diags.list.iter().find(|d| d.code == "W0513").unwrap();
        let named = format!("\"{}\" and \"{}\"", rules[0], rules[1]);
        assert!(d.message.contains(&named), "{}", d.message);
    }
}

/// The text is refused as written, though the optimiser would merge the
/// two reads of one rule into one.
#[test]
fn a_setting_written_twice_in_text_is_refused_as_read() {
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!("\t\tGlobal.a = {SETTING};\n\t\tGlobal.b = {SETTING};"),
    ));
    let c = ow(&t);
    assert_eq!(codes(&c), ["E0507"], "{:?}", c.diags.list);
    let d = &c.diags.list[0];
    assert!(
        d.message
            .contains("\"S1 value\" is written at more than one place"),
        "{}",
        d.message
    );
    // At the second place, with the first as a secondary label.
    let line = |at: u32| t[..at as usize].matches('\n').count();
    assert!(line(d.span.lo) > line(d.secondary[0].span.lo));
    // Not reported again for the compiled program.
    assert_eq!(c.diags.list.iter().filter(|d| d.code == "E0507").count(), 1);
}

#[test]
fn a_setting_in_a_condition_and_an_action_is_refused() {
    let t = text(&rule(
        "r",
        GLOBAL,
        &format!("\t\t{SETTING} == 5;"),
        &format!("\t\tGlobal.a = {SETTING};"),
    ));
    assert_eq!(codes(&ow(&t)), ["E0507"]);
}

/// A disabled condition is in the text, though the IR drops it: a repeat
/// with it was never tried in game, so it is a warning.
#[test]
fn a_setting_in_a_disabled_condition_is_a_warning() {
    let t = text(&rule(
        "r",
        GLOBAL,
        &format!("\t\tdisabled {SETTING} == 5;"),
        &format!("\t\tGlobal.a = {SETTING};"),
    ));
    let c = ow(&t);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0513"), 1);
}

/// Sitting 2026-12-21, paste e00b-w0513-set: an action reads the setting
/// and a disabled action after it, in the same rule, does again. The game
/// refused the text.
#[test]
fn a_setting_in_a_disabled_action_after_an_enabled_one_is_refused() {
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!("\t\tGlobal.a = {SETTING};\n\t\tdisabled Global.b = {SETTING};"),
    ));
    let c = ow(&t);
    assert_eq!(codes(&c), ["E0507"], "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0513"), 0);
    let help = &c.diags.list[0].help;
    assert!(help.iter().any(|h| h.contains("2026-12-21")), "{help:?}");
    // With one more disabled before them, the two are there all the same.
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!(
            "\t\tdisabled Global.b = {SETTING};\n\t\tGlobal.a = {SETTING};\n\t\tdisabled Global.b = {SETTING};"
        ),
    ));
    assert_eq!(codes(&ow(&t)), ["E0507"]);
}

/// The same from source: `#[disabled]` writes the action disabled.
#[test]
fn a_setting_in_a_disabled_statement_of_source_is_refused() {
    let src = r#"global x: Number = 0;
global y: Number = 0;
rule "one" {
    x = workshop_setting_integer("c", "S1 value", 5, 0, 100, 0);
    #[disabled]
    y = workshop_setting_integer("c", "S1 value", 5, 0, 100, 0);
}
"#;
    let c = ovr(src);
    assert_eq!(codes(&c), ["E0507"], "{:?}", c.diags.list);
}

/// The forms no paste tried stay warnings.
#[test]
fn a_setting_repeated_with_another_disabled_place_is_a_warning() {
    let on = |x: &str| format!("\t\tGlobal.{x} = {SETTING};");
    let off = |x: &str| format!("\t\tdisabled Global.{x} = {SETTING};");
    for (what, rules) in [
        (
            "the disabled action first",
            rule("r", GLOBAL, "", &format!("{}\n{}", off("a"), on("b"))),
        ),
        (
            "two disabled actions",
            rule("r", GLOBAL, "", &format!("{}\n{}", off("a"), off("b"))),
        ),
        (
            "a disabled action of another rule",
            rule("one", GLOBAL, "", &on("a")) + &rule("two", GLOBAL, "", &off("b")),
        ),
        (
            "a condition, then a disabled action",
            rule("r", GLOBAL, &format!("\t\t{SETTING} == 5;"), &off("b")),
        ),
        (
            "a disabled action in a disabled rule",
            format!(
                "disabled {}",
                rule("r", GLOBAL, "", &format!("{}\n{}", on("a"), off("b")))
            ),
        ),
    ] {
        let c = ow(&text(&rules));
        assert!(codes(&c).is_empty(), "{what}: {:?}", c.diags.list);
        assert_eq!(warnings(&c, "W0513"), 1, "{what}: {:?}", c.diags.list);
    }
}

/// The reader drops an `Else` without an `If` and lists what is in it
/// after the rest of the rule: the disabled action is written first here,
/// a form no paste tried.
#[test]
fn a_disabled_action_the_reader_drops_is_not_taken_as_the_later_one() {
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!(
            "\t\tElse;\n\t\t\tdisabled Global.b = {SETTING};\n\t\tEnd;\n\t\tGlobal.a = {SETTING};"
        ),
    ));
    let c = ow(&t);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0513"), 1, "{:?}", c.diags.list);
}

#[test]
fn a_setting_in_a_disabled_rule_is_a_warning() {
    let rules = text(&format!(
        "{}disabled {}",
        rule("one", GLOBAL, "", &format!("\t\tGlobal.a = {SETTING};")),
        rule("two", GLOBAL, "", &format!("\t\tGlobal.b = {SETTING};")),
    ));
    let c = ow(&rules);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0513"), 1);
    // Inside a block of a disabled rule too.
    let block = text(&format!(
        "{}disabled {}",
        rule("one", GLOBAL, "", &format!("\t\tGlobal.a = {SETTING};")),
        rule(
            "two",
            GLOBAL,
            "",
            &format!("\t\tIf(True);\n\t\tGlobal.b = {SETTING};\n\t\tEnd;")
        ),
    ));
    let c = ow(&block);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0513"), 1);
    // A third, enabled place is refused with the first, as is the disabled
    // action between them.
    let third = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!(
            "\t\tGlobal.a = {SETTING};\n\t\tdisabled Global.b = {SETTING};\n\t\tGlobal.b = {SETTING};"
        ),
    ));
    let c = ow(&third);
    assert_eq!(codes(&c), ["E0507", "E0507"], "{:?}", c.diags.list);
}

/// In Workshop text, E0507 underlines the whole action that writes the
/// setting again.
#[test]
fn a_repeat_in_text_underlines_the_whole_action() {
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!("\t\tGlobal.a = {SETTING};\n\t\tGlobal.b = {SETTING};"),
    ));
    let c = ow(&t);
    let d = c.diags.list.iter().find(|d| d.code == "E0507").unwrap();
    assert_eq!(
        &t[d.span.lo as usize..d.span.hi as usize],
        format!("Global.b = {SETTING};")
    );
    assert_eq!(
        &t[d.secondary[0].span.lo as usize..d.secondary[0].span.hi as usize],
        format!("Global.a = {SETTING};")
    );
}

#[test]
fn settings_in_two_rules_are_refused() {
    let t = text(&format!(
        "{}{}",
        rule("one", GLOBAL, "", &format!("\t\tGlobal.a = {SETTING};")),
        rule("two", GLOBAL, "", &format!("\t\tGlobal.b = {SETTING};")),
    ));
    let c = ow(&t);
    assert_eq!(codes(&c), ["E0507"]);
    assert!(
        c.diags.list[0]
            .secondary
            .iter()
            .any(|l| l.message.contains("rule \"one\"")),
        "{:?}",
        c.diags.list[0]
    );
}

#[test]
fn names_alike_but_for_case_and_spacing_are_a_warning() {
    let other = r#"Workshop Setting Toggle(Custom String("d"), Custom String("s1Value"), True, 0)"#;
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!("\t\tGlobal.a = {SETTING};\n\t\tGlobal.b = {other};"),
    ));
    let c = ow(&t);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert!(c.output.is_some());
    // Said once, as read: not again for the compiled program.
    assert_eq!(warnings(&c, "W0512"), 1, "{:?}", c.diags.list);
    let d = c.diags.list.iter().find(|d| d.code == "W0512").unwrap();
    assert!(
        d.message
            .contains("\"S1 value\" and \"s1Value\" have the same name, ignoring case and spacing"),
        "{}",
        d.message
    );
    // Both readings are cited.
    assert!(
        d.notes
            .iter()
            .any(|n| n.contains("2026-12-17") && n.contains("2026-12-05")),
        "{:?}",
        d.notes
    );
}

#[test]
/// The 2026-12-05 locale probe imported five kinds named alike: a warning.
fn two_settings_of_one_name_and_two_kinds_are_a_warning() {
    let other =
        r#"Workshop Setting Real(Custom String("c"), Custom String("S1 value"), 5, 0, 100, 0)"#;
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!("\t\tGlobal.a = {SETTING};\n\t\tGlobal.b = {other};"),
    ));
    let c = ow(&t);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0512"), 1);
    assert!(
        c.diags.list.iter().any(|d| d
            .message
            .contains("two different Workshop settings are named \"S1 value\"")),
        "{:?}",
        c.diags.list
    );
}

/// One setting is its kind, category and name: written again with another
/// default, range or sort order, it is still written twice.
#[test]
fn the_same_setting_with_another_default_is_refused() {
    let other =
        r#"Workshop Setting Integer(Custom String("c"), Custom String("S1 value"), 7, 0, 50, 2)"#;
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!("\t\tGlobal.a = {SETTING};\n\t\tGlobal.b = {other};"),
    ));
    assert_eq!(codes(&ow(&t)), ["E0507"]);
}

/// A repeat is told as one even after another setting named alike.
#[test]
fn a_repeat_after_a_name_clash_is_still_refused() {
    let other =
        r#"Workshop Setting Toggle(Custom String("c"), Custom String("s1 VALUE"), True, 0)"#;
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!("\t\tGlobal.a = {SETTING};\n\t\tGlobal.b = {other};\n\t\tGlobal.b = {other};"),
    ));
    let c = ow(&t);
    assert_eq!(codes(&c), ["E0507"], "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0512"), 1);
}

/// The locale probe that imported on 2026-12-05 passes `check`, with the
/// warning only.
#[test]
fn the_locale_probe_of_2026_12_05_passes_with_warnings() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify/locale/4-values.ow");
    let c = ow(&std::fs::read_to_string(path).unwrap());
    assert!(codes(&c).is_empty(), "{:?}", codes(&c));
    assert_eq!(warnings(&c, "W0512"), 4);
    assert!(c.output.is_some());
}

#[test]
fn settings_of_distinct_names_once_each_are_taken() {
    let other =
        r#"Workshop Setting Integer(Custom String("c"), Custom String("S1 values"), 5, 0, 100, 1)"#;
    let t = text(&rule(
        "r",
        GLOBAL,
        &format!("\t\t{SETTING} == 5;"),
        &format!("\t\tGlobal.b = {other};"),
    ));
    let c = ow(&t);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(settings_in(c.output.as_deref().unwrap()), 2);
}

// --- OverRust ---

/// The Q-S1 paste of 2026-12-17: a function that reads the setting,
/// called in two rules, wrote it twice.
#[test]
fn a_setting_inlined_into_two_rules_is_refused_at_the_second() {
    let src = r#"global a: Number = 0;
global b: Number = 0;
fn s1() -> Number { workshop_setting_integer("c", "S1 value", 5, 0, 100, 0) }
rule "one" { a = s1(); }
rule "two" { b = s1(); }
"#;
    let c = ovr(src);
    assert_eq!(codes(&c), ["E0507"], "{:?}", c.diags.list);
    let d = &c.diags.list[0];
    assert_eq!(&src[d.span.lo as usize..d.span.hi as usize], "b = s1();");
    assert_eq!(
        &src[d.secondary[0].span.lo as usize..d.secondary[0].span.hi as usize],
        "a = s1();"
    );
    assert!(
        d.help.iter().any(|h| h.contains("global s: Number")),
        "{:?}",
        d.help
    );
}

#[test]
fn a_setting_in_a_rule_condition_and_an_action_is_refused() {
    let src = r#"global a: Number = 0;
fn s1() -> Number { workshop_setting_integer("c", "S1 value", 5, 0, 100, 0) }
rule "one" when s1() > 3 { a = s1(); }
"#;
    // The condition and the action are two places whatever the goal.
    for opts in [
        Options::default(),
        Options {
            optimize: false,
            ..Options::default()
        },
    ] {
        assert_eq!(codes(&ovr_with(src, opts)), ["E0507"]);
    }
}

/// Inlined twice into one rule: the optimiser reads it once into a
/// temporary (the output is what the game is given, and it holds one);
/// without the optimiser it is written twice, and refused.
#[test]
fn an_inlined_setting_is_judged_as_compiled() {
    let src = r#"global a: Number = 0;
global b: Number = 0;
fn s1() -> Number { workshop_setting_integer("c", "S1 value", 5, 0, 100, 0) }
rule "one" { a = s1(); b = s1(); }
"#;
    let c = ovr(src);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(settings_in(c.output.as_deref().unwrap()), 1);
    let plain = ovr_with(
        src,
        Options {
            optimize: false,
            ..Options::default()
        },
    );
    assert_eq!(codes(&plain), ["E0507"]);
}

/// The way to read a setting at several places: once, into a global.
#[test]
fn a_setting_read_once_into_a_global_is_taken() {
    let src = r#"global s1: Number = workshop_setting_integer("c", "S1 value", 5, 0, 100, 0);
global a: Number = 0;
global b: Number = 0;
rule "one" when s1 == 5 { a = s1; }
rule "two" { b = s1 + 1; }
#[subroutine] fn f() { a = s1 * 2; }
rule "three" { f(); }
"#;
    for opts in [
        Options::default(),
        Options {
            optimize: false,
            ..Options::default()
        },
        Options {
            goal: overrust_compiler::goal::Goal::Size,
            ..Options::default()
        },
    ] {
        let c = ovr_with(src, opts);
        assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
        assert_eq!(settings_in(c.output.as_deref().unwrap()), 1);
    }
}

/// A local holds it: every read of the local reads the variable.
#[test]
fn a_setting_held_in_a_local_is_written_once() {
    let src = r#"global a: Number = 0;
global b: Number = 0;
rule "one" {
    let x = workshop_setting_integer("c", "S1 value", 5, 0, 100, 0);
    a = x;
    wait(1);
    b = x + a;
}
"#;
    let c = ovr(src);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(settings_in(c.output.as_deref().unwrap()), 1);
}

/// A constant is computed at compile time, which a setting is not: it
/// cannot be one, so no constant writes a setting at each of its uses.
#[test]
fn a_setting_cannot_be_a_constant() {
    let src = r#"const S: Number = workshop_setting_integer("c", "S1 value", 5, 0, 100, 0);
global a: Number = 0;
rule "one" { a = S; }
rule "two" { a = S + 1; }
"#;
    assert_eq!(codes(&ovr(src)), ["E0312"]);
}

#[test]
fn names_alike_in_source_are_a_warning_at_the_second() {
    let src = r#"global a: Number = 0;
global b: Bool = false;
rule "one" { a = workshop_setting_integer("c", "Round Time", 5, 0, 100, 0); }
rule "two" { b = workshop_setting_toggle("d", "roundtime", true, 0); }
"#;
    let c = ovr(src);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0512"), 1);
    let d = c.diags.list.iter().find(|d| d.code == "W0512").unwrap();
    assert!(
        d.message.contains("\"Round Time\" and \"roundtime\""),
        "{}",
        d.message
    );
    assert!(src[d.span.lo as usize..d.span.hi as usize].starts_with("b = "));
    // `#[allow(W0512)]` on the rule silences it.
    let allowed = src.replace("rule \"two\"", "#[allow(W0512)]\nrule \"two\"");
    let c = ovr(&allowed);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0512"), 0, "{:?}", c.diags.list);
    // On the other rule it does not.
    let elsewhere = src.replace("rule \"one\"", "#[allow(W0512)]\nrule \"one\"");
    assert_eq!(warnings(&ovr(&elsewhere), "W0512"), 1);
}

/// A test's build is run, not pasted: a setting both the mode and a test
/// read is not a repeat there. The mode alone is checked as it compiles.
#[test]
fn a_test_build_is_not_judged() {
    let src = r#"global s1: Number = workshop_setting_integer("c", "S1 value", 5, 0, 100, 0);
#[test]
fn reads_it() {
    assert_eq(workshop_setting_integer("c", "S1 value", 5, 0, 100, 0), 5);
}
"#;
    assert!(codes(&ovr(src)).is_empty());
    let c = ovr_with(
        src,
        Options {
            test: Some(0),
            ..Options::default()
        },
    );
    assert!(!codes(&c).contains(&"E0507"), "{:?}", c.diags.list);
    // The build does write it more than once: the mode's and the test's.
    assert!(settings_in(c.output.as_deref().unwrap()) >= 2);
}

/// Builds only looked at, never given out (`explain`'s baselines, the
/// editor's unoptimised costs, `simulate --no-opt`), are not checked;
/// `compile --no-opt` is.
#[test]
fn an_unshipped_build_is_not_judged() {
    let src = r#"global a: Number = 0;
global b: Number = 0;
fn s1() -> Number { workshop_setting_integer("c", "S1 value", 5, 0, 100, 0) }
rule "one" { a = s1(); b = s1(); }
"#;
    let c = ovr_with(
        src,
        Options {
            optimize: false,
            unshipped: true,
            ..Options::default()
        },
    );
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(settings_in(c.output.as_deref().unwrap()), 2);
    // Workshop text likewise.
    let t = text(&rule(
        "r",
        GLOBAL,
        "",
        &format!("\t\tGlobal.a = {SETTING};\n\t\tGlobal.b = {SETTING};"),
    ));
    let mut d = Diagnostics::new();
    let prog = parse_workshop(&t, 0, &mut d);
    let c = compile_program(
        prog,
        Options {
            unshipped: true,
            ..Options::default()
        },
    );
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
}

/// A disabled rule of the source is written disabled: a repeat with it
/// is W0513, which `#[allow(W0513)]` on that rule silences.
#[test]
fn a_repeat_in_a_disabled_rule_of_source_is_a_warning() {
    let src = r#"global a: Number = 0;
global b: Number = 0;
rule "one" { a = workshop_setting_integer("c", "S1 value", 5, 0, 100, 0); }
#[disabled]
rule "two" { b = workshop_setting_integer("c", "S1 value", 5, 0, 100, 0); }
"#;
    let c = ovr(src);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0513"), 1, "{:?}", c.diags.list);
    let allowed = src.replace("#[disabled]", "#[disabled]\n#[allow(W0513)]");
    let c = ovr(&allowed);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0513"), 0, "{:?}", c.diags.list);
}

// --- OverPy ---

#[test]
fn overpy_a_setting_written_twice_is_refused() {
    let src = "globalvar a\nglobalvar b\n#!define S createWorkshopSetting(int[0:100], \"c\", \"S1\", 5, 0)\n\nrule \"one\":\n    a = S\n\nrule \"two\":\n    b = S\n";
    assert_eq!(codes(&opy(src)), ["E0507"]);
}

/// The 155 OverPy corpus files E0506 refused in review all define one
/// subroutine twice by name, once `@Disabled` (structure reported only):
/// a warning.
#[test]
fn overpy_a_subroutine_defined_again_disabled_is_a_warning() {
    let src = "globalvar a\nsubroutine f\n\ndef f():\n    a = 1\n\ndef f():\n    @Disabled\n    a = 2\n\nrule \"r\":\n    f()\n";
    let c = opy(src);
    assert!(codes(&c).is_empty(), "{:?}", c.diags.list);
    assert_eq!(warnings(&c, "W0513"), 1);
}

#[test]
fn overpy_a_subroutine_defined_twice_is_refused() {
    let src = "globalvar a\nsubroutine f\n\ndef f():\n    a = 1\n\ndef f():\n    a = 2\n\nrule \"r\":\n    f()\n";
    assert_eq!(codes(&opy(src)), ["E0506"]);
}
