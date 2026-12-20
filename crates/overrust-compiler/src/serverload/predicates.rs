//! Filter-split (`--goal speed`; phase3-opt-next SPEC-filter-split,
//! 2026-12-20): a filter whose predicate is an `And` chain filters by its
//! first operand first, so that the rest is evaluated only for the
//! elements that operand keeps.
//!
//! | Before | After |
//! |---|---|
//! | `Filtered Array(X, A && B)` | `Filtered Array(Filtered Array(X, A), B)` |
//! | `Is True For Any(X, A && B)` | `Is True For Any(Filtered Array(X, A), B)` |
//! | `.. A && B && C` | `.. Filtered Array(X, A), B && C` |
//!
//! `X` is evaluated once either way, the elements keep their order, and an
//! element is kept (or found) exactly when both hold. Work: `n` times `A`
//! and `B` becomes `n` times `A` and `k` times `B`, where `k` is the number
//! of elements `A` keeps, one `And` fewer each, and `k` more elements
//! visited (whose price is not measured in game: hence speed only).
//!
//! Refused (each leaves the filter as written):
//!
//! - an operand that draws a random value: `B` is drawn `k` times, not `n`,
//!   and every later draw moves;
//! - `Current Array Index` in an operand after the first (anywhere in it):
//!   in the outer filter it counts positions of the inner array;
//! - `Is True For All`: `All(X, A && B)` is false if an element fails `A`,
//!   and the split would drop that element;
//! - an operand not known to be a Bool: `And` gives back an operand, and
//!   the filter's keep-test of a value that is not a Bool is not read in
//!   game;
//! - an `Or`, which has no nested form.

use super::living::Memo;
use crate::boolvars::{BoolVars, bool_vars, is_bool};
use crate::hoist::is_random;
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{Expr, ExprId, Program};

/// [`run`] where it belongs: under `--goal speed` by name (not a rate,
/// see `passes`), unless `--no-opt=filter-split`.
pub(crate) fn run_in(prog: &mut Program, opts: &crate::Options) {
    if opts.goal == crate::goal::Goal::Speed && opts.passes.filter_split() {
        run(prog);
    }
}

/// Rewrites `prog`; returns how many filters were split.
pub fn run(prog: &mut Program) -> usize {
    let vars = bool_vars(prog, &prog.rules);
    let mut n = 0;
    super::living::map_slots(prog, |b, memo, e| rewrite(b, memo, e, (&vars, &mut n)));
    n
}

/// `e` with every filter under it split where it may be.
fn rewrite(
    b: &mut Builder,
    memo: &mut Memo,
    e: ExprId,
    (vars, n): (&BoolVars, &mut usize),
) -> ExprId {
    if let Some(&x) = memo.get(&e) {
        return x;
    }
    let out = match b.get(e).clone() {
        Expr::Value(v, args) => {
            // The guards read the nodes as written: the type checker's
            // proofs (`Program::bools`) are of those.
            let leaves = splittable(b, v, &args, vars);
            let new: Vec<ExprId> = args
                .iter()
                .map(|&a| rewrite(b, memo, a, (vars, &mut *n)))
                .collect();
            match leaves {
                Some(leaves) => {
                    *n += 1;
                    let leaves: Vec<ExprId> = leaves
                        .iter()
                        .map(|&l| rewrite(b, memo, l, (vars, &mut *n)))
                        .collect();
                    split(b, v, new[0], &leaves)
                }
                None if new[..] == args[..] => e,
                None => b.value(v, &new),
            }
        }
        Expr::Player(p, v) => {
            let np = rewrite(b, memo, p, (vars, &mut *n));
            if np == p {
                e
            } else {
                b.add(Expr::Player(np, v))
            }
        }
        _ => e,
    };
    memo.insert(e, out);
    out
}

/// `v(x, ..)` with the predicate's operands `leaves` split: the first
/// filters `x`, the rest (as a chain) is `v`'s predicate.
fn split(b: &mut Builder, v: overrust_catalog::ValueId, x: ExprId, leaves: &[ExprId]) -> ExprId {
    let sp = Special::get();
    let inner = b.value(sp.filtered_array, &[x, leaves[0]]);
    let mut rest = leaves[1];
    for &l in &leaves[2..] {
        rest = b.value(sp.and, &[rest, l]);
    }
    b.value(v, &[inner, rest])
}

/// The operands of the predicate of `v(args)`, if it is a filter whose
/// predicate may be split.
fn splittable(
    b: &Builder,
    v: overrust_catalog::ValueId,
    args: &[ExprId],
    vars: &BoolVars,
) -> Option<Vec<ExprId>> {
    let sp = Special::get();
    if (v != sp.filtered_array && v != sp.is_true_for_any) || args.len() != 2 {
        return None;
    }
    let mut leaves = Vec::new();
    and_leaves(b, args[1], &mut leaves);
    let safe = leaves.len() >= 2
        && leaves
            .iter()
            .all(|&l| is_bool(&b.prog, l, vars) && !is_random(&b.prog, l))
        && !leaves[1..].iter().any(|&l| reads_index(b, l));
    safe.then_some(leaves)
}

