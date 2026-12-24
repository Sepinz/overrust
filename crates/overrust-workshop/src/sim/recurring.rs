//! What living entities keep evaluating: the recurring work of texts,
//! effects and icons created with a re-evaluating option.
//!
//! A `Create HUD Text` whose option is `Visible To and String` goes on
//! evaluating its visibility and string after it has run, every tick the
//! text is alive. The simulator does not show entities, so what those
//! evaluations give is not kept: only their work is counted, as the
//! `reevaluation` class (not as values: they are not the rules' own work,
//! and the provisional tick budget, which knows only actions and values,
//! does not see them). The schedule is assumed (`fidelity::ENTITY_REEVAL`):
//!
//! - an entity re-evaluates from the tick after its creation (its
//!   creation evaluated everything once, counted as the action's values)
//!   until a destroy action removes it; one created and destroyed in the
//!   same tick never re-evaluates, nor does a creation the game refused
//!   (over the text limit: it made nothing);
//! - once per tick, after the rules, in the order the entities were made;
//! - only the parts the option names whose arguments can change
//!   (`reeval::seen`): a constant part shows the same whether or not it
//!   is re-evaluated (check A25 measured that), and is assumed to cost
//!   nothing (A25 did not measure cost);
//! - once for all its viewers: the game may evaluate a part per viewer
//!   (a `Local Player` string most plausibly), which is not modelled;
//! - in its creator's context: the event player of the rule that made it
//!   and the event's values that run had (entities.ow N2, 2026-12-11: a
//!   text a bot's damage made showed the bot's name and the damage, 30,
//!   for the 2.7 s until the bot left, not 0);
//! - without a trace: the random state is restored and nothing the run
//!   relies on is recorded, so counting this work never changes what the
//!   program does (`tests/accounting_neutral.rs`), and with accounting off
//!   it is not done at all.
//!
//! Its values count as `reevaluation`, for the rule that made the entity;
//! a surcharge inside (a `Custom String`, a ray cast in an effect's
//! position) counts in its own class too, as in an action.
//!
//! A player leaving takes the entities their own rules made (entities.ow
//! N3; `fidelity::ENTITY_AFTER_LEAVE`), so those stop re-evaluating; what
//! another rule made for them stays and goes on (check L6). A
//! resource-limit stop inside a re-evaluation ends the run, as one in a
//! rule does. `Start ...` actions and health pools
//! with a re-evaluating option are not modelled
//! (`fidelity::ONGOING_REEVAL`); chases are (`chase.rs`), and count their
//! re-evaluations in the same class, on their own assumed schedule
//! (`fidelity::CHASE_REEVAL`).
//!
//! `Local Player`, each viewer's own, keeps in an entity's re-evaluations
//! the answer it had at the entity's creation (the simulator's oracle
//! would otherwise answer anew every tick, which no viewer sees).
//!
//! Performance: an entity whose re-evaluated arguments contain nothing
//! whose work varies with the data (`If-Then-Else`, the array lambdas,
//! and the array searches that stop at a match) does the same work every
//! tick, so it is evaluated once and that work reused. One whose every
//! such choice depends only on constants, variables, its event player,
//! `Local Player` and the roster (who is in the match, their teams,
//! slots, heroes and lives) does the same work while none of those has
//! changed: its work is reused until a variable that re-evaluation read
//! changes value, a player it used as a point (`Distance Between(Event
//! Player, ..)`) moves, or the roster changes. Only the variables a choice can
//! read count (by index; of any player for a player variable): one that
//! only feeds a text or a number changes the result, not the work. Both
//! are exact relative to the simulator's own model (they count what
//! evaluating would count), not a claim about the game. Debug builds
//! evaluate every entity anyway and check each reuse.

use super::Sim;
use super::eval::{Life, Op};
use super::script::EventData;
use super::value::Value;
use super::work::{CLASSES, Class, Work};
use crate::ir::{Expr, ExprId, Program, Src};
use overrust_catalog::{ActionId, BaseTy, ValueId, catalog};
use overrust_syntax::FxHashMap;
use std::sync::OnceLock;

