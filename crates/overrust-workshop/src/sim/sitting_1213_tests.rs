//! Rows of the 2026-12-13 sitting (game 2.26.0.0 - 155905.1) that the
//! simulator contradicted or had not settled, each built from the
//! evidence: `C:/OverRust-durable/evidence/sitting-2026-12-13/NOTES.md`,
//! named by run. A row says what the game showed; the test says the
//! simulator now shows the same, and that a neighbouring row nobody read
//! is still reported as such.

use super::*;
use crate::parse_workshop;
use fidelity::Evidence;
use overrust_syntax::Diagnostics;

fn run_cfg(src: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

/// The world of `--scenario bots`: Create and Destroy Dummy Bot act.
fn bots(src: &str, ticks: u32) -> Outcome {
    run_cfg(
        src,
        &Config {
            ticks,
            bots: true,
            event_period: 0,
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

fn relies_on(o: &Outcome, id: &str) -> bool {
    o.reliance.items.iter().any(|r| r.id() == id)
}

fn evidence_of(id: &str) -> Evidence {
    fidelity::REGISTRY
        .iter()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("no ledger entry {id}"))
        .evidence
}

const VARS: &str = "variables { global: 0: a 1: b 2: c 3: d 4: e 5: f 6: one 7: v 8: w 9: n 10: bot 11: made player: 0: p 1: q }\n";

/// One global rule, in the world the commands use.
fn row(actions: &str) -> Outcome {
    run_cfg(
        &format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Global.one = 1; {actions} }} }}"
        ),
        &Config {
            ticks: 120,
            ..Config::from_start()
        },
    )
}

/// A bot joins with `p` 5 and leaves by Destroy Dummy Bot two seconds
/// later; `left` is its Player Left Match rule and `after` what the global
/// rule does a second after the leave.
fn leaver(left: &str, after: &str) -> Outcome {
    bots(
        &format!(
            "{VARS}rule(\"joined\") {{ event {{ Player Joined Match; All; All; }}
                conditions {{ Is Dummy Bot(Event Player) == True; }}
                actions {{ Event Player.p = 5; Global.bot = Event Player; }} }}
             rule(\"left\") {{ event {{ Player Left Match; All; All; }} actions {{ {left} }} }}
             rule(\"probe\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(2, Ignore Condition);
                Create Dummy Bot(Hero(Ana), Team 2, 2, Vector(0, 0, 0), Forward);
                Wait(2, Ignore Condition);
                Global.made = Global.bot.p;
                Destroy Dummy Bot(Team 2, 2);
                Wait(1, Ignore Condition);
                {after} }} }}"
        ),
        600,
    )
}

// Run 21 (P8): the left rule reads the leaver's variable as 0 through Event
// Player and through a stored reference; a global rule a second later too.
#[test]
fn p8_a_leavers_variable_reads_0_in_its_left_rule_and_a_second_later() {
    let o = leaver(
        "Global.a = Array(Event Player.p, Global.bot.p, Global.bot.p == 5);",
        "Global.b = Array(Global.bot.p);",
    );
    assert_eq!(global(&o, "made"), "5", "the control: it was written");
    assert_eq!(global(&o, "a"), "{0, 0, False}");
    assert_eq!(global(&o, "b"), "{0}");
    assert!(relies_on(&o, "var.leaver"));
    assert_eq!(evidence_of("var.leaver"), Evidence::Measured);
    // The global rule's read is another context: one moment of it was read.
    assert!(relies_on(&o, "var.leaver-other"));
    assert_eq!(evidence_of("var.leaver-other"), Evidence::Assumed);
}

// Run 25 (P9): a Set, a Modify and an array Set on the leaver in its left
// rule are dropped, at once and after a wait.
#[test]
fn p9_writes_to_a_leaver_are_dropped() {
    let o = leaver(
        "Event Player.p = 7; Global.a = Array(Event Player.p);
         Event Player.p += 3; Global.b = Array(Event Player.p);
         Event Player.q = Array(4, 5, 6); Global.c = Array(Count Of(Event Player.q));
         Event Player.p = 9; Wait(0.250, Ignore Condition); Global.d = Array(Event Player.p);",
        "",
    );
    assert_eq!(global(&o, "a"), "{0}");
    assert_eq!(global(&o, "b"), "{0}");
    assert_eq!(global(&o, "c"), "{0}");
    assert_eq!(global(&o, "d"), "{0}");
    assert!(!relies_on(&o, "var.leaver-other"));
}

