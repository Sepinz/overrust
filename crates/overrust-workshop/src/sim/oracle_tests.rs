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

/// ctions in a global rule, from the tick after its first pass: the
/// first pass sees no player (s1-init-order), these act on players.
fn program(actions: &str) -> crate::ir::Program {
    parse(&format!(
        "variables {{ global: 0: a 1: b 2: c 3: d 4: e 5: f }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.016, Ignore Condition); {actions} }} }}"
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
    run_with(actions, ticks, Config::from_start().players)
}

/// As [`run`], with these players.
fn run_with(actions: &str, ticks: u32, players: Vec<SimPlayer>) -> Vec<String> {
    let o = simulate(
        &program(actions),
        &Config {
            ticks,
            players,
            ..Config::from_start()
        },
    );
    globals(&o)
}

fn player(k: u8) -> String {
    format!("{P}{k})")
}

// ---------------------------------------------------------------------
// The audit, through the path every action that acts on the game takes.

/// An argument of type `ty`: player `p`, the first variant of an enum, 5,
/// an entity no run made. An action's hero and team are ones the probed
/// players do not play or belong to (hero 7, Team 2), so that forcing a
/// hero or moving a team changes something.
fn probe_arg(sim: &Sim<'_, false>, ty: Ty, p: u8, action: bool) -> Value {
    let one = match ty.base {
        BaseTy::Player | BaseTy::Players => Value::Player(p),
        BaseTy::Literal(e) => Value::Enum(e, 0),
        BaseTy::Hero => Value::Enum(sim.sp.hero_enum, if action { 7 } else { 1 }),
        BaseTy::Team => Value::Enum(sim.sp.team_enum, if action { 2 } else { 0 }),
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

/// An action's probe arguments: its first player parameter names player
/// 1, the next player 2, the next player 3, so that a victim and its
/// killer, a target and its assister, are different players; player 0 is
/// never named.
fn action_args(sim: &Sim<'_, false>, id: ActionId) -> Vec<Value> {
    let mut next = 1;
    catalog()
        .action(id)
        .params
        .iter()
        .map(|q| {
            let p = next;
            if matches!(q.ty.base, BaseTy::Player | BaseTy::Players) {
                next += 1;
            }
            probe_arg(sim, q.ty, p, true)
        })
        .collect()
}

/// A probe: a held value, the player it is kept for (if any), its
/// arguments.
type Probe = (ValueId, Option<u8>, Vec<Value>);

/// Every held value: for each player when kept per player, for each team
/// when it takes one, for two variants when it has them (a status, a
/// clip: the first enum variant and the second, 5 and 6), and `Entity
/// Exists` of each player.
fn probes(sim: &Sim<'_, false>) -> Vec<Probe> {
    let c = catalog();
    let mut out = Vec::new();
    for s in SPECS {
        let v = c.value_by_ident(s.value).unwrap();
        let params = &c.value(v).params;
        let players: Vec<Option<u8>> = if s.scope == Scope::Player {
            (0..sim.world.len() as u8).map(Some).collect()
        } else {
            vec![None]
        };
        let teams: Vec<u16> = if params.iter().any(|q| q.ty.base == BaseTy::Team) {
            vec![0, 1, 2]
        } else {
            vec![0]
        };
        // The first parameter after the player that names a variant.
        let variant = params.iter().skip(1).position(|q| {
            q.ty.depth == 0 && matches!(q.ty.base, BaseTy::Literal(_) | BaseTy::Number)
        });
        for p in players {
            for &team in &teams {
                for second in [false, true] {
                    if second && variant.is_none() {
                        continue;
                    }
                    let args = params
                        .iter()
                        .enumerate()
                        .map(|(i, q)| match q.ty.base {
                            BaseTy::Team => Value::Enum(sim.sp.team_enum, team),
                            BaseTy::Literal(e) if second && Some(i) == variant.map(|k| k + 1) => {
                                Value::Enum(e, 1)
                            }
                            BaseTy::Number if second && Some(i) == variant.map(|k| k + 1) => {
                                Value::num(6.0)
                            }
                            _ => probe_arg(sim, q.ty, p.unwrap_or(0), false),
                        })
                        .collect();
                    out.push((v, p, args));
                }
            }
        }
        if s.scope == Scope::Entity {
            for k in 0..sim.world.len() as u8 {
                out.push((v, None, vec![Value::Player(k)]));
            }
        }
    }
    out
}

fn read(sim: &mut Sim<'_, false>, probes: &[Probe]) -> Vec<String> {
    probes
        .iter()
        .map(|(v, _, a)| sim.oracle_typed(*v, a, None).to_string())
        .collect()
}

/// The worlds the probes run in: the default, the scripted world (heroes,
/// teams, bots), and the world with bots only.
fn worlds() -> [(&'static str, Config); 3] {
    let base = Config::from_start();
    [
        ("default", base.clone()),
        (
            "scripted",
            Config {
                scripted: true,
                ..base.clone()
            },
        ),
        ("bots", Config { bots: true, ..base }),
    ]
}

/// Held state before the probed action, so that an action that clobbers
/// it shows: for every player, both probed variants of every value an
/// action sets, set through the world's path to values that differ by
/// player and variant (`Max Ammo` 10 + 4p and 11 + 4p, `Weapon` 10 + p, a
/// status set and another cleared, allowed heroes the hero played and the
/// next); the heroes of players 0 and 2 changed once before that; a death
/// of player 2 credited to player 3; player 3 joined during the run.
fn preset(sim: &mut Sim<'_, false>) {
    let c = catalog();
    let id = |a: &str| c.action_by_ident(a).unwrap();
    let BaseTy::Literal(statuses) = c.action(id("clear_status")).params[1].ty.base else {
        panic!("a status is an enum");
    };
    let status = |k| Value::Enum(statuses, k);
    sim.held.hero_changed(0);
    sim.held.hero_changed(2);
    let n = sim.world.len() as u8;
    let heroes = c.enum_(sim.sp.hero_enum).variants.len() as u16;
    for p in 0..n {
        let pl = Value::Player(p);
        let f = f64::from(p);
        let hero = sim.world[usize::from(p)].hero;
        let at = sim.here();
        let run = |sim: &mut Sim<'_, false>, a: &str, args: Vec<Value>| {
            sim.world_effects(id(a), &args, at);
        };
        run(
            sim,
            "set_max_ammo",
            vec![pl.clone(), Value::num(5.0), Value::num(10.0 + 4.0 * f)],
        );
        run(
            sim,
            "set_max_ammo",
            vec![pl.clone(), Value::num(6.0), Value::num(11.0 + 4.0 * f)],
        );
        run(sim, "set_weapon", vec![pl.clone(), Value::num(10.0 + f)]);
        run(
            sim,
            "set_status",
            vec![pl.clone(), Value::Null, status(0), Value::num(9999.0)],
        );
        run(sim, "clear_status", vec![pl.clone(), status(1)]);
        let allowed = Value::array(vec![
            Value::Enum(sim.sp.hero_enum, hero),
            Value::Enum(sim.sp.hero_enum, (hero + 1) % heroes),
        ]);
        run(sim, "set_player_allowed_heroes", vec![pl, allowed]);
    }
    sim.held.died(2, Some(3));
    sim.held.joined(3);
    // What the probed action records, not what the preset did.
    sim.ledger = fidelity::Ledger::new();
}

/// What a row asks of a probe after its action ran: set to a value, drawn
/// again, free to follow modelled state, or unchanged.
fn wanted(sim: &Sim<'_, false>, change: Change, args: &[Value]) -> Option<Value> {
    let c = catalog();
    let Change::Sets { to, .. } = change else {
        return None;
    };
    Some(match to {
        held::To::Arg(i) => Value::num(args[i].to_num()),
        held::To::Heroes(i) => args[i].clone(),
        held::To::AllHeroes => {
            let n = c.enum_(sim.sp.hero_enum).variants.len() as u16;
            Value::array((0..n).map(|h| Value::Enum(sim.sp.hero_enum, h)).collect())
        }
        held::To::True => Value::Bool(true),
        held::To::False => Value::Bool(false),
    })
}

/// The players an argument names.
fn named(a: Option<&Value>) -> Vec<u32> {
    let mut ps = Vec::new();
    if let Some(a) = a {
        super::oracle::players_in(a, &mut ps);
    }
    ps.into_iter().map(u32::from).collect()
}

/// Every key of the held state that moved from `a` to `b` is one the
/// action's rows allow:
/// * a value set: a `Sets` row of that value, for a player of argument 0;
/// * a value drawn again: once, for a `Redraws` row of that value and a
///   player of argument 0 (or the match); or once, for a `Derived` row
///   of the statistics and a player the action names;
/// * a death counted: one, for a player of argument 0, the victim; an
///   elimination and a final blow: one each, for another player it names,
///   the killer;
/// * a hero change: one, for a player of argument 0, where a `Derived`
///   row follows the hero (forcing a hero);
/// * a player joining: only a bot made, past the players there were.
fn moved_as_allowed(
    name: &str,
    rows: &[(Of, Change)],
    args: &[Value],
    a: &held::Snapshot,
    b: &held::Snapshot,
    players: usize,
) {
    let c = catalog();
    let first = named(args.first());
    let all: Vec<u32> = args.iter().flat_map(|x| named(Some(x))).collect();
    let row = |v: u16| {
        let ident = c.value(ValueId(v)).ident;
        rows.iter()
            .filter(|(o, _)| held::reached(*o).contains(&ident))
            .map(|&(_, ch)| ch)
            .collect::<Vec<_>>()
    };
    let keys: std::collections::BTreeSet<_> = a.known.keys().chain(b.known.keys()).collect();
    for k in keys {
        if a.known.get(k) == b.known.get(k) {
            continue;
        }
        let (v, p, _) = *k;
        let ok = first.contains(&p) && row(v).iter().any(|ch| matches!(ch, Change::Sets { .. }));
        assert!(ok, "{name}: set {} for {p}", c.value(ValueId(v)).ident);
    }
    let keys: std::collections::BTreeSet<_> = a.redrawn.keys().chain(b.redrawn.keys()).collect();
    for k in keys {
        let (x, y) = (
            a.redrawn.get(k).copied().unwrap_or(0),
            b.redrawn.get(k).copied().unwrap_or(0),
        );
        if x == y {
            continue;
        }
        let (v, scope, variant) = *k;
        let what = format!(
            "{name}: {} drawn again for {scope} ({variant:x}) {x} to {y}",
            c.value(ValueId(v)).ident
        );
        assert_eq!(y, x + 1, "{what}: more than once");
        let ok = variant == WHOLE
            && row(v).iter().any(|ch| match ch {
                Change::Redraws => scope == MATCH || first.contains(&scope),
                Change::Derived => all.contains(&scope),
                _ => false,
            });
        assert!(ok, "{what}");
    }
    let n = a.players.len().max(b.players.len());
    for p in 0..n {
        let x = a.players.get(p).copied().unwrap_or_default();
        let y = b.players.get(p).copied().unwrap_or_default();
        if x == y {
            continue;
        }
        let pu = p as u32;
        let what = format!("{name}: player {p} {x:?} to {y:?}");
        let follows = |v: &str| {
            let id = c.value_by_ident(v).unwrap().0;
            row(id).contains(&Change::Derived)
        };
        let d = |i: usize| y.0[i] - x.0[i];
        assert!(
            y.0.iter().zip(x.0).all(|(n, m)| *n >= m),
            "{what}: went down"
        );
        if d(0) > 0 {
            assert!(
                d(0) == 1 && first.contains(&pu) && follows("number_of_deaths"),
                "{what}: death"
            );
        }
        if d(1) > 0 || d(2) > 0 {
            assert!(
                d(1) == 1
                    && d(2) == 1
                    && !first.contains(&pu)
                    && all.contains(&pu)
                    && follows("number_of_eliminations")
                    && follows("number_of_final_blows"),
                "{what}: kill"
            );
        }
        if y.1 != x.1 {
            assert!(
                y.1 == x.1 + 1 && first.contains(&pu) && follows("max_ammo"),
                "{what}: hero"
            );
        }
        if y.2 != x.2 {
            assert!(p >= players && follows("entity_exists"), "{what}: joined");
        }
    }
}

/// Every catalog action, run through `Sim::world_effects` (the world, the
/// scripted world, the held state and the entities, as a rule runs it) in
/// each world, from a held state already set for every player and
/// variant ([`preset`]), with its player arguments naming players 1, 2 and
/// 3 in turn ([`action_args`]); then the whole held state, and every held
/// value of every player read again:
/// * every key of the state that moved is one a row allows, by at most
///   one step ([`moved_as_allowed`]): no other value, player, variant or
///   count moved;
/// * a value a row sets has the value set, for the players of argument 0
///   (or the match);
/// * a value a row draws again is drawn again, once, for them;
/// * a value a row derives from modelled state may follow it, for the
///   players the action names (or the match) only, and in the scripted
///   world it does;
/// * every other value of every player keeps its draw: player 0, never
///   named, keeps every one;
/// * the run records the action as ignored where a row does not follow
///   it or the world ignores it.
///
/// The rows are the audit (`held_audit.rs`); what moved is read from the
/// simulator, so an action that changes a held value without a row fails
/// here.
#[test]
fn every_action_moves_only_what_the_audit_says_in_every_world() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    for (world, cfg) in worlds() {
        for k in 0..c.actions.len() {
            let id = ActionId(k as u16);
            let ident = c.action(id).ident;
            let mut sim = Sim::<false>::new(&p, &cfg);
            // Hurt, so that healing heals.
            sim.world[1].health = 150.0;
            preset(&mut sim);
            let players = sim.world.len();
            let probes = probes(&sim);
            let before = read(&mut sim, &probes);
            let state = sim.held.snapshot();
            let ignored = |sim: &Sim<'_, false>| {
                sim.ledger
                    .reliance()
                    .items
                    .iter()
                    .filter(|r| r.dep == fidelity::Dep::Ignored(id))
                    .count()
            };
            let args = action_args(&sim, id);
            let at = sim.here();
            sim.world_effects(id, &args, at);
            let after = read(&mut sim, &probes);
            let rows: Vec<(Of, Change)> = CHANGES
                .iter()
                .filter(|&&(i, _, _)| i == ident)
                .map(|&(_, o, ch)| (o, ch))
                .collect();
            let name = format!("{world}: {ident}");
            moved_as_allowed(&name, &rows, &args, &state, &sim.held.snapshot(), players);
            let first = named(args.first());
            let all: Vec<u32> = args.iter().flat_map(|x| named(Some(x))).collect();
            let mut followed = false;
            for (n, (v, who, _)) in probes.iter().enumerate() {
                let spec = held::spec_of(*v).unwrap();
                let row = rows
                    .iter()
                    .find(|(o, _)| held::reached(*o).contains(&spec.value))
                    .map(|&(_, ch)| ch);
                let scope = who.map_or(MATCH, u32::from);
                let of_match = spec.scope != Scope::Player;
                let named_first = of_match || first.contains(&scope);
                let named_any = of_match || all.contains(&scope);
                let moved = after[n] != before[n];
                let name = format!("{name} on {} for {who:?} ({n})", spec.value);
                match row {
                    Some(ch @ Change::Sets { key, .. }) if named_first => {
                        // The variant the action names is set; the other
                        // keeps what it had.
                        let probed = held::variant_key(probes[n].2.iter().skip(1));
                        let set = held::variant_key(key.map(|i| &args[i]));
                        if probed == set {
                            let want = wanted(&sim, ch, &args).unwrap();
                            assert_eq!(after[n], want.to_string(), "{name}: set");
                        } else {
                            assert!(!moved, "{name}: another variant must not change");
                        }
                    }
                    Some(Change::Redraws) if named_first => {
                        // Drawn again exactly once, for the whole value.
                        let at = if of_match { MATCH } else { scope };
                        let was = state.redrawn.get(&(v.0, at, WHOLE)).copied();
                        let now = sim.held.redrawn(*v, at, WHOLE);
                        assert_eq!(now, was.unwrap_or(0) + 1, "{name}: drawn again");
                    }
                    Some(Change::Derived) if named_any => followed |= moved,
                    _ => assert!(!moved, "{name}: must not change"),
                }
            }
            // A derived row follows the world's state: in the scripted
            // world, where every one is modelled, it moves something. A
            // bot made or destroyed changes `Entity Exists` of the bot,
            // which the probes do not name (tested end to end).
            let bots = [
                "create_dummy_bot",
                "destroy_dummy_bot",
                "destroy_all_dummy_bots",
            ];
            let state_moved = state != sim.held.snapshot();
            if world == "scripted"
                && !bots.contains(&ident)
                && rows.iter().any(|(_, ch)| *ch == Change::Derived)
            {
                assert!(followed || state_moved, "{world}: {ident} follows nothing");
            }
            let recorded = ignored(&sim) > 0;
            let bot_action = cfg.bots && fidelity::is_bot_action(id);
            let unfollowed = rows
                .iter()
                .any(|(_, ch)| matches!(ch, Change::NotFollowed(_)));
            if !bot_action && (unfollowed || fidelity::ignores(id, cfg.scripted)) {
                assert!(recorded, "{world}: {ident} not recorded as ignored");
            }
            if recorded {
                // Allowed heroes without the hero played (hero 7 here).
                assert!(
                    unfollowed
                        || fidelity::ignores(id, cfg.scripted)
                        || ident == "set_player_allowed_heroes",
                    "{world}: {ident} recorded as ignored"
                );
            }
        }
    }
}

/// A death adds to the victim's deaths, and to the credited player's
/// eliminations and final blows; it draws both players' statistics again,
/// and no one else's, and no other value.
#[test]
fn a_death_counts_for_the_victim_and_the_killer_only() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::from_start());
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
    let mut sim = Sim::<false>::new(&p, &Config::from_start());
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
    let mut sim = Sim::<false>::new(&p, &Config::from_start());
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

/// A status set for some seconds holds for them, then is false until an
/// action sets it again; one of no duration leaves what is not known,
/// drawn again.
#[test]
fn a_status_ends_with_its_duration() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::from_start());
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
    let at = |t: u32| sim.held.known(status, 0, variant, t).map(|x| x.to_string());
    assert_eq!(at(ticks - 1).as_deref(), Some("True"));
    for t in [ticks, ticks + 1, ticks + 312, ticks + 100_000] {
        assert_eq!(at(t).as_deref(), Some("False"), "{t}");
    }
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

