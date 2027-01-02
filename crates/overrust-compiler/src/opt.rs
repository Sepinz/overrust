//! IR optimisation.
//!
//! Every rewrite here must preserve Workshop semantics exactly. Rules:
//!
//! * Arithmetic is folded only when one literal gives the result in both
//!   32-bit and 64-bit floating point, so folding is correct whichever
//!   precision the game uses. Comparisons are folded only when both
//!   precisions agree.
//! * Rewrites that rely on game behaviour (division by zero, out-of-range
//!   indexing, named vector constants, `First Of`) were verified in game
//!   (checks A3 to A6, 2026-11-28).
//! * Identities that would drop or merge evaluations (`x && x`) are not
//!   applied to non-deterministic values (`Random ...`).
//! * Mixed-type comparisons are never folded.
//! * Identities whose validity depends on the (untracked) operand type are
//!   only applied to operands known to be of a type they hold for (`x * 1`
//!   for a number or vector, `!!x` and `True && x` for a Bool).
//!
//! Because expressions are hash-consed, folding is memoised per node.

use crate::experimental::Experimental;
use crate::types::Type;
use crate::unnest::{pair_of, param_ty};
use overrust_catalog::{BaseTy, Tags, ValueId, catalog};
use overrust_syntax::FxHashMap;
use overrust_workshop::build::Builder;
use overrust_workshop::graph::{Look, any};
use overrust_workshop::{Expr, ExprId, Rule, Special, Stmt};

/// Is `e` a compile-time constant (no game-state dependence)?
pub fn is_constant(b: &Builder, e: ExprId) -> bool {
    !any(&b.prog, e, |_, node| {
        Look::found(match node {
            Expr::Global(_) | Expr::Player(..) => true,
            Expr::Value(v, _) => {
                let tags = catalog().value(*v).tags;
                !tags.has(Tags::CONST) || tags.has(Tags::CTX)
            }
            _ => false,
        })
    })
}

/// Reads that are cheap and whose value cannot change between two adjacent
/// evaluations without an intervening assignment: variable reads, the event
/// player and constants.
pub fn is_stable_read(b: &Builder, e: ExprId) -> bool {
    let sp = b.sp;
    match b.get(e) {
        Expr::Global(_) => true,
        Expr::Player(p, _) => matches!(b.get(*p), Expr::Value(v, _) if *v == sp.event_player),
        Expr::Value(v, a) if a.is_empty() && *v == sp.event_player => true,
        _ => is_constant(b, e),
    }
}

/// Does the block contain a wait (directly or nested)?
pub fn contains_wait(sp: &Special, body: &[Stmt]) -> bool {
    let wait_until = catalog().action_by_ident("wait_until");
    body.iter().any(|s| match s {
        Stmt::Action { id, .. } => {
            *id == sp.wait || Some(*id) == wait_until || *id == sp.call_subroutine
        }
        Stmt::If {
            then, elifs, els, ..
        } => {
            contains_wait(sp, then)
                || elifs.iter().any(|(_, b)| contains_wait(sp, b))
                || els.as_ref().is_some_and(|b| contains_wait(sp, b))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => contains_wait(sp, body),
    })
}

fn num(b: &Builder, e: ExprId) -> Option<f64> {
    match b.get(e) {
        Expr::Num(n) => Some(*n),
        _ => None,
    }
}

fn boolean(b: &Builder, e: ExprId) -> Option<bool> {
    match b.get(e) {
        Expr::Value(v, _) if *v == b.sp.r#true => Some(true),
        Expr::Value(v, _) if *v == b.sp.r#false => Some(false),
        _ => None,
    }
}

/// Is `e` always of the given scalar type? Only a literal, or a value
/// whose catalog result is that type, counts (a variable may hold anything).
fn always(b: &Builder, e: ExprId, base: BaseTy) -> bool {
    match b.get(e) {
        Expr::Num(_) => base == BaseTy::Number,
        Expr::Value(v, _) => {
            let r = catalog().value(*v).ret;
            r.base == base && r.depth == 0
        }
        _ => false,
    }
}

/// Whether `e`, an operand of `Not`, `And` or `Or`, is a Bool: by what it
/// is, or because the type checker proved it (`Program::bools`).
fn bool_operand(b: &Builder, e: ExprId) -> bool {
    always(b, e, BaseTy::Bool) || b.prog.bools.binary_search(&e).is_ok()
}

/// Folds a single expression (used for constants during lowering).
pub fn fold_expr(b: &mut Builder, e: ExprId) -> ExprId {
    fold_expr_with(b, e, Experimental::default())
}

/// Folds a single expression with the given experimental rewrites.
pub fn fold_expr_with(b: &mut Builder, e: ExprId, x: Experimental) -> ExprId {
    let mut memo = FxHashMap::default();
    Folder { memo: &mut memo, x }.fold(b, e)
}

struct Folder<'m> {
    memo: &'m mut FxHashMap<ExprId, ExprId>,
    x: Experimental,
}

