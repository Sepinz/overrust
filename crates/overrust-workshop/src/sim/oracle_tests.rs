//! Stand-ins that hold (`oracle.rs`) and the state they depend on
//! (`held.rs`): what must change when an action or a death changes a held
//! value, what must not (another value, another player, the match), and
//! that held values agree with the state the simulator models.

use super::held::{CHANGES, Change, MATCH, Of, SPECS, Scope, WHOLE};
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
            let named = rows
                .iter()
                .find(|(o, _)| held::reached(*o).contains(&spec.value));
            let reached = spec.scope != Scope::Player || *who == Some(1);
            let scope = who.map_or(MATCH, u32::from);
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
                    assert_eq!(sim.held.redrawn(*v, scope, WHOLE), 1, "{name}: drawn again");
                }
                _ => {
                    assert_eq!(after[k], before[k], "{name}: must not change");
                    assert_eq!(
                        sim.held.redrawn(*v, scope, WHOLE),
                        0,
                        "{name}: not drawn again"
                    );
                }
            }
        }
    }
}

/// Every catalog action with no row, given probe arguments: nothing
/// held changes. (Damage and healing reach statistics through the world,
/// not here: [`damage_draws_statistics_and_nothing_else`].)
#[test]
fn actions_outside_the_audit_change_no_held_value() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let probes = probes(&sim);
    let before = read(&mut sim, &probes);
    let mut n = 0;
    for k in 0..c.actions.len() {
        let id = ActionId(k as u16);
        let ident = c.action(id).ident;
        if CHANGES.iter().any(|&(a, _, _)| a == ident) {
            continue;
        }
        n += 1;
        let args: Vec<Value> = c
            .action(id)
            .params
            .iter()
            .map(|q| probe_arg(&sim, q.ty, 1))
            .collect();
        assert!(!act(&mut sim, id, &args), "{ident}");
    }
    assert!(n > 100, "{n}");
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
            ("player_stat" | "player_hero_stat", Some(p @ (1 | 2))) => {
                assert_eq!(
                    sim.held.redrawn(*v, u32::from(p), WHOLE),
                    1,
                    "{ident} {who:?}"
                );
            }
            _ => assert_eq!(after[k], before[k], "{ident} {who:?}"),
        }
    }
    // A death with no killer, or by oneself, credits no one.
    sim.held.died(3, None);
    sim.held.died(0, Some(0));
    assert_eq!(sim.held.counted(0), [1, 0, 0]);
    assert_eq!(sim.held.counted(3), [1, 0, 0]);
    assert_eq!(sim.held.counted(2), [0, 1, 1]);
}

/// A value an action set holds while the hero is the same; a change of
/// hero ends it, even back to the first hero (the game resets it).
#[test]
fn a_maximum_set_for_one_hero_does_not_carry_to_another() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let max_ammo = c.must_value("max_ammo");
    let args = [Value::Player(0), Value::num(0.0)];
    let first = sim.world[0].hero;
    act(
        &mut sim,
        c.must_action("set_max_ammo"),
        &[Value::Player(0), Value::num(0.0), Value::num(99.0)],
    );
    assert_eq!(sim.oracle_typed(max_ammo, &args, None).to_string(), "99");
    sim.held.hero_changed(0);
    sim.world[0].hero = 20;
    assert_ne!(sim.oracle_typed(max_ammo, &args, None).to_string(), "99");
    sim.held.hero_changed(0);
    sim.world[0].hero = first;
    assert_ne!(sim.oracle_typed(max_ammo, &args, None).to_string(), "99");
}

/// A set holds for its variant only: another clip, another status.
#[test]
fn a_set_variant_leaves_the_other_variants() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let (max_ammo, status) = (c.must_value("max_ammo"), c.must_value("has_status"));
    let st = c.value(status).params[1].ty;
    let BaseTy::Literal(e) = st.base else {
        panic!("{st:?}")
    };
    let hacked = c
        .enum_(e)
        .variants
        .iter()
        .position(|x| x.ident == "Hacked")
        .unwrap() as u16;
    let frozen = c
        .enum_(e)
        .variants
        .iter()
        .position(|x| x.ident == "Frozen")
        .unwrap() as u16;
    let read2 = |sim: &mut Sim<'_, false>| {
        [
            sim.oracle_typed(max_ammo, &[Value::Player(0), Value::num(1.0)], None)
                .to_string(),
            sim.oracle_typed(status, &[Value::Player(0), Value::Enum(e, frozen)], None)
                .to_string(),
        ]
    };
    let before = read2(&mut sim);
    act(
        &mut sim,
        c.must_action("set_max_ammo"),
        &[Value::Player(0), Value::num(0.0), Value::num(99.0)],
    );
    act(
        &mut sim,
        c.must_action("set_status"),
        &[
            Value::Player(0),
            Value::Null,
            Value::Enum(e, hacked),
            Value::num(5.0),
        ],
    );
    assert_eq!(read2(&mut sim), before);
    let hacked_now = sim.oracle_typed(status, &[Value::Player(0), Value::Enum(e, hacked)], None);
    assert_eq!(hacked_now.to_string(), "True");
}

