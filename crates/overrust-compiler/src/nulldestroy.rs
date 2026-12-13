//! Text destroys of a literal `Null`, which the game refuses to import.
//!
//! `Destroy HUD Text(Null)` and its three kin fail the whole paste
//! ("incompatible type after 'Text('", in game 2026-12-13, game
//! 2.26.0.0), while `Destroy Effect(Null)` imports. Held in a variable the
//! same null imports, and the destroy does nothing (facts paste P3). So
//! such an action is dropped: a program can write it, and a known-empty
//! handle folds to it.
//!
//! In a rule with a counted jump (`Skip`) the number of actions matters:
//! there it becomes `Abort If(False)`, which does nothing either.

use overrust_catalog::{ActionId, catalog};
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};

/// The destroys that refuse a literal `Null`.
const TEXT_DESTROYS: [&str; 4] = [
    "destroy_hud_text",
    "destroy_in_world_text",
    "destroy_progress_bar_hud_text",
    "destroy_progress_bar_in_world_text",
];

/// Removes them from `prog`, after every pass that could write one.
pub fn run(prog: &mut Program) {
    let cat = catalog();
    let sp = Special::get();
    let destroys = TEXT_DESTROYS.map(|n| cat.must_action(n));
    let null = |p: &Program, e: ExprId| matches!(p.expr(e), Expr::Value(v, _) if *v == sp.null);
    let refused = |p: &Program, s: &Stmt| {
        matches!(s, Stmt::Action { id, args, .. }
        if destroys.contains(id) && args.first().is_some_and(|&e| null(p, e)))
    };
    let mut rules = std::mem::take(&mut prog.rules);
    for r in &mut rules {
        if !any(&r.actions, &|s| refused(prog, s)) {
            continue;
        }
        if sp.counted_jumps(&r.actions) {
            let mut b = Builder::from_program(std::mem::take(prog));
            let never = b.bool(false);
            *prog = b.prog;
            replace(
                &mut r.actions,
                &|s| refused(prog, s),
                cat.must_action("abort_if"),
                never,
            );
        } else {
            remove(&mut r.actions, &|s| refused(prog, s));
        }
    }
    prog.rules = rules;
}

/// The blocks inside `s`.
fn blocks(s: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match s {
        Stmt::Action { .. } => Vec::new(),
        Stmt::If {
            then, elifs, els, ..
        } => std::iter::once(then)
            .chain(elifs.iter_mut().map(|(_, b)| b))
            .chain(els.iter_mut())
            .collect(),
        Stmt::While { body, .. } | Stmt::For { body, .. } => vec![body],
    }
}

fn any(stmts: &[Stmt], f: &dyn Fn(&Stmt) -> bool) -> bool {
    stmts.iter().any(|s| {
        f(s) || match s {
            Stmt::Action { .. } => false,
            Stmt::If {
                then, elifs, els, ..
            } => {
                any(then, f)
                    || elifs.iter().any(|(_, b)| any(b, f))
                    || els.as_ref().is_some_and(|b| any(b, f))
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => any(body, f),
        }
    })
}

fn remove(stmts: &mut Vec<Stmt>, f: &dyn Fn(&Stmt) -> bool) {
    stmts.retain(|s| !f(s));
    for b in stmts.iter_mut().flat_map(blocks) {
        remove(b, f);
    }
}

fn replace(stmts: &mut [Stmt], f: &dyn Fn(&Stmt) -> bool, with: ActionId, arg: ExprId) {
    for s in stmts {
        let hit = f(s);
        if let Stmt::Action { id, args, .. } = s
            && hit
        {
            (*id, *args) = (with, [arg].into());
        }
        for b in blocks(s) {
            replace(b, f, with, arg);
        }
    }
}
