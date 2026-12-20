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
