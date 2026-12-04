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
        for (side, order) in [("Left", 1), ("Right", 2), ("Left", 3)] {
            assert!(
                out.contains(&format!("Null, Null, {side}, {order}, ")),
                "optimize {optimize}: {side} {order} in\n{out}"
            );
        }
        assert!(!out.contains("= Left"), "a constant was stored:\n{out}");
    }
}
