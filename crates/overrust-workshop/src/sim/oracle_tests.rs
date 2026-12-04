//! Stand-ins that hold (`oracle.rs`): a static value keeps its draw for
//! the run, a slow one for about 5 seconds, a per-tick one changes every
//! tick; list stand-ins keep a list's shape.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

/// Runs `actions` once in a global rule; the globals a to d after it.
fn run(actions: &str, ticks: u32) -> Vec<String> {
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
        "Global.a = Current Map; Wait(3, Ignore Condition); Global.b = Current Map == Global.a;
         Global.c = Direction From Angles(30, 10) == Direction From Angles(30, 10);",
        400,
    );
    assert_eq!(&g[1..3], ["True", "True"]);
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

#[test]
fn hero_lists_hold_heroes() {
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
    // Every hero once, the roles a split of them.
    assert_eq!(g[0], heroes.to_string());
    assert_eq!(g[1], heroes.to_string());
    assert_eq!(&g[2..], ["0", "True"]);
}

#[test]
fn other_lists_hold_one_to_eight_elements() {
    let g = run(
        "Global.a = Count Of(Spawn Points(Team 1));
         Global.b = Count Of(Spawn Points(Team 1)) == Count Of(Spawn Points(Team 1));",
        10,
    );
    let n: u32 = g[0].parse().unwrap();
    assert!((1..=8).contains(&n), "{n}");
    assert_eq!(g[1], "True");
}
