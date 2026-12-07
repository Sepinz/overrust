//! Player variables are set on Player Joined Match, in a rule listed before
//! every rule of the program (in-game sitting 2026-12-06, row 2j: D4 and
//! D9). On Ongoing - Each Player the initialiser ran after a `joined`
//! rule and wiped what it set.
//!
//! `tests/behaviour/init_joined.ovr` checks the behaviour in the simulator;
//! this test checks the compiled text, so the rule's event and place are
//! held even where the simulator's order would not tell them apart. The
//! behaviour program is what the game ran (`requests/s1-init-joined.ow`).

use overrust_compiler::{Options, compile_str};

const SRC: &str = r#"
player level: Number = 3;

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

#[test]
fn player_variables_are_set_when_the_player_joins_before_any_rule() {
    use overrust_compiler::goal::Goal;
    for goal in [Goal::Size, Goal::Balanced, Goal::Speed] {
        let opts = Options {
            goal,
            ..Options::default()
        };
        let c = compile_str("init.ovr", SRC, opts).0;
        let ow = c
            .output
            .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list));
        let rules = rules(&ow);
        let init = rules
            .iter()
            .position(|(n, _)| n == "OverRust: initialize player variables")
            .unwrap_or_else(|| panic!("no initialiser rule: {rules:?}"));
        assert_eq!(rules[init].1, "Player Joined Match;", "{rules:?}");
        let joined = rules.iter().position(|(n, _)| n == "Joined").unwrap();
        assert!(init < joined, "{rules:?}");
    }
}
