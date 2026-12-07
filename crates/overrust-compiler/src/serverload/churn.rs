//! O7: an action that sets a state the game keeps, issued again at once
//! with the same arguments, is issued once (a default pass since Phase
//! II, `--no-opt=no-churn` turns it off).
//!
//! ```text
//! Start Scaling Player(Event Player, 1.5, True);     Start Scaling Player(Event Player, 1.5, True);
//! Set Player Variable(Event Player, n, 1);       =>  Set Player Variable(Event Player, n, 1);
//! Start Scaling Player(Event Player, 1.5, True);
//! ```
//!
//! The actions are `Start Scaling Player`, `Start Scaling Barriers`,
//! `Start Facing`, `Start Forcing Throttle`, `Start Forcing Player
//! Outlines`, `Start Forcing Player Position`, `Start Forcing Dummy Bot
//! Name` and `Start Forcing Spawn Room`
//! (`overrust_workshop::sim::churn::ACTIONS`), each checked in game twice
//! then stopped once against once then stopped once (verify/promo-o7.ovr,
//! promo-o9-escort.ow). `Start Accelerating` stacks when issued twice in a
//! tick and `Set Status` did not reproduce, so neither is rewritten.
//!
//! The second is dropped only when it is the same action with the same
//! argument expressions, in the same action list, with nothing between
//! the two but assignments to variables its arguments do not read: the
//! two run in the same tick, nothing else acts on the game in between,
//! and the arguments take the same values. Its arguments must read
//! nothing an action can change but variables: literals, `Event Player`,
//! variables and pure values of them, no random value. The second then
//! sets the state the first just set. That it changes nothing visible is
//! check A24 and the promotion audit, which the simulator models in this
//! form (`sim/churn.rs`).
//!
//! Not done: the destroy-then-create of a HUD, effect or text as one
//! creation with re-evaluated arguments. A re-evaluated entity updates
//! every tick where the original changed only when recreated, and the new
//! entity ids (`Last Text ID`, `Last Created Entity`) and counts differ;
//! the simulator does not show entities over time, so it could not judge
//! the rewrite.

use crate::hoist::is_random;
use overrust_catalog::{Tags, catalog};
use overrust_workshop::Special;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt, VarIdx, VarScope};
use overrust_workshop::sim::churn::idempotent;

/// Rewrites `prog`; returns how many actions were dropped.
pub fn run(prog: &mut Program) -> usize {
    let sp = Special::get();
    let mut n = 0;
    for ri in 0..prog.rules.len() {
        // Removing an action would move where a counted jump lands.
        if sp.counted_jumps(&prog.rules[ri].actions) {
            continue;
        }
        let mut actions = std::mem::take(&mut prog.rules[ri].actions);
        n += block(prog, &mut actions);
        prog.rules[ri].actions = actions;
    }
    n
}

fn block(p: &Program, stmts: &mut Vec<Stmt>) -> usize {
    let mut n = 0;
    for s in stmts.iter_mut() {
        match s {
            Stmt::Action { .. } => {}
            Stmt::If {
                then, elifs, els, ..
            } => {
                n += block(p, then);
                for (_, b) in elifs {
                    n += block(p, b);
                }
                if let Some(b) = els {
                    n += block(p, b);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => n += block(p, body),
        }
    }
    let mut i = 0;
    while i < stmts.len() {
        if let Some(j) = repeat_of(p, stmts, i) {
            stmts.remove(j);
            n += 1;
        } else {
            i += 1;
        }
    }
    n
}

/// The index of an action that repeats `stmts[i]` with only harmless
/// assignments between, if there is one.
fn repeat_of(p: &Program, stmts: &[Stmt], i: usize) -> Option<usize> {
    let Stmt::Action {
        id,
        args,
        disabled: false,
        ..
    } = &stmts[i]
    else {
        return None;
    };
    if !idempotent(*id) {
        return None;
    }
    let mut reads = Vec::new();
    for &a in args.iter() {
        if !stable(p, a, &mut reads) {
            return None;
        }
    }
    for (j, s) in stmts.iter().enumerate().skip(i + 1) {
        let Stmt::Action {
            id: id2,
            args: args2,
            disabled,
            ..
        } = s
        else {
            return None;
        };
        if *disabled {
            continue;
        }
        if id2 == id
            && args2.len() == args.len()
            && args.iter().zip(args2.iter()).all(|(&a, &b)| same(p, a, b))
        {
            return Some(j);
        }
        let written = assigned(p, s)?;
        if reads.contains(&written) {
            return None;
        }
    }
    None
}

/// The variable a plain assignment writes (scope and index); `None` for
/// anything that is not one.
fn assigned(p: &Program, s: &Stmt) -> Option<(VarScope, VarIdx)> {
    let sp = Special::get();
    let Stmt::Action { id, args, .. } = s else {
        return None;
    };
    let at = if [
        sp.set_global_var,
        sp.set_global_var_at_index,
        sp.modify_global_var,
        sp.modify_global_var_at_index,
    ]
    .contains(id)
    {
        0
    } else if [
        sp.set_player_var,
        sp.set_player_var_at_index,
        sp.modify_player_var,
        sp.modify_player_var_at_index,
    ]
    .contains(id)
    {
        1
    } else {
        return None;
    };
    // Its own arguments must not act on the game either.
    if args.iter().any(|&a| is_random(p, a)) {
        return None;
    }
    match p.expr(*args.get(at)?) {
        Expr::VarRef(scope, v) => Some((*scope, *v)),
        _ => None,
    }
}

/// Whether an argument takes the same value again after any action that
/// writes no variable it reads; collects the variables it reads.
fn stable(p: &Program, e: ExprId, reads: &mut Vec<(VarScope, VarIdx)>) -> bool {
    let sp = Special::get();
    match p.expr(e) {
        Expr::Num(_) | Expr::Text(_) | Expr::Literal(..) => true,
        Expr::Global(v) => {
            reads.push((VarScope::Global, *v));
            true
        }
        Expr::Player(pl, v) => {
            reads.push((VarScope::Player, *v));
            stable(p, *pl, reads)
        }
        Expr::Value(v, args) => {
            let tags = catalog().value(*v).tags;
            let pure = (tags.has(Tags::CONST) && !tags.has(Tags::CTX)) || *v == sp.event_player;
            pure && !is_random(p, e) && args.iter().all(|&a| stable(p, a, reads))
        }
        Expr::VarRef(..) | Expr::SubRef(_) => false,
    }
}

/// Structural equality of two expressions.
fn same(p: &Program, a: ExprId, b: ExprId) -> bool {
    if a == b {
        return true;
    }
    match (p.expr(a), p.expr(b)) {
        (Expr::Value(v, x), Expr::Value(w, y)) => {
            v == w && x.len() == y.len() && x.iter().zip(y.iter()).all(|(&i, &j)| same(p, i, j))
        }
        (Expr::Player(x, v), Expr::Player(y, w)) => v == w && same(p, *x, *y),
        (Expr::Num(x), Expr::Num(y)) => x.to_bits() == y.to_bits(),
        (x, y) => x == y,
    }
}
