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

/// A whole variable of a group: the Set works its value out again for each
/// player in turn, the Modify adds to each player's own. For one player both do the same, so
/// the shorter Modify stays.
#[test]
fn a_groups_whole_variable_is_written_out_too() {
    let form = |head: &str, line: &str| {
        let t = ok(&format!("{head}{HEAD}{}", rule(&[line])));
        let writes = |verb: &str| t.contains(&format!("{verb} Player Variable("));
        assert_ne!(writes("Set"), writes("Modify"), "{line}\n{t}");
        if writes("Set") { 'S' } else { 'M' }
    };
    for who in [
        "getPlayers(Team.ALL)",
        "getPlayers(Team.1)",
        "getLivingPlayers(Team.2)",
        "[p for p in getPlayers(Team.ALL) if p.isAlive()]",
        "xs",
        "xs[0]",
    ] {
        for op in [
            "{} += 5",
            "{}++",
            "{} min= 5",
            "{}.append(5)",
            "{} = {} + 5",
        ] {
            let line = op.replace("{}", &format!("{who}.ps"));
            assert_eq!(form(OFF, &line), 'S', "{line}");
            assert_eq!(form("", &line), 'M', "{line}");
        }
    }
    for who in ["hostPlayer", "random.choice(getPlayers(Team.ALL))"] {
        let line = format!("{who}.ps += 5");
        assert_eq!(form(OFF, &line), 'M', "{line}");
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

const D: &str = "#!disableOptimizations";
const E: &str = "#!enableOptimizations";
const AP: &str = "xs[i].append(5)";

/// `lines` as the first rule, with the update `UP` as a second rule after
/// it; `mac` stands before them.
fn then_rule(mac: &str, lines: &[&str]) -> String {
    format!("{HEAD}{mac}{}{}", rule(lines), rule(&[UP]))
}

/// Every form here is OverPy's for the same program (seen from outside,
/// 2026-12-22: `scope.py`, `rv_`, `sw_`, `co_` and `dz_`).
#[test]
fn a_macro_of_one_call_keeps_its_directives() {
    for (body, want) in [
        (vec![D, AP], "SSM"),
        (vec![AP, D], "MSM"),
        (vec![D, AP, E], "SMM"),
        (vec![D, UP, E], "SMM"),
        (vec![D], "SM"),
    ] {
        let mac = format!("macro add():\n    {}\n", body.join("\n    "));
        let src = then_rule(&mac, &["add()", UP]);
        assert_eq!(forms_of(&src), want, "{src}");
        let two = format!("{mac}macro two():\n    add()\n");
        let src = then_rule(&two, &["two()", UP]);
        assert_eq!(forms_of(&src), want, "{src}");
    }
    // Turned on inside, the setting is on after the use.
    let mac = format!("macro add():\n    {AP}\n    {E}\n{D}\n");
    let src = then_rule(&mac, &["add()", UP]);
    assert_eq!(forms_of(&src), "SMS", "{src}");
    // One that stands for a value is still one (OverPy refuses it).
    let mac = format!("macro ix():\n    {D}\n    i\n");
    let src = then_rule(&mac, &["xs[ix()] += 5"]);
    assert_eq!(forms_of(&src), "MM", "{src}");
}

/// At the column of the header, the line is one of the enclosing block:
/// it holds for the branches after it and to that block's end.
#[test]
fn at_the_headers_column_it_is_the_enclosing_blocks() {
    let up = "    xs[i] = xs[i] + 5";
    let deep = "        xs[i] = xs[i] + 5";
    let inner = "    #!disableOptimizations";
    for (lines, want) in [
        (vec!["if x == 1:", up, D, "elif x == 3:", up, UP], "MSSM"),
        (vec!["if x == 1:", up, D, "else:", up, UP], "MSSM"),
        (
            vec!["if x == 1:", up, D, "elif x == 3:", up, "else:", up],
            "MSSM",
        ),
        (vec!["if x == 1:", D, up, UP], "SSM"),
        (vec!["if x == 1:", up, "else:", D, up, UP], "MSSM"),
        (vec!["while x == 1:", D, up, UP], "SSM"),
        (
            vec!["if x == 1:", "    if i == 1:", deep, D, "else:", up, UP],
            "MSSM",
        ),
        // Deeper than the header, it is the block's own.
        (
            vec!["if x == 1:", "  #!disableOptimizations", up, UP],
            "SMM",
        ),
        (vec!["while x == 1:", inner, up, UP], "SMM"),
        (vec!["for x in range(3):", inner, up, UP], "SMM"),
    ] {
        let src = then_rule("", &lines);
        assert_eq!(forms_of(&src), want, "{src}");
    }
}

/// A block of nothing but a directive keeps it.
#[test]
fn a_block_of_only_a_directive_keeps_it() {
    let inner = "    #!disableOptimizations";
    for (mac, lines, want) in [
        ("macro d():\n    #!disableOptimizations\n", vec![UP], "MM"),
        (
            "macro d():\n    #!disableOptimizations\n",
            vec![UP, "d()", UP],
            "MSM",
        ),
        (
            "subroutine s\ndef s():\n    #!disableOptimizations\n",
            vec![UP],
            "MM",
        ),
        ("rule \"e\":\n    #!disableOptimizations\n", vec![UP], "MM"),
        ("", vec!["if x == 1:", inner, UP], "MM"),
        ("", vec!["while x == 1:", inner, UP], "MM"),
        (
            "",
            vec!["if x == 1:", "    xs[i] += 5", "else:", inner, UP],
            "MMM",
        ),
    ] {
        let src = then_rule(mac, &lines);
        assert_eq!(forms_of(&src), want, "{src}");
    }
}

/// The body of a `do` is no block of its own for the setting.
#[test]
fn after_a_do_it_goes_on() {
    let inner = "    #!disableOptimizations";
    for cond in ["while x == 1", "while RULE_CONDITION"] {
        let src = then_rule("", &["do:", inner, "    xs[i] += 5", cond, UP]);
        assert_eq!(forms_of(&src), "SSM", "{src}");
    }
}

/// Each case starts with the setting before the switch; after the switch
/// the cases' directives hold, the last one read winning.
#[test]
fn the_cases_of_a_switch() {
    let switch = |cases: &[&[&str]]| {
        let mut lines = vec!["switch x:".to_string()];
        for (k, body) in cases.iter().enumerate() {
            lines.push(format!("    case {}:", k + 1));
            lines.extend(body.iter().map(|l| format!("        {l}")));
        }
        lines.push(UP.to_string());
        lines
    };
    let mac = format!("macro m():\n    {D}\n    {AP}\n");
    for (pre, cases, want) in [
        ("", vec![vec![UP, D, "break"], vec![UP, E, "break"]], "MMMM"),
        ("", vec![vec![UP, E, "break"], vec![UP, D, "break"]], "MMSM"),
        (
            "",
            vec![vec![D, UP, "break"], vec![UP, "break"], vec![UP]],
            "SMMSM",
        ),
        ("", vec![vec![D, UP, E, "break"], vec![UP]], "SMMM"),
        ("", vec![vec![D, UP], vec![UP, "break"]], "SMSM"),
        ("", vec![vec![UP, "break", D], vec![UP]], "MMSM"),
        ("", vec![vec![D], vec![UP, "break"]], "MSM"),
        ("", vec![vec![D, "break"], vec!["break"]], "SM"),
        (
            "",
            vec![
                vec![UP, "if x == 1:", "    #!disableOptimizations", "    x = 2"],
                vec![UP],
            ],
            "MMMM",
        ),
        (D, vec![vec![E, UP, "break"], vec![UP, "break"]], "MSMM"),
        ("", vec![vec!["m()", "break"], vec![UP]], "MMSM"),
        (
            "",
            vec![
                vec![
                    "switch i:",
                    "    case 1:",
                    "        #!disableOptimizations",
                    "        xs[i] += 5",
                    "        break",
                    UP,
                    "break",
                ],
                vec![UP],
            ],
            "SSMSM",
        ),
    ] {
        let bodies: Vec<&[&str]> = cases.iter().map(Vec::as_slice).collect();
        let lines = switch(&bodies);
        let mut lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        if !pre.is_empty() {
            lines.insert(0, pre);
        }
        let src = then_rule(&mac, &lines);
        assert_eq!(forms_of(&src), want, "{src}");
    }
}

/// A directive before a macro's first statement holds where the macro is
/// used directly in a rule or `def`. Used in a block it changes nothing
/// there, and holds only after a `do` or a `switch`.
#[test]
fn a_macros_directive_inside_a_block() {
    let up = "    xs[i] += 5";
    let use_m = "    m()";
    let m = |body: &str| format!("macro m():\n    {body}\n");
    let off_up = m(&format!("{D}\n    {UP}"));
    let off_call = m(&format!("{D}\n    {AP}"));
    let on_up = m(&format!("{E}\n    {UP}"));
    let own_if = m(&format!("if x == 1:\n        {D}\n        {UP}"));
    let before_if = m(&format!("{D}\n    if x == 1:\n        {UP}"));
    let through = format!("{off_up}macro two():\n    m()\n");
    let through_if = format!("{off_up}macro two():\n    if x == 1:\n        m()\n        {UP}\n");
    for (mac, lines, want) in [
        (&off_up, vec!["m()", UP], "SSM"),
        (&off_up, vec!["if x == 1:", use_m, up, UP], "MMMM"),
        (
            &off_up,
            vec!["if x == 1:", "    x = 2", "else:", use_m, up, UP],
            "MMMM",
        ),
        (&off_up, vec!["for x in range(3):", use_m, up, UP], "MMMM"),
        (&off_up, vec!["while x == 1:", use_m, up, UP], "MMMM"),
        (&off_call, vec!["if x == 1:", use_m, up, UP], "MMMM"),
        (&off_up, vec!["do:", use_m, up, "while x == 1", UP], "MMSM"),
        (
            &off_call,
            vec!["do:", use_m, up, "while x == 1", UP],
            "MMSM",
        ),
        (&m(D), vec!["if x == 1:", use_m, up, UP], "MMM"),
        (&on_up, vec![D, "if x == 1:", use_m, up, UP], "SSSM"),
        (&on_up, vec![D, "m()", UP], "MMM"),
        (&through, vec!["if x == 1:", "    two()", up, UP], "MMMM"),
        (&through_if, vec!["two()", UP], "MMMM"),
        // One in a block of the macro is that block's, wherever it is used.
        (&own_if, vec!["m()", UP], "SMM"),
        (&own_if, vec!["if x == 1:", use_m, up, UP], "SMMM"),
        (&before_if, vec!["m()", UP], "SSM"),
        (&before_if, vec!["if x == 1:", use_m, up, UP], "MMMM"),
    ] {
        let src = then_rule(mac, &lines);
        assert_eq!(forms_of(&src), want, "{src}");
    }
}

/// A directive after a macro's first statement holds to the end of the block
/// that uses the macro, whichever block it is.
#[test]
fn a_directive_after_a_macros_first_statement() {
    let up = "    xs[i] += 5";
    let use_m = "    m()";
    let m = |lines: &[&str]| {
        let body: String = lines.iter().map(|l| format!("    {l}\n")).collect();
        format!("macro m():\n{body}")
    };
    let (own, own_off) = ("    xs[i] += 5", "    #!disableOptimizations");
    let mid = m(&[UP, D, UP]);
    let last = m(&[UP, UP, D]);
    let pass = m(&["pass", D, UP]);
    let twice = m(&[D, "x = 2", D, UP]);
    let on_again = m(&[UP, D, E, UP]);
    let calls = m(&[AP, D, AP]);
    let at_else = m(&["if x == 1:", own, D, "else:", own, UP]);
    let at_body = m(&["if x == 1:", D, own, UP]);
    let switch = m(&[
        "switch x:",
        "    case 1:",
        "        #!disableOptimizations",
        "        break",
        UP,
    ]);
    let own_block = m(&["if x == 1:", own_off, own, UP]);
    let through = format!("{mid}macro two():\n    m()\n    {UP}\n");
    let leads = format!("{}macro two():\n    {UP}\n    m()\n    {UP}\n", m(&[D, UP]));
    let in_if = || vec!["if x == 1:", use_m, up, UP];
    let two_in_if = vec!["if x == 1:", "    two()", up, UP];
    for (mac, lines, want) in [
        (&mid, vec!["m()", UP], "MSSM"),
        (&mid, in_if(), "MSSMM"),
        (
            &mid,
            vec!["for x in range(3):", "    x = 3", use_m, up, UP],
            "MSSMM",
        ),
        (&mid, vec!["do:", use_m, up, "while x == 1", UP], "MSSSM"),
        (
            &mid,
            vec![
                "switch x:",
                "    case 1:",
                "        m()",
                "        xs[i] += 5",
                "    case 2:",
                "        xs[i] += 5",
                UP,
            ],
            "MSSMSM",
        ),
        (&last, in_if(), "MMSMM"),
        (&pass, in_if(), "SSMM"),
        (&twice, in_if(), "SSMM"),
        (&on_again, in_if(), "MMMMM"),
        (&calls, in_if(), "MSSMM"),
        (&at_else, vec!["m()", UP], "MSSSM"),
        (
            &at_else,
            vec!["for x in range(3):", use_m, up, UP],
            "MSSSMM",
        ),
        (&at_body, in_if(), "SSSMM"),
        (&switch, in_if(), "SSMM"),
        (&own_block, in_if(), "SMMMM"),
        (&through, two_in_if.clone(), "MSSSMM"),
        (&leads, two_in_if, "MMMMMM"),
    ] {
        let src = then_rule(mac, &lines);
        assert_eq!(forms_of(&src), want, "{src}");
    }
}

/// A switch that does nothing still passes its directives on.
#[test]
fn a_directive_in_an_empty_switch_in_a_switch() {
    let lines = [
        "switch x:",
        "    case 1:",
        "        switch i:",
        "            case 1:",
        "                #!disableOptimizations",
        UP,
    ];
    assert_eq!(forms_of(&then_rule("", &lines)), "SM");
}

/// Reading many directives takes time in proportion to their number.
#[test]
fn many_directives_are_read_once_each() {
    let lines = vec![D; 40_000];
    let start = std::time::Instant::now();
    assert_eq!(forms_of(&then_rule("", &lines)), "M");
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