// Run 25 (P9): a For over a global ran its 5 turns, a While on the
// leaver's counter ran to its stop of 20, and a For Player Variable on the
// leaver ran no turn. The last does not follow from the rows before it.
#[test]
fn p9_loops_on_a_leavers_variable() {
    let o = leaver(
        "For Global Variable(d, 0, 5, 1); Global.a += 1; End;
         Event Player.p = 0;
         While(Event Player.p < 5 && Global.b < 20); Global.b += 1; Event Player.p += 1; End;
         For Player Variable(Event Player, p, 0, 5, 1);
            Global.c += 1;
            If(Global.c >= 20); Break; End;
         End;
         Global.e = 1;",
        "",
    );
    assert_eq!(global(&o, "a"), "5");
    assert_eq!(global(&o, "b"), "20");
    assert_eq!(global(&o, "c"), "0");
    assert_eq!(global(&o, "e"), "1", "the rule went on after the loop");
    assert!(relies_on(&o, "var.leaver-for"));
    assert_eq!(evidence_of("var.leaver-for"), Evidence::Measured);
}

#[test]
fn a_player_who_stays_keeps_their_variables() {
    let o = leaver(
        "Global.w = Players In Slot(0, Team 1); Global.w.p = 3; Global.a = Array(Global.w.p); Global.b = Array(Event Player.p);",
        "Global.c = Array(Global.w.p);",
    );
    assert_eq!(global(&o, "a"), "{3}");
    assert_eq!(global(&o, "b"), "{0}");
    assert_eq!(global(&o, "c"), "{3}");
}

// Runs 6 and 25 (P3 D4, P9): which handles Entity Exists holds to exist.
#[test]
fn entity_exists_of_destroyed_and_live_kinds() {
    let exists = |make: &str, last: &str, destroy: &str| {
        let o = row(&format!(
            "{make} Global.a = {last}; Global.b = Entity Exists(Global.a);
             {destroy}(Global.a); Global.c = Entity Exists(Global.a);
             Wait(1, Ignore Condition); Global.d = Entity Exists(Global.a);"
        ));
        let r = format!(
            "{} {} {}",
            global(&o, "b"),
            global(&o, "c"),
            global(&o, "d")
        );
        (r, o)
    };
    let (icon, o) = exists(
        "Create Icon(All Players(All Teams), Vector(0, 2, 0), Skull, None, Color(Yellow), True);",
        "Last Created Entity",
        "Destroy Icon",
    );
    assert_eq!(icon, "True False False");
    assert!(relies_on(&o, "entity.exists-destroyed-icon"));
    assert_eq!(
        evidence_of("entity.exists-destroyed-icon"),
        Evidence::Measured
    );
    let (beam, o) = exists(
        "Create Beam Effect(All Players(All Teams), Grapple Beam, Vector(0, 0, 0), Vector(0, 2, 0), Color(Yellow), None);",
        "Last Created Entity",
        "Destroy Effect",
    );
    assert_eq!(beam, "True True True");
    assert!(relies_on(&o, "entity.exists-destroyed"));
    let (text, o) = exists(
        "Create In-World Text(All Players(All Teams), Custom String(\"t\"), Vector(0, 2, 0), 1, Do Not Clip, None, Color(White), Default Visibility);",
        "Last Text ID",
        "Destroy In-World Text",
    );
    assert_eq!(text, "False False False");
    assert!(relies_on(&o, "entity.exists-text"));
    assert!(!relies_on(&o, "entity.exists-text-other"));
    assert_eq!(evidence_of("entity.exists-text"), Evidence::Measured);
    let (_, o) = exists(
        "Create HUD Text(All Players(All Teams), Custom String(\"t\"), Null, Null, Left, 0, Color(White), Color(White), Color(White), None, Default Visibility);",
        "Last Text ID",
        "Destroy HUD Text",
    );
    assert!(relies_on(&o, "entity.exists-text-other"));
    assert_eq!(evidence_of("entity.exists-text-other"), Evidence::Unknown);
}

