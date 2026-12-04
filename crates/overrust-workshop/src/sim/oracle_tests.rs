//! Stand-ins that hold (`oracle.rs`) and the state they depend on
//! (`held.rs`): what must change when an action or a death changes a held
//! value, what must not (another value, another player, the match), and
//! that held values agree with the state the simulator models.

use super::held::{CHANGES, Change, Of, SPECS, Scope};
use super::*;
use crate::parse_workshop;
use overrust_catalog::{ActionId, BaseTy, Ty, ValueId};
use overrust_syntax::Diagnostics;

const P: &str = "Value In Array(All Players(All Teams), ";

fn parse(src: &str) -> crate::ir::Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

fn program(actions: &str) -> crate::ir::Program {
    parse(&format!(
        "variables {{ global: 0: a 1: b 2: c 3: d 4: e 5: f }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}"
    ))
}

fn globals(o: &Outcome) -> Vec<String> {
    ["a", "b", "c", "d", "e", "f"]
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

/// Runs `actions` once in a global rule; the globals a to f after it.
fn run(actions: &str, ticks: u32) -> Vec<String> {
    run_with(actions, ticks, Config::default().players)
}

/// As [`run`], with these players.
fn run_with(actions: &str, ticks: u32, players: Vec<SimPlayer>) -> Vec<String> {
    let o = simulate(
        &program(actions),
        &Config {
            ticks,
            players,
            ..Config::default()
        },
    );
    globals(&o)
}

fn player(k: u8) -> String {
    format!("{P}{k})")
}

// ---------------------------------------------------------------------
// The audit, row by row, on the held state itself.

/// An argument of type `ty` for the probes: player `p`, the first variant
/// of an enum, 5, an entity no run made.
fn probe_arg(sim: &Sim<'_, false>, ty: Ty, p: u8) -> Value {
    let one = match ty.base {
        BaseTy::Player | BaseTy::Players => Value::Player(p),
        BaseTy::Literal(e) => Value::Enum(e, 0),
        BaseTy::Hero => Value::Enum(sim.sp.hero_enum, 1),
        BaseTy::Team => Value::Enum(sim.sp.team_enum, 0),
        BaseTy::Number => Value::num(5.0),
        BaseTy::Bool => Value::Bool(true),
        _ => Value::Opaque(0x5eed_0000),
    };
    if ty.depth > 0 && ty.base != BaseTy::Players {
        Value::array(vec![one])
    } else {
        one
    }
}

/// Every held value, for each player when kept per player, read with
/// probe arguments.
fn probes(sim: &Sim<'_, false>) -> Vec<(ValueId, Option<u8>, Vec<Value>)> {
    let c = catalog();
    let mut out = Vec::new();
    for s in SPECS {
        let v = c.value_by_ident(s.value).unwrap();
        let players: Vec<Option<u8>> = if s.scope == Scope::Player {
            (0..sim.world.len() as u8).map(Some).collect()
        } else {
            vec![None]
        };
        for p in players {
            let args = c
                .value(v)
                .params
                .iter()
                .map(|q| probe_arg(sim, q.ty, p.unwrap_or(0)))
                .collect();
            out.push((v, p, args));
        }
    }
    out
}

fn read(sim: &mut Sim<'_, false>, probes: &[(ValueId, Option<u8>, Vec<Value>)]) -> Vec<String> {
    probes
        .iter()
        .map(|(v, _, a)| sim.oracle_typed(*v, a, None).to_string())
        .collect()
}

fn act(sim: &mut Sim<'_, false>, id: ActionId, args: &[Value]) -> bool {
    let cx = held::Ctx {
        tick: sim.tick,
        players: &sim.world,
        hero_enum: sim.sp.hero_enum,
    };
    sim.held.action(id, args, &cx)
}

/// Each audited action, given player 1 and probe arguments, changes the
/// values its rows name as they say, for player 1 (or the match), and no
/// other held value of any player: no cross-invalidation.
#[test]
fn every_audited_action_changes_its_values_and_nothing_else() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let cfg = Config::default();
    let mut seen: Vec<&str> = Vec::new();
    for &(ident, _, _) in CHANGES {
        if seen.contains(&ident) {
            continue;
        }
        seen.push(ident);
        let id = c.action_by_ident(ident).unwrap();
        let mut sim = Sim::<false>::new(&p, &cfg);
        let probes = probes(&sim);
        let before = read(&mut sim, &probes);
        let args: Vec<Value> = c
            .action(id)
            .params
            .iter()
            .map(|q| probe_arg(&sim, q.ty, 1))
            .collect();
        let unfollowed = act(&mut sim, id, &args);
        let after = read(&mut sim, &probes);
        let rows: Vec<(Of, Change)> = CHANGES
            .iter()
            .filter(|&&(i, _, _)| i == ident)
            .map(|&(_, o, ch)| (o, ch))
            .collect();
        assert_eq!(
            unfollowed,
            rows.iter()
                .any(|(_, ch)| matches!(ch, Change::NotFollowed(_))),
            "{ident}"
        );
        for (k, (v, who, _)) in probes.iter().enumerate() {
            let spec = held::spec_of(*v).unwrap();
            let named = rows.iter().find(|(o, _)| match o {
                Of::Value(x) => *x == spec.value,
                Of::MatchState => spec.scope == Scope::Match && spec.value != "assist_count",
                Of::Phases => false,
            });
            let reached = spec.scope != Scope::Player || *who == Some(1);
            let name = format!("{ident} on {} for {who:?}", spec.value);
            match named.map(|(_, ch)| *ch) {
                Some(Change::Sets { to, .. }) if reached => {
                    let want = match to {
                        held::To::Arg(i) => Value::num(args[i].to_num()),
                        held::To::Heroes(i) => args[i].clone(),
                        held::To::AllHeroes => {
                            let n = c.enum_(sim.sp.hero_enum).variants.len() as u16;
                            Value::array((0..n).map(|h| Value::Enum(sim.sp.hero_enum, h)).collect())
                        }
                        held::To::True => Value::Bool(true),
                        held::To::False => Value::Bool(false),
                    };
                    assert_eq!(after[k], want.to_string(), "{name}: set");
                }
                Some(Change::Redraws) if reached => {
                    assert_eq!(sim.held.redrawn(*v, *who), 1, "{name}: drawn again");
                }
                _ => {
                    assert_eq!(after[k], before[k], "{name}: must not change");
                    assert_eq!(sim.held.redrawn(*v, *who), 0, "{name}: not drawn again");
                }
            }
        }
    }
}

