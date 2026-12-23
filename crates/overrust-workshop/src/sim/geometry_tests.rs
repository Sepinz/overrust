//! The geometry values computed from documentation (S2): `Angle Between
//! Vectors`, `Angle Difference`, `Closest Player To`, `Farthest Player
//! From` and `Players Within Radius`. What the documentation leaves open
//! is recorded only when it decides the result.
//!
//! The default world's players stand at (10, 0, -7) and (13, 0, -2) in
//! Team 1, (20, 0, -7) and (23, 0, -2) in Team 2.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn run_cfg(src: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

/// Runs `actions` once in a global rule, from the tick after its first
/// pass (which sees no player, `s1-init-order`); the globals a to d after
/// it.
fn run_with(actions: &str, cfg: &Config) -> (Vec<String>, Outcome) {
    let src = format!(
        "variables {{ global: 0: a 1: b 2: c 3: d }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.016, Ignore Condition); {actions} }} }}"
    );
    let o = run_cfg(&src, cfg);
    let g = ["a", "b", "c", "d"]
        .iter()
        .map(|n| {
            o.globals
                .iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| v.to_string())
                .unwrap_or_default()
        })
        .collect();
    (g, o)
}

fn run(actions: &str) -> (Vec<String>, Outcome) {
    run_with(
        actions,
        &Config {
            ticks: 10,
            ..Config::from_start()
        },
    )
}

/// What a run relied on, but for the order of player lists: these tests
/// name players by their place in `All Players` (`reliance_tests.rs` tests
/// that entry).
fn relied(o: &Outcome) -> Vec<String> {
    o.reliance
        .items
        .iter()
        .map(fidelity::Relied::id)
        .filter(|id| id != "world.player-order")
        .collect()
}