/// A living entity that re-evaluates something.
#[derive(Clone, Debug)]
pub(crate) struct Entity {
    /// Kind (of `entities::KINDS`) and handle.
    kind: u8,
    handle: u64,
    /// Where it was made.
    at: Src,
    /// The arguments it re-evaluates.
    exprs: Box<[ExprId]>,
    /// Its creator's event player, rule and event values.
    ev: Option<u8>,
    rule: usize,
    data: Option<EventData>,
    /// The tick it was made.
    made: u32,
    /// The values and the surcharges one re-evaluation counts, once
    /// known, when they never change or what they depend on has not; the
    /// write stamp and the roster key when they were found, and the
    /// variables that re-evaluation read and the players whose place it did.
    memo: Option<(u64, Work)>,
    memo_at: u64,
    memo_roster: u64,
    deps: Box<[u32]>,
    /// Whether they never change.
    fixed: bool,
    /// Otherwise, whether they are a function of the variables read (and,
    /// if `roster`, of the roster): reused while none has changed.
    keyed: Option<Keyed>,
}

/// Of an entity whose re-evaluations depend only on variables: whether on
/// the roster too, and the variables its choices read (by index: of any
/// player for a player variable).
#[derive(Clone, Debug, Default)]
pub(crate) struct Keyed {
    roster: bool,
    globals: Vec<u16>,
    players: Vec<u16>,
}

impl Keyed {
    /// Whether `key` can be something a choice reads: a variable
    /// ([`var_key`]) by its index, where a player stands ([`place_key`])
    /// always.
    fn chooses(&self, key: u32) -> bool {
        if key >> 30 == 1 {
            return true;
        }
        let i = (key & 0xffff) as u16;
        if key >> 31 == 0 {
            self.globals.contains(&i)
        } else {
            self.players.contains(&i)
        }
    }
}

/// Where player `k` stands, as a key beside the variables' ([`var_key`]).
pub(crate) fn place_key(k: u8) -> u32 {
    1 << 30 | u32::from(k)
}

/// A variable as a key: a global's index, or a player's and an index.
pub(crate) fn var_key(player: Option<u8>, i: u16) -> u32 {
    match player {
        None => u32::from(i),
        Some(k) => 1 << 31 | u32::from(k) << 16 | u32::from(i),
    }
}

/// When each variable last changed value and each player last moved, while
/// entities re-evaluate: a stamp that grows with every change.
#[derive(Clone, Debug, Default)]
pub(crate) struct Writes {
    stamp: u64,
    at: FxHashMap<u32, u64>,
}

impl Writes {
    pub(crate) fn changed(&mut self, key: u32) {
        self.stamp += 1;
        self.at.insert(key, self.stamp);
    }

    /// Whether none of `deps` changed after stamp `at`.
    fn unchanged(&self, deps: &[u32], at: u64) -> bool {
        deps.iter().all(|k| self.at.get(k).is_none_or(|&s| s <= at))
    }
}

/// `Local Player`.
pub(crate) fn local_player() -> ValueId {
    static V: OnceLock<ValueId> = OnceLock::new();
    *V.get_or_init(|| catalog().must_value("local_player"))
}

/// By action: the `reevaluation` parameter of an action whose
/// re-evaluation is not modelled (`Start ...` actions, health pools,
/// `Set Objective Description`, `Create Projectile Effect`): all but the
/// creations of `reeval.rs` and the chases.
fn ongoing_table() -> &'static [Option<usize>] {
    static T: OnceLock<Vec<Option<usize>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        c.actions
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let id = ActionId(i as u16);
                if super::reeval::creation(id).is_some() || f.ident.starts_with("chase_") {
                    return None;
                }
                f.params.iter().position(|p| p.name == "reevaluation")
            })
            .collect()
    })
}

