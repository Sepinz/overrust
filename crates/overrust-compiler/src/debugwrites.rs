//! Which local each statement of the finished program writes, and which
//! local a variable holds because of it, for the debugger: locals share
//! variables, and a stop may come after a later local took a finished one's
//! ([`crate::debuginfo::DebugInfo::at`]).

use crate::debuginfo::{DebugInfo, DebugValue, NO_BODY};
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

/// The variables of subroutines' parameters and results.
pub(crate) fn handed(l: &Lowered) -> std::collections::HashSet<(bool, u16)> {
    (l.locals.iter().zip(&l.local_slots))
        .filter(|(x, _)| x.conv && !x.removed)
        .filter_map(|(x, slot)| Some((x.scope == VarScope::Global, (*slot)?)))
        .collect()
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

impl DebugInfo {
    /// A binding's value as seen at an origin: a local's variable where
    /// the local is live, [`DebugValue::NotLive`] where the variable may
    /// hold another local's value: by position, and by `writers`, the
    /// origins of the actions that gave a variable the value it has, where
    /// known, each with whether it is known to belong to another call than
    /// the one looked at. A stop may come after code that is later in the
    /// body: at the head of a loop, at the end of a block, in a call inlined
    /// into the statement.
    pub fn at(
        &self,
        origin: usize,
        writers: &dyn Fn(VarScope, u16) -> Vec<(u32, bool)>,
        v: &DebugValue,
    ) -> DebugValue {
        let live = |(scope, slot): (VarScope, u16), start: u32, end: u32, of: u32| {
            let (lo, hi) = self.pos.get(origin).copied().unwrap_or((0, 0));
            (lo == 0 || (start < lo && hi <= end)) && {
                let w = writers(scope, slot);
                let taken = |&w| self.taken(origin, w, (scope, slot), (start, end), of);
                w.is_empty() || !w.iter().all(taken)
            }
        };
        match v {
            DebugValue::Local(scope, slot, start, end, of) => {
                if live((*scope, *slot), *start, *end, *of) {
                    DebugValue::Var(*scope, *slot)
                } else {
                    DebugValue::NotLive
                }
            }
            DebugValue::LocalElement(scope, slot, k, start, end, of) => {
                if live((*scope, *slot), *start, *end, *of) {
                    DebugValue::Element(*scope, *slot, *k)
                } else {
                    DebugValue::NotLive
                }
            }
            DebugValue::Struct(fields) => DebugValue::Struct(
                fields
                    .iter()
                    .map(|(n, t, f)| (n.clone(), t.clone(), self.at(origin, writers, f)))
                    .collect(),
            ),
            v => v.clone(),
        }
    }

    /// Did the statement at origin `writer` give `var` to another local than
    /// the one of the body `of` that is live at `(start, end]`: a later one,
    /// or one of another body (a subroutine's)? `false` when that is not
    /// known. A later one may start in the statement that reads it last. The
    /// same local in another call of the body has taken it too. An earlier
    /// one still has it where the optimizer dropped this one's assignment.
    fn taken(
        &self,
        origin: usize,
        (writer, elsewhere): (u32, bool),
        var: (VarScope, u16),
        (start, end): (u32, u32),
        of: u32,
    ) -> bool {
        let Some(&body) = self.bodies.get(origin) else {
            return false;
        };
        let later = |from| from > start && from + 1 >= end;
        self.writes
            .get(&(writer, var.0 == VarScope::Global, var.1))
            .is_some_and(|w| {
                w.iter().all(|&(owner, from)| {
                    if owner == of || of == NO_BODY {
                        // Positions of two bodies do not compare.
                        let another = of == body && elsewhere;
                        owner == body && (later(from) || another)
                    } else {
                        true
                    }
                })
            })
    }

    /// Is this the variable of a subroutine's parameter (or result)? The
    /// caller writes it for the call.
    pub fn is_handed(&self, scope: VarScope, slot: u16) -> bool {
        self.handed.contains(&(scope == VarScope::Global, slot))
    }
}
