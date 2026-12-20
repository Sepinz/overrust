//! D2 (2026-12-20): what the compiler writes reads back. The game writes
//! team constants bare (`Team 1`), and folding can leave one as the left
//! operand of a comparison where a Bool is expected: `If(Team 1 == Team 1)`.
//! The reader took the place's type (Bool) for the operand's and refused
//! the team: `simulate` failed with E0700 "unknown value `Team 1`".

use overrust_catalog::locale::{Lang, NUMBER_KEY};
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::emit::emit_checked;
use overrust_workshop::{EmitOptions, Reader, parse_workshop, parse_workshop_in};

const TEAMS: [&str; 3] = ["Team 1", "Team 2", "All Teams"];

fn rule(actions: &str, conditions: &str) -> String {
    format!(
        "variables\n{{\n\tglobal:\n\t\t0: x\n}}\n\nrule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\
         \tconditions\n\t{{\n{conditions}\t}}\n\n\tactions\n\t{{\n{actions}\t}}\n}}\n"
    )
}

fn errors(text: &str) -> Vec<String> {
    let mut d = Diagnostics::new();
    let _ = parse_workshop(text, 0, &mut d);
    d.list
        .iter()
        .filter(|x| x.code.starts_with('E'))
        .map(|x| format!("{}: {}", x.code, x.message))
        .collect()
}

/// Every place that expects a value of one type, with a bare team as the
/// left operand of a comparison (or the condition of a ternary) there.
fn places(a: &str, b: &str) -> Vec<String> {
    let c = format!("{a} == {b}");
    let n = format!("{a} != {b}");
    vec![
        rule(&format!("\t\tIf({c});\n\t\tEnd;\n"), ""),
        rule(
            &format!("\t\tIf(False);\n\t\tElse If({n});\n\t\tEnd;\n"),
            "",
        ),
        rule(
            &format!("\t\tWhile({c});\n\t\t\tWait(1, Ignore Condition);\n\t\tEnd;\n"),
            "",
        ),
        rule(
            &format!("\t\tSkip If({c}, 1);\n\t\tWait(1, Ignore Condition);\n"),
            "",
        ),
        rule(&format!("\t\tLoop If({n});\n"), ""),
        rule(&format!("\t\tAbort If({c});\n"), ""),
        rule(&format!("\t\tWait Until({c}, 1);\n"), ""),
        rule(&format!("\t\tGlobal.x = {c};\n"), ""),
        rule(&format!("\t\tGlobal.x = {c} ? 1 : 2;\n"), ""),
        rule(&format!("\t\tGlobal.x = Not({c});\n"), ""),
        rule(&format!("\t\tGlobal.x = {c} && {n};\n"), ""),
        rule("\t\tGlobal.x = 1;\n", &format!("\t\t{c} == True;\n")),
        rule("\t\tGlobal.x = 1;\n", &format!("\t\t({c}) == True;\n")),
    ]
}

#[test]
fn a_bare_team_reads_as_the_left_operand_in_every_typed_place() {
    for a in TEAMS {
        for b in TEAMS {
            for text in places(a, b) {
                let e = errors(&text);
                assert!(e.is_empty(), "{e:?}\n{text}");
            }
        }
    }
}

#[test]
fn a_typed_place_still_picks_the_kind_of_a_bare_name() {
    // The type still decides where two kinds share a name; only when no
    // constant of that type has it is another kind read.
    let text = rule("\t\tGlobal.x = Hero Icon String(Ana);\n", "");
    assert!(errors(&text).is_empty(), "{:?}", errors(&text));
    let text = rule("\t\tGlobal.x = Nonsense Name == 1;\n", "");
    assert!(
        errors(&text).iter().any(|e| e.contains("unknown value")),
        "{:?}",
        errors(&text)
    );
}

/// The probes of `phase3-m4-spec/logs/e0700`: a team compared with itself
/// after inlining folds the parameter away, and written directly.
const PROBES: [&str; 3] = [
    "global cnt: Number;\nfn f(t: Team) { if t == Team::Team1 { cnt += 1; } }\nrule \"r\" { f(Team::Team1); }\n",
    "global cnt: Number;\nrule \"r\" { if Team::Team1 == Team::Team1 { cnt += 1; } }\n",
    "global cnt: Number;\nrule \"r\" { if Team::Team2 != Team::AllTeams { cnt += 1; } }\n",
];

#[test]
fn what_the_compiler_writes_reads_back_in_english_and_another_language() {
    let marked = Lang::from_table(
        "xx-MARK",
        &Lang::english()
            .to_table()
            .lines()
            .map(|l| match l.split_once('\t') {
                Some((k, v))
                    if !v.is_empty() && !k.starts_with("c:Operator:") && k != NUMBER_KEY =>
                {
                    format!("{k}\t«{v}»\n")
                }
                _ => format!("{l}\n"),
            })
            .collect::<String>(),
    )
    .expect("table");
    let marked: &'static Lang = Box::leak(Box::new(marked));
    let reader = Reader::new(marked.clone());
    for src in PROBES {
        let out = compile_str("p.ovr", src, Options::default())
            .0
            .output
            .expect("compiles");
        assert!(out.contains("Team "), "{out}");
        let e = errors(&out);
        assert!(e.is_empty(), "{e:?}\n{out}");
        let mut d = Diagnostics::new();
        let prog = parse_workshop(&out, 0, &mut d);
        let opts = EmitOptions {
            lang: Some(marked),
            infix: true,
            ..EmitOptions::default()
        };
        let text = emit_checked(&prog, opts).0;
        let mut d = Diagnostics::new();
        let _ = parse_workshop_in(&text, 0, &[&reader], &mut d);
        assert!(!d.has_errors(), "{:?}\n{text}", d.list);
    }
}