/// The magnitude above which the game may hold a number at its ceiling M.
/// The ceiling begins somewhere in (1e8, 1e30]: the products `3e38 * 10`
/// and `3e38` and the number `1e30` all acted as one value, every quotient
/// of two of them 1 and `x > 1e8` true (n-ledger.ow N4, 2026-12-12, game
/// 2.26.0.0), and where it begins is not measured. Folding works with the
/// exact numbers, so it would give `3e38 / 1e30` as 3e8 where the game
/// gives 1, and `2e8 * 10` as 2e9 where the game may give M: no operand and
/// no result above this is folded. 1e8 is the number the measured M is
/// known to exceed, so below it nothing is in doubt.
pub(crate) const CEILING: f64 = 1e8;

/// Applies a binary float operation in both 32- and 64-bit precision and
/// returns the result only if one number literal gives it in both: the
/// game then computes what the folded literal says, whichever precision it
/// uses. Each operand is taken as the game reads its literal (`0.1` is a
/// different number in each precision), and the result must be written in
/// at most 15 significant digits, as OverPy writes numbers.
///
/// With `only32` (experimental `f32-fold`, check A16) the result need only
/// agree in 32-bit precision, the precision check I2 measured: it is the
/// shortest literal the game reads as the 32-bit result.
fn exact(
    only32: bool,
    x: f64,
    y: f64,
    op64: fn(f64, f64) -> f64,
    op32: fn(f32, f32) -> f32,
) -> Option<f64> {
    if x.abs() > CEILING || y.abs() > CEILING {
        return None;
    }
    let (x32, y32) = (as_f32(x)?, as_f32(y)?);
    let r64 = sane(op64(x, y))?;
    if r64.abs() > CEILING {
        return None;
    }
    let r32 = op32(x32, y32);
    // The game flushes a result below the least normal 32-bit number to 0
    // (numerics.ow N5, `num.subnormal`), so a literal of it would not say
    // what the game computes: refuse such results in either precision,
    // and results that underflow to 0 in one of them. Without this, a
    // platform whose `powf` gives exactly 1e-45 folded `1e15 ^ -3`, and
    // then `(1e15 ^ -3) ^ 0` to 1 where the game gives 0.
    let tiny = |r: f64| r != 0.0 && r.abs() < f64::from(f32::MIN_POSITIVE);
    if tiny(r64) || tiny(f64::from(r32)) || ((r32 == 0.0) != (r64 == 0.0)) {
        return None;
    }
    let text = literal(r64);
    if digits(&text) <= 15 && text.parse::<f64>().ok()? == r64 && text.parse::<f32>().ok()? == r32 {
        return Some(r64);
    }
    if !only32 || !r32.is_finite() {
        return None;
    }
    let r = sane(format!("{r32}").parse::<f64>().ok()?)?;
    let text = literal(r);
    (digits(&text) <= 15 && text.parse::<f32>().ok()? == r32).then_some(r)
}

/// Significant digits of a number literal.
fn digits(text: &str) -> usize {
    text.bytes()
        .filter(u8::is_ascii_digit)
        .skip_while(|&d| d == b'0')
        .count()
}

/// The number the game reads for the literal of `n` in 32-bit precision.
fn as_f32(n: f64) -> Option<f32> {
    literal(n).parse().ok()
}

/// `n` as the emitter writes it.
fn literal(n: f64) -> String {
    let mut s = String::new();
    overrust_workshop::emit::write_num(&mut s, n);
    s
}

/// Does evaluating `e` twice possibly give two different values?
pub(crate) fn nondeterministic(b: &Builder, e: ExprId) -> bool {
    any(&b.prog, e, |_, node| {
        Look::found(matches!(node, Expr::Value(v, _)
            if catalog().value(*v).ident.starts_with("random")))
    })
}

/// Workshop number literals: the game rejects over-long numbers; we keep
/// results finite and within the range OSTW/OverPy are known to emit.
fn sane(n: f64) -> Option<f64> {
    (n.is_finite() && n.abs() <= 999_999_999_999_999.0).then_some(n)
}

impl Folder<'_> {
    fn fold(&mut self, b: &mut Builder, e: ExprId) -> ExprId {
        if let Some(&r) = self.memo.get(&e) {
            return r;
        }
        let r = self.fold_uncached(b, e);
        self.memo.insert(e, r);
        r
    }

    /// Folds `e`, which stands where a value of type `slot` goes. An element
    /// taken from a list literal has a declared type, which the game checks
    /// and may refuse there, where the reading of the list has none: then
    /// the reading stays (`while xs[1]`, of a vector; E0536 came of it).
    fn fold_in(&mut self, b: &mut Builder, e: ExprId, slot: Option<Type>) -> ExprId {
        let r = self.fold(b, e);
        let reads = matches!(b.get(e), Expr::Value(v, _) if *v == b.sp.value_in_array || *v == b.sp.first_of);
        if r != e && reads && pair_of(&b.prog, true, slot, r) {
            return e;
        }
        r
    }

    fn fold_cond(&mut self, b: &mut Builder, e: ExprId) -> ExprId {
        self.fold_in(b, e, Some(Type::BOOL))
    }

    fn fold_uncached(&mut self, b: &mut Builder, e: ExprId) -> ExprId {
        let node = b.get(e).clone();
        match node {
            Expr::Player(p, v) => {
                let p2 = self.fold(b, p);
                if p2 == p {
                    e
                } else {
                    b.add(Expr::Player(p2, v))
                }
            }
            Expr::Value(v, args) => {
                let params = &catalog().value(v).params;
                let mut new_args = Vec::with_capacity(args.len());
                for (k, &a) in args.iter().enumerate() {
                    new_args.push(self.fold_in(b, a, param_ty(params, k)));
                }
                let e = if new_args[..] == args[..] {
                    e
                } else {
                    b.value(v, &new_args)
                };
                simplify(b, e, self.x).unwrap_or(e)
            }
            _ => e,
        }
    }
}

