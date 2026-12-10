//! Constant tables (Phase II B6, `--experimental const-tables`).
//!
//! A `const` array is lowered once and its value written wherever the
//! constant is used: `const PRICES = [10, 25, 40, 60]` read in five rules
//! is pasted five times. The expressions are hash-consed, so every copy of
//! one constant array (or of an equal array literal) is one node.
//!
//! This pass sets such an array once, in a global variable of its own, at
//! the start of the globals' initialisation rule, and reads the variable
//! wherever the array was written. A table is made only when the whole
//! program then counts fewer elements once hoisting has run (hoisting
//! shares an array read twice in a rule on its own), one table at a time,
//! the largest saving first. `optimize_ir` then compares the finished
//! programs with and without the tables and keeps the smaller, so the flag
//! never makes the output larger.
//!
//! Why the variable holds the value wherever it is read: the
//! initialisation rule is the first rule of the program and is an
//! `Ongoing - Global` rule with no condition and no wait, so its actions
//! run before any other rule's in the first tick (global rules run in list
//! order, E9; the global rules' first pass runs before any player is
//! present, `s1-init-order`, 2026-12-07); the variable is never written
//! anywhere else. The same assumption already carries every `global x =
//! ...` initialiser. It stays a flag until a check in `verify/` passes in
//! game with the flag on.

use overrust_syntax::FxHashMap;
use overrust_workshop::count::{Counter, count};
use overrust_workshop::{EventHeader, Program, Rule, Src};
use overrust_workshop::{Expr, ExprId, Special, Stmt, VarIdx, VarScope};

/// Name of the rule `lower` writes the globals' initialisers into.
pub const INIT_RULE: &str = "OverRust: initialize globals";

/// Global variables left free for the temporaries of later passes
/// (hoisting takes up to eight).
const RESERVE: usize = 8;

/// At most this many tables are tried, the largest candidates first; each
/// try counts the whole program.
const MAX_TRIES: usize = 32;

/// Whether `e` is a value the game computes the same everywhere: numbers,
/// literals, text and catalog values without context, of such arguments.
fn is_constant(p: &Program, e: ExprId, memo: &mut FxHashMap<ExprId, bool>) -> bool {
    if let Some(&k) = memo.get(&e) {
        return k;
    }
    let k = match p.expr(e) {
        Expr::Num(_) | Expr::Literal(..) | Expr::Text(_) => true,
        Expr::Global(_) | Expr::Player(..) | Expr::VarRef(..) | Expr::SubRef(_) => false,
        Expr::Value(v, args) => {
            let f = overrust_catalog::catalog().value(*v);
            f.tags.has(overrust_catalog::Tags::CONST)
                && !f.tags.has(overrust_catalog::Tags::CTX)
                && args.iter().all(|&a| is_constant(p, a, memo))
        }
    };
    memo.insert(e, k);
    k
}

/// Counts the constant `Array(..)` values of `e` that are not inside
/// another one. The arguments of a value whose arguments must be written as
/// literals (the Workshop settings) are never searched: the game refused
/// `Workshop Setting Combo` with its options in a variable ("The Options
/// parameter of Workshop Setting Combo value must be set to a non-empty
/// Array of Custom Strings", const-tables sitting of 2026-12-10, U3).
/// Hoisting skips them for the same reason.
fn tables_in(
    p: &Program,
    e: ExprId,
    memo: &mut FxHashMap<ExprId, bool>,
    uses: &mut FxHashMap<ExprId, u32>,
) {
    let array = Special::get().array;
    match p.expr(e) {
        Expr::Value(v, _)
            if overrust_catalog::catalog()
                .value(*v)
                .tags
                .has(overrust_catalog::Tags::LITERAL) => {}
        Expr::Value(v, args) => {
            if *v == array && !args.is_empty() && is_constant(p, e, memo) {
                *uses.entry(e).or_default() += 1;
                return;
            }
            for &a in args.iter() {
                tables_in(p, a, memo, uses);
            }
        }
        Expr::Player(x, _) => tables_in(p, *x, memo, uses),
        _ => {}
    }
}

/// Calls `f` on every expression a statement holds directly.
fn each_expr(stmts: &[Stmt], f: &mut impl FnMut(ExprId)) {
    for s in stmts {
        match s {
            Stmt::Action { args, .. } => args.iter().for_each(|&a| f(a)),
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                f(*cond);
                each_expr(then, f);
                for (c, body) in elifs {
                    f(*c);
                    each_expr(body, f);
                }
                if let Some(e) = els {
                    each_expr(e, f);
                }
            }
            Stmt::While { cond, body, .. } => {
                f(*cond);
                each_expr(body, f);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                for &e in player.iter().chain([start, stop, step]) {
                    f(e);
                }
                each_expr(body, f);
            }
        }
    }
}

/// Calls `f` on every expression a statement holds directly, to replace it.
fn each_expr_mut(stmts: &mut [Stmt], f: &mut impl FnMut(ExprId) -> ExprId) {
    for s in stmts {
        match s {
            Stmt::Action { args, .. } => args.iter_mut().for_each(|a| *a = f(*a)),
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                *cond = f(*cond);
                each_expr_mut(then, f);
                for (c, body) in elifs.iter_mut() {
                    *c = f(*c);
                    each_expr_mut(body, f);
                }
                if let Some(e) = els {
                    each_expr_mut(e, f);
                }
            }
            Stmt::While { cond, body, .. } => {
                *cond = f(*cond);
                each_expr_mut(body, f);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                if let Some(x) = player {
                    *x = f(*x);
                }
                *start = f(*start);
                *stop = f(*stop);
                *step = f(*step);
                each_expr_mut(body, f);
            }
        }
    }
}

