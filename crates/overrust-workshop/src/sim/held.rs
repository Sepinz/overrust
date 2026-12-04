//! Held oracle values and the state each one depends on (S2, "stable
//! oracle values", fourth round).
//!
//! A held stand-in (`oracle.rs`: per player, for the match, or slow) is a
//! draw that holds. This module says, for every held value, what it is
//! kept for and what may change it, and keeps the state that does:
//!
//! * [`SPECS`]: each held value's [`Scope`] (each player it names, each
//!   entity, or the match), the [`Range`] of numbers a draw may take (a
//!   count is a whole number, not negative), whether it is kept per hero,
//!   and its [`Source`]: drawn, or derived from modelled state, or drawn
//!   together with the values it must agree with ([`Group`]).
//! * [`CHANGES`] (`held_audit.rs`): each action that changes a held value,
//!   and what the simulator does about it ([`Change`]): sets the value the
//!   action gives, draws it again because the result cannot be known,
//!   derives it from modelled state the action changes, or does not follow
//!   it, in which case the run records the action as ignored
//!   (`ignored:<action>` in the ledger) rather than invent a transition.
//!   Every other catalog action is in `REVIEWED` there, with the reason
//!   it changes none.
//! * [`Held`]: the values actions set, how often each value (or one
//!   variant of it: a status, a clip) was drawn again for each player or
//!   for the match, what the world's deaths added to each player's counts,
//!   and how often each player's hero changed.
//!
//! Each value has its own state, kept per player, variant, entity or
//! match: an action reaches only the values its row names, for only the
//! players its first argument names. A test runs every catalog action
//! through the path a rule runs it (`Sim::world_effects`) in the default,
//! scripted and bot worlds, reads every held value of every player before
//! and after, and checks that exactly what the audit names moves
//! (`oracle_tests.rs`).
//!
//! How long a draw holds without an action:
//! * the match's state (the round, objectives, sides, flags, sudden
//!   death): for the run. Play moves these in game; the simulator models
//!   no such play, so they move only when an action draws them again;
//! * a status, `Weapon`, duplicating, a portrait on fire: drawn again at
//!   each slow draw (about 5 s), since play changes them, until an action
//!   sets the value for the player. A status an action set holds for its
//!   seconds and is then false; one an action cleared stays false; both
//!   until an action sets that status again (assumed: play does not apply
//!   it again);
//! * the counts and statistics: they follow the world's events, below.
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
//!   never goes down. Each such statistic is drawn on its own: shots hit
//!   may exceed shots fired, solo kills eliminations (not enforced).
//!   `Player Hero Stat` likewise, per hero; its counts are a drawn share
//!   of the player's, the same share for each count, so a hero's final
//!   blows are no more than its eliminations and the heroes' counts add
//!   up to no more than the player's (every hero's grows, not only the
//!   hero played: assumed).
//! * The sides (`Is Team On Offense`, `Is Team On Defense`): one draw for
//!   the match, Team 1 on offense and Team 2 on defense, the other way
//!   round, or neither; never both for a team. `All Teams` is read as
//!   Team 1.
//! * A team's flag (`Is Flag At Base`, `Is Flag Being Carried`, `Player
//!   Carrying Flag`): at base, carried by a player of another team present
//!   in the match, or neither; one draw. The carrier is ranked by the
//!   draw, players present at the start first, so another player joining
//!   or leaving does not move the flag (the carrier leaving does). Moving
//!   a player to another team draws the flags again: what the game does
//!   with a flag its carrier takes to the flag's team is not known. The
//!   carrier is found among the players on each read (at most a few
//!   dozen).
//! * Duplicating (`Is Duplicating`, `Hero Being Duplicated`): false, and
//!   null, unless the player plays Echo; then a draw, a hero other than
//!   Echo while duplicating (null otherwise: assumed).

use super::oracle::{key, players_in};
use super::value::Value;
use overrust_catalog::{ActionId, EnumId, ValueId, catalog};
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
    /// For the seconds of an argument, then false until an action sets it
    /// again: the action's effect has lapsed (assumed: play does not apply
    /// it again). If not positive, what it leaves is not known: that
    /// variant is drawn again.
    Seconds(usize),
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

