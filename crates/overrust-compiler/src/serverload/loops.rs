//! O6: `For` loops that filter, map, count or test an array become the
//! array values (the default pass `loop-builtins`; `--no-opt=loop-builtins`
//! turns it off).
//!
//! The default form does not use what the first rule sets
//! ([`FirstTick::NotAssumed`]): that the first rule runs before any other
//! in the first tick. E9 saw a later global rule read the value, and
//! `s1-init-order` (2026-12-07) that the global rules' first pass runs
//! before any player is present, so before any player rule. Both are
//! measured now, but the form has not been promoted:
//! `--experimental loop-builtins` adds it ([`FirstTick::Assumed`]).
//!
//! The loop is `For(v, 0, Count Of(A), 1)` (a global variable, or a
//! variable of the event player) whose body reads the array only as
//! `A[v]`, written `x` below, and the statement it builds from comes
//! earlier in the same block, with only assignments to other variables in
//! between:
//!
//! | before | after |
//! |---|---|
//! | `t = []; For: If(c(x)) t += [x]` | `t = Filtered Array(A, c(CAE))` |
//! | `t = []; For: t += [f(x)]` | `t = Mapped Array(A, f(CAE))` |
//! | `t = 0; For: If(c(x)) t += 1` | `t = Count Of(Filtered Array(A, c(CAE)))` |
//! | `t = False; For: If(c(x)) { t = True; [Break] }` | `t = Is True For Any(A, c(CAE))` |
//! | `t = True; For: If(c(x)) { t = False; [Break] }` | `t = Is True For All(A, Not(c(CAE)))` |
//!
//! (`Is True For All(A, p(CAE))` when `c` is `Not(p)`.) The loop variable
//! is then set to its final value, `Count Of(A)`, unless it is a compiler
//! temporary whose value after a loop nothing reads (see [`live_after`]);
//! a loop with a `Break` is rewritten only then, since where it stopped
//! is not reproduced.
//!
//! Why the behaviour is the same:
//!
//! * The loop has no wait and calls nothing: it runs within one tick
//!   without another rule running, as the built-in value does.
//! * `A`, `c` and `f` draw no random value, use no lambda, and read
//!   neither `t` nor `v` (except through `x`); the body writes only `t`.
//!   So `A` and each `c(x)` have the same value in the loop as in the
//!   built-in, `A` is evaluated once either way, and the condition is
//!   tested on the same elements in the same order. `If` and the array
//!   values both take a condition by its truth.
//! * `A` is an array whose elements are not arrays (proved below), so
//!   appending `x` or `f(x)` adds one element (an array would add its
//!   elements), and `Mapped`/`Filtered Array` keep the element order and
//!   duplicates. `f(x)` must itself be a value that is not an array.
//! * Appended values are never a player or an id, the values that can be
//!   Null: the loop appends `Null` with `Append To Array`, the array
//!   values keep it as an element, and whether the two agree is check A27.
//!   Elements of `A` itself (`x`) are taken as they are: a built-in list
//!   of players holds no Null.
//! * The rule has no counted jump (`Skip`), whose layout must not move.
//!
//! Not rewritten (on purpose): searches that keep an index
//! (`Index Of Array Value` compares as `==` does only where that is
//! known), loops with any other statement in the body, loops over an
//! array of unknown type, loops that count down or step by more than 1.
//!
//! An array's type is known for a value whose catalog type is an array
//! of non-array elements (`All Players`, ...), for `Array(..)` of such
//! elements and the array values that keep elements (`Filtered Array`,
//! `Array Slice`, ...), for a variable set to one of these just before
//! the loop, and, with [`FirstTick::Assumed`] only, for a global variable
//! that every write anywhere keeps such an array and that the first rule
//! sets before anything else runs ([`Kinds`]).

use crate::opt::contains_wait;
use overrust_catalog::{BaseTy, ValueId, catalog};
use overrust_syntax::FxHashMap;

type FxHashSet<T> = std::collections::HashSet<T, overrust_syntax::intern::FxBuild>;
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::graph::Memo;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Rule, Stmt, VarIdx, VarScope};

/// Whether a global the first rule sets may be taken to hold that value
/// from the first tick on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstTick {
    /// No: a global is never known to hold an array (it holds 0 until
    /// set). The default pass.
    NotAssumed,
    /// Yes: the first rule runs before any other (`--experimental
    /// loop-builtins`).
    Assumed,
}

/// Rewrites `prog`; returns how many loops changed.
pub fn run(prog: &mut Program, first_tick: FirstTick) -> usize {
    let kinds = Kinds::of(prog, first_tick);
    let live = live_after(prog);
    let mut b = Builder::from_program(std::mem::take(prog));
    let ids = Ids::get();
    let mut rules = std::mem::take(&mut b.prog.rules);
    let mut n = 0;
    for r in &mut rules {
        if b.sp.counted_jumps(&r.actions) {
            continue;
        }
        let mut cx = Cx {
            b: &mut b,
            ids: &ids,
            kinds: &kinds,
            live: &live,
        };
        n += cx.block(&mut r.actions);
    }
    b.prog.rules = rules;
    // A rebuilt condition is not in `Program::bools`: later passes treat
    // it as of unknown type, which only makes them more careful.
    *prog = b.prog;
    n
}