/// The operands of an `And` chain, left to right (`e` itself if it is not
/// an `And`).
fn and_leaves(b: &Builder, e: ExprId, out: &mut Vec<ExprId>) {
    match b.get(e) {
        Expr::Value(v, a) if *v == Special::get().and && a.len() == 2 => {
            let (l, r) = (a[0], a[1]);
            and_leaves(b, l, out);
            and_leaves(b, r, out);
        }
        _ => out.push(e),
    }
}

/// Whether `Current Array Index` is anywhere in `e`.
fn reads_index(b: &Builder, e: ExprId) -> bool {
    match b.get(e) {
        Expr::Value(v, a) => {
            *v == Special::get().current_array_index || a.iter().any(|&x| reads_index(b, x))
        }
        Expr::Player(p, _) => reads_index(b, *p),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::goal::Goal;
    use crate::{Options, compile_str};

    fn build(src: &str, goal: Goal) -> String {
        let opts = Options {
            goal,
            ..Default::default()
        };
        compile_str("t.ovr", src, opts).0.output.expect("compiles")
    }

    fn prog(stmt: &str) -> String {
        format!(
            "global g: Number = 0;\nglobal xs: [Number] = [];\nglobal n: Number = 0;\n\
             global ok: Bool = false;\nrule \"r\" {{\n    xs = [5, 1, 7, 2, g];\n    {stmt}\n}}\n"
        )
    }

    /// Workshop text, compiled with `goal`.
    fn build_ow(actions: &str, goal: Goal) -> String {
        let text = format!(
            "variables\n{{\n\tglobal:\n\t\t0: xs\n\t\t1: v\n\t\t2: n\n}}\n\n\
             rule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n{actions}\t}}\n}}\n"
        );
        let mut d = overrust_syntax::Diagnostics::new();
        let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let opts = Options {
            goal,
            ..Default::default()
        };
        crate::compile_program(p, opts).output.expect("compiles")
    }

    #[test]
    fn an_operand_not_known_to_be_a_bool_is_left_alone() {
        // `v` holds a vector: the filter's keep-test of one is not read.
        let actions = "\t\tGlobal.xs = Array(5, 1, 7, 2);\n\t\tGlobal.v = Vector(0, 0, 0);\n\
                       \t\tGlobal.n = Count Of(Filtered Array(Global.xs, Global.v && Current Array Element > 3));\n";
        let (fast, plain) = (
            build_ow(actions, Goal::Speed),
            build_ow(actions, Goal::Balanced),
        );
        assert_eq!(filters(&fast), filters(&plain), "{fast}");
        // With `v` a Bool, it splits.
        let bool_v = actions.replace("Vector(0, 0, 0)", "True");
        let (fast, plain) = (
            build_ow(&bool_v, Goal::Speed),
            build_ow(&bool_v, Goal::Balanced),
        );
        assert_eq!(filters(&fast), filters(&plain) + 1, "{fast}");
    }

    fn filters(out: &str) -> usize {
        out.matches("Filtered Array(").count()
    }

    #[test]
    fn a_conjunction_filters_twice() {
        for expr in [
            "n = xs.filter(|x| x > 3 && x < g).len();",
            "ok = xs.any(|x| x > 3 && x < g);",
            "n = xs.filter(|x| x > 3 && x < g && x != 2).len();",
        ] {
            let src = prog(expr);
            let (fast, plain) = (build(&src, Goal::Speed), build(&src, Goal::Balanced));
            assert_eq!(filters(&fast), filters(&plain) + 1, "{expr}\n{fast}");
        }
    }

    #[test]
    fn only_the_speed_goal_by_name_splits() {
        let src = prog("n = xs.filter(|x| x > 3 && x < g).len();");
        let plain = filters(&build(&src, Goal::Balanced));
        // A number is a rate, not the goal `speed`, even speed's own.
        for goal in [
            Goal::Size,
            Goal::Rate(crate::goal::SPEED_RATE),
            Goal::Rate(0.0),
        ] {
            assert_eq!(filters(&build(&src, goal)), plain, "{goal:?}");
        }
        let off = Options {
            goal: Goal::Speed,
            passes: crate::passes::Passes::default().without("filter-split"),
            ..Default::default()
        };
        let out = compile_str("t.ovr", &src, off).0.output.expect("compiles");
        assert_eq!(filters(&out), plain, "--no-opt=filter-split\n{out}");
    }

    #[test]
    fn unsafe_predicates_are_left_alone() {
        for expr in [
            "n = xs.filter(|x| x > 3 && random_integer(0, 3) == 1).len();",
            "n = xs.filter(|x, i| x > 3 && i < 2).len();",
            "ok = xs.all(|x| x > 3 && x < g);",
            "n = xs.filter(|x| x > 3 || x < g).len();",
        ] {
            let src = prog(expr);
            let (fast, plain) = (build(&src, Goal::Speed), build(&src, Goal::Balanced));
            assert_eq!(filters(&fast), filters(&plain), "{expr}\n{fast}");
        }
    }
}
