//! Regression tests for the ledger entries that record measured game
//! behaviour the simulator already followed (the audit of 2026-12-13,
//! section 2). Each test names the entry and its evidence; none of them
//! changes what the simulator does.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn run_cfg(src: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

fn world(ticks: u32) -> Config {
    Config {
        ticks,
        scripted: true,
        event_period: 0,
        ..Config::from_start()
    }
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

const VARS: &str = "variables { global: 0: a 1: b 2: c 3: d 4: e 5: f player: 0: p }\n";

fn run(rules: &str, ticks: u32) -> Outcome {
    run_cfg(&format!("{VARS}{rules}"), &world(ticks))
}

fn ledger(id: &str) -> &'static fidelity::Behaviour {
    fidelity::REGISTRY
        .iter()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("no ledger entry {id}"))
}

#[test]
fn every_new_entry_is_there_with_the_evidence_it_claims() {
    use fidelity::Evidence::{Contradicted, Measured};
    for (id, ev) in [
        ("num.f32", Measured),
        ("num.power-negative-base", Measured),
        ("num.sqrt-negative", Measured),
        ("sched.for-step-zero", Measured),
        ("exec.skip-disabled", Measured),
        ("sched.filter-ends-instance", Measured),
        ("world.press-button", Measured),
        ("event.damage-delay", Measured),
        ("world.hero-select", Contradicted),
        ("entity.left-player", Measured),
        ("world.status-restart", Measured),
        ("entity.pools", Measured),
        ("entity.bot-death-keeps", Measured),
        ("array.append-cap", Measured),
        ("event.kill-null", Measured),
    ] {
        assert_eq!(ledger(id).evidence, ev, "{id}");
    }
}

#[test]
fn i2_a17_i3_numbers_are_32_bit_and_odd_arguments_give_zero() {
    // num.f32 (I2, A16), num.power-negative-base (A17), num.sqrt-negative (I3).
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = 16777216;
            Global.b = Array(Global.a + 1, Raise To Power(-2, 2), Raise To Power(-2, 0), Raise To Power(-2, 1), Raise To Power(0, -1), Square Root(-4));
        } }"#,
        5,
    );
    assert_eq!(global(&o, "b"), "{16777216, 0, 0, 0, 0, 0}");
    assert!(!relied(&o).iter().any(|r| r.starts_with("num.f32")));
}

#[test]
fn a_for_loop_with_step_zero_never_ends() {
    // sched.for-step-zero (IG01 9b F1, hud-std F1 in S05): the body ran
    // on and on; the simulator runs it until the tick's limit stops the run.
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            For Global Variable(a, 0, 10, 0);
                Global.b += 1;
            End;
            Global.c = 1;
        } }"#,
        5,
    );
    assert_eq!(o.stop, Some(Stop::ActionLimit { tick: 0 }));
    assert_eq!(global(&o, "c"), "0");
}

#[test]
fn skip_counts_a_disabled_action() {
    // exec.skip-disabled (P1 in IG01, S05, S09): `Skip(2)` passes the next
    // action and the disabled one.
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Skip(2);
            Global.a = 1;
            disabled Global.b = 1;
            Global.c = 1;
        } }"#,
        5,
    );
    assert_eq!(
        [global(&o, "a"), global(&o, "b"), global(&o, "c")],
        ["0", "0", "1"]
    );
}

#[test]
fn a_hero_filter_ends_a_running_instance_a_condition_does_not() {
    // sched.filter-ends-instance (A22c in IG01 twice and in S12): a looping
    // rule under a hero filter stopped when the player changed hero; the
    // same rule under a condition went on.
    let rules = |header: &str, cond: &str| {
        format!(
            r#"rule("force") {{ event {{ Ongoing - Global; }} actions {{
                Wait(0.5, Ignore Condition);
                Start Forcing Player To Be Hero(Host Player, Hero(Ana));
                Wait(1, Ignore Condition);
                Start Forcing Player To Be Hero(Host Player, Hero(Mercy));
            }} }}
            rule("loop") {{ event {{ Ongoing - Each Player; {header} }} {cond} actions {{
                Global.a += 1;
                Wait(0.1, Ignore Condition);
                Loop;
            }} }}"#
        )
    };
    let filtered = run(&rules("All; Ana;", ""), 400);
    let conditioned = run(
        &rules(
            "All; All;",
            "conditions { Hero Of(Event Player) == Hero(Ana); Event Player == Host Player; }",
        ),
        400,
    );
    let (f, c): (f64, f64) = (
        global(&filtered, "a").parse().unwrap(),
        global(&conditioned, "a").parse().unwrap(),
    );
    assert!(f > 0.0, "the filtered rule ran while the player was Ana");
    assert!(
        c > f,
        "the filter ended the instance ({f}), the condition did not ({c})"
    );
}

#[test]
fn press_button_does_not_hold_the_button() {
    // world.press-button (T9 in S05, S09, S12): `Press Button` starts no
    // `Is Button Held` rule and `Is Button Held` stays false.
    let o = run(
        r#"rule("press") { event { Ongoing - Global; } actions {
            Press Button(Host Player, Button(Interact));
            Wait(0.1, Ignore Condition);
            Global.a = Is Button Held(Host Player, Button(Interact));
        } }
        rule("held") { event { Ongoing - Each Player; All; All; }
            conditions { Is Button Held(Event Player, Button(Interact)) == True; }
            actions { Global.b += 1; } }"#,
        50,
    );
    assert_eq!(global(&o, "a"), "False");
    assert_eq!(global(&o, "b"), "0");
}