struct Ids {
    count_of: ValueId,
    value_in_array: ValueId,
    empty_array: ValueId,
    filtered: ValueId,
    mapped: ValueId,
    any: ValueId,
    all: ValueId,
    not: ValueId,
    cae: ValueId,
    event_player: ValueId,
    lambdas: [ValueId; 5],
    lambda_ctx: [ValueId; 2],
    /// `(Number Of value, the player list it counts)` (check A12).
    numbers: [(ValueId, ValueId); 4],
}

impl Ids {
    fn get() -> Ids {
        let c = catalog();
        let v = |n: &str| c.must_value(n);
        Ids {
            count_of: v("count_of"),
            value_in_array: v("value_in_array"),
            empty_array: v("empty_array"),
            filtered: v("filtered_array"),
            mapped: v("mapped_array"),
            any: v("is_true_for_any"),
            all: v("is_true_for_all"),
            not: v("not"),
            cae: v("current_array_element"),
            event_player: v("event_player"),
            lambdas: [
                v("filtered_array"),
                v("mapped_array"),
                v("sorted_array"),
                v("is_true_for_all"),
                v("is_true_for_any"),
            ],
            lambda_ctx: [v("current_array_element"), v("current_array_index")],
            numbers: [
                (v("number_of_players"), v("all_players")),
                (v("number_of_living_players"), v("all_living_players")),
                (v("number_of_dead_players"), v("all_dead_players")),
                (v("number_of_heroes"), v("players_on_hero")),
            ],
        }
    }
}

/// A variable: global, or the event player's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Var {
    scope: VarScope,
    idx: u16,
}

/// What the loop builds, and from what.
enum Shape {
    Filter(ExprId),
    Map(ExprId),
    Count(ExprId),
    Any(ExprId, bool),
    All(ExprId, bool),
}

/// The value the target must be set to before the loop.
#[derive(Clone, Copy, PartialEq)]
enum Init {
    Empty,
    Zero,
    False,
    True,
}

struct Cx<'a> {
    b: &'a mut Builder,
    ids: &'a Ids,
    kinds: &'a Kinds,
    live: &'a FxHashSet<Var>,
}

