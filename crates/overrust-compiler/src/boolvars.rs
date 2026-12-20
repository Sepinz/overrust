//! Which variables hold only Bools, for the rewrites that need a Bool
//! operand (`demorgan`, `serverload::predicates`). A declared type is no
//! proof (an `Any` may be stored under any type, rc.5 round 5), so it is
//! read from the writes: a variable holds only Bools when every action
//! that writes it sets it whole to a value that is a Bool by what it is
//! (a comparison, `Not`, `True`, an `And` of such, ...). Before its first
//! write it holds 0, which every reading here takes as False does
//! (`0 == False` and its truth, check A11).
//!
//! Any other write leaves the variable out: an element set, a `Modify`, a
//! chase, a `For` loop over it, or a copy of another variable.

use overrust_catalog::BaseTy;
use overrust_syntax::intern::FxBuild;
use overrust_workshop::Special;
use overrust_workshop::ir::{Expr, ExprId, Program, Rule, Stmt, VarScope};

pub(crate) type BoolVars = std::collections::HashSet<(VarScope, u16), FxBuild>;

/// The variables of `rules` that hold only Bools.
pub(crate) fn bool_vars(p: &Program, rules: &[Rule]) -> BoolVars {
    let mut set = BoolVars::default();
    let mut out = BoolVars::default();
    for r in rules {
        writes(p, &r.actions, &mut set, &mut out);
    }
    set.retain(|v| !out.contains(v));
    set
}

fn writes(p: &Program, stmts: &[Stmt], set: &mut BoolVars, out: &mut BoolVars) {
    let sp = Special::get();
    for s in stmts {
        match s {
            Stmt::Action { id, args, .. } => {
                let whole = match (*id == sp.set_global_var, *id == sp.set_player_var) {
                    (true, _) => args.get(1).copied(),
                    (_, true) => args.get(2).copied(),
                    _ => None,
                };
                let ok = whole.is_some_and(|w| is_bool(p, w, &BoolVars::default()));
                for &a in args.iter() {
                    if let Expr::VarRef(sc, v) = p.expr(a) {
                        if ok {
                            set.insert((*sc, v.0));
                        } else {
                            out.insert((*sc, v.0));
                        }
                    }
                }
            }
            Stmt::For {
                player, var, body, ..
            } => {
                let sc = if player.is_some() {
                    VarScope::Player
                } else {
                    VarScope::Global
                };
                out.insert((sc, var.0));
                writes(p, body, set, out);
            }
            Stmt::While { body, .. } => writes(p, body, set, out),
            Stmt::If {
                then, elifs, els, ..
            } => {
                writes(p, then, set, out);
                for (_, x) in elifs {
                    writes(p, x, set, out);
                }
                writes(p, els.as_deref().unwrap_or(&[]), set, out);
            }
        }
    }
}

/// Whether `e` is a Bool: an `And` or `Or` of Bools, an `If-Then-Else`
/// between Bools, a value whose result is one, a node the type checker
/// proved one (`Program::bools`), or a read of a variable of `vars`.
pub(crate) fn is_bool(p: &Program, e: ExprId, vars: &BoolVars) -> bool {
    let sp = Special::get();
    match p.expr(e) {
        Expr::Value(v, a) if (*v == sp.and || *v == sp.or) && a.len() == 2 => {
            is_bool(p, a[0], vars) && is_bool(p, a[1], vars)
        }
        Expr::Value(v, a) if *v == sp.if_then_else && a.len() == 3 => {
            is_bool(p, a[1], vars) && is_bool(p, a[2], vars)
        }
        Expr::Value(v, _) => {
            let r = overrust_catalog::catalog().value(*v).ret;
            (r.base == BaseTy::Bool && r.depth == 0) || p.bools.binary_search(&e).is_ok()
        }
        Expr::Global(v) => vars.contains(&(VarScope::Global, v.0)),
        Expr::Player(_, v) => vars.contains(&(VarScope::Player, v.0)),
        _ => p.bools.binary_search(&e).is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_syntax::Diagnostics;
    use overrust_workshop::parse_workshop;

    fn vars(actions: &str) -> Vec<u16> {
        let text = format!(
            "variables\n{{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: c\n\t\t3: d\n\t\t4: e\n}}\n\n\
             rule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n{actions}\t}}\n}}\n"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let mut v: Vec<u16> = bool_vars(&p, &p.rules).into_iter().map(|x| x.1).collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn only_whole_sets_of_bools_count() {
        let v = vars(
            "\t\tGlobal.a = True;\n\t\tGlobal.a = Global.e == 2;\n\
             \t\tGlobal.b = True;\n\t\tGlobal.b = 1;\n\
             \t\tGlobal.c = Global.a;\n\
             \t\tGlobal.d = True;\n\t\tModify Global Variable(d, Add, 1);\n\
             \t\tGlobal.e = 2;\n",
        );
        assert_eq!(v, [0]);
        // A `For` loop over a variable counts with numbers.
        let v = vars(
            "\t\tGlobal.a = True;\n\t\tFor Global Variable(a, 0, 3, 1);\n\t\tEnd;\n\
             \t\tGlobal.b = True;\n",
        );
        assert_eq!(v, [1]);
    }
}
