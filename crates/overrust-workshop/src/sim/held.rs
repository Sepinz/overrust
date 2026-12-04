//! Held oracle values and the state each one depends on (S2, "stable
//! oracle values", third round).
//!
//! A held stand-in (`oracle.rs`: per player, or slow) is a draw that
//! holds. This module says, for every held value, what it is kept for and
//! what may change it, and keeps the state that does:
//!
//! * [`SPECS`]: each held value's [`Scope`] (each player it names, each
//!   entity, or the match), the [`Range`] of numbers a draw may take (a
//!   count is a whole number, not negative), whether it is kept per hero,
//!   and its [`Source`]: drawn, or derived from modelled state, or drawn
//!   together with the values it must agree with ([`Group`]).
//! * [`CHANGES`]: each action that changes a held value in game, and what
//!   the simulator does about it ([`Change`]): sets the value the action
//!   gives, draws it again because the result cannot be known, derives it
//!   from modelled state the action changes, or does not follow it, in
//!   which case the run records the action as ignored (`ignored:<action>`
//!   in the ledger) rather than invent a transition.
//! * [`Held`]: the values actions set, how often each value (or one
//!   variant of it: a status, a clip) was drawn again for each player or
//!   for the match, what the world's deaths added to each player's counts,
//!   and how often each player's hero changed.
//!
//! Each value has its own state, kept per player, variant, entity or
//! match: an action reaches only the values its row names, for only the
//! players its first argument names. Tests apply every audited action
//! and every catalog action outside the audit, and check that nothing
//! else moves (`oracle_tests.rs`).
//!
//! Derived, and drawn together (each an assumption where it says so):
//! * `Entity Exists`: true for an entity the simulator tracks
//!   (`entities.rs`) while it is alive, false once destroyed; for a
//!   player, whether the player is in the match; null is taken to be no
//!   entity. An entity the simulator does not track (one that ends by
//!   itself, a projectile, a dummy bot in a world without bots) gets one
//!   draw, held for the run.
//! * `Max Health of Type`: the world's `Max Health`, split between health,
//!   armour and shields by a draw for the player and hero, so that the
//!   three add up to it (assumed: at least half is health). Health pools
//!   change neither (the world ignores them, and the run records it).
//! * The counts (`Number of Deaths`, `Number of Eliminations`, `Number of
//!   Final Blows`): drawn once for the run (none for a player who joined
//!   during it), final blows no more than eliminations, plus the world's
//!   deaths since: one death for the victim, and, assumed, one elimination
//!   and one final blow for the player credited with the kill. They never
//!   go down.
//! * `Player Stat`: the counts, for the statistics that are counts; for a
//!   percentage (an accuracy), a draw from 0 to 100, drawn again when the
//!   world's damage, healing or deaths involve the player; any other, a
//!   whole number drawn at the start (0 for a player who joined during the
//!   run) that grows by a drawn step of 1 to 50 each time they do: it
//!   never goes down. `Player Hero Stat` likewise, per hero; its counts are
//!   a drawn share of the player's (every hero's grows, not only the hero
//!   played: assumed).
//! * The sides (`Is Team On Offense`, `Is Team On Defense`): one draw for
//!   the match, Team 1 on offense and Team 2 on defense, the other way
//!   round, or neither; never both for a team. `All Teams` is read as
//!   Team 1.
//! * A team's flag (`Is Flag At Base`, `Is Flag Being Carried`, `Player
//!   Carrying Flag`): at base, carried by a player of another team present
//!   in the match, or neither; one draw. The carrier is ranked by the
//!   draw, players present at the start first, so another player joining
//!   or leaving does not move the flag.
//! * Duplicating (`Is Duplicating`, `Hero Being Duplicated`): false, and
//!   null, unless the player plays Echo; then one draw, a hero other than
//!   Echo while duplicating (null otherwise: assumed).

use super::oracle::{finish, key, players_in, slow_epoch};
use super::value::Value;
use overrust_catalog::{ActionId, BaseTy, EnumId, ValueId, catalog};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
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
}

/// Values drawn together, so that they agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Counts,
    Sides,
    Flag,
    Duplicate,
}

/// Where a held value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// Drawn, and kept as its class says unless an action changes it.
    Drawn,
    /// Derived from modelled state where it can be (module docs).
    Derived,
    /// Drawn with the other values of its group (module docs).
    Joint(Group),
}