/// A status set for some seconds holds for them, then is drawn; one of
/// no duration leaves what is not known, drawn again.
#[test]
fn a_status_ends_with_its_duration() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let status = c.must_value("has_status");
    let BaseTy::Literal(e) = c.value(status).params[1].ty.base else {
        panic!()
    };
    let args = [Value::Player(0), Value::Enum(e, 1)];
    let set = c.must_action("set_status");
    act(
        &mut sim,
        set,
        &[
            Value::Player(0),
            Value::Null,
            Value::Enum(e, 1),
            Value::num(1.0),
        ],
    );
    let variant = held::variant_key(&args[1..]);
    let ticks = (1.0 / TICK).round() as u32;
    assert!(sim.held.known(status, 0, variant, ticks - 1).is_some());
    assert!(sim.held.known(status, 0, variant, ticks).is_none());
    act(
        &mut sim,
        set,
        &[
            Value::Player(0),
            Value::Null,
            Value::Enum(e, 1),
            Value::num(0.0),
        ],
    );
    assert!(sim.held.known(status, 0, variant, 0).is_none());
    assert_eq!(sim.held.redrawn(status, 0, variant), 1);
    assert_eq!(sim.held.redrawn(status, 1, variant), 0);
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
             Global.f = Has Status({p1}, Hacked);
             Set Status({p0}, Null, Hacked, 1);
             Global.c = Has Status({p1}, Hacked) == Global.f;
             Global.a = Has Status({p0}, Hacked);
             Global.b = Has Status({p0}, Frozen) == Global.e;
             Wait(1.5, Ignore Condition);
             Set Status({p0}, Null, Hacked, 9999);
             Clear Status({p0}, Hacked);
             Global.d = Has Status({p0}, Hacked);",
            p0 = player(0),
            p1 = player(1)
        ),
        200,
    );
    assert_eq!(&g[..4], ["True", "True", "True", "False"]);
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

// ---------------------------------------------------------------------
// Review gaps: scoped removal, joint draws, the world's events, modes.

/// Runs `actions` in the scripted world (`script.rs`).
fn run_scripted(actions: &str, ticks: u32) -> Outcome {
    simulate(
        &program(actions),
        &Config {
            ticks,
            scripted: true,
            ..Config::default()
        },
    )
}

fn ignored(o: &Outcome, action: &str) -> bool {
    let id = catalog().must_action(action);
    o.reliance
        .items
        .iter()
        .any(|r| r.dep == fidelity::Dep::Ignored(id))
}

/// Removing one player's health pools leaves another player's.
#[test]
fn removing_one_players_pools_leaves_the_others() {
    let g = run(
        &format!(
            "Add Health Pool To Player({p0}, Armor, 50, True, True);
             Global.e = Last Created Health Pool;
             Add Health Pool To Player({p1}, Armor, 50, True, True);
             Global.f = Last Created Health Pool;
             Remove All Health Pools From Player({p1});
             Global.a = Entity Exists(Global.e);
             Global.b = Entity Exists(Global.f);
             Remove All Health Pools From Player({p0});
             Global.c = Entity Exists(Global.e);",
            p0 = player(0),
            p1 = player(1)
        ),
        10,
    );
    assert_eq!(&g[..3], ["True", "False", "False"]);
}

