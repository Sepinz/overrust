//! Variables of several players at once (`e16-group-set-modify.ow`,
//! 2026-12-23): a read gives the first player's value, and a `Set` whose
//! value reads the variable it writes works that value out again for each
//! player, seeing what was written to the earlier ones. A random value is
//! drawn for each (`e17-raw.ow`, the same day).

use super::eval::Op;
use super::fidelity::{
    GROUP_MODIFY_OPERAND, GROUP_MODIFY_UNREAD, GROUP_SET_RANDOM, GROUP_SET_REREADS,
    GROUP_SET_UNREAD, Rule,
};
use crate::ir::{Expr, ExprId, Program};

/// What the values of a write to a group read that could differ from one
/// player to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reads {
    /// The written variable, through the group as the target writes it.
    group: bool,
    /// The written variable, through anything else.
    other: bool,
    /// `Random Integer`, the one random value read in game.
    integer: bool,
    /// Another random value.
    random: bool,
    /// Any of these, in the index of a write at an index.
    index: bool,
    /// The write is at an index.
    indexed: bool,
    /// The write is `Modify ... Add`.
    add: bool,
}

impl Reads {
    /// Of `values`, written to variable `var` of the players `target`; the
    /// first of them is the index if `indexed`.
    pub(crate) fn of(
        prog: &Program,
        ops: &[Op],
        target: ExprId,
        var: u16,
        values: &[ExprId],
        indexed: bool,
    ) -> Reads {
        let (index, values) = values.split_at(usize::from(indexed).min(values.len()));
        let mut i = Reads::default();
        for &v in index {
            i.walk(prog, ops, target, var, v);
        }
        let mut r = Reads {
            index: i.again(),
            indexed,
            add: values
                .first()
                .is_some_and(|&v| matches!(prog.expr(v), Expr::Literal(_, 0))),
            ..Reads::default()
        };
        for &v in values {
            r.walk(prog, ops, target, var, v);
        }
        r
    }

    fn walk(&mut self, prog: &Program, ops: &[Op], target: ExprId, var: u16, e: ExprId) {
        match prog.expr(e) {
            Expr::Player(who, v) => {
                self.player(prog, target, v.0 == var, *who);
                self.walk(prog, ops, target, var, *who);
            }
            Expr::Value(v, args) => {
                match ops[usize::from(v.0)] {
                    Op::PlayerVar => {
                        if let (Some(&who), Some(Expr::VarRef(_, v))) =
                            (args.first(), args.get(1).map(|&a| prog.expr(a)))
                        {
                            self.player(prog, target, v.0 == var, who);
                        }
                    }
                    Op::RandInt => self.integer = true,
                    Op::RandReal | Op::RandValue | Op::Randomized => {
                        self.random = true;
                    }
                    _ => {}
                }
                for &a in args {
                    self.walk(prog, ops, target, var, a);
                }
            }
            _ => {}
        }
    }

    fn player(&mut self, prog: &Program, target: ExprId, written: bool, who: ExprId) {
        if written {
            let group = same(prog, target, who);
            self.group |= group;
            self.other |= !group;
        }
    }

    /// Whether a `Set` works its values out again for each player, as far as
    /// that shows.
    pub(crate) fn again(self) -> bool {
        self.group || self.other || self.integer || self.random || self.index
    }

    /// The ledger entries a write of these values rests on.
    pub(crate) fn rests_on(self, modify: bool) -> impl Iterator<Item = Rule> {
        // As D10 of `e17-raw.ow` was: `Add`, on the whole variable.
        let read = self.add && !self.indexed;
        let unread = self.other || self.integer || self.random || self.index;
        [
            (modify && self.group && read).then_some(GROUP_MODIFY_OPERAND),
            (modify && (unread || self.group && !read)).then_some(GROUP_MODIFY_UNREAD),
            (!modify && (self.group || self.other)).then_some(GROUP_SET_REREADS),
            (!modify && self.integer && !self.indexed).then_some(GROUP_SET_RANDOM),
            (!modify && (self.random || self.index || self.integer && self.indexed))
                .then_some(GROUP_SET_UNREAD),
        ]
        .into_iter()
        .flatten()
    }
}

/// Whether two expressions are written the same.
fn same(prog: &Program, x: ExprId, y: ExprId) -> bool {
    if x == y {
        return true;
    }
    match (prog.expr(x), prog.expr(y)) {
        (Expr::Value(v, a), Expr::Value(w, b)) => {
            v == w && a.len() == b.len() && a.iter().zip(b).all(|(&a, &b)| same(prog, a, b))
        }
        (Expr::Player(p, v), Expr::Player(q, w)) => v == w && same(prog, *p, *q),
        (x, y) => x == y,
    }
}