/// The components of a constant vector (`Vector(n, n, n)` or a named
/// direction constant).
fn const_vec(b: &Builder, e: ExprId) -> Option<[f64; 3]> {
    let sp = b.sp;
    match b.get(e) {
        Expr::Value(v, args) if *v == sp.vector && args.len() == 3 => {
            Some([num(b, args[0])?, num(b, args[1])?, num(b, args[2])?])
        }
        Expr::Value(v, args) if args.is_empty() => {
            let v = *v;
            [
                (sp.up, [0.0, 1.0, 0.0]),
                (sp.down, [0.0, -1.0, 0.0]),
                (sp.left, [1.0, 0.0, 0.0]),
                (sp.right, [-1.0, 0.0, 0.0]),
                (sp.forward, [0.0, 0.0, 1.0]),
                (sp.backward, [0.0, 0.0, -1.0]),
            ]
            .iter()
            .find(|(c, _)| *c == v)
            .map(|(_, xyz)| *xyz)
        }
        _ => None,
    }
}

/// Folds `vec ± vec`, `vec * num`, `num * vec` and `vec / num` (num ≠ 0)
/// when every operand is constant and every component folds exactly.
fn fold_vector_arith(b: &mut Builder, v: ValueId, args: &[ExprId], x32: bool) -> Option<ExprId> {
    let sp = b.sp;
    if args.len() != 2 || ![sp.add, sp.subtract, sp.multiply, sp.divide].contains(&v) {
        return None;
    }
    let (l, r) = (args[0], args[1]);
    let mut out = [0.0; 3];
    if v == sp.add || v == sp.subtract {
        let (p, q) = (const_vec(b, l)?, const_vec(b, r)?);
        for k in 0..3 {
            out[k] = if v == sp.add {
                exact(x32, p[k], q[k], |a, b| a + b, |a, b| a + b)?
            } else {
                exact(x32, p[k], q[k], |a, b| a - b, |a, b| a - b)?
            };
        }
    } else {
        let (vec, s) = match (const_vec(b, l), num(b, r), num(b, l), const_vec(b, r)) {
            (Some(vec), Some(s), _, _) => (vec, s),
            (_, _, Some(s), Some(vec)) if v == sp.multiply => (vec, s),
            _ => return None,
        };
        for k in 0..3 {
            out[k] = if v == sp.divide {
                if s == 0.0 {
                    return None;
                }
                exact(x32, vec[k], s, |a, b| a / b, |a, b| a / b)?
            } else {
                exact(x32, vec[k], s, |a, b| a * b, |a, b| a * b)?
            };
        }
    }
    // `+ 0.0` turns -0 into 0.
    let comps: Vec<ExprId> = out.iter().map(|&c| b.num(c + 0.0)).collect();
    let e = b.value(sp.vector, &comps);
    let e = simplify(b, e, Experimental::default()).unwrap_or(e);
    // `5 * Up` (4 elements) is cheaper than `Vector(0, 5, 0)` (7): fold
    // only when the constant costs no more than the arithmetic.
    let orig = b.value(v, args);
    let c = overrust_workshop::count::Counter::new(&b.prog);
    (c.expr(e) <= c.expr(orig)).then_some(e)
}