impl Cx<'_> {
    fn block(&mut self, stmts: &mut Vec<Stmt>) -> usize {
        let mut n = 0;
        let mut i = 0;
        while i < stmts.len() {
            match &mut stmts[i] {
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    n += self.block(then);
                    for (_, body) in elifs.iter_mut() {
                        n += self.block(body);
                    }
                    if let Some(e) = els {
                        n += self.block(e);
                    }
                }
                Stmt::While { body, .. } | Stmt::For { body, .. } => n += self.block(body),
                Stmt::Action { .. } => {}
            }
            if let Some((init, new)) = self.rewrite(stmts, i) {
                let k = new.len();
                stmts.splice(i..=i, new);
                stmts.remove(init);
                n += 1;
                i += k - 1;
            } else {
                i += 1;
            }
        }
        n
    }

    /// The loop at `stmts[i]` rewritten: the index of the statement that
    /// set its target before it (to remove), and what replaces the loop.
    fn rewrite(&mut self, stmts: &[Stmt], i: usize) -> Option<(usize, Vec<Stmt>)> {
        let Stmt::For {
            player,
            var,
            start,
            stop,
            step,
            body,
            src,
        } = &stmts[i]
        else {
            return None;
        };
        let b = &self.b.prog;
        if let Some(p) = player
            && !self.is_event_player(*p)
        {
            return None;
        }
        let v = Var {
            scope: if player.is_some() {
                VarScope::Player
            } else {
                VarScope::Global
            },
            idx: var.0,
        };
        if !matches!(b.expr(*start), Expr::Num(n) if *n == 0.0)
            || !matches!(b.expr(*step), Expr::Num(n) if *n == 1.0)
        {
            return None;
        }
        let stop = *stop;
        let a = match b.expr(stop).clone() {
            Expr::Value(c, args) if c == self.ids.count_of && args.len() == 1 => args[0],
            // `Count Of(All Players(t))` as the fold writes it (A12).
            Expr::Value(c, args) => {
                let list = self.ids.numbers.iter().find(|n| n.0 == c)?.1;
                self.b.value(list, &args)
            }
            _ => None?,
        };
        let b = &self.b.prog;
        if !self.pure(a) || reads(b, a).contains(&v) {
            return None;
        }
        let (target, shape) = self.shape(body, a, v)?;
        if target == v || reads(b, a).contains(&target) {
            return None;
        }
        // The elements of `A` are not arrays, and `A` is an array.
        if !self.kinds.scalar_array(b, a) && !self.set_before(stmts, i, a) {
            return None;
        }
        let init = match shape {
            Shape::Filter(_) | Shape::Map(_) => Init::Empty,
            Shape::Count(_) => Init::Zero,
            Shape::Any(..) => Init::False,
            Shape::All(..) => Init::True,
        };
        let at = self.init_before(stmts, i, target, init)?;
        let brk = matches!(shape, Shape::Any(_, true) | Shape::All(_, true));
        let keep_var = self.live.contains(&v) || !temporary(b, v);
        if brk && keep_var {
            return None;
        }
        let src = *src;
        let ids = self.ids;
        let value = {
            let is_x = |b: &Program, e: ExprId| x_of(b, ids, e, a, v);
            let b = &mut *self.b;
            match shape {
                Shape::Filter(c) => {
                    let c = subst(b, ids, c, &is_x);
                    b.value(ids.filtered, &[a, c])
                }
                Shape::Map(f) => {
                    let f = subst(b, ids, f, &is_x);
                    b.value(ids.mapped, &[a, f])
                }
                Shape::Count(c) => {
                    let c = subst(b, ids, c, &is_x);
                    let f = b.value(ids.filtered, &[a, c]);
                    b.value(ids.count_of, &[f])
                }
                Shape::Any(c, _) => {
                    let c = subst(b, ids, c, &is_x);
                    b.value(ids.any, &[a, c])
                }
                Shape::All(c, _) => {
                    let p = match b.get(c).clone() {
                        Expr::Value(n, na) if n == ids.not && na.len() == 1 => {
                            subst(b, ids, na[0], &is_x)
                        }
                        _ => {
                            let c = subst(b, ids, c, &is_x);
                            b.value(ids.not, &[c])
                        }
                    };
                    b.value(ids.all, &[a, p])
                }
            }
        };
        // The substituted value must not read `v` any more.
        if reads(&self.b.prog, value).contains(&v) {
            return None;
        }
        let mut new = vec![self.set(target, value, src)];
        if keep_var {
            // The loop stops when `v` reaches the count.
            new.push(self.set(v, stop, src));
        }
        Some((at, new))
    }

    fn is_event_player(&self, e: ExprId) -> bool {
        matches!(self.b.prog.expr(e), Expr::Value(v, a) if *v == self.ids.event_player && a.is_empty())
    }

    /// Draws no random value and uses no lambda or lambda element.
    fn pure(&self, e: ExprId) -> bool {
        !crate::hoist::is_random(&self.b.prog, e) && self.no_lambda(e, &mut Memo::default())
    }

    fn no_lambda(&self, e: ExprId, been: &mut Memo<ExprId>) -> bool {
        // One found before ended the walk.
        if !been.enter(e) {
            return true;
        }
        match self.b.prog.expr(e) {
            Expr::Value(v, args) => {
                !self.ids.lambdas.contains(v)
                    && !self.ids.lambda_ctx.contains(v)
                    && args.iter().all(|&a| self.no_lambda(a, been))
            }
            Expr::Player(p, _) => self.no_lambda(*p, been),
            _ => true,
        }
    }

    /// The variable the body builds and how, if the body is one of the
    /// shapes.
    fn shape(&self, body: &[Stmt], a: ExprId, v: Var) -> Option<(Var, Shape)> {
        let b = &self.b.prog;
        let sp = Special::get();
        let ok = |t: Var, e: ExprId| -> bool {
            // `e` reads `v` only through `x`, and never the target.
            let r = reads_outside_x(b, self.ids, e, a, v);
            self.pure(e) && !r.contains(&v) && !r.contains(&t)
        };
        if let [Stmt::Action { .. }] = body {
            let (t, op, e) = self.modify(&body[0])?;
            if op != "AppendToArray" || !ok(t, e) || !self.kinds.scalar_with_x(b, self.ids, e, a, v)
            {
                return None;
            }
            return Some((t, Shape::Map(e)));
        }
        let [
            Stmt::If {
                cond,
                then,
                elifs,
                els: None,
                ..
            },
        ] = body
        else {
            return None;
        };
        if !elifs.is_empty() {
            return None;
        }
        let c = *cond;
        let (first, brk) = match &then[..] {
            [s] => (s, false),
            [
                s,
                Stmt::Action {
                    id,
                    args,
                    disabled: false,
                    ..
                },
            ] if *id == sp.r#break && args.is_empty() => (s, true),
            _ => return None,
        };
        if let Some((t, op, e)) = self.modify(first) {
            if !ok(t, c) || brk {
                return None;
            }
            return match op {
                "AppendToArray" if x_of(b, self.ids, e, a, v) => Some((t, Shape::Filter(c))),
                "Add" if matches!(b.expr(e), Expr::Num(n) if *n == 1.0) => {
                    Some((t, Shape::Count(c)))
                }
                _ => None,
            };
        }
        let (t, value) = self.set_of(first)?;
        if !ok(t, c) {
            return None;
        }
        match b.expr(value) {
            Expr::Value(w, x) if x.is_empty() && *w == sp.r#true => Some((t, Shape::Any(c, brk))),
            Expr::Value(w, x) if x.is_empty() && *w == sp.r#false => Some((t, Shape::All(c, brk))),
            _ => None,
        }
    }

    /// `(variable, operation, value)` of an enabled `Modify ... Variable`
    /// of a global or the event player's variable.
    fn modify(&self, s: &Stmt) -> Option<(Var, &'static str, ExprId)> {
        let Stmt::Action {
            id,
            args,
            disabled: false,
            ..
        } = s
        else {
            return None;
        };
        let sp = Special::get();
        let rest = if *id == sp.modify_global_var {
            &args[..]
        } else if *id == sp.modify_player_var && args.len() == 4 && self.is_event_player(args[0]) {
            &args[1..]
        } else {
            return None;
        };
        let [var, op, value] = rest else {
            return None;
        };
        let t = self.var_ref(*var)?;
        let Expr::Literal(e, k) = self.b.prog.expr(*op) else {
            return None;
        };
        if *e != sp.operation {
            return None;
        }
        Some((
            t,
            catalog().enum_(*e).variants[usize::from(*k)].ident,
            *value,
        ))
    }

    /// `(variable, value)` of an enabled `Set ... Variable` of a global or
    /// the event player's variable.
    fn set_of(&self, s: &Stmt) -> Option<(Var, ExprId)> {
        let Stmt::Action {
            id,
            args,
            disabled: false,
            ..
        } = s
        else {
            return None;
        };
        let sp = Special::get();
        let rest = if *id == sp.set_global_var {
            &args[..]
        } else if *id == sp.set_player_var && args.len() == 3 && self.is_event_player(args[0]) {
            &args[1..]
        } else {
            return None;
        };
        let [var, value] = rest else {
            return None;
        };
        Some((self.var_ref(*var)?, *value))
    }

    fn var_ref(&self, e: ExprId) -> Option<Var> {
        match self.b.prog.expr(e) {
            Expr::VarRef(scope, i) => Some(Var {
                scope: *scope,
                idx: i.0,
            }),
            _ => None,
        }
    }

    /// The statements between `stmts[j]` and the loop at `i` that may be
    /// stepped over: assignments to variables other than `t` that do not
    /// read it. Gives the index of the nearest statement that is not one.
    fn back(&self, stmts: &[Stmt], i: usize, t: Var) -> Option<usize> {
        let b = &self.b.prog;
        (0..i).rev().find(|&j| {
            let s = &stmts[j];
            if matches!(s, Stmt::Action { disabled: true, .. }) {
                return false;
            }
            let w = self
                .set_of(s)
                .map(|(w, _)| w)
                .or_else(|| self.modify(s).map(|(w, _, _)| w));
            let Some(w) = w else {
                return true;
            };
            let Stmt::Action { args, .. } = s else {
                return true;
            };
            w == t
                || args
                    .iter()
                    .any(|&e| !matches!(b.expr(e), Expr::VarRef(..)) && reads(b, e).contains(&t))
        })
    }

    /// Index of `t = init` just before the loop at `i`.
    fn init_before(&self, stmts: &[Stmt], i: usize, t: Var, init: Init) -> Option<usize> {
        let j = self.back(stmts, i, t)?;
        let (w, value) = self.set_of(&stmts[j])?;
        let b = &self.b.prog;
        let sp = Special::get();
        let is = match (init, b.expr(value)) {
            (Init::Empty, Expr::Value(v, a)) => *v == self.ids.empty_array && a.is_empty(),
            (Init::Zero, Expr::Num(n)) => *n == 0.0,
            (Init::False, Expr::Value(v, a)) => *v == sp.r#false && a.is_empty(),
            (Init::True, Expr::Value(v, a)) => *v == sp.r#true && a.is_empty(),
            _ => false,
        };
        (w == t && is).then_some(j)
    }

    /// Is `a` a variable that a statement just before the loop at `i`
    /// set to an array of non-array elements?
    fn set_before(&self, stmts: &[Stmt], i: usize, a: ExprId) -> bool {
        let b = &self.b.prog;
        let t = match b.expr(a) {
            Expr::Global(g) => Var {
                scope: VarScope::Global,
                idx: g.0,
            },
            Expr::Player(p, g) if self.is_event_player(*p) => Var {
                scope: VarScope::Player,
                idx: g.0,
            },
            _ => return false,
        };
        let Some(j) = self.back(stmts, i, t) else {
            return false;
        };
        matches!(self.set_of(&stmts[j]), Some((w, e)) if w == t && self.kinds.scalar_array(b, e))
    }

    fn set(&mut self, t: Var, value: ExprId, src: overrust_workshop::ir::Src) -> Stmt {
        let b = &mut *self.b;
        let r = b.add(Expr::VarRef(t.scope, VarIdx(t.idx)));
        let (id, args) = match t.scope {
            VarScope::Global => (b.sp.set_global_var, vec![r, value]),
            VarScope::Player => {
                let ep = b.value0(self.ids.event_player);
                (b.sp.set_player_var, vec![ep, r, value])
            }
        };
        Stmt::Action {
            id,
            args: args.into(),
            disabled: false,
            comment: None,
            src,
        }
    }
}