/// Values drawn together agree, for every seed and at every slow draw:
/// a side is not both on offense and defense; a flag carried has a
/// carrier of another team; final blows are eliminations; only Echo
/// duplicates, and never Echo.
#[test]
fn values_drawn_together_agree() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let v = |i: &str| c.must_value(i);
    let echo = c
        .enum_(Sim::<false>::new(&p, &Config::default()).sp.hero_enum)
        .variants
        .iter()
        .position(|x| x.ident == "Echo")
        .unwrap() as u16;
    for seed in 0..64u64 {
        let mut sim = Sim::<false>::new(
            &p,
            &Config {
                seed,
                ..Config::default()
            },
        );
        sim.world[1].hero = echo;
        for tick in [0, 700, 5_000, 40_000] {
            sim.tick = tick;
            let te = sim.sp.team_enum;
            for t in 0..3u16 {
                let team = [Value::Enum(te, t)];
                let mut get = |i: &str| sim.oracle_typed(v(i), &team, None).to_string();
                let (off, def) = (get("is_team_on_offense"), get("is_team_on_defense"));
                assert!(!(off == "True" && def == "True"), "{seed} {tick} {t}");
                let carried = get("is_flag_being_carried");
                let at_base = get("is_flag_at_base");
                let carrier = sim.oracle_typed(v("player_carrying_flag"), &team, None);
                assert!(
                    !(carried == "True" && at_base == "True"),
                    "{seed} {tick} {t}"
                );
                match carrier {
                    Value::Player(k) => {
                        assert_eq!(carried, "True", "{seed} {tick} {t}");
                        let k = usize::from(k);
                        assert!(
                            t == 0 || u16::from(sim.world[k].team) != t,
                            "{seed} {tick} {t}"
                        );
                    }
                    Value::Null => assert_eq!(carried, "False", "{seed} {tick} {t}"),
                    other => panic!("{other}"),
                }
            }
            for k in 0..sim.world.len() as u8 {
                let me = [Value::Player(k)];
                let n =
                    |sim: &mut Sim<'_, false>, i: &str| sim.oracle_typed(v(i), &me, None).to_num();
                let (e, fb) = (
                    n(&mut sim, "number_of_eliminations"),
                    n(&mut sim, "number_of_final_blows"),
                );
                assert!(fb <= e && fb.fract() == 0.0, "{seed} {k}: {fb} > {e}");
                let dup = sim.oracle_typed(v("is_duplicating"), &me, None).to_string();
                let of = sim.oracle_typed(v("hero_being_duplicated"), &me, None);
                if sim.world[usize::from(k)].hero != echo {
                    assert_eq!(dup, "False", "{seed} {k}");
                }
                match of {
                    Value::Null => assert_eq!(dup, "False"),
                    Value::Enum(_, h) => {
                        assert_eq!(dup, "True");
                        assert_ne!(h, echo);
                    }
                    other => panic!("{other}"),
                }
            }
        }
    }
}

/// Counts move only with deaths: a slow draw does not draw them again.
#[test]
fn counts_hold_across_slow_draws() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let ids = [
        "number_of_deaths",
        "number_of_eliminations",
        "number_of_final_blows",
    ]
    .map(|i| c.must_value(i));
    let read3 = |sim: &mut Sim<'_, false>| {
        ids.map(|v| sim.oracle_typed(v, &[Value::Player(2)], None).to_string())
    };
    let before = read3(&mut sim);
    for tick in [100, 1_000, 10_000, 100_000] {
        sim.tick = tick;
        assert_eq!(read3(&mut sim), before, "{tick}");
    }
}

/// Damage the world deals draws the statistics of the two players again,
/// and changes no other held value: health is not ammunition.
#[test]
fn damage_draws_statistics_and_nothing_else() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(
        &p,
        &Config {
            scripted: true,
            ..Config::default()
        },
    );
    let probes = probes(&sim);
    let before = read(&mut sim, &probes);
    sim.damaged(0, Some(3), 40.0);
    sim.healed(0, Some(3), 0.0);
    let after = read(&mut sim, &probes);
    for (k, (v, who, _)) in probes.iter().enumerate() {
        let ident = c.value(*v).ident;
        let moved = held::BY_WORLD.contains(&ident) && matches!(who, Some(0 | 3));
        let n = sim.held.redrawn(*v, who.map_or(MATCH, u32::from), WHOLE);
        assert_eq!(n, u32::from(moved), "{ident} {who:?}");
        if !moved {
            assert_eq!(after[k], before[k], "{ident} {who:?}");
        }
    }
}