// Run 6 (P3 D3): a destroy of another kind does nothing, so the object still
// goes when its maker leaves (P4). The simulator used to forget the maker.
// Found by verify/lib's library mode, seed 1040.
#[test]
fn p3_a_wrong_kind_destroy_keeps_the_maker() {
    let gone = |create: &str, last: &str, destroy: &str, count: &str| {
        let o = bots(
            &format!(
                "{VARS}rule(\"joined\") {{ event {{ Player Joined Match; All; All; }}
                    conditions {{ Is Dummy Bot(Event Player) == True; }}
                    actions {{ {create} {destroy}({last}); }} }}
                 rule(\"probe\") {{ event {{ Ongoing - Global; }} actions {{
                    Wait(2, Ignore Condition);
                    Global.a = {count};
                    Create Dummy Bot(Hero(Ana), Team 2, 2, Vector(0, 0, 0), Forward);
                    Wait(2, Ignore Condition);
                    Global.b = {count} - Global.a;
                    Destroy Dummy Bot(Team 2, 2);
                    Wait(1, Ignore Condition);
                    Global.c = {count} - Global.a; }} }}"
            ),
            600,
        );
        (global(&o, "b"), global(&o, "c"))
    };
    let kept_then_gone = ("1".to_string(), "0".to_string());
    assert_eq!(
        gone(
            "Create In-World Text(All Players(All Teams), Custom String(\"t\"), Vector(0, 2, 0), 1, Do Not Clip, None, Color(White), Default Visibility);",
            "Last Text ID",
            "Destroy HUD Text",
            "Text Count",
        ),
        kept_then_gone
    );
    assert_eq!(
        gone(
            "Create Icon(All Players(All Teams), Vector(0, 2, 0), Skull, None, Color(Yellow), True);",
            "Last Created Entity",
            "Destroy Effect",
            "Entity Count",
        ),
        kept_then_gone
    );
}

// What was read is Measured; the same rule beyond it is not.
#[test]
fn readings_are_not_stretched() {
    // Is Alive: Null, a number and a vector were read, an array was not.
    let o = row("Global.a = Is Alive(5);");
    assert!(!relies_on(&o, "world.alive-other"));
    let o = row("Global.b = Array(1, 2); Global.a = Is Alive(Global.b);");
    assert!(relies_on(&o, "world.alive-other"));
    assert_eq!(evidence_of("world.alive-other"), Evidence::Assumed);
    // The ceiling: 10^9 and up were read, nothing between 1e8 and 1e9.
    let o = row("Global.b = 100000000; Global.a = Global.b * 10;");
    assert!(relies_on(&o, "num.overflow"));
    assert!(!relies_on(&o, "num.overflow-between"));
    let o = row("Global.b = 100000000; Global.a = Global.b * 1.5;");
    assert!(relies_on(&o, "num.overflow-between"));
    assert!(!relies_on(&o, "num.overflow"));
    assert_eq!(evidence_of("num.overflow-between"), Evidence::Derived);
    // For Player Variable on a leaver: read in their left rule only.
    let o = leaver(
        "",
        "For Player Variable(Global.bot, p, 0, 5, 1); Global.c += 1; End;",
    );
    assert_eq!(global(&o, "c"), "0");
    assert!(relies_on(&o, "var.leaver-for-other"));
    assert!(!relies_on(&o, "var.leaver-for"));
    assert_eq!(evidence_of("var.leaver-for-other"), Evidence::Assumed);
}

