//! Held oracle values and the state each one depends on (S2, "stable
//! oracle values", third round).
//!
//! A held stand-in (`oracle.rs`: per player, or slow) is a draw that
//! holds. This module says, for every held value, what it is kept for and
//! what may change it, and keeps the state that does:
//!
//! * [`SPECS`]: each held value's [`Scope`] (each player it names, each
//!   entity, or the match), the [`Range`] of numbers a draw may take, so
//!   that a count is a whole number and not negative, and its
//!   [`Source`]: drawn, or derived from state the simulator models.
//! * [`CHANGES`]: each action that changes a held value in game, and what
//!   the simulator does about it ([`Change`]): sets the value the action
//!   gives, draws it again because the result cannot be known, derives it
//!   from modelled state the action changes, or does not follow it, in
//!   which case the run records the action as ignored (`ignored:<action>`
//!   in the ledger) rather than invent a transition.
//! * [`Held`]: the values actions set, how often each value was drawn
//!   again for each player or for the match, and what the world's deaths
//!   added to each player's counts.
//!
//! Each value has its own state, kept per player, entity or match: an
//! action reaches only the values its row names, for only the players its
//! first argument names. Tests check every row, and that nothing else
//! moves (`oracle_tests.rs`).
//!
//! What is derived, and from what:
//! * `Entity Exists`: true for an entity the simulator tracks
//!   (`entities.rs`) while it is alive, false once destroyed, and for a
//!   player, whether the player is in the match; null is no entity. Other
//!   entities (those that end by themselves, projectiles, dummy bots'
//!   handles) are drawn, held for the entity.
//! * `Max Health of Type`: the world's `Max Health`, split between health,
//!   armour and shields by a draw for the player and hero, so the three
//!   add up to it (the split is an assumption: at least half is health).
//!   `Set Max Health` changes it through the world; health pools change
//!   neither (the world ignores them, and the run records it).
//! * `Number of Deaths`, `Number of Eliminations`, `Number of Final
//!   Blows`: a drawn count at the start, plus the world's deaths since:
//!   one death for the victim, and for the player credited with a kill,
//!   one elimination and one final blow.

use super::oracle::{key, players_in, slow_epoch};
use super::value::Value;
use overrust_catalog::{ActionId, EnumId, ValueId, catalog};
use std::collections::HashMap;
use std::sync::OnceLock;

/// What a held value is kept for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Each player it names (its first parameter).
    Player,
    /// Each entity it names.
    Entity,
    /// The match.
    Match,
}

/// The numbers a drawn stand-in may take. Bounds are arbitrary unless
/// the value's definition gives them; non-numbers ignore it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Range {
    /// -100 to 100 in tenths, as other stand-ins.
    Any,
    /// Whole numbers from the first to the second.
    Whole(u16, u16),
    /// 0 to 1000 in tenths.
    NotNegative,
}

/// Where a held value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// Drawn, and kept as its class says unless an action changes it.
    Drawn,
    /// Derived from modelled state where it can be (module docs).
    Derived,
}

/// A held value: what it is kept for, the numbers it takes, its source.
pub(crate) struct Spec {
    pub value: &'static str,
    pub scope: Scope,
    pub range: Range,
    pub source: Source,
}

const fn spec(value: &'static str, scope: Scope, range: Range, source: Source) -> Spec {
    Spec {
        value,
        scope,
        range,
        source,
    }
}

