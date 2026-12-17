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

fn size_out(src: &str) -> String {
    let (c, _) = compile_str(
        "t.ovr",
        src,
        Options {
            goal: overrust_compiler::goal::Goal::Size,
            ..Options::default()
        },
    );
    let d = format!("{:?}", c.diags.list);
    c.output.unwrap_or_else(|| panic!("{d}"))
}

const FORMS: &str = r#"
global x: Number = 0;
global y: Number = 0;
global mode: Number = 0;
rule "S" when is_game_in_progress() {
    wait(1);
    y = vector(10, 0, 5).x;
    if x < 1 { y = 2; }
    if x == 0 { y = 3; }
    for i in 0..1 step 1 { y += 1; }
    mode = workshop_setting_integer("cat", "N", 0, 0, 1);
    y = y + 1;
    y = y * 0;
}
"#;

#[test]
fn goal_size_writes_number_slots_short_and_nothing_else() {
    let o = size_out(FORMS);
    assert!(o.contains("Wait(True,"), "{o}");
    assert!(o.contains("Vector(10, False, 5)"), "{o}");
    // Not an ordered comparison, an equality, a For bound, a setting, an
    // operand, a stored number.
    assert!(o.contains("Global.x < 1"), "{o}");
    assert!(o.contains("Global.x == 0"), "{o}");
    assert!(
        o.contains(
            "Workshop Setting Integer(Custom String(\"cat\"), Custom String(\"N\"), 0, 0, 1, 0"
        ),
        "{o}"
    );
    assert!(
        o.contains("Global.y += 1;") && o.contains("Global.y *= 0;"),
        "{o}"
    );
    for l in o.lines().filter(|l| l.trim().starts_with("For Global")) {
        assert!(!l.contains("True") && !l.contains("False"), "{l}");
    }
}

#[test]
fn the_default_goal_keeps_its_numbers() {
    let (c, _) = compile_str("t.ovr", FORMS, Options::default());
    let o = c.output.expect("compiles");
    assert!(
        o.contains("Wait(1,") && !o.contains("Vector(10, False"),
        "{o}"
    );
}
