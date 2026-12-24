//! The size study's prototypes (`const-forms`, `pack-strings`, `skip-if`)
//! leave alone what the game refuses or has not been checked on:
//! arguments of Workshop settings (the catalog's `[literal]`, U3 of
//! 2026-12-10), and `Is Alive` as `Is Dead`.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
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
    // Not an ordered comparison with 1, an equality, a For's start or stop,
    // a setting, an operand, a stored number.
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
    // The step of a `For Global Variable` was read as True (E01 L1).
    let l = o.lines().find(|l| l.trim().starts_with("For Global"));
    assert!(l.is_some_and(|l| l.contains(", 0, 1, True)")), "{l:?}");
}

/// What `--goal size` writes for `actions` given as Workshop text (globals
/// `A`, `B`, `arr`; player variables `P`, `list`), in a player's rule.
fn size_text(actions: &str) -> String {
    let src = format!(
        "variables {{ global: 0: A 1: B 2: arr player: 0: P 1: list }}\n\
         rule(\"t\") {{ event {{ Ongoing - Each Player; All; All; }} actions {{ {actions} }} }}"
    );
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{actions}: {:?}", d.list);
    let c = overrust_compiler::compile_program(
        p,
        Options {
            goal: overrust_compiler::goal::Goal::Size,
            ..Options::default()
        },
    );
    let d = format!("{:?}", c.diags.list);
    c.output.unwrap_or_else(|| panic!("{d}"))
}

// 2c F1b read a False y; E01 V1 to V5 (2026-12-21) read x, z and a True y in
// arithmetic only, so whether such a component orders as a number is open
// (`read_slots::READ_IN_ARITHMETIC`): only the 0 of y is written short.
#[test]
fn a_vector_takes_a_short_0_as_y_and_nothing_else() {
    for (given, want) in [
        ("Vector(2, 0, 3)", "Vector(2, False, 3)"),
        ("Vector(0, 0, 0)", "Vector(0, False, 0)"),
        ("Vector(1, 0, 1)", "Vector(1, False, 1)"),
        // One Bool to a vector, and never beside a Null.
        ("Vector(True, 0, 5)", "Vector(True, 0, 5)"),
        ("Vector(5, 0, False)", "Vector(5, 0, False)"),
        ("Vector(Null, 0, 5)", "Vector(Null, 0, 5)"),
        ("Vector(Global.B == 1, 0, 2)", "Vector(Global.B == 1, 0, 2)"),
        (
            "Vector(2, 0, If-Then-Else(Global.B > 1, True, 7))",
            "Vector(2, 0, (Global.B > 1) ? True : 7)",
        ),
        (
            "Vector(Min(Global.B == 1, 2), 0, 2)",
            "Vector(Min(Global.B == 1, 2), 0, 2)",
        ),
        ("Vector(Global.B, 0, 2)", "Vector(Global.B, False, 2)"),
        (
            "Mapped Array(Global.A, Vector(Current Array Element, 0, 2))",
            "Mapped Array(Global.A, Vector(Current Array Element, 0, 2))",
        ),
        ("Vector(0, 2, 3)", "Vector(0, 2, 3)"),
        ("Vector(2, 3, 0)", "Vector(2, 3, 0)"),
        ("Vector(1, 2, 3)", "Vector(1, 2, 3)"),
        ("Vector(2, 3, 1)", "Vector(2, 3, 1)"),
        ("Vector(2, 1, 3)", "Vector(2, 1, 3)"),
        ("Vector(0, 1, 7)", "Vector(0, 1, 7)"),
        ("Vector(1, 1, 1)", "Vector(1, 1, 1)"),
        ("Vector(0.5, -1, 2)", "Vector(0.5, -1, 2)"),
    ] {
        let o = size_text(&format!("Global.arr = {given};"));
        assert!(o.contains(&format!("Global.arr = {want};")), "{given}: {o}");
    }
}

/// Hoisting moves a Bool that a vector holds into a variable before the
/// numbers are shortened: the vector still has it.
#[test]
fn a_vector_keeps_its_0_beside_a_variable_that_holds_a_bool() {
    let src = "variables { global: 0: v 1: first 2: w }\nrule(\"t\") { event { Ongoing - Global; } \
               actions { Global.v = Vector(Global.first == 1, 0, 2); \
               Global.w = Vector(Global.first == 1, 0, 3); Wait(2, Ignore Condition); \
               Global.v = Vector(Global.first, 0, 4); } }";
    for goal in [Goal::Balanced, Goal::Speed, Goal::Size] {
        let mut d = overrust_syntax::Diagnostics::new();
        let p = overrust_workshop::parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let opts = Options {
            goal,
            ..Options::default()
        };
        let o = overrust_compiler::compile_program(p, opts).output.unwrap();
        assert!(o.contains(", 0, 2)") && o.contains(", 0, 3)"), "{o}");
        assert!(o.contains("Vector(Global.first, False, 4)"), "{o}");
    }
}