/// An action's effect on the held state alone.
fn act(sim: &mut Sim<'_, false>, id: ActionId, args: &[Value]) -> bool {
    let cx = held::Ctx {
        tick: sim.tick,
        players: &sim.world,
        hero_enum: sim.sp.hero_enum,
    };
    sim.held.action(id, args, &cx)
}

// ---------------------------------------------------------------------
// End to end: through actions in a program.

#[test]
fn a_destroyed_entity_still_exists_as_the_game_shows() {
    // nulls.ow U14 (2026-12-09): `Entity Exists` of a destroyed effect
    // read True, of a destroyed icon False (p3-destroys-vars.ow D4,
    // 2026-12-13, run 6); of a player, a bot that left or Null it follows presence.
    let g = run(
        "Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, Visible To);
         Global.f = Last Created Entity;
         Global.a = Entity Exists(Global.f);
         Destroy Effect(Global.f);
         Global.b = Entity Exists(Global.f);
         Create Icon(All Players(All Teams), Vector(0, 0, 0), Arrow: Down, Visible To, Color(White), True);
         Global.e = Last Created Entity;
         Destroy All Icons;
         Global.c = !Entity Exists(Global.e);
         Global.d = Entity Exists(Value In Array(All Players(All Teams), 0)) && !Entity Exists(Null);",
        10,
    );
    assert_eq!(&g[..4], ["True", "True", "True", "True"]);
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
            ..Config::from_start()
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
    let mut players = Config::from_start().players;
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
    let statuses = |p: &str| {
        ["Frozen", "Hacked", "Burning", "Stunned", "Asleep", "Rooted"]
            .map(|s| format!("Has Status({p}, {s})"))
            .join(", ")
    };
    let g = run(
        &format!(
            "Global.a = Array({s});
             Wait(1, Ignore Condition);
             Global.b = Array({s}) == Global.a;
             Wait(10, Ignore Condition);
             Global.c = Array({s}) != Global.a;",
            s = statuses(&player(0))
        ),
        900,
    );
    assert_eq!(&g[1..3], ["True", "True"]);
}

