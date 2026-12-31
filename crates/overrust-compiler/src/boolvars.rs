//! Which variables hold only Bools, for the rewrites that need a Bool
//! operand (`demorgan`, `serverload::predicates`). A declared type is no
//! proof (an `Any` may be stored under any type, rc.5 round 5), so it is
//! read from the writes: a variable holds only Bools when every action
//! that writes it sets it whole to a value that is a Bool by what it is
//! (a comparison, `Not`, `True`, an `And` of such, ...).
//!
//! Before its first write such a variable holds the number 0, not a Bool,
//! and the rewrites still take it for one. That is sound, because each
//! tests the same 0 the original tested:
//!
//! - De Morgan: `Or(v, b) == False` with `v` 0 is `b == False` (`Or` gives
//!   back an operand, and 0 is falsy), and the split's `v == False` holds
//!   for 0 (`0 == False`, check A11) as for False: the same conjunction.
//! - filter-split: `Filtered Array(X, v && B)` keep-tests `And(0, B)`,
//!   which gives back an operand, the falsy 0 itself; the split's inner
//!   `Filtered Array(X, v)` keep-tests that 0. The keep-test of a value that
//!   is not a Bool, which is not read in game, is made of the same value
//!   either way, so the split relies on nothing the original did not.
//!
//! Any other write leaves the variable out: an element set, a `Modify`, a
//! chase, a `For` loop over it, or a copy of another variable.

use overrust_catalog::BaseTy;
use overrust_syntax::intern::FxBuild;
use overrust_workshop::Special;
use overrust_workshop::graph::Memo;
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
    is_bool_in(p, e, vars, &mut Memo::default())
}

fn is_bool_in(p: &Program, e: ExprId, vars: &BoolVars, been: &mut Memo<ExprId>) -> bool {
    // One that is not ended the walk.
    if !been.enter(e) {
        return true;
    }
    let sp = Special::get();
    let mut both =
        |x: ExprId, y: ExprId| is_bool_in(p, x, vars, been) && is_bool_in(p, y, vars, been);
    match p.expr(e) {
        Expr::Value(v, a) if (*v == sp.and || *v == sp.or) && a.len() == 2 => both(a[0], a[1]),
        Expr::Value(v, a) if *v == sp.if_then_else && a.len() == 3 => both(a[1], a[2]),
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

    /// A rule of `actions`, with globals `a` to `e` (0 to 4) and player
    /// variables `p` and `q` (0 and 1).
    fn program(actions: &str) -> Program {
        let text = format!(
            "variables\n{{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: c\n\t\t3: d\n\t\t4: e\n\
             \tplayer:\n\t\t0: p\n\t\t1: q\n}}\n\n\
             rule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n{actions}\t}}\n}}\n"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        p
    }

    /// The global variables of `actions` that hold only Bools.
    fn vars(actions: &str) -> Vec<u16> {
        let p = program(actions);
        let mut v: Vec<u16> = bool_vars(&p, &p.rules)
            .into_iter()
            .filter(|x| x.0 == VarScope::Global)
            .map(|x| x.1)
            .collect();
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

    #[test]
    fn a_write_in_any_block_counts() {
        // `a` to `d` are set to True at the top, and to a number inside an
        // `Else`, an `Else If`, a `While` and a `For`.
        let v = vars(
            "\t\tGlobal.a = True;\n\t\tGlobal.b = True;\n\t\tGlobal.c = True;\n\t\tGlobal.d = True;\n\
             \t\tIf(Global.a);\n\t\t\tGlobal.b = False;\n\t\tElse;\n\t\t\tGlobal.a = 1;\n\t\tEnd;\n\
             \t\tIf(Global.a);\n\t\tElse If(Global.c);\n\t\t\tGlobal.b = 2;\n\t\tEnd;\n\
             \t\tWhile(Global.a);\n\t\t\tGlobal.c = 3;\n\t\tEnd;\n\
             \t\tFor Global Variable(e, 0, 3, 1);\n\t\t\tGlobal.d = 4;\n\t\tEnd;\n",
        );
        assert_eq!(v, Vec::<u16>::new());
        // Bools written in the same blocks keep them Bool.
        let v = vars(
            "\t\tIf(Global.e);\n\t\tElse If(Global.e);\n\t\t\tGlobal.a = True;\n\t\tElse;\n\t\t\tGlobal.b = False;\n\t\tEnd;\n\
             \t\tWhile(Global.e);\n\t\t\tGlobal.c = Global.e == 2;\n\t\tEnd;\n\
             \t\tFor Global Variable(e, 0, 3, 1);\n\t\t\tGlobal.d = True;\n\t\tEnd;\n",
        );
        assert_eq!(v, [0, 1, 2, 3]);
    }

    /// The value the `n`-th action of `p`'s rule sets.
    fn set_value(p: &Program, n: usize) -> ExprId {
        let Stmt::Action { args, .. } = &p.rules[0].actions[n] else {
            panic!("an action");
        };
        *args.last().expect("a value")
    }

    #[test]
    fn player_variables_count_by_their_own_writes() {
        // `p` holds Bools, `q` a number; global `a` (slot 0, as `p`) too.
        let p = program(
            "\t\tEvent Player.p = True;\n\t\tEvent Player.q = 1;\n\t\tGlobal.a = 2;\n\
             \t\tGlobal.b = Event Player.p;\n\t\tGlobal.b = Event Player.q;\n\t\tGlobal.b = Global.a;\n",
        );
        let vars = bool_vars(&p, &p.rules);
        assert!(vars.contains(&(VarScope::Player, 0)), "{vars:?}");
        assert!(!vars.contains(&(VarScope::Player, 1)), "{vars:?}");
        assert!(!vars.contains(&(VarScope::Global, 0)), "{vars:?}");
        assert!(is_bool(&p, set_value(&p, 3), &vars), "p");
        assert!(!is_bool(&p, set_value(&p, 4), &vars), "q");
        assert!(
            !is_bool(&p, set_value(&p, 5), &vars),
            "the global of p's slot"
        );
    }
}