// E01 L1: the step of a `For Global Variable` as True, numbers for the start
// and the stop. L2's start as False does not tell whether the variable then
// holds a False, which orders below 0 (`For(i, False, 0, 1)` could run a
// turn): never written. `For Player Variable` was not in the paste.
#[test]
fn a_global_for_takes_a_short_step_and_nothing_else() {
    for (given, want) in [
        (
            "Global Variable(A, 0, 4, 1)",
            "Global Variable(A, 0, 4, True)",
        ),
        (
            "Global Variable(A, 0, 0, 1)",
            "Global Variable(A, 0, 0, True)",
        ),
        ("Global Variable(A, 0, 1, 2)", "Global Variable(A, 0, 1, 2)"),
        ("Global Variable(A, 5, 0, 0)", "Global Variable(A, 5, 0, 0)"),
        (
            "Global Variable(A, False, 4, 1)",
            "Global Variable(A, False, 4, 1)",
        ),
        (
            "Global Variable(A, 0, Null, 1)",
            "Global Variable(A, 0, Null, 1)",
        ),
        (
            "Player Variable(Event Player, P, 0, 4, 1)",
            "Player Variable(Event Player, P, 0, 4, 1)",
        ),
    ] {
        let o = size_text(&format!(
            "For {given}; Global.B += 2; Wait(5, Ignore Condition); End;"
        ));
        assert!(o.contains(&format!("For {want};")), "{given}: {o}");
    }
}

// E01 S1 to S4: the index of the player forms (2026-12-12 read the global).
#[test]
fn a_player_array_takes_a_short_index() {
    let o = size_text(
        "Event Player.list[0] = 7; Event Player.list[1] = 7;
         Event Player.list[0] += 5; Event Player.list[1] += 5;
         Event Player.list[2] = 1;",
    );
    for want in [
        "Event Player.list[False] = 7;",
        "Event Player.list[True] = 7;",
        "Event Player.list[False] += 5;",
        "Event Player.list[True] += 5;",
        "Event Player.list[2] = 1;",
    ] {
        assert!(o.contains(want), "{want}: {o}");
    }
}

#[test]
fn the_default_goal_writes_the_forms_unless_turned_off() {
    let build = |opts| {
        let (c, _) = compile_str("t.ovr", FORMS, opts);
        c.output.expect("compiles")
    };
    let o = build(Options::default());
    assert!(
        o.contains("Wait(True,") && o.contains("Vector(10, False"),
        "{o}"
    );
    let o = build(Options {
        passes: overrust_compiler::passes::Passes::default().without("short-numbers"),
        ..Options::default()
    });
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

// Q-P1: whether the game's profanity masking changes the value of a split
// piece is not read, so `--goal size` does not pack string tables; the flag
// does, and packs them all.
#[test]
fn goal_size_does_not_pack_string_tables_the_flag_does() {
    let o = size_out(TABLES);
    assert!(!o.contains("String Split"), "{o}");
    assert!(o.contains("Custom String(\"Alpha one\")"), "{o}");
    let f = out(TABLES, "pack-strings");
    assert!(f.contains("Alpha one0Bravo two"), "{f}");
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
    // Read: Wait(True), Vector's y as False,
    // Set Move Speed 0, Set Match Time(True), Round To Integer(True).
    assert!(o.contains("Vector(0, False, 0)"), "{o}");
    assert!(o.contains("Set Match Time(True)"), "{o}");
    assert!(o.contains("Set Move Speed(Host Player, False)"), "{o}");
    // Not read, so as written: Wait(False), Random Integer(1, 0), Set Match
    // Time(False), Round To Integer(False), the ammo, damage, score and
    // Random Real slots, Skip(False); a True in Vector was read in
    // arithmetic only.
    assert!(o.contains("Wait(0,"), "{o}");
    assert!(o.contains("Vector(1, 1, 1)"), "{o}");
    assert!(o.contains("Random Integer(1, 0)"), "{o}");
    // Counted by `==` only, which a drawn Bool passes too (F1c).
    assert!(o.contains("Random Integer(0, 1)"), "{o}");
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
fn goal_size_packs_nothing_in_the_review_s_repro() {
    let o = size_out(PACK_HOT);
    assert!(!o.contains("String Split"), "{o}");
    for k in ["Red team", "North wing", "Alpha one"] {
        assert!(o.contains(&format!("Custom String(\"{k}\")")), "{k}: {o}");
    }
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