/// The diagnostics of reading `text`, and the program.
fn read(text: &str) -> (overrust_workshop::Program, Vec<String>) {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    let codes = d.list.iter().map(|x| x.code.to_string()).collect();
    (p, codes)
}

/// The Workshop names of the values holding the constants of the first
/// action's comparison (`If(a == b)`), left then right.
fn kinds_compared(p: &overrust_workshop::Program) -> Vec<&'static str> {
    use overrust_workshop::ir::{Expr, Stmt};
    let cat = overrust_catalog::catalog();
    let Stmt::If { cond, .. } = &p.rules[0].actions[0] else {
        panic!("an If");
    };
    let Expr::Value(_, cmp) = p.expr(*cond) else {
        panic!("a comparison");
    };
    [cmp[0], cmp[2]]
        .iter()
        .map(|&e| match p.expr(e) {
            Expr::Value(v, _) => cat.value(*v).wname,
            _ => "?",
        })
        .collect()
}

#[test]
fn a_name_of_two_kinds_takes_the_kind_it_is_compared_with() {
    // `Practice Range` and `Junkenstein's Revenge` are maps and game modes.
    for (a, b, want) in [
        (
            "Practice Range",
            "Current Game Mode",
            ["Game Mode", "Current Game Mode"],
        ),
        (
            "Current Game Mode",
            "Practice Range",
            ["Current Game Mode", "Game Mode"],
        ),
        (
            "Junkenstein's Revenge",
            "Current Map",
            ["Map", "Current Map"],
        ),
        ("Practice Range", "Map(Hanamura)", ["Map", "Map"]),
    ] {
        let (p, codes) = read(&rule(&format!("\t\tIf({a} == {b});\n\t\tEnd;\n"), ""));
        assert!(
            !codes.iter().any(|c| c.starts_with('E')),
            "{a} == {b}: {codes:?}"
        );
        assert!(codes.iter().any(|c| c == "W0707"), "{a} == {b}: {codes:?}");
        assert_eq!(kinds_compared(&p), want, "{a} == {b}");
    }
}

#[test]
fn a_team_name_compared_with_a_color_is_a_color() {
    for (a, b) in [("Team 1", "Color(Red)"), ("Color(Red)", "Team 2")] {
        let (p, codes) = read(&rule(&format!("\t\tIf({a} == {b});\n\t\tEnd;\n"), ""));
        assert!(!codes.iter().any(|c| c.starts_with('E')), "{codes:?}");
        // Read as the colour, with the warning that says so.
        assert!(codes.iter().any(|c| c == "W0707"), "{a} == {b}: {codes:?}");
        assert_eq!(kinds_compared(&p), ["Color", "Color"], "{a} == {b}");
    }
    // Compared with a team, or with what has no kind, a team.
    for b in ["Team Of(Event Player)", "Global.x", "Team 2"] {
        let (p, codes) = read(&rule(&format!("\t\tIf(Team 1 == {b});\n\t\tEnd;\n"), ""));
        assert!(codes.is_empty(), "{b}: {codes:?}");
        assert_eq!(kinds_compared(&p)[0], "Team", "{b}");
    }
}

#[test]
fn a_name_of_two_kinds_nothing_decides_is_refused_where_a_bool_is_expected() {
    for text in [
        rule("\t\tIf(Practice Range == Global.x);\n\t\tEnd;\n", ""),
        rule(
            "\t\tIf(Practice Range == Junkenstein's Revenge);\n\t\tEnd;\n",
            "",
        ),
        rule("\t\tIf(Practice Range);\n\t\tEnd;\n", ""),
    ] {
        let e = errors(&text);
        assert!(e.iter().any(|e| e.contains("E0700")), "{e:?}\n{text}");
    }
    // Where the place expects a kind of constant, only that kind.
    let text = rule(
        "\t\tGlobal.x = Map(Practice Range) == Practice Range;\n",
        "",
    );
    assert!(errors(&text).is_empty(), "{:?}", errors(&text));
    let text = rule("\t\tGlobal.x = Team Score(White);\n", "");
    assert!(
        errors(&text)
            .iter()
            .any(|e| e.contains("unknown value `White`")),
        "{:?}",
        errors(&text)
    );
}

#[test]
fn the_compiler_writes_no_bare_name_it_cannot_read_back() {
    // Teams are written bare; maps, game modes and colours in their value.
    let src = "global t: Team = Team::Team2;\nglobal c: Color = Color::Red;\n\
               global m: Map = Map::PracticeRange;\nglobal g: GameMode = GameMode::PracticeRange;\n\
               global cnt: Number;\nrule \"r\" {\n\
               if Team::Team1 == t { cnt += 1; }\n\
               if t != Team::Team2 { cnt += 1; }\n\
               if Color::Team1 == c { cnt += 2; }\n\
               if Map::PracticeRange == m { cnt += 3; }\n\
               if GameMode::PracticeRange == g { cnt += 4; }\n\
               if GameMode::JunkensteinsRevenge == current_game_mode() { cnt += 5; }\n}\n";
    let out = compile_str("p.ovr", src, Options::default())
        .0
        .output
        .expect("compiles");
    assert!(out.contains("If(Team 1 == Global.t)"), "{out}");
    for wrapped in [
        "Color(Team 1)",
        "Map(Practice Range)",
        "Game Mode(Practice Range)",
        "Game Mode(Junkenstein's Revenge)",
    ] {
        assert!(out.contains(wrapped), "{wrapped}\n{out}");
    }
    let (_, codes) = read(&out);
    assert!(codes.is_empty(), "{codes:?}\n{out}");
}
