//! Stand-ins that hold (`oracle.rs`): a static value keeps its draw for
//! the run, a per-player one until an action sets it, a slow one for about
//! 5 seconds, a per-tick one changes every tick; the phases are false while
//! the game is in progress; list stand-ins keep a list's shape (assumed).

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

/// Runs `actions` once in a global rule; the globals a to d after it.
fn run(actions: &str, ticks: u32) -> Vec<String> {
    run_with(actions, ticks, Config::default().players)
}

/// As [`run`], with these players.
fn run_with(actions: &str, ticks: u32, players: Vec<SimPlayer>) -> Vec<String> {
    let src = format!(
        "variables {{ global: 0: a 1: b 2: c 3: d }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}"
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let o = simulate(
        &p,
        &Config {
            ticks,
            players,
            ..Config::default()
        },
    );
    ["a", "b", "c", "d"]
        .iter()
        .map(|n| {
            o.globals
                .iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| v.to_string())
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn a_static_value_holds_for_the_run() {
    let g = run(
        "Global.a = Current Map; Global.d = Direction From Angles(30, 10);
         Wait(3, Ignore Condition); Global.b = Current Map == Global.a;
         Global.c = Direction From Angles(30, 10) == Global.d;",
        400,
    );
    assert_eq!(&g[1..3], ["True", "True"]);
}

#[test]
fn a_per_player_value_holds_for_the_player_and_hero_until_an_action_sets_it() {
    let g = run(
        "Global.a = Max Ammo(Value In Array(All Players(All Teams), 0), 0);
         Wait(3, Ignore Condition);
         Global.b = Max Ammo(Value In Array(All Players(All Teams), 0), 0) == Global.a;
         Global.c = Max Ammo(Value In Array(All Players(All Teams), 1), 0) != Global.a;
         Set Max Ammo(Value In Array(All Players(All Teams), 0), 0, 12);
         Global.d = Max Ammo(Value In Array(All Players(All Teams), 0), 0) != Global.a;",
        400,
    );
    // Holds; another player draws apart; a setter draws again.
    assert_eq!(&g[1..], ["True", "True", "True"]);
}

#[test]
fn a_per_player_value_is_drawn_for_the_hero_played() {
    let read = "Global.a = Max Health Of Type(Value In Array(All Players(All Teams), 0), Health);";
    let mut players = Config::default().players;
    let first = run_with(read, 10, players.clone())[0].clone();
    assert_eq!(run_with(read, 10, players.clone())[0], first);
    players[0].hero = 7;
    assert_ne!(run_with(read, 10, players)[0], first);
}

#[test]
fn allowed_heroes_are_every_hero_until_set() {
    let g = run(
        "Global.a = Count Of(Allowed Heroes(Value In Array(All Players(All Teams), 0)));
         Global.b = Count Of(All Heroes);
         Set Player Allowed Heroes(Value In Array(All Players(All Teams), 0), Hero(Ana));
         Global.c = Count Of(Allowed Heroes(Value In Array(All Players(All Teams), 0)));
         Global.d = Count Of(Allowed Heroes(Value In Array(All Players(All Teams), 1))) == Global.b;",
        10,
    );
    assert_eq!(g[0], g[1]);
    let set: u32 = g[2].parse().unwrap();
    assert!(set >= 1, "{set}");
    assert_eq!(g[3], "True");
}

#[test]
fn the_phases_are_false_while_the_game_is_in_progress() {
    let g = run(
        "Global.a = Is Game In Progress;
         Global.b = Is Between Rounds || Is In Setup || Is Assembling Heroes;
         Global.c = Is Waiting For Players || Is Match Complete;
         Wait(10, Ignore Condition);
         Global.d = Is Between Rounds;",
        900,
    );
    assert_eq!(g, ["True", "False", "False", "False"]);
}

#[test]
fn a_per_tick_value_changes_from_tick_to_tick() {
    let g = run(
        "Global.a = Eye Position(Value In Array(All Players(All Teams), 0));
         Wait(0.016, Ignore Condition);
         Global.b = Eye Position(Value In Array(All Players(All Teams), 0)) != Global.a;",
        100,
    );
    assert_eq!(g[1], "True");
}

#[test]
fn a_slow_value_holds_for_seconds_then_is_drawn_again() {
    let g = run(
        "Global.a = Match Round; Wait(1, Ignore Condition); Global.b = Match Round == Global.a;
         Wait(10, Ignore Condition); Global.c = Match Round != Global.a;",
        900,
    );
    assert_eq!(&g[1..3], ["True", "True"]);
}

#[test]
fn a_static_value_given_a_player_for_a_position_is_drawn_per_tick() {
    // The hash sees the player, not where the player stands.
    let g = run(
        "Global.a = Nearest Walkable Position(Value In Array(All Players(All Teams), 0));
         Wait(0.016, Ignore Condition);
         Global.b = Nearest Walkable Position(Value In Array(All Players(All Teams), 0)) != Global.a;
         Global.c = Nearest Walkable Position(Vector(1, 2, 3));
         Wait(0.016, Ignore Condition);
         Global.d = Nearest Walkable Position(Vector(1, 2, 3)) == Global.c;",
        100,
    );
    assert_eq!(g[1], "True");
    assert_eq!(g[3], "True");
}

/// The shapes are assumptions (`oracle::list`), not game facts.
#[test]
fn hero_lists_hold_heroes_by_assumption() {
    let heroes = catalog()
        .enum_(catalog().enum_by_name("Hero").unwrap())
        .variants
        .len();
    let g = run(
        "Global.a = Count Of(All Heroes);
         Global.b = Count Of(All Tank Heroes) + Count Of(All Damage Heroes) + Count Of(All Support Heroes);
         Global.c = Count Of(Filtered Array(All Tank Heroes, Array Contains(All Damage Heroes, Current Array Element)));
         Global.d = Array Contains(All Heroes, First Of(All Support Heroes));",
        10,
    );
    // Every hero once, the roles an assumed split of them.
    assert_eq!(g[0], heroes.to_string());
    assert_eq!(g[1], heroes.to_string());
    assert_eq!(&g[2..], ["0", "True"]);
    let counts = run(
        "Global.a = Count Of(All Tank Heroes); Global.b = Count Of(All Damage Heroes);
         Global.c = Count Of(All Support Heroes);",
        10,
    );
    for c in &counts[..3] {
        assert!(c.parse::<u32>().unwrap() > 0, "{counts:?}");
    }
}

#[test]
fn other_lists_hold_one_to_eight_elements_by_assumption() {
    let g = run(
        "Global.a = Count Of(Spawn Points(Team 1));
         Global.b = Count Of(Spawn Points(Team 1)) == Count Of(Spawn Points(Team 1));",
        10,
    );
    let n: u32 = g[0].parse().unwrap();
    assert!((1..=8).contains(&n), "{n}");
    assert_eq!(g[1], "True");
}
