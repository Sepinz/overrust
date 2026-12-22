//! `cmp-ord` (`--goal size`): an ordered comparison with 0 writes the 0 as
//! `Null`, one element less: `x < 0` is `x < Null`.
//!
//! What was read (E02a, 2026-12-21, game 2.26.0.1 - 156318.1): a number held
//! in a variable against `Null` with `>`, `>=`, `<` and `<=`, `Null` on
//! either side, compared as against 0 in every row, a number within the
//! tolerance of 0 included. In a rule's condition only `x > Null` was read.
//! So:
//!
//! * the other operand must be **proved** a number ([`crate::numproof`]): a
//!   Bool, a Null, a player, a vector or a text was not read against `Null`;
//! * the condition of a rule is rewritten only where the whole of it is
//!   `x > 0`. Its other forms, and a comparison inside a larger condition,
//!   keep their 0;
//! * a 1 is never written `True` here: `True` orders below every number.
//!
//! It runs last, on what the shorter `Number` slots left: a value given a
//! `True` or `False` there is judged as it is written.

use crate::numproof::{At, Proof, Why, at_once, is_closure};
use overrust_catalog::{Tags, catalog};
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};
use std::collections::BTreeMap;

/// What became of the ordered comparisons with 0.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct Report {
    /// Written with `Null`.
    pub written: u32,
    /// Proved, but in a rule's condition in a form that was not read.
    pub unread_condition: u32,
    /// The other operand is not proved a number.
    pub refused: BTreeMap<Why, u32>,
}

/// Where a comparison sits.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// In an action.
    Action,
    /// The whole of a rule's condition.
    Condition,
    /// Inside a rule's condition.
    InCondition,
}

struct Cx<'a> {
    proof: &'a Proof,
    sp: &'static Special,
    report: Report,
}

/// Rewrites `prog`; says what was written and what was refused.
pub(crate) fn run(prog: &mut Program) -> Report {
    let proof = Proof::new(prog);
    let mut b = Builder::from_program(std::mem::take(prog));
    let mut cx = Cx {
        proof: &proof,
        sp: Special::get(),
        report: Report::default(),
    };
    let mut rules = std::mem::take(&mut b.prog.rules);
    for (k, r) in rules.iter_mut().enumerate() {
        let at = At {
            live: proof.live(k),
            closure: false,
        };
        for c in &mut r.conditions {
            *c = cx.expr(&mut b, *c, at, Place::Condition);
        }
        cx.block(&mut b, &mut r.actions, at);
    }
    b.prog.rules = rules;
    *prog = b.prog;
    cx.report
}

impl Cx<'_> {
    fn block(&mut self, b: &mut Builder, stmts: &mut [Stmt], at: At) {
        for s in stmts {
            match s {
                Stmt::Action { id, args, .. } => {
                    if catalog().action(*id).tags.has(Tags::LITERAL) {
                        continue;
                    }
                    let at = At {
                        live: at.live && at_once(*id),
                        ..at
                    };
                    for a in args.iter_mut() {
                        *a = self.expr(b, *a, at, Place::Action);
                    }
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    *cond = self.expr(b, *cond, at, Place::Action);
                    self.block(b, then, at);
                    for (c, body) in elifs {
                        *c = self.expr(b, *c, at, Place::Action);
                        self.block(b, body, at);
                    }
                    if let Some(body) = els {
                        self.block(b, body, at);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    *cond = self.expr(b, *cond, at, Place::Action);
                    self.block(b, body, at);
                }
                Stmt::For {
                    player,
                    start,
                    stop,
                    step,
                    body,
                    ..
                } => {
                    for e in player.iter_mut().chain([start, stop, step]) {
                        *e = self.expr(b, *e, at, Place::Action);
                    }
                    self.block(b, body, at);
                }
            }
        }
    }

    fn expr(&mut self, b: &mut Builder, e: ExprId, at: At, place: Place) -> ExprId {
        let inner = match place {
            Place::Action => Place::Action,
            Place::Condition | Place::InCondition => Place::InCondition,
        };
        match b.get(e).clone() {
            Expr::Value(v, args) => {
                let f = catalog().value(v);
                // Settings take literals only.
                if f.tags.has(Tags::LITERAL) {
                    return e;
                }
                let mut new = args.to_vec();
                for (i, a) in new.iter_mut().enumerate() {
                    let at = At {
                        closure: at.closure || is_closure(f.ident, i),
                        ..at
                    };
                    *a = self.expr(b, *a, at, inner);
                }
                if let Some(zero) = self.zero_to_shorten(b, v, &args, at, place) {
                    new[zero] = b.null();
                }
                if new[..] == args[..] {
                    e
                } else {
                    b.value(v, &new)
                }
            }
            Expr::Player(p, v) => {
                let np = self.expr(b, p, at, inner);
                if np == p {
                    e
                } else {
                    b.add(Expr::Player(np, v))
                }
            }
            _ => e,
        }
    }

    /// The argument of the comparison `v(args)` that is a 0 to write as
    /// `Null`, if it orders a proved number against one in a form that was
    /// read.
    fn zero_to_shorten(
        &mut self,
        b: &Builder,
        v: overrust_catalog::ValueId,
        args: &[ExprId],
        at: At,
        place: Place,
    ) -> Option<usize> {
        let &[l, op, r] = args else { return None };
        if v != self.sp.compare {
            return None;
        }
        let op = match b.get(op) {
            Expr::Literal(en, k) if *en == self.sp.operator => {
                catalog().enum_(*en).variants[usize::from(*k)].ident
            }
            _ => return None,
        };
        if !["Lt", "Le", "Gt", "Ge"].contains(&op) {
            return None;
        }
        let zero = |e| matches!(b.get(e), Expr::Num(n) if *n == 0.0 && n.is_sign_positive());
        let (side, other) = match (zero(l), zero(r)) {
            (_, true) => (2, l),
            (true, false) => (0, r),
            (false, false) => return None,
        };
        // As the program was when the proof read it: `other` is an operand
        // of the original comparison, not yet rewritten.
        if let Some(why) = self.proof.refused(&b.prog, other, at) {
            *self.report.refused.entry(why).or_default() += 1;
            return None;
        }
        let read = match place {
            Place::Action => true,
            Place::Condition => op == "Gt" && side == 2,
            Place::InCondition => false,
        };
        if !read {
            self.report.unread_condition += 1;
            return None;
        }
        self.report.written += 1;
        Some(side)
    }
}

#[cfg(test)]
#[path = "cmpord_tests.rs"]
mod tests;