/// Every held value. A test checks that each per-player and slow value is
/// here once, and nothing else.
pub(crate) const SPECS: &[Spec] = {
    use Range::{Any, NotNegative, Whole};
    use Scope::{Entity, Match, Player};
    use Source::{Derived, Drawn};
    &[
        spec("max_health_of_type", Player, Any, Derived),
        spec("max_ammo", Player, Whole(0, 50), Drawn),
        spec("allowed_heroes", Player, Any, Drawn),
        spec("weapon", Player, Whole(1, 2), Drawn),
        spec("has_status", Player, Any, Drawn),
        spec("number_of_deaths", Player, Whole(0, 20), Derived),
        spec("number_of_eliminations", Player, Whole(0, 20), Derived),
        spec("number_of_final_blows", Player, Whole(0, 20), Derived),
        spec("player_stat", Player, NotNegative, Drawn),
        spec("player_hero_stat", Player, NotNegative, Drawn),
        spec("is_duplicating", Player, Any, Drawn),
        spec("hero_being_duplicated", Player, Any, Drawn),
        spec("is_portrait_on_fire", Player, Any, Drawn),
        spec("entity_exists", Entity, Any, Derived),
        spec("assist_count", Match, Whole(0, 8), Drawn),
        spec("player_carrying_flag", Match, Any, Drawn),
        spec("match_round", Match, Whole(1, 5), Drawn),
        spec("is_team_on_offense", Match, Any, Drawn),
        spec("is_team_on_defense", Match, Any, Drawn),
        spec("is_control_mode_point_locked", Match, Any, Drawn),
        spec("control_mode_scoring_team", Match, Any, Drawn),
        spec("objective_index", Match, Whole(0, 2), Drawn),
        spec("objective_position", Match, Any, Drawn),
        spec("is_objective_complete", Match, Any, Drawn),
        spec("is_flag_at_base", Match, Any, Drawn),
        spec("is_flag_being_carried", Match, Any, Drawn),
        spec("is_ctf_mode_in_sudden_death", Match, Any, Drawn),
    ]
};

/// What an action that sets a value sets it to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum To {
    /// Its argument.
    Arg(usize),
    /// Its argument, a hero or heroes, as a list of heroes.
    Heroes(usize),
    /// Every hero.
    AllHeroes,
    True,
    False,
}

/// How long a value an action set holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lasts {
    /// Until another action sets it.
    Always,
    /// While the player plays the hero it played when it was set.
    SameHero,
    /// For the seconds of an argument (none if not positive: then drawn
    /// again).
    Seconds(usize),
    /// Until the value's next slow draw: play may change it again.
    SlowDraw,
}

/// What an action does to a held value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// Sets it, for the players of argument 0, the variant named by
    /// argument `key` (a status, a clip).
    Sets {
        to: To,
        key: Option<usize>,
        lasts: Lasts,
    },
    /// Changes it to what the simulator cannot know: drawn again, for the
    /// players of argument 0, or the match.
    Redraws,
    /// Changes modelled state it is derived from.
    Derived,
    /// Changes it in game; not followed, and the run records the action
    /// as ignored.
    NotFollowed(&'static str),
}

/// The values a row of [`CHANGES`] reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Value(&'static str),
    /// Every drawn value kept for the match except `Assist Count`: the
    /// round, objectives and flags.
    MatchState,
    /// The phases (`Is Between Rounds` and the others): false throughout
    /// (`oracle.rs`).
    Phases,
}

const POOLS: &str =
    "the world's Max Health does not count health pools either: the world ignores them";
const PHASES: &str = "the phases stay false: the simulator's game is always in progress";
const PRESENCE: &str = "the world keeps the player in the match: the world ignores it";
const ASSISTS: &str = "what an assist credits at a kill is not modelled";