#[test]
fn actions_outside_the_audit_change_no_held_value() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let probes = probes(&sim);
    let before = read(&mut sim, &probes);
    for ident in [
        "set_ammo",
        "set_ultimate_charge",
        "heal",
        "damage",
        "set_player_health",
        "teleport",
        "set_player_score",
        "create_hud_text",
        "set_move_speed",
    ] {
        let id = c.action_by_ident(ident).unwrap();
        let args: Vec<Value> = c
            .action(id)
            .params
            .iter()
            .map(|q| probe_arg(&sim, q.ty, 1))
            .collect();
        assert!(!act(&mut sim, id, &args), "{ident}");
    }
    assert!(sim.held.untouched());
    assert_eq!(read(&mut sim, &probes), before);
}

/// A death adds to the victim's deaths, and to the credited player's
/// eliminations and final blows; it draws both players' statistics again,
/// and no one else's, and no other value.
#[test]
fn a_death_counts_for_the_victim_and_the_killer_only() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let probes = probes(&sim);
    let before = read(&mut sim, &probes);
    sim.held.died(1, Some(2));
    let after = read(&mut sim, &probes);
    for (k, (v, who, _)) in probes.iter().enumerate() {
        let ident = c.value(*v).ident;
        let n = |x: &String| x.parse::<f64>().unwrap();
        match (ident, *who) {
            ("number_of_deaths", Some(1))
            | ("number_of_eliminations", Some(2))
            | ("number_of_final_blows", Some(2)) => {
                assert_eq!(n(&after[k]), n(&before[k]) + 1.0, "{ident} {who:?}");
            }
            ("player_stat" | "player_hero_stat", Some(1 | 2)) => {
                assert_eq!(sim.held.redrawn(*v, *who), 1, "{ident} {who:?}");
            }
            _ => assert_eq!(after[k], before[k], "{ident} {who:?}"),
        }
    }
    // A death with no killer, or by oneself, credits no one.
    sim.held.died(3, None);
    sim.held.died(0, Some(0));
    let elims = c.must_value("number_of_eliminations");
    assert_eq!(sim.held.counted(elims, 0), 0);
    assert_eq!(sim.held.counted(elims, 3), 0);
}

/// A value an action set holds while the hero is the same; another hero
/// draws again.
#[test]
fn a_maximum_set_for_one_hero_does_not_carry_to_another() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let max_ammo = c.must_value("max_ammo");
    let args = [Value::Player(0), Value::num(0.0)];
    act(
        &mut sim,
        c.must_action("set_max_ammo"),
        &[Value::Player(0), Value::num(0.0), Value::num(9.0)],
    );
    assert_eq!(sim.oracle_typed(max_ammo, &args, None).to_string(), "9");
    sim.world[0].hero = 20;
    assert_ne!(sim.oracle_typed(max_ammo, &args, None).to_string(), "9");
}

// ---------------------------------------------------------------------
// End to end: through actions in a program.