/// Is `e` the loop's element `A[v]`?
fn x_of(b: &Program, ids: &Ids, e: ExprId, a: ExprId, v: Var) -> bool {
    match b.expr(e) {
        Expr::Value(w, args) if *w == ids.value_in_array && args.len() == 2 => {
            same(b, args[0], a) && is_var(b, ids, args[1], v)
        }
        _ => false,
    }
}

/// Is `e` a read of the loop variable `v`?
fn is_var(b: &Program, ids: &Ids, e: ExprId, v: Var) -> bool {
    match (b.expr(e), v.scope) {
        (Expr::Global(g), VarScope::Global) => g.0 == v.idx,
        (Expr::Player(p, g), VarScope::Player) => {
            g.0 == v.idx
                && matches!(b.expr(*p), Expr::Value(w, a) if *w == ids.event_player && a.is_empty())
        }
        _ => false,
    }
}

/// Structural equality.
fn same(b: &Program, x: ExprId, y: ExprId) -> bool {
    if x == y {
        return true;
    }
    match (b.expr(x), b.expr(y)) {
        (Expr::Value(v, a), Expr::Value(w, c)) => {
            v == w && a.len() == c.len() && a.iter().zip(c.iter()).all(|(&p, &q)| same(b, p, q))
        }
        (Expr::Player(p, v), Expr::Player(q, w)) => v == w && same(b, *p, *q),
        (l, r) => l == r,
    }
}

