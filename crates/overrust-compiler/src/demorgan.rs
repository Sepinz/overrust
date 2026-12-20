//! De Morgan condition split (phase3-opt-next SPEC-demorgan, 2026-12-20):
//! a rule condition `!(a || b || ..)`, which OverRust writes
//! `Or(a, b, ..) == False`, is one condition per operand, where it was:
//!
//! | Operand | Its condition |
//! |---|---|
//! | `!y`, `y` a Bool | `y` (written `y == True`) |
//! | `x == y`, `x != y` | `x != y`, `x == y` |
//! | `x < y`, `x >= y`, both numbers by what they are | `x >= y`, `x < y` |
//! | `Is Alive(p)`, `Is Dead(p)` | `Is Dead(p)`, `Is Alive(p)` |
//! | anything else | `operand == False` |
//!
//! These are the negations `Skip If` writes (`skipif.rs`, read in game).
//! A rule's conditions must all hold, so the split holds exactly when the
//! original does, and a rule that reads its own conditions (`Loop If
//! Condition Is True`, `Abort If Condition Is False`, waits that abort or
//! restart on them) reads the same conjunction. Each piece saves at least
//! the `Or` and its top-level `False` (an element, and more for a
//! comparison), and the game stops at the first false condition, where
//! `Or` evaluates every operand (X:condorder, X:operand).
//!
//! Refused (the condition stays as written):
//!
//! - an operand that draws a random value: the stop at a false condition
//!   would skip the later draws, and every draw after them moves;
//! - an operand not known to be a Bool: `Or` gives back an operand, and
//!   `x == False` is not `!x` for every value (`Vector(0, 0, 0)` and `""`
//!   are falsy but not `== False`; an array whose first element is 0 is
//!   truthy yet `== False`);
//! - `!(a && b)`, which is one condition already.

use crate::boolvars::{BoolVars, is_bool};
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{Expr, ExprId};

/// The conditions `c` splits into, if it is `!(a || ..)` (as `Not` or as
/// `== False`) with operands that allow it.
pub(crate) fn split(b: &mut Builder, c: ExprId, vars: &BoolVars) -> Option<Vec<ExprId>> {
    let or = negated_or(b, c)?;
    let mut leaves = Vec::new();
    or_leaves(b, or, &mut leaves);
    let safe = leaves.len() >= 2
        && leaves
            .iter()
            .all(|&l| is_bool(&b.prog, l, vars) && !crate::hoist::is_random(&b.prog, l));
    if !safe {
        return None;
    }
    Some(leaves.into_iter().map(|l| piece(b, l, vars)).collect())
}

/// The `Or` of `c` = `Not(Or(..))` or `Compare(Or(..), ==, False)`.
fn negated_or(b: &Builder, c: ExprId) -> Option<ExprId> {
    let sp = Special::get();
    let is_or = |e: ExprId| matches!(b.get(e), Expr::Value(v, a) if *v == sp.or && a.len() == 2);
    match b.get(c) {
        Expr::Value(v, a) if *v == sp.not && a.len() == 1 && is_or(a[0]) => Some(a[0]),
        Expr::Value(v, a) if *v == sp.compare && a.len() == 3 && is_or(a[0]) => {
            let eq = matches!(b.get(a[1]), Expr::Literal(e, x) if *e == sp.operator
                && overrust_catalog::catalog().enum_(*e).variants[*x as usize].ident == "Eq");
            let falsity = matches!(b.get(a[2]), Expr::Value(f, _) if *f == sp.r#false);
            (eq && falsity).then_some(a[0])
        }
        _ => None,
    }
}

/// The operands of an `Or` chain, left to right.
fn or_leaves(b: &Builder, e: ExprId, out: &mut Vec<ExprId>) {
    match b.get(e) {
        Expr::Value(v, a) if *v == Special::get().or && a.len() == 2 => {
            let (l, r) = (a[0], a[1]);
            or_leaves(b, l, out);
            or_leaves(b, r, out);
        }
        _ => out.push(e),
    }
}

/// The condition that holds exactly when the Bool `leaf` is false.
fn piece(b: &mut Builder, leaf: ExprId, vars: &BoolVars) -> ExprId {
    let sp = Special::get();
    // `!y` is `y` only for a Bool `y`.
    let plain_not =
        matches!(b.get(leaf), Expr::Value(v, a) if *v == sp.not && !is_bool(&b.prog, a[0], vars));
    if !plain_not && let Some(n) = crate::skipif::negate(b, leaf, false) {
        return n;
    }
    let f = b.bool(false);
    b.compare(leaf, "Eq", f)
}

#[cfg(test)]
mod tests {
    use crate::{Options, compile_str};
    use overrust_syntax::Diagnostics;
    use overrust_workshop::count::count;
    use overrust_workshop::parse_workshop;

    fn build(src: &str) -> String {
        compile_str("t.ovr", src, Options::default())
            .0
            .output
            .expect("compiles")
    }

    fn conditions(out: &str, rule: &str) -> Vec<String> {
        let at = out.find(&format!("rule(\"{rule}\")")).expect(rule);
        let rest = &out[at..];
        let Some(c) = rest.find("conditions") else {
            return Vec::new();
        };
        let end = rest[c..].find('}').unwrap() + c;
        rest[c..end]
            .lines()
            .skip(2)
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }

    fn elements(out: &str) -> u32 {
        let mut d = Diagnostics::new();
        count(&parse_workshop(out, 0, &mut d)).elements
    }

    const G: &str = "global a: Bool = false;\nglobal b: Bool = false;\nglobal x: Number = 0;\n\
                     global v: Vector = vector(0, 0, 0);\nglobal hits: Number = 0;\n";

    #[test]
    fn a_negated_disjunction_is_one_condition_per_operand() {
        let src =
            format!("{G}rule \"r\" when !(a || x == 3 || !b || abs(x) < 2) {{ hits += 1; }}\n");
        let out = build(&src);
        assert_eq!(
            conditions(&out, "r"),
            [
                "Global.a == False;",
                "Global.x != 3;",
                "Global.b == True;",
                "Absolute Value(Global.x) >= 2;"
            ],
            "{out}"
        );
        // One condition `!(a || b)` is the two pieces written by hand:
        // one element less than `(a || b) == False`.
        let one = format!("{G}rule \"r\" when !(a || b) {{ hits += 1; }}\n");
        let two = format!("{G}rule \"r\" when a == false && b == false {{ hits += 1; }}\n");
        assert_eq!(elements(&build(&one)), elements(&build(&two)));
    }

    #[test]
    fn unsafe_disjunctions_stay_one_condition() {
        for cond in [
            "!(a || random_integer(0, 3) == 1)",
            "!(a && b)",
            "!(a || b) == !a",
        ] {
            let src = format!("{G}rule \"r\" when {cond} {{ hits += 1; }}\n");
            assert_eq!(conditions(&build(&src), "r").len(), 1, "{cond}");
        }
    }
}
