//! The "on change" condition model: accounting only.
//!
//! The simulator evaluates every rule instance's conditions every tick,
//! and that never changes. Beside it, this module decides for each check
//! whether the game would have made it if, as a Blizzard developer
//! described, it re-evaluated a condition only when an input changed
//! (checks A18 to A20 in game). A check counts under that model when:
//!
//! * it is the instance's first, or its event fired (a player event);
//! * a condition reads a *volatile* value: anything not provably
//!   event-driven or constant (positions, facing, health, time, random
//!   values, raycasts, every unmodelled value not marked constant);
//! * a global variable a condition reads was written since the instance's
//!   previous check (in the strict variant: changed);
//! * a player variable it reads was written for the event player (when the
//!   condition reads `Event Player.x`), or for any player (any other
//!   player expression);
//! * an event-driven input changed and a condition reads one: who is
//!   alive, heroes, teams, slots, bots, players joining and leaving.
//!
//! These counts are the registered measure (T1), so their definition is
//! frozen, with one known undercount: a player given where a value takes a
//! point (`Distance Between(Event Player, p)`) is read as a function of its
//! arguments, though the player walks. Only the opt-in table
//! `fitted-2026-12-13` corrects that ([`checked_every_tick`]).
//!
//! Nothing here writes to the simulation's state.

use super::SimPlayer;
use super::eval::{Life, Op};
use super::oracle::Hold;
use crate::ir::{Expr, ExprId, Program};
use overrust_catalog::{BaseTy, Tags, catalog};

/// What a rule's conditions read.
#[derive(Clone, Debug, Default)]
pub(crate) struct Deps {
    volatile: bool,
    /// A player is given as a point ([`player_as_point`]). Not `volatile`,
    /// which the registered counts follow.
    point: bool,
    event: bool,
    globals: Vec<u16>,
    /// Player variables read of the event player.
    mine: Vec<u16>,
    /// Player variables read of other players.
    anyone: Vec<u16>,
}

/// How a value's result can change, in the on-change model.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A function of its arguments (and the event's values).
    Stable,
    /// Changes with events the game knows of: deaths, heroes, teams,
    /// players joining and leaving.
    Event,
    /// May change at any time.
    Volatile,
}

fn kind(op: Op, v: overrust_catalog::ValueId) -> Kind {
    let f = catalog().value(v);
    match op {
        Op::Oracle if f.tags.has(Tags::CONST) || f.tags.has(Tags::CTX) => Kind::Stable,
        // How long the stand-in holds (`oracle.rs`). A static one with a
        // vector parameter may be given a player, whose position it reads;
        // a per-player one changes when an action sets it, in any rule.
        Op::Oracle => match super::oracle::hold(v) {
            Hold::Static if !f.params.iter().any(|p| p.ty.base == BaseTy::Vector) => Kind::Stable,
            Hold::Phase => Kind::Event,
            _ => Kind::Volatile,
        },
        Op::RandInt
        | Op::RandReal
        | Op::RandValue
        | Op::Randomized
        | Op::TotalTime
        | Op::PositionOf
        // Where players stand, and with a line-of-sight check the oracle.
        | Op::Nearest(_)
        | Op::WithinRadius
        | Op::Health
        | Op::MaxHealth
        | Op::NormalizedHealth
        | Op::Last(_)
        | Op::Count(_)
        | Op::Shown(_)
        // Where players stand (`Sim::on_objective`).
        | Op::OnObjective
        | Op::Players(Life::OnObjective | Life::OffObjective)
        | Op::CountPlayers(Life::OnObjective | Life::OffObjective) => Kind::Volatile,
        Op::Script(q) => match q {
            super::script::Query::IsBot | super::script::Query::Host => Kind::Event,
            _ => Kind::Volatile,
        },
        Op::Players(_)
        | Op::CountPlayers(_)
        | Op::IsAlive
        | Op::IsDead
        | Op::HasSpawned
        | Op::SlotOf
        | Op::TeamOf
        | Op::HeroOf
        | Op::InSlot
        | Op::OnHero
        | Op::CountOnHero
        | Op::HeroPlayed => Kind::Event,
        _ => match f.ident {
            "update_every_frame" => Kind::Volatile,
            "has_spawned" | "is_game_in_progress" => Kind::Event,
            _ => Kind::Stable,
        },
    }
}

