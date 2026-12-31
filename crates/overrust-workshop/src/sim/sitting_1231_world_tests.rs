//! The readings of the sittings of 2026-12-31 on health (e21, e29, e30,
//! each equal in its two runs): what the damage and healing settings do to
//! the `Damage` and `Heal` actions, how a `Heal` gives less after damage
//! from the other team, and `Set Player Health`. `a` is an Ana of the
//! host's team; `e`, `s` and `r` are an Ana, a Soldier: 76 and a Reinhardt
//! of the other.

use super::*;
use crate::parse::parse_workshop;

/// Runs `body` with the four bots there; gives `Global.res` as text, and
/// what the run relied on.
fn play(body: &str) -> (String, Vec<String>) {
    let text = format!(
        "variables {{ global: 0: res 1: a 2: e 3: s 4: r 5: h 6: got }}
        rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
            Wait(1, Ignore Condition);
            Create Dummy Bot(Hero(Ana), Team Of(Host Player), 1, Vector(3, 0, 0), Vector(0, 0, 1));
            Global.a = Last Created Entity;
            Create Dummy Bot(Hero(Ana), Opposite Team Of(Team Of(Host Player)), 1, Vector(-3, 0, 0), Vector(0, 0, 1));
            Global.e = Last Created Entity;
            Create Dummy Bot(Hero(Soldier: 76), Opposite Team Of(Team Of(Host Player)), 2, Vector(-3, 0, 3), Vector(0, 0, 1));
            Global.s = Last Created Entity;
            Create Dummy Bot(Hero(Reinhardt), Opposite Team Of(Team Of(Host Player)), 3, Vector(-3, 0, -3), Vector(0, 0, 1));
            Global.r = Last Created Entity;
            Wait(0.1, Ignore Condition);
            {body}
        }} }}
        rule(\"got\") {{ event {{ Player Received Healing; All; All; }} actions {{
            Global.got = Event Healing;
        }} }}"
    );
    let mut d = overrust_syntax::Diagnostics::new();
    let p = parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 900,
        // The host alone, as in the sitting: the bots take free slots.
        players: vec![SimPlayer::new(0, 1, 0, [0.0; 3])],
        death_period: 0,
        scripted: true,
        event_period: 0,
        ..Config::from_start()
    };
    let o = simulate(&p, &cfg);
    let res = (o.globals.iter())
        .find(|(n, _)| n == "res")
        .map(|(_, v)| v.to_string())
        .unwrap_or_default();
    let ids = (o.reliance.items.iter())
        .map(fidelity::Relied::id)
        .collect();
    (res, ids)
}

/// Points `who` regains from `Heal(who, healer, 20)`, `wait` seconds and
/// the test's own 0.05 s after `Damage(who, by, amount)`.
fn healed(set: &str, [who, by, healer]: [&str; 3], amount: u32, wait: f64) -> (f64, Vec<String>) {
    let (res, ids) = play(&format!(
        "{set} Damage({who}, {by}, {amount}); Wait({wait}, Ignore Condition); \
         Wait(0.05, Ignore Condition); Global.h = Health({who}); Heal({who}, {healer}, 20); \
         Wait(0.1, Ignore Condition); Global.res = Health({who}) - Global.h;"
    ));
    let n = res.parse().unwrap_or_else(|_| panic!("{res}"));
    (n, ids)
}

const A: &str = "Global.a";
const E: &str = "Global.e";
const S: &str = "Global.s";
const R: &str = "Global.r";
const HOST: &str = "Host Player";

#[test]
fn healing_received_multiplies_a_heal_and_healing_dealt_does_not() {
    let received = |n: u32| format!("Set Healing Received(Global.a, {n});");
    let dealt = |n: u32| format!("Set Healing Dealt(Host Player, {n});");
    for (row, set, healer, want) in [
        ("M0", String::new(), HOST, 20.0),
        ("M1", received(200), HOST, 40.0),
        ("M2", received(50), HOST, 10.0),
        ("M3", received(0), HOST, 0.0),
        ("M4", dealt(200), HOST, 20.0),
        ("M5", dealt(50), HOST, 20.0),
        ("M6", dealt(200) + &received(200), HOST, 40.0),
        ("M7", dealt(200), "Null", 20.0),
        ("M8", received(200), "Null", 40.0),
    ] {
        let (n, ids) = healed(&set, [A, "Null", healer], 120, 0.05);
        assert!((n - want).abs() < 1e-6, "{row}: {n}");
        let named = ids.iter().any(|i| i == "world.healing-modifiers");
        // M7: the setting is on the host, who is not the healer.
        assert_eq!(named, !matches!(row, "M0" | "M7"), "{row}: {ids:?}");
    }
}

