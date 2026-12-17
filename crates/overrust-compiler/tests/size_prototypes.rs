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
fn skip_if_turns_is_alive_into_is_dead_and_back() {
    // `Is Alive == !Is Dead` held for Null, a number, a vector, hero select
    // and bots (F5a, Q15).
    let o = out(ALIVE, "skip-if");
    assert!(o.contains("Skip If(Is Dead("), "{o}");
    assert!(!o.contains("If(Is Alive("), "{o}");
    let dead = ALIVE.replace("is_alive(target)", "is_dead(target)");
    let o = out(&dead, "skip-if");
    assert!(o.contains("Skip If(Is Alive("), "{o}");
}

const ORDER: &str = r#"
global v: Number = 0;
global n: Number = 0;
rule "S" when is_game_in_progress() {
    if health(host_player()) < 100 { n += 1; }
    if v < 100 { n += 2; }
    if health(host_player()) > 50 { n += 3; }
    small_message(all_players(), "x");
}
"#;

#[test]
fn skip_if_flips_an_order_only_between_two_numbers_and_only_lt_ge() {
    let o = size_out(ORDER);
    // Two numbers by what they are: flipped.
    assert!(o.contains("Skip If(Health(Host Player) >= 100"), "{o}");
    // A variable may hold anything: kept; `>` is not a read pair: kept.
    assert!(o.contains("If(Global.v < 100)"), "{o}");
    assert!(o.contains("If(Health(Host Player) > 50)"), "{o}");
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
    // `x == 0` is negated by `skip-if` and keeps its 0.
    assert!(o.contains("Global.x != 0"), "{o}");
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

const TABLES: &str = r#"
global cold: Array<String>;
global hot_while: Array<String>;
global hot_filter: Array<String>;
global hot_loop: Array<String>;
global n: Number = 0;
rule "Cold" {
    cold = ["Alpha one", "Bravo two", "Charlie three", "Delta four"];
}
rule "While" {
    while n < 3 {
        hot_while = ["While one", "While two", "While three", "While four"];
        n += 1;
        wait(1);
    }
}
rule "Closure" {
    hot_filter = ["Closure one", "Closure two", "Closure three", "Closure four"].filter(|s| ["Inner one", "Inner two", "Inner three", "Inner four"].contains(s));
}
rule "Loops" on each_player(team: All, player: All) when n < 9 {
    hot_loop = ["Loops one", "Loops two", "Loops three", "Loops four"];
    wait(1);
    loop_if_condition_is_true();
}
"#;

#[test]
fn goal_size_packs_a_string_table_unless_it_is_evaluated_again_and_again() {
    let o = size_out(TABLES);
    // The table of a rule that runs once is one split text.
    assert!(
        o.contains("String Split(Custom String(\"Alpha one0Bravo two"),
        "{o}"
    );
    assert!(!o.contains("Custom String(\"Alpha one\")"), "{o}");
    // A While, a closure and a rule that loops keep their arrays.
    for k in ["While one", "Inner one", "Loops one"] {
        assert!(o.contains(&format!("Custom String(\"{k}\")")), "{k}: {o}");
        assert!(!o.contains(&format!("{k}0")), "{k}: {o}");
    }
    // The array a closure runs over is evaluated once: packed.
    assert!(o.contains("Closure one0Closure two"), "{o}");
    // The flag packs them all, as it did.
    let f = out(TABLES, "pack-strings");
    assert!(f.contains("While one0While two"), "{f}");
}

const UNREAD: &str = r#"
global v: Vector;
global n: Number = 0;
rule "S" when is_game_in_progress() {
    wait(0);
    v = vector(0, 0, 0);
    v = vector(1, 1, 1);
    n = random_integer(1, 0);
    n = random_integer(0, 1);
    set_move_speed(host_player(), 0);
    set_match_time(0);
    set_match_time(1);
    n = round_to_integer(0.0, Rounding::Up);
    n = round_to_integer(1.0, Rounding::Up);
    set_ammo(host_player(), 0, 1);
    damage(host_player(), null, 1);
    modify_player_score(host_player(), 1);
    n = random_real(0, 1);
    skip(0);
}
"#;

#[test]
fn goal_size_writes_short_only_what_was_read_in_game() {
    let o = size_out(UNREAD);
    // Read: Wait(True), Vector's y as False, Random Integer(False, True),
    // Set Move Speed 0, Set Match Time(True), Round To Integer(True).
    assert!(o.contains("Vector(0, False, 0)"), "{o}");
    assert!(o.contains("Random Integer(False, True)"), "{o}");
    assert!(o.contains("Set Match Time(True)"), "{o}");
    assert!(o.contains("Set Move Speed(Host Player, False)"), "{o}");
    // Not read, so as written: Wait(False), a True in Vector, Random
    // Integer(1, 0), Set Match Time(False), Round To Integer(False), the
    // ammo, damage, score and Random Real slots, Skip(False).
    assert!(o.contains("Wait(0,"), "{o}");
    assert!(o.contains("Vector(1, 1, 1)"), "{o}");
    assert!(o.contains("Random Integer(1, 0)"), "{o}");
    assert!(o.contains("Set Match Time(0)"), "{o}");
    assert!(o.contains("Random Real(0, 1)"), "{o}");
    assert!(o.contains("Modify Player Score(Host Player, 1)"), "{o}");
    assert!(o.contains("Skip(0)"), "{o}");
}

// The review's repros (size2rev/adv/pack.ovr, pack2.ovr): an array in a
// rule's condition, in the arguments of a HUD text that re-evaluates, and in
// a `Wait Until` is evaluated again and again.
const PACK_HOT: &str = r#"
global name: String;
global x: Number = 0;
global t1: Array<String>;
global t5: Array<String>;
global hit: Number = 0;

rule "Cond" on each_player(team: All, player: All)
    when ["Red team", "Blue team", "Green team", "Gold team"].contains(name) {
    hit += 1;
}

rule "Hud" on each_player(team: All, player: All) {
    create_hud_text(visible_to: all_players(), header: ["North wing", "South wing", "East wing", "West wing"][x], location: HudLocation::Top, sort_order: 1, header_color: Color::White, reevaluation: HudReevaluation::VisibleToAndString);
}

rule "WU" {
    wait_until(["Alpha one", "Bravo two", "Charlie three", "Delta four"].contains(name), 99);
    small_message(all_players(), "done");
}

rule "Tables" {
    t1 = [" ", "A1", "2B", "  "];
    t5 = ["Ab one", "aB two", "AB three", "ab four"];
    name = "Blue team";
}
"#;

#[test]
fn goal_size_does_not_pack_what_a_condition_a_wait_until_or_a_reevaluation_evaluates_again() {
    let o = size_out(PACK_HOT);
    for k in ["Red team", "North wing", "Alpha one"] {
        assert!(o.contains(&format!("Custom String(\"{k}\")")), "{k}: {o}");
    }
    assert!(!o.contains("Red team0"), "{o}");
    assert!(!o.contains("North wing0"), "{o}");
    assert!(!o.contains("Alpha one0"), "{o}");
    // A table of a rule that runs once is packed, with its letter case; one
    // with a text of spaces only is not.
    assert!(o.contains("Ab one0aB two0AB three0ab four"), "{o}");
    assert!(!o.contains("A10") && !o.contains("0 0"), "{o}");
    assert!(
        o.contains("Custom String(\" \")") || o.contains("Custom String(\"  \")"),
        "{o}"
    );
}

// The review's repro (size2rev/adv/skipif.ovr): `Min` hands an argument on,
// which may be a Bool, and `False >= 0` was not read.
#[test]
fn skip_if_does_not_flip_an_order_on_min_or_max() {
    let o = size_out(
        r#"
global v: Number = 0;
global r: Number = 0;
rule "Order" when is_game_in_progress() {
    if min(v, 5) < 0 { r += 1; }
    if max(v, 5) < 0 { r += 2; }
    if health(host_player()) < 0 { r += 3; }
    small_message(all_players(), "x");
}
"#,
    );
    assert!(o.contains("If(Min(Global.v, 5) < 0)"), "{o}");
    assert!(o.contains("If(Max(Global.v, 5) < 0)"), "{o}");
    assert!(o.contains("Skip If(Health(Host Player) >= 0"), "{o}");
}
