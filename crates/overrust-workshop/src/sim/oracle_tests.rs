//! Stand-ins that hold (`oracle.rs`): a static value keeps its draw for
//! the run, a per-player one until an action sets it, a slow one for about
//! 5 seconds, a per-tick one changes every tick; the phases are false while
//! the game is in progress; list stand-ins keep a list's shape (assumed).

use super::*;
use crate::parse_workshop;
use overrust_catalog::BaseTy;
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

/// Runs `actions` once in a global rule and returns the family counters.
fn moved(actions: &str) -> super::oracle_families::Moved {
    let src = format!(
        "variables {{ global: 0: a 1: b 2: c 3: d }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}"
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{actions}: {:?}", d.list);
    let cfg = Config {
        ticks: 3,
        ..Config::default()
    };
    let mut sim = Sim::<false>::new(&p, &cfg);
    sim.run_ticks(&cfg, None);
    sim.oracle_moved.clone()
}

/// Each audited action, run with its catalog defaults and its first
/// player argument set to player 1, moves its families, for player 1 or
/// the match, and nothing else.
#[test]
fn every_audited_action_moves_its_families_and_no_other() {
    use super::oracle_families::{AFFECTS, FAMILIES, Family, Target};
    let c = catalog();
    let mut done = Vec::new();
    for &(ident, _, _) in AFFECTS {
        if done.contains(&ident) {
            continue;
        }
        done.push(ident);
        let a = c.action(c.action_by_ident(ident).unwrap());
        let mut first = true;
        let args: Vec<String> = a
            .params
            .iter()
            .map(|p| {
                let player = matches!(p.ty.base, BaseTy::Player | BaseTy::Players);
                let s = if player && first {
                    "Value In Array(All Players(All Teams), 1)".to_string()
                } else {
                    p.default.unwrap_or("Null").to_string()
                };
                first &= !player;
                s
            })
            .collect();
        let m = moved(&format!("{}({});", a.wname, args.join(", ")));
        let rows: Vec<(Family, Target)> = AFFECTS
            .iter()
            .filter(|&&(i, _, _)| i == ident)
            .map(|&(_, f, t)| (f, t))
            .collect();
        for k in 0..FAMILIES {
            let row = rows.iter().find(|(f, _)| *f as usize == k);
            for (p, counts) in m.players.iter().enumerate() {
                let want = match row {
                    Some((_, Target::Players)) => u32::from(p == 1),
                    // No pool was made: every player.
                    Some((_, Target::Pool)) => 1,
                    _ => 0,
                };
                assert_eq!(counts[k], want, "{ident}: family {k}, player {p}");
            }
            let want = u32::from(matches!(row, Some((_, Target::Match))));
            assert_eq!(m.matchwide[k], want, "{ident}: match family {k}");
        }
    }
}

#[test]
fn actions_outside_the_audit_move_nothing() {
    let m = moved(
        "Set Ammo(Value In Array(All Players(All Teams), 1), 0, 5);
         Set Ultimate Charge(Value In Array(All Players(All Teams), 1), 50);
         Heal(Value In Array(All Players(All Teams), 1), Null, 10);
         Damage(Value In Array(All Players(All Teams), 1), Null, 10);
         Set Player Health(Value In Array(All Players(All Teams), 1), 150);
         Teleport(Value In Array(All Players(All Teams), 1), Vector(1, 2, 3));",
    );
    assert!(m.players.iter().all(|c| c.iter().all(|&n| n == 0)), "{m:?}");
    assert!(m.matchwide.iter().all(|&n| n == 0), "{m:?}");
}

#[test]
fn a_modelled_kill_moves_only_statistics() {
    use super::oracle_families::Family;
    let m = moved(
        "Kill(Value In Array(All Players(All Teams), 1), Value In Array(All Players(All Teams), 2));",
    );
    let stats: Vec<u32> = (0..4).map(|p| m.of(Family::Stats, Some(p))).collect();
    assert_eq!(stats, [0, 1, 1, 0]);
    assert_eq!(m.of(Family::Health, Some(1)), 0);
}

#[test]
fn setting_max_health_does_not_touch_allowed_heroes_or_max_ammo() {
    let g = run(
        "Global.a = Count Of(Allowed Heroes(Value In Array(All Players(All Teams), 0)));
         Global.b = Max Ammo(Value In Array(All Players(All Teams), 0), 0);
         Set Max Health(Value In Array(All Players(All Teams), 0), 50);
         Add Health Pool To Player(Value In Array(All Players(All Teams), 0), Shields, 100, True, True);
         Remove Health Pool From Player(Last Created Health Pool);
         Global.c = Count Of(Allowed Heroes(Value In Array(All Players(All Teams), 0))) == Global.a;
         Global.d = Max Ammo(Value In Array(All Players(All Teams), 0), 0) == Global.b;",
        10,
    );
    assert_eq!(&g[2..], ["True", "True"]);
}

#[test]
fn health_pool_and_status_setters_draw_again() {
    let g = run(
        "Global.a = Max Health Of Type(Value In Array(All Players(All Teams), 0), Shields);
         Add Health Pool To Player(Value In Array(All Players(All Teams), 0), Shields, 100, True, True);
         Global.b = Max Health Of Type(Value In Array(All Players(All Teams), 0), Shields) != Global.a;
         Global.c = Max Health Of Type(Value In Array(All Players(All Teams), 1), Shields);
         Remove All Health Pools From Player(Value In Array(All Players(All Teams), 0));
         Global.d = Max Health Of Type(Value In Array(All Players(All Teams), 1), Shields) == Global.c;",
        10,
    );
    // Player 0's draw moved; player 1's did not.
    assert_eq!([g[1].as_str(), g[3].as_str()], ["True", "True"]);
}

#[test]
fn reset_hero_availability_gives_every_hero_again() {
    let g = run(
        "Set Player Allowed Heroes(Value In Array(All Players(All Teams), 0), Hero(Ana));
         Reset Player Hero Availability(Value In Array(All Players(All Teams), 0));
         Global.a = Count Of(Allowed Heroes(Value In Array(All Players(All Teams), 0)));
         Global.b = Count Of(All Heroes);",
        10,
    );
    assert_eq!(g[0], g[1]);
}

#[test]
fn the_same_seed_draws_the_same_after_setters() {
    let prog = "Set Status(Value In Array(All Players(All Teams), 0), Null, Hacked, 1);
         Set Max Ammo(Value In Array(All Players(All Teams), 0), 0, 3);
         Global.a = Max Ammo(Value In Array(All Players(All Teams), 0), 0);
         Global.b = Has Status(Value In Array(All Players(All Teams), 0), Hacked);
         Destroy All Effects;
         Global.c = Entity Exists(Null);";
    assert_eq!(run(prog, 10), run(prog, 10));
}

#[test]
fn players_in_an_array_where_a_position_is_expected_are_drawn_per_tick() {
    let g = run(
        "Global.a = Nearest Walkable Position(All Players(All Teams));
         Wait(0.016, Ignore Condition);
         Global.b = Nearest Walkable Position(All Players(All Teams)) != Global.a;",
        100,
    );
    assert_eq!(g[1], "True");
}

#[test]
fn declaring_a_result_does_not_change_the_phases() {
    // Not followed (`oracle_families::NOT_FOLLOWED`): the simulator's game
    // stays in progress, so the phases stay false.
    let g = run(
        "Declare Match Draw;
         Global.a = Is Match Complete;
         Global.b = Is Game In Progress;
         Declare Round Victory(Team 1);
         Global.c = Is Between Rounds;",
        10,
    );
    assert_eq!(&g[..3], ["False", "True", "False"]);
}

#[test]
fn a_condition_on_a_per_player_value_is_checked_again_after_a_setter() {
    // Rule "w" waits on Max Ammo; rule "s" sets it a second later. Under
    // on-change counting the condition must be checked again.
    let src = "variables { global: 0: a 1: b 2: armed }\n\
        rule(\"s\") { event { Ongoing - Global; } actions {
            Global.a = Max Ammo(Value In Array(All Players(All Teams), 0), 0);
            Global.armed = True;
            Wait(1, Ignore Condition);
            Set Max Ammo(Value In Array(All Players(All Teams), 0), 0, 7); } }\n\
        rule(\"w\") { event { Ongoing - Global; }
            conditions { Global.armed == True;
                Max Ammo(Value In Array(All Players(All Teams), 0), 0) != Global.a; }
            actions { Global.b = True; } }";
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 200,
        ..Config::default()
    };
    for o in [simulate(&p, &cfg), simulate_on_change(&p, &cfg)] {
        let b = o
            .globals
            .iter()
            .find(|(k, _)| k == "b")
            .map(|(_, v)| v.to_string());
        assert_eq!(b.as_deref(), Some("True"));
    }
}
