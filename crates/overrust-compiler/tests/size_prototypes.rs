//! The size study's prototypes (`const-forms`, `pack-strings`, `skip-if`)
//! leave alone what the game refuses or has not been checked on:
//! arguments of Workshop settings (the catalog's `[literal]`, U3 of
//! 2026-12-10), and `Is Alive` as `Is Dead`.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::{Options, compile_str};

fn out(src: &str, flag: &str) -> String {
    let (c, _) = compile_str(
        "t.ovr",
        src,
        Options {
            experimental: Experimental::only(flag),
            ..Options::default()
        },
    );
    assert!(
        c.diags.list.iter().all(|d| d.code != "E0501"),
        "{:?}",
        c.diags.list
    );
    c.output.expect("compiles")
}

const COMBO: &str = r#"
global mode: Number = 0;
rule "S" {
    mode = workshop_setting_combo("cat", "Mode", 0, ["Every Round", "Only Round One", "Never At All", "Sometimes Maybe"]);
}
"#;

const TOGGLE: &str = r#"
global f: Bool = false;
global h: Hero;
rule "S" {
    f = workshop_setting_toggle("cat", "T", true, 1);
    h = workshop_setting_hero("cat", "H", Hero::Ana, 0);
}
"#;

const ALIVE: &str = r#"
global target: Player;
global n: Number = 0;
rule "S" when is_game_in_progress() {
    if is_alive(target) {
        n += 1;
    }
    small_message(all_players(), "x");
}
"#;

#[test]
fn pack_strings_never_touches_a_setting_s_options() {
    for flag in ["pack-strings", "const-forms"] {
        let o = out(COMBO, flag);
        assert!(!o.contains("String Split"), "{flag}: {o}");
        assert_eq!(
            o.matches("Custom String(\"Every Round\")").count(),
            1,
            "{flag}: {o}"
        );
    }
}

#[test]
fn const_forms_never_touches_a_setting_s_arguments() {
    let plain = out(TOGGLE, "operand-order");
    let o = out(TOGGLE, "const-forms");
    let line = |t: &str, k: &str| {
        t.lines()
            .find(|l| l.contains(k))
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    assert_eq!(
        line(&plain, "Workshop Setting Toggle"),
        line(&o, "Workshop Setting Toggle")
    );
    assert_eq!(
        line(&plain, "Workshop Setting Hero"),
        line(&o, "Workshop Setting Hero")
    );
    assert!(o.contains(", 1)") && o.contains(", 0)"), "{o}");
}

#[test]
fn skip_if_does_not_turn_is_alive_into_is_dead() {
    let o = out(ALIVE, "skip-if");
    assert!(!o.contains("Is Dead"), "{o}");
}