pub(crate) use super::held_audit::{BY_WORLD, CHANGES};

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
    /// Holds before this tick; from it, false (a lapsed status).
    until: Option<u32>,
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
            match r.change {
                Change::Sets { to, key, lasts } => {
                    not_followed |= self.set(r.value, &ps, args, cx, (to, key, lasts));
                }
                // Every row that draws again is of a match value (tested:
                // `values_drawn_again_are_of_the_match`).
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
        const LAPSED: Value = Value::Bool(false);
        let k = self.known.get(&(v.0, u32::from(p), variant))?;
        let changes = self.hero_changes.get(usize::from(p)).copied().unwrap_or(0);
        if k.hero_changes.is_some_and(|n| n != changes) {
            return None;
        }
        Some(match k.until {
            Some(t) if tick >= t => &LAPSED,
            _ => &k.value,
        })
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

    /// The whole state, ordered, for tests that compare it before and
    /// after an action: every key that moved must be one the audit allows.
    #[cfg(test)]
    pub(crate) fn snapshot(&self) -> Snapshot {
        let n = self
            .counted
            .len()
            .max(self.hero_changes.len())
            .max(self.late.len());
        Snapshot {
            known: self
                .known
                .iter()
                .map(|(&k, v)| (k, (v.value.to_string(), v.hero_changes, v.until)))
                .collect(),
            redrawn: self.redrawn.iter().map(|(&k, &v)| (k, v)).collect(),
            players: (0..n)
                .map(|p| {
                    (
                        self.counted.get(p).copied().unwrap_or_default(),
                        self.hero_changes.get(p).copied().unwrap_or(0),
                        self.late.get(p).copied().unwrap_or(false),
                    )
                })
                .collect(),
        }
    }
}

/// A set value as a snapshot keeps it: (value, hero changes, until).
#[cfg(test)]
pub(crate) type SetValue = (String, Option<u32>, Option<u32>);

/// [`Held`] as tests compare it (`Held::snapshot`).
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Snapshot {
    /// (value, player, variant) to the value set.
    pub known: std::collections::BTreeMap<(u16, u32, u64), SetValue>,
    /// (value, player or match, variant) to how often drawn again.
    pub redrawn: std::collections::BTreeMap<(u16, u32, u64), u32>,
    /// Per player: counted deaths, eliminations, final blows; hero
    /// changes; joined during the run.
    pub players: Vec<([u32; 3], u32, bool)>,
}

/// The ids of [`BY_WORLD`].
fn by_world_values() -> [u16; 2] {
    static T: OnceLock<[u16; 2]> = OnceLock::new();
    *T.get_or_init(|| {
        let c = catalog();
        BY_WORLD.map(|i| c.value_by_ident(i).map_or(u16::MAX, |v| v.0))
    })
}

#[cfg(test)]
mod tests {
    use super::super::eval::{Op, ops};
    use super::super::held_audit::NO_ACTION;
    use super::super::oracle::{Hold, hold};
    use super::*;

    /// An action that draws a value again draws it for the match; a
    /// per-player value drawn again would need the players named.
    #[test]
    fn values_drawn_again_are_of_the_match() {
        for &(a, of, change) in CHANGES {
            if change != Change::Redraws {
                continue;
            }
            for v in reached(of) {
                let id = catalog().must_value(v);
                let scope = spec_of(id).map_or(Scope::Match, |s| s.scope);
                assert_eq!(scope, Scope::Match, "{a} draws {v} again");
            }
        }
    }

    #[test]
    fn every_held_value_has_one_spec() {
        let c = catalog();
        for (i, op) in ops().iter().enumerate() {
            let v = ValueId(i as u16);
            let ident = c.value(v).ident;
            let n = SPECS.iter().filter(|s| s.value == ident).count();
            let held = matches!(op, Op::Oracle)
                && matches!(hold(v), Hold::PerPlayer | Hold::Match | Hold::Slow);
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
    fn a_dead_or_new_player_is_counted() {
        let mut h = Held::default();
        h.died(9, Some(12));
        assert_eq!(h.counted(9), [1, 0, 0]);
        assert_eq!(h.counted(12), [0, 1, 1]);
        h.died(3, Some(3));
        assert_eq!(h.counted(3), [1, 0, 0]);
    }
}
