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
//! gets a turn only while this one waits (check A1 and ledger row
//! `sched.no-interleaving`: no action runs another rule's actions in the
//! middle of a rule. Read for the actions tried, Damage, Kill, Set Status,
//! Create HUD Text, Start Rule and a bot's join and leave among them, and
//! taken for the rest; the row holds Heal inconclusive and Damage
//! doubtful). With no wait from the loop's
//! start to its end, nothing but the body and the loop itself writes the
//! counter, in any kind of rule, subroutine or inlined function. A body
//! that may wait, calls a subroutine or calls a closure is refused
//! ([`body_may_wait`]), also where its rule runs only once. A subroutine
//! that never waits is refused with the others: that costs the elements of
//! the read, nothing else.
//!
//! That is asked of the source, before the body is lowered. Should it miss
//! a wait, the lowered body shows it, and the program is lowered again
//! with no counter trusted (`Lowerer::counter_waited`).

use super::{Lowerer, VIRTUAL_BASE};
use overrust_syntax::ast::Block;
use overrust_workshop::ir::{Expr, ExprId, VarIdx, VarScope};

/// Whether another run may get a turn while `body` runs.
pub(super) fn body_may_wait(l: &Lowerer<'_>, body: &Block) -> bool {
    #[cfg(test)]
    if tests::MISS_WAITS.get() {
        return false;
    }
    l.block_may_wait(body)
}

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

#[cfg(test)]
mod tests {
    use crate::{Options, compile_str};
    use std::cell::Cell;

    thread_local! {
        /// Makes the check of a loop's body miss every wait.
        pub(super) static MISS_WAITS: Cell<bool> = const { Cell::new(false) };
    }

    fn compiled(body: &str, miss: bool) -> (String, usize) {
        let src = format!(
            "global arr: Array<Number> = [10, 20, 30];\nglobal n: Number = 3;\n\
             #[subroutine]\nfn sub() {{ n += 1; }}\n\
             rule \"r\" {{ let unused = 1; for k in 0..n {{ {body} }} }}\n\
             rule \"s\" {{ for k in 0..n {{ arr[k] = arr[k] + 7; }} sub(); arr[1] = arr[1] + 9; }}\n"
        );
        MISS_WAITS.set(miss);
        let (c, _) = compile_str("t.ovr", &src, Options::default());
        MISS_WAITS.set(false);
        assert!(!c.diags.has_errors(), "{:?}", c.diags.list);
        (c.output.expect("compiles"), c.diags.list.len())
    }

    /// A wait the check misses is seen once the body is lowered: no
    /// counter proves anything then, and each warning is said once.
    #[test]
    fn a_missed_wait_still_gives_the_set() {
        for body in [
            "wait(1); arr[k] = arr[k] + 5;",
            "arr[k] = arr[k] + 5; wait(1);",
            "arr[k] = arr[k] + 5; for j in 0..n { arr[j] = arr[j] + 5; wait(1); }",
        ] {
            let (seen, warned) = compiled(body, false);
            assert!(
                !seen.contains("] += 5") && seen.contains("] += 7"),
                "{seen}"
            );
            let (missed, warned_again) = compiled(body, true);
            assert!(
                !missed.contains("] += 5") && !missed.contains("] += 7"),
                "{missed}"
            );
            // A proof without a counter stays.
            assert!(missed.contains("[True] += 9"), "{missed}");
            assert_eq!((warned, warned_again), (1, 1));
        }
        // Nothing to miss: nothing is lowered again.
        let body = "arr[k] = arr[k] + 5;";
        assert_eq!(compiled(body, true), compiled(body, false));
    }
}