/// Every action that changes a held value in game, and what the simulator
/// does about it. Creating and destroying tracked entities (`entities.rs`)
/// changes `Entity Exists` (derived) and is not repeated here.
pub(crate) const CHANGES: &[(&str, Of, Change)] = {
    use Change::{Derived, NotFollowed, Redraws, Sets};
    use Of::{MatchState, Phases, Value as V};
    &[
        (
            "set_max_ammo",
            V("max_ammo"),
            Sets {
                to: To::Arg(2),
                key: Some(1),
                lasts: Lasts::SameHero,
            },
        ),
        (
            "set_player_allowed_heroes",
            V("allowed_heroes"),
            Sets {
                to: To::Heroes(1),
                key: None,
                lasts: Lasts::Always,
            },
        ),
        (
            "reset_player_hero_availability",
            V("allowed_heroes"),
            Sets {
                to: To::AllHeroes,
                key: None,
                lasts: Lasts::Always,
            },
        ),
        (
            "set_status",
            V("has_status"),
            Sets {
                to: To::True,
                key: Some(2),
                lasts: Lasts::Seconds(3),
            },
        ),
        (
            "clear_status",
            V("has_status"),
            Sets {
                to: To::False,
                key: Some(1),
                lasts: Lasts::SlowDraw,
            },
        ),
        ("set_weapon", V("weapon"), Redraws),
        ("set_max_health", V("max_health_of_type"), Derived),
        (
            "add_health_pool_to_player",
            V("max_health_of_type"),
            NotFollowed(POOLS),
        ),
        (
            "remove_health_pool_from_player",
            V("max_health_of_type"),
            NotFollowed(POOLS),
        ),
        (
            "remove_all_health_pools_from_player",
            V("max_health_of_type"),
            NotFollowed(POOLS),
        ),
        // The hero a player plays: modelled in the scripted world, ignored
        // in the others. The values below are kept per hero.
        (
            "start_forcing_player_to_be_hero",
            V("max_health_of_type"),
            Derived,
        ),
        ("start_forcing_player_to_be_hero", V("max_ammo"), Derived),
        ("start_forcing_player_to_be_hero", V("weapon"), Derived),
        (
            "stop_forcing_player_to_be_hero",
            V("max_health_of_type"),
            Derived,
        ),
        ("stop_forcing_player_to_be_hero", V("max_ammo"), Derived),
        ("stop_forcing_player_to_be_hero", V("weapon"), Derived),
        // Who is in the match: modelled in the scripted and bot worlds.
        ("create_dummy_bot", V("entity_exists"), Derived),
        ("destroy_dummy_bot", V("entity_exists"), Derived),
        ("destroy_all_dummy_bots", V("entity_exists"), Derived),
        ("remove_player", V("entity_exists"), NotFollowed(PRESENCE)),
        ("start_assist", V("assist_count"), Redraws),
        ("stop_assist", V("assist_count"), Redraws),
        ("stop_all_assists", V("assist_count"), Redraws),
        ("start_assist", V("player_stat"), NotFollowed(ASSISTS)),
        ("stop_assist", V("player_stat"), NotFollowed(ASSISTS)),
        ("stop_all_assists", V("player_stat"), NotFollowed(ASSISTS)),
        ("declare_round_victory", MatchState, Redraws),
        ("declare_round_draw", MatchState, Redraws),
        ("declare_match_draw", MatchState, Redraws),
        ("declare_player_victory", MatchState, Redraws),
        ("declare_team_victory", MatchState, Redraws),
        ("go_to_assemble_heroes", MatchState, Redraws),
        ("restart_match", MatchState, Redraws),
        ("start_game_mode", MatchState, Redraws),
        ("return_to_lobby", MatchState, Redraws),
        ("declare_round_victory", Phases, NotFollowed(PHASES)),
        ("declare_round_draw", Phases, NotFollowed(PHASES)),
        ("declare_match_draw", Phases, NotFollowed(PHASES)),
        ("declare_player_victory", Phases, NotFollowed(PHASES)),
        ("declare_team_victory", Phases, NotFollowed(PHASES)),
        ("go_to_assemble_heroes", Phases, NotFollowed(PHASES)),
        ("restart_match", Phases, NotFollowed(PHASES)),
        ("start_game_mode", Phases, NotFollowed(PHASES)),
        ("return_to_lobby", Phases, NotFollowed(PHASES)),
        (
            "enable_built_in_game_mode_completion",
            Phases,
            NotFollowed(PHASES),
        ),
        (
            "disable_built_in_game_mode_completion",
            Phases,
            NotFollowed(PHASES),
        ),
    ]
};

/// Held values no action changes: play the simulator does not model
/// changes them (an Echo duplicating, a portrait on fire, flags carried).
pub(crate) const NO_ACTION: &[&str] = &[
    "is_duplicating",
    "hero_being_duplicated",
    "is_portrait_on_fire",
];

/// The value of [`SPECS`] for `v`, if held.
pub(crate) fn spec_of(v: ValueId) -> Option<&'static Spec> {
    static T: OnceLock<Vec<Option<u8>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![None; c.values.len()];
        for (i, s) in SPECS.iter().enumerate() {
            if let Some(v) = c.value_by_ident(s.value) {
                t[usize::from(v.0)] = Some(i as u8);
            }
        }
        t
    })
    .get(usize::from(v.0))
    .copied()
    .flatten()
    .map(|i| &SPECS[usize::from(i)])
}

/// What an action does, resolved to value ids.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Row {
    pub value: ValueId,
    pub change: Change,
}

