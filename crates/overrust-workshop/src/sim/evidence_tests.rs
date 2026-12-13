//! Rows of the 2026-12-12 sitting (game 2.26.0.0) that the simulator
//! contradicted, each built from the evidence: `C:/OverRust-durable/evidence/
//! sitting-2026-12-12/NOTES.md`, rows 2a to 2u and 3. A row names what the
//! game showed; the test says the simulator now shows the same.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn run_cfg(src: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

fn run(src: &str) -> Outcome {
    run_cfg(
        src,
        &Config {
            ticks: 200,
            ..Config::from_start()
        },
    )
}

fn global(o: &Outcome, name: &str) -> String {
    o.globals
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

fn relied(o: &Outcome) -> Vec<String> {
    o.reliance.items.iter().map(fidelity::Relied::id).collect()
}

fn relies_on(o: &Outcome, id: &str) -> bool {
    relied(o).iter().any(|r| r == id)
}

fn evidence_of(id: &str) -> fidelity::Evidence {
    fidelity::REGISTRY
        .iter()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("no ledger entry {id}"))
        .evidence
}

/// A mode with one global rule and the variables the rows below use.
fn mode(actions: &str) -> String {
    format!(
        "variables {{ global: 0: a 1: b 2: c 3: d 4: e 5: f 6: g 7: h 8: n 9: neg 10: one 11: two 12: big 13: e30 14: e8 15: x 16: asin1 17: asin2 18: acos2 }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}"
    )
}

// F1q, F1r (facts f1-coercion.ow): False held in a variable is below 0 for
// `<`, and -1 is not below it, though `False <= 0` and `False == 0` hold;
// Null orders as 0 in every row.
#[test]
fn f1q_f1r_a_false_orders_below_every_number_and_a_null_as_zero() {
    let o = run(&mode(
        "Global.f = False; Global.n = Null; Global.neg = -1;
         Global.a = Array(Global.f < 0, Global.n < 0, Global.f <= 0);
         Global.b = Array(Global.n <= 0, Global.neg < False, Global.neg < Null);
         Global.c = Array(Global.f == 0, Global.f == Null, Global.n == 0);",
    ));
    // The game: False<0 TRUE, Null<0 FALSE, False<=0 TRUE (F1q);
    // Null<=0 TRUE, -1<False FALSE, -1<Null TRUE (F1r); False == 0 TRUE (A11).
    assert_eq!(global(&o, "a"), "{True, False, True}");
    assert_eq!(global(&o, "b"), "{True, False, True}");
    assert_eq!(global(&o, "c"), "{True, True, True}");
    // The three rows are measured; nothing else was asked.
    assert!(relies_on(&o, "num.order-false"));
    assert!(!relies_on(&o, "num.order-bool"));
}

#[test]
fn a_false_in_an_unmeasured_ordered_row_is_reported() {
    let o = run(&mode(
        "Global.f = False; Global.neg = -1;
         Global.a = Array(Global.f > 0, Global.f >= 0, Global.f < Global.neg, Global.f < False);
         Global.one = 1;
         Global.b = Array(Global.one < True);",
    ));
    // Below every number, equal to another False: the same reading.
    assert_eq!(global(&o, "a"), "{False, False, True, False}");
    // A True is 1 as a number, unmeasured in an ordered comparison.
    assert_eq!(global(&o, "b"), "{False}");
    assert!(relies_on(&o, "num.order-bool"));
    assert_eq!(evidence_of("num.order-bool"), fidelity::Evidence::Unknown);
    assert_eq!(evidence_of("num.order-false"), fidelity::Evidence::Measured);
}

#[test]
fn numbers_order_as_before() {
    let o = run(&mode(
        "Global.a = Array(1 < 2, 2 < 1, 0 <= 0, -1 < Null, Null < 1);",
    ));
    assert_eq!(global(&o, "a"), "{True, False, True, True, True}");
    assert!(relied(&o).is_empty(), "{:?}", relied(&o));
}