/// One local rewrite step; returns `None` if nothing applies.
/// `_x`: no optimisation here waits for an in-game check at the moment.
fn simplify(b: &mut Builder, e: ExprId, x: Experimental) -> Option<ExprId> {
    let x32 = x.f32_fold;
    let sp = b.sp;
    let Expr::Value(v, args) = b.get(e).clone() else {
        return None;
    };
    let a = |i: usize| args[i];
    let n = |b: &Builder, i: usize| num(b, args[i]);

    if let Some(r) = fold_vector_arith(b, v, &args, x.f32_fold) {
        return Some(r);
    }

    if v == sp.add {
        // x + 0 and 0 + x, for a number x (a vector plus 0 is unmeasured).
        for (i, j) in [(0, 1), (1, 0)] {
            if n(b, i) == Some(0.0) && always(b, a(j), BaseTy::Number) {
                return Some(a(j));
            }
        }
        let (x, y) = (n(b, 0)?, n(b, 1)?);
        return Some(b.num(exact(x32, x, y, |a, b| a + b, |a, b| a + b)?));
    }
    if v == sp.subtract {
        if n(b, 1) == Some(0.0) && always(b, a(0), BaseTy::Number) {
            return Some(a(0));
        }
        let (x, y) = (n(b, 0)?, n(b, 1)?);
        return Some(b.num(exact(x32, x, y, |a, b| a - b, |a, b| a - b)? + 0.0));
    }
    if v == sp.multiply {
        // x * 1 and 1 * x are identities for numbers and vectors; for an
        // array, a player or a string the result is not measured.
        let arith = |b: &Builder, e| always(b, e, BaseTy::Number) || always(b, e, BaseTy::Vector);
        if n(b, 1) == Some(1.0) && arith(b, a(0)) {
            return Some(a(0));
        }
        if n(b, 0) == Some(1.0) && arith(b, a(1)) {
            return Some(a(1));
        }
        let (x, y) = (n(b, 0)?, n(b, 1)?);
        return Some(b.num(exact(x32, x, y, |a, b| a * b, |a, b| a * b)? + 0.0));
    }
    if v == sp.divide {
        if n(b, 1) == Some(1.0)
            && (always(b, a(0), BaseTy::Number) || always(b, a(0), BaseTy::Vector))
        {
            return Some(a(0));
        }
        let (x, y) = (n(b, 0)?, n(b, 1)?);
        if y == 0.0 {
            // Verified in game (check A5).
            return Some(b.num(0.0));
        }
        return Some(b.num(exact(x32, x, y, |a, b| a / b, |a, b| a / b)? + 0.0));
    }
    if v == sp.modulo {
        let (x, y) = (n(b, 0)?, n(b, 1)?);
        if y == 0.0 {
            // Verified in game (check A5).
            return Some(b.num(0.0));
        }
        // The game's modulo truncates like Rust's `%` (`-7 % 3` is -1,
        // measured in game, check I1). A negative divisor is unmeasured.
        if y > 0.0 {
            return Some(b.num(exact(x32, x, y, |a, b| a % b, |a, b| a % b)? + 0.0));
        }
        return None;
    }
    if v == sp.raise_to_power {
        let (x, y) = (n(b, 0)?, n(b, 1)?);
        if x > 0.0 || (x == 0.0 && y > 0.0) {
            return Some(b.num(exact(x32, x, y, f64::powf, f32::powf)?));
        }
        return None;
    }
    if v == sp.abs {
        let x = n(b, 0)?;
        return Some(b.num(exact(x32, x, 0.0, |a, _| a.abs(), |a, _| a.abs())?));
    }
    if v == sp.min || v == sp.max {
        let (x, y) = (n(b, 0)?, n(b, 1)?);
        return Some(b.num(if v == sp.min {
            exact(x32, x, y, f64::min, f32::min)?
        } else {
            exact(x32, x, y, f64::max, f32::max)?
        }));
    }
    if v == sp.not {
        let inner = a(0);
        if let Some(x) = boolean(b, inner) {
            return Some(b.bool(!x));
        }
        match b.get(inner).clone() {
            // !!x == x only when x is a Bool: `!!5` is True, not 5, and
            // Workshop or OverPy input carries any type into `!`.
            Expr::Value(w, iargs) if w == sp.not && bool_operand(b, iargs[0]) => {
                return Some(iargs[0]);
            }
            // !Is Alive(p) == Is Dead(p), and back (check A9, passed in game; also
            // for Null and hero select: f5-alive.ow F5a, F5c, F5d (F5e unexplained),
            // 2026-12-12).
            Expr::Value(w, iargs) if w == sp.is_alive || w == sp.is_dead => {
                let other = if w == sp.is_alive {
                    sp.is_dead
                } else {
                    sp.is_alive
                };
                return Some(b.value(other, &iargs));
            }
            // !(a == b) == (a != b), and vice versa: valid for every type.
            Expr::Value(w, iargs) if w == sp.compare => {
                let op = op_ident(b, iargs[1])?;
                let neg = match op {
                    "Eq" => "Ne",
                    "Ne" => "Eq",
                    _ => return None,
                };
                return Some(b.compare(iargs[0], neg, iargs[2]));
            }
            _ => return None,
        }
    }
    if v == sp.and || v == sp.or {
        let is_and = v == sp.and;
        // `True && x` is `x` and `x || x` is `x` only when `x` is a Bool:
        // whether And and Or give back an operand or a Bool for other
        // values is not measured (check B5), so both readings must agree.
        for (i, j) in [(0, 1), (1, 0)] {
            if let Some(x) = boolean(b, a(i)) {
                // `False && y` is False under both readings; `y && False`
                // would give back a false `y` (say 0) if And returns an
                // operand, so it folds only for a Bool `y`.
                if x != is_and && (i == 0 || bool_operand(b, a(j))) {
                    return Some(b.bool(x));
                }
                if bool_operand(b, a(j)) {
                    return Some(a(j));
                }
            }
        }
        if a(0) == a(1) && !nondeterministic(b, a(0)) && bool_operand(b, a(0)) {
            return Some(a(0));
        }
        return None;
    }
    if v == sp.if_then_else {
        if let Some(c) = boolean(b, a(0)) {
            return Some(if c { a(1) } else { a(2) });
        }
        if a(1) == a(2) && !nondeterministic(b, a(0)) {
            return Some(a(1));
        }
        return None;
    }
    if v == sp.compare {
        let op = op_ident(b, a(1))?;
        if let (Some(x), Some(y)) = (num(b, a(0)), num(b, a(2))) {
            // Numbers beyond the ceiling are one value in the game (`CEILING`).
            if x.abs() > CEILING || y.abs() > CEILING {
                return None;
            }
            // The game compares numbers with a tolerance of unmeasured
            // size: `1 + 0.00001 == 1` is true (check A16, 2026-12-01).
            // Two numbers are folded only when equal, which any tolerance
            // keeps, or far apart: at least 1, and 1% of the larger.
            let far = (x - y).abs() >= 1f64.max(0.01 * x.abs().max(y.abs()));
            if x != y && !far {
                return None;
            }
            fn cmp<T: PartialOrd>(op: &str, x: T, y: T) -> Option<bool> {
                Some(match op {
                    "Eq" => x == y,
                    "Ne" => x != y,
                    "Lt" => x < y,
                    "Le" => x <= y,
                    "Gt" => x > y,
                    "Ge" => x >= y,
                    _ => return None,
                })
            }
            let r64 = cmp(op, x, y)?;
            let r32 = cmp(op, as_f32(x)?, as_f32(y)?)?;
            return (r64 == r32).then(|| b.bool(r64));
        }
        if let (Some(x), Some(y)) = (boolean(b, a(0)), boolean(b, a(2))) {
            return match op {
                "Eq" => Some(b.bool(x == y)),
                "Ne" => Some(b.bool(x != y)),
                _ => None,
            };
        }
        // `p == True` is `p`, and `p == False` is `!p`, for a value that
        // is always a boolean (`Is Dead(...)`, a comparison, ...).
        if let Some(k) = boolean(b, a(2))
            && always(b, a(0), BaseTy::Bool)
            && matches!(op, "Eq" | "Ne")
        {
            if k == (op == "Eq") {
                return Some(a(0));
            }
            let not = sp.not;
            return Some(b.value(not, &[a(0)]));
        }
        return None;
    }
    if v == sp.vector {
        let (x, y, z) = (n(b, 0)?, n(b, 1)?, n(b, 2)?);
        let named = match (x, y, z) {
            (0.0, 1.0, 0.0) => Some(sp.up),
            (0.0, -1.0, 0.0) => Some(sp.down),
            (1.0, 0.0, 0.0) => Some(sp.left),
            (-1.0, 0.0, 0.0) => Some(sp.right),
            (0.0, 0.0, 1.0) => Some(sp.forward),
            (0.0, 0.0, -1.0) => Some(sp.backward),
            _ => None,
        };
        return named.map(|c| b.value0(c));
    }
    if v == sp.value_in_array {
        let arr = a(0);
        let idx = n(b, 1);
        if let (Expr::Value(w, elems), Some(i)) = (b.get(arr).clone(), idx)
            && w == sp.array
            && i.fract() == 0.0
        {
            if i >= 0.0 && (i as usize) < elems.len() {
                return Some(elems[i as usize]);
            }
            // Past the end reads 0: verified in game (check A6). A
            // negative index is unmeasured (array.negative-index), so it
            // is left to the game.
            if i >= 0.0 {
                return Some(b.num(0.0));
            }
        }
        // `x[0]` -> `First Of(x)` (saves the index literal).
        if idx == Some(0.0) {
            let f = sp.first_of;
            return Some(b.value(f, &[arr]));
        }
        return None;
    }
    if v == sp.count_of {
        if let Some(r) = player_count(b, a(0)) {
            return Some(r);
        }
        if let Expr::Value(w, elems) = b.get(a(0)).clone() {
            if w == sp.array {
                return Some(b.num(elems.len() as f64));
            }
            if w == sp.empty_array {
                return Some(b.num(0.0));
            }
        }
        return None;
    }
    None
}