/// End to end in the scripted world: damage leaves ammunition and deaths.
#[test]
fn damage_in_the_world_leaves_ammunition() {
    let o = run_scripted(
        &format!(
            "Global.e = Max Ammo({p0}, 0);
             Global.f = Number Of Deaths({p0});
             Damage({p0}, {p1}, 10);
             Global.a = Max Ammo({p0}, 0) == Global.e;
             Global.b = Number Of Deaths({p0}) == Global.f;",
            p0 = player(0),
            p1 = player(1)
        ),
        10,
    );
    assert_eq!(&globals(&o)[..2], ["True", "True"]);
}

/// Allowed heroes that leave out the hero played: the game would change
/// the hero, which the simulator does not follow; recorded as ignored.
#[test]
fn allowed_heroes_without_the_hero_played_are_recorded() {
    let p0 = player(0);
    let o = simulate(
        &program(&format!("Set Player Allowed Heroes({p0}, Hero(Zenyatta));")),
        &Config::default(),
    );
    assert!(ignored(&o, "set_player_allowed_heroes"), "{:?}", o.reliance);
    let o = simulate(
        &program(&format!("Set Player Allowed Heroes({p0}, All Heroes);")),
        &Config::default(),
    );
    assert!(
        !ignored(&o, "set_player_allowed_heroes"),
        "{:?}",
        o.reliance
    );
}

/// `Assist Count` counts the assists started and not stopped.
#[test]
fn assist_count_follows_the_assists() {
    let g = run(
        &format!(
            "Global.a = Assist Count;
             Start Assist({p0}, {p1}, Assisters and Targets);
             Start Assist({p1}, {p2}, Assisters and Targets);
             Global.b = Assist Count;
             Stop All Assists;
             Global.c = Assist Count;",
            p0 = player(0),
            p1 = player(1),
            p2 = player(2)
        ),
        10,
    );
    assert_eq!(&g[..3], ["0", "2", "0"]);
}

/// Every way of counting work runs the same held state: the globals of a
/// program that sets, redraws and kills agree.
#[test]
fn counting_modes_agree_on_held_values() {
    let p = parse(&format!(
        "variables {{ global: 0: a 1: b 2: c 3: d 4: e 5: f 6: g }}
         rule(\"watch\") {{ event {{ Ongoing - Global; }}
            conditions {{ Has Status({p1}, Hacked) == True; Max Ammo({p0}, 0) == 7; }}
            actions {{ Global.g += 1; }} }}
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{
         Wait(0.5, Ignore Condition);
         Set Max Ammo({p0}, 0, 7);
         Set Status({p1}, Null, Hacked, 2);
         Kill({p1}, {p0});
         Declare Round Victory(Team 1);
         Global.a = Max Ammo({p0}, 0) + Number Of Deaths({p1}) + Number Of Eliminations({p0});
         Global.b = Has Status({p1}, Hacked);
         Global.c = Match Round;
         Global.d = Is Team On Offense(Team 1);
         Wait(3, Ignore Condition);
         Global.e = Has Status({p1}, Hacked);
         Global.f = Player Stat({p0}, Eliminations); }} }}",
        p0 = player(0),
        p1 = player(1)
    ));
    let cfg = Config {
        ticks: 300,
        ..Config::default()
    };
    let all = |o: &Outcome| {
        let mut g = globals(o);
        g.push(
            o.globals
                .iter()
                .find(|(k, _)| k == "g")
                .map(|(_, v)| v.to_string())
                .unwrap_or_default(),
        );
        g
    };
    let a = all(&simulate(&p, &cfg));
    let b = all(&simulate_on_change(&p, &cfg));
    let c = all(&simulate_unaccounted(&p, &cfg));
    assert_eq!(a, b);
    assert_eq!(a, c);
    // The watching rule fired once the status and the maximum held.
    assert_eq!(a[6], "1", "{a:?}");
}

/// Forcing another hero in the scripted world ends what was set for the
/// hero, and the derived values follow the new one.
#[test]
fn forcing_a_hero_ends_what_was_set_for_the_old_one() {
    let p0 = player(0);
    let o = run_scripted(
        &format!(
            "Set Max Ammo({p0}, 0, 99);
             Global.a = Max Ammo({p0}, 0);
             Start Forcing Player To Be Hero({p0}, Hero(Zenyatta));
             Global.b = Max Ammo({p0}, 0) != 99;
             Global.c = Hero Of({p0}) == Hero(Zenyatta);
             Global.d = Max Health Of Type({p0}, Health) + Max Health Of Type({p0}, Armor)
                 + Max Health Of Type({p0}, Shields) == Max Health({p0});"
        ),
        10,
    );
    assert_eq!(&globals(&o)[..4], ["99", "True", "True", "True"]);
}

