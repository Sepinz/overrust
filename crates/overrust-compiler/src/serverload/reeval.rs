//! O8: the re-evaluation option of a creation action drops the parts
//! whose arguments are constant (`--experimental reevaluation`).
//!
//! ```text
//! Create HUD Text(All Players(All Teams), Custom String("Score"), Null, Null,
//!     Left, 0, Color(White), Color(White), Color(White), Visible To and String, ...)
//! =>  ... Visible To, ...
//! ```
//!
//! The game keeps evaluating the arguments a creation's option names. A
//! part all of whose arguments are constant shows the same either way
//! (check A25), so the option can be the narrowest one of the action's
//! re-evaluation enum that still covers every part that can change, and
//! re-evaluates nothing the original did not (it may add a part only if
//! that part's arguments are constant too). Constant means a literal or a
//! plain constructor of literals (`Custom String` without values,
//! `Vector`, `Color`, numbers, `Null`, ...): never a player list, which
//! changes as players join (`All Players(All Teams)`), nor anything read
//! from a variable or the world. Which parameters each part covers is
//! `overrust_workshop::sim::reeval`, which the simulator compares
//! creations by.

use overrust_catalog::{Tags, catalog};
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};
use overrust_workshop::sim::reeval::{Creation, creation, parts};

/// Values that make a constant of constant arguments.
const CONSTRUCTORS: &[&str] = &[
    "custom_string",
    "string",
    "vector",
    "color",
    "custom_color",
    "true",
    "false",
    "null",
    "number",
    "up",
    "down",
    "left",
    "right",
    "forward",
    "backward",
    "hero",
    "team",
    "button",
    "add",
    "subtract",
    "multiply",
    "divide",
];

/// Rewrites `prog`; returns how many actions changed.
pub fn run(prog: &mut Program) -> usize {
    let mut changed = 0;
    for ri in 0..prog.rules.len() {
        let mut actions = std::mem::take(&mut prog.rules[ri].actions);
        changed += block(prog, &mut actions);
        prog.rules[ri].actions = actions;
    }
    changed
}

fn block(p: &mut Program, stmts: &mut [Stmt]) -> usize {
    let mut n = 0;
    for s in stmts {
        match s {
            Stmt::Action { id, args, .. } => {
                if let Some(c) = creation(*id)
                    && let Some(new) = narrowest(p, c, args)
                {
                    args[c.param] = new;
                    n += 1;
                }
            }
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
    n
}

/// The literal of a narrower option for a creation, if one exists.
fn narrowest(p: &mut Program, c: Creation, args: &[ExprId]) -> Option<ExprId> {
    let &Expr::Literal(en, k) = p.expr(*args.get(c.param)?) else {
        return None;
    };
    let e = catalog().enum_(en);
    let had = parts(e.variants.get(usize::from(k))?.wname)?;
    // Parts whose every argument is constant.
    let mut fixed = 0;
    for &(bit, params) in c.parts {
        if params
            .iter()
            .all(|&i| args.get(i).is_some_and(|&a| constant(p, a)))
        {
            fixed |= bit;
        }
    }
    let need = had & !fixed;
    let best = e
        .variants
        .iter()
        .enumerate()
        .filter_map(|(i, v)| Some((i, parts(v.wname)?)))
        .filter(|&(_, b)| b & need == need && b & !(had | fixed) == 0)
        .min_by_key(|&(i, b)| (b.count_ones(), b & !had != 0, i))?;
    if best.1.count_ones() >= had.count_ones() {
        return None;
    }
    Some(p.add(Expr::Literal(en, best.0 as u16)))
}

/// Whether an expression is the same value whenever and for whomever it
/// is evaluated.
fn constant(p: &Program, e: ExprId) -> bool {
    match p.expr(e) {
        Expr::Num(_) | Expr::Text(_) | Expr::Literal(..) => true,
        Expr::Value(v, args) => {
            let f = catalog().value(*v);
            CONSTRUCTORS.contains(&f.ident)
                && f.tags.has(Tags::CONST)
                && args.iter().all(|&a| constant(p, a))
        }
        _ => false,
    }
}