#[test]
fn a_heal_gives_less_after_damage_from_the_other_team() {
    let twice = "Set Healing Received(Global.e, 200);";
    for (row, set, who, amount, wait, want) in [
        ("M13", "", [E, HOST, HOST], 120, 0.05, 14.0),
        ("M14", twice, [E, HOST, HOST], 120, 0.05, 28.0),
        ("Q0", "", [A, "Null", "Null"], 60, 0.05, 20.0),
        ("Q1", "", [A, HOST, "Null"], 60, 0.05, 20.0),
        ("Q2", "", [A, E, "Null"], 60, 0.05, 14.0),
        ("Q3", "", [A, S, "Null"], 60, 0.05, 14.0),
        ("Q4", "", [A, R, "Null"], 60, 0.05, 14.0),
        ("Q5", "", [E, S, "Null"], 60, 0.05, 20.0),
        ("Q6", "", [S, HOST, "Null"], 60, 0.05, 14.0),
        ("Q7", "", [R, HOST, "Null"], 60, 0.05, 17.0),
        ("D1", "", [E, HOST, "Null"], 60, 1.0, 14.0),
        ("D2", "", [E, HOST, "Null"], 60, 2.0, 14.0),
        ("D3", "", [E, HOST, "Null"], 60, 3.0, 20.0),
        ("D4", "", [E, HOST, "Null"], 60, 4.0, 20.0),
    ] {
        let (n, ids) = healed(set, who, amount, wait);
        assert!((n - want).abs() < 1e-6, "{row}: {n}");
        let has = |id: &str| ids.iter().any(|i| i == id);
        assert_eq!(has("world.heal-amount"), want % 20.0 != 0.0, "{row}");
        assert!(!has("world.heal-amount-other"), "{row}");
    }
    // Q8: hurt for 1 point only, at 100.
    let low = "Set Player Health(Global.e, 100);";
    let (n, _) = healed(low, [E, HOST, "Null"], 1, 0.05);
    assert!((n - 14.0).abs() < 1e-6, "Q8: {n}");
}

#[test]
fn what_was_not_read_of_the_reduction_is_marked_assumed() {
    // Between 2 and 3 s after the damage: when it ends was not read.
    for (wait, want) in [(2.3, 14.0), (2.7, 20.0)] {
        let (n, ids) = healed("", [E, HOST, "Null"], 60, wait);
        assert!((n - want).abs() < 1e-6, "{wait}: {n}");
        assert!(ids.iter().any(|i| i == "world.heal-amount-other"), "{wait}");
    }
    // Reinhardt was read 0.1 s after the damage only.
    for (wait, want) in [(1.0, 17.0), (3.0, 20.0)] {
        let (n, ids) = healed("", [R, HOST, "Null"], 60, wait);
        assert!((n - want).abs() < 1e-6, "Reinhardt {wait}: {n}");
        assert!(ids.iter().any(|i| i == "world.heal-amount-other"), "{wait}");
    }
    // A hero changed, or a player respawned, since the damage.
    for (between, want) in [
        (
            "Start Forcing Player To Be Hero(Global.e, Hero(Reinhardt));",
            "17",
        ),
        (
            "Kill(Global.e, Null); Wait(0.05, Ignore Condition); Respawn(Global.e);",
            "14",
        ),
    ] {
        let (res, ids) = play(&format!(
            "Damage(Global.e, Host Player, 60); Wait(0.05, Ignore Condition); {between} \
             Damage(Global.e, Null, 60); Wait(0.05, Ignore Condition); Global.h = Health(Global.e); \
             Heal(Global.e, Null, 20); Wait(0.05, Ignore Condition); \
             Global.res = Health(Global.e) - Global.h;"
        ));
        assert_eq!(res, want, "{between}");
        assert!(
            ids.iter().any(|i| i == "world.heal-amount-other"),
            "{ids:?}"
        );
    }
    // A hero not read.
    let genji = "Start Forcing Player To Be Hero(Global.e, Hero(Genji));";
    let (n, ids) = healed(genji, [E, HOST, "Null"], 60, 0.05);
    assert!((n - 14.0).abs() < 1e-6, "{n}");
    assert!(
        ids.iter().any(|i| i == "world.heal-amount-other"),
        "{ids:?}"
    );
}

#[test]
fn the_healing_event_carries_what_was_healed() {
    let (res, _) = play(
        "Damage(Global.e, Host Player, 60); Wait(0.1, Ignore Condition); \
         Heal(Global.e, Host Player, 20); Wait(0.1, Ignore Condition); Global.res = Global.got;",
    );
    assert_eq!(res, "14");
}

