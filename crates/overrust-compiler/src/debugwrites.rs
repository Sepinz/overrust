//! Which local each statement of the finished program writes, for the
//! debugger: locals share variables, and a stop may come after a later
//! local took a finished one's ([`crate::debuginfo::DebugInfo::at`]).

use crate::lower::Lowered;
use overrust_syntax::FxHashMap;
use overrust_workshop::ir::{Src, Stmt};
use overrust_workshop::{Expr, Program, VarScope};

/// By statement origin and variable (`true`: global): the body and the start
/// of each local the statement writes there.
pub(crate) fn writes(l: &Lowered, prog: &Program) -> FxHashMap<(u32, bool, u16), Vec<(u32, u32)>> {
    let mut out: FxHashMap<_, Vec<_>> = FxHashMap::default();
    for &(src, id) in &l.vis.writes {
        let id = id as usize;
        let (Some(k), Some(loc)) = (src.index(), l.locals.get(id)) else {
            continue;
        };
        if let Some(slot) = l.local_slots.get(id).copied().flatten() {
            let of = out
                .entry((k as u32, loc.scope == VarScope::Global, slot))
                .or_default();
            if !of.contains(&(loc.owner, loc.start)) {
                of.push((loc.owner, loc.start));
            }
        }
    }
    let mut at: FxHashMap<u32, (u32, u32)> = FxHashMap::default();
    for (&(src, _, pos), &owner) in l.vis.at.iter().zip(&l.vis.at_owner) {
        if let Some(k) = src.index() {
            at.entry(k as u32).or_insert((owner, pos));
        }
    }
    // Where the locals of each body in each variable start.
    let mut starts: FxHashMap<(u32, bool, u16), Vec<u32>> = FxHashMap::default();
    for (i, x) in l.locals.iter().enumerate().filter(|(_, x)| !x.removed) {
        if let Some(slot) = l.local_slots.get(i).copied().flatten() {
            let of = (x.owner, x.scope == VarScope::Global, slot);
            starts.entry(of).or_default().push(x.start);
        }
    }
    for rule in &prog.rules {
        written(prog, &rule.actions, &mut |src, global, slot| {
            let Some(k) = src.index().map(|k| k as u32) else {
                return;
            };
            // Not known: a pass gave the write another statement's origin
            // (a loop's, for the assignment in its place). It is of the
            // local that started last.
            if !out.contains_key(&(k, global, slot))
                && let Some(&(owner, pos)) = at.get(&k)
                && let Some(of) = starts.get(&(owner, global, slot))
                && let Some(&start) = of.iter().filter(|&&x| x < pos).max()
            {
                out.insert((k, global, slot), vec![(owner, start)]);
            }
        });
    }
    out
}

/// Each variable the statements write, with the statement's origin.
fn written(prog: &Program, stmts: &[Stmt], f: &mut dyn FnMut(Src, bool, u16)) {
    for s in stmts {
        match s {
            Stmt::Action { args, src, .. } => {
                for &x in args {
                    if let Expr::VarRef(scope, v) = prog.expr(x) {
                        f(*src, *scope == VarScope::Global, v.0);
                    }
                }
            }
            Stmt::If {
                then, elifs, els, ..
            } => {
                written(prog, then, f);
                for (_, b) in elifs {
                    written(prog, b, f);
                }
                written(prog, els.as_deref().unwrap_or_default(), f);
            }
            Stmt::While { body, .. } => written(prog, body, f),
            Stmt::For {
                player,
                var,
                body,
                src,
                ..
            } => {
                f(*src, player.is_none(), var.0);
                written(prog, body, f);
            }
        }
    }
}