/// Is a player given where `v` takes a point? The value then reads where
/// the player stands, as `Position Of` does. Only a value that is a player
/// by its own type is seen, not a variable that holds one.
fn player_as_point(prog: &Program, v: overrust_catalog::ValueId, args: &[ExprId]) -> bool {
    let params = &catalog().value(v).params;
    args.iter().zip(params.iter()).any(|(&a, p)| {
        p.ty.base == BaseTy::Vector
            && matches!(prog.expr(a), Expr::Value(w, _)
                if catalog().value(*w).ret.base == BaseTy::Player)
    })
}

impl Deps {
    pub(crate) fn of(prog: &Program, ops: &[Op], conds: &[ExprId]) -> Deps {
        let mut d = Deps::default();
        for &c in conds {
            d.walk(prog, ops, c);
        }
        for v in [&mut d.globals, &mut d.mine, &mut d.anyone] {
            v.sort_unstable();
            v.dedup();
        }
        d
    }

    fn player(&mut self, prog: &Program, ops: &[Op], who: ExprId, var: u16) {
        let me = matches!(prog.expr(who), Expr::Value(v, a)
            if a.is_empty() && matches!(ops[usize::from(v.0)], Op::EventPlayer));
        if me {
            self.mine.push(var);
        } else {
            self.anyone.push(var);
            self.walk(prog, ops, who);
        }
    }

