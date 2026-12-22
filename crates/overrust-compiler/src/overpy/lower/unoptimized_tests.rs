//! `#!disableOptimizations` at an array index: OverPy writes an update as
//! a Set of the value written out, elsewhere as one Modify, and at index -1
//! the two differ (a read there gives 0, a Modify reads element 0). Each
//! expectation is what OverPy 9.7 writes (observed as a black box, by the
//! forms counted in its output).

use super::tests::{compile, ok};

const OFF: &str = "#!disableOptimizations\n";
const ON: &str = "#!enableOptimizations\n";
const HEAD: &str = "globalvar xs = [10, 20, 30]\nglobalvar i\nglobalvar x\nplayervar ps\n";
const UP: &str = "xs[i] += 5";

fn rule(lines: &[&str]) -> String {
    let body: String = lines.iter().map(|l| format!("    {l}\n")).collect();
    format!("rule \"r\":\n{body}")
}

/// Each write at an index of `text`, in order: `S` a Set, `M` a Modify.
fn forms(text: &str) -> String {
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let at = |verb: &str| {
                ["Global", "Player"]
                    .iter()
                    .any(|v| l.starts_with(&format!("{verb} {v} Variable At Index(")))
            };
            match (at("Set"), at("Modify")) {
                (true, _) => Some('S'),
                (_, true) => Some('M'),
                _ => None,
            }
        })
        .collect()
}

fn forms_of(src: &str) -> String {
    forms(&ok(src))
}

/// The one write at an index that `line` compiles to.
fn unoptimized(line: &str) -> String {
    let t = ok(&format!("{OFF}{HEAD}{}", rule(&[line])));
    let found = t
        .lines()
        .find(|l| l.contains("Variable At Index("))
        .unwrap_or_else(|| panic!("no write at an index:\n{t}"));
    found.trim().to_string()
}

#[test]
fn an_update_at_an_index_is_written_out() {
    let read = "Value In Array(Global Variable(xs), Global Variable(i))";
    for (line, value) in [
        ("xs[i] = xs[i] + 5", format!("Add({read}, 5)")),
        ("xs[i] += 5", format!("Add({read}, 5)")),
        ("xs[i]++", format!("Add({read}, 1)")),
        ("xs[i] -= 5", format!("Subtract({read}, 5)")),
        ("xs[i] *= 5", format!("Multiply({read}, 5)")),
        ("xs[i] /= 5", format!("Divide({read}, 5)")),
        ("xs[i] %= 5", format!("Modulo({read}, 5)")),
        ("xs[i] **= 5", format!("Raise To Power({read}, 5)")),
        ("xs[i] min= 5", format!("Min({read}, 5)")),
        ("xs[i] max= 5", format!("Max({read}, 5)")),
        ("xs[i].append(5)", format!("Append To Array({read}, 5)")),
        (
            "xs[i] = xs[i].concat(5)",
            format!("Append To Array({read}, 5)"),
        ),
        ("xs[i].remove(5)", format!("Remove From Array({read}, 5)")),
    ] {
        assert_eq!(
            unoptimized(line),
            format!("Set Global Variable At Index(xs, Global Variable(i), {value});"),
            "{line}"
        );
        assert_eq!(forms_of(&format!("{HEAD}{}", rule(&[line]))), "M", "{line}");
    }
}

#[test]
fn a_player_variables_element_is_written_out_too() {
    for line in [
        "hostPlayer.ps[i] += 5",
        "hostPlayer.ps[i] = hostPlayer.ps[i] + 5",
        "hostPlayer.ps[i].append(5)",
        "getPlayers(Team.ALL).ps[i] += 5",
    ] {
        assert_eq!(
            forms_of(&format!("{OFF}{HEAD}{}", rule(&[line]))),
            "S",
            "{line}"
        );
        assert_eq!(forms_of(&format!("{HEAD}{}", rule(&[line]))), "M", "{line}");
    }
}

/// A Set would pick the element (or the player) twice.
#[test]
fn a_random_element_stays_one_modify() {
    for line in [
        "xs[random.randint(0, 2)] += 5",
        "xs[i + random.randint(0, 1)] += 5",
        "xs[random.randint(0, 2)].append(5)",
        "random.choice(getPlayers(Team.ALL)).ps[0] += 5",
    ] {
        assert_eq!(
            forms_of(&format!("{OFF}{HEAD}{}", rule(&[line]))),
            "M",
            "{line}"
        );
    }
    // A random value is picked once either way.
    assert!(unoptimized("xs[i] += random.randint(1, 5)").starts_with("Set "));
}

/// What does the same either way keeps its form, and its elements.
#[test]
fn other_writes_are_unchanged() {
    for line in [
        "x += 5",
        "x = x + 5",
        "x.append(5)",
        "del xs[i][0]",
        "del xs[0]",
        "hostPlayer.ps += 5",
        "xs[i] = 5",
        "xs[i][0] += 5",
    ] {
        let r = rule(&[line]);
        assert_eq!(
            ok(&format!("{OFF}{HEAD}{r}")),
            ok(&format!("{HEAD}{r}")),
            "{line}"
        );
    }
}

