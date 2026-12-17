//! Lowering tests: OverPy source to Workshop text (before optimisation).
//! Each expectation is what OverPy 9.7 writes for the same source
//! (observed with `bench/opy_eval.js`), up to element spelling.

use crate::overpy;
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::emit::{EmitOptions, emit};
use std::path::Path;

/// Compiles `files[0]` (others are includable), returning the Workshop
/// text in function-call form and the diagnostics.
pub(super) fn compile(files: &[(&str, &str)]) -> (String, Diagnostics) {
    let mut sm = SourceMap::new();
    let root = sm.add(files[0].0, files[0].1);
    let mut d = Diagnostics::new();
    let owned: Vec<(String, String)> = files
        .iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect();
    let mut load = move |p: &Path| {
        let p = p.to_string_lossy().replace('\\', "/");
        owned
            .iter()
            .find(|(n, _)| p.ends_with(n.as_str()))
            .map(|(_, t)| t.clone())
            .ok_or_else(|| "not found".to_string())
    };
    let prog = overpy::compile(&mut sm, root, Path::new(files[0].0), &mut load, &mut d);
    let text = emit(
        &prog,
        EmitOptions {
            infix: false,
            portable: true,
            lang: None,
        },
    );
    (text, d)
}

pub(super) fn ok(src: &str) -> String {
    let (t, d) = compile(&[("main.opy", src)]);
    assert!(!d.has_errors(), "{d:?}\n{t}");
    t
}

pub(super) fn rule(body: &str) -> String {
    ok(&format!(
        "globalvar x\nglobalvar y\nplayervar px\nsubroutine sub\nrule \"r\":\n    @Event eachPlayer\n{body}"
    ))
}

#[test]
fn increments_and_team_members() {
    let t = rule("    x++\n    eventPlayer.px--\n    y = Team.1\n");
    assert!(t.contains("Modify Global Variable(x, Add, 1)"), "{t}");
    assert!(
        t.contains("Modify Player Variable(Event Player, px, Subtract, 1)"),
        "{t}"
    );
    assert!(t.contains("Set Global Variable(y, Team 1)"), "{t}");
}

#[test]
fn rule_start_and_rule_condition() {
    let t = ok(
        "globalvar x\nrule \"r\":\n    @Condition x == 2\n    wait()\n    x = RULE_CONDITION\n    goto RULE_START\n",
    );
    assert!(
        t.contains("Set Global Variable(x, Compare(Global Variable(x), ==, 2))"),
        "{t}"
    );
    assert!(t.contains("Loop;"), "{t}");
    let t = ok(
        "globalvar x\nrule \"r\":\n    @Condition x\n    do:\n        wait()\n    while RULE_CONDITION\n",
    );
    assert!(t.contains("Loop If Condition Is True;"), "{t}");
}

#[test]
fn rule_condition_jumps_are_single_actions() {
    let t = ok(
        "globalvar x\nrule \"r\":\n    @Condition x\n    if not RULE_CONDITION:\n        return\n    if RULE_CONDITION:\n        return\n    if RULE_CONDITION:\n        goto RULE_START\n    if not ruleCondition:\n        loop()\n    wait()\n",
    );
    let i = |s: &str| t.find(s).unwrap_or_else(|| panic!("{s}\n{t}"));
    assert!(
        i("Abort If Condition Is False;") < i("Abort If Condition Is True;"),
        "{t}"
    );
    assert!(
        i("Abort If Condition Is True;") < i("Loop If Condition Is True;"),
        "{t}"
    );
    assert!(
        i("Loop If Condition Is True;") < i("Loop If Condition Is False;"),
        "{t}"
    );
    assert!(!t.contains("If(Global"), "{t}");
}

#[test]
fn rule_prefixes_apply_to_the_rules_after_them() {
    let t = ok(
        "globalvar x\nsubroutine foo\ndef foo():\n    x = 1\n#!rulePrefix \"pp\"\nrule \"a\":\n    foo()\n#!rulePrefix \"qq\"\ndef bar():\n    @Name \"named\"\n    x = 2\n",
    );
    assert!(t.contains("rule(\"Subroutine foo\")"), "{t}");
    assert!(t.contains("rule(\"[pp] a\")"), "{t}");
    assert!(t.contains("rule(\"[qq] named\")"), "{t}");
}

/// The rule names in `t`, in order (`disabled ` before a disabled one).
fn rule_names(t: &str) -> Vec<String> {
    t.lines()
        .filter_map(|l| {
            let (dis, rest) = match l.strip_prefix("disabled ") {
                Some(r) => ("disabled ", r),
                None => ("", l),
            };
            let name = rest.strip_prefix("rule(\"")?.strip_suffix("\")")?;
            Some(format!("{dis}{name}"))
        })
        .collect()
}

const BODY: &str = "    bigMessage(getAllPlayers(), \"x\")\n";

#[test]
fn rules_without_a_name_and_delimiters_take_no_prefix() {
    // Observed: OverPy writes `[prefix] name` only for a rule with a name
    // that is not a delimiter.
    let t = ok(&format!(
        "#!rulePrefix \"P\"\nrule \"a\":\n    @Delimiter\n{BODY}rule \"\":\n{BODY}rule \"b\":\n{BODY}"
    ));
    assert_eq!(rule_names(&t), ["a", "", "[P] b"]);
}

#[test]
fn a_rule_prefix_template_names_every_rule() {
    let src = format!(
        "rule \"a\":\n{BODY}#!rulePrefixTemplate f\"<{{$rule}}|{{$prefix}}>\" if $isDelimiter else f\"({{$rule}})\"\n#!rulePrefix \"P\"\nrule \"d\":\n    @Delimiter\n{BODY}def s():\n{BODY}rule \"x\":\n    s()\n"
    );
    let t = ok(&src);
    assert_eq!(rule_names(&t), ["(a)", "<d|P>", "(Subroutine s)", "(x)"]);
}

