//! O2: the operands of pure `And` and `Or` values, cheapest first
//! (`--experimental operand-order`).
//!
//! A chain `a && b && c` (or `||`) whose operands are all Bools and all
//! pure is rewritten with its operands in order of a static cost estimate,
//! the cheapest first, as a left-nested chain. Equal costs keep their
//! order (a stable sort), and a chain whose order does not change is left
//! exactly as written. This applies everywhere a value is: action
//! arguments, `If`/`While` conditions, loop bounds and inside rule
//! conditions.
//!
//! Why the behaviour cannot change: for Bools, `And` and `Or` are
//! commutative and associative, whichever reading of `And` the game uses
//! (a Bool, or one of its operands: check B5), and an operand that is pure
//! gives the same value wherever it is evaluated within the same
//! evaluation. Left alone are chains with an operand that draws a random
//! value (`Random Integer`, `Random Real`, `Random Value In Array`,
//! `Randomized Array`: their order decides which draw each gets) and
//! chains with an operand that is not known to be a Bool (`5 && x`: the
//! game may give back an operand, check B5). Workshop values have no other
//! side effects.
//!
//! The saving assumes the game stops at the first decisive operand of
//! `And`/`Or` inside values (A21); without that the order is harmless.
//! The simulator evaluates both operands either way.

use super::living::Memo;
use crate::hoist::is_random;
use overrust_catalog::{BaseTy, ValueId, catalog};
use overrust_syntax::FxHashMap;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{Expr, ExprId, Program};

/// Elements a lambda's array is assumed to hold, for the estimate.
const ARRAY_GUESS: u64 = 8;

/// Rewrites `prog`; returns how many chains changed.
///
/// Each chain is handled once, from its root: its operands are found,
/// rewritten themselves (a chain inside an operand is a chain of its own),
/// then ordered. The inner `And`/`Or` nodes of a chain are never treated
/// as chains, so a chain of N operands costs O(N log N), not O(N²).
pub fn run(prog: &mut Program) -> usize {
    let mut cx = Cx {
        and: catalog().must_value("and"),
        or: catalog().must_value("or"),
        costs: FxHashMap::default(),
        changed: 0,
    };
    super::living::map_slots(prog, |b, memo, e| cx.rewrite(b, memo, e));
    cx.changed
}

struct Cx {
    and: ValueId,
    or: ValueId,
    costs: FxHashMap<ExprId, u64>,
    changed: usize,
}