/// `Count Of(list)` for a player list that has a `Number Of` value
/// (check A12, passed in game on 2026-11-29).
fn player_count(b: &mut Builder, list: ExprId) -> Option<ExprId> {
    let Expr::Value(w, args) = b.get(list).clone() else {
        return None;
    };
    let c = catalog();
    let ident = c.value(w).ident;
    let to = match ident {
        "all_players" => "number_of_players",
        "all_living_players" => "number_of_living_players",
        "all_dead_players" => "number_of_dead_players",
        "players_on_hero" => "number_of_heroes",
        _ => return None,
    };
    let id = c.value_by_ident(to)?;
    Some(b.value(id, &args))
}

fn op_ident(b: &Builder, lit: ExprId) -> Option<&'static str> {
    match b.get(lit) {
        Expr::Literal(e, v) if *e == b.sp.operator => {
            Some(catalog().enum_(*e).variants[*v as usize].ident)
        }
        _ => None,
    }
}

// ------------------------------------------------------------ statements

/// Optimises all rules in place.
pub fn optimize(b: &mut Builder, rules: &mut [Rule], x: Experimental) {
    b.prog.bools.sort_unstable();
    b.prog.bools.dedup();
    let mut memo = FxHashMap::default();
    for r in rules.iter_mut() {
        let mut f = Folder { memo: &mut memo, x };
        let mut conds = Vec::with_capacity(r.conditions.len());
        for &c in &r.conditions {
            let c = f.fold(b, c);
            for c in split_and(b, c) {
                match boolean(b, c) {
                    Some(true) => {} // always-true condition: drop it
                    _ => conds.push(condition_form(b, c)),
                }
            }
        }
        r.conditions = conds;
        let actions = std::mem::take(&mut r.actions);
        r.actions = if b.sp.counted_jumps(&actions) {
            // The layout is fixed: fold the arguments, keep every action.
            fold_block(b, &mut f, actions)
        } else {
            opt_block(b, &mut f, actions)
        };
    }
    // `long-strings` (A15): the default pass, or the flag after
    // `--no-opt=long-strings` (see `Experimental::with_passes`).
    if x.long_strings {
        crate::strmerge::merge_strings(b, rules);
    }
}