/// A bot's death counts for the bot, as any player's.
#[test]
fn a_bots_death_is_counted() {
    let o = simulate(
        &program(&format!(
            "Create Dummy Bot(Hero(Ana), Team 2, -1, Vector(0, 0, 0), Vector(0, 0, 0));
             Global.f = Last Created Entity;
             Global.a = Number Of Deaths(Global.f);
             Kill(Global.f, {p0});
             Global.b = Number Of Deaths(Global.f) - Global.a;
             Global.c = Entity Exists(Global.f);",
            p0 = player(0)
        )),
        &Config {
            ticks: 10,
            scripted: true,
            ..Config::default()
        },
    );
    let g = globals(&o);
    assert_eq!(&g[1..3], ["1", "True"], "{g:?}");
}

/// Stopping a forced hero is not modelled: recorded as ignored.
#[test]
fn stopping_a_forced_hero_is_recorded() {
    let p0 = player(0);
    let o = run_scripted(
        &format!(
            "Start Forcing Player To Be Hero({p0}, Hero(Zenyatta));
             Stop Forcing Player To Be Hero({p0});"
        ),
        10,
    );
    assert!(
        ignored(&o, "stop_forcing_player_to_be_hero"),
        "{:?}",
        o.reliance
    );
    assert!(
        !ignored(&o, "start_forcing_player_to_be_hero"),
        "{:?}",
        o.reliance
    );
}

/// An entity the simulator does not track gets one draw, held: it does
/// not flip at a slow draw.
#[test]
fn an_untracked_entity_does_not_flip() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::default());
    let exists = c.must_value("entity_exists");
    for e in 0..32u64 {
        let args = [Value::Opaque(0x7a00_0000 + e)];
        sim.tick = 0;
        let first = sim.oracle_typed(exists, &args, None).to_string();
        for tick in [311, 312, 700, 5_000, 100_000] {
            sim.tick = tick;
            assert_eq!(
                sim.oracle_typed(exists, &args, None).to_string(),
                first,
                "{e} {tick}"
            );
        }
    }
}

/// A bot joining does not take the flag from its carrier.
#[test]
fn a_bot_joining_leaves_the_flag_carrier() {
    let mut carried = 0;
    for seed in 0..48 {
        let o = simulate(
            &program(
                "Global.a = Player Carrying Flag(Team 2);
                 Create Dummy Bot(Hero(Ana), Team 1, -1, Vector(0, 0, 0), Vector(0, 0, 0));
                 Global.b = Player Carrying Flag(Team 2) == Global.a;
                 Global.c = Player Carrying Flag(Team 1);",
            ),
            &Config {
                ticks: 5,
                seed,
                scripted: true,
                ..Config::default()
            },
        );
        let g = globals(&o);
        assert_eq!(g[1], "True", "{seed} {g:?}");
        if g[0] != "Null" && !g[0].is_empty() {
            carried += 1;
        }
    }
    assert!(carried > 0);
}

/// `Player Stat` agrees with the counts, holds whole numbers and never
/// goes down; a bot that joins starts at none.
#[test]
fn statistics_agree_with_the_counts_and_grow() {
    let o = run_scripted(
        &format!(
            "Global.a = Player Stat({p0}, Deaths) == Number Of Deaths({p0})
                 && Player Stat({p0}, Final Blows) == Number Of Final Blows({p0});
             Global.e = Player Stat({p0}, All Damage Dealt);
             Damage({p1}, {p0}, 10);
             Damage({p1}, {p0}, 10);
             Global.b = Player Stat({p0}, All Damage Dealt) >= Global.e
                 && Player Stat({p0}, All Damage Dealt) == Round To Integer(Player Stat({p0}, All Damage Dealt), Down);
             Global.c = Player Hero Stat({p0}, Hero(Ana), Eliminations) <= Number Of Eliminations({p0});
             Create Dummy Bot(Hero(Ana), Team 2, -1, Vector(0, 0, 0), Vector(0, 0, 0));
             Global.f = Last Created Entity;
             Global.d = Number Of Deaths(Global.f) + Number Of Eliminations(Global.f)
                 + Player Stat(Global.f, Healing Dealt);",
            p0 = player(0),
            p1 = player(1)
        ),
        10,
    );
    assert_eq!(&globals(&o)[..4], ["True", "True", "True", "0"]);
}