/// `e` with every `A[v]` replaced by `Current Array Element`.
fn subst(b: &mut Builder, ids: &Ids, e: ExprId, is_x: &dyn Fn(&Program, ExprId) -> bool) -> ExprId {
    subst_in(b, ids, e, is_x, &mut Memo::default())
}

fn subst_in(
    b: &mut Builder,
    ids: &Ids,
    e: ExprId,
    is_x: &dyn Fn(&Program, ExprId) -> bool,
    done: &mut Memo<ExprId, ExprId>,
) -> ExprId {
    if is_x(&b.prog, e) {
        return b.value0(ids.cae);
    }
    if let Some(x) = done.get(e) {
        return x;
    }
    let new = match b.get(e).clone() {
        Expr::Value(v, args) => {
            let new: Vec<ExprId> = args
                .iter()
                .map(|&a| subst_in(b, ids, a, is_x, done))
                .collect();
            if new[..] == args[..] {
                e
            } else {
                b.value(v, &new)
            }
        }
        Expr::Player(p, v) => {
            let np = subst_in(b, ids, p, is_x, done);
            if np == p {
                e
            } else {
                b.add(Expr::Player(np, v))
            }
        }
        _ => e,
    };
    done.keep(e, new)
}

/// The variables `e` reads (a bare variable name inside a value, as in
/// `Global Variable(x)`, counts as a read).
fn reads(b: &Program, e: ExprId) -> Vec<Var> {
    let mut out = Vec::new();
    collect_reads(b, e, &mut out, &|_| false, &mut Memo::default());
    out
}

/// The variables `e` reads outside its occurrences of `A[v]`.
fn reads_outside_x(b: &Program, ids: &Ids, e: ExprId, a: ExprId, v: Var) -> Vec<Var> {
    let mut out = Vec::new();
    collect_reads(
        b,
        e,
        &mut out,
        &|x| x_of(b, ids, x, a, v),
        &mut Memo::default(),
    );
    out
}

fn collect_reads(
    b: &Program,
    e: ExprId,
    out: &mut Vec<Var>,
    skip: &dyn Fn(ExprId) -> bool,
    been: &mut Memo<ExprId>,
) {
    if !been.enter(e) {
        return;
    }
    if skip(e) {
        // `A[v]` itself still reads what `A` reads.
        if let Expr::Value(_, args) = b.expr(e) {
            collect_reads(b, args[0], out, skip, been);
        }
        return;
    }
    match b.expr(e) {
        Expr::Global(g) => out.push(Var {
            scope: VarScope::Global,
            idx: g.0,
        }),
        Expr::Player(p, g) => {
            out.push(Var {
                scope: VarScope::Player,
                idx: g.0,
            });
            collect_reads(b, *p, out, skip, been);
        }
        Expr::VarRef(scope, g) => out.push(Var {
            scope: *scope,
            idx: g.0,
        }),
        Expr::Value(_, args) => args
            .iter()
            .for_each(|&a| collect_reads(b, a, out, skip, been)),
        _ => {}
    }
}

/// Is `v` a compiler temporary (`_tmp3`, `__i`), whose final value is not
/// behaviour (`sim::compare` does not compare it)?
fn temporary(b: &Program, v: Var) -> bool {
    let names = match v.scope {
        VarScope::Global => &b.global_names,
        VarScope::Player => &b.player_names,
    };
    let Some(Some(n)) = names.get(usize::from(v.idx)) else {
        return false;
    };
    n.starts_with("__")
        || n.strip_prefix("_tmp")
            .is_some_and(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()))
}