#[test]
fn damage_dealt_and_received_multiply() {
    for (row, set, want) in [
        ("D0", "", "20"),
        ("D1", "Set Damage Dealt(Host Player, 200);", "40"),
        ("D2", "Set Damage Received(Global.e, 50);", "10"),
        (
            "D3",
            "Set Damage Dealt(Host Player, 200); Set Damage Received(Global.e, 200);",
            "80",
        ),
    ] {
        let (res, _) = play(&format!(
            "{set} Damage(Global.e, Host Player, 20); Wait(0.05, Ignore Condition); \
             Global.res = Max Health(Global.e) - Health(Global.e);"
        ));
        assert_eq!(res, want, "{row}");
    }
}

#[test]
fn set_player_health_keeps_a_player_alive_and_does_not_revive() {
    // S1: twice the maximum is the maximum.
    let (res, _) = play(
        "Set Player Health(Global.a, Max Health(Global.a) * 2); Wait(0.05, Ignore Condition); \
         Global.res = Health(Global.a) / Max Health(Global.a) * 100;",
    );
    assert_eq!(res, "100", "S1");
    let text = |p: &str| {
        format!(
            "Global.res = Custom String(\"{{0}} / {{1}}\", If-Then-Else(Is Alive({p}), 1, 0), Health({p}));"
        )
    };
    let (res, ids) = play(&format!(
        "Set Player Health(Global.a, 0); Wait(0.1, Ignore Condition); {}",
        text(A)
    ));
    assert_eq!(res.trim_matches('"'), "1 / 1", "S2");
    assert!(ids.iter().any(|i| i == "world.set-health"), "{ids:?}");
    let (res, _) = play(&format!(
        "Kill(Global.e, Null); Wait(0.1, Ignore Condition); Set Player Health(Global.e, 100); \
         Wait(0.1, Ignore Condition); {}",
        text(E)
    ));
    assert_eq!(res.trim_matches('"'), "0 / 0", "S3");
}

/// Seconds from a `Kill` of `Global.a` until it is alive again, rounded.
fn respawned_after(set: &str) -> String {
    let (res, ids) = play(&format!(
        "{set} Wait(1, Ignore Condition); Kill(Global.a, Null); Global.h = Total Time Elapsed; \
         Wait(0.1, Ignore Condition); Wait Until(Is Alive(Global.a), 20); \
         Global.res = Round To Integer((Total Time Elapsed - Global.h) * 1000, To Nearest);"
    ));
    assert!(
        ids.iter().any(|i| i.starts_with("world.respawn-")),
        "{ids:?}"
    );
    res
}

#[test]
fn a_player_respawns_when_the_game_does() {
    for (row, set, want) in [
        ("B0", "", "10096"),
        ("B1", "Set Respawn Max Time(Global.a, 1);", "2032"),
        ("B2", "Set Respawn Max Time(Global.a, 6);", "4032"),
    ] {
        assert_eq!(respawned_after(set), want, "{row}");
    }
}

#[test]
fn disabled_respawning_holds_a_player_until_enabled() {
    // B3 and B4. The game took 2,096 ms from the enabling; here 2,032 is
    // the delay, 64 ms less.
    let (res, _) = play(
        "Set Respawn Max Time(Global.a, 3); Wait(1, Ignore Condition); Kill(Global.a, Null); \
         Wait(0.1, Ignore Condition); Disable Built-In Game Mode Respawning(Global.a); \
         Wait(5, Ignore Condition); Global.got = Is Alive(Global.a); Global.h = Total Time Elapsed; \
         Enable Built-In Game Mode Respawning(Global.a); Wait Until(Is Alive(Global.a), 20); \
         Global.res = Array(Global.got, Total Time Elapsed - Global.h > 2, Total Time Elapsed - Global.h < 2.1);",
    );
    assert_eq!(res, "{False, True, True}");
}

