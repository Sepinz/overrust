//! Temporaries the lowering leaves that cost elements and do nothing
//! (Phase III, M3; Session 2's `phase3-opt-next` report, items 3, 4 and 7,
//! implemented from its descriptions):
//!
//! * `dead-temp` ([`dead`]): a local that is written and never read, such
//!   as the id `std::entity::checked_text` keeps for a `let _ = top(..)`.
//!   Its assignments go, and an `If` they leave empty goes with them;
//! * `copy-coalesce` ([`coalesce`]): a local whose only read copies it to
//!   a declared variable (`line = top(..)` sets a temporary in each branch
//!   of the guarded creation, then `line_id = _tmp1`). The declared
//!   variable is written where the local was, and the copy goes;
//! * `tmp-forward` ([`forward`]): after the optimiser, a temporary set and
//!   read once by the next statement (`_tmp0 = Attacker; _hoist3 =
//!   _tmp0;`, which hoisting makes): the value is written where it is
//!   read, when the temporary is dead after that read.
//!
//! The first two work on the lowered program, before allocation, where
//! each local is a variable of its own whose every read and write is in
//! its rule: "never read" and "read once" are exact there, whatever the
//! branches, loops and jumps around them. The third works after the
//! optimiser on the variables only locals that no wait crosses use (the
//! pooled `_tmp` slots, [`pooled`]), and proves the temporary dead by a
//! scan forward (see [`forward`] for its guards on `Else`, `Break` and the
//! rest).
//!
//! Each removes actions and adds none, so none adds work and there is
//! nothing for a goal to trade: they run at every goal. (Until 2026-12-23
//! they were `--goal size`'s alone.) `--no-opt=dead-temp`,
//! `--no-opt=copy-coalesce` and `--no-opt=tmp-forward` turn one off.

mod coalesce;
mod dead;
mod forward;
mod held;
mod shown;
#[cfg(test)]
mod tests;

use crate::Options;
use crate::lower::{Local, Lowered, VIRTUAL_BASE};
use overrust_catalog::{ActionId, ValueId, catalog};
use overrust_workshop::graph::{Look, Memo, any};
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};
use overrust_workshop::special::Special;
use overrust_workshop::{VarIdx, VarScope};
use std::sync::OnceLock;

pub(crate) use forward::{Moved, Pooled};
pub(crate) use held::{Held, Start};
pub(crate) use shown::{Shown, shown};

type FxHashSet<T> = std::collections::HashSet<T, overrust_syntax::intern::FxBuild>;

/// A variable: its scope and index.
pub(crate) type Var = (VarScope, u16);

/// `inline-locals`, then the passes on the lowered program, each when it
/// runs: `inline-locals` drops the stores nothing reads (`let _ = x`),
/// which leaves `x` unread. If they removed anything, `inline-locals` runs
/// again: a local whose other reads went may now be read once.
pub(crate) fn locals(l: &mut Lowered, opts: &Options) {
    if !opts.optimize {
        return;
    }
    let inline = opts.passes.inline_locals();
    if inline {
        crate::substitute::substitute_single_use(l);
    }
    let mut changed = 0;
    if opts.passes.is_on("dead-temp") {
        changed += dead::run(l);
    }
    if opts.passes.is_on("copy-coalesce") {
        changed += coalesce::run(l);
    }
    if inline && changed > 0 {
        crate::substitute::substitute_single_use(l);
    }
}

/// The variables of `l`, once allocated, that only pooled locals use;
/// none when `tmp-forward` will not run, which then costs nothing.
pub(crate) fn pooled(l: &Lowered, opts: &Options) -> Pooled {
    if forwards(opts) {
        forward::pooled(l)
    } else {
        Pooled::default()
    }
}

fn forwards(opts: &Options) -> bool {
    opts.optimize && opts.passes.is_on("tmp-forward")
}

/// `tmp-forward` on the optimised program, when it runs.
pub(crate) fn forward_in(prog: &mut Program, opts: &Options, pooled: &Pooled) {
    if forwards(opts) {
        forward::run(prog, pooled);
    }
}

