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
//!   is re-evaluated, and costs nothing here;
//! - in its creator's context (the event player of the rule that made
//!   it), without the event's values, which belong to that rule's run;
//! - without a trace: the random state is restored and nothing the run
//!   relies on is recorded, so counting this work never changes what the
//!   program does (`tests/accounting_neutral.rs`), and with accounting off
//!   it is not done at all.
//!
//! Its values count as `reevaluation`, for the rule that made the entity;
//! a surcharge inside (a `Custom String`, a ray cast in an effect's
//! position) counts in its own class too, as in an action.
//!
//! A player leaving does not remove what was made for it (check L6), so
//! its entities keep re-evaluating. `Start ...` actions and health pools
//! with a re-evaluating option are not modelled
//! (`fidelity::ONGOING_REEVAL`); chases are (`chase.rs`), and count their
//! re-evaluations in the same class.
//!
//! Performance: an entity whose re-evaluated arguments contain nothing
//! whose work varies with the data (`If-Then-Else`, the array lambdas,
//! and the array searches that stop at a match) does the same work every
//! tick, so it is evaluated once and that work reused. Debug builds
//! evaluate it anyway and check the reuse.

use super::Sim;
use super::eval::Op;
use super::value::Value;
use super::work::{CLASSES, Class, Work};
use crate::ir::{Expr, ExprId, Program, Src};
use overrust_catalog::{ActionId, BaseTy, catalog};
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
    /// Its creator's event player and rule.
    ev: Option<u8>,
    rule: usize,
    /// The tick it was made.
    made: u32,
    /// The values and the surcharges one re-evaluation counts, once
    /// known, when they never change.
    memo: Option<(u64, Work)>,
    /// Whether they never change.
    fixed: bool,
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
        self.recurring.push(Entity {
            kind: kind as u8,
            handle,
            at,
            exprs,
            ev,
            rule: self.current,
            made: self.tick,
            memo: None,
            fixed,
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
        for x in list.iter_mut().filter(|x| x.made < tick) {
            match x.memo {
                Some((n, w)) if !cfg!(debug_assertions) => self.count_reused(x.rule, n, w),
                memo => {
                    let done = self.reevaluate(&x.exprs, x.ev, x.rule);
                    debug_assert!(memo.is_none_or(|m| m == done), "{memo:?} != {done:?}");
                    if x.fixed {
                        x.memo = Some(done);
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
    /// recorded, no event values. Returns the values and the surcharges.
    fn reevaluate(&mut self, exprs: &[ExprId], ev: Option<u8>, rule: usize) -> (u64, Work) {
        let saved = (
            self.rng,
            self.evaluated,
            self.reevaluating,
            self.apart,
            self.current,
        );
        let data = self.cur_data.take();
        let before = self.cost.work;
        self.reevaluating = true;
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
        (n, w)
    }
}