#[test]
fn rule_prefix_templates_see_the_rules_file_and_path() {
    let (t, d) = compile(&[
        (
            "/p/Main File.opy",
            &format!(
                "#!rulePrefixTemplate f\"<{{$file}}/{{$path}}/{{$pathUpper}}/{{$pathTitle}}>\"\nrule \"a\":\n{BODY}#!include \"sub dir/Inc-file.x.opy\"\n"
            ),
        ),
        ("/p/sub dir/Inc-file.x.opy", &format!("rule \"i\":\n{BODY}")),
    ]);
    assert!(!d.has_errors(), "{d:?}");
    assert_eq!(
        rule_names(&t),
        [
            "<Main File/Main File/MAIN FILE/Main File>",
            "<Inc-file.x/sub dir/Inc-file.x/SUB DIR/INC-FILE.X/Sub Dir/Inc-File.X>"
        ]
    );
    // With nothing after the directive: `[{$pathTitle}] name`.
    let (t, _) = compile(&[(
        "/p/main.opy",
        &format!("#!rulePrefixTemplate\n#!rulePrefix \"q\"\nrule \"a\":\n{BODY}"),
    )]);
    assert_eq!(rule_names(&t), ["[Main] a"]);
}

#[test]
fn a_rule_prefix_template_is_checked() {
    for (src, code) in [
        (
            "#!rulePrefixTemplate \"a\"\n#!rulePrefixTemplate \"b\"\n",
            "E0979",
        ),
        ("#!rulePrefixTemplate \"a\" + \"b\"\n", "E0980"),
        ("#!rulePrefixTemplate f\"{$nope}\"\n", "E0980"),
        ("#!rulePrefixTemplate $rule $rule\n", "E0980"),
    ] {
        let (_, d) = compile(&[(
            "main.opy",
            &format!("{src}rule \"a\":\n{BODY}rule \"b\":\n{BODY}"),
        )]);
        let codes: Vec<_> = d
            .list
            .iter()
            .filter(|x| x.severity == overrust_syntax::Severity::Error)
            .map(|x| x.code)
            .collect();
        // One report, not one per rule.
        assert_eq!(codes, [code], "{src}: {d:?}");
    }
    // `$name` outside a template is an unknown name, not a stray character.
    let (_, d) = compile(&[("main.opy", "globalvar x\nrule \"a\":\n    x = $rule\n")]);
    assert!(d.has_errors(), "{d:?}");
    assert!(
        !d.list
            .iter()
            .any(|x| x.message.contains("unexpected character")),
        "{d:?}"
    );
}

#[test]
fn new_page_starts_a_page_of_100_rules() {
    let rules = |n: usize| {
        (0..n)
            .map(|i| format!("rule \"r{i}\":\n{BODY}"))
            .collect::<String>()
    };
    // Observed: the padding is empty disabled rules, a whole page before
    // a first rule, none when the rule already starts a page.
    for (before, pad) in [(0, 100), (1, 99), (5, 95), (99, 1), (100, 0), (150, 50)] {
        let t = ok(&format!(
            "{}rule \"p\":\n    @NewPage\n{BODY}rule \"z\":\n{BODY}",
            rules(before)
        ));
        let names = rule_names(&t);
        assert_eq!(names.len(), before + pad + 2, "{before}");
        assert!(
            names[before..before + pad].iter().all(|n| n == "disabled "),
            "{before}"
        );
        assert_eq!(names[before + pad], "p", "{before}");
    }
    // Generated rules count; the padding is named by the template.
    let t = ok(&format!(
        "#!rulePrefixTemplate f\"<{{$rule}}>\"\nglobalvar g = 1\nrule \"a\":\n{BODY}rule \"p\":\n    @NewPage\n{BODY}"
    ));
    let names = rule_names(&t);
    assert_eq!(names[..2], ["Initialize global variables", "<a>"]);
    assert_eq!(names.len(), 101);
    assert!(names[2..100].iter().all(|n| n == "disabled <>"));
}