// Run 11 (num-a Q1): a vector plus or minus a number is a number, the
// vector counted as 0; times a number it stays a vector.
#[test]
fn q1_a_vector_plus_or_minus_a_number_is_the_number() {
    let o = row("Global.v = Vector(1, 2, 3);
         Global.a = Array(Global.v + 1, Global.v - 1, 1 + Global.v, Global.v + 0);
         Global.b = Array(Global.v + True, Global.v - True, Global.v * True, Global.v * 2, Global.v + Vector(1, 1, 1));
         Global.w = Global.v; Global.w += 1; Global.c = Array(Global.w);
         Global.w = Global.v; Global.w += True; Global.d = Array(Global.w);
         Global.w = Global.v; Global.w -= True; Global.e = Array(Global.w);");
    assert_eq!(global(&o, "a"), "{1, -1, 1, 0}");
    assert_eq!(global(&o, "b"), "{1, -1, (1, 2, 3), (2, 4, 6), (2, 3, 4)}");
    assert_eq!(global(&o, "c"), "{1}");
    assert_eq!(global(&o, "d"), "{1}");
    assert_eq!(global(&o, "e"), "{-1}");
    assert!(relies_on(&o, "num.vector-plus-number"));
    assert!(!relies_on(&o, "num.vector-plus-other"));
    assert_eq!(evidence_of("num.vector-plus-number"), Evidence::Measured);
}

#[test]
fn q1_the_rows_not_read_are_reported() {
    // A number less a vector, and Null with a vector, were not read.
    for e in ["1 - Global.v", "Global.v + Null"] {
        let o = row(&format!(
            "Global.v = Vector(1, 2, 3); Global.a = Array({e});"
        ));
        assert!(relies_on(&o, "num.vector-plus-other"), "{e}");
    }
    assert_eq!(evidence_of("num.vector-plus-other"), Evidence::Assumed);
}

// Run 11 (num-a Q2): computed powers of ten are held at 1e8: each quotient
// from 10^9 / 10^8 up is 1, and 10^9 and 10^12 are written 100000000.
#[test]
fn q2_a_computed_number_above_1e8_is_held() {
    let o = row("Global.w = Array(Global.one);
         For Global Variable(n, 1, 41, 1); Global.w[Global.n] = Global.w[Global.n - 1] * 10; End;
         Global.a = Array(Global.w[8] / Global.w[7], Global.w[9] / Global.w[8], Global.w[10] / Global.w[9], Global.w[30] / Global.w[29]);
         Global.b = Custom String(\"{0} {1}\", Global.w[9], Global.w[12]);
         Global.c = 0 - Global.w[40];
         Global.d = Array(Global.c / Global.w[40], Global.c < -100000000);");
    assert_eq!(global(&o, "a"), "{10, 1, 1, 1}");
    assert_eq!(global(&o, "b"), "100000000 100000000");
    assert_eq!(global(&o, "d"), "{-1, True}");
    assert!(relies_on(&o, "num.overflow"));
    // The limit itself, between this and N4b of 2026-12-12 (above 1e8,
    // not equal to it), is not settled.
    assert!(relies_on(&o, "num.ceiling-value"));
}

// Run 11 (num-a Q3): the other ends of the arc functions.
#[test]
fn q3_the_arc_functions_outside_their_domain() {
    let o = row("Global.w = 2 * Global.one;
         Global.a = Custom String(\"{0} {1} {2}\",
            (Arcsine In Degrees(Global.one) - 90) * 1000000,
            (Arccosine In Degrees(0 - Global.one) - 180) * 1000000,
            (Arcsine In Degrees(0 - Global.w) + 90) * 1000000);
         Global.b = Custom String(\"{0} {1}\",
            Arccosine In Degrees(Global.w) * 1000000,
            (Arcsine In Radians(Global.w) - 1.5707964) * 1000000);");
    assert_eq!(global(&o, "a"), "-183.11 -167.85 183.11");
    assert_eq!(global(&o, "b"), "184.42 -3.22");
    assert!(relies_on(&o, "num.trig-domain"));
    assert!(!relies_on(&o, "num.trig-ends"));
    let o = row("Global.a = Array(Arccosine In Radians(2), Arcsine In Degrees(-1));");
    assert!(relies_on(&o, "num.trig-ends"));
}

// Run 12 (num-b Q9): the `==` band holds 1e-5 and not 1.2e-5.
#[test]
fn q9_the_equality_band_ends_below_12_millionths() {
    let o = row(
        "Global.a = Array(Global.one + 0.00001 == 1, Global.one + 0.000012 == 1, Global.one + 0.000015 == 1, Global.one + 0.00002 == 1, 1000 * Global.one + 0.002 == 1000);",
    );
    assert_eq!(global(&o, "a"), "{True, False, False, False, False}");
}

// Run 12 (num-b Q14): the ordered rows with a Bool. Together with F1q and
// F1r (2026-12-12), any Bool is below any number.
#[test]
fn q14_a_bool_orders_below_a_number() {
    let o = row("Global.v = True; Global.w = False; Global.n = -1;
         Global.a = Array(Global.w < 0, Global.v < 2, Global.v > 0, Global.w > Global.n);
         Global.b = Array(Global.w >= False, Global.v <= 1, 0 > Global.w);");
    assert_eq!(global(&o, "a"), "{True, True, False, False}");
    assert_eq!(global(&o, "b"), "{True, True, True}");
    assert!(relies_on(&o, "num.order-false"));
    assert!(!relies_on(&o, "num.order-bool"));
    // Unread rows take the same reading, and say so.
    let o = row("Global.v = True; Global.a = Array(Global.v > False, Global.v < 0);");
    assert_eq!(global(&o, "a"), "{True, True}");
    assert!(relies_on(&o, "num.order-bool"));
}

// Run 12 (num-b Q15): a number or a vector is alive and not dead, as Null.
#[test]
fn q15_is_alive_of_a_non_player_reads_as_nulls_does() {
    let o = row("Global.a = Array(Is Alive(5), Is Dead(5), Is Alive(Vector(0, 0, 0)));");
    assert_eq!(global(&o, "a"), "{True, False, True}");
    assert!(relies_on(&o, "world.alive-null"));
}

// Run 15 (arrays Q8): a write at -1 writes element 0; halves round up.
#[test]
fn q8_writes_at_odd_indices() {
    let write = |i: &str| {
        let o = row(&format!(
            "Global.w = Array(10, 20, 30); Global.n = {i}; Global.w[Global.n] = 7; Global.a = Global.w;"
        ));
        (global(&o, "a"), o)
    };
    let (r, o) = write("-1");
    assert_eq!(r, "{7, 20, 30}");
    assert!(relies_on(&o, "array.negative-write"));
    assert!(!relies_on(&o, "array.negative-write-other"));
    assert_eq!(evidence_of("array.negative-write"), Evidence::Measured);
    assert_eq!(write("0.5").0, "{10, 7, 30}");
    assert_eq!(write("1.5").0, "{10, 20, 7}");
    assert_eq!(write("2.5").0, "{10, 20, 30, 7}");
    // Another negative index was not read: it still does nothing.
    let (r, o) = write("-2");
    assert_eq!(r, "{10, 20, 30}");
    assert!(relies_on(&o, "array.negative-write-other"));
    assert_eq!(evidence_of("array.negative-write-other"), Evidence::Unknown);
}

// Run 15 (arrays Q8d): the slice count rounds half up.
#[test]
fn q8d_a_slice_count_rounds_to_the_nearest() {
    let o = row("Global.w = Array(10, 20, 30);
         Global.a = Array Slice(Global.w, 0, 1.5);
         Global.b = Array Slice(Global.w, 0, -1);
         Global.c = Array Slice(Global.w, 0, 0.4);
         Global.d = Array Slice(Global.w, True, True);");
    assert_eq!(global(&o, "a"), "{10, 20}");
    assert_eq!(global(&o, "b"), "{}");
    assert_eq!(global(&o, "c"), "{}");
    assert_eq!(global(&o, "d"), "{20}");
}

// Run 15 (arrays Q12): odd needles of Index Of Array Value.
#[test]
fn q12_index_of_odd_needles() {
    let index = |hay: &str, needle: &str| {
        let o = row(&format!(
            "Global.v = {hay}; Global.w = {needle}; Global.a = Index Of Array Value(Global.v, Global.w);"
        ));
        global(&o, "a")
    };
    assert_eq!(index("Array(Array(1, 2), Array(0))", "Empty Array"), "-1");
    assert_eq!(
        index("Array(Array(Array(5)), Array(1))", "Array(Array(5))"),
        "0"
    );
    assert_eq!(index("Array(Array(Array(1), Array(5)))", "5"), "1");
    assert_eq!(index("Array(Vector(5, 0, 0))", "Array(5, 6)"), "-1");
}

// Run 25 (P9): Heal with healer Null raises no Player Received Healing,
// though health rises; with a host healer it raises one. Run 16 read the
// same in Team Deathmatch.
#[test]
fn p9_a_heal_by_null_raises_no_event() {
    let o = bots(
        &format!(
            "{VARS}rule(\"heard\") {{ event {{ Player Received Healing; All; All; }} actions {{ Global.n += 1; }} }}
             rule(\"probe\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(2, Ignore Condition);
                Global.w = Players In Slot(0, Team 1);
                Set Player Health(Global.w, 100);
                Wait(0.250, Ignore Condition);
                Global.a = Health(Global.w);
                Heal(Global.w, Null, 37);
                Wait(0.250, Ignore Condition);
                Global.b = Health(Global.w) - Global.a; Global.c = Global.n;
                Heal(Global.w, Global.w, 37);
                Wait(0.250, Ignore Condition);
                Global.d = Health(Global.w) - Global.a; Global.e = Global.n; }} }}"
        ),
        400,
    );
    assert_eq!(global(&o, "b"), "37");
    assert_eq!(global(&o, "c"), "0");
    assert_eq!(global(&o, "d"), "74");
    assert_eq!(global(&o, "e"), "1");
    assert!(relies_on(&o, "event.heal-null"));
    assert_eq!(evidence_of("event.heal-null"), Evidence::Measured);
}

// Run 13 (life Q6a): `Has Spawned` of a bot that left reads False a second
// after `Destroy Dummy Bot`; before the leave it read True. In the bot's
// own left rule nothing was read: the simulator gives False there too.
#[test]
fn q6a_a_player_who_left_has_not_spawned() {
    let o = leaver(
        "Global.c = Has Spawned(Event Player);",
        "Global.a = Array(Has Spawned(Global.bot), Is Alive(Global.bot), Is Dead(Global.bot));",
    );
    assert_eq!(global(&o, "made"), "5", "the control: the bot joined");
    assert_eq!(global(&o, "a"), "{False, True, False}");
    assert_eq!(global(&o, "c"), "False");
    assert!(relies_on(&o, "world.spawned-left"));
    assert_eq!(evidence_of("world.spawned-left"), Evidence::Derived);
    // In the match, and of a value that is no player, it stays True.
    let o = bots(
        &format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
                Create Dummy Bot(Hero(Ana), Team 2, 2, Vector(0, 0, 0), Forward);
                Global.bot = Last Created Entity;
                Wait(1, Ignore Condition);
                Kill(Global.bot, Null);
                Wait(0.1, Ignore Condition);
                Global.a = Array(Has Spawned(Global.bot), Is Dead(Global.bot), Has Spawned(Null), Has Spawned(5)); }} }}"
        ),
        200,
    );
    assert_eq!(global(&o, "a"), "{True, True, True, True}");
    assert!(!relies_on(&o, "world.spawned-left"));
}