/// Rows of an action, by action id; and whether the action is not
/// followed for some value.
fn rows(id: ActionId) -> (&'static [Row], bool) {
    static T: OnceLock<Vec<(Vec<Row>, bool)>> = OnceLock::new();
    let t = T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![(Vec::new(), false); c.actions.len()];
        for &(a, of, change) in CHANGES {
            let Some(id) = c.action_by_ident(a) else {
                continue;
            };
            let slot = &mut t[usize::from(id.0)];
            if matches!(change, Change::NotFollowed(_)) {
                slot.1 = true;
            }
            let values: Vec<&str> = match of {
                Of::Value(v) => vec![v],
                Of::MatchState => SPECS
                    .iter()
                    .filter(|s| s.scope == Scope::Match && s.value != "assist_count")
                    .map(|s| s.value)
                    .collect(),
                Of::Phases => Vec::new(),
            };
            for v in values {
                if let Some(value) = c.value_by_ident(v) {
                    slot.0.push(Row { value, change });
                }
            }
        }
        t
    });
    t.get(usize::from(id.0))
        .map_or((&[], false), |(r, n)| (r.as_slice(), *n))
}

/// The key of a held value's variant: its arguments after the player (a
/// status, a clip, a health type), hashed as the oracle hashes them.
pub(crate) fn variant_key<'a>(args: impl IntoIterator<Item = &'a Value>) -> u64 {
    let mut h = 0x9e37_79b9_7f4a_7c15;
    args.into_iter().for_each(|a| key(a, &mut h));
    h
}

/// The scope key of the match.
const MATCH: u32 = u32::MAX;

/// A value an action set.
#[derive(Clone, Debug)]
struct Known {
    value: Value,
    /// Holds while the player plays this hero.
    hero: Option<u16>,
    /// Holds before this tick.
    until: Option<u32>,
    /// Holds while the value's slow draw is this one.
    epoch: Option<u32>,
}

/// The state held values depend on. Every counting mode runs the same
/// actions and deaths, so the state, and the draws, are the same in each.
#[derive(Clone, Debug, Default)]
pub(crate) struct Held {
    /// Values actions set: (value, player, variant).
    known: HashMap<(u16, u32, u64), Known>,
    /// How often an action drew a value again: (value, player or match).
    redrawn: HashMap<(u16, u32), u32>,
    /// Per player: deaths, eliminations and final blows the world made.
    counted: Vec<[u32; 3]>,
}

/// What [`Held::action`] needs of the world.
pub(crate) struct Ctx<'a> {
    pub tick: u32,
    /// The players, with the hero each plays.
    pub players: &'a [super::SimPlayer],
    pub hero_enum: EnumId,
}

impl Held {
    pub(crate) fn new(players: usize) -> Held {
        Held {
            counted: vec![[0; 3]; players],
            ..Held::default()
        }
    }

    /// Whether no action has set or drawn again any value.
    pub(crate) fn untouched(&self) -> bool {
        self.known.is_empty() && self.redrawn.is_empty()
    }

    /// An action ran with these arguments. Returns whether it changes a
    /// held value in game that the simulator does not follow.
    pub(crate) fn action(&mut self, id: ActionId, args: &[Value], cx: &Ctx) -> bool {
        let (rows, not_followed) = rows(id);
        if rows.is_empty() {
            return not_followed;
        }
        let mut ps = Vec::new();
        if let Some(a) = args.first() {
            players_in(a, &mut ps);
        }
        for r in rows {
            let scope = spec_of(r.value).map_or(Scope::Match, |s| s.scope);
            match r.change {
                Change::Sets { to, key, lasts } => {
                    self.set(r.value, &ps, args, cx, (to, key, lasts))
                }
                Change::Redraws if scope == Scope::Player => {
                    for &p in &ps {
                        *self.redrawn.entry((r.value.0, u32::from(p))).or_default() += 1;
                    }
                }
                Change::Redraws => *self.redrawn.entry((r.value.0, MATCH)).or_default() += 1,
                Change::Derived | Change::NotFollowed(_) => {}
            }
        }
        not_followed
    }