/// A condition `a && b` is two conditions, `a` and `b`: a rule's
/// conditions must all hold, so this is the same and saves the `And`.
fn split_and(b: &Builder, c: ExprId) -> Vec<ExprId> {
    match b.get(c) {
        Expr::Value(v, args) if *v == b.sp.and => {
            let (x, y) = (args[0], args[1]);
            let mut out = split_and(b, x);
            out.extend(split_and(b, y));
            out
        }
        _ => vec![c],
    }
}

/// `!x` as a condition is cheaper written `x == False`, when `x` is a
/// Bool: for others they differ (`![0]` is False, `[0] == False` True).
pub(crate) fn condition_form(b: &mut Builder, c: ExprId) -> ExprId {
    if let Expr::Value(v, args) = b.get(c).clone()
        && v == b.sp.not
        && bool_operand(b, args[0])
    {
        let f = b.bool(false);
        return b.compare(args[0], "Eq", f);
    }
    c
}

/// Folds every expression of `stmts`, keeping each action where it is.
fn fold_block(b: &mut Builder, f: &mut Folder<'_>, stmts: Vec<Stmt>) -> Vec<Stmt> {
    stmts
        .into_iter()
        .map(|s| match s {
            Stmt::Action {
                id,
                args,
                disabled,
                comment,
                src,
            } => Stmt::Action {
                id,
                args: args.iter().map(|&a| f.fold(b, a)).collect(),
                disabled,
                comment,
                src,
            },
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                src,
            } => Stmt::If {
                cond: f.fold_cond(b, cond),
                then: fold_block(b, f, then),
                elifs: elifs
                    .into_iter()
                    .map(|(c, body)| (f.fold_cond(b, c), fold_block(b, f, body)))
                    .collect(),
                els: els.map(|e| fold_block(b, f, e)),
                src,
            },
            Stmt::While { cond, body, src } => Stmt::While {
                cond: f.fold_cond(b, cond),
                body: fold_block(b, f, body),
                src,
            },
            Stmt::For {
                player,
                var,
                start,
                stop,
                step,
                body,
                src,
            } => Stmt::For {
                player: player.map(|p| f.fold(b, p)),
                var,
                start: f.fold(b, start),
                stop: f.fold(b, stop),
                step: f.fold(b, step),
                body: fold_block(b, f, body),
                src,
            },
        })
        .collect()
}

