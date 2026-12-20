//! `copy-coalesce`: a local whose one read copies it to a declared
//! variable is written as that variable directly.
//!
//! `line = top(|| ..)` lowers to
//!
//! ```text
//! _tmp0 = Text Count;  _tmp1 = Null;
//! If(_tmp0 < 128); Create HUD Text(..);
//!     If(Text Count == _tmp0 + 1); _tmp1 = Last Text ID; End; End;
//! line_id = _tmp1;
//! ```
//!
//! and becomes the same with `line_id` for `_tmp1` and no copy: one
//! action, its variable and its read fewer, at every run.
//!
//! The local `t`, the declared variable `d` and the copy `d = t` must be
//! such that (each a guard of Session 2's report, as it applies before
//! allocation):
//!
//! * `t` is read once, by the copy, and only ever written by whole `Set`s
//!   (a `Modify` or a write at an index reads it); it is no parameter or
//!   result, nor shown by a re-evaluating action (`plain_local`); `d` is a
//!   declared variable of the same scope, of the event player for a player
//!   one (as a player local is);
//! * the region from `t`'s first write to the copy is in one block, and
//!   the first write is a statement of that block (so every path to the
//!   copy writes `d` as it wrote `t`), and every write of `t` is in it;
//! * the region holds assignments, `If`s and the creating and destroying
//!   of texts, effects and icons only: no wait, no loop, no jump (`Break`,
//!   `Continue`, `Skip`, `Abort`, `Loop`), no call or `Start Rule`, and
//!   nothing that could run another rule at once (a dummy bot, damage, a
//!   kill). So no other code runs inside it and sees `d` early;
//! * the region does not read or name `d`: it sees nothing of the change;
//! * not in a subroutine's rule, and not in a rule whose actions jump by
//!   counting.
//!
//! `d` then holds after the region what the copy gave it, on every path.

use super::{
    Var, each_stmt, ids, idx, is_event_player, local_of, mentions, plain_local, uses, write_of,
};
use crate::debuginfo::Alias;
use crate::lower::Lowered;
use overrust_workshop::VarScope;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{EventHeader, Expr, Program, Stmt};
use overrust_workshop::special::Special;

/// Coalesces every copy that allows it; how many copies went.
pub(super) fn run(l: &mut Lowered) -> u32 {
    let u = uses(l);
    let sp = Special::get();
    let mut done = 0;
    let mut rules = std::mem::take(&mut l.rules);
    for r in rules.iter_mut() {
        if matches!(r.event, EventHeader::Subroutine(_)) || sp.counted_jumps(&r.actions) {
            continue;
        }
        let mut cx = Cx {
            l: &mut *l,
            once: &|i| (u[i].reads == 1 && u[i].refs == u[i].plain).then_some(u[i].refs),
            done: 0,
        };
        cx.block(&mut r.actions);
        done += cx.done;
    }
    l.rules = rules;
    done
}

struct Cx<'a, 'f> {
    l: &'a mut Lowered,
    /// If local `i` is read once and only written by whole `Set`s, how
    /// many `Set`s.
    once: &'f dyn Fn(usize) -> Option<u32>,
    done: u32,
}