/// Variables whose value after a `For` loop over them may be read: every
/// variable read somewhere other than inside the body of a `For` over it
/// that has no wait (where the `For` has just set it, and no other rule
/// can run before the read). Writes that also read (`Modify`, `At
/// Index`, chases) are reads.
fn live_after(p: &Program) -> FxHashSet<Var> {
    let sp = Special::get();
    let b = p;
    let mut live = FxHashSet::default();
    for r in &p.rules {
        for &c in &r.conditions {
            live.extend(reads(b, c));
        }
        live_block(b, sp, &r.actions, &mut Vec::new(), &mut live);
    }
    live
}

fn live_block(
    b: &Program,
    sp: &Special,
    stmts: &[Stmt],
    covered: &mut Vec<Var>,
    live: &mut FxHashSet<Var>,
) {
    let note = |e: ExprId, covered: &Vec<Var>, live: &mut FxHashSet<Var>| {
        for v in reads(b, e) {
            if !covered.contains(&v) {
                live.insert(v);
            }
        }
    };
    for s in stmts {
        match s {
            Stmt::Action { id, args, .. } => {
                // The variable a plain `Set` writes is not read.
                let skip = if *id == sp.set_global_var {
                    Some(0)
                } else if *id == sp.set_player_var {
                    Some(1)
                } else {
                    None
                };
                for (k, &a) in args.iter().enumerate() {
                    if Some(k) != skip {
                        note(a, covered, live);
                    }
                }
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                note(*cond, covered, live);
                live_block(b, sp, then, covered, live);
                for (c, body) in elifs {
                    note(*c, covered, live);
                    live_block(b, sp, body, covered, live);
                }
                if let Some(e) = els {
                    live_block(b, sp, e, covered, live);
                }
            }
            Stmt::While { cond, body, .. } => {
                note(*cond, covered, live);
                live_block(b, sp, body, covered, live);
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
                for e in player.iter().chain([start, stop, step]) {
                    note(*e, covered, live);
                }
                let v = Var {
                    scope: if player.is_some() {
                        VarScope::Player
                    } else {
                        VarScope::Global
                    },
                    idx: var.0,
                };
                let pushed = !contains_wait(sp, body);
                if pushed {
                    covered.push(v);
                }
                live_block(b, sp, body, covered, live);
                if pushed {
                    covered.pop();
                }
            }
        }
    }
}

/// What every global variable is known to hold, by a greatest fixpoint
/// over every write in the program: a non-array value, an array of them,
/// or not known.
///
/// A variable no write sets holds 0 throughout. A variable can be known
/// to hold an array only if the first rule (an enabled `Ongoing -
/// Global` rule with no condition) sets it in its first actions, before
/// any other statement: before that it holds 0, which is not an array,
/// and no other rule runs earlier.
struct Kinds {
    /// `(may be a non-array value, may be an array of them)` per global.
    globals: FxHashMap<u16, (bool, bool)>,
}

enum Write {
    Set(ExprId),
    Arith(ExprId),
    Append(ExprId),
    Remove,
    SetAt(ExprId),
    Count,
    Other,
}

impl Kinds {
    fn of(p: &Program, first_tick: FirstTick) -> Kinds {
        let b = p;
        let sp = Special::get();
        let mut writes: Vec<(u16, Write)> = Vec::new();
        for r in &p.rules {
            collect_writes(b, sp, &r.actions, &mut writes);
        }
        // Without the first-tick assumption no global may start as an
        // array: each holds 0 until a write, whichever rule runs first.
        let first = match first_tick {
            FirstTick::Assumed => first_sets(b, sp, p),
            FirstTick::NotAssumed => FxHashSet::default(),
        };
        let mut k = Kinds {
            globals: FxHashMap::default(),
        };
        for (g, _) in &writes {
            k.globals.insert(*g, (true, first.contains(g)));
        }
        loop {
            let mut next = k.globals.clone();
            for (g, w) in &writes {
                let allowed = match w {
                    Write::Set(e) => (k.scalar(b, *e), k.scalar_array(b, *e)),
                    Write::Arith(e) => (k.scalar(b, *e), false),
                    Write::Append(e) => (false, k.scalar(b, *e) || k.scalar_array(b, *e)),
                    Write::Remove => (false, true),
                    Write::SetAt(e) => (false, k.scalar(b, *e)),
                    Write::Count => (true, false),
                    Write::Other => (false, false),
                };
                let c = next.entry(*g).or_insert((true, true));
                c.0 &= allowed.0;
                c.1 &= allowed.1;
            }
            if next == k.globals {
                return k;
            }
            k.globals = next;
        }
    }

    fn global(&self, g: u16) -> (bool, bool) {
        // Never written: 0 throughout.
        self.globals.get(&g).copied().unwrap_or((true, false))
    }

    /// Is `e` never an array?
    fn scalar(&self, b: &Program, e: ExprId) -> bool {
        self.scalar_ctx(b, e, &|_| false, &mut Memo::default())
    }