    fn set(
        &mut self,
        v: ValueId,
        ps: &[u8],
        args: &[Value],
        cx: &Ctx,
        how: (To, Option<usize>, Lasts),
    ) {
        let (to, key, lasts) = how;
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        let value = match to {
            To::Arg(i) => Value::num(arg(i).to_num()),
            To::Heroes(i) => match arg(i) {
                a @ Value::Array(_) => a,
                Value::Null => Value::array(Vec::new()),
                h => Value::array(vec![h]),
            },
            To::AllHeroes => {
                let n = catalog().enum_(cx.hero_enum).variants.len() as u16;
                Value::array((0..n).map(|k| Value::Enum(cx.hero_enum, k)).collect())
            }
            To::True => Value::Bool(true),
            To::False => Value::Bool(false),
        };
        let variant = variant_key(key.map(arg).as_ref());
        for &p in ps {
            let hero = cx.players.get(usize::from(p)).map(|x| x.hero);
            let entry = (v.0, u32::from(p), variant);
            let known = match lasts {
                Lasts::Always => Known {
                    value: value.clone(),
                    hero: None,
                    until: None,
                    epoch: None,
                },
                Lasts::SameHero => Known {
                    value: value.clone(),
                    hero,
                    until: None,
                    epoch: None,
                },
                Lasts::Seconds(i) => {
                    let ticks = (arg(i).to_num() / super::TICK).round();
                    if ticks.is_nan() || ticks < 1.0 {
                        // No status for a while: what it leaves is not known.
                        self.known.remove(&entry);
                        *self.redrawn.entry((v.0, u32::from(p))).or_default() += 1;
                        continue;
                    }
                    Known {
                        value: value.clone(),
                        hero: None,
                        until: Some(
                            cx.tick
                                .saturating_add(ticks.min(f64::from(u32::MAX)) as u32),
                        ),
                        epoch: None,
                    }
                }
                Lasts::SlowDraw => Known {
                    value: value.clone(),
                    hero: None,
                    until: None,
                    epoch: Some(slow_epoch(v, cx.tick)),
                },
            };
            self.known.insert(entry, known);
        }
    }

    /// A death the world made: the victim's, and the kill of the player
    /// credited. Player statistics are drawn again for both.
    pub(crate) fn died(&mut self, victim: usize, by: Option<usize>) {
        if let Some(c) = self.counted.get_mut(victim) {
            c[0] += 1;
        }
        let stats = stat_values();
        let mut redraw = |p: usize| {
            for &v in &stats {
                *self.redrawn.entry((v, p as u32)).or_default() += 1;
            }
        };
        redraw(victim);
        if let Some(k) = by.filter(|&k| k != victim) {
            if let Some(c) = self.counted.get_mut(k) {
                c[1] += 1;
                c[2] += 1;
            }
            redraw(k);
        }
    }

    /// The value an action set for player `p`'s variant, if it still holds.
    pub(crate) fn known(
        &self,
        v: ValueId,
        p: u8,
        variant: u64,
        tick: u32,
        hero: u16,
    ) -> Option<&Value> {
        let k = self.known.get(&(v.0, u32::from(p), variant))?;
        let holds = k.hero.is_none_or(|h| h == hero)
            && k.until.is_none_or(|t| tick < t)
            && k.epoch.is_none_or(|e| e == slow_epoch(v, tick));
        holds.then_some(&k.value)
    }

    /// How often value `v` was drawn again for player `p`, or the match.
    pub(crate) fn redrawn(&self, v: ValueId, p: Option<u8>) -> u32 {
        let scope = p.map_or(MATCH, u32::from);
        self.redrawn.get(&(v.0, scope)).copied().unwrap_or(0)
    }

    /// What the world's deaths added to count `v` of player `p`.
    pub(crate) fn counted(&self, v: ValueId, p: u8) -> u32 {
        let i = match catalog().value(v).ident {
            "number_of_deaths" => 0,
            "number_of_eliminations" => 1,
            "number_of_final_blows" => 2,
            _ => return 0,
        };
        self.counted.get(usize::from(p)).map_or(0, |c| c[i])
    }
}

/// Held values a death the world makes draws again, for the victim and
/// the player credited: what it adds to them is not modelled.
pub(crate) const BY_DEATHS: [&str; 2] = ["player_stat", "player_hero_stat"];

fn stat_values() -> [u16; 2] {
    static T: OnceLock<[u16; 2]> = OnceLock::new();
    *T.get_or_init(|| {
        let c = catalog();
        BY_DEATHS.map(|i| c.value_by_ident(i).map_or(u16::MAX, |v| v.0))
    })
}

