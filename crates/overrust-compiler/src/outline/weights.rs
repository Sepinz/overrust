//! Execution counts carried alongside statements while outlining.
//!
//! The simulator's profile counts runs per entry of each rule's flat
//! Workshop action list. Outlining works on the statement tree and moves
//! statements around, so the counts are converted once into a tree that
//! mirrors the statements ([`W`]) and edited in step with them: a call that
//! replaces an occurrence runs as often as the occurrence was entered, and
//! a subroutine's statements run as often as at all their call sites
//! together. No re-simulation is needed after each step.

use overrust_workshop::ir::Stmt;
use overrust_workshop::sim::flat_size;

/// Runs of one statement and of the statements nested in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct W {
    /// How often the statement was entered.
    pub runs: u64,
    /// Weights of the nested blocks, in order: `then`, each `else if`
    /// body, `else`; or the loop body.
    pub kids: Vec<Vec<W>>,
}

/// Weights of a rule's statements from its flat profile counts.
pub fn from_counts(stmts: &[Stmt], counts: &[u64]) -> Vec<W> {
    let mut at = 0;
    let w = block(stmts, counts, &mut at);
    debug_assert!(counts.is_empty() || at == counts.len());
    w
}

fn block(stmts: &[Stmt], counts: &[u64], at: &mut usize) -> Vec<W> {
    stmts.iter().map(|s| stmt(s, counts, at)).collect()
}

fn stmt(s: &Stmt, counts: &[u64], at: &mut usize) -> W {
    let c = |i: usize| counts.get(i).copied().unwrap_or(0);
    let head = *at;
    match s {
        // A disabled action has its place in the profile, never entered.
        Stmt::Action { disabled: true, .. } => {
            *at += 1;
            W::default()
        }
        Stmt::Action { .. } => {
            *at += 1;
            W {
                runs: c(head),
                kids: Vec::new(),
            }
        }
        Stmt::If {
            then, elifs, els, ..
        } => {
            *at += 1;
            let mut kids = vec![block(then, counts, at)];
            for (_, b) in elifs {
                *at += 1;
                kids.push(block(b, counts, at));
            }
            if let Some(b) = els {
                *at += 1;
                kids.push(block(b, counts, at));
            }
            *at += 1;
            W {
                runs: c(head),
                kids,
            }
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => {
            *at += 1;
            let body = block(body, counts, at);
            let end = *at;
            *at += 1;
            // A `While` head also runs after every iteration (its `End`
            // jumps back to it); a `For` head runs once per entry.
            let runs = match s {
                Stmt::While { .. } => c(head).saturating_sub(c(end)),
                _ => c(head),
            };
            W {
                runs,
                kids: vec![body],
            }
        }
    }
}

/// Zero weights for statements with no profile.
pub fn zero(stmts: &[Stmt]) -> Vec<W> {
    let n: usize = stmts.iter().map(flat_size).sum();
    from_counts(stmts, &vec![0; n])
}

/// Adds `w` into `acc` (the same statements, so the same shape).
pub fn add_into(acc: &mut [W], w: &[W]) {
    for (a, b) in acc.iter_mut().zip(w) {
        a.runs += b.runs;
        for (ka, kb) in a.kids.iter_mut().zip(&b.kids) {
            add_into(ka, kb);
        }
    }
}

/// The nested blocks of a statement, in the order of [`W::kids`].
pub fn blocks_of(s: &Stmt) -> Vec<&[Stmt]> {
    match s {
        Stmt::Action { .. } => Vec::new(),
        Stmt::If {
            then, elifs, els, ..
        } => {
            let mut v: Vec<&[Stmt]> = vec![then];
            v.extend(elifs.iter().map(|(_, b)| b.as_slice()));
            v.extend(els.as_deref());
            v
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => vec![body],
    }
}

/// Mutable nested blocks, in the order of [`W::kids`].
pub fn blocks_of_mut(s: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match s {
        Stmt::Action { .. } => Vec::new(),
        Stmt::If {
            then, elifs, els, ..
        } => {
            let mut v: Vec<&mut Vec<Stmt>> = vec![then];
            v.extend(elifs.iter_mut().map(|(_, b)| b));
            v.extend(els.as_mut());
            v
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => vec![body],
    }
}
