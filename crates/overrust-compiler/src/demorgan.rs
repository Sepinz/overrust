//! De Morgan condition split (phase3-opt-next SPEC-demorgan, 2026-12-20):
//! a rule condition `!(a || b || ..)`, which OverRust writes
//! `Or(a, b, ..) == False`, is one condition per operand, where it was:
//!
//! | Operand | Its condition |
//! |---|---|
//! | `!y`, `y` a Bool | `y` (written `y == True`) |
//! | `x == y`, `x != y` | `x != y`, `x == y` |
//! | `x < y`, `x >= y`, both numbers by what they are | `x >= y`, `x < y` |
//! | anything else | `operand == False` |
//!
//! These are the negations `Skip If` writes (`skipif.rs`, read in game),
//! but one: `Skip If` takes `Is Dead(p)` for `!Is Alive(p)` and back,
//! which was read for Null, a number, a vector, a player in hero select and
//! bots, but not for an array, a Bool or a text there, nor for a player who
//! left while dead (`world.alive-other`, `world.alive-left`). Nothing proves
//! which of those an operand is, so here `Is Alive(p)` is `Is Alive(p) ==
//! False`, exactly its negation. It costs no element: a condition is
//! written as a comparison either way (`Is Dead(p) == True`).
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

use crate::boolvars::{BoolVars, bool_vars, is_bool};
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{Expr, ExprId, Program};

/// [`run`] where it belongs: under `--goal size` by name (not `--goal 0`,
/// see `passes`), unless `--no-opt=de-morgan`. It saves elements, and the
/// work it adds (a `Compare` and a `False` for each operand checked) is
/// not always repaid by the conditions the game stops before. A program
/// over the element limit at another goal is optimised again with the
/// goal `size` (W0502), so it is split there too.
pub(crate) fn run_in(prog: &mut Program, opts: &crate::Options) {
    if opts.goal == crate::goal::Goal::Size && opts.passes.de_morgan() {
        run(prog);
    }
}

/// Splits every rule condition of `prog` that allows it.
pub(crate) fn run(prog: &mut Program) {
    let vars = bool_vars(prog, &prog.rules);
    let mut b = Builder::from_program(std::mem::take(prog));
    let mut rules = std::mem::take(&mut b.prog.rules);
    for r in &mut rules {
        let mut conds = Vec::with_capacity(r.conditions.len());
        for &c in &r.conditions {
            match split(&mut b, c, &vars) {
                Some(pieces) => conds.extend(
                    pieces
                        .into_iter()
                        .map(|p| crate::opt::condition_form(&mut b, p)),
                ),
                None => conds.push(c),
            }
        }
        r.conditions = conds;
    }
    b.prog.rules = rules;
    *prog = b.prog;
}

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
    // `!y` is `y` only for a Bool `y`; `Is Alive` and `Is Dead` are not
    // each other's negation for every operand (see the module).
    let keep = match b.get(leaf) {
        Expr::Value(v, a) if *v == sp.not => !is_bool(&b.prog, a[0], vars),
        Expr::Value(v, _) => *v == sp.is_alive || *v == sp.is_dead,
        _ => false,
    };
    if !keep && let Some(n) = crate::skipif::negate(b, leaf, false) {
        return n;
    }
    let f = b.bool(false);
    b.compare(leaf, "Eq", f)
}

#[cfg(test)]
mod tests {
    use crate::goal::Goal;
    use crate::{Options, compile_str};
    use overrust_syntax::Diagnostics;
    use overrust_workshop::count::count;
    use overrust_workshop::parse_workshop;

