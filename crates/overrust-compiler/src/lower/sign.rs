//! Which numbers are never negative, for the one rewrite that needs it:
//! `arr[i] = arr[i] op y` as a Modify (`as_modify`).
//!
//! The proof is by what the value is, so it holds whenever the value is
//! evaluated and whatever other rules write in between: no variable
//! counts, declared or local, but the counter of a `for` range that can
//! only count up from 0 or more ([`super::Local::counts_up`]). That counter
//! is a rule's local, which no other rule and no function can name, and its
//! loop's body is seen not to write it. A subroutine's counter does not
//! count: two rules can run the subroutine at once, and one run may write
//! another of its locals where the other run keeps the counter.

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