/// Runs two damages of `Global.e` in one tick and a rule `took` on them;
/// gives what the rule logged.
fn two_damages(took: &str) -> String {
    let text = format!(
        "variables {{ global: 0: log 1: e 2: t0 3: at }}
        rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
            Wait(1, Ignore Condition); Global.log = Empty Array; Global.at = Empty Array;
            Create Dummy Bot(Hero(Ana), Opposite Team Of(Team Of(Host Player)), 1, Vector(-3, 0, 0), Vector(0, 0, 1));
            Global.e = Last Created Entity; Wait(0.1, Ignore Condition);
            Global.t0 = Total Time Elapsed;
            Damage(Global.e, Host Player, 5); Damage(Global.e, Host Player, 6);
            Wait(0.3, Ignore Condition);
            Global.log = Array(Global.log, Global.at);
        }} }}
        rule(\"took\") {{ event {{ Player Took Damage; All; All; }} actions {{ {took} }} }}"
    );
    let mut d = overrust_syntax::Diagnostics::new();
    let p = parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 200,
        players: vec![SimPlayer::new(0, 1, 0, [0.0; 3])],
        death_period: 0,
        scripted: true,
        event_period: 0,
        ..Config::from_start()
    };
    let o = simulate(&p, &cfg);
    (o.globals.iter())
        .find(|(n, _)| n == "log")
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

#[test]
fn two_events_of_one_kind_run_a_rule_twice_in_one_tick() {
    let log = "Modify Global Variable(log, Append To Array, Event Damage); \
        Modify Global Variable(at, Append To Array, Round To Integer((Total Time Elapsed - Global.t0) * 1000, To Nearest));";
    // E1: 5 and 6, both 16 ms after.
    assert_eq!(two_damages(log), "{{5, 6}, {16, 16}}");
    // T13: a run that waits drops the second.
    assert_eq!(
        two_damages(&format!("{log} Wait(0.1, Ignore Condition);")),
        "{{5}, {16}}"
    );
    // A second event whose condition is false after the first starts nothing.
    assert_eq!(
        two_damages(&format!("Abort If(Count Of(Global.log) > 0); {log}")),
        "{{5}, {16}}"
    );
}

/// The numbers `rules` appended to `Global.log`; `{n}` stands for
/// appending n, and the rule `main` turns `Global.go` on after a wait.
fn order_of(main: &str, rules: &str) -> String {
    let mut text = format!(
        "variables {{ global: 0: log 1: go }} subroutines {{ 0: sub 1: two 2: three }}
        rule(\"main\") {{ event {{ Ongoing - Global; }} actions {{ Wait(2, Ignore Condition); Global.log = Empty Array; {main} }} }} {rules}"
    );
    for n in 0..10 {
        let to = format!("Modify Global Variable(log, Append To Array, {n});");
        text = text.replace(&format!("[{n}]"), &to);
    }
    let mut d = overrust_syntax::Diagnostics::new();
    let p = parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 300,
        players: vec![SimPlayer::new(0, 1, 0, [0.0; 3])],
        death_period: 0,
        scripted: true,
        event_period: 0,
        ..Config::from_start()
    };
    let o = simulate(&p, &cfg);
    (o.globals.iter())
        .find(|(n, _)| n == "log")
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

#[test]
fn a_started_rule_runs_right_after_the_turn_that_started_it() {
    let sub = "rule(\"sub\") { event { Subroutine; sub; } actions { [6] } }";
    let global = "rule(\"g\") { event { Ongoing - Global; } conditions { Global.go == True; } actions { [4] } }";
    // R0, less its player rule (`sched.order-mixed`).
    let main =
        "Global.go = True; [1] Start Rule(sub, Do Nothing); [2] Wait(0.016, Ignore Condition); [3]";
    assert_eq!(
        order_of(main, &format!("{sub} {global}")),
        "{1, 2, 6, 4, 3}"
    );
    // Its place in the list does not matter here (not read).
    assert_eq!(
        order_of(main, &format!("{global} {sub}")),
        "{1, 2, 6, 4, 3}"
    );
}

#[test]
fn a_started_rule_begun_again_costs_no_waiting_one_its_turn() {
    // `sub`, `two` and `three` wait side by side. `two`, going on, starts
    // `sub` again, which ends at once; `three` still goes on in that tick,
    // before the global rule's condition is seen in the next.
    let rules = "rule(\"sub\") { event { Subroutine; sub; } actions { [6] Abort If(Global.go); Wait(1, Ignore Condition); [7] } }
        rule(\"two\") { event { Subroutine; two; } actions { [5] Wait(0.1, Ignore Condition); Global.go = True; Start Rule(sub, Restart Rule); [8] } }
        rule(\"three\") { event { Subroutine; three; } actions { [2] Wait(0.1, Ignore Condition); [3] } }
        rule(\"g\") { event { Ongoing - Global; } conditions { Global.go == True; } actions { [4] } }";
    let main =
        "Start Rule(sub, Do Nothing); Start Rule(two, Do Nothing); Start Rule(three, Do Nothing);";
    assert_eq!(order_of(main, rules), "{6, 5, 2, 8, 6, 3, 4}");
}