/// The match's state holds for the run: no draw moves the round, the
/// sides or a flag on its own; a declare action draws them again.
#[test]
fn the_match_holds_until_an_action_changes_it() {
    let state = "Array(Match Round, Is Team On Offense(Team 1), Is Team On Defense(Team 2),
        Is Flag Being Carried(Team 1), Player Carrying Flag(Team 2), Objective Index,
        Is CTF Mode In Sudden Death)";
    let g = run(
        &format!(
            "Global.a = {state};
             Wait(30, Ignore Condition);
             Global.b = {state} == Global.a;"
        ),
        3000,
    );
    assert_eq!(g[1], "True");
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let mut sim = Sim::<false>::new(&p, &Config::from_start());
    let round = c.must_value("match_round");
    let first = sim.oracle_typed(round, &[], None).to_string();
    for tick in [311, 312, 5_000, 100_000] {
        sim.tick = tick;
        assert_eq!(
            sim.oracle_typed(round, &[], None).to_string(),
            first,
            "{tick}"
        );
    }
    let at = sim.here();
    sim.world_effects(c.must_action("declare_round_draw"), &[], at);
    assert_eq!(sim.held.redrawn(round, MATCH, WHOLE), 1);
}

/// A cleared status stays clear, past every slow draw, until an action
/// sets it again.
#[test]
fn a_cleared_status_stays_clear() {
    let g = run(
        &format!(
            "Clear Status({p}, Hacked);
             Global.a = Has Status({p}, Hacked);
             Wait(1, Ignore Condition);
             Global.b = Has Status({p}, Hacked);
             Wait(10, Ignore Condition);
             Global.c = Has Status({p}, Hacked);
             Set Status({p}, Null, Hacked, 1);
             Global.d = Has Status({p}, Hacked);",
            p = player(0)
        ),
        900,
    );
    assert_eq!(&g[..4], ["False", "False", "False", "True"]);
}