fn opt_block(b: &mut Builder, f: &mut Folder<'_>, stmts: Vec<Stmt>) -> Vec<Stmt> {
    let mut out = Vec::with_capacity(stmts.len());
    for s in stmts {
        match s {
            Stmt::Action {
                id,
                args,
                disabled,
                comment,
                src,
            } => {
                let args: Box<[ExprId]> = args.iter().map(|&a| f.fold(b, a)).collect();
                let is_abort = id == b.sp.abort && !disabled;
                out.push(Stmt::Action {
                    id,
                    args,
                    disabled,
                    comment,
                    src,
                });
                if is_abort {
                    // Everything after an unconditional abort is dead.
                    break;
                }
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                src,
            } => {
                let mut branches: Vec<(ExprId, Vec<Stmt>)> = Vec::with_capacity(elifs.len() + 1);
                let mut else_b = els.map(|e| opt_block(b, f, e));
                for (c, body) in std::iter::once((cond, then)).chain(elifs) {
                    let c = f.fold_cond(b, c);
                    match boolean(b, c) {
                        Some(false) => continue,
                        Some(true) => {
                            // This branch always runs: it becomes the else.
                            else_b = Some(opt_block(b, f, body));
                            break;
                        }
                        None => branches.push((c, opt_block(b, f, body))),
                    }
                }
                if branches.is_empty() {
                    if let Some(e) = else_b {
                        out.extend(e);
                    }
                    continue;
                }
                // Drop an empty trailing else, and an If with only empty bodies.
                if else_b.as_ref().is_some_and(|e| e.is_empty()) {
                    else_b = None;
                }
                if else_b.is_none() && branches.iter().all(|(_, b)| b.is_empty()) {
                    continue;
                }
                // `if c {} else { B }` -> `if !c { B }` (an Else costs as much
                // as a Not, and the Not often folds into a comparison).
                if branches.len() == 1
                    && branches[0].1.is_empty()
                    && let Some(e) = else_b.take()
                {
                    let not = b.sp.not;
                    let c = b.value(not, &[branches[0].0]);
                    branches[0] = (f.fold_cond(b, c), e);
                }
                // `if !c { A } else { B }` -> `if c { B } else { A }` (saves a Not).
                if branches.len() == 1
                    && let (Expr::Value(v, args), Some(_)) =
                        (b.get(branches[0].0).clone(), else_b.as_ref())
                    && v == b.sp.not
                {
                    let (_, then) = branches.pop().unwrap();
                    let new_then = else_b.take().unwrap();
                    branches.push((args[0], new_then));
                    else_b = Some(then);
                }
                // `if c { abort }` is `Abort If(c)`, and `if c { loop }` is
                // `Loop If(c)`: the same, without the If and End actions.
                if branches.len() == 1
                    && else_b.is_none()
                    && let [
                        Stmt::Action {
                            id,
                            args,
                            disabled: false,
                            comment: None,
                            ..
                        },
                    ] = branches[0].1.as_slice()
                    && args.is_empty()
                    && let Some(cond_id) = if *id == b.sp.abort {
                        Some(b.sp.abort_if)
                    } else if *id == b.sp.r#loop {
                        Some(b.sp.loop_if)
                    } else {
                        None
                    }
                {
                    out.push(Stmt::Action {
                        id: cond_id,
                        args: Box::new([branches[0].0]),
                        disabled: false,
                        comment: None,
                        src,
                    });
                    continue;
                }
                let (cond, then) = branches.remove(0);
                out.push(Stmt::If {
                    cond,
                    then,
                    elifs: branches,
                    els: else_b,
                    src,
                });
            }
            Stmt::While { cond, body, src } => {
                let cond = f.fold_cond(b, cond);
                if boolean(b, cond) == Some(false) {
                    continue;
                }
                let body = opt_block(b, f, body);
                out.push(Stmt::While { cond, body, src });
            }
            Stmt::For {
                player,
                var,
                start,
                stop,
                step,
                body,
                src,
            } => {
                let start = f.fold(b, start);
                let stop = f.fold(b, stop);
                let step = f.fold(b, step);
                let player = player.map(|p| f.fold(b, p));
                let body = opt_block(b, f, body);
                out.push(Stmt::For {
                    player,
                    var,
                    start,
                    stop,
                    step,
                    body,
                    src,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_workshop::emit::{EmitOptions, emit_expr};

    fn show(b: &Builder, e: ExprId) -> String {
        emit_expr(&b.prog, e, EmitOptions::default())
    }

    #[test]
    fn folds_arithmetic_with_workshop_semantics() {
        let mut b = Builder::new();
        let sp = b.sp;
        let (two, three, zero) = (b.num(2.0), b.num(3.0), b.num(0.0));
        let add = b.value(sp.add, &[two, three]);
        {
            let r = fold_expr(&mut b, add);
            assert_eq!(show(&b, r), "5")
        }
        let div0 = b.value(sp.divide, &[two, zero]);
        {
            let r = fold_expr(&mut b, div0);
            assert_eq!(show(&b, r), "0", "verified in game (A5)")
        }
        let m = b.num(-7.0);
        let modneg = b.value(sp.modulo, &[m, three]);
        {
            let r = fold_expr(&mut b, modneg);
            assert_eq!(show(&b, r), "-1", "truncated, as measured in game (I1)");
            let mneg = b.num(-3.0);
            let negdiv = b.value(sp.modulo, &[m, mneg]);
            let r = fold_expr(&mut b, negdiv);
            assert_eq!(
                show(&b, r),
                "(-7) % (-3)",
                "a negative divisor is not folded"
            )
        }
    }

    #[test]
    fn folds_reads_past_the_end_but_not_negative_indices() {
        let mut b = Builder::new();
        let sp = b.sp;
        let (x, y) = (b.num(4.0), b.num(5.0));
        let arr = b.value(sp.array, &[x, y]);
        let (one, seven, minus) = (b.num(1.0), b.num(7.0), b.num(-1.0));
        let inside = b.value(sp.value_in_array, &[arr, one]);
        let r = fold_expr(&mut b, inside);
        assert_eq!(show(&b, r), "5");
        // Check A6: past the end reads 0.
        let past = b.value(sp.value_in_array, &[arr, seven]);
        let r = fold_expr(&mut b, past);
        assert_eq!(show(&b, r), "0");
        // Unmeasured (array.negative-index): left to the game.
        let neg = b.value(sp.value_in_array, &[arr, minus]);
        let r = fold_expr(&mut b, neg);
        assert_ne!(show(&b, r), "0");
        assert!(show(&b, r).contains("-1"), "{}", show(&b, r));
    }

    #[test]
    fn folds_only_when_both_precisions_agree() {
        let mut b = Builder::new();
        let sp = b.sp;
        let (a, c) = (b.num(0.1), b.num(0.2));
        let sum = b.value(sp.add, &[a, c]);
        let r = fold_expr(&mut b, sum);
        assert_eq!(
            show(&b, r),
            "0.1 + 0.2",
            "0.30000000000000004 needs 17 digits"
        );
        // 1 - 0.1 is 0.9 in both precisions, though 0.1 is inexact in each.
        let one = b.num(1.0);
        let diff = b.value(sp.subtract, &[one, a]);
        let r = fold_expr(&mut b, diff);
        assert_eq!(show(&b, r), "0.9");
        let (h, q) = (b.num(0.5), b.num(0.25));
        let sum = b.value(sp.add, &[h, q]);
        let r = fold_expr(&mut b, sum);
        assert_eq!(show(&b, r), "0.75");
        let third = b.num(3.0);
        let div = b.value(sp.divide, &[one, third]);
        let r = fold_expr(&mut b, div);
        assert_eq!(show(&b, r), "1 / 3", "1/3 rounds differently in f32");
        // With f32-fold, the shortest literal of the 32-bit result.
        let x32 = Experimental {
            f32_fold: true,
            ..Experimental::default()
        };
        let r = fold_expr_with(&mut b, div, x32);
        assert_eq!(show(&b, r), "0.33333334");
        let (h, s) = (b.num(0.5), b.num(0.7));
        let d = b.value(sp.divide, &[h, s]);
        let r = fold_expr_with(&mut b, d, x32);
        assert_eq!(show(&b, r), "0.71428573");
        assert_eq!("0.71428573".parse::<f32>(), Ok(0.5f32 / 0.7f32));
        // f32-fold refuses 32-bit subnormal results and underflow to 0:
        // the game gives 1.4e-45 for this, unmeasured.
        let (big, m3) = (b.num(1e15), b.num(-3.0));
        let tiny = b.value(sp.raise_to_power, &[big, m3]);
        let r = fold_expr_with(&mut b, tiny, x32);
        assert_eq!(show(&b, r), "1000000000000000 ^ (-3)");
        let (ten, m40) = (b.num(10.0), b.num(-40.0));
        let sub = b.value(sp.raise_to_power, &[ten, m40]);
        let r = fold_expr_with(&mut b, sub, x32);
        assert_eq!(show(&b, r), "10 ^ (-40)", "1e-40 is subnormal in f32");
        // Nor do the default folds: the game flushes these to 0, whatever
        // the platform's `powf` gives.
        let r = fold_expr(&mut b, tiny);
        assert_eq!(show(&b, r), "1000000000000000 ^ (-3)");
        let (a20, b20) = (b.num(1e-20), b.num(1e-20));
        let flushed = b.value(sp.multiply, &[a20, b20]);
        let r = fold_expr(&mut b, flushed);
        assert_eq!(
            show(&b, r),
            "0.00000000000000000001 * 0.00000000000000000001"
        );
        let zero = b.num(0.0);
        let pow0 = b.value(sp.raise_to_power, &[tiny, zero]);
        let r = fold_expr(&mut b, pow0);
        assert_eq!(
            show(&b, r),
            "(1000000000000000 ^ (-3)) ^ 0",
            "0 ^ 0 is 0 in game"
        );
        // Comparisons fold when both precisions agree, and the numbers are
        // equal or far apart: the game's `==` has a tolerance (check A16).
        let lt = b.compare(a, "Lt", c);
        let r = fold_expr(&mut b, lt);
        assert_eq!(show(&b, r), "0.1 < 0.2", "within a possible tolerance");
        let near = b.num(1.00001);
        let eq = b.compare(one, "Eq", near);
        let r = fold_expr(&mut b, eq);
        assert_eq!(show(&b, r), "1 == 1.00001", "the game says True");
        let eq = b.compare(one, "Eq", one);
        let r = fold_expr(&mut b, eq);
        assert_eq!(show(&b, r), "True");
        let two = b.num(2.0);
        let lt = b.compare(one, "Lt", two);
        let r = fold_expr(&mut b, lt);
        assert_eq!(show(&b, r), "True");
        let ne = b.compare(one, "Ne", two);
        let r = fold_expr(&mut b, ne);
        assert_eq!(show(&b, r), "True");
    }

    #[test]
    fn random_values_are_not_merged() {
        let mut b = Builder::new();
        let sp = b.sp;
        let (lo, hi) = (b.num(0.0), b.num(1.0));
        let r = b.value(sp.random_integer, &[lo, hi]);
        let one = b.num(1.0);
        let c = b.compare(r, "Eq", one);
        let and = b.value(sp.and, &[c, c]);
        let out = fold_expr(&mut b, and);
        assert_eq!(out, and, "`x && x` must keep both random draws");
    }

    #[test]
    fn vectors_become_named_constants() {
        let mut b = Builder::new();
        let sp = b.sp;
        let (z, o) = (b.num(0.0), b.num(1.0));
        let v = b.value(sp.vector, &[z, o, z]);
        {
            let r = fold_expr(&mut b, v);
            assert_eq!(show(&b, r), "Up")
        }
    }

    #[test]
    fn boolean_simplification() {
        let mut b = Builder::new();
        let sp = b.sp;
        let g = b.add(Expr::Global(overrust_workshop::VarIdx(0)));
        let t = b.bool(true);
        // `True && g` is `g` only if `g` is a Bool: what And returns for
        // another operand is not measured (in-game check B5).
        let and = b.value(sp.and, &[t, g]);
        let r = fold_expr(&mut b, and);
        assert_ne!(r, g);
        let one = b.num(1.0);
        let eq = b.compare(g, "Eq", one);
        let and = b.value(sp.and, &[t, eq]);
        let r = fold_expr(&mut b, and);
        assert_eq!(show(&b, r), "Global._ == 1");
        let not = b.value(sp.not, &[eq]);
        let r = fold_expr(&mut b, not);
        assert_eq!(show(&b, r), "Global._ != 1");
    }

    #[test]
    fn index_zero_becomes_first_of() {
        let mut b = Builder::new();
        let sp = b.sp;
        let g = b.add(Expr::Global(overrust_workshop::VarIdx(0)));
        let z = b.num(0.0);
        let via = b.value(sp.value_in_array, &[g, z]);
        {
            let r = fold_expr(&mut b, via);
            assert_eq!(show(&b, r), "First Of(Global._)")
        }
    }
}