#[test]
fn angles_follow_the_documentation() {
    let (g, o) = run(
        "Global.a = Angle Between Vectors(Vector(1, 0, 0), Vector(0, 0, 2));
        Global.b = Angle Between Vectors(Vector(2, 0, 0), Vector(-1, 0, 0));
        Global.c = Angle Difference(350, 10);
        Global.d = Angle Difference(10, 350);",
    );
    assert_eq!(g, ["90", "180", "20", "-20"]);
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn a_zero_vector_and_a_half_turn_are_recorded() {
    let (g, o) = run("Global.a = Angle Between Vectors(Vector(0, 0, 0), Vector(0, 0, 1));");
    assert_eq!(g[0], "90");
    assert_eq!(relied(&o), ["geom.zero-vector"]);
    let (g, o) = run(
        "Global.a = Angle Difference(0, 180); Global.b = Angle Difference(0, -180);
        Global.c = Angle Difference(90, -90);",
    );
    assert_eq!(&g[..3], ["180", "180", "180"]);
    assert_eq!(relied(&o), ["geom.half-turn"]);
}

#[test]
fn closest_and_farthest_players_by_distance() {
    let (g, o) = run(
        "Global.a = Closest Player To(Vector(12, 0, -3), All Teams) == Value In Array(All Players(All Teams), 1);
        Global.b = Farthest Player From(Vector(10, 0, -7), Team 1) == Value In Array(All Players(All Teams), 1);
        Global.c = Closest Player To(Vector(0, 0, 0), Team 2) == Value In Array(All Players(All Teams), 2);
        Global.d = Farthest Player From(Vector(10, 0, -7), All Teams) == Value In Array(All Players(All Teams), 3);",
    );
    assert_eq!(g, ["True", "True", "True", "True"]);
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn a_tie_is_recorded_a_dead_player_or_no_player_is_measured() {
    // Halfway between the second and third players: a tie, to the first.
    let (g, o) = run(
        "Global.a = Closest Player To(Vector(16.5, 0, -4.5), All Teams) == Value In Array(All Players(All Teams), 1);",
    );
    assert_eq!(g[0], "True");
    assert_eq!(relied(&o), ["world.nearest-player"]);
    // A dead player counts (geometry.ow G6): measured, not recorded.
    let (g, o) = run("Kill(Value In Array(All Players(All Teams), 1), Null);
        Global.a = Closest Player To(Vector(13, 0, -2), All Teams) == Value In Array(All Players(All Teams), 1);");
    assert_eq!(g[0], "True");
    assert_eq!(relied(&o), Vec::<String>::new());
    let mut cfg = Config {
        ticks: 10,
        ..Config::from_start()
    };
    cfg.players.retain(|p| p.team == 1);
    let (g, o) = run_with(
        "Global.a = Closest Player To(Vector(0, 0, 0), Team 2) == Null;",
        &cfg,
    );
    // An empty team gives null (G7): measured.
    assert_eq!(g[0], "True");
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn players_within_radius_without_a_line_of_sight_check() {
    let (g, o) = run(
        "Global.a = Count Of(Players Within Radius(Vector(10, 0, -7), 6, All Teams, Off));
        Global.b = Count Of(Players Within Radius(Vector(10, 0, -7), 6, Team 2, Off));
        Global.c = Count Of(Players Within Radius(Vector(16, 0, -5), 100, All Teams, Off));",
    );
    assert_eq!(&g[..3], ["2", "0", "4"]);
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn the_radius_band_is_recorded_a_dead_player_is_measured() {
    // A player exactly at the radius is not within it (geometry.ow G5,
    // 2026-12-09); one within the band of it is recorded.
    let (g, o) =
        run("Global.a = Count Of(Players Within Radius(Vector(10, 0, -7), 0, All Teams, Off));");
    assert_eq!(g[0], "0");
    assert_eq!(relied(&o), Vec::<String>::new());
    let (g, o) = run(
        "Global.a = Count Of(Players Within Radius(Vector(11, 0, -7), 1.0005, All Teams, Off));
        Global.b = Count Of(Players Within Radius(Vector(11, 0, -7), 1, All Teams, Off));",
    );
    assert_eq!(&g[..2], ["1", "0"]);
    assert_eq!(relied(&o), ["world.within-radius"]);
    let (g, o) = run("Kill(Value In Array(All Players(All Teams), 0), Null);
        Global.a = Count Of(Players Within Radius(Vector(10, 0, -7), 1, All Teams, Off));");
    // A dead player counts (geometry.ow G6).
    assert_eq!(g[0], "1");
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn a_line_of_sight_check_stays_with_the_oracle() {
    let (_, o) = run(
        "Global.a = Count Of(Players Within Radius(Vector(10, 0, -7), 6, All Teams, Surfaces));",
    );
    let r = relied(&o);
    assert!(o.reliance.is_doubtful());
    assert!(!r.contains(&"world.within-radius".to_string()), "{r:?}");
}

#[test]
fn parallel_and_opposite_vectors_are_exact() {
    let (g, o) = run(
        "Global.a = Angle Between Vectors(Vector(1, 2, 3), Vector(1, 2, 3));
        Global.b = Angle Between Vectors(Vector(1, 2, 3), Vector(-2, -4, -6));",
    );
    assert_eq!(&g[..2], ["0", "180"]);
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn a_tie_beaten_later_is_not_recorded() {
    // Equally far from the first two players, nearer the third.
    let (g, o) = run(
        "Global.a = Closest Player To(Vector(16.5, 0, -7.5), All Teams) == Value In Array(All Players(All Teams), 2);",
    );
    assert_eq!(g[0], "True");
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn a_farthest_tie_goes_to_the_first_and_is_recorded() {
    // The first and last players are equally far from the centre.
    let (g, o) = run(
        "Global.a = Farthest Player From(Vector(16.5, 0, -4.5), All Teams) == Value In Array(All Players(All Teams), 0);",
    );
    assert_eq!(g[0], "True");
    assert_eq!(relied(&o), ["world.nearest-player"]);
}

#[test]
fn a_negative_radius_holds_nobody() {
    let (g, o) = run(
        "Global.a = Count Of(Players Within Radius(Vector(10, 0, -7), -1, All Teams, Off));
        Global.b = Count Of(Players Within Radius(Vector(10, 0, -7), -0.0005, All Teams, Off));",
    );
    assert_eq!(&g[..2], ["0", "0"]);
    // The game may take the absolute radius, or no limit: recorded.
    assert_eq!(relied(&o), ["world.within-radius"]);
}

#[test]
fn a_radius_just_outside_the_band_is_not_recorded() {
    // 1 from the first player; 0.1% of 1 is 0.001, so 0.998 is outside it.
    let (g, o) = run(
        "Global.a = Count Of(Players Within Radius(Vector(11, 0, -7), 0.998, All Teams, Off));
        Global.b = Count Of(Players Within Radius(Vector(11, 0, -7), 1.002, All Teams, Off));",
    );
    assert_eq!(&g[..2], ["0", "1"]);
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn a_team_filter_with_a_dead_player_and_an_empty_farthest() {
    // The second Team 1 player killed: still the closest of Team 1.
    let (g, o) = run("Kill(Value In Array(All Players(All Teams), 1), Null);
        Global.a = Closest Player To(Vector(13, 0, -2), Team 1) == Value In Array(All Players(All Teams), 1);
        Global.b = Closest Player To(Vector(13, 0, -2), Team 2) == Value In Array(All Players(All Teams), 2);");
    assert_eq!(&g[..2], ["True", "True"]);
    assert_eq!(relied(&o), Vec::<String>::new());
    let mut cfg = Config {
        ticks: 10,
        ..Config::from_start()
    };
    cfg.players.retain(|p| p.team == 1);
    let (g, o) = run_with(
        "Global.a = Farthest Player From(Vector(0, 0, 0), Team 2) == Null;",
        &cfg,
    );
    // As Closest Player To of an empty team (G7).
    assert_eq!(g[0], "True");
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn angle_differences_beyond_a_turn_and_near_parallel_vectors() {
    let (g, o) = run("Global.a = Angle Difference(0, 370);
        Global.b = Angle Difference(0, -730);
        Global.c = Angle Between Vectors(Vector(1, 0, 0), Vector(1, 0.001, 0)) * 1000;
        Global.d = Angle Between Vectors(Vector(1, 0, 0), Vector(-1, 0.001, 0)) * 1000;");
    assert_eq!(&g[..2], ["10", "-10"]);
    // 0.0573 degrees (shown to two places, times 1000), and 180 less it.
    assert_eq!(&g[2..], ["57.30", "179942.70"]);
    assert_eq!(relied(&o), Vec::<String>::new());
    let (g, o) = run("Global.a = Angle Difference(0, 540);");
    assert_eq!(g[0], "180");
    assert_eq!(relied(&o), ["geom.half-turn"]);
}