    fn walk(&mut self, prog: &Program, ops: &[Op], e: ExprId) {
        match prog.expr(e) {
            Expr::Global(v) => self.globals.push(v.0),
            Expr::Player(p, v) => self.player(prog, ops, *p, v.0),
            Expr::Value(v, args) => {
                let op = ops[usize::from(v.0)];
                let var = |i: usize| match args.get(i).map(|&a| prog.expr(a)) {
                    Some(Expr::VarRef(_, var)) => Some(var.0),
                    _ => None,
                };
                match op {
                    Op::GlobalVar => self.globals.extend(var(0)),
                    Op::PlayerVar => match (args.first(), var(1)) {
                        (Some(&who), Some(x)) => self.player(prog, ops, who, x),
                        (Some(&who), None) => self.walk(prog, ops, who),
                        _ => {}
                    },
                    _ => {
                        match kind(op, *v) {
                            Kind::Volatile => self.volatile = true,
                            Kind::Event => self.event = true,
                            Kind::Stable => {}
                        }
                        self.point |= player_as_point(prog, *v, args);
                        for &a in args.iter() {
                            self.walk(prog, ops, a);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// By rule: is it enabled, and do its conditions read where a player stands
/// only by giving the
/// player as a point? The on-change counts (the registered measure, kept as
/// it is) charge such a rule no check while the player walks; the opt-in
/// fitted table charges it every check, as for `Position Of`.
pub fn checked_every_tick(prog: &Program) -> Vec<bool> {
    let ops = super::eval::ops();
    prog.rules
        .iter()
        .map(|r| {
            let d = Deps::of(prog, ops, &r.conditions);
            !r.disabled && d.point && !d.volatile
        })
        .collect()
}

/// Rules with a condition that holds a `Distance Between` the on-change
/// model checks only when something they read changes: it counts the
/// distance as a function of its arguments. In game such conditions cost
/// load while nothing changed (checks S12 and L2:S12_distance), where
/// unchanged variables, sums and vectors cost none (A18, L2:S12_sum,
/// L2:S12_vector): the game does not treat a distance as this model does.
/// Accounting only; what a rule does is the same either way. The rules of
/// [`checked_every_tick`] are left out: the table that reports this count
/// charges their every check.
pub fn unchanged_distances(prog: &Program) -> usize {
    fn holds(prog: &Program, ops: &[Op], e: ExprId) -> bool {
        match prog.expr(e) {
            Expr::Player(p, _) => holds(prog, ops, *p),
            Expr::Value(v, args) => {
                matches!(ops[usize::from(v.0)], Op::Distance)
                    || args.iter().any(|&a| holds(prog, ops, a))
            }
            _ => false,
        }
    }
    let ops = super::eval::ops();
    prog.rules
        .iter()
        .filter(|r| !r.disabled && r.conditions.iter().any(|&c| holds(prog, ops, c)))
        .filter(|r| {
            let d = Deps::of(prog, ops, &r.conditions);
            !d.volatile && !d.point
        })
        .count()
}

/// How the game notices a change in what a rule's conditions read, for
/// values that change without an event (check A20).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Sampling {
    /// Variables, events and constants only: re-checked on every change
    /// (checks A18, A19), as the simulator does.
    #[default]
    OnChange,
    /// A value that may change at any time and whose sampling is not
    /// measured (time, facing, health ...).
    Unmeasured,
    /// `Position Of` or a ray cast outside `Update Every Frame`: the game
    /// saw only 0.24 and 0.20 of their rises (check A20).
    Sampled,
    /// A random value: drawing it again is no change the game sees
    /// (e06-assumptions.ow D2).
    Random,
}

impl Sampling {
    /// The worst sampling among a rule's conditions.
    pub(crate) fn of(prog: &Program, ops: &[Op], conds: &[ExprId]) -> Sampling {
        conds
            .iter()
            .map(|&c| sampling(prog, ops, c))
            .max()
            .unwrap_or_default()
    }
}

fn sampling(prog: &Program, ops: &[Op], e: ExprId) -> Sampling {
    let (v, args) = match prog.expr(e) {
        Expr::Player(p, _) => return sampling(prog, ops, *p),
        Expr::Value(v, args) => (*v, args),
        _ => return Sampling::OnChange,
    };
    let op = ops[usize::from(v.0)];
    let here = match catalog().value(v).ident {
        // Checked every frame: the game saw 0.99 of the rises (A20).
        "update_every_frame" => return Sampling::OnChange,
        "ray_cast_hit_position" | "ray_cast_hit_normal" | "ray_cast_hit_player" => {
            Sampling::Sampled
        }
        _ if matches!(op, Op::PositionOf) => Sampling::Sampled,
        _ if matches!(
            op,
            Op::RandInt | Op::RandReal | Op::RandValue | Op::Randomized
        ) =>
        {
            Sampling::Random
        }
        _ if !matches!(op, Op::GlobalVar | Op::PlayerVar) && kind(op, v) == Kind::Volatile => {
            Sampling::Unmeasured
        }
        _ if player_as_point(prog, v, args) => Sampling::Unmeasured,
        _ => Sampling::OnChange,
    };
    args.iter()
        .map(|&a| sampling(prog, ops, a))
        .fold(here, Sampling::max)
}

/// Stamps of the last write and the last change of a variable.
type Stamps = [u64; 2];

/// The state the on-change model keeps during a run.
pub(crate) struct Watch {
    /// By rule.
    deps: Vec<Deps>,
    /// Variables some condition reads (others are not stamped).
    g_watched: Vec<bool>,
    p_watched: Vec<bool>,
    /// Increases at every stamped write.
    stamp: u64,
    globals: Vec<Stamps>,
    /// By player, then variable.
    players: Vec<Vec<Stamps>>,
    /// By variable: the last write for any player.
    any_player: Vec<Stamps>,
    /// Event-driven state per player, and when it last changed.
    event_state: Vec<u64>,
    event_at: u64,
    /// The tick and the effects recorded when the event state was last
    /// looked at: it changes only at the start of a tick and in actions on
    /// the world.
    seen_at: Option<(u32, u64)>,
    /// By rule: its conditions read a volatile value, so every check
    /// counts (the caller counts those without asking).
    always: Vec<bool>,
    /// By rule, then instance (0: global, 1 + k: player k), `stride`
    /// instances a rule: the stamp at the previous check, 0 before the
    /// first.
    last: Vec<u64>,
    stride: usize,
    /// By rule: the checks counted and their values, under the model and
    /// its strict variant.
    counts: Vec<[u64; 4]>,
}

impl Watch {
    pub(crate) fn new(prog: &Program, ops: &[Op], players: usize) -> Watch {
        let deps: Vec<Deps> = prog
            .rules
            .iter()
            .map(|r| Deps::of(prog, ops, &r.conditions))
            .collect();
        let mut g_watched = Vec::new();
        let mut p_watched = Vec::new();
        let mark = |v: &mut Vec<bool>, i: u16| {
            let i = usize::from(i);
            if v.len() <= i {
                v.resize(i + 1, false);
            }
            v[i] = true;
        };
        for d in &deps {
            d.globals.iter().for_each(|&i| mark(&mut g_watched, i));
            d.mine
                .iter()
                .chain(&d.anyone)
                .for_each(|&i| mark(&mut p_watched, i));
        }
        let stride = players + 1;
        Watch {
            last: vec![0; deps.len() * stride],
            stride,
            always: deps.iter().map(|d| d.volatile).collect(),
            counts: vec![[0; 4]; deps.len()],
            deps,
            g_watched,
            p_watched,
            stamp: 1,
            globals: Vec::new(),
            players: Vec::new(),
            any_player: Vec::new(),
            event_state: Vec::new(),
            event_at: 0,
            seen_at: None,
        }
    }

    /// Every check of this rule counts.
    #[inline]
    pub(crate) fn always(&self, rule: usize) -> bool {
        self.always.get(rule).copied().unwrap_or(true)
    }

    #[inline]
    pub(crate) fn watches_global(&self, i: u16) -> bool {
        self.g_watched.get(usize::from(i)).copied().unwrap_or(false)
    }

    #[inline]
    pub(crate) fn watches_player(&self, i: u16) -> bool {
        self.p_watched.get(usize::from(i)).copied().unwrap_or(false)
    }

    fn bump(&mut self, s: &mut Stamps, changed: bool) {
        self.stamp += 1;
        s[0] = self.stamp;
        if changed {
            s[1] = self.stamp;
        }
    }

    pub(crate) fn wrote_global(&mut self, i: u16, changed: bool) {
        let i = usize::from(i);
        if self.globals.len() <= i {
            self.globals.resize(i + 1, [0; 2]);
        }
        let mut s = self.globals[i];
        self.bump(&mut s, changed);
        self.globals[i] = s;
    }

    pub(crate) fn wrote_player(&mut self, p: u8, i: u16, changed: bool) {
        let (p, i) = (usize::from(p), usize::from(i));
        if self.players.len() <= p {
            self.players.resize(p + 1, Vec::new());
        }
        if self.players[p].len() <= i {
            self.players[p].resize(i + 1, [0; 2]);
        }
        if self.any_player.len() <= i {
            self.any_player.resize(i + 1, [0; 2]);
        }
        let mut s = self.players[p][i];
        self.bump(&mut s, changed);
        self.players[p][i] = s;
        let a = &mut self.any_player[i];
        a[0] = s[0];
        if changed {
            a[1] = s[1];
        }
    }

    /// Notes the world's event-driven state; stamps a change.
    fn see_events(
        &mut self,
        world: &[SimPlayer],
        gone: &[bool],
        bot: &[bool],
        unseated: std::ops::Range<usize>,
    ) {
        let state = world.iter().enumerate().map(|(k, p)| {
            let flag = |v: &[bool]| u64::from(v.get(k).copied().unwrap_or(false));
            u64::from(p.alive)
                | (flag(gone) | u64::from(unseated.contains(&k))) << 1
                | flag(bot) << 2
                | u64::from(p.team) << 8
                | u64::from(p.slot) << 16
                | u64::from(p.hero) << 24
        });
        let same = self.event_state.len() == world.len()
            && state.clone().zip(&self.event_state).all(|(a, &b)| a == b);
        if !same {
            self.event_state.clear();
            self.event_state.extend(state);
            self.stamp += 1;
            self.event_at = self.stamp;
        }
    }

    fn last_mut(&mut self, rule: usize, ev: Option<u8>) -> Option<&mut u64> {
        let slot = ev.map_or(0, |k| usize::from(k) + 1);
        if slot >= self.stride {
            // A player joined: room for more instances per rule.
            let wider = slot + 1;
            let mut last = vec![0; self.deps.len() * wider];
            for (r, row) in self.last.chunks(self.stride).enumerate() {
                last[r * wider..r * wider + row.len()].copy_from_slice(row);
            }
            (self.last, self.stride) = (last, wider);
        }
        self.last.get_mut(rule * self.stride + slot)
    }

    /// The players were seated: the next check looks at the world again.
    pub(crate) fn reseat(&mut self) {
        self.seen_at = None;
    }

    /// The next check of this instance counts whatever its inputs did (its
    /// event fired).
    pub(crate) fn forget(&mut self, rule: usize, ev: Option<u8>) {
        if let Some(l) = self.last_mut(rule, ev) {
            *l = 0;
        }
    }

    /// The checks of a rule counted and their values, under the model
    /// and under its strict variant.
    pub(crate) fn counted(&self, rule: usize) -> (super::CondWork, super::CondWork) {
        let c = self.counts.get(rule).copied().unwrap_or_default();
        let w = |checks, values| super::CondWork { checks, values };
        (w(c[0], c[1]), w(c[2], c[3]))
    }

    /// Counts a check of `rule` that evaluated `values` values, under the
    /// model and its strict variant if they would make it (`made`, from
    /// [`Self::due`]).
    pub(crate) fn count(&mut self, rule: usize, (due, strict): (bool, bool), values: u64) {
        if let Some(c) = self.counts.get_mut(rule) {
            if due {
                c[0] += 1;
                c[1] += values;
            }
            if strict {
                c[2] += 1;
                c[3] += values;
            }
        }
    }

    /// Whether the model and its strict variant would make a check of the
    /// instance now; records it as the instance's previous check, and
    /// notes the world's event state if a condition reads it. `world` is
    /// the players, who has left and who is a bot, and how many of the
    /// first players are not yet seated. The check's own evaluation
    /// changes nothing this reads, so it may come before or after; it is
    /// counted with [`Self::count`].
    pub(crate) fn due(
        &mut self,
        rule: usize,
        ev: Option<u8>,
        (world, gone, bot, unseated): (&[SimPlayer], &[bool], &[bool], std::ops::Range<usize>),
        when: (u32, u64),
    ) -> (bool, bool) {
        let Some(d) = self.deps.get(rule) else {
            return (true, true);
        };
        if d.volatile {
            return (true, true);
        }
        if d.event && self.seen_at != Some(when) {
            self.seen_at = Some(when);
            self.see_events(world, gone, bot, unseated);
        }
        let stamp = self.stamp;
        let Some(last) = self.last_mut(rule, ev).map(|l| std::mem::replace(l, stamp)) else {
            return (true, true);
        };
        let d = &self.deps[rule];
        if last == 0 || (d.event && self.event_at > last) {
            return (true, true);
        }
        let mut due = [false; 2];
        let mut see = |s: Option<&Stamps>| {
            if let Some(s) = s {
                due[0] |= s[0] > last;
                due[1] |= s[1] > last;
            }
        };
        for &g in &d.globals {
            see(self.globals.get(usize::from(g)));
        }
        if let Some(k) = ev {
            let mine = self.players.get(usize::from(k));
            for &v in &d.mine {
                see(mine.and_then(|m| m.get(usize::from(v))));
            }
        }
        for &v in &d.anyone {
            see(self.any_player.get(usize::from(v)));
        }
        (due[0], due[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> overrust_catalog::ValueId {
        catalog().value_by_ident(s).unwrap()
    }

    #[test]
    fn oracle_values_are_marked_by_how_long_they_hold() {
        // Static with no position parameter: a function of its arguments.
        assert!(kind(Op::Oracle, id("current_map")) == Kind::Stable);
        assert!(kind(Op::Oracle, id("all_tank_heroes")) == Kind::Stable);
        // Static, but a vector parameter may be given a player.
        assert!(kind(Op::Oracle, id("nearest_walkable_position")) == Kind::Volatile);
        // Set by actions in any rule.
        assert!(kind(Op::Oracle, id("max_ammo")) == Kind::Volatile);
        assert!(kind(Op::Oracle, id("max_health_of_type")) == Kind::Volatile);
        assert!(kind(Op::Oracle, id("allowed_heroes")) == Kind::Volatile);
        // Phases follow `Is Game In Progress`.
        assert!(kind(Op::Oracle, id("is_between_rounds")) == Kind::Event);
        assert!(kind(Op::Oracle, id("match_round")) == Kind::Volatile);
        assert!(kind(Op::Oracle, id("eye_position")) == Kind::Volatile);
    }

    #[test]
    fn the_geometry_values_are_marked() {
        // Where players stand changes at any time; the angles are pure.
        assert!(kind(Op::Nearest(false), id("closest_player_to")) == Kind::Volatile);
        assert!(kind(Op::Nearest(true), id("farthest_player_from")) == Kind::Volatile);
        assert!(kind(Op::WithinRadius, id("players_within_radius")) == Kind::Volatile);
        assert!(kind(Op::AngleBetween, id("angle_between_vectors")) == Kind::Stable);
        assert!(kind(Op::AngleDiff, id("angle_difference")) == Kind::Stable);
    }
}