/// A held value: what it is kept for, the numbers it takes, whether it is
/// kept per hero, its source.
pub(crate) struct Spec {
    pub value: &'static str,
    pub scope: Scope,
    pub range: Range,
    pub per_hero: bool,
    pub source: Source,
}

const fn spec(
    value: &'static str,
    scope: Scope,
    range: Range,
    per_hero: bool,
    source: Source,
) -> Spec {
    Spec {
        value,
        scope,
        range,
        per_hero,
        source,
    }
}

/// Every held value. A test checks that each per-player and slow value is
/// here once, and nothing else.
pub(crate) const SPECS: &[Spec] = {
    use Group::{Counts, Duplicate, Flag, Sides};
    use Range::{Any, Whole};
    use Scope::{Entity, Match, Player};
    use Source::{Derived, Drawn, Joint};
    &[
        spec("max_health_of_type", Player, Any, true, Derived),
        spec("max_ammo", Player, Whole(0, 50), true, Drawn),
        spec("weapon", Player, Whole(1, 2), true, Drawn),
        spec("allowed_heroes", Player, Any, false, Drawn),
        spec("has_status", Player, Any, false, Drawn),
        spec("number_of_deaths", Player, Any, false, Joint(Counts)),
        spec("number_of_eliminations", Player, Any, false, Joint(Counts)),
        spec("number_of_final_blows", Player, Any, false, Joint(Counts)),
        spec("player_stat", Player, Any, false, Derived),
        spec("player_hero_stat", Player, Any, false, Derived),
        spec("is_duplicating", Player, Any, true, Joint(Duplicate)),
        spec("hero_being_duplicated", Player, Any, true, Joint(Duplicate)),
        spec("is_portrait_on_fire", Player, Any, false, Drawn),
        spec("entity_exists", Entity, Any, false, Derived),
        spec("match_round", Match, Whole(1, 5), false, Drawn),
        spec("is_team_on_offense", Match, Any, false, Joint(Sides)),
        spec("is_team_on_defense", Match, Any, false, Joint(Sides)),
        spec("is_control_mode_point_locked", Match, Any, false, Drawn),
        spec("control_mode_scoring_team", Match, Any, false, Drawn),
        spec("objective_index", Match, Whole(0, 2), false, Drawn),
        spec("objective_position", Match, Any, false, Drawn),
        spec("is_objective_complete", Match, Any, false, Drawn),
        spec("is_flag_at_base", Match, Any, false, Joint(Flag)),
        spec("is_flag_being_carried", Match, Any, false, Joint(Flag)),
        spec("player_carrying_flag", Match, Any, false, Joint(Flag)),
        spec("is_ctf_mode_in_sudden_death", Match, Any, false, Drawn),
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
    /// Until the player's hero changes.
    SameHero,
    /// For the seconds of an argument (if not positive, what it leaves is
    /// not known: that variant is drawn again).
    Seconds(usize),
    /// Until the value's next slow draw: play may change it again (assumed).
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
    /// Every value kept for the match: the round, objectives, sides and
    /// flags.
    MatchState,
    /// The counts and statistics.
    Statistics,
    /// The phases (`Is Between Rounds` and the others): false throughout
    /// (`oracle.rs`).
    Phases,
}

const POOLS: &str =
    "the world's Max Health does not count health pools either: the world ignores them";
const PHASES: &str = "the phases stay false: the simulator's game is always in progress";
const RESET: &str = "the counts and statistics are not reset";
const PRESENCE: &str = "the world keeps the player in the match: the world ignores it";
const UNFORCED: &str =
    "stopping a forced hero is not modelled: the scripted world keeps the forced hero";
const OVER_TIME: &str = "damage and healing over time are not modelled";

/// Every action that changes a held value in game, and what the simulator
/// does about it. Creating and destroying tracked entities (`entities.rs`)
/// changes `Entity Exists` (derived) and is not repeated here; nor are the
/// world's damage, healing and deaths (module docs).
pub(crate) const CHANGES: &[(&str, Of, Change)] = {
    use Change::{Derived, NotFollowed, Redraws, Sets};
    use Of::{MatchState, Phases, Statistics, Value as V};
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
        ("start_damage_over_time", Statistics, NotFollowed(OVER_TIME)),
        ("start_heal_over_time", Statistics, NotFollowed(OVER_TIME)),
        // The hero a player plays: modelled in the scripted world, ignored
        // in the others. These values are kept per hero, and a value an
        // action set ends when the hero changes.
        (
            "start_forcing_player_to_be_hero",
            V("max_health_of_type"),
            Derived,
        ),
        ("start_forcing_player_to_be_hero", V("max_ammo"), Derived),
        ("start_forcing_player_to_be_hero", V("weapon"), Derived),
        (
            "start_forcing_player_to_be_hero",
            V("is_duplicating"),
            Derived,
        ),
        (
            "start_forcing_player_to_be_hero",
            V("hero_being_duplicated"),
            Derived,
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("max_health_of_type"),
            NotFollowed(UNFORCED),
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("max_ammo"),
            NotFollowed(UNFORCED),
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("weapon"),
            NotFollowed(UNFORCED),
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("is_duplicating"),
            NotFollowed(UNFORCED),
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("hero_being_duplicated"),
            NotFollowed(UNFORCED),
        ),
        // Who is in the match: modelled in the scripted and bot worlds.
        ("create_dummy_bot", V("entity_exists"), Derived),
        ("destroy_dummy_bot", V("entity_exists"), Derived),
        ("destroy_all_dummy_bots", V("entity_exists"), Derived),
        ("remove_player", V("entity_exists"), NotFollowed(PRESENCE)),
        ("declare_round_victory", MatchState, Redraws),
        ("declare_round_draw", MatchState, Redraws),
        ("declare_match_draw", MatchState, Redraws),
        ("declare_player_victory", MatchState, Redraws),
        ("declare_team_victory", MatchState, Redraws),
        ("go_to_assemble_heroes", MatchState, Redraws),
        ("restart_match", MatchState, Redraws),
        ("start_game_mode", MatchState, Redraws),
        ("return_to_lobby", MatchState, Redraws),
        ("restart_match", Statistics, NotFollowed(RESET)),
        ("start_game_mode", Statistics, NotFollowed(RESET)),
        ("return_to_lobby", Statistics, NotFollowed(RESET)),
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

/// Held values the world's damage, healing and deaths draw again, for the
/// players involved: what they add is not modelled.
pub(crate) const BY_WORLD: [&str; 2] = ["player_stat", "player_hero_stat"];

/// Held values no action changes: play the simulator does not model
/// changes them.
pub(crate) const NO_ACTION: &[&str] = &["is_portrait_on_fire"];

/// The values of [`Of::Statistics`].
const STATISTICS: [&str; 5] = [
    "number_of_deaths",
    "number_of_eliminations",
    "number_of_final_blows",
    "player_stat",
    "player_hero_stat",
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

/// The value idents a row reaches.
pub(crate) fn reached(of: Of) -> Vec<&'static str> {
    match of {
        Of::Value(v) => vec![v],
        Of::MatchState => SPECS
            .iter()
            .filter(|s| s.scope == Scope::Match)
            .map(|s| s.value)
            .collect(),
        Of::Statistics => STATISTICS.to_vec(),
        Of::Phases => Vec::new(),
    }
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
            for v in reached(of) {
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

/// The variant every draw of a value has: a change to the whole value.
pub(crate) const WHOLE: u64 = 0;

/// The key of a held value's variant: its arguments after the player (a
/// status, a clip, a health type), hashed as the oracle hashes them;
/// never [`WHOLE`].
pub(crate) fn variant_key<'a>(args: impl IntoIterator<Item = &'a Value>) -> u64 {
    let mut h = 0x9e37_79b9_7f4a_7c15;
    args.into_iter().for_each(|a| key(a, &mut h));
    h | 1
}

/// The scope key of the match.
pub(crate) const MATCH: u32 = u32::MAX;

/// A small, fast hasher for the state's integer keys (`FxHash`'s mix).
#[derive(Clone, Copy, Default)]
pub(crate) struct Fx(u64);

impl Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_u64(u64::from(b)));
    }
    fn write_u16(&mut self, n: u16) {
        self.write_u64(u64::from(n));
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;

/// A value an action set.
#[derive(Clone, Debug)]
struct Known {
    value: Value,
    /// Holds while the player's hero has changed this often.
    hero_changes: Option<u32>,
    /// Holds before this tick.
    until: Option<u32>,
    /// Holds while the value's slow draw is this one.
    epoch: Option<u32>,
}

/// The state held values depend on. Every counting mode runs the same
/// actions, damage, healing and deaths, so the state, and the draws, are
/// the same in each.
#[derive(Clone, Debug, Default)]
pub(crate) struct Held {
    /// Values actions set: (value, player, variant).
    known: FxMap<(u16, u32, u64), Known>,
    /// How often an action drew a value again: (value, player or match,
    /// variant or [`WHOLE`]).
    redrawn: FxMap<(u16, u32, u64), u32>,
    /// Per player: deaths, eliminations and final blows the world made.
    counted: Vec<[u32; 3]>,
    /// Per player: how often the hero changed.
    hero_changes: Vec<u32>,
    /// Per player: whether the player joined during the run.
    late: Vec<bool>,
}

/// What [`Held::action`] needs of the world.
pub(crate) struct Ctx<'a> {
    pub tick: u32,
    /// The players, with the hero each plays.
    pub players: &'a [super::SimPlayer],
    pub hero_enum: EnumId,
}

fn grown<T: Default + Clone>(v: &mut Vec<T>, i: usize) -> &mut T {
    if v.len() <= i {
        v.resize(i + 1, T::default());
    }
    &mut v[i]
}

impl Held {
    /// Whether no action, damage, healing or death has set or drawn again
    /// any value.
    pub(crate) fn untouched(&self) -> bool {
        self.known.is_empty() && self.redrawn.is_empty()
    }

    fn bump(&mut self, v: u16, scope: u32, variant: u64) {
        *self.redrawn.entry((v, scope, variant)).or_default() += 1;
    }

    /// An action ran with these arguments. Returns whether it changes
    /// held state in game that the simulator does not follow: a row says
    /// so, or allowed heroes left out the hero a player plays (the game
    /// would change it).
    pub(crate) fn action(&mut self, id: ActionId, args: &[Value], cx: &Ctx) -> bool {
        let (rows, mut not_followed) = rows(id);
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
                    not_followed |= self.set(r.value, &ps, args, cx, (to, key, lasts));
                }
                Change::Redraws if scope == Scope::Player => {
                    for &p in &ps {
                        self.bump(r.value.0, u32::from(p), WHOLE);
                    }
                }
                Change::Redraws => self.bump(r.value.0, MATCH, WHOLE),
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
    ) -> bool {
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
        let mut left_out = false;
        if let (To::Heroes(_), Value::Array(hs)) = (to, &value) {
            left_out = ps.iter().any(|&p| {
                cx.players.get(usize::from(p)).is_some_and(|pl| {
                    !hs.iter()
                        .any(|h| matches!(h, Value::Enum(_, k) if *k == pl.hero))
                })
            });
        }
        let variant = variant_key(key.map(arg).as_ref());
        for &p in ps {
            let entry = (v.0, u32::from(p), variant);
            let mut known = Known {
                value: value.clone(),
                hero_changes: None,
                until: None,
                epoch: None,
            };
            match lasts {
                Lasts::Always => {}
                Lasts::SameHero => {
                    known.hero_changes =
                        Some(self.hero_changes.get(usize::from(p)).copied().unwrap_or(0));
                }
                Lasts::Seconds(i) => {
                    let ticks = (arg(i).to_num() / super::TICK).round();
                    if ticks.is_nan() || ticks < 1.0 {
                        self.known.remove(&entry);
                        self.bump(v.0, u32::from(p), variant);
                        continue;
                    }
                    known.until = Some(
                        cx.tick
                            .saturating_add(ticks.min(f64::from(u32::MAX)) as u32),
                    );
                }
                Lasts::SlowDraw => known.epoch = Some(slow_epoch(v, cx.tick)),
            }
            self.known.insert(entry, known);
        }
        left_out
    }

    /// Statistics of players `p` and `q` drawn again: the world's damage,
    /// healing or death involved them.
    fn statistics_moved(&mut self, p: usize, q: Option<usize>) {
        for &v in &by_world_values() {
            self.bump(v, p as u32, WHOLE);
            if let Some(q) = q.filter(|&q| q != p) {
                self.bump(v, q as u32, WHOLE);
            }
        }
    }

    /// Damage or healing the world dealt to `p`, by `by` if known.
    pub(crate) fn dealt(&mut self, p: usize, by: Option<usize>) {
        self.statistics_moved(p, by);
    }

    /// A death the world made: the victim's, and the kill of the player
    /// credited (not the victim itself).
    pub(crate) fn died(&mut self, victim: usize, by: Option<usize>) {
        grown(&mut self.counted, victim)[0] += 1;
        let by = by.filter(|&k| k != victim);
        if let Some(k) = by {
            let c = grown(&mut self.counted, k);
            c[1] += 1;
            c[2] += 1;
        }
        self.statistics_moved(victim, by);
    }

    /// Player `p` joined during the run: no counts or statistics yet.
    pub(crate) fn joined(&mut self, p: usize) {
        *grown(&mut self.late, p) = true;
    }

    /// Whether player `p` joined during the run.
    pub(crate) fn late(&self, p: u8) -> bool {
        self.late.get(usize::from(p)).copied().unwrap_or(false)
    }

    /// Player `p` now plays another hero: values set for the hero end.
    pub(crate) fn hero_changed(&mut self, p: usize) {
        *grown(&mut self.hero_changes, p) += 1;
    }

    /// The value an action set for player `p`'s variant, if it still holds.
    pub(crate) fn known(&self, v: ValueId, p: u8, variant: u64, tick: u32) -> Option<&Value> {
        let k = self.known.get(&(v.0, u32::from(p), variant))?;
        let changes = self.hero_changes.get(usize::from(p)).copied().unwrap_or(0);
        let holds = k.hero_changes.is_none_or(|n| n == changes)
            && k.until.is_none_or(|t| tick < t)
            && k.epoch.is_none_or(|e| e == slow_epoch(v, tick));
        holds.then_some(&k.value)
    }

    /// How often value `v`'s `variant` was drawn again for scope `scope`
    /// (a player, or [`MATCH`]).
    pub(crate) fn redrawn(&self, v: ValueId, scope: u32, variant: u64) -> u32 {
        if self.redrawn.is_empty() {
            return 0;
        }
        self.redrawn
            .get(&(v.0, scope, variant))
            .copied()
            .unwrap_or(0)
    }

    /// What the world's deaths added to player `p`: deaths, eliminations,
    /// final blows.
    pub(crate) fn counted(&self, p: u8) -> [u32; 3] {
        self.counted
            .get(usize::from(p))
            .copied()
            .unwrap_or_default()
    }
}