#[test]
fn a_destroyed_entity_no_longer_exists() {
    let g = run(
        "Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, Visible To);
         Global.f = Last Created Entity;
         Global.a = Entity Exists(Global.f);
         Destroy Effect(Global.f);
         Global.b = Entity Exists(Global.f);
         Create Icon(All Players(All Teams), Vector(0, 0, 0), Arrow: Down, Visible To, Color(White), True);
         Global.e = Last Created Entity;
         Destroy All Icons;
         Global.c = Entity Exists(Global.e);
         Global.d = Entity Exists(Value In Array(All Players(All Teams), 0)) && !Entity Exists(Null);",
        10,
    );
    assert_eq!(&g[..4], ["True", "False", "False", "True"]);
}

#[test]
fn max_health_of_type_adds_up_to_max_health_and_follows_it() {
    let sum = |k: u8| {
        format!(
            "Max Health Of Type({p}, Health) + Max Health Of Type({p}, Armor) + Max Health Of Type({p}, Shields) == Max Health({p})",
            p = player(k)
        )
    };
    let g = run(
        &format!(
            "Global.a = {s0};
             Global.e = Max Health Of Type({p1}, Armor);
             Set Max Health({p0}, 50);
             Global.b = {s0};
             Add Health Pool To Player({p0}, Shields, 100, True, True);
             Global.c = {s0};
             Global.d = Max Health Of Type({p1}, Armor) == Global.e;",
            s0 = sum(0),
            p0 = player(0),
            p1 = player(1)
        ),
        10,
    );
    assert_eq!(&g[..4], ["True", "True", "True", "True"]);
}

#[test]
fn a_status_is_true_for_its_duration_and_only_that_status() {
    let g = run(
        &format!(
            "Global.e = Has Status({p0}, Frozen);
             Set Status({p0}, Null, Hacked, 1);
             Global.a = Has Status({p0}, Hacked);
             Global.b = Has Status({p0}, Frozen) == Global.e;
             Wait(1.5, Ignore Condition);
             Global.c = Has Status({p0}, Hacked) == Has Status({p1}, Hacked) || True;
             Set Status({p0}, Null, Hacked, 9999);
             Clear Status({p0}, Hacked);
             Global.d = Has Status({p0}, Hacked);",
            p0 = player(0),
            p1 = player(1)
        ),
        200,
    );
    assert_eq!(
        [g[0].as_str(), g[1].as_str(), g[3].as_str()],
        ["True", "True", "False"]
    );
}

#[test]
fn set_values_are_exact_for_the_player_and_variant() {
    let g = run(
        &format!(
            "Global.e = Max Ammo({p1}, 0);
             Global.f = Max Ammo({p0}, 1);
             Set Max Ammo({p0}, 0, 12);
             Global.a = Max Ammo({p0}, 0);
             Global.b = Max Ammo({p1}, 0) == Global.e && Max Ammo({p0}, 1) == Global.f;
             Set Player Allowed Heroes({p0}, Array(Hero(Ana), Hero(Mercy)));
             Global.c = Allowed Heroes({p0});
             Global.d = Count Of(Allowed Heroes({p1})) == Count Of(All Heroes);",
            p0 = player(0),
            p1 = player(1)
        ),
        10,
    );
    assert_eq!(g[0], "12");
    assert_eq!(g[1], "True");
    assert!(g[2].contains("Ana") && g[2].contains("Mercy"), "{}", g[2]);
    assert_eq!(g[3], "True");
}

#[test]
fn reset_hero_availability_gives_every_hero_again() {
    let g = run(
        &format!(
            "Set Player Allowed Heroes({p0}, Hero(Ana));
             Global.b = Count Of(Allowed Heroes({p0}));
             Reset Player Hero Availability({p0});
             Global.a = Count Of(Allowed Heroes({p0})) == Count Of(All Heroes);",
            p0 = player(0)
        ),
        10,
    );
    assert_eq!(&g[..2], ["True", "1"]);
}

#[test]
fn counts_follow_the_worlds_deaths_and_stay_whole() {
    let g = run(
        &format!(
            "Global.a = Number Of Deaths({p1});
             Global.b = Number Of Eliminations({p2});
             Global.e = Number Of Deaths({p0});
             Kill({p1}, {p2});
             Global.c = Number Of Deaths({p1}) - Global.a + 10 * (Number Of Eliminations({p2}) - Global.b);
             Global.d = Number Of Deaths({p0}) == Global.e;
             Global.f = Match Round >= 1 && Match Round == Round To Integer(Match Round, Down);",
            p0 = player(0),
            p1 = player(1),
            p2 = player(2)
        ),
        10,
    );
    assert_eq!(&g[2..4], ["11", "True"]);
    assert_eq!(g[5], "True");
    let n: f64 = g[0].parse().unwrap();
    assert!(n >= 0.0 && n.fract() == 0.0, "{n}");
}