impl Cx<'_, '_> {
    fn block(&mut self, stmts: &mut Vec<Stmt>) {
        let mut i = 0;
        while i < stmts.len() {
            if self.try_at(stmts, i) {
                stmts.remove(i);
                self.done += 1;
                continue;
            }
            match &mut stmts[i] {
                Stmt::Action { .. } => {}
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    self.block(then);
                    for (_, body) in elifs.iter_mut() {
                        self.block(body);
                    }
                    if let Some(e) = els {
                        self.block(e);
                    }
                }
                Stmt::While { body, .. } | Stmt::For { body, .. } => self.block(body),
            }
            i += 1;
        }
    }

    /// Rewrites the region before `stmts[i]` if `stmts[i]` is a copy that
    /// allows it; the caller then removes the copy.
    fn try_at(&mut self, stmts: &mut [Stmt], i: usize) -> bool {
        let b = &self.l.b.prog;
        let Some((t, d)) = copy(b, &stmts[i]) else {
            return false;
        };
        let Some(ti) = local_of(t.1) else {
            return false;
        };
        let ok_local =
            self.l.locals.get(ti).is_some_and(plain_local) && self.l.locals[ti].scope == t.0;
        let Some(sets) = (self.once)(ti).filter(|_| ok_local) else {
            return false;
        };
        if local_of(d.1).is_some() || d.1 == u16::MAX || d.0 != t.0 {
            return false;
        }
        // The region: from the first statement that names `t`, a write of
        // it, to the copy.
        let Some(j) = stmts[..i].iter().position(|s| mentions(b, s, t)) else {
            return false;
        };
        let first = write_of(b, &stmts[j]).is_some_and(|w| w.var == t && w.plain);
        let mut inside = 0;
        each_stmt(&stmts[j..i], &mut |s| {
            inside += u32::from(write_of(b, s).is_some_and(|w| w.var == t));
        });
        if !first
            || inside != sets
            || !stmts[j..i]
                .iter()
                .all(|s| quiet(b, s) && !mentions(b, s, d))
        {
            return false;
        }
        let d_ref = self.l.b.add(Expr::VarRef(d.0, idx(d)));
        for s in &mut stmts[j..i] {
            retarget(&self.l.b, s, t, d_ref);
        }
        let x = &mut self.l.locals[ti];
        x.removed = true;
        x.alias = Some(Alias::Var(d.0, d.1));
        true
    }
}

/// `(t, d)` if `s` is `d = t`, a whole `Set` of a variable to a plain read
/// of another (of the event player, for player variables).
fn copy(b: &Program, s: &Stmt) -> Option<(Var, Var)> {
    let w = write_of(b, s).filter(|w| w.plain)?;
    let Stmt::Action { args, .. } = s else {
        return None;
    };
    let t = match (w.var.0, b.expr(args[w.value])) {
        (VarScope::Global, Expr::Global(v)) => (VarScope::Global, v.0),
        (VarScope::Player, Expr::Player(p, v)) if is_event_player(b, *p) => (VarScope::Player, v.0),
        _ => return None,
    };
    (w.var.0 == VarScope::Global || is_event_player(b, args[0])).then_some((t, w.var))
}

/// Whether `s` is an assignment, an `If` of such statements, or creates
/// or destroys a text, an effect or an icon: nothing that waits, loops,
/// jumps, calls or could run another rule.
fn quiet(b: &Program, s: &Stmt) -> bool {
    match s {
        Stmt::Action { id, .. } => ids().assigns.contains(id) || ids().quiet.contains(id),
        Stmt::If {
            then, elifs, els, ..
        } => {
            let all = |body: &[Stmt]| body.iter().all(|s| quiet(b, s));
            all(then) && elifs.iter().all(|(_, body)| all(body)) && els.as_deref().is_none_or(all)
        }
        Stmt::While { .. } | Stmt::For { .. } => false,
    }
}

/// Makes every whole `Set` of `t` in `s` a `Set` of the variable `d_ref`
/// names.
fn retarget(b: &Builder, s: &mut Stmt, t: Var, d_ref: overrust_workshop::ExprId) {
    if let Some(w) = write_of(&b.prog, s)
        && w.var == t
        && w.plain
        && let Stmt::Action { args, .. } = s
    {
        let at = usize::from(t.0 == VarScope::Player);
        args[at] = d_ref;
        return;
    }
    match s {
        Stmt::Action { .. } => {}
        Stmt::If {
            then, elifs, els, ..
        } => {
            let parts = then
                .iter_mut()
                .chain(elifs.iter_mut().flat_map(|(_, body)| body.iter_mut()))
                .chain(els.iter_mut().flatten());
            for s in parts {
                retarget(b, s, t, d_ref);
            }
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => {
            for s in body {
                retarget(b, s, t, d_ref);
            }
        }
    }
}
