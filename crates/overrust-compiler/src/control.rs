//! Caller-scoped actions: actions whose meaning depends on the body that
//! runs them, so that code moved from one body into another (a subroutine
//! written in place of its call, `inline-subs`; a function made a
//! subroutine, F2; a sequence moved into a subroutine, outlining) means
//! something else unless they are rewritten or the move is refused.
//!
//! One classification, used by every pass that moves code between bodies:
//!
//! * [`Scope::Returns`]: `Abort`, `Abort If`. In a subroutine they return
//!   to the caller (Q3 in game); in a rule they end the rule.
//! * [`Scope::Restarts`]: `Loop`, `Loop If`: run the body again from its
//!   first action.
//! * [`Scope::Counts`]: `Skip`, `Skip If`, and a bare `Else` that jumps (as
//!   OverPy's `switch` writes): they jump by counting the body's actions.
//! * [`Scope::LoopJump`]: `Break`, `Continue`: they act on the innermost
//!   loop, so they are scoped to the body only outside a loop of the code
//!   that moves.
//! * [`Scope::RuleConditions`]: `Abort If Condition Is ...`, `Loop If
//!   Condition Is ...`, and a `Wait` whose behaviour is not `Ignore
//!   Condition`: they test the conditions of the rule that runs them (G5
//!   read one level).
//! * [`Scope::Waits`]: a `Wait` that ignores the conditions, `Wait Until`:
//!   the thread that runs them waits, which a call passes on to its caller
//!   (G2).
//! * [`Scope::Free`]: anything else.
//!
//! Event values (`Event Player`, ...) and `Last ...` values also depend on
//! the body, but they are values: `outline::touch` tracks them.

use overrust_catalog::{ActionId, catalog};
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};
use std::sync::OnceLock;

/// What moving an action into another body does to its meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Free,
    Returns,
    Restarts,
    Counts,
    LoopJump,
    RuleConditions,
    Waits,
}

/// The actions [`Scope`] names.
pub struct Control {
    pub abort: ActionId,
    pub abort_if: ActionId,
    pub r#loop: ActionId,
    pub loop_if: ActionId,
    pub skip: ActionId,
    pub skip_if: ActionId,
    pub r#else: ActionId,
    pub r#break: ActionId,
    pub r#continue: ActionId,
    pub wait: ActionId,
    pub wait_until: ActionId,
    /// `Abort If Condition Is False`, `... Is True`, `Loop If Condition Is
    /// False`, `... Is True`.
    pub conditions: [ActionId; 4],
}

impl Control {
    pub fn get() -> &'static Control {
        static C: OnceLock<Control> = OnceLock::new();
        C.get_or_init(|| {
            let c = catalog();
            let a = |n: &str| c.must_action(n);
            Control {
                abort: a("abort"),
                abort_if: a("abort_if"),
                r#loop: a("loop"),
                loop_if: a("loop_if"),
                skip: a("skip"),
                skip_if: a("skip_if"),
                r#else: a("else"),
                r#break: a("break"),
                r#continue: a("continue"),
                wait: a("wait"),
                wait_until: a("wait_until"),
                conditions: [
                    a("abort_if_condition_is_false"),
                    a("abort_if_condition_is_true"),
                    a("loop_if_condition_is_false"),
                    a("loop_if_condition_is_true"),
                ],
            }
        })
    }

    /// The scope of action `id`, its arguments not known: a `Wait` is
    /// [`Scope::Waits`] (see [`Control::scope_in`]).
    pub fn scope(&self, id: ActionId) -> Scope {
        match id {
            x if x == self.abort || x == self.abort_if => Scope::Returns,
            x if x == self.r#loop || x == self.loop_if => Scope::Restarts,
            x if x == self.skip || x == self.skip_if || x == self.r#else => Scope::Counts,
            x if x == self.r#break || x == self.r#continue => Scope::LoopJump,
            x if self.conditions.contains(&x) => Scope::RuleConditions,
            x if x == self.wait || x == self.wait_until => Scope::Waits,
            _ => Scope::Free,
        }
    }

    /// The scope of action `id` with arguments `args` in `p`: a `Wait`
    /// whose behaviour is not `Ignore Condition` is
    /// [`Scope::RuleConditions`].
    pub fn scope_in(&self, p: &Program, id: ActionId, args: &[ExprId]) -> Scope {
        if id == self.wait && !plain_wait(p, args) {
            return Scope::RuleConditions;
        }
        self.scope(id)
    }

    /// Whether `b` runs an action (enabled) whose scope `bad` refuses,
    /// a [`Scope::LoopJump`] counted only outside a loop of `b` (`in_loop`:
    /// `b` is itself inside one).
    pub fn any_in(
        &self,
        p: &Program,
        b: &[Stmt],
        in_loop: bool,
        bad: &impl Fn(Scope) -> bool,
    ) -> bool {
        b.iter().any(|s| match s {
            Stmt::Action {
                id, args, disabled, ..
            } => {
                let sc = self.scope_in(p, *id, args);
                !*disabled && bad(sc) && !(sc == Scope::LoopJump && in_loop)
            }
            Stmt::If {
                then, elifs, els, ..
            } => {
                self.any_in(p, then, in_loop, bad)
                    || elifs.iter().any(|(_, x)| self.any_in(p, x, in_loop, bad))
                    || els
                        .as_deref()
                        .is_some_and(|x| self.any_in(p, x, in_loop, bad))
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => self.any_in(p, body, true, bad),
        })
    }
}