/// A split of a player's maximum health between health, armour and
/// shields (variants 0, 1, 2 of the health type), from a draw `h`: at
/// least half is health (an assumption), and the three add up to `max`.
pub(crate) fn split(max: f64, h: u64, variant: u16) -> Option<f64> {
    let u = |s: u32| ((h >> s) % 1001) as f64 / 1000.0;
    let health_share = 0.5 + 0.5 * u(0);
    let armour = (max * (1.0 - health_share) * u(20)).round();
    let shields = (max * (1.0 - health_share)).round() - armour;
    match variant {
        0 => Some(max - armour - shields),
        1 => Some(armour),
        2 => Some(shields),
        _ => None,
    }
}

/// `Max Health of Type`.
pub(crate) fn max_health_of_type() -> ValueId {
    static T: OnceLock<ValueId> = OnceLock::new();
    *T.get_or_init(|| catalog().must_value("max_health_of_type"))
}

impl<const OBS: bool> super::Sim<'_, OBS>
where
    Self: super::debug::Hooks,
{
    /// A held value that modelled state or an action settles: no draw,
    /// and nothing for the ledger.
    pub(crate) fn held_settled(&self, v: ValueId, s: &Spec, args: &[Value]) -> Option<Value> {
        if s.scope == Scope::Entity {
            return match args.first()? {
                Value::Opaque(h) => self.live.exists(*h).map(Value::Bool),
                Value::Player(p) => {
                    let k = usize::from(*p);
                    Some(Value::Bool(k < self.world.len() && !self.is_gone(k)))
                }
                Value::Null => Some(Value::Bool(false)),
                _ => None,
            };
        }
        if s.scope != Scope::Player || self.held.untouched() {
            return None;
        }
        let Value::Player(p) = args.first()? else {
            return None;
        };
        let hero = self.world.get(usize::from(*p))?.hero;
        self.held
            .known(v, *p, variant_key(&args[1..]), self.tick, hero)
            .cloned()
    }

    /// `Max Health of Type` of a player: the world's `Max Health`, split
    /// by a draw for the player and the hero it plays ([`split`]).
    pub(crate) fn max_health_split(&self, args: &[Value], mut h: u64) -> Option<Value> {
        let (Some(Value::Player(p)), Some(Value::Enum(_, k))) = (args.first(), args.get(1)) else {
            return None;
        };
        let pl = self.world.get(usize::from(*p))?;
        Value::Player(*p).hash_into(&mut h);
        Value::Num(f64::from(pl.hero)).hash_into(&mut h);
        split(pl.max_health, super::oracle::finish(h), *k).map(Value::num)
    }
}

