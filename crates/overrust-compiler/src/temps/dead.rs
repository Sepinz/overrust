//! `dead-temp`: a local written and never read.
//!
//! `let _ = top(|| ..)` inlines `std::entity::checked_text`, whose `id`
//! is set to Null and, if the text was made, to `Last Text ID`: two
//! assignments and an `If` around the second, which nothing reads. A local
//! is one variable of one rule (or subroutine) until allocation, so no
//! read anywhere means none on any path, whatever `If`, `Else`, loops,
//! `Break` or a wait lie between: every assignment to it can go.
//!
//! Kept:
//!
//! * a subroutine's parameter or result (its reads are across the call),
//!   and a local some re-evaluating action reads (`plain_local`);
//! * a local that is also named otherwise than as an assignment's target
//!   (a `For` variable, a chase): what that does is not an assignment;
//! * a local one of whose assignments draws a random value. Removing a dead
//!   draw is allowed elsewhere (base `inline-locals` already drops a dead
//!   `let x = random_integer(..)`), but this pass keeps such a local
//!   whole, as a choice: the simulator's `compare` draws from one seeded
//!   sequence, so a removed draw would move every later one there and
//!   hide whether the rest of the output is the same;
//! * the rules whose actions jump by counting (`Skip`, `Skip If`), whose
//!   layout must stay.
//!
//! An `If` whose blocks the removal leaves empty goes too, unless one of
//! its conditions draws a random value. Workshop values change nothing
//! else when evaluated.

use super::{each_stmt, local_of, plain_local, random, uses, write_of};
use crate::lower::Lowered;
use overrust_workshop::ir::{Program, Stmt};
use overrust_workshop::special::Special;

/// Removes the assignments of every local that is never read; how many
/// statements went.
pub(super) fn run(l: &mut Lowered) -> u32 {
    let u = uses(l);
    let mut dead: Vec<bool> = (0..l.locals.len())
        .map(|i| {
            let x = u[i];
            plain_local(&l.locals[i]) && x.reads == 0 && x.refs > 0 && x.refs == x.assigned
        })
        .collect();
    if !dead.contains(&true) {
        return 0;
    }
    let sp = Special::get();
    let b = &l.b.prog;
    // A random draw in any assignment keeps the local's every assignment;
    // so does a rule that must keep its layout.
    for r in &l.rules {
        let fixed = sp.counted_jumps(&r.actions);
        each_stmt(&r.actions, &mut |s| {
            if let Some(w) = write_of(b, s)
                && let Some(i) = local_of(w.var.1)
                && dead.get(i).copied().unwrap_or(false)
                && (fixed || args_random(b, s))
            {
                dead[i] = false;
            }
        });
    }
    let mut gone = 0;
    for r in l.rules.iter_mut() {
        gone += sweep(&l.b.prog, &mut r.actions, &dead);
    }
    for (i, d) in dead.iter().enumerate() {
        if *d {
            l.locals[i].removed = true;
        }
    }
    gone
}

/// Whether an action's arguments draw a random value.
fn args_random(b: &Program, s: &Stmt) -> bool {
    matches!(s, Stmt::Action { args, .. } if args.iter().any(|&a| random(b, a)))
}

/// Whether `s` assigns a local of `dead`.
fn kills(b: &Program, s: &Stmt, dead: &[bool]) -> bool {
    write_of(b, s)
        .and_then(|w| local_of(w.var.1))
        .is_some_and(|i| dead.get(i).copied().unwrap_or(false))
}

/// Removes from `stmts` the assignments of `dead` locals, and the `If`s
/// that leaves empty; how many statements went.
fn sweep(b: &Program, stmts: &mut Vec<Stmt>, dead: &[bool]) -> u32 {
    let mut gone = 0;
    let mut out = Vec::with_capacity(stmts.len());
    for mut s in std::mem::take(stmts) {
        if kills(b, &s, dead) {
            gone += 1;
            continue;
        }
        let inner = match &mut s {
            Stmt::Action { .. } => 0,
            Stmt::If {
                then, elifs, els, ..
            } => {
                let mut n = sweep(b, then, dead);
                for (_, body) in elifs.iter_mut() {
                    n += sweep(b, body, dead);
                }
                if let Some(e) = els {
                    n += sweep(b, e, dead);
                }
                n
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => sweep(b, body, dead),
        };
        gone += inner;
        if inner > 0 && emptied_if(b, &s) {
            gone += 1;
            continue;
        }
        out.push(s);
    }
    *stmts = out;
    gone
}

/// Whether `s` is an `If` with nothing left in any block and no random
/// draw in a condition.
fn emptied_if(b: &Program, s: &Stmt) -> bool {
    let Stmt::If {
        cond,
        then,
        elifs,
        els,
        ..
    } = s
    else {
        return false;
    };
    then.is_empty()
        && elifs
            .iter()
            .all(|(c, body)| body.is_empty() && !random(b, *c))
        && els.as_ref().is_none_or(Vec::is_empty)
        && !random(b, *cond)
}