/// Actions and values the passes recognise.
struct Ids {
    /// The eight assignments: `Set`/`Modify`, global/player, whole/at
    /// index. A global one names its variable first, a player one second.
    assigns: [ActionId; 8],
    /// What a region the copy moves over may hold besides assignments:
    /// creating and destroying texts, effects and icons, which run no
    /// other rule (the actions `checked_text`'s E0530 allows, and their
    /// kin).
    quiet: Vec<ActionId>,
    random: [ValueId; 4],
    /// It checks its condition again until it is true.
    wait_until: ActionId,
}

fn ids() -> &'static Ids {
    static I: OnceLock<Ids> = OnceLock::new();
    I.get_or_init(|| {
        let c = catalog();
        let sp = Special::get();
        Ids {
            assigns: [
                sp.set_global_var,
                sp.set_player_var,
                sp.set_global_var_at_index,
                sp.set_player_var_at_index,
                sp.modify_global_var,
                sp.modify_player_var,
                sp.modify_global_var_at_index,
                sp.modify_player_var_at_index,
            ],
            quiet: [
                "create_hud_text",
                "create_in_world_text",
                "create_progress_bar_hud_text",
                "create_progress_bar_in_world_text",
                "create_effect",
                "create_beam_effect",
                "create_icon",
                "destroy_hud_text",
                "destroy_in_world_text",
                "destroy_progress_bar_hud_text",
                "destroy_progress_bar_in_world_text",
                "destroy_effect",
                "destroy_icon",
            ]
            .iter()
            .filter_map(|n| c.action_by_ident(n))
            .collect(),
            random: [
                "random_integer",
                "random_real",
                "random_value_in_array",
                "randomized_array",
            ]
            .map(|n| c.must_value(n)),
            wait_until: c.must_action("wait_until"),
        }
    })
}

/// What an assignment statement writes.
struct Write {
    var: Var,
    /// A whole `Set` (not `Modify`, not at an index): it reads nothing of
    /// the variable.
    plain: bool,
    /// The position of the value written among the arguments.
    value: usize,
}

/// The variable an enabled assignment writes.
fn write_of(b: &Program, s: &Stmt) -> Option<Write> {
    let Stmt::Action {
        id,
        args,
        disabled: false,
        ..
    } = s
    else {
        return None;
    };
    let k = ids().assigns.iter().position(|a| a == id)?;
    let at = k % 2;
    let Expr::VarRef(scope, v) = b.expr(*args.get(at)?) else {
        return None;
    };
    Some(Write {
        var: (*scope, v.0),
        plain: k < 2,
        value: args.len() - 1,
    })
}

/// Calls `f` with every variable `e` reads (`Global`, `Player`) or names
/// (`VarRef`, `false`), and the `Player` expressions inside. One it uses
/// more than once is given twice at least, not each time.
fn vars_in(b: &Program, e: ExprId, f: &mut impl FnMut(Var, bool)) {
    vars_within(b, e, f, &mut Memo::default());
}

fn vars_within(b: &Program, e: ExprId, f: &mut impl FnMut(Var, bool), been: &mut Memo<ExprId, u8>) {
    if !been.enter_twice(e) {
        return;
    }
    match b.expr(e) {
        Expr::Global(v) => f((VarScope::Global, v.0), true),
        Expr::Player(p, v) => {
            f((VarScope::Player, v.0), true);
            vars_within(b, *p, f, been);
        }
        Expr::VarRef(s, v) => f((*s, v.0), false),
        Expr::Value(_, args) => args.iter().for_each(|&a| vars_within(b, a, f, been)),
        _ => {}
    }
}

/// Every expression a statement evaluates or names, its blocks included,
/// with the `For` variable as a name.
fn stmt_vars(b: &Program, s: &Stmt, f: &mut impl FnMut(Var, bool)) {
    match s {
        Stmt::Action { args, .. } => args.iter().for_each(|&a| vars_in(b, a, f)),
        Stmt::If {
            cond,
            then,
            elifs,
            els,
            ..
        } => {
            vars_in(b, *cond, f);
            then.iter().for_each(|s| stmt_vars(b, s, f));
            for (c, body) in elifs {
                vars_in(b, *c, f);
                body.iter().for_each(|s| stmt_vars(b, s, f));
            }
            els.iter().flatten().for_each(|s| stmt_vars(b, s, f));
        }
        Stmt::While { cond, body, .. } => {
            vars_in(b, *cond, f);
            body.iter().for_each(|s| stmt_vars(b, s, f));
        }
        Stmt::For {
            player,
            var,
            start,
            stop,
            step,
            body,
            ..
        } => {
            let scope = if player.is_some() {
                VarScope::Player
            } else {
                VarScope::Global
            };
            f((scope, var.0), false);
            for &e in player.iter().chain([start, stop, step]) {
                vars_in(b, e, f);
            }
            body.iter().for_each(|s| stmt_vars(b, s, f));
        }
    }
}