    /// Is `e` never an array, given that `A[v]` (the loop's element of an
    /// array of non-arrays) is not one?
    fn scalar_with_x(&self, b: &Program, ids: &Ids, e: ExprId, a: ExprId, v: Var) -> bool {
        self.scalar_ctx(b, e, &|x| x_of(b, ids, x, a, v), &mut Memo::default())
    }

    fn scalar_ctx(
        &self,
        b: &Program,
        e: ExprId,
        known: &dyn Fn(ExprId) -> bool,
        found: &mut Memo<ExprId, bool>,
    ) -> bool {
        if known(e) {
            return true;
        }
        if let Some(x) = found.get(e) {
            return x;
        }
        let x = match b.expr(e) {
            Expr::Num(_) | Expr::Literal(..) => true,
            Expr::Global(g) => self.global(g.0).0 && !self.global(g.0).1,
            Expr::Value(v, args) => {
                let f = catalog().value(*v);
                match f.ident {
                    "value_in_array" | "first_of" | "last_of" => self.scalar_array(b, args[0]),
                    "if_then_else" => {
                        args.len() == 3
                            && self.scalar_ctx(b, args[1], known, found)
                            && self.scalar_ctx(b, args[2], known, found)
                    }
                    "evaluate_once" | "update_every_frame" => {
                        args.len() == 1 && self.scalar_ctx(b, args[0], known, found)
                    }
                    "add" | "subtract" | "multiply" | "divide" | "modulo" | "raise_to_power"
                    | "min" | "max" | "abs" => {
                        args.iter().all(|&a| self.scalar_ctx(b, a, known, found))
                    }
                    // A player or an id can be Null (`Closest Player To` with
                    // no player, `Last Created Entity` before any): whether
                    // appending Null adds an element as `Mapped Array` keeps
                    // one is check A27, so such values are left alone.
                    _ => {
                        f.ret.depth == 0
                            && !matches!(
                                f.ret.base,
                                BaseTy::Any
                                    | BaseTy::Players
                                    | BaseTy::Void
                                    | BaseTy::Var
                                    | BaseTy::Player
                                    | BaseTy::EntityId
                                    | BaseTy::TextId
                                    | BaseTy::DamageModId
                                    | BaseTy::HealModId
                                    | BaseTy::HealOverTimeId
                                    | BaseTy::DamageOverTimeId
                                    | BaseTy::HealthPoolId
                            )
                    }
                }
            }
            _ => false,
        };
        found.keep(e, x)
    }

    /// Is `e` always an array whose elements are not arrays?
    fn scalar_array(&self, b: &Program, e: ExprId) -> bool {
        match b.expr(e) {
            Expr::Global(g) => self.global(g.0).1 && !self.global(g.0).0,
            Expr::Value(v, args) => {
                let f = catalog().value(*v);
                match f.ident {
                    "empty_array" => true,
                    "array" => args.iter().all(|&a| self.scalar(b, a)),
                    "filtered_array" | "sorted_array" | "array_slice" | "remove_from_array"
                    | "randomized_array" => !args.is_empty() && self.scalar_array(b, args[0]),
                    "append_to_array" => {
                        args.len() == 2
                            && self.scalar_array(b, args[0])
                            && (self.scalar(b, args[1]) || self.scalar_array(b, args[1]))
                    }
                    _ => f.ret.depth == 1 && f.ret.base != BaseTy::Any,
                }
            }
            _ => false,
        }
    }
}

fn collect_writes(b: &Program, sp: &Special, stmts: &[Stmt], out: &mut Vec<(u16, Write)>) {
    for s in stmts {
        match s {
            Stmt::Action { id, args, .. } => {
                for (k, &a) in args.iter().enumerate() {
                    let Expr::VarRef(VarScope::Global, g) = b.expr(a) else {
                        continue;
                    };
                    let w = if *id == sp.set_global_var && k == 0 && args.len() == 2 {
                        Write::Set(args[1])
                    } else if *id == sp.modify_global_var && k == 0 && args.len() == 3 {
                        let op = match b.expr(args[1]) {
                            Expr::Literal(e, v) if *e == sp.operation => {
                                catalog().enum_(*e).variants[usize::from(*v)].ident
                            }
                            _ => "",
                        };
                        match op {
                            "AppendToArray" => Write::Append(args[2]),
                            "RemoveFromArrayByValue" | "RemoveFromArrayByIndex" => Write::Remove,
                            "" => Write::Other,
                            _ => Write::Arith(args[2]),
                        }
                    } else if *id == sp.set_global_var_at_index && k == 0 && args.len() == 3 {
                        Write::SetAt(args[2])
                    } else {
                        Write::Other
                    };
                    out.push((g.0, w));
                }
            }
            Stmt::If {
                then, elifs, els, ..
            } => {
                collect_writes(b, sp, then, out);
                for (_, body) in elifs {
                    collect_writes(b, sp, body, out);
                }
                if let Some(e) = els {
                    collect_writes(b, sp, e, out);
                }
            }
            Stmt::While { body, .. } => collect_writes(b, sp, body, out),
            Stmt::For {
                player, var, body, ..
            } => {
                if player.is_none() {
                    out.push((var.0, Write::Count));
                }
                collect_writes(b, sp, body, out);
            }
        }
    }
}