/// The ids of [`BY_WORLD`].
fn by_world_values() -> [u16; 2] {
    static T: OnceLock<[u16; 2]> = OnceLock::new();
    *T.get_or_init(|| {
        let c = catalog();
        BY_WORLD.map(|i| c.value_by_ident(i).map_or(u16::MAX, |v| v.0))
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

/// The three counts drawn for a player at the start, from `h`: deaths and
/// final blows 0 to 20, eliminations no fewer than final blows.
pub(crate) fn start_counts(h: u64) -> [u32; 3] {
    let deaths = (h % 21) as u32;
    let final_blows = ((h >> 8) % 21) as u32;
    let eliminations = final_blows + ((h >> 16) % 11) as u32;
    [deaths, eliminations, final_blows]
}

/// The first value of each group: its slow draws are the group's.
fn group_lead(g: Group) -> ValueId {
    let lead = match g {
        Group::Counts => "number_of_deaths",
        Group::Sides => "is_team_on_offense",
        Group::Flag => "is_flag_at_base",
        Group::Duplicate => "is_duplicating",
    };
    catalog().must_value(lead)
}

/// Value ids and enum variants the derivations use, looked up once.
struct Ids {
    max_health_of_type: ValueId,
    entity_exists: ValueId,
    counts: [ValueId; 3],
    player_hero_stat: ValueId,
    offense: ValueId,
    flag_at_base: ValueId,
    flag_carried: ValueId,
    duplicating: ValueId,
    /// Each group's values, by `Group as usize`.
    members: [Vec<ValueId>; 4],
    /// Each group's first value: its slow draws are the group's.
    leads: [ValueId; 4],
    /// The `Statistic` variants that are the counts, in [`start_counts`]
    /// order.
    count_stats: [u16; 3],
    /// The `Statistic` variants that are percentages.
    percent_stats: Vec<u16>,
}

fn ids() -> &'static Ids {
    static T: OnceLock<Ids> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let v = |i: &str| c.must_value(i);
        let groups = [Group::Counts, Group::Sides, Group::Flag, Group::Duplicate];
        let members = groups.map(|g| {
            SPECS
                .iter()
                .filter(|s| s.source == Source::Joint(g))
                .filter_map(|s| c.value_by_ident(s.value))
                .collect()
        });
        let stats: Vec<&str> = match c.value(v("player_stat")).params[1].ty.base {
            BaseTy::Literal(e) => c.enum_(e).variants.iter().map(|x| x.ident).collect(),
            _ => Vec::new(),
        };
        let stat = |i: &str| {
            stats
                .iter()
                .position(|&x| x == i)
                .map_or(u16::MAX, |k| k as u16)
        };
        Ids {
            max_health_of_type: v("max_health_of_type"),
            entity_exists: v("entity_exists"),
            counts: [
                v("number_of_deaths"),
                v("number_of_eliminations"),
                v("number_of_final_blows"),
            ],
            player_hero_stat: v("player_hero_stat"),
            offense: v("is_team_on_offense"),
            flag_at_base: v("is_flag_at_base"),
            flag_carried: v("is_flag_being_carried"),
            duplicating: v("is_duplicating"),
            leads: groups.map(group_lead),
            members,
            count_stats: [stat("Deaths"), stat("Eliminations"), stat("FinalBlows")],
            percent_stats: (0..stats.len())
                .filter(|&k| stats[k].contains("Accuracy"))
                .map(|k| k as u16)
                .collect(),
        }
    })
}