#[test]
fn debug_element_count_writes_the_counts() {
    let src = "#!debugElementCount\nglobalvar g\nrule \"a\":\n    @Condition g == 1\n    g = [1,2,3]\n    if g:\n        bigMessage(getAllPlayers(), \"x\")\n    else:\n        wait()\ndef s():\n    g = 2\nrule \"c*/\":\n    s()\n".to_string();
    let mut sm = SourceMap::new();
    let root = sm.add("main.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err("not found".to_string());
    let mut prog = overpy::compile(&mut sm, root, Path::new("main.opy"), &mut load, &mut d);
    assert!(!d.has_errors(), "{d:?}");
    prog.omit_trailing_end = true;
    let t = emit(&prog, EmitOptions::default());
    // The counts OverPy 9.7 writes for this program.
    for line in [
        "/* Element count: (total 29)",
        "   24: rule \"a\"",
        "    3: rule \"Subroutine s\"",
        "    2: rule \"c* /\"",
        "//24 elements",
        "Global.g == 1; // 3 elements",
        "Global.g = Array(1, 2, 3); // 8 elements",
        "If(Global.g); // 2 elements",
        "Custom String(\"x\")); // 7 elements",
        "Else; // 1 element",
        "Call Subroutine(s); // 1 element",
    ] {
        assert!(t.contains(line), "{line}\n{t}");
    }
    // The Workshop reads it back as the same program.
    let mut d = Diagnostics::new();
    let back = overrust_workshop::parse_workshop(&t, 0, &mut d);
    assert!(!d.has_errors(), "{d:?}");
    let mut plain = prog.clone();
    plain.element_comments = false;
    let mut back = back;
    back.omit_trailing_end = true;
    assert_eq!(
        emit(&back, EmitOptions::default()),
        emit(&plain, EmitOptions::default())
    );
    // Without the directive, no comments.
    assert!(!ok("rule \"a\":\n    wait()\n").contains("//"));
}

#[test]
fn conditional_goto_is_skip_if() {
    let t = ok(
        "globalvar x\nrule \"r\":\n    if x != 1:\n        goto lbl\n    x = 2\n    x = 3\n    lbl:\n    x = 4\n    if x:\n        goto loc + 1\n    x = 5\n",
    );
    assert!(
        t.contains("Skip If(Compare(Global Variable(x), !=, 1), 2)"),
        "{t}"
    );
    assert!(t.contains("Skip If(Global Variable(x), 1)"), "{t}");
    assert!(!t.contains("End;"), "{t}");
}

#[test]
fn overpy_light_colours_are_custom_colours() {
    // Observed: OverPy 9.7 writes these colours, which the game has no
    // name for, as custom colours.
    let t = rule(
        "    x = [Color.LIGHT_GRAY, Color.LIGHT_RED, Color.LIGHT_PURPLE, Color.LIGHT_VIOLET]\n",
    );
    for c in [
        "Custom Color(168, 168, 168, 255)",
        "Custom Color(255, 112, 122, 255)",
        "Custom Color(210, 127, 243, 255)",
        "Custom Color(203, 135, 255, 255)",
    ] {
        assert!(t.contains(c), "{c}\n{t}");
    }
}

#[test]
fn escapes_like_overpy() {
    let t = rule("    x = \"a\\zb\\fc\\bd\\te\"\n");
    assert!(
        t.contains("Custom String(\"a\u{ad}b\u{c}c\u{8}d\te\")"),
        "{t}"
    );
}

#[test]
fn random_string_fields_are_separate_draws() {
    // The same random expression twice is two draws, not one shared field.
    let t = rule(
        "    x = \"{}.{}.{}\".format(random.randint(0, 9), random.randint(0, 9), random.randint(0, 9))\n    y = \"{}{}\".format(x, x)\n",
    );
    assert!(t.contains("Custom String(\"{0}.{1}.{2}\""), "{t}");
    assert!(
        t.contains("Custom String(\"{0}{0}\", Global Variable(x)"),
        "{t}"
    );
}

#[test]
fn else_if_drops_its_condition_like_overpy() {
    let (t, d) = compile(&[(
        "main.opy",
        "globalvar x\nglobalvar y\nrule \"r\":\n    if x:\n        y = 1\n    else if y == 4:\n        y = 2\n",
    )]);
    assert!(!d.has_errors());
    assert!(d.list.iter().any(|x| x.code == "W0904"));
    assert!(t.contains("Else;"), "{t}");
    assert!(!t.contains("Else If"), "{t}");
}

#[test]
fn lenient_indentation_and_empty_blocks() {
    // A block is every line indented more than its header; an `if` with
    // nothing under it is empty (both observed).
    let t = ok(
        "globalvar x\nglobalvar y\nrule \"r\":\n        x = 1\n    y = 2\n    if x:\n    y = 3\n    if y:\n            x = 4\n        x = 5\n    x = 6\n",
    );
    let i = t.find("If(Global Variable(x))").expect(&t);
    let after = &t[i..];
    assert!(
        after.find("End;").unwrap() < after.find("Set Global Variable(y, 3)").unwrap(),
        "{t}"
    );
    let j = t.find("If(Global Variable(y))").expect(&t);
    let after = &t[j..];
    assert!(
        after.find("Set Global Variable(x, 5)").unwrap() < after.find("End;").unwrap(),
        "{t}"
    );
}

#[test]
fn includes_close_the_rule_before_them() {
    let (t, d) = compile(&[
        (
            "main.opy",
            "globalvar x\nrule \"a\":\n    x = 1\n\n#!include \"b.opy\"\n",
        ),
        ("b.opy", "enum E:\n    A = 3\n\nrule \"b\":\n    x = E.A\n"),
    ]);
    assert!(!d.has_errors(), "{d:?}");
    assert!(t.contains("Set Global Variable(x, 3)"), "{t}");
}

#[test]
fn defines_expand_in_fstrings_and_after_dots() {
    let t = ok(
        "#!define V 7\n#!define slot px[2]\n#!defineMember two 2\nglobalvar x\nplayervar px\nrule \"r\":\n    @Event eachPlayer\n    x = f\"v{V}\"\n    eventPlayer.slot = 1\n    x = two\n",
    );
    // (A literal argument is folded into the text: the same string.)
    assert!(t.contains("Custom String(\"v7\")"), "{t}");
    assert!(
        t.contains("Set Player Variable At Index(Event Player, px, 2, 1)"),
        "{t}"
    );
    assert!(t.contains("Set Global Variable(x, 2)"), "{t}");
}

#[test]
fn nested_index_assignment() {
    let t = rule("    eventPlayer.px[1][2] = 3\n");
    assert!(t.contains("Set Player Variable At Index(Event Player, px, 1, Append To Array(Append To Array(Array Slice("), "{t}");
}

#[test]
fn comprehension_with_index() {
    let t = rule("    x = [i for e, i in y]\n");
    assert!(
        t.contains("Mapped Array(Global Variable(y), Current Array Index)"),
        "{t}"
    );
}

#[test]
fn defaults_aliases_and_prelude() {
    let t = rule(
        "    startRule(sub)\n    async(sub(), AsyncBehavior.NOOP)\n    wait(1, Wait.ABORT_WHEN_FALSE)\n    eventPlayer.startHoT(eventPlayer, 3, 4)\n    x = getRealClosestPlayer(Vector.UP)\n    x = Math.INFINITY\n",
    );
    assert!(t.contains("Start Rule(sub, Restart Rule)"), "{t}");
    assert!(t.contains("Start Rule(sub, Do Nothing)"), "{t}");
    assert!(t.contains("Wait(1, Abort When False)"), "{t}");
    assert!(
        t.contains("Start Heal Over Time(Event Player, Event Player, 3, 4)"),
        "{t}"
    );
    assert!(
        t.contains("Sorted Array(Filtered Array(All Living Players(All Teams)"),
        "{t}"
    );
    assert!(t.contains("999999999999"), "{t}");
}

#[test]
fn localized_and_fullwidth_strings() {
    let t = rule("    x = l\"{0}: {1}\".format(\"Rounds won\", 3)\n    x = w\"a b{}\".format(7)\n");
    assert!(
        t.contains("String(\"{0}: {1}\", Custom String(\"Rounds won\""),
        "{t}"
    );
    assert!(t.contains("Custom String(\"ａ\u{2001}ｂ7\")"), "{t}");
}

#[test]
fn variable_initializers_rules_come_first() {
    let t = ok("globalvar a = 2\nplayervar p = 3\nrule \"x\":\n    a = 1\n");
    let g = t.find("Initialize global variables").expect(&t);
    let p = t.find("Initialize player variables").expect(&t);
    let x = t.find("rule(\"x\")").expect(&t);
    assert!(g < p && p < x, "{t}");
    assert!(t.contains("Set Global Variable(a, 2)"), "{t}");
    assert!(t.contains("Set Player Variable(Event Player, p, 3)"), "{t}");
}

#[test]
fn setup_tags_write_the_tag_character_from_a_setup_rule() {
    let t = ok("#!setupTags\nglobalvar x\nrule \"r\":\n    x = \"<fgA52A2AFF>hi</fg> 1 < 2\"\n");
    let setup = t.find("setup code").expect(&t);
    assert!(setup < t.find("rule(\"r\")").unwrap(), "{t}");
    assert!(t.contains("Destroy All Dummy Bots"), "{t}");
    // Each tag's `<` is the variable, in one reused field; `1 < 2` is text.
    assert!(
        t.contains(
            "Custom String(\"{0}fgA52A2AFF>hi{0}/fg> 1 < 2\", Global Variable(__holygrail__)"
        ),
        "{t}"
    );
}

#[test]
fn scripts_are_refused() {
    let (_, d) = compile(&[(
        "main.opy",
        "globalvar x\nrule \"r\":\n    x = __script__(\"a.js\")\n",
    )]);
    assert!(d.list.iter().any(|x| x.code == "E0970"));
}

#[test]
fn translated_strings_are_refused() {
    for body in ["x = _(\"hi\")", "x = t\"hi\""] {
        let (_, d) = compile(&[(
            "main.opy",
            &format!(
                "globalvar x
rule \"r\":
    {body}
"
            ),
        )]);
        assert!(
            d.list.iter().any(|x| x.code == "E0973"),
            "{body}: {:?}",
            d.list
        );
    }
}

/// OverPy source through `overrust migrate`: OverRust source.
fn migrate(src: &str) -> String {
    let mut sm = SourceMap::new();
    let root = sm.add("main.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err("not found".to_string());
    let prog = overpy::compile(&mut sm, root, Path::new("main.opy"), &mut load, &mut d);
    assert!(!d.has_errors(), "{d:?}");
    crate::decompile::decompile(&prog).source
}

const SWITCH: &str = "    switch x:
        case 1:
            y = 10
            break
        case 2:
            y = 20
        case 3:
            y = 30
            break
";

#[test]
fn switch_without_default_targets_the_end() {
    // As OverPy 9.7 writes it: a value with no case skips to the `End`
    // (slot 5), not past it.
    let t = rule(SWITCH);
    assert!(
        t.contains("Skip(Value In Array(Array(5, 0, 2, 3), Add(1, Index Of Array Value(Array(1, 2, 3), Global Variable(x)))))"),
        "{t}"
    );
}

#[test]
fn nested_switch_break_is_else_with_a_warning() {
    let src = "globalvar x
globalvar y
rule \"r\":
    switch x:
        case 5:
            if y:
                break
            y = 2
        case 6:
            y = 3
";
    let (t, d) = compile(&[("main.opy", src)]);
    assert!(
        t.contains(
            "If(Global Variable(y));
				Else;"
        ),
        "{t}"
    );
    assert!(d.list.iter().any(|x| x.code == "W0909"), "{d:?}");
}

#[test]
fn switch_migrates_to_match() {
    let src = format!(
        "globalvar x
globalvar y
rule \"r\":
{SWITCH}        case 4:
            break
        case 5:
        default:
            y = 0
"
    );
    let m = migrate(&src);
    assert!(m.contains("match x {"), "{m}");
    assert!(m.contains("1 => y = 10,"), "{m}");
    // Case 2 falls through into case 3.
    assert!(
        m.contains(
            "2 => {
            y = 20;
            y = 30;
        }"
        ),
        "{m}"
    );
    // An empty case with a default must not run the default; one without
    // a `break` falls into it.
    assert!(m.contains("4 => {}"), "{m}");
    assert!(m.contains("5 => y = 0,"), "{m}");
    assert!(m.contains("_ => y = 0,"), "{m}");
    assert!(!m.contains("skip("), "{m}");
}

#[test]
fn a_switch_in_a_case_migrates_to_a_match_in_an_arm() {
    let m = migrate(
        "globalvar a
globalvar b
globalvar c
rule \"r\":
    if a:
        switch b:
            case 1:
                c = 1
                break
            case 3:
                switch c:
                    case 1:
                        a = 1
                        break
                    case 2:
                        a = 2
                    default:
                        a = 3
    else:
        a = 4
",
    );
    assert!(!m.contains("skip("), "{m}");
    assert!(!m.contains("r#else"), "{m}");
    assert!(m.contains("match b {"), "{m}");
    assert!(m.contains("match c {"), "{m}");
    assert!(m.contains("1 => c = 1,"), "{m}");
    assert!(m.contains("_ => a = 3,"), "{m}");
}

#[test]
fn null_and_zero_initializers_set_nothing() {
    let t = ok(
        "globalvar a = null\nglobalvar b = 0\nglobalvar c = 1\nplayervar p = null\nrule \"x\":\n    c = 2\n",
    );
    assert!(!t.contains("Set Global Variable(a,"), "{t}");
    assert!(!t.contains("Set Global Variable(b,"), "{t}");
    assert!(t.contains("Set Global Variable(c, 1)"), "{t}");
    assert!(!t.contains("Initialize player variables"), "{t}");
}

/// The `settings { ... }` block of Workshop text.
fn settings_of(text: &str) -> &str {
    let lo = text.find("settings\n").expect("no settings block");
    let hi = text[lo..].find("\n}\n").expect("unclosed settings") + lo + 3;
    &text[lo..hi]
}

#[test]
fn settings_are_written_as_overpy_writes_them() {
    let src = include_str!("../../../tests/overpy/settings.opy");
    let want: String = include_str!("../../../tests/overpy/settings.expected.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| format!("{l}\n"))
        .collect();
    let (t, d) = compile(&[("main.opy", src)]);
    assert!(!d.has_errors(), "{d:?}");
    assert!(d.list.is_empty(), "{d:?}");
    assert_eq!(settings_of(&t), want);
}

#[test]
fn settings_can_be_a_file_next_to_the_program() {
    let (t, d) = compile(&[
        (
            "src/main.opy",
            "settings \"lobby/s.json\"\nrule \"x\":\n    wait()\n",
        ),
        (
            "src/lobby/s.json",
            "{\n    \"lobby\": {\"team2Slots\": 4},\n    \"gamemodes\": {\"skirmish\": {}}\n}\n",
        ),
    ]);
    assert!(!d.has_errors(), "{d:?}");
    assert!(
        settings_of(&t).contains("\t\tMax Team 2 Players: 4\n"),
        "{t}"
    );
}

#[test]
fn settings_values_must_be_known_when_compiling() {
    let (_, d) = compile(&[(
        "main.opy",
        "globalvar n\nsettings {\"lobby\": {\"team1Slots\": n}}\nrule \"x\":\n    wait()\n",
    )]);
    assert!(d.list.iter().any(|x| x.code == "E0974"), "{d:?}");
    let (_, d) = compile(&[(
        "main.opy",
        "settings {\"lobby\": {}}\nsettings {\"lobby\": {}}\nrule \"x\":\n    wait()\n",
    )]);
    assert!(d.list.iter().any(|x| x.code == "E0974"), "{d:?}");
    let (_, d) = compile(&[(
        "main.opy",
        "settings \"none.json\"\nrule \"x\":\n    wait()\n",
    )]);
    assert!(d.list.iter().any(|x| x.code == "E0974"), "{d:?}");
}

#[test]
fn unknown_settings_are_written_as_given_with_a_warning() {
    let (t, d) = compile(&[(
        "main.opy",
        "settings {\"lobby\": {\"futureSetting\": true}, \"gamemodes\": {\"skirmish\": {}}}\nrule \"x\":\n    wait()\n",
    )]);
    assert!(!d.has_errors(), "{d:?}");
    assert!(d.list.iter().any(|x| x.code == "W0912"), "{d:?}");
    // Observed: OverPy copies an unknown key and its value.
    assert!(settings_of(&t).contains("\t\tfutureSetting: true\n"), "{t}");
}

#[test]
fn extensions_need_a_settings_block() {
    let (t, d) = compile(&[(
        "main.opy",
        "#!extension playMoreEffects\nrule \"x\":\n    wait()\n",
    )]);
    assert!(d.list.iter().any(|x| x.code == "W0901"), "{d:?}");
    assert!(!t.contains("settings"), "{t}");
}

#[test]
fn a_value_before_not_is_dropped_as_overpy_drops_it() {
    // Observed: OverPy writes `a not b` as `Not(b)` and `a not b and c`
    // as `And(Not(b), c)`.
    let (t, d) = compile(&[(
        "main.opy",
        "globalvar a\nglobalvar b\nglobalvar c\nrule \"x\":\n    c = (a not b)\n    c = (a not b and c)\n    c = (a not in b)\n",
    )]);
    assert!(!d.has_errors(), "{d:?}");
    assert_eq!(
        d.list.iter().filter(|x| x.code == "W0913").count(),
        2,
        "{d:?}"
    );
    assert!(
        t.contains("Set Global Variable(c, Not(Global Variable(b)));"),
        "{t}"
    );
    assert!(
        t.contains("Set Global Variable(c, And(Not(Global Variable(b)), Global Variable(c)));"),
        "{t}"
    );
}

/// The `Health` line OverRust writes for Ana's `health%` set to `value`,
/// or the codes of the errors.
fn health(value: &str) -> Result<String, Vec<&'static str>> {
    let src = format!(
        "settings {{\"heroes\": {{\"allTeams\": {{\"ana\": {{\"health%\": {value}}}}}}}, \"gamemodes\": {{\"skirmish\": {{}}}}}}\nrule \"x\":\n    wait()\n"
    );
    let (t, d) = compile(&[("main.opy", &src)]);
    if d.has_errors() {
        return Err(d
            .list
            .iter()
            .filter(|x| x.severity == overrust_syntax::Severity::Error)
            .map(|x| x.code)
            .collect());
    }
    let line = t
        .lines()
        .find(|l| l.contains("Health:"))
        .expect("no Health line");
    Ok(line.trim().to_string())
}

#[test]
fn settings_numbers_print_as_overpy_prints_them() {
    // Each expectation is OverPy 9.7's output for the same value.
    for (value, want) in [
        ("1e21", "Health: 1e+21%"),
        ("1.5e22", "Health: 1.5e+22%"),
        ("0.0000001", "Health: 1e-7%"),
        ("1/3", "Health: 0.3333333333333333%"),
        ("1/0", "Health: 0%"),
        ("sqrt(-1)", "Health: 0%"),
        ("-0", "Health: 0%"),
        ("round(-2.5)", "Health: -2%"),
    ] {
        assert_eq!(health(value).as_deref(), Ok(want), "{value}");
    }
    // OverPy writes `NaN%`; OverRust refuses a value that is not a number.
    assert_eq!(health("5 % 0"), Err(vec!["E0974"]));
}

#[test]
fn settings_strings_keep_their_braces_only_in_f_strings() {
    let (_, d) = compile(&[(
        "main.opy",
        "settings {\"main\": {\"description\": \"a{}b\"}}\nrule \"x\":\n    wait()\n",
    )]);
    // OverPy refuses it too ("Too few arguments in .format()").
    assert!(d.list.iter().any(|x| x.code == "E0974"), "{d:?}");
    let (t, d) = compile(&[(
        "main.opy",
        "settings {\"main\": {\"description\": f\"a{1}b\"}, \"gamemodes\": {\"skirmish\": {}}}\nrule \"x\":\n    wait()\n",
    )]);
    assert!(!d.has_errors(), "{d:?}");
    assert!(t.contains("Description: \"a1b\""), "{t}");
}

#[test]
fn settings_text_written_as_given_cannot_break_the_block() {
    let (_, d) = compile(&[(
        "main.opy",
        "settings {\"lobby\": {\"futureKey\": \"a\n}\"}}\nrule \"x\":\n    wait()\n",
    )]);
    assert!(d.list.iter().any(|x| x.code == "E0974"), "{d:?}");
}

#[test]
fn every_bad_settings_value_is_reported_once() {
    let (_, d) = compile(&[(
        "main.opy",
        "globalvar n\nsettings {\"gamemodes\": {\"skirmish\": n, \"control\": {\"scoreToWin\": n}}, \"heroes\": {\"allTeams\": {\"general\": n}}}\nrule \"x\":\n    wait()\n",
    )]);
    let errors: Vec<_> = d.list.iter().filter(|x| x.code == "E0974").collect();
    assert_eq!(errors.len(), 3, "{d:?}");
}

#[test]
fn a_second_settings_block_is_refused_even_after_a_bad_first() {
    let (_, d) = compile(&[(
        "main.opy",
        "globalvar n\nsettings {\"lobby\": n}\nsettings {\"lobby\": {}}\nrule \"x\":\n    wait()\n",
    )]);
    assert!(
        d.list
            .iter()
            .any(|x| x.message.contains("one `settings` block")),
        "{d:?}"
    );
}

#[test]
fn exponential_defines_stop_with_an_error() {
    let mut src = String::new();
    for i in 1..=40 {
        src += &format!("#!define m{i} (m{} + m{})\n", i + 1, i + 1);
    }
    src += "#!define m41 1\nglobalvar x\nrule \"x\":\n    x = m1\n";
    let (_, d) = compile(&[("main.opy", &src)]);
    assert!(d.list.iter().any(|x| x.code == "E0910"), "{d:?}");
}

#[test]
fn enum_values_count_on_from_a_negative_member() {
    let src = "enum E:\n    A = -2\n    B\nsettings {\"heroes\": {\"allTeams\": {\"ana\": {\"health%\": E.B}}}, \"gamemodes\": {\"skirmish\": {}}}\nrule \"x\":\n    wait()\n";
    let (t, d) = compile(&[("main.opy", src)]);
    assert!(!d.has_errors(), "{d:?}");
    assert!(t.contains("Health: -1%"), "{t}");
}

#[test]
fn hud_texts_that_are_empty_are_written_as_overpy_writes_them() {
    // Observed: OverPy writes a `""` HUD text as null and leaves out a HUD
    // with no text; messages, in-world text and logs keep `""`.
    let (t, d) = compile(&[(
        "main.opy",
        "globalvar A\nrule \"a\":\n    \
         hudSubtext(getAllPlayers(), \"\", HudPosition.RIGHT, 0.13, Color.ORANGE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)\n    \
         hudHeader(getAllPlayers(), \"\")\n    \
         hudText(getAllPlayers(), null, \"\", \"\", HudPosition.RIGHT, 0.13, Color.ORANGE, Color.ORANGE, Color.ORANGE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)\n    \
         hudText(getAllPlayers(), null, null, null, HudPosition.RIGHT, 0.13, Color.ORANGE, Color.ORANGE, Color.ORANGE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)\n    \
         A = 1\n    \
         hudSubtext(getAllPlayers(), \" \", HudPosition.RIGHT, 0.13, Color.ORANGE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)\n    \
         hudText(getAllPlayers(), heroIcon(Hero.ANA), \"\", \"\", HudPosition.RIGHT, 0.13, Color.ORANGE, Color.ORANGE, Color.ORANGE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)\n    \
         smallMessage(getAllPlayers(), \"\")\n",
    )]);
    assert!(!d.has_errors(), "{d:?}");
    assert_eq!(
        d.list.iter().filter(|x| x.code == "W0914").count(),
        4,
        "{d:?}"
    );
    assert_eq!(t.matches("Create HUD Text(").count(), 2, "{t}");
    assert!(
        t.contains("Create HUD Text(All Players(All Teams), Null, Null, Custom String(\" \"), Right, 0.13, Null, Null, Color(Orange), Visible To and String, Default Visibility);"),
        "{t}"
    );
    assert!(
        t.contains("Create HUD Text(All Players(All Teams), Hero Icon String(Hero(Ana)), Null, Null, Right, 0.13, Color(Orange), Color(Orange), Color(Orange), Visible To and String, Default Visibility);"),
        "{t}"
    );
    assert!(
        t.contains("Small Message(All Players(All Teams), Custom String(\"\"));"),
        "{t}"
    );
}

#[test]
fn x_equals_x_op_y_is_one_modify_as_overpy_writes_it() {
    // Observed: OverPy writes a Modify for `x = x op y` with `x` first,
    // and keeps the Set when `x` is second or the index is random.
    let t = ok(
        "globalvar A\nglobalvar B\nplayervar P\nrule \"a\":\n    @Event eachPlayer\n    \
         A = A * 2\n    A = 2 * A\n    A = A - 3\n    A = A ** 2\n    A = min(A, 7)\n    A = max(8, A)\n    \
         A[2] = A[2] * 9\n    A[B] = A[B] + 1\n    \
         A[random.randint(0,3)] = A[random.randint(0,3)] + 1\n    \
         eventPlayer.P[2] = eventPlayer.P[2] * 0.5\n    hostPlayer.P = hostPlayer.P + 1\n    \
         A[2] = A[3] * 2\n    A = A.concat(1)\n",
    );
    for line in [
        "Modify Global Variable(A, Multiply, 2);",
        "Set Global Variable(A, Multiply(2, Global Variable(A)));",
        "Modify Global Variable(A, Subtract, 3);",
        "Modify Global Variable(A, Raise To Power, 2);",
        "Modify Global Variable(A, Min, 7);",
        "Set Global Variable(A, Max(8, Global Variable(A)));",
        "Modify Global Variable At Index(A, 2, Multiply, 9);",
        "Modify Global Variable At Index(A, Global Variable(B), Add, 1);",
        "Set Global Variable At Index(A, Random Integer(0, 3), Add(Value In Array(Global Variable(A), Random Integer(0, 3)), 1));",
        "Modify Player Variable At Index(Event Player, P, 2, Multiply, 0.5);",
        "Modify Player Variable(Host Player, P, Add, 1);",
        "Set Global Variable At Index(A, 2, Multiply(Value In Array(Global Variable(A), 3), 2));",
        "Modify Global Variable(A, Append To Array, 1);",
    ] {
        assert!(t.contains(line), "{line}\n{t}");
    }
}

#[test]
fn joined_strings_take_the_first_prefix() {
    // Observed: `f"a{y}" "b{z}"` formats both fields, `w"ab" "cd"` widens
    // all four letters, and a prefix on a later literal is refused.
    let t = rule("    x = f\"a{y}\" \"b{x}\"\n    x = w\"ab\" \"cd\"\n");
    assert!(
        t.contains("Custom String(\"a{0}b{1}\", Global Variable(y), Global Variable(x))"),
        "{t}"
    );
    assert!(
        t.contains("Custom String(\"\u{ff41}\u{ff42}\u{ff43}\u{ff44}\""),
        "{t}"
    );
    let (_, d) = compile(&[(
        "main.opy",
        "globalvar x\nrule \"r\":\n    x = \"a\" w\"b\"\n",
    )]);
    assert!(d.list.iter().any(|x| x.code == "E0975"), "{d:?}");
}

#[test]
fn case_sensitive_strings_use_overpy_look_alikes() {
    let t = rule("    x = c\"Score: {}\".format(y)\n    x = c\"lz AZ 09\"\n");
    assert!(
        t.contains("Custom String(\"S\u{188}\u{3bf}\u{1e5b}\u{1eb9}: {0}\", Global Variable(y))"),
        "{t}"
    );
    assert!(t.contains("Custom String(\"I\u{1e93} AZ 09\""), "{t}");
}

#[test]
fn string_entities_are_the_published_names() {
    let t = rule("    x = \"\\&black_square;\\&fullwidth_space;\\&zero_width_space;\"\n");
    assert!(
        t.contains("Custom String(\"\u{25a0}\u{3000}\u{ad}\""),
        "{t}"
    );
    let (_, d) = compile(&[(
        "main.opy",
        "globalvar x\nrule \"r\":\n    x = \"\\&no_such_name;\"\n",
    )]);
    assert!(d.has_errors(), "{d:?}");
}

#[test]
fn enum_lengths_arrays_and_built_in_extensions() {
    let t = ok(
        "enum Phase:\n    A = 1\n    B\n    C\nenum Team:\n    HUMANS = Team.2\nglobalvar x\nrule \"r\":\n    \
         x = len(Phase)\n    x = Phase.toArray()\n    x = Team.HUMANS\n    x = Team.1\n",
    );
    assert!(t.contains("Set Global Variable(x, 3)"), "{t}");
    assert!(t.contains("Set Global Variable(x, Array(1, 2, 3))"), "{t}");
    assert!(t.contains("Set Global Variable(x, Team 2)"), "{t}");
    assert!(t.contains("Set Global Variable(x, Team 1)"), "{t}");
}

#[test]
fn redeclarations_follow_overpy() {
    let errs = |src: &str| {
        let (_, d) = compile(&[("main.opy", src)]);
        d.list.iter().filter(|x| x.code == "E0976").count()
    };
    let body = "globalvar x\nrule \"r\":\n    x = L\n";
    assert_eq!(errs(&format!("#!define L 1\n#!define L 2\n{body}")), 1);
    assert_eq!(
        errs(&format!(
            "#!allowMacroRedeclaration\n#!define L 1\n#!define L 2\n{body}"
        )),
        0
    );
    assert_eq!(
        errs(&format!(
            "#!allowMacroRedeclaration\nmacro L = 1\nmacro L = 2\n{body}"
        )),
        1
    );
    assert_eq!(
        errs("enum E:\n    A\nenum E:\n    A\nrule \"r\":\n    wait()\n"),
        1
    );
    let t = ok(&format!(
        "#!allowMacroRedeclaration\n#!define L 1\n#!define L 2\n{body}"
    ));
    assert!(t.contains("Set Global Variable(x, 2)"), "{t}");
}

#[test]
fn split_dict_array_and_tabular_assign_columns() {
    let t = rule(
        "    splitDictArray({hero: x, length: y}, [{hero: Hero.ANA, length: 3}, {length: 8, hero: Hero.SOLDIER}, {hero: Hero.HAMMOND}])\n    \
         tabular([x, y], [1, 2, 3, 4])\n",
    );
    assert!(
        t.contains(
            "Set Global Variable(x, Array(Hero(Ana), Hero(Soldier: 76), Hero(Wrecking Ball)))"
        ),
        "{t}"
    );
    assert!(
        t.contains("Set Global Variable(y, Array(3, 8, Null))"),
        "{t}"
    );
    assert!(t.contains("Set Global Variable(x, Array(1, 3))"), "{t}");
    assert!(t.contains("Set Global Variable(y, Array(2, 4))"), "{t}");
}

#[test]
fn actually_left_huds_get_overpy_padding() {
    // Observed: `Left`, and 125 + 45 em spaces after the subtext.
    let t = rule(
        "    hudHeader(getAllPlayers(), \"H\", HudPosition.ACTUALLY_LEFT)\n    \
         hudSubtext(getAllPlayers(), x, location=HudPosition.ACTUALLY_LEFT, sortOrder=2)\n    \
         hudHeader(text=\"T\")\n",
    );
    let pad = format!(
        "Custom String(\"{}{{0}}\", Custom String(\"{}\"))",
        "\u{2003}".repeat(125),
        "\u{2003}".repeat(45)
    );
    assert!(
        t.contains(&format!("Custom String(\"H\"), Null, {pad}, Left")),
        "{t}"
    );
    assert!(
        t.contains(&format!(
            "Custom String(\"{{0}}{{1}}\", Global Variable(x), {pad}), Left, 2"
        )),
        "{t}"
    );
    assert!(
        t.contains(
            "Create HUD Text(All Players(All Teams), Custom String(\"T\"), Null, Null, Left"
        ),
        "{t}"
    );
}

#[test]
fn texture_ids_are_written_in_full_with_setup_tags() {
    let t = ok("#!setupTags\nglobalvar x\nrule \"r\":\n    x = \"<tx2DD21> <tx>\"\n");
    assert!(t.contains("txC0000000002DD21> <tx>"), "{t}");
}

/// The arguments the game refuses (sitting 2026-12-06), as in OverRust:
/// a hero statistic in Player Stat (E0495), a sound that is not an
/// explosion sound in a projectile (E0494), and a map the game refuses
/// (E0944).
#[test]
fn arguments_the_game_refuses() {
    let errors = |body: &str| -> Vec<&'static str> {
        let src = format!("globalvar x\nrule \"r\":\n    @Event eachPlayer\n{body}");
        let (_, d) = compile(&[("main.opy", &src)]);
        d.list
            .iter()
            .filter(|x| x.severity == overrust_syntax::Severity::Error)
            .map(|x| x.code)
            .collect()
    };
    let projectile = |sound: &str| {
        format!(
            "    createProjectile(Projectile.ORB, eventPlayer, null, null, Relativity.TO_WORLD, \
             ModifyHealth.DAMAGE, Team.ALL, 1, 1, 3, DynamicEffect.BAD_EXPLOSION{sound}, 0, 1, 1)\n"
        )
    };
    for (body, want) in [
        (
            "    x = eventPlayer.getStatistic(HeroStat.SHOTS_FIRED)\n",
            &["E0495"][..],
        ),
        (
            "    x = eventPlayer.getStatistic(HeroStat.HEALING_RECEIVED)\n",
            &["E0495"],
        ),
        (
            "    x = eventPlayer.getStatistic(HeroStat.SCOPED_SHOTS)\n",
            &["E0495"],
        ),
        ("    x = eventPlayer.getStatistic(Stat.ELIMINATIONS)\n", &[]),
        (
            "    x = eventPlayer.getHeroStatistic(Hero.ANA, HeroStat.SHOTS_FIRED)\n",
            &[],
        ),
        (&projectile(", DynamicEffect.BUFF_IMPACT_SOUND"), &["E0494"]),
        (&projectile(", DynamicEffect.RING_EXPLOSION_SOUND"), &[]),
        ("    x = Map.EICHENWALDE_HALLOWEEN\n", &["E0944"]),
        ("    x = Map.EICHENWALDE\n", &[]),
    ] {
        assert_eq!(errors(body), want, "{body}");
    }
}

/// `__removed_from_ow2__` is OverPy's placeholder for a removed map, mode
/// or hero (E0944, "removed from the game"); on any other enum it is an
/// unknown member, as OverPy itself says.
#[test]
fn removed_placeholder_only_where_overpy_writes_it() {
    let message = |body: &str| -> String {
        let src = format!("globalvar x\nrule \"r\":\n    @Event eachPlayer\n{body}");
        let (_, d) = compile(&[("main.opy", &src)]);
        let e: Vec<_> = d
            .list
            .iter()
            .filter(|x| x.code == "E0944")
            .map(|x| x.message.clone())
            .collect();
        assert_eq!(e.len(), 1, "{body}: {e:?}");
        e[0].clone()
    };
    for enm in ["Map", "Gamemode", "Hero"] {
        let m = message(&format!("    x = {enm}.__removed_from_ow2__\n"));
        assert!(m.contains("removed from the game"), "{enm}: {m}");
    }
    let m = message("    x = Button.__removed_from_ow2__\n");
    assert!(m.contains("unknown member"), "{m}");
}