/// The audit as `docs/fidelity.md` lists it.
pub(crate) fn describe(s: &mut String) {
    use std::fmt::Write as _;
    let c = catalog();
    let value = |i: &str| {
        c.value_by_ident(i)
            .map_or_else(|| i.to_string(), |v| c.value(v).wname.to_string())
    };
    let action = |i: &str| {
        c.action_by_ident(i)
            .map_or_else(|| i.to_string(), |a| c.action(a).wname.to_string())
    };
    let _ = writeln!(
        s,
        "\nWhat each held value is kept for, the numbers a draw takes (bounds are arbitrary unless the definition gives them), and where it comes from. A value is kept for each player it names, each entity, or the match; an action reaches only the values its row below names, for the players of its first argument, or the match.\n"
    );
    let _ = writeln!(
        s,
        "| Value | Kept for | Numbers | Source |\n|---|---|---|---|"
    );
    for sp in SPECS {
        let range = match sp.range {
            Range::Any => "-".to_string(),
            Range::Whole(a, b) => format!("whole, {a} to {b}"),
            Range::NotNegative => "0 to 1000".to_string(),
        };
        let _ = writeln!(
            s,
            "| `{}` | {:?} | {range} | {:?} |",
            value(sp.value),
            sp.scope,
            sp.source
        );
    }
    let _ = writeln!(s, "\n| Action | Value | Change |\n|---|---|---|");
    for &(a, of, change) in CHANGES {
        let of = match of {
            Of::Value(v) => format!("`{}`", value(v)),
            Of::MatchState => "the round, objectives and flags".to_string(),
            Of::Phases => "the phases".to_string(),
        };
        let change = match change {
            Change::Sets { to, key, lasts } => {
                let to = match to {
                    To::Arg(i) | To::Heroes(i) => format!("argument {}", i + 1),
                    To::AllHeroes => "every hero".to_string(),
                    To::True => "true".to_string(),
                    To::False => "false".to_string(),
                };
                let key = key.map_or(String::new(), |k| format!(", for argument {}", k + 1));
                let lasts = match lasts {
                    Lasts::Always => "until set again".to_string(),
                    Lasts::SameHero => "while the hero is the same".to_string(),
                    Lasts::Seconds(i) => format!("for argument {} seconds", i + 1),
                    Lasts::SlowDraw => "until the next slow draw".to_string(),
                };
                format!("sets it to {to}{key}, {lasts}")
            }
            Change::Redraws => "drawn again (the result is not known)".to_string(),
            Change::Derived => "derived from modelled state".to_string(),
            Change::NotFollowed(why) => format!("not followed, recorded as ignored: {why}"),
        };
        let _ = writeln!(s, "| `{}` | {of} | {change} |", action(a));
    }
    let none: Vec<String> = NO_ACTION
        .iter()
        .map(|&i| format!("`{}`", value(i)))
        .collect();
    let _ = writeln!(
        s,
        "\nCreating and destroying the entities the simulator tracks changes `Entity Exists`. A death the world makes adds one death to the victim, one elimination and one final blow to the player credited, and draws both players' statistics again. Held values no action changes (play the simulator does not model changes them): {}; and every static value.",
        none.join(", ")
    );
}

#[cfg(test)]
mod tests {
    use super::super::eval::{Op, ops};
    use super::super::oracle::{Hold, hold};
    use super::*;

    #[test]
    fn every_held_value_has_one_spec() {
        let c = catalog();
        for (i, op) in ops().iter().enumerate() {
            let v = ValueId(i as u16);
            let ident = c.value(v).ident;
            let n = SPECS.iter().filter(|s| s.value == ident).count();
            let held = matches!(op, Op::Oracle) && matches!(hold(v), Hold::PerPlayer | Hold::Slow);
            assert_eq!(n, usize::from(held), "{ident}");
        }
    }

    #[test]
    fn the_audit_names_catalog_actions_and_values() {
        let c = catalog();
        for &(a, of, change) in CHANGES {
            let id = c.action_by_ident(a).unwrap_or_else(|| panic!("{a}"));
            if let Of::Value(v) = of {
                let v = c.value_by_ident(v).unwrap_or_else(|| panic!("{v}"));
                assert!(spec_of(v).is_some(), "{a}");
                // A key names a parameter of the action.
                if let Change::Sets {
                    key: Some(k),
                    to: To::Arg(i) | To::Heroes(i),
                    ..
                } = change
                {
                    assert!(c.action(id).params.len() > k.max(i), "{a}");
                }
            }
        }
        for &i in NO_ACTION {
            assert!(!CHANGES.iter().any(|&(_, of, _)| of == Of::Value(i)), "{i}");
        }
        // Every held value either has a row, is derived, or no action
        // changes it.
        for s in SPECS {
            let rowed = CHANGES.iter().any(|&(_, of, _)| {
                of == Of::Value(s.value)
                    || (of == Of::MatchState
                        && s.scope == Scope::Match
                        && s.value != "assist_count")
            });
            let derived = s.source == Source::Derived;
            assert!(
                rowed || derived || NO_ACTION.contains(&s.value) || BY_DEATHS.contains(&s.value),
                "{} is not audited",
                s.value
            );
        }
    }

    #[test]
    fn a_split_adds_up_and_is_mostly_health() {
        for h in [0, 1, u64::MAX, 0x1234_5678_9abc_def0] {
            for max in [0.0, 1.0, 200.0, 650.0] {
                let parts: Vec<f64> = (0..3).map(|k| split(max, h, k).unwrap()).collect();
                assert_eq!(parts.iter().sum::<f64>(), max);
                assert!(parts.iter().all(|&x| x >= 0.0), "{parts:?}");
                assert!(parts[0] >= max / 2.0 - 1.0, "{parts:?}");
            }
        }
        assert_eq!(split(100.0, 0, 3), None);
    }
}