/// Echo's variant of the hero enum, looked up once.
fn echo(hero_enum: EnumId) -> Option<u16> {
    static T: OnceLock<Option<u16>> = OnceLock::new();
    *T.get_or_init(|| {
        catalog()
            .enum_(hero_enum)
            .variants
            .iter()
            .position(|x| x.ident == "Echo")
            .map(|k| k as u16)
    })
}

/// A draw `h` mixed with player `k`: a rank that does not depend on the
/// other players.
fn rank(h: u64, k: usize) -> u64 {
    finish(h ^ (k as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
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
        self.held
            .known(v, *p, variant_key(&args[1..]), self.tick)
            .cloned()
    }

    /// The hash of a group's draw: the group, its keys, its slow draw and
    /// how often its values were drawn again.
    fn group_hash(&self, g: Group, keys: &[&Value], scope: u32, slow: bool) -> u64 {
        let ids = ids();
        let mut h = 0x2545_f491_4f6c_dd1d ^ self.seed;
        Value::Num(f64::from(g as u8)).hash_into(&mut h);
        keys.iter().for_each(|k| key(k, &mut h));
        if slow {
            let lead = ids.leads[g as usize];
            Value::Num(f64::from(slow_epoch(lead, self.tick))).hash_into(&mut h);
        }
        if !self.held.untouched() {
            let n: u32 = ids.members[g as usize]
                .iter()
                .map(|&v| self.held.redrawn(v, scope, WHOLE))
                .sum();
            if n > 0 {
                Value::Num(f64::from(n)).hash_into(&mut h);
            }
        }
        finish(h)
    }

    /// Player `p`'s deaths, eliminations and final blows: drawn at the
    /// start (none for a player who joined during the run), plus the
    /// world's deaths since.
    fn counts(&self, p: u8) -> [u32; 3] {
        let start = if self.held.late(p) {
            [0; 3]
        } else {
            let k = Value::Player(p);
            start_counts(self.group_hash(Group::Counts, &[&k], u32::from(p), false))
        };
        let added = self.held.counted(p);
        [0, 1, 2].map(|i| start[i] + added[i])
    }

    /// `Player Stat` and `Player Hero Stat` (assumed, module docs).
    fn statistic(&self, v: ValueId, args: &[Value], p: u8, base: u64) -> Option<Value> {
        let ids = ids();
        let of_hero = v == ids.player_hero_stat;
        let stat = args.get(if of_hero { 2 } else { 1 })?;
        let Value::Enum(_, st) = stat else {
            return None;
        };
        let mut h = base;
        Value::Player(p).hash_into(&mut h);
        stat.hash_into(&mut h);
        if of_hero {
            args.get(1)?.hash_into(&mut h);
        }
        let h = finish(h);
        let moved = self.held.redrawn(v, u32::from(p), WHOLE);
        let n = if let Some(i) = ids.count_stats.iter().position(|c| c == st) {
            let total = f64::from(self.counts(p)[i]);
            if of_hero {
                (total * ((h % 1001) as f64 / 1000.0)).floor()
            } else {
                total
            }
        } else if ids.percent_stats.contains(st) {
            let x = if moved > 0 {
                rank(h, moved as usize)
            } else {
                h
            };
            (x % 101) as f64
        } else {
            let start = if self.held.late(p) { 0 } else { h % 1001 };
            let step = 1 + (h >> 16) % 50;
            (start + u64::from(moved) * step) as f64
        };
        Some(Value::num(n))
    }

    /// A held value derived from modelled state with a draw, or drawn with
    /// its group (module docs); `None` for the others, or for arguments it
    /// cannot read (then drawn alone).
    pub(crate) fn held_derived(
        &self,
        v: ValueId,
        s: &Spec,
        args: &[Value],
        base: u64,
    ) -> Option<Value> {
        let ids = ids();
        let player = match args.first() {
            Some(Value::Player(p)) => self.world.get(usize::from(*p)).map(|pl| (*p, pl)),
            _ => None,
        };
        match s.source {
            Source::Derived if v == ids.max_health_of_type => {
                let ((p, pl), Some(Value::Enum(_, k))) = (player?, args.get(1)) else {
                    return None;
                };
                let mut h = base;
                Value::Player(p).hash_into(&mut h);
                Value::Num(f64::from(pl.hero)).hash_into(&mut h);
                split(pl.max_health, finish(h), *k).map(Value::num)
            }
            Source::Derived if v == ids.entity_exists => {
                // An entity the simulator does not track: one draw for the
                // entity, held for the run.
                let e @ Value::Opaque(_) = args.first()? else {
                    return None;
                };
                let mut h = base;
                e.hash_into(&mut h);
                Some(Value::Bool(finish(h) & 1 == 1))
            }
            Source::Derived => self.statistic(v, args, player?.0, base),
            Source::Joint(Group::Counts) => {
                let (p, _) = player?;
                let i = ids.counts.iter().position(|&c| c == v)?;
                Some(Value::num(f64::from(self.counts(p)[i])))
            }
            Source::Joint(Group::Sides) => {
                let Value::Enum(_, t) = args.first()? else {
                    return None;
                };
                // One draw for the match: Team 1 on offense and Team 2 on
                // defense, the other way round, or neither (a mode without
                // sides). All Teams is read as Team 1 (assumed).
                let r = self.group_hash(Group::Sides, &[], MATCH, true) % 3;
                let offense = match (r, *t) {
                    (2, _) => None,
                    (0, 2) | (1, 0 | 1) => Some(false),
                    _ => Some(true),
                };
                let on = if v == ids.offense {
                    offense == Some(true)
                } else {
                    offense == Some(false)
                };
                Some(Value::Bool(on))
            }
            Source::Joint(Group::Flag) => {
                let team = args.first()?;
                let t = match team {
                    Value::Enum(_, k) => *k,
                    _ => 0,
                };
                let h = self.group_hash(Group::Flag, &[team], MATCH, true);
                // The carrier: of the players of another team in the match,
                // the first by a rank of the draw; a player who joined
                // during the run ranks after those at the start, so joining
                // does not take the flag.
                let carrier = (0..self.world.len())
                    .filter(|&k| !self.is_gone(k) && (t == 0 || u16::from(self.world[k].team) != t))
                    .max_by_key(|&k| (!self.held.late(k as u8), rank(h, k)));
                let mut r = h % 3;
                if r == 1 && carrier.is_none() {
                    r = 2;
                }
                Some(if v == ids.flag_at_base {
                    Value::Bool(r == 0)
                } else if v == ids.flag_carried {
                    Value::Bool(r == 1)
                } else {
                    match carrier {
                        Some(k) if r == 1 => Value::Player(k as u8),
                        _ => Value::Null,
                    }
                })
            }
            Source::Joint(Group::Duplicate) => {
                let (p, pl) = player?;
                let echo = echo(self.sp.hero_enum)?;
                let me = Value::Player(p);
                let duplicating = pl.hero == echo
                    && self.group_hash(Group::Duplicate, &[&me], u32::from(p), true) & 1 == 1;
                if v == ids.duplicating {
                    return Some(Value::Bool(duplicating));
                }
                if !duplicating {
                    return Some(Value::Null);
                }
                let h = self.group_hash(Group::Duplicate, &[&me, &Value::Null], u32::from(p), true);
                let n = catalog().enum_(self.sp.hero_enum).variants.len() as u64;
                let k = (h % n.saturating_sub(1).max(1)) as u16;
                Some(Value::Enum(
                    self.sp.hero_enum,
                    if k >= echo { k + 1 } else { k },
                ))
            }
            _ => None,
        }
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
        "\nWhat each held value is kept for, the numbers a draw takes (bounds are arbitrary unless the definition gives them), and where it comes from (`sim/held.rs`). A value is kept for each player it names, each entity, or the match, and for each variant (a status, a clip); an action reaches only the values its row below names, for the players of its first argument, or the match.\n"
    );
    let _ = writeln!(
        s,
        "| Value | Kept for | Numbers | Per hero | Source |\n|---|---|---|---|---|"
    );
    for sp in SPECS {
        let range = match sp.range {
            Range::Any => "-".to_string(),
            Range::Whole(a, b) => format!("whole, {a} to {b}"),
        };
        let source = match sp.source {
            Source::Drawn => "drawn".to_string(),
            Source::Derived => "derived".to_string(),
            Source::Joint(g) => format!("drawn with {g:?}"),
        };
        let hero = if sp.per_hero { "yes" } else { "-" };
        let _ = writeln!(
            s,
            "| `{}` | {:?} | {range} | {hero} | {source} |",
            value(sp.value),
            sp.scope
        );
    }
    let _ = writeln!(s, "\n| Action | Value | Change |\n|---|---|---|");
    for &(a, of, change) in CHANGES {
        let of = match of {
            Of::Value(v) => format!("`{}`", value(v)),
            Of::MatchState => "the round, objectives, sides and flags".to_string(),
            Of::Statistics => "the counts and statistics".to_string(),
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
                    Lasts::SameHero => "until the hero changes".to_string(),
                    Lasts::Seconds(i) => format!("for argument {} seconds", i + 1),
                    Lasts::SlowDraw => "until the next slow draw".to_string(),
                };
                format!("sets it to {to}{key}, {lasts}")
            }
            Change::Redraws => "drawn again (the result is not known)".to_string(),
            Change::Derived => {
                "follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match)".to_string()
            }
            Change::NotFollowed(why) => format!("not followed, recorded as ignored: {why}"),
        };
        let _ = writeln!(s, "| `{}` | {of} | {change} |", action(a));
    }
    let world: Vec<String> = BY_WORLD
        .iter()
        .map(|&i| format!("`{}`", value(i)))
        .collect();
    let none: Vec<String> = NO_ACTION
        .iter()
        .map(|&i| format!("`{}`", value(i)))
        .collect();
    let _ = writeln!(
        s,
        "\nCreating and destroying the entities the simulator tracks changes `Entity Exists`. A death the world makes adds one death to the victim and (assumed) one elimination and one final blow to the player credited; the world's damage, healing and deaths draw {} again for the players involved, every statistic (which ones move is not modelled). `Set Player Allowed Heroes` leaving out the hero a player plays is recorded as ignored: the game would change the hero. Held values no action changes (play the simulator does not model changes them): {}; and every static value.",
        world.join(" and "),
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
            for v in reached(of) {
                let v = c.value_by_ident(v).unwrap_or_else(|| panic!("{v}"));
                assert!(spec_of(v).is_some(), "{a}");
            }
            if let Change::Sets {
                key,
                to: To::Arg(i) | To::Heroes(i),
                ..
            } = change
            {
                assert!(c.action(id).params.len() > key.unwrap_or(0).max(i), "{a}");
            }
        }
        // Every held value either has a row, is derived or drawn with a
        // group, moves with the world, or no action changes it.
        for s in SPECS {
            let rowed = CHANGES
                .iter()
                .any(|&(_, of, _)| reached(of).contains(&s.value));
            let derived = s.source != Source::Drawn;
            let none = NO_ACTION.contains(&s.value);
            assert!(
                rowed || derived || BY_WORLD.contains(&s.value) || none,
                "{} is not audited",
                s.value
            );
            assert!(!(rowed && none), "{}", s.value);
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

    #[test]
    fn start_counts_are_whole_and_final_blows_are_eliminations() {
        for h in [0, 1, 255, u64::MAX, 0xdead_beef_cafe_f00d] {
            let [d, e, f] = start_counts(h);
            assert!(d <= 20 && f <= 20 && f <= e && e <= 30, "{h}");
        }
    }

    #[test]
    fn a_dead_or_new_player_is_counted() {
        let mut h = Held::default();
        h.died(9, Some(12));
        assert_eq!(h.counted(9), [1, 0, 0]);
        assert_eq!(h.counted(12), [0, 1, 1]);
        h.died(3, Some(3));
        assert_eq!(h.counted(3), [1, 0, 0]);
    }
}