// `Has Spawned` of a value that is not a player is unmeasured: the
// simulator answers True and records `world.spawned-other`; of a player in
// the match it records neither row.
#[test]
fn has_spawned_of_a_non_player_is_recorded() {
    let run = |arg: &str| {
        bots(
            &format!(
                "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
                    Create Dummy Bot(Hero(Ana), Team 2, 2, Vector(0, 0, 0), Forward);
                    Global.bot = Last Created Entity;
                    Wait(1, Ignore Condition);
                    Global.a = Has Spawned({arg}); }} }}"
            ),
            200,
        )
    };
    let o = run("Global.bot");
    assert_eq!(global(&o, "a"), "True");
    assert!(!relies_on(&o, "world.spawned-other"));
    assert!(!relies_on(&o, "world.spawned-left"));
    for arg in ["Null", "5"] {
        let o = run(arg);
        assert_eq!(global(&o, "a"), "True", "{arg}");
        assert!(relies_on(&o, "world.spawned-other"), "{arg}");
    }
    assert_eq!(evidence_of("world.spawned-other"), Evidence::Assumed);
}

// The argument of `Has Spawned` is now evaluated, to see whether it names a
// leaver, but it is counted as before (not at all): no work count moves.
#[test]
fn has_spawneds_argument_is_not_counted() {
    let counts = |arg: &str| {
        let o = row(&format!(
            "Global.v = Array(1, 2, 3); Global.a = Has Spawned({arg}); Global.b = Has Spawned({arg});"
        ));
        assert_eq!(global(&o, "a"), "True");
        (
            o.cost.actions,
            o.cost.values,
            o.cost.condition_values,
            o.cost.work,
        )
    };
    let bare = counts("Null");
    assert_eq!(
        counts("Value In Array(Global.v, Random Integer(0, 2))"),
        bare
    );
    assert_eq!(counts("Custom String(\"{0}\", Global.v)"), bare);
}
