//! Constant-only arguments (`HudLocation`, `PlayEffect`, ...) are written
//! as constants in every mode, not only once folding has run: the game
//! has no value of these types. The refused forms are in
//! `tests/cases/enum-constants.err.ovr`.

use overrust_compiler::{Options, compile_str};

const SRC: &str = r#"
fn row(side, order: Number) {
    create_hud_text(visible_to: all_players(), header: "a", location: side, sort_order: order);
}
rule "r" {
    let l = HudLocation::Left;
    create_hud_text(visible_to: all_players(), header: "b", location: l, sort_order: 1);
    row(HudLocation::Right, 2);
    row(l, 3);
}
"#;

#[test]
fn a_bound_or_passed_constant_is_written_as_the_constant() {
    for optimize in [true, false] {
        let opts = Options {
            optimize,
            ..Options::default()
        };
        let (c, _) = compile_str("e.ovr", SRC, opts);
        assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
        let out = c.output.expect("compiles");
        // The sort order 1 is written True, but for `--no-opt`.
        let one = if optimize { "True" } else { "1" };
        for (side, order) in [("Left", one), ("Right", "2"), ("Left", "3")] {
            assert!(
                out.contains(&format!("Null, Null, {side}, {order}, ")),
                "optimize {optimize}: {side} {order} in\n{out}"
            );
        }
        assert!(!out.contains("= Left"), "a constant was stored:\n{out}");
    }
}

/// A constant 1.0.0-rc.2 knew and the game refuses is named as removed,
/// with why, not reported as unknown.
#[test]
fn a_removed_statistic_says_why() {
    let src = "global a: Number = 0;
rule \"r\" on each_player(team: All, player: All) {
    a = player_hero_stat(event_player(), Hero::Ana, Statistic::MeleeFinalBlows);
}
";
    let (c, _) = compile_str("e.ovr", src, Options::default());
    assert!(c.output.is_none());
    let d: Vec<_> = c.diags.list.iter().filter(|d| d.code == "E0412").collect();
    assert_eq!(d.len(), 1, "{:?}", c.diags.list);
    assert_eq!(
        d[0].message,
        "`Statistic::MeleeFinalBlows` was removed: the game's editor does not offer it \
         and refuses a paste with it (statistic sitting 2026-12-08)"
    );
}