impl Cx {
    /// `e` with every chain under it ordered.
    fn rewrite(&mut self, b: &mut Builder, memo: &mut Memo, e: ExprId) -> ExprId {
        if let Some(&n) = memo.get(&e) {
            return n;
        }
        let out = match b.get(e).clone() {
            Expr::Value(op, args) if (op == self.and || op == self.or) && args.len() == 2 => {
                self.chain(b, memo, op, e)
            }
            Expr::Value(v, args) => {
                let new: Vec<ExprId> = args.iter().map(|&a| self.rewrite(b, memo, a)).collect();
                if new[..] == args[..] {
                    e
                } else {
                    b.value(v, &new)
                }
            }
            Expr::Player(p, v) => {
                let np = self.rewrite(b, memo, p);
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

    /// The chain of `op` rooted at `e`, its operands rewritten and, when all
    /// are pure Bools, ordered.
    fn chain(&mut self, b: &mut Builder, memo: &mut Memo, op: ValueId, e: ExprId) -> ExprId {
        let mut leaves = Vec::new();
        flatten(b, op, e, &mut leaves);
        // Whether an operand is a Bool is known for the nodes the type
        // checker saw, so it is asked of the operands as written.
        let orderable = leaves
            .iter()
            .all(|&l| is_bool(b, l) && !is_random(&b.prog, l));
        let new: Vec<ExprId> = leaves.iter().map(|&l| self.rewrite(b, memo, l)).collect();
        if orderable {
            let mut keyed: Vec<(u64, usize)> = new
                .iter()
                .enumerate()
                .map(|(i, &l)| (cost(b, &mut self.costs, l), i))
                .collect();
            keyed.sort_by_key(|k| (k.0, k.1));
            if keyed.iter().enumerate().any(|(i, k)| k.1 != i) {
                self.changed += 1;
                let mut acc = new[keyed[0].1];
                for k in &keyed[1..] {
                    acc = b.value(op, &[acc, new[k.1]]);
                }
                return acc;
            }
        }
        if new == leaves {
            return e;
        }
        // Same order, new operands: the chain keeps its shape.
        let mut next = new.into_iter();
        rebuild(b, op, e, &mut next)
    }
}

/// The chain of `op` rooted at `e` with its operands, left to right,
/// replaced by `next`.
fn rebuild(
    b: &mut Builder,
    op: ValueId,
    e: ExprId,
    next: &mut impl Iterator<Item = ExprId>,
) -> ExprId {
    match b.get(e).clone() {
        Expr::Value(v, a) if v == op && a.len() == 2 => {
            let l = rebuild(b, op, a[0], next);
            let r = rebuild(b, op, a[1], next);
            b.value(op, &[l, r])
        }
        _ => next.next().expect("one operand per leaf"),
    }
}

/// The operands of a chain of `op` (`And` or `Or`), left to right.
fn flatten(b: &Builder, op: ValueId, e: ExprId, out: &mut Vec<ExprId>) {
    match b.get(e) {
        Expr::Value(v, a) if *v == op && a.len() == 2 => {
            let (l, r) = (a[0], a[1]);
            flatten(b, op, l, out);
            flatten(b, op, r, out);
        }
        _ => out.push(e),
    }
}

/// Is `e` a Bool: a value whose result is one, or an operand the type
/// checker proved one (`Program::bools`)?
fn is_bool(b: &Builder, e: ExprId) -> bool {
    let by_type = match b.get(e) {
        Expr::Value(v, _) => {
            let r = catalog().value(*v).ret;
            r.base == BaseTy::Bool && r.depth == 0
        }
        _ => false,
    };
    by_type || b.prog.bools.binary_search(&e).is_ok()
}

/// Extra cost of a value beyond its one evaluation, by how much work the
/// game is likely to do for it: a first estimate, to be replaced by the
/// load harness's prices (v0.9 cost model).
fn weight(ident: &str) -> u64 {
    match ident {
        "ray_cast_hit_position"
        | "ray_cast_hit_normal"
        | "ray_cast_hit_player"
        | "is_in_line_of_sight" => 20,
        "nearest_walkable_position"
        | "closest_player_to"
        | "farthest_player_from"
        | "players_within_radius"
        | "players_in_view_angle"
        | "is_in_view_angle"
        | "player_closest_to_reticle" => 10,
        "all_players"
        | "all_living_players"
        | "all_dead_players"
        | "players_on_hero"
        | "all_players_on_objective"
        | "all_players_not_on_objective"
        | "all_heroes" => 3,
        "distance_between" | "direction_towards" | "angle_between_vectors" => 2,
        _ => 0,
    }
}

const LAMBDAS: &[&str] = &[
    "filtered_array",
    "mapped_array",
    "sorted_array",
    "is_true_for_all",
    "is_true_for_any",
];

/// Estimated work of evaluating `e`: values evaluated, weighted, with a
/// lambda's body counted once per assumed element.
fn cost(b: &Builder, memo: &mut FxHashMap<ExprId, u64>, e: ExprId) -> u64 {
    if let Some(&c) = memo.get(&e) {
        return c;
    }
    let c = match b.get(e).clone() {
        Expr::Value(v, args) => {
            let f = catalog().value(v);
            let lambda = LAMBDAS.contains(&f.ident);
            let mut c = 1 + weight(f.ident);
            for (i, &a) in args.iter().enumerate() {
                let k = cost(b, memo, a);
                c = c.saturating_add(if lambda && i > 0 {
                    k.saturating_mul(ARRAY_GUESS)
                } else {
                    k
                });
            }
            c
        }
        Expr::Player(p, _) => 1 + cost(b, memo, p),
        _ => 1,
    };
    memo.insert(e, c);
    c
}

#[cfg(test)]
mod tests {
    use crate::experimental::Experimental;
    use crate::{Options, compile_str};

    fn build(src: &str, on: bool) -> String {
        let opts = Options {
            experimental: Experimental {
                operand_order: on,
                ..Default::default()
            },
            ..Default::default()
        };
        compile_str("t.ovr", src, opts).0.output.expect("compiles")
    }

    fn prog(cond: &str) -> String {
        format!(
            "global g: Number = 0;\nglobal f: Bool = false;\nrule \"r\" {{\n    if {cond} {{\n        small_message(all_players(Team::AllTeams), \"x\");\n    }}\n}}\n"
        )
    }

    #[test]
    fn the_cheaper_operand_goes_first() {
        let src = prog("all_players(Team::AllTeams).any(|p| is_alive(p)) && g == 1");
        let out = build(&src, true);
        let line = out.lines().find(|l| l.contains("If(")).expect("if");
        assert!(
            line.find("Global.g == 1").unwrap() < line.find("Is True For Any").unwrap(),
            "{line}"
        );
        assert_ne!(out, build(&src, false));
    }

    #[test]
    fn equal_costs_and_cheap_first_chains_are_kept() {
        for cond in [
            "g == 1 && g == 2",
            "g == 1 || distance_between(vector(g, 0, 0), vector(1, 0, 0)) < 3",
        ] {
            let src = prog(cond);
            assert_eq!(build(&src, true), build(&src, false), "{cond}");
        }
    }

    #[test]
    fn random_operands_keep_the_order() {
        let src =
            prog("all_players(Team::AllTeams).any(|p| is_alive(p)) && random_integer(0, 3) == 1");
        assert_eq!(build(&src, true), build(&src, false));
    }
}