/// `e` with every occurrence of `target` replaced by `with`.
fn replace(
    p: &mut Program,
    e: ExprId,
    target: ExprId,
    with: ExprId,
    memo: &mut FxHashMap<ExprId, ExprId>,
) -> ExprId {
    if e == target {
        return with;
    }
    if let Some(&r) = memo.get(&e) {
        return r;
    }
    let r = match p.expr(e).clone() {
        Expr::Value(v, args) => {
            let new: Vec<ExprId> = args
                .iter()
                .map(|&a| replace(p, a, target, with, memo))
                .collect();
            if new[..] == args[..] {
                e
            } else {
                p.add(Expr::Value(v, new.into()))
            }
        }
        Expr::Player(x, v) => {
            let n = replace(p, x, target, with, memo);
            if n == x { e } else { p.add(Expr::Player(n, v)) }
        }
        _ => e,
    };
    memo.insert(e, r);
    r
}

fn ongoing_global() -> overrust_catalog::EventId {
    overrust_catalog::catalog()
        .event_by_ident("ongoing_global")
        .expect("Ongoing - Global")
}

/// Free global variable slots, lowest first.
fn free_globals(p: &Program) -> Vec<u16> {
    (0..crate::lower::MAX_VARS as u16)
        .filter(|&i| {
            p.global_names
                .get(usize::from(i))
                .is_none_or(|x| x.is_none())
        })
        .collect()
}

/// The index of the globals' initialisation rule: the first rule, when it
/// is that rule.
fn init_rule(p: &Program) -> Option<usize> {
    let r = p.rules.first()?;
    (r.name == INIT_RULE
        && matches!(r.event, EventHeader::Global(e) if e == ongoing_global())
        && r.conditions.is_empty()
        && !r.disabled)
        .then_some(0)
}

/// Moves `table` into the global `slot`.
fn make_table(p: &mut Program, table: ExprId, slot: u16) {
    let sp = Special::get();
    let read = p.add(Expr::Global(VarIdx(slot)));
    let mut memo = FxHashMap::default();
    let mut rules = std::mem::take(&mut p.rules);
    for r in rules.iter_mut() {
        for c in r.conditions.iter_mut() {
            *c = replace(p, *c, table, read, &mut memo);
        }
        each_expr_mut(&mut r.actions, &mut |e| {
            replace(p, e, table, read, &mut memo)
        });
    }
    p.rules = rules;
    let var = p.add(Expr::VarRef(VarScope::Global, VarIdx(slot)));
    let set = Stmt::Action {
        id: sp.set_global_var,
        args: vec![var, table].into(),
        disabled: false,
        comment: None,
        src: Src::NONE,
    };
    match init_rule(p) {
        Some(i) => p.rules[i].actions.insert(0, set),
        None => p.rules.insert(
            0,
            Rule {
                name: INIT_RULE.into(),
                event: EventHeader::Global(ongoing_global()),
                conditions: Vec::new(),
                actions: vec![set],
                disabled: false,
                origin: None,
            },
        ),
    }
    let i = usize::from(slot);
    if p.global_names.len() <= i {
        p.global_names.resize(i + 1, None);
    }
    // A user variable may already be called `_tableN`.
    let mut name = format!("_table{slot}");
    let mut k = 2;
    while p.global_names.iter().flatten().any(|n| *n == name) {
        name = format!("_table{slot}_{k}");
        k += 1;
    }
    p.global_names[i] = Some(name);
}

/// The elements `p` has once hoisting has run on it, as it does without a
/// profile (only moves that save elements). Hoisting shares an array read
/// several times in one rule through a temporary, so a table has to beat
/// that, not the array written out in full.
fn after_hoisting(p: &Program) -> u32 {
    let mut q = p.clone();
    crate::hoist::hoist(&mut q, None, crate::goal::Goal::Size);
    count(&q).elements
}

/// Shares constant arrays written more than once through one global each,
/// where that saves elements, judged after hoisting. Returns the number of
/// tables made.
pub fn share(p: &mut Program) -> u32 {
    let mut memo = FxHashMap::default();
    let mut uses: FxHashMap<ExprId, u32> = FxHashMap::default();
    for r in &p.rules {
        for &c in &r.conditions {
            tables_in(p, c, &mut memo, &mut uses);
        }
        each_expr(&r.actions, &mut |e| tables_in(p, e, &mut memo, &mut uses));
    }
    let counter = Counter::new(p);
    let mut candidates: Vec<(u64, ExprId)> = uses
        .into_iter()
        .filter(|&(_, n)| n >= 2)
        .map(|(e, n)| (u64::from(counter.expr(e)) * u64::from(n), e))
        .collect();
    // Largest pasted size first; ties by node, so the order is fixed.
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.0.cmp(&b.1.0)));
    candidates.truncate(MAX_TRIES);
    // Each try clones the program, hoists and counts it whole: at most
    // MAX_TRIES times.
    let mut free = free_globals(p);
    let mut made = 0;
    let mut elements = after_hoisting(p);
    for (_, table) in candidates {
        if free.len() <= RESERVE {
            break;
        }
        let slot = free[0];
        let mut trial = p.clone();
        make_table(&mut trial, table, slot);
        let n = after_hoisting(&trial);
        if n < elements {
            *p = trial;
            elements = n;
            free.remove(0);
            made += 1;
        }
    }
    made
}
