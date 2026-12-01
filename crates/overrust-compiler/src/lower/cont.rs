//! Removes `Continue` actions from loop bodies.
//!
//! In game, `Continue` directly in a loop body restarts the loop correctly
//! (check E4a), but `Continue` inside an `If` does not: the loop in check
//! E4b never ended, even with a pass counter at the top of the body, and
//! the server shut down for excessive load (2026-11-28). So OverRust never
//! emits `Continue`. Instead the statements that follow an `if` containing
//! `continue` move into the branches that can fall through:
//!
//! ```text
//! if c { continue; }  rest     ->     if c {} else { rest }   (-> if !c { rest })
//! ```
//!
//! When several branches fall through, each gets its own copy of `rest`.

use overrust_catalog::ActionId;
use overrust_workshop::ir::Stmt;

/// Rewrites a loop body so it contains no `Continue` for that loop. Inner
/// loops have already been rewritten when they were lowered.
pub fn eliminate(body: Vec<Stmt>, cont: ActionId) -> Vec<Stmt> {
    seq(body, cont).0
}

/// Rewrites a statement list. Returns the statements and whether control
/// can reach its end (false when every path continues).
fn seq(stmts: Vec<Stmt>, cont: ActionId) -> (Vec<Stmt>, bool) {
    let mut out = Vec::with_capacity(stmts.len());
    let mut it = stmts.into_iter();
    while let Some(s) = it.next() {
        if is_continue(&s, cont) {
            // The rest of this list is unreachable.
            return (out, false);
        }
        if matches!(s, Stmt::If { .. }) && contains(&s, cont) {
            let (s, falls) = split_if(s, it.collect(), cont);
            out.push(s);
            return (out, falls);
        }
        out.push(s);
    }
    (out, true)
}

/// Rewrites an `If` containing `continue`, followed by `rest`.
fn split_if(s: Stmt, rest: Vec<Stmt>, cont: ActionId) -> (Stmt, bool) {
    let Stmt::If {
        cond,
        then,
        elifs,
        els,
        src,
    } = s
    else {
        unreachable!("split_if is only called on If")
    };
    let conds: Vec<_> = elifs.iter().map(|(c, _)| *c).collect();
    let bodies = std::iter::once(then)
        .chain(elifs.into_iter().map(|(_, b)| b))
        // A missing else falls through.
        .chain(std::iter::once(els.unwrap_or_default()));
    let mut falls = false;
    // `if c { a } else { b } rest` is `if c { a rest } else { b rest }`.
    // `rest` joins each branch before that branch is rewritten, so an `if`
    // nested in `a` that continues on one path gets `rest` only on the
    // paths that fall through. Appending `rest` after the rewritten branch
    // would run it after the nested `continue` too.
    let mut branches: Vec<Vec<Stmt>> = bodies
        .map(|mut b| {
            b.extend(rest.iter().cloned());
            let (b, f) = seq(b, cont);
            falls |= f;
            b
        })
        .collect();
    let els = branches.pop().filter(|e| !e.is_empty());
    let mut branches = branches.into_iter();
    let then = branches.next().unwrap_or_default();
    let stmt = Stmt::If {
        cond,
        then,
        elifs: conds.into_iter().zip(branches).collect(),
        els,
        // The `if` it came from: the debugger and source maps place the
        // rewritten test (and its `End`) on that line.
        src,
    };
    (stmt, falls)
}

/// True if the loop body `stmts` has a `Continue` of its own.
pub fn continues(stmts: &[Stmt], cont: ActionId) -> bool {
    stmts.iter().any(|s| contains(s, cont))
}

/// True if any statement in `stmts`, at any depth, is one of `ids`.
pub fn has_action(stmts: &[Stmt], ids: &[ActionId]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Action { id, .. } => ids.contains(id),
        Stmt::If {
            then, elifs, els, ..
        } => {
            has_action(then, ids)
                || elifs.iter().any(|(_, b)| has_action(b, ids))
                || els.as_deref().is_some_and(|b| has_action(b, ids))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => has_action(body, ids),
    })
}

fn is_continue(s: &Stmt, cont: ActionId) -> bool {
    matches!(s, Stmt::Action { id, disabled: false, .. } if *id == cont)
}

/// True if `s` contains a `Continue` for the enclosing loop (inner loops
/// are not searched: their `Continue`s are theirs).
fn contains(s: &Stmt, cont: ActionId) -> bool {
    match s {
        Stmt::Action { .. } => is_continue(s, cont),
        Stmt::If {
            then, elifs, els, ..
        } => {
            let any = |b: &[Stmt]| b.iter().any(|s| contains(s, cont));
            any(then) || elifs.iter().any(|(_, b)| any(b)) || els.as_deref().is_some_and(any)
        }
        Stmt::While { .. } | Stmt::For { .. } => false,
    }
}