/// Whether action `id`, run with `vals`, keeps evaluating something the
/// simulator does not model: its option is not `None`.
pub(crate) fn ongoing(id: ActionId, vals: &[Value]) -> bool {
    let Some(&Some(param)) = ongoing_table().get(usize::from(id.0)) else {
        return false;
    };
    match vals.get(param) {
        Some(Value::Enum(e, k)) => catalog()
            .enum_(*e)
            .variants
            .get(usize::from(*k))
            .is_some_and(|v| v.wname != "None"),
        // A missing option takes its default, which re-evaluates.
        _ => {
            let f = catalog().action(id);
            matches!(f.params[param].ty.base, BaseTy::Literal(_))
        }
    }
}

/// Whether evaluating `e` always does the same work: the same values, the
/// same surcharges.
fn fixed_count(prog: &Program, ops: &[Op], e: ExprId) -> bool {
    match prog.expr(e) {
        Expr::Value(v, args) => {
            let lazy = matches!(
                ops.get(usize::from(v.0)),
                Some(
                    Op::IfThenElse
                        | Op::Filtered
                        | Op::Mapped
                        | Op::Sorted
                        | Op::ForAll
                        | Op::ForAny
                        | Op::Contains
                        | Op::IndexOf
                        | Op::Remove
                )
            );
            !lazy && args.iter().all(|&a| fixed_count(prog, ops, a))
        }
        Expr::Player(p, _) => fixed_count(prog, ops, *p),
        _ => true,
    }
}

/// Whether evaluating `e` does the same work as long as the variables it
/// adds to `reads` keep their values: every choice it makes (an
/// `If-Then-Else`'s condition, an array lambda's array and body, an array
/// search) is a function of constants, variables and its event player.
fn work_by_vars(prog: &Program, ops: &[Op], e: ExprId, reads: &mut Keyed) -> bool {
    match prog.expr(e) {
        Expr::Value(v, args) => match ops.get(usize::from(v.0)) {
            Some(Op::IfThenElse) => {
                args.len() == 3
                    && by_vars(prog, ops, args[0], reads)
                    && work_by_vars(prog, ops, args[1], reads)
                    && work_by_vars(prog, ops, args[2], reads)
            }
            Some(
                Op::Filtered
                | Op::Mapped
                | Op::Sorted
                | Op::ForAll
                | Op::ForAny
                | Op::Contains
                | Op::IndexOf
                | Op::Remove,
            ) => args.iter().all(|&a| by_vars(prog, ops, a, reads)),
            _ => args.iter().all(|&a| work_by_vars(prog, ops, a, reads)),
        },
        Expr::Player(p, _) => work_by_vars(prog, ops, *p, reads),
        _ => true,
    }
}

