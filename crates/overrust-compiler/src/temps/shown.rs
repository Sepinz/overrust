//! Where the debugger finds a local whose assignment `tmp-forward` took.
//!
//! The local keeps its Workshop variable, which nothing sets any more: it
//! holds what another local left there, or 0. If the value went to a
//! temporary of the optimiser (`_hoist1 = Attacker` for the parameter `p`
//! given `attacker()`), that temporary holds it wherever the local is
//! read; else the local shows as inlined.
//!
//! The final program knows a statement by its origin alone, so a doubt
//! (two locals of one variable at the statement, an assignment left) is
//! always answered "inlined", never with a value that may be another's.

use super::{Moved, Var, each_stmt, write_of};
use crate::lower::Lowered;
use overrust_syntax::FxHashMap;
use overrust_workshop::VarScope;
use overrust_workshop::ir::{Program, Src, Stmt};
use overrust_workshop::special::Special;

/// Where a local's value is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shown {
    /// In its own variable.
    Own,
    /// In this temporary, while the local is live.
    In(Var),
    /// Nowhere.
    Lost,
}

/// Positions of a body: which body, first and last.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub owner: u32,
    pub lo: u32,
    pub hi: u32,
}

/// [`Shown`] of every local, once the program is finished.
pub(crate) fn shown(l: &Lowered, prog: &Program, moved: &[Moved]) -> Vec<Shown> {
    let mut out = vec![Shown::Own; l.locals.len()];
    if moved.is_empty() {
        return out;
    }
    let places = places(l);
    let last = last_inside(prog, &places);
    let mut of: FxHashMap<usize, Vec<Moved>> = FxHashMap::default();
    for m in moved {
        let place = m.src.index().and_then(|k| places.get(&k).map(|p| (k, *p)));
        let mut ids = written_at(l, m);
        if ids.is_empty() {
            ids = (0..l.locals.len())
                .filter(|&i| {
                    let x = &l.locals[i];
                    let here = place.is_none_or(|(k, p)| {
                        x.owner == p.owner && x.start <= last[&k] && x.end >= p.lo
                    });
                    is_in(l, i, m.var) && here
                })
                .collect();
        }
        for &i in &ids {
            let list = of.entry(i).or_default();
            if ids.len() > 1 || place.is_none() {
                out[i] = Shown::Lost;
            } else if !list
                .iter()
                .any(|o| o.src.index() == m.src.index() && o.to == m.to)
            {
                list.push(*m);
            }
        }
    }
    let marks = Marks::new(prog, &places);
    for (i, list) in of {
        if out[i] == Shown::Lost {
            continue;
        }
        let x = &l.locals[i];
        let held = match list[..] {
            [
                Moved {
                    var, to: Some(u), ..
                },
            ] => marks.writes(var, x) == 0 && marks.writes(u, x) == 1 && !marks.calls(x),
            _ => false,
        };
        out[i] = match list[0].to {
            Some(u) if held => Shown::In(u),
            _ => Shown::Lost,
        };
    }
    out
}

/// The locals the forwarded assignment wrote, as lowering noted them. Their
/// places do not always tell: the result of `let v = f();` is assigned
/// after the call, so `v` starts after the statement's place.
fn written_at(l: &Lowered, m: &Moved) -> Vec<usize> {
    let Some(at) = m.src.index() else {
        return Vec::new();
    };
    let mut ids: Vec<usize> = (l.vis.writes.iter())
        .filter(|(src, _)| src.index() == Some(at))
        .map(|&(_, id)| id as usize)
        .filter(|&id| is_in(l, id, m.var))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Whether the local `i` has the variable `var`.
fn is_in(l: &Lowered, i: usize, var: Var) -> bool {
    let slot = l.local_slots.get(i).copied().flatten();
    l.locals
        .get(i)
        .is_some_and(|x| !x.removed && slot.map(|s| (x.scope, s)) == Some(var))
}

/// The place of each origin.
pub(super) fn places(l: &Lowered) -> FxHashMap<usize, Place> {
    let mut out: FxHashMap<usize, Place> = FxHashMap::default();
    for (&(src, _, at), &owner) in l.vis.at.iter().zip(&l.vis.at_owner) {
        if let Some(k) = src.index() {
            let p = out.entry(k).or_insert(Place {
                owner,
                lo: at,
                hi: at,
            });
            p.lo = p.lo.min(at);
            p.hi = p.hi.max(at);
        }
    }
    out
}

/// For each origin, the last position of it and of what was inlined there.
fn last_inside(prog: &Program, places: &FxHashMap<usize, Place>) -> FxHashMap<usize, u32> {
    let mut out: FxHashMap<usize, u32> = places.iter().map(|(&k, p)| (k, p.hi)).collect();
    for (&k, p) in places {
        let mut at = prog.origins.get(k).and_then(|o| o.parent.index());
        while let Some(up) = at {
            if let Some(h) = out.get_mut(&up) {
                *h = (*h).max(p.hi);
            }
            at = prog.origins.get(up).and_then(|o| o.parent.index());
        }
    }
    out
}

/// The assignments and calls of the finished program, by place; `None` for
/// one whose origin says nothing, which may be anywhere.
struct Marks {
    writes: FxHashMap<Var, Vec<Option<Place>>>,
    calls: Vec<Option<Place>>,
}

impl Marks {
    fn new(prog: &Program, places: &FxHashMap<usize, Place>) -> Self {
        let sp = Special::get();
        let place = |s: Src| s.index().and_then(|k| places.get(&k).copied());
        let mut m = Marks {
            writes: FxHashMap::default(),
            calls: Vec::new(),
        };
        for r in &prog.rules {
            each_stmt(&r.actions, &mut |s| {
                let at = place(s.src());
                let var = match s {
                    Stmt::For { player, var, .. } => Some((
                        if player.is_some() {
                            VarScope::Player
                        } else {
                            VarScope::Global
                        },
                        var.0,
                    )),
                    _ => write_of(prog, s).map(|w| w.var),
                };
                if let Some(v) = var {
                    m.writes.entry(v).or_default().push(at);
                }
                if matches!(s, Stmt::Action { id, .. }
                    if *id == sp.call_subroutine || *id == sp.start_rule)
                {
                    m.calls.push(at);
                }
            });
        }
        m
    }

    /// How many assignments of `v` may run while `x` is live.
    fn writes(&self, v: Var, x: &crate::lower::Local) -> usize {
        self.writes
            .get(&v)
            .map_or(0, |list| list.iter().filter(|p| during(**p, x)).count())
    }

    /// Whether a call may run while `x` is live.
    fn calls(&self, x: &crate::lower::Local) -> bool {
        self.calls.iter().any(|p| during(*p, x))
    }
}

fn during(p: Option<Place>, x: &crate::lower::Local) -> bool {
    p.is_none_or(|p| p.owner == x.owner && p.lo <= x.end && p.hi >= x.start)
}
