//! Which numbers are never negative, for the one rewrite that needs it:
//! `arr[i] = arr[i] op y` as a Modify (`as_modify`).
//!
//! The proof is by what the value is, so it holds whenever the value is
//! evaluated and whatever other rules write in between: no variable
//! counts, declared or local, but one kind of loop counter
//! ([`super::Local::counts_up`]).
//!
//! That counter is of a `for` range that starts and steps at 0 or more,
//! and its body neither writes it nor may wait. A local's variable is not
//! its own: other locals of the same rule or subroutine share it when
//! their live ranges do not meet, and another run of the same code (a
//! second leaver's in a `left` rule, whose locals are global variables, a
//! second caller's in a subroutine) writes them there. But another run
//! gets a turn only while this one waits (check A1: no action runs another
//! rule's actions in the middle of a rule). With no wait from the loop's
//! start to its end, nothing but the body and the loop itself writes the
//! counter, in any kind of rule, subroutine or inlined function. A body
//! that may wait, calls a subroutine or calls a closure is refused
//! ([`Lowerer::block_may_wait`]), also where its rule runs only once.

use super::{Lowerer, VIRTUAL_BASE};
use overrust_workshop::ir::{Expr, ExprId, VarIdx, VarScope};

impl Lowerer<'_> {
    /// Whether `e` is proved to be 0 or more whenever it is evaluated.
    pub(super) fn never_negative(&mut self, e: ExprId) -> bool {
        let e = crate::opt::fold_expr(&mut self.b, e);
        self.not_negative(e)
    }

    fn not_negative(&self, e: ExprId) -> bool {
        match self.b.get(e) {
            Expr::Num(n) => *n >= 0.0,
            Expr::Global(v) => self.counts_up(VarScope::Global, *v),
            Expr::Player(p, v) => {
                matches!(self.b.get(*p), Expr::Value(f, _) if *f == self.sp.event_player)
                    && self.counts_up(VarScope::Player, *v)
            }
            Expr::Value(f, args) => {
                let (f, sp) = (*f, self.sp);
                if f == sp.count_of || f == sp.abs {
                    true
                } else if f == sp.add || f == sp.multiply || f == sp.min {
                    args.iter().all(|&x| self.not_negative(x))
                } else if f == sp.max {
                    args.iter().any(|&x| self.not_negative(x))
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// Whether variable `v` is the counter of such a loop.
    fn counts_up(&self, scope: VarScope, v: VarIdx) -> bool {
        v.0.checked_sub(VIRTUAL_BASE)
            .and_then(|l| self.locals.get(usize::from(l)))
            .is_some_and(|l| l.counts_up && l.scope == scope)
    }
}