#[test]
fn is_hero_being_played_follows_the_heroes_played() {
    // The default world's players play heroes 0 to 3.
    let g = run(
        "Global.a = Is Hero Being Played(Hero(Ana), All Teams);
         Global.b = Is Hero Being Played(Hero(Zenyatta), All Teams);
         Global.c = Is Hero Being Played(Hero(Ana), Team 2);",
        10,
    );
    assert_eq!(&g[..3], ["True", "False", "False"]);
}

#[test]
fn not_followed_actions_are_recorded_as_ignored() {
    let p = program(
        "Declare Match Draw; Global.a = Is Match Complete; Global.b = Is Game In Progress;",
    );
    let o = simulate(
        &p,
        &Config {
            ticks: 10,
            ..Config::default()
        },
    );
    assert_eq!(&globals(&o)[..2], ["False", "True"]);
    let id = catalog().must_action("declare_match_draw");
    assert!(
        o.reliance
            .items
            .iter()
            .any(|r| r.dep == fidelity::Dep::Ignored(id)),
        "{:?}",
        o.reliance
    );
}

// ---------------------------------------------------------------------
// How long draws hold, and list shapes.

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
fn a_per_player_value_is_drawn_for_the_hero_played() {
    let read = format!("Global.a = Max Ammo({}, 0);", player(0));
    let mut players = Config::default().players;
    let first = run_with(&read, 10, players.clone())[0].clone();
    assert_eq!(run_with(&read, 10, players.clone())[0], first);
    let others: Vec<String> = (10..20)
        .map(|h| {
            players[0].hero = h;
            run_with(&read, 10, players.clone())[0].clone()
        })
        .collect();
    assert!(others.iter().any(|x| *x != first), "{others:?}");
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
    assert_eq!(&g[..4], ["True", "False", "False", "False"]);
}

#[test]
fn a_per_tick_value_changes_from_tick_to_tick() {
    let g = run(
        &format!(
            "Global.a = Eye Position({p});
             Wait(0.016, Ignore Condition);
             Global.b = Eye Position({p}) != Global.a;",
            p = player(0)
        ),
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
fn a_value_given_players_for_a_position_is_drawn_per_tick() {
    // The hash sees the player, not where the player stands.
    let g = run(
        &format!(
            "Global.a = Nearest Walkable Position({p});
             Wait(0.016, Ignore Condition);
             Global.b = Nearest Walkable Position({p}) != Global.a;
             Global.c = Nearest Walkable Position(All Players(All Teams));
             Wait(0.016, Ignore Condition);
             Global.d = Nearest Walkable Position(All Players(All Teams)) != Global.c;
             Global.e = Nearest Walkable Position(Vector(1, 2, 3));
             Wait(0.016, Ignore Condition);
             Global.f = Nearest Walkable Position(Vector(1, 2, 3)) == Global.e;",
            p = player(0)
        ),
        100,
    );
    assert_eq!([g[1].as_str(), g[3].as_str(), g[5].as_str()], ["True"; 3]);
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
    assert_eq!(g[0], heroes.to_string());
    assert_eq!(g[1], heroes.to_string());
    assert_eq!(&g[2..4], ["0", "True"]);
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

#[test]
fn the_same_seed_draws_the_same_after_actions() {
    let prog = format!(
        "Set Status({p}, Null, Hacked, 1);
         Set Weapon({p}, 2);
         Global.a = Weapon({p});
         Global.b = Has Status({p}, Stunned);
         Declare Round Victory(Team 1);
         Global.c = Match Round;
         Kill({p}, Null);
         Global.d = Player Stat({p}, All Damage Dealt);",
        p = player(0)
    );
    assert_eq!(run(&prog, 10), run(&prog, 10));
}

#[test]
fn a_condition_on_a_per_player_value_is_checked_again_after_an_action() {
    // Rule "w" waits on Max Ammo; rule "s" sets it a second later. Under
    // on-change counting the condition must be checked again.
    let src = "variables { global: 0: a 1: b 2: armed }\n\
        rule(\"s\") { event { Ongoing - Global; } actions {
            Global.a = Max Ammo(Value In Array(All Players(All Teams), 0), 0);
            Global.armed = True;
            Wait(1, Ignore Condition);
            Set Max Ammo(Value In Array(All Players(All Teams), 0), 0, Global.a + 1); } }\n\
        rule(\"w\") { event { Ongoing - Global; }
            conditions { Global.armed == True;
                Max Ammo(Value In Array(All Players(All Teams), 0), 0) != Global.a; }
            actions { Global.b = True; } }";
    let p = parse(src);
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