#[test]
fn the_directive_holds_from_its_place_in_the_file() {
    let up = rule(&[UP]);
    for (src, want) in [
        (format!("{OFF}{HEAD}{up}"), "S"),
        (format!("{HEAD}{OFF}{up}"), "S"),
        (format!("{HEAD}{up}{OFF}"), "M"),
        (format!("{HEAD}{up}{OFF}{up}"), "MS"),
        (format!("{OFF}{HEAD}{up}{ON}{up}"), "SM"),
        (format!("{ON}{HEAD}{up}"), "M"),
        (format!("{OFF}{OFF}{ON}{HEAD}{up}"), "M"),
        (format!("{OFF}#!optimizeForSize\n{HEAD}{up}"), "S"),
        (format!("{OFF}{HEAD}#!optimizeStrict\n{up}"), "S"),
        (
            format!("{OFF}{HEAD}subroutine s\ndef s():\n    {UP}\n"),
            "S",
        ),
    ] {
        assert_eq!(forms_of(&src), want, "{src}");
    }
}

#[test]
fn inside_a_block_it_holds_to_the_blocks_end() {
    let up = rule(&[UP]);
    let of = |lines: &[&str]| format!("{HEAD}{}", rule(lines));
    let inner = "    xs[i] += 5";
    for (src, want) in [
        (of(&[OFF.trim(), UP]) + &up, "SM"),
        (of(&[UP, OFF.trim(), UP]), "MS"),
        (of(&[UP, OFF.trim()]) + &up, "MM"),
        (
            of(&["if x == 1:", "    #!disableOptimizations", inner, UP]),
            "SM",
        ),
        (
            of(&["if x == 1:", inner, "    #!disableOptimizations", UP]),
            "MM",
        ),
        (of(&["if x == 1:", inner, OFF.trim(), UP]), "MS"),
        (
            of(&[
                "if x == 1:",
                "    #!disableOptimizations",
                inner,
                "elif x == 3:",
                inner,
            ]),
            "SM",
        ),
        // The setting before the block is back after it.
        (
            format!("{OFF}{HEAD}{}{up}", rule(&[UP, ON.trim(), UP])),
            "SMS",
        ),
    ] {
        assert_eq!(forms_of(&src), want, "{src}");
    }
}

/// A macro's lines are read where it is used.
#[test]
fn a_macro_takes_the_setting_where_it_is_used() {
    let mac = format!("macro up():\n    {UP}\n");
    let def = format!("#!define up() {UP}\n");
    let used = rule(&["up()"]);
    for m in [&mac, &def] {
        for (src, want) in [
            (format!("{HEAD}{OFF}{m}{ON}{used}"), "M"),
            (format!("{HEAD}{m}{OFF}{used}"), "S"),
        ] {
            assert_eq!(forms_of(&src), want, "{src}");
        }
    }
    let both = rule(&["up()", UP]);
    for (body, want) in [
        (format!("    {UP}\n    {OFF}"), "MS"),
        (format!("    {OFF}    {UP}\n"), "SS"),
        (format!("    {OFF}    x = 1\n    {UP}\n"), "SS"),
    ] {
        let src = format!("{HEAD}macro up():\n{body}{both}");
        assert_eq!(forms_of(&src), want, "{src}");
    }
    let element = format!("{OFF}{HEAD}macro el = xs[i]\n{}", rule(&["el += 5"]));
    assert_eq!(forms_of(&element), "S");
}

#[test]
fn it_goes_on_through_included_files() {
    let up = rule(&[UP]);
    for (main, inc, want) in [
        (
            format!("{OFF}{HEAD}#!include \"inc.opy\"\n"),
            up.clone(),
            "S",
        ),
        (
            format!("{HEAD}#!include \"inc.opy\"\n{up}"),
            format!("{OFF}{up}"),
            "SS",
        ),
        (
            format!("{OFF}{HEAD}#!include \"inc.opy\"\n{up}"),
            format!("{ON}{up}"),
            "MM",
        ),
    ] {
        let (t, d) = compile(&[("main.opy", &main), ("inc.opy", &inc)]);
        assert!(!d.has_errors(), "{d:?}");
        assert_eq!(forms(&t), want, "{main}--\n{inc}");
    }
}

/// The directive is no statement of the program: where one is counted or
/// looked for, the program reads as without it.
#[test]
fn a_directive_among_statements_changes_nothing_else() {
    let d = "#!disableOptimizations";
    let inner = "    #!disableOptimizations";
    for lines in [
        vec![d, "@Event eachPlayer", "@Condition x == 1", "x = 2"],
        vec!["@Event eachPlayer", d, "@Condition x == 1", "x = 2"],
        vec![d, "do:", "    x = 1", "    wait(1)", "while x == 1"],
        vec!["if RULE_CONDITION:", inner, "    return"],
        vec![
            "if x == 1:",
            inner,
            "    goto end",
            "x = 3",
            "end:",
            "x = 4",
        ],
        vec!["if x == 1:", "    x = 2", d, "elif x == 3:", "    x = 4"],
        vec![
            "switch x:",
            "    case 1:",
            "        x = 2",
            "        break",
            "        #!disableOptimizations",
            "    default:",
            "        x = 5",
        ],
        vec!["x = [", inner, "    1, 2]"],
        vec!["x = v()"],
    ] {
        let program =
            |lines: &[&str], at: &str| format!("{HEAD}macro v():\n{at}    i + 1\n{}", rule(lines));
        let without: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| !l.contains("#!"))
            .collect();
        let with = program(&lines, "    #!disableOptimizations\n");
        let (a, da) = compile(&[("main.opy", &with)]);
        let (b, db) = compile(&[("main.opy", &program(&without, ""))]);
        let codes = |d: &overrust_syntax::Diagnostics| -> Vec<&str> {
            d.list.iter().map(|x| x.code).collect()
        };
        assert_eq!(a, b, "{with}");
        assert_eq!(codes(&da), codes(&db), "{with}");
        assert!(!da.has_errors(), "{da:?}\n{with}");
    }
}