    fn build(src: &str) -> String {
        compile_str("t.ovr", src, size())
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

    fn size() -> Options {
        Options {
            goal: Goal::Size,
            ..Default::default()
        }
    }

    #[test]
    fn only_the_size_goal_splits() {
        let src = format!("{G}rule \"r\" when !(a || b) {{ hits += 1; }}\n");
        // A number is a rate, not the goal `size`, even size's own.
        for goal in [Goal::Balanced, Goal::Speed, Goal::Rate(0.0)] {
            let opts = Options {
                goal,
                ..Default::default()
            };
            let out = compile_str("t.ovr", &src, opts).0.output.expect("compiles");
            assert_eq!(conditions(&out, "r").len(), 1, "{goal:?}: {out}");
        }
        assert_eq!(conditions(&build(&src), "r").len(), 2);
        let off = Options {
            passes: crate::passes::Passes::default().without("de-morgan"),
            ..size()
        };
        let out = compile_str("t.ovr", &src, off).0.output.expect("compiles");
        assert_eq!(conditions(&out, "r").len(), 1, "--no-opt=de-morgan: {out}");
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
    fn an_order_is_flipped_only_between_numbers() {
        // `x` may hold anything: `x < 2` is not `x >= 2` for a Bool or an
        // array, and `>` against `<=` was not read for any operands.
        let src =
            format!("{G}rule \"r\" when !(a || x < 2 || x > 5 || abs(x) > 1) {{ hits += 1; }}\n");
        let out = build(&src);
        let c = conditions(&out, "r");
        assert_eq!(c.len(), 4, "{out}");
        assert_eq!(c[0], "Global.a == False;", "{out}");
        for piece in &c[1..] {
            assert!(piece.ends_with("== False;"), "{piece}\n{out}");
        }
    }

    #[test]
    fn is_alive_and_is_dead_are_not_negated_into_each_other() {
        // Not read in game for an array, or a player who left while dead.
        let src = format!(
            "{G}rule \"r\" on each_player(team: All, player: All) \
             when !(a || is_alive(event_player()) || is_dead(event_player())) {{ hits += 1; }}\n"
        );
        let out = build(&src);
        let c = conditions(&out, "r");
        assert_eq!(
            c,
            [
                "Global.a == False;",
                "Is Alive(Event Player) == False;",
                "Is Dead(Event Player) == False;"
            ],
            "{out}"
        );
    }

    /// The conditions of Workshop text with `conditions` and `actions`.
    fn ow_conditions(conds: &str, actions: &str) -> Vec<String> {
        let text = format!(
            "variables\n{{\n\tglobal:\n\t\t0: a\n\t\t1: v\n\t\t2: x\n}}\n\n\
             rule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\
             \tconditions\n\t{{\n{conds}\t}}\n\n\tactions\n\t{{\n{actions}\t}}\n}}\n"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let out = crate::compile_program(p, size()).output.expect("compiles");
        conditions(&out, "r")
    }

    #[test]
    fn an_operand_not_known_to_be_a_bool_keeps_the_condition_whole() {
        // `v` holds a vector: `Vector(0, 0, 0)` is falsy but not `== False`.
        let sets = "\t\tGlobal.a = True;\n\t\tGlobal.v = Vector(0, 0, 0);\n";
        let c = ow_conditions("\t\t(Global.a || Global.v) == False;\n", sets);
        assert_eq!(c.len(), 1, "{c:?}");
        // A Bool `v` splits.
        let c = ow_conditions(
            "\t\t(Global.a || Global.v) == False;\n",
            &sets.replace("Vector(0, 0, 0)", "False"),
        );
        assert_eq!(c, ["Global.a == False;", "Global.v == False;"]);
    }

    #[test]
    fn the_negation_of_a_not_is_its_operand_only_for_a_bool() {
        // `x` is a number: `!x` is false where `x == True` need not be.
        let c = ow_conditions(
            "\t\t(Global.a || !Global.x) == False;\n",
            "\t\tGlobal.a = True;\n\t\tGlobal.x = 7;\n",
        );
        assert_eq!(c.len(), 2, "{c:?}");
        assert_ne!(c[1], "Global.x == True;", "{c:?}");
        assert!(c[1].ends_with("== False;"), "{c:?}");
    }

    #[test]
    fn only_equal_to_false_is_a_negation() {
        // Built directly: folding would turn these into a bare `Or` first.
        let mut b = overrust_workshop::build::Builder::new();
        let leaf = |b: &mut overrust_workshop::build::Builder, n: f64| {
            let (x, y) = (b.num(n), b.num(n + 1.0));
            b.compare(x, "Eq", y)
        };
        let (l, r) = (leaf(&mut b, 1.0), leaf(&mut b, 5.0));
        let or = b.binary(b.sp.or, l, r);
        let vars = super::BoolVars::default();
        for (op, truth, splits) in [
            ("Eq", false, true),
            ("Ne", false, false),
            ("Eq", true, false),
        ] {
            let t = b.bool(truth);
            let c = b.compare(or, op, t);
            assert_eq!(
                super::split(&mut b, c, &vars).is_some(),
                splits,
                "{op} {truth}"
            );
        }
    }

    #[test]
    fn only_a_disjunction_compared_equal_to_false_splits() {
        // `!= False` and `== True` say the disjunction holds: no split.
        let sets = "\t\tGlobal.a = True;\n\t\tGlobal.v = False;\n";
        for c in ["!= False", "== True"] {
            let got = ow_conditions(&format!("\t\t(Global.a || Global.v) {c};\n"), sets);
            assert_eq!(got.len(), 1, "{c}: {got:?}");
        }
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