/// Whether `s` (its blocks included) reads or names `v`.
fn mentions(b: &Program, s: &Stmt, v: Var) -> bool {
    let mut hit = false;
    stmt_vars(b, s, &mut |x, _| hit |= x == v);
    hit
}

/// Whether evaluating `e` draws a random value.
fn random(b: &Program, e: ExprId) -> bool {
    any(b, e, |_, node| {
        Look::found(matches!(node, Expr::Value(v, _) if ids().random.contains(v)))
    })
}

/// Whether `e` is `Event Player`.
fn is_event_player(b: &Program, e: ExprId) -> bool {
    matches!(b.expr(e), Expr::Value(v, args) if *v == Special::get().event_player && args.is_empty())
}

/// The local a virtual variable index stands for.
fn local_of(idx: u16) -> Option<usize> {
    (idx >= VIRTUAL_BASE && idx != u16::MAX).then(|| usize::from(idx - VIRTUAL_BASE))
}

/// How a local is used, over all rules.
#[derive(Default, Clone, Copy)]
struct Uses {
    reads: u32,
    /// Names of it (`VarRef`): assignment targets, `For` variables, chases.
    refs: u32,
    /// Of `refs`, the targets of an assignment.
    assigned: u32,
    /// Of `assigned`, whole `Set`s.
    plain: u32,
}

/// [`Uses`] of every local of `l`.
fn uses(l: &Lowered) -> Vec<Uses> {
    let mut u = vec![Uses::default(); l.locals.len()];
    let b = &l.b.prog;
    for r in &l.rules {
        let mut count = |(_, idx): Var, read: bool| {
            if let Some(x) = local_of(idx).and_then(|i| u.get_mut(i)) {
                if read {
                    x.reads += 1;
                } else {
                    x.refs += 1;
                }
            }
        };
        r.conditions.iter().for_each(|&c| vars_in(b, c, &mut count));
        r.actions.iter().for_each(|s| stmt_vars(b, s, &mut count));
        each_stmt(&r.actions, &mut |s| {
            if let Some(w) = write_of(b, s)
                && let Some(x) = local_of(w.var.1).and_then(|i| u.get_mut(i))
            {
                x.assigned += 1;
                x.plain += u32::from(w.plain);
            }
        });
    }
    u
}

/// Calls `f` with every statement of `stmts`, those in blocks too.
fn each_stmt<'a>(stmts: &'a [Stmt], f: &mut impl FnMut(&'a Stmt)) {
    for s in stmts {
        f(s);
        for body in blocks(s) {
            each_stmt(body, f);
        }
    }
}

/// The blocks of a statement, in order.
fn blocks(s: &Stmt) -> Vec<&[Stmt]> {
    match s {
        Stmt::Action { .. } => Vec::new(),
        Stmt::If {
            then, elifs, els, ..
        } => std::iter::once(then.as_slice())
            .chain(elifs.iter().map(|(_, b)| b.as_slice()))
            .chain(els.iter().map(Vec::as_slice))
            .collect(),
        Stmt::While { body, .. } | Stmt::For { body, .. } => vec![body.as_slice()],
    }
}

/// Whether a local may be rewritten at all: not a subroutine's parameter
/// or result (read across a call), not read by an action that keeps
/// re-evaluating (its slot is its own), not already gone.
fn plain_local(x: &Local) -> bool {
    !x.conv && !x.pinned && !x.reeval && !x.removed
}

/// `VarIdx` of a variable.
fn idx(v: Var) -> VarIdx {
    VarIdx(v.1)
}
