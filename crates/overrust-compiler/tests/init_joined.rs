//! Player variables are set on Player Joined Match, in a rule listed right
//! after the globals' initialiser and before every rule of the program
//! (in-game sitting 2026-12-06, row 2j: D4 and D9). On Ongoing - Each
//! Player the initialiser ran after a `joined` rule and wiped what it set.
//!
//! `tests/behaviour/init_joined.ovr` checks the behaviour in the simulator;
//! this test checks the compiled text, so the rule's event and place are
//! held even where the simulator's order would not tell them apart. The
//! behaviour program is what the game ran (request `s1-init-joined.ow` of
//! that sitting, in the durable evidence folder).

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};

const SRC: &str = r#"
global ready: Number = 1;
player level: Number = 3;

rule "First" {
    ready += 1;
}

rule "Each" on each_player(team: All, player: All) {
    event_player().level += 1;
}

rule "Joined" on joined(team: All, player: All) {
    event_player().level = 9;
}
"#;

/// The rule names and their first event line, in order.
fn rules(ow: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut lines = ow.lines().map(str::trim);
    while let Some(l) = lines.next() {
        let Some(name) = l
            .strip_prefix("rule(\"")
            .and_then(|s| s.strip_suffix("\")"))
        else {
            continue;
        };
        let event = lines
            .by_ref()
            .skip_while(|l| *l != "event")
            .nth(2)
            .unwrap_or_default()
            .to_string();
        out.push((name.to_string(), event));
    }
    out
}

/// Every option set the rule's place could depend on.
fn option_sets() -> Vec<(String, Options)> {
    let mut out = Vec::new();
    for goal in [Goal::Size, Goal::Balanced, Goal::Speed] {
        out.push((
            format!("{goal:?}"),
            Options {
                goal,
                ..Options::default()
            },
        ));
    }
    out.push((
        "unoptimised".into(),
        Options {
            optimize: false,
            ..Options::default()
        },
    ));
    out.push((
        "every experimental pass".into(),
        Options {
            experimental: Experimental::all(),
            ..Options::default()
        },
    ));
    out.push((
        "portable".into(),
        Options {
            portable: true,
            ..Options::default()
        },
    ));
    out
}

#[test]
fn player_variables_are_set_when_the_player_joins_before_any_rule() {
    for (what, opts) in option_sets() {
        let c = compile_str("init.ovr", SRC, opts).0;
        let ow = c
            .output
            .unwrap_or_else(|| panic!("{what}: does not compile: {:?}", c.diags.list));
        let rules = rules(&ow);
        let names: Vec<&str> = rules.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names.get(..2),
            Some(
                &[
                    "OverRust: initialize globals",
                    "OverRust: initialize player variables"
                ][..]
            ),
            "{what}: {rules:?}"
        );
        assert_eq!(rules[1].1, "Player Joined Match;", "{what}: {rules:?}");
        for program in ["First", "Each", "Joined"] {
            assert!(names.contains(&program), "{what}: no {program}: {rules:?}");
        }
    }
}