/// Whether the value of `e` is a function of constants, the variables it
/// adds to `reads`, its event player (fixed for an entity), and where the
/// players stand that it uses as points. The last are found when it is
/// evaluated (`Sim::as_vec`): a variable or an element may hold the player.
fn by_vars(prog: &Program, ops: &[Op], e: ExprId, reads: &mut Keyed) -> bool {
    match prog.expr(e) {
        Expr::Global(v) => {
            reads.globals.push(v.0);
            true
        }
        Expr::Player(p, v) => {
            reads.players.push(v.0);
            by_vars(prog, ops, *p, reads)
        }
        Expr::Value(v, args) => {
            let Some(&op) = ops.get(usize::from(v.0)) else {
                return false;
            };
            let var = |i: usize| match args.get(i).map(|&a| prog.expr(a)) {
                Some(Expr::VarRef(_, v)) => Some(v.0),
                _ => None,
            };
            let all = |reads: &mut Keyed| args.iter().all(|&a| by_vars(prog, ops, a, reads));
            // No wildcard: a new `Op` must be placed here to compile.
            match op {
                Op::GlobalVar => var(0).inspect(|&i| reads.globals.push(i)).is_some(),
                Op::PlayerVar => {
                    var(1).inspect(|&i| reads.players.push(i)).is_some()
                        && args
                            .first()
                            .is_some_and(|&who| by_vars(prog, ops, who, reads))
                }
                // Kept from the entity's creation (`Sim::viewer_tick`), but
                // one of the players seated: the roster.
                Op::Oracle if *v == local_player() => {
                    reads.roster = true;
                    true
                }
                // Who is in the match, their teams, slots, heroes and
                // lives: the roster.
                Op::Players(Life::Any | Life::Alive | Life::Dead)
                | Op::CountPlayers(Life::Any | Life::Alive | Life::Dead)
                | Op::IsAlive
                | Op::IsDead
                | Op::HasSpawned
                | Op::TeamOf
                | Op::SlotOf
                | Op::HeroOf
                | Op::InSlot
                | Op::OnHero
                | Op::CountOnHero
                | Op::HeroPlayed => {
                    reads.roster = true;
                    all(reads)
                }
                // A function of its arguments alone.
                Op::Number
                | Op::Unary(_)
                | Op::Abs
                | Op::Arc(..)
                | Op::Binary(_)
                | Op::Round
                | Op::Atan(_)
                | Op::Bool(_)
                | Op::Null
                | Op::And
                | Op::Or
                | Op::Not
                | Op::Compare
                | Op::IfThenElse
                | Op::First
                | Op::Setting
                | Op::Array
                | Op::EmptyArray
                | Op::Append
                | Op::Remove
                | Op::Contains
                | Op::Slice
                | Op::CountOf
                | Op::FirstOf
                | Op::LastOf
                | Op::IndexOf
                | Op::ValueIn
                | Op::Filtered
                | Op::Mapped
                | Op::Sorted
                | Op::ForAll
                | Op::ForAny
                | Op::CurElem
                | Op::CurIdx
                | Op::Vector
                | Op::Const(_)
                | Op::Component(_)
                | Op::Towards
                | Op::Direction
                | Op::Distance
                | Op::Dot
                | Op::Cross
                | Op::Normalize
                | Op::Magnitude
                | Op::AngleBetween
                | Op::AngleDiff
                | Op::EventPlayer
                | Op::OppositeTeam
                | Op::CustomString
                | Op::LocalString
                | Op::StringContains
                | Op::StringLength
                | Op::Str(_)
                | Op::CustomColor => all(reads),
                // Answered by the oracle, the event, chance, time, the
                // entities alive, or where players stand and how they are.
                Op::Oracle
                | Op::Role(_)
                | Op::EventValue(_)
                | Op::Script(_)
                | Op::RandInt
                | Op::RandReal
                | Op::RandValue
                | Op::Randomized
                | Op::TotalTime
                | Op::Last(_)
                | Op::Count(_)
                | Op::PositionOf
                | Op::Nearest(_)
                | Op::WithinRadius
                | Op::Health
                | Op::MaxHealth
                | Op::NormalizedHealth
                | Op::OnObjective
                | Op::Players(Life::OnObjective | Life::OffObjective)
                | Op::CountPlayers(Life::OnObjective | Life::OffObjective)
                | Op::Shown(_) => false,
            }
        }
        Expr::Num(_) | Expr::Literal(..) | Expr::Text(_) => true,
        Expr::VarRef(..) | Expr::SubRef(_) => false,
    }
}