#[test]
fn the_damage_event_comes_one_tick_after_damage() {
    // event.damage-delay (T12 in IG01, S09, S12: 0.02 s, one tick is
    // 0.016): the rule for `Player Took Damage` runs the tick after.
    let o = run(
        r#"rule("hit") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Global.a = Total Time Elapsed;
            Damage(Value In Array(All Players(All Teams), 1), Value In Array(All Players(All Teams), 2), 30);
        } }
        rule("took") { event { Player Took Damage; All; All; } actions { Global.b = Total Time Elapsed; } }"#,
        100,
    );
    let (a, b): (f64, f64) = (
        global(&o, "a").parse().unwrap(),
        global(&o, "b").parse().unwrap(),
    );
    assert!((b - a - 0.016).abs() < 0.0051, "{a} {b}");
}

#[test]
fn kill_with_no_killer_makes_the_victim_its_own_attacker() {
    // event.kill-null (T5 in S05, S09, S12).
    let o = run(
        r#"rule("kill") { event { Ongoing - Global; } actions {
            Wait(0.1, Ignore Condition);
            Kill(Value In Array(All Players(All Teams), 1), Null);
        } }
        rule("died") { event { Player Died; All; All; } actions {
            Global.a = Attacker == Event Player;
            Global.b = Attacker == Null;
        } }"#,
        50,
    );
    assert_eq!(global(&o, "a"), "True");
    assert_eq!(global(&o, "b"), "False");
}

#[test]
fn a_player_who_left_does_not_exist_and_is_not_null() {
    // entity.left-player (U14 in S05, S09, B10; F5e in S12): after the
    // bot left, `Entity Exists` was False and `== Null` False.
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Create Dummy Bot(Hero(Ana), Team 1, 5, Vector(0, 0, 0), Vector(0, 0, 1));
            Wait(2, Ignore Condition);
            Global.a = Players In Slot(5, Team 1);
            Destroy Dummy Bot(Team 1, 5);
            Wait(1, Ignore Condition);
            Global.b = Entity Exists(Global.a);
            Global.c = Global.a == Null;
        } }"#,
        300,
    );
    assert_eq!(global(&o, "b"), "False");
    assert_eq!(global(&o, "c"), "False");
}

#[test]
fn appends_keep_one_thousand_elements() {
    // array.append-cap (L4 in IG01): 1,100 appends keep 1,000.
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            For Global Variable(b, 0, 1100, 1);
                Modify Global Variable(a, Append To Array, Global.b);
            End;
            Global.c = Count Of(Global.a);
        } }"#,
        50,
    );
    assert_eq!(global(&o, "c"), "1000");
}

#[test]
fn the_text_pool_counts_texts_not_viewers_and_is_apart_from_the_entities() {
    // entity.pools (pools.ow E1a, E1b, E2b, E3a, S12): one text for every
    // player counts 1; 128 texts and 128 effects fit together; a slot
    // freed at the cap is reusable in the same tick, with a new id.
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(0.1, Ignore Condition);
            Global.a = Text Count;
            Create HUD Text(All Players(All Teams), Custom String("x"), Null, Null, Left, 1, Color(White), Color(White), Color(White), None, Default Visibility);
            Global.b = Text Count - Global.a;
            For Global Variable(c, 0, 130, 1);
                Create Effect(All Players(All Teams), Sphere, Color(Blue), Vector(0, 0, 0), 1, None);
            End;
            Global.d = Entity Count;
            Global.e = Text Count;
            Destroy Effect(Last Created Entity);
            Create Effect(All Players(All Teams), Sphere, Color(Blue), Vector(0, 0, 0), 1, None);
            Global.f = Entity Count;
        } }"#,
        50,
    );
    assert_eq!(global(&o, "b"), "1");
    assert_eq!(global(&o, "d"), "128");
    assert_eq!(global(&o, "e"), "1");
}

#[test]
fn a_bots_death_removes_none_of_its_entities() {
    // entity.bot-death-keeps (pools.ow E5b, E5c, S12): killing the bot, and
    // its respawn, left every text and entity its rules made.
    let o = run(
        r#"rule("own") { event { Ongoing - Each Player; All; All; }
            conditions { Is Dummy Bot(Event Player) == True; }
            actions {
                Create Effect(All Players(All Teams), Ring, Color(Yellow), Position Of(Event Player), 1.5, Visible To Position and Radius);
                Create HUD Text(All Players(All Teams), Custom String("E5"), Null, Null, Right, 90, Color(White), Color(White), Color(White), None, Default Visibility);
            } }
        rule("r") { event { Ongoing - Global; } actions {
            Create Dummy Bot(Hero(Ana), Team 1, 5, Vector(0, 0, 0), Vector(0, 0, 1));
            Wait(2, Ignore Condition);
            Global.a = Entity Count;
            Global.b = Text Count;
            Kill(Players In Slot(5, Team 1), Null);
            Wait(1, Ignore Condition);
            Global.c = Entity Count;
            Global.d = Text Count;
        } }"#,
        300,
    );
    assert_eq!(global(&o, "a"), global(&o, "c"));
    assert_eq!(global(&o, "b"), global(&o, "d"));
    assert_ne!(global(&o, "a"), "0");
}

#[test]
fn a_status_issued_again_restarts_its_duration() {
    // world.status-restart (A24a in IG01 and S12): rooted at 2.5 s after a
    // re-issue at 1.5 s of 2. `Set Status` is a recorded ignored action in
    // the simulator; where its held value follows, a re-issue restarts it.
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(0.1, Ignore Condition);
            Set Status(Host Player, Null, Rooted, 2);
            Wait(1.5, Ignore Condition);
            Set Status(Host Player, Null, Rooted, 2);
            Wait(1, Ignore Condition);
            Global.a = Has Status(Host Player, Rooted);
        } }"#,
        400,
    );
    assert_eq!(global(&o, "a"), "True");
    assert!(relied(&o).iter().any(|r| r == "ignored:set_status"));
}
