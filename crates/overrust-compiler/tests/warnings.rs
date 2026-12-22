//! Warnings that do not stop compilation.

use overrust_compiler::{Options, compile_str};

fn codes(src: &str) -> Vec<&'static str> {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    assert!(c.output.is_some(), "{:?}", c.diags);
    c.diags.list.iter().map(|d| d.code).collect()
}

#[test]
fn subroutine_locals_shared_by_players() {
    let sub = |attr: &str| {
        format!(
            "global count: Number;
            #[subroutine{attr}] fn pulse() {{
                let start = count;
                wait(1);
                count = start + 1;
            }}
            rule \"Global\" {{ pulse(); }}
            rule \"Player\" on each_player(Team::All, Slot::All) {{ pulse(); }}"
        )
    };
    assert!(codes(&sub("")).contains(&"W0106"));
    // Chosen explicitly: no warning.
    assert!(!codes(&sub("(global)")).contains(&"W0106"));
    // The help's way out: the global rule runs one of its own.
    let own = sub("(player)").replace(
        "rule \"Global\" { pulse(); }",
        "rule \"Global\" { ours(); }",
    ) + "#[subroutine] fn ours() { let start = count; wait(1); count = start + 1; }";
    assert!(!codes(&own).contains(&"W0106"));
}

#[test]
fn settings_names_and_extensions() {
    let beam = "rule \"r\" on each_player(team: All, player: All) {
        create_beam_effect(all_players(), BeamEffect::MercyHealBeam, event_player(),
            host_player(), Color::Red, EffectReevaluation::VisibleToPositionAndRadius);
        create_beam_effect(all_players(), BeamEffect::MercyBoostBeam, event_player(),
            host_player(), Color::Red, EffectReevaluation::VisibleToPositionAndRadius);
    }";
    // Once per extension, however many variants use it.
    assert_eq!(codes(beam), ["W0511"]);
    let on = format!("{beam}\nsettings {{ extensions {{ Beam Effects }} }}");
    assert!(codes(&on).is_empty());
    let typo = format!("{beam}\nsettings {{ extensions {{ Beam Effects }} lobbby {{ }} }}");
    assert_eq!(codes(&typo), ["W0510"]);
}