// F5a (facts f5-alive.ow): Is Alive(Null) TRUE, Is Dead(Null) FALSE, and
// Is Alive == !Is Dead held for Null.
#[test]
fn f5a_a_null_player_is_alive_and_not_dead_and_the_two_agree() {
    let o = run(&mode(
        "Global.n = Null;
         Global.a = Array(Is Alive(Global.n), Is Dead(Global.n), Is Alive(Global.n) == !Is Dead(Global.n));",
    ));
    assert_eq!(global(&o, "a"), "{True, False, True}");
    assert!(relies_on(&o, "world.alive-null"));
    assert_eq!(
        evidence_of("world.alive-null"),
        fidelity::Evidence::Measured
    );
}

#[test]
fn is_alive_of_a_non_player_is_reported_as_unmeasured() {
    let o = run(&mode("Global.a = Array(Is Alive(0), Is Dead(0));"));
    assert_eq!(global(&o, "a"), "{False, True}");
    assert!(relies_on(&o, "world.alive-left"));
    assert_eq!(evidence_of("world.alive-left"), fidelity::Evidence::Unknown);
}

#[test]
fn is_alive_is_not_is_dead_for_every_kind_of_value() {
    // The rewrites of `opt` (check A9) and of `skip-if` rest on it: the
    // simulator keeps it for Null, numbers and players.
    let o = run(&mode(
        "Global.a = Array(
            Is Alive(Null) == !Is Dead(Null),
            Is Alive(0) == !Is Dead(0),
            Is Alive(Host Player) == !Is Dead(Host Player),
            Is Alive(Players In Slot(5, Team 2)) == !Is Dead(Players In Slot(5, Team 2)));",
    ));
    assert_eq!(global(&o, "a"), "{True, True, True, True}");
}