/// Globals the first rule sets before anything else happens.
fn first_sets(b: &Program, sp: &Special, p: &Program) -> FxHashSet<u16> {
    let mut out = FxHashSet::default();
    let Some(r) = p
        .rules
        .iter()
        .find(|r| !matches!(r.event, EventHeader::Subroutine(_)))
    else {
        return out;
    };
    if !first_rule(r) {
        return out;
    }
    for s in &r.actions {
        match s {
            Stmt::Action {
                id,
                args,
                disabled: false,
                ..
            } if *id == sp.set_global_var && args.len() == 2 => {
                if let Expr::VarRef(VarScope::Global, g) = b.expr(args[0]) {
                    out.insert(g.0);
                }
            }
            _ => break,
        }
    }
    out
}

fn first_rule(r: &Rule) -> bool {
    let global = catalog().event_by_ident("ongoing_global");
    !r.disabled
        && r.conditions.is_empty()
        && matches!(r.event, EventHeader::Global(e) if Some(e) == global)
}

#[cfg(test)]
mod tests {
    use crate::experimental::Experimental;
    use crate::{Options, compile_str};

    /// `on`: `--experimental loop-builtins` (the full form); off: no
    /// `loop-builtins` at all.
    fn build(src: &str, on: bool) -> String {
        let opts = Options {
            experimental: Experimental {
                loop_builtins: on,
                ..Default::default()
            },
            passes: crate::passes::Passes::default().without("loop-builtins"),
            ..Default::default()
        };
        compile_str("t.ovr", src, opts).0.output.expect("compiles")
    }

    const HEAD: &str = "global nums: [Number] = [3, 1, 4];\nglobal acc: [Number] = [];\nglobal ps: [Player] = [];\nglobal n: Number = 0;\nglobal found: Bool = false;\n";

    fn prog(body: &str) -> String {
        format!("{HEAD}rule \"r\" {{\n{body}\n}}\n")
    }

    #[test]
    fn each_shape_becomes_its_value() {
        for (body, want) in [
            (
                "acc = []; for x in nums { if x > 2 { acc.push(x); } }",
                "Filtered Array(Global.nums",
            ),
            (
                "acc = []; for x in nums { acc.push(x * 2); }",
                "Mapped Array(Global.nums",
            ),
            (
                "n = 0; for x in nums { if x > 2 { n += 1; } }",
                "Count Of(Filtered Array(Global.nums",
            ),
            (
                "found = false; for x in nums { if x > 2 { found = true; } }",
                "Is True For Any(Global.nums",
            ),
            (
                "found = false; for x in nums { if x > 2 { found = true; break; } }",
                "Is True For Any(Global.nums",
            ),
            (
                "found = true; for x in nums { if x > 2 { found = false; } }",
                "Is True For All(Global.nums",
            ),
            (
                "ps = []; for p in all_players(Team::AllTeams) { if is_alive(p) { ps.push(p); } }",
                "Filtered Array(",
            ),
        ] {
            let out = build(&prog(body), true);
            assert!(out.contains(want), "{body}:\n{out}");
            assert!(!out.contains("For Global Variable"), "{body}:\n{out}");
        }
    }

    #[test]
    fn near_misses_keep_their_loop() {
        for body in [
            // A wait in the loop.
            "n = 0; for x in nums { if x > 2 { n += 1; } wait(0.016); }",
            // The array changes in the loop.
            "acc = []; for x in nums { if x > 1 { acc.push(x); nums.push(x - 1); } }",
            // A random condition.
            "n = 0; for x in nums { if random_integer(0, 1) == 1 { n += 1; } }",
            // The condition reads what the loop builds.
            "acc = []; for x in nums { if !acc.contains(x) { acc.push(x); } }",
            // No initial value just before.
            "for x in nums { if x > 2 { acc.push(x); } }",
            "n = 1; for x in nums { if x > 2 { n += 1; } }",
            // Another statement in the body.
            "n = 0; for x in nums { if x > 2 { n += 1; small_message(all_players(Team::AllTeams), \"x\"); } }",
            // An index-keeping search.
            "n = -1; for i in 0..nums.len() { if nums[i] == 4 { n = i; break; } }",
        ] {
            let src = prog(body);
            assert_eq!(build(&src, true), build(&src, false), "{body}");
        }
    }

    #[test]
    fn arrays_of_arrays_are_not_filtered() {
        // Appending a row adds its elements: a filter would keep rows.
        let src = "global grid: [[Number]] = [];\nglobal acc: [Number] = [];\nrule \"r\" {\n    grid = [[1, 2], [3]];\n    acc = [];\n    for row in grid {\n        if row.len() > 1 {\n            acc.push(row);\n        }\n    }\n}\n";
        let src = src.replace("acc.push(row)", "acc.push(row[0])");
        let out = build(&src, true);
        assert!(out.contains("For Global Variable"), "{out}");
    }
}