impl<const OBS: bool> Sim<'_, OBS>
where
    Self: super::debug::Hooks,
{
    /// After creation action `id` ran with `args`: if it made an entity
    /// that re-evaluates parts `bits` (`reeval::seen`), keep it.
    pub(crate) fn track_entity(
        &mut self,
        id: ActionId,
        kind: usize,
        args: &[ExprId],
        bits: u32,
        ev: Option<u8>,
        at: Src,
    ) {
        if !self.account || bits == 0 {
            return;
        }
        let Some(handle) = self.live.last_made(id) else {
            return;
        };
        let exprs: Box<[ExprId]> = super::reeval::params(id, bits)
            .into_iter()
            .filter_map(|i| args.get(i).copied())
            .collect();
        if exprs.is_empty() {
            return;
        }
        let fixed = exprs.iter().all(|&e| fixed_count(self.prog, self.ops, e));
        let keyed = (!fixed)
            .then(|| {
                let mut k = Keyed::default();
                exprs
                    .iter()
                    .all(|&e| work_by_vars(self.prog, self.ops, e, &mut k))
                    .then_some(k)
            })
            .flatten();
        self.recurring.push(Entity {
            kind: kind as u8,
            handle,
            at,
            exprs,
            ev,
            rule: self.current,
            data: self.cur_data,
            made: self.tick,
            memo: None,
            memo_at: 0,
            memo_roster: 0,
            deps: Box::default(),
            fixed,
            keyed,
        });
    }

    /// The end-of-tick re-evaluation of every living entity made before
    /// this tick; drops the entities destroyed since.
    pub(crate) fn reevaluate_entities(&mut self) {
        if self.recurring.is_empty() {
            return;
        }
        let mut list = std::mem::take(&mut self.recurring);
        list.retain(|x| self.live.alive(usize::from(x.kind), x.handle));
        let mut first: Option<Src> = None;
        let tick = self.tick;
        let roster = self.roster();
        for x in list.iter_mut().filter(|x| x.made < tick) {
            let valid = x.memo.filter(|_| {
                x.fixed
                    || x.keyed.as_ref().is_some_and(|k| {
                        (!k.roster || x.memo_roster == roster)
                            && self.writes.unchanged(&x.deps, x.memo_at)
                    })
            });
            match valid {
                Some((n, w)) if !cfg!(debug_assertions) => self.count_reused(x.rule, n, w),
                memo => {
                    if x.keyed.is_some() {
                        self.traced = Some(Vec::new());
                    }
                    let done = self.reevaluate(&x.exprs, x.ev, x.rule, x.data, x.made);
                    debug_assert!(memo.is_none_or(|m| m == done), "{memo:?} != {done:?}");
                    if let Some(mut deps) = self.traced.take() {
                        // Only what a choice may read decides the work.
                        if let Some(k) = &x.keyed {
                            deps.retain(|&d| k.chooses(d));
                        }
                        deps.sort_unstable();
                        deps.dedup();
                        x.deps = deps.into();
                    }
                    if x.fixed || x.keyed.is_some() {
                        x.memo = Some(done);
                        x.memo_at = self.writes.stamp;
                        x.memo_roster = roster;
                    }
                }
            }
            first.get_or_insert(x.at);
        }
        if let Some(at) = first {
            self.ledger
                .record(super::fidelity::ENTITY_REEVAL.dep(), self.tick, at);
        }
        // Entities made while re-evaluating (none: no action runs here).
        list.append(&mut self.recurring);
        self.recurring = list;
    }

    /// A key of the roster: who is in the match, and their teams, slots,
    /// heroes and lives.
    fn roster(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |x: u64| h = (h ^ x).wrapping_mul(0x0100_0000_01b3);
        mix(self.world.len() as u64);
        for (i, p) in self.world.iter().enumerate() {
            mix(u64::from(self.is_gone(i)));
            mix(u64::from(p.team) | u64::from(p.slot) << 8 | u64::from(p.hero) << 16);
            mix(u64::from(p.alive));
        }
        h
    }

    /// Counts a re-evaluation's work again without doing it, for `rule`:
    /// `n` values and the surcharges `w`.
    fn count_reused(&mut self, rule: usize, n: u64, w: Work) {
        let saved = self.current;
        self.current = rule;
        self.count_class(Class::Reevaluation, n);
        for c in CLASSES.into_iter().filter(|c| c.is_surcharge()) {
            if w.get(c) > 0 {
                self.count_class(c, w.get(c));
            }
        }
        self.current = saved;
    }

    /// Evaluates `exprs` for event player `ev` and counts the work for
    /// `rule`, without a trace: the values as `reevaluation`, surcharges in
    /// their classes; random state restored, no reliance or variable use
    /// recorded; the event values `data` the entity was made with.
    /// Returns the values and the surcharges.
    fn reevaluate(
        &mut self,
        exprs: &[ExprId],
        ev: Option<u8>,
        rule: usize,
        data: Option<EventData>,
        made: u32,
    ) -> (u64, Work) {
        let saved = (
            self.rng,
            self.evaluated,
            self.reevaluating,
            self.apart,
            self.current,
        );
        let data = std::mem::replace(&mut self.cur_data, data);
        let before = self.cost.work;
        self.reevaluating = true;
        self.viewer_tick = Some(made);
        self.apart = true;
        self.current = rule;
        for &e in exprs {
            self.eval(e, ev);
        }
        let n = self.evaluated - saved.1;
        let mut w = Work::default();
        for (k, d) in w.0.iter_mut().enumerate() {
            *d = self.cost.work.0[k] - before.0[k];
        }
        self.count_class(Class::Reevaluation, n);
        (
            self.rng,
            self.evaluated,
            self.reevaluating,
            self.apart,
            self.current,
        ) = saved;
        self.cur_data = data;
        self.viewer_tick = None;
        (n, w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_workshop;
    use overrust_syntax::Diagnostics;

    /// Whether the first use of `value` in `expr` (set to a global) is a
    /// function of variables.
    fn recurs(value: &str, expr: &str) -> bool {
        let src = format!(
            "variables {{ global: 0: a 1: b }}\n\
             rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Global.a = {expr}; }} }}"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let v = catalog().value_by_ident(value).unwrap();
        let e = (0..p.exprs.len())
            .map(|i| ExprId(i as u32))
            .find(|&e| matches!(p.expr(e), Expr::Value(x, _) if *x == v))
            .unwrap();
        by_vars(&p, super::super::eval::ops(), e, &mut Keyed::default())
    }

    #[test]
    fn the_geometry_values_are_placed() {
        assert!(recurs(
            "angle_between_vectors",
            "Angle Between Vectors(Global.b, Vector(0, 0, 1))"
        ));
        assert!(recurs("angle_difference", "Angle Difference(Global.b, 10)"));
        assert!(!recurs(
            "closest_player_to",
            "Closest Player To(Global.b, All Teams)"
        ));
        assert!(!recurs(
            "farthest_player_from",
            "Farthest Player From(Global.b, All Teams)"
        ));
        assert!(!recurs(
            "players_within_radius",
            "Players Within Radius(Global.b, 5, All Teams, Off)"
        ));
    }

    #[test]
    fn only_what_a_choice_reads_keys_a_reused_count() {
        // The branch taken reads `a`; the text in it reads `b`, written
        // every tick: the count does not follow `b`, so its writes do not
        // end the reuse (debug builds check every reuse).
        let src = r#"variables { global: 0: a 1: b }
rule("make") { event { Ongoing - Global; } actions {
    Global.a = 20;
    Create HUD Text(All Players(All Teams), If-Then-Else(Global.a > 10, Custom String("{0}", Global.b), 0), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
} }
rule("other") { event { Ongoing - Global; } actions { Wait(0.016, Ignore Condition); Global.b += 1; Loop; } }
"#;
        let mut d = Diagnostics::new();
        let p = parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let cfg = super::super::Config {
            ticks: 30,
            ..super::super::Config::default()
        };
        let mut sim = Sim::<false>::new(&p, &cfg);
        sim.run_ticks(&cfg, None);
        let x = &sim.recurring[0];
        let k = x.keyed.as_ref().unwrap();
        assert_eq!((&*k.globals, &*k.players), (&[0][..], &[][..]));
        assert_eq!(&*x.deps, &[var_key(None, 0)]);
        assert!(k.chooses(var_key(None, 0)) && !k.chooses(var_key(None, 1)));
        assert!(!k.chooses(var_key(Some(3), 0)));
    }
}