// N3 (facts n-ledger.ow): asin(2) is asin(1), 90 less 183.11 millionths;
// acos(-2) is 180 less 167.85 millionths; asin(2) == 90 is False.
#[test]
fn n3_the_arcsine_at_the_end_is_not_exactly_90_and_the_arccosine_not_180() {
    let o = run(&mode(
        "Global.one = 1; Global.two = 2 * Global.one;
         Global.asin2 = Arcsine In Degrees(Global.two);
         Global.acos2 = Arccosine In Degrees(0 - Global.two);
         Global.asin1 = Arcsine In Degrees(Global.one);
         Global.a = Custom String(\"{0} {1}\", (Global.asin2 - 90) * 1000000, (Global.acos2 - 180) * 1000000);
         Global.b = Custom String(\"{0} {1} {2}\", (Global.asin1 - 90) * 1000000, (Global.asin2 - Global.asin1) * 1000000, Global.asin2 == 90);",
    ));
    assert_eq!(global(&o, "a"), "-183.11 -167.85");
    // N3b: asin(2) - asin(1) is 0 exactly; asin(2) == 90 is False.
    assert_eq!(global(&o, "b"), "-183.11 0 False");
    // asin(2) and acos(-2) are the measured arguments; asin(1) rests on a
    // row partly under the title box, so it is reported as unmeasured.
    assert!(relies_on(&o, "num.trig-domain"));
    assert!(relies_on(&o, "num.trig-ends"));
}

#[test]
fn the_unmeasured_trig_ends_stay_exact_and_are_reported() {
    let o = run(&mode(
        "Global.a = Array(Arcsine In Degrees(-1), Arccosine In Degrees(1), Arccosine In Degrees(0), Arcsine In Degrees(0));",
    ));
    assert_eq!(global(&o, "a"), "{-90, 0, 90, 0}");
    assert!(relies_on(&o, "num.trig-ends"));
    assert_eq!(evidence_of("num.trig-ends"), fidelity::Evidence::Unknown);
}

// N4 (facts n-ledger.ow): 3e38 * 10, 3e38 and 1e30 act as one ceiling M;
// every quotient is 1, x > 1e8, and the HUD prints M as 100000000.
#[test]
fn n4_a_number_beyond_the_ceiling_is_held_at_it_not_zero() {
    let o = run(&mode(
        "Global.one = 1;
         Global.big = ((((3 * 10000000000) * 10000000000) * 10000000000) * 100000000) * Global.one;
         Global.e30 = ((10000000000 * 10000000000) * 10000000000) * Global.one;
         Global.e8 = 100000000 * Global.one;
         Global.x = Global.big * 10;
         Global.a = Custom String(\"{0} {1} {2}\", Global.x, Global.x / Global.e30, Global.big / Global.e30);
         Global.b = Custom String(\"{0} {1} {2}\", Global.x == Global.e8, Global.x > Global.e8, Global.x < Global.e8);",
    ));
    // N4a: x shows 100000000, x / 1e30 = 1, 3e38 / 1e30 = 1.
    assert_eq!(global(&o, "a"), "100000000 1 1");
    // N4b: x == 1e8 False, x > 1e8 True, x < 1e8 False.
    assert_eq!(global(&o, "b"), "False True False");
    // M is not determined: the run says so.
    assert!(relies_on(&o, "num.overflow"));
    assert!(relies_on(&o, "num.ceiling-value"));
    assert_eq!(evidence_of("num.overflow"), fidelity::Evidence::Measured);
    assert_eq!(
        evidence_of("num.ceiling-value"),
        fidelity::Evidence::Unknown
    );
}

#[test]
fn numbers_below_the_ceiling_are_not_changed() {
    let o = run(&mode(
        "Global.one = 1;
         Global.a = Array(100000000 * 10 * Global.one, 1000000 * 1000000 * Global.one, 16777216 + Global.one);",
    ));
    assert_eq!(global(&o, "a"), "{1000000000, 999999995904, 16777216}");
    // Above 1e8 the game may hold a number at the ceiling: the run says
    // so, though the simulator holds only a number beyond 1e30.
    assert_eq!(relied(&o), ["num.ceiling-value"]);
}

#[test]
fn the_simulators_ceiling_has_a_sign_which_the_game_was_not_asked() {
    let o = run(&mode(
        "Global.one = 1; Global.big = ((((3 * 10000000000) * 10000000000) * 10000000000) * 100000000) * Global.one;
         Global.a = Array((0 - Global.big) * 10, Global.big * 10);",
    ));
    assert_eq!(global(&o, "a"), "{-100000000, 100000000}");
}

// R4a to R4h (facts n-ledger.ow). The rows as the game gave them:
// Index Of Array Value searches the flattened haystack for the needle's
// first element; Array Contains compares whole elements.
#[test]
fn r4_index_of_flattens_and_contains_compares_rows() {
    let rows = [
        // (haystack, needle, game's Index, game's Contains)
        (
            "Array(Array(1, 2), Array(5, 6), Array(7))",
            "Array(5, 6)",
            "2",
            "True",
        ),
        ("Array(Array(9), Array(5, 6))", "Array(5, 6)", "1", "True"),
        (
            "Array(Array(1, 2, 3), Array(5, 6))",
            "Array(5, 6)",
            "3",
            "True",
        ),
        ("Array(Array(5), Array(5, 6))", "Array(5, 6)", "0", "True"),
        (
            "Array(Array(5, 6), Array(1, 2))",
            "Array(5, 6)",
            "0",
            "True",
        ),
        ("Array(Array(1, 2), Array(5, 6))", "5", "2", "False"),
        ("Array(1, 2, 5, 6)", "Array(5, 6)", "2", "False"),
        (
            "Array(Array(1, 2), Array(6, 5))",
            "Array(5, 6)",
            "3",
            "False",
        ),
    ];
    for (k, (hay, needle, index, contains)) in rows.iter().enumerate() {
        let o = run(&mode(&format!(
            "Global.a = {hay}; Global.b = {needle};
             Global.c = Custom String(\"{{0}} {{1}}\", Index Of Array Value(Global.a, Global.b), Array Contains(Global.a, Global.b));"
        )));
        assert_eq!(
            global(&o, "c"),
            format!("{index} {contains}"),
            "R4 row {k}: {needle} in {hay}"
        );
    }
    // R4f also: Index Of 2 in [[1, 2], [5, 6]] is 1.
    let o = run(&mode(
        "Global.a = Array(Array(1, 2), Array(5, 6)); Global.c = Index Of Array Value(Global.a, 2);",
    ));
    assert_eq!(global(&o, "c"), "1");
    assert_eq!(
        evidence_of("array.index-of-flat"),
        fidelity::Evidence::Measured
    );
    assert_eq!(
        evidence_of("array.contains-rows"),
        fidelity::Evidence::Measured
    );
}

#[test]
fn r4_a_flat_array_is_searched_as_before_and_relies_on_nothing() {
    let o = run(&mode(
        "Global.a = Array(3, 4, 5);
         Global.c = Array(Index Of Array Value(Global.a, 4), Index Of Array Value(Global.a, 9), Array Contains(Global.a, 5), Array Contains(Global.a, 6));",
    ));
    assert_eq!(global(&o, "c"), "{1, -1, True, False}");
    assert!(relied(&o).is_empty(), "{:?}", relied(&o));
}

#[test]
fn r4_a_run_over_rows_says_what_it_rested_on() {
    let o = run(&mode(
        "Global.a = Array(Array(1, 2), Array(5, 6)); Global.c = Index Of Array Value(Global.a, Array(5, 6));
         Global.d = Array Contains(Global.a, Array(5, 6));",
    ));
    let r = relied(&o);
    assert!(r.iter().any(|x| x == "array.index-of-flat"), "{r:?}");
    assert!(r.iter().any(|x| x == "array.contains-rows"), "{r:?}");
    // Nothing doubtful: both are measured.
    assert!(
        !o.reliance.items.iter().any(|i| i.evidence().is_doubtful()),
        "{r:?}"
    );
}

// E5d (pools.ow): a bot's own rule made a ring (effect) and a skull
// (icon); a global rule made an effect for the bot. After the bot left,
// Entity Exists read True, False, True (digits 101): the icon went, the
// effect still "exists" as a destroyed effect does (nulls.ow U14).
#[test]
fn e5d_a_bots_own_icon_does_not_exist_after_it_left_its_effect_does() {
    let src = "variables { global: 0: bot_fx 1: bot_icon 2: g_fx 3: bot 4: e0 5: joined 6: left 7: digits 8: text }\n\
        rule(\"bot's own entities\") { event { Ongoing - Each Player; All; All; }
            conditions { Is Dummy Bot(Event Player) == True; }
            actions {
                Create Effect(All Players(All Teams), Ring, Color(Yellow), Position Of(Event Player), 1.5, Visible To Position and Radius);
                Global.bot_fx = Last Created Entity;
                Create Icon(All Players(All Teams), Position Of(Event Player) + Vector(0, 2.5, 0), Skull, Visible To and Position, Color(Yellow), True);
                Global.bot_icon = Last Created Entity;
                Create HUD Text(All Players(All Teams), Custom String(\"E5\"), Null, Null, Right, 90, Color(White), Color(White), Color(White), None, Default Visibility);
            } }
        rule(\"probe\") { event { Ongoing - Global; } actions {
            Global.e0 = Entity Count;
            Create Dummy Bot(Hero(Ana), Team 1, 5, Vector(0, 0, 0), Forward);
            Wait(1.5, Ignore Condition);
            Global.bot = Players In Slot(5, Team 1);
            Create Effect(Global.bot, Sphere, Color(Blue), Vector(0, 0, 6), 1, None);
            Global.g_fx = Last Created Entity;
            Wait(1, Ignore Condition);
            Global.joined = Entity Count - Global.e0;
            Destroy Dummy Bot(Team 1, 5);
            Wait(1.5, Ignore Condition);
            Global.left = Entity Count - Global.e0;
            If(Entity Exists(Global.bot_fx));
                Global.digits += 100;
            End;
            If(Entity Exists(Global.bot_icon));
                Global.digits += 10;
            End;
            If(Entity Exists(Global.g_fx));
                Global.digits += 1;
            End;
        } }";
    let o = run_cfg(
        src,
        &Config {
            ticks: 400,
            bots: true,
            ..Config::from_start()
        },
    );
    // E5a: entities +3 when the bot joined. E5d: +1 once it left, and
    // Entity Exists digits 101 (the model said 111).
    assert_eq!(global(&o, "joined"), "3");
    assert_eq!(global(&o, "left"), "1");
    assert_eq!(global(&o, "digits"), "101");
    assert_eq!(
        evidence_of("entity.exists-icon-left"),
        fidelity::Evidence::Measured
    );
}