/// Moving a player to another team draws the flags again (what the game
/// does with a flag the player carries is not known), and a carrier is
/// always of another team than the flag's.
#[test]
fn a_team_move_draws_the_flags_again_and_carriers_stay_apart() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let carrier = c.must_value("player_carrying_flag");
    for seed in 0..48u64 {
        let mut sim = Sim::<false>::new(
            &p,
            &Config {
                seed,
                scripted: true,
                ..Config::from_start()
            },
        );
        let te = sim.sp.team_enum;
        let at = sim.here();
        let mv = c.must_action("move_player_to_team");
        for k in 0..4u8 {
            sim.world_effects(
                mv,
                &[
                    Value::Player(k),
                    Value::Enum(te, 2 - u16::from(k % 2)),
                    Value::num(-1.0),
                ],
                at,
            );
            for t in 1..3u16 {
                if let Value::Player(q) = sim.oracle_typed(carrier, &[Value::Enum(te, t)], None) {
                    assert_ne!(
                        u16::from(sim.world[usize::from(q)].team),
                        t,
                        "{seed} {k} {t}"
                    );
                }
            }
        }
        assert_eq!(sim.held.redrawn(carrier, MATCH, WHOLE), 4, "{seed}");
    }
}

/// A hero's counts are a share of the player's: its final blows are no
/// more than its eliminations, and the heroes' counts add up to no more
/// than the player's.
#[test]
fn hero_counts_are_shares_of_the_players() {
    let c = catalog();
    let p = program("Wait(1, Ignore Condition);");
    let (hs, counts) = (
        c.must_value("player_hero_stat"),
        c.must_value("number_of_eliminations"),
    );
    let BaseTy::Literal(st) = c.value(hs).params[2].ty.base else {
        panic!()
    };
    let stat = |i: &str| {
        Value::Enum(
            st,
            c.enum_(st)
                .variants
                .iter()
                .position(|x| x.ident == i)
                .unwrap() as u16,
        )
    };
    for seed in 0..32u64 {
        let mut sim = Sim::<false>::new(
            &p,
            &Config {
                seed,
                ..Config::from_start()
            },
        );
        let he = sim.sp.hero_enum;
        let n = c.enum_(he).variants.len() as u16;
        for k in 0..4u8 {
            let me = Value::Player(k);
            let total = sim
                .oracle_typed(counts, std::slice::from_ref(&me), None)
                .to_num();
            let mut sum = 0.0;
            for h in 0..n {
                let hero = Value::Enum(he, h);
                let mut get = |s: &str| {
                    sim.oracle_typed(hs, &[me.clone(), hero.clone(), stat(s)], None)
                        .to_num()
                };
                let (e, fb) = (get("Eliminations"), get("FinalBlows"));
                assert!(fb <= e, "{seed} {k} {h}: {fb} > {e}");
                sum += e;
            }
            assert!(sum <= total, "{seed} {k}: {sum} > {total}");
        }
    }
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
        ..Config::from_start()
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
            ..Config::from_start()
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
        .enum_(Sim::<false>::new(&p, &Config::from_start()).sp.hero_enum)
        .variants
        .iter()
        .position(|x| x.ident == "Echo")
        .unwrap() as u16;
    for seed in 0..64u64 {
        let mut sim = Sim::<false>::new(
            &p,
            &Config {
                seed,
                ..Config::from_start()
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
    let mut sim = Sim::<false>::new(&p, &Config::from_start());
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
            ..Config::from_start()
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
        &Config::from_start(),
    );
    assert!(ignored(&o, "set_player_allowed_heroes"), "{:?}", o.reliance);
    let o = simulate(
        &program(&format!("Set Player Allowed Heroes({p0}, All Heroes);")),
        &Config::from_start(),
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
        ..Config::from_start()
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
            ..Config::from_start()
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
    let mut sim = Sim::<false>::new(&p, &Config::from_start());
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
                ..Config::from_start()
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