/// Whether `b` keeps its actions exactly as written: it holds a counted
/// jump ([`Scope::Counts`]: `Skip`, `Skip If`, a bare `Else`), enabled or
/// not, at any depth. A jump counts the actions it passes over, so no pass
/// may add, remove, move, share or split an action of such a body (folding
/// may still simplify the arguments)
/// (language.md, "Existing Workshop code"): not outlining, not hoisting,
/// not inlining a subroutine into it or out of it, not making a call in
/// it a subroutine call. It is `Special::counted_jumps`, which the older
/// passes ask (a test holds the two the same).
pub fn fixed_layout(b: &[Stmt]) -> bool {
    let c = Control::get();
    b.iter().any(|s| match s {
        Stmt::Action { id, .. } => c.scope(*id) == Scope::Counts,
        Stmt::If {
            then, elifs, els, ..
        } => {
            fixed_layout(then)
                || elifs.iter().any(|(_, x)| fixed_layout(x))
                || els.as_deref().is_some_and(fixed_layout)
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => fixed_layout(body),
    })
}

/// Whether a `Wait`'s behaviour argument is `Ignore Condition` (G2's), the
/// default when it is not written. Any other one tests the calling rule's
/// conditions.
pub fn plain_wait(p: &Program, args: &[ExprId]) -> bool {
    match args.get(1).map(|e| p.expr(*e)) {
        None => true,
        Some(Expr::Literal(e, v)) => {
            catalog().enum_(*e).variants[usize::from(*v)].wname == "Ignore Condition"
        }
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_action_has_its_scope() {
        let c = Control::get();
        assert_eq!(c.scope(c.abort), Scope::Returns);
        assert_eq!(c.scope(c.abort_if), Scope::Returns);
        assert_eq!(c.scope(c.r#loop), Scope::Restarts);
        assert_eq!(c.scope(c.loop_if), Scope::Restarts);
        assert_eq!(c.scope(c.skip), Scope::Counts);
        assert_eq!(c.scope(c.skip_if), Scope::Counts);
        assert_eq!(c.scope(c.r#else), Scope::Counts);
        assert_eq!(c.scope(c.r#break), Scope::LoopJump);
        assert_eq!(c.scope(c.r#continue), Scope::LoopJump);
        for x in c.conditions {
            assert_eq!(c.scope(x), Scope::RuleConditions);
        }
        assert_eq!(c.scope(c.wait), Scope::Waits);
        assert_eq!(c.scope(c.wait_until), Scope::Waits);
        let set = catalog().must_action("set_global_var");
        assert_eq!(c.scope(set), Scope::Free);
    }

    #[test]
    fn fixed_layout_is_counted_jumps() {
        let sp = overrust_workshop::Special::get();
        let c = Control::get();
        let act = |id| Stmt::Action {
            id,
            args: Box::default(),
            disabled: false,
            comment: None,
            src: overrust_workshop::ir::Src::NONE,
        };
        let set = catalog().must_action("set_global_var");
        for id in [c.skip, c.skip_if, c.r#else, c.abort, c.r#loop, set] {
            let b = [act(id)];
            assert_eq!(fixed_layout(&b), sp.counted_jumps(&b), "{id:?}");
        }
    }

    #[test]
    fn no_other_action_of_the_catalog_is_named_like_a_control_action() {
        // A new control action in the catalog must be classified here.
        let c = Control::get();
        let words = ["abort", "loop", "skip", "break", "continue", "wait"];
        for i in 0..catalog().actions.len() {
            let id = ActionId(i as u16);
            let ident = catalog().action(id).ident;
            if words.iter().any(|w| ident.starts_with(w)) && ident != "else" {
                assert_ne!(c.scope(id), Scope::Free, "{ident}");
            }
        }
    }
}
