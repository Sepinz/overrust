//! `tmp-forward`: `t = E; A(.. t ..)`, where `A` is the next statement
//! and `t` is dead after it, is `A(.. E ..)`.
//!
//! Hoisting makes this shape: an inlined parameter `p = Attacker` read as
//! `p.level`, `p.kills` is hoisted to `_hoist3 = Event Player._tmp0`,
//! after which `_tmp0` has that one read. It runs after the optimiser, on
//! the allocated program, so it knows the temporaries only by their
//! variables: those that only pooled locals use ([`pooled`]), which no
//! wait crosses and which the lowering never reads before writing them in
//! a rule. A user's variable, even one named `_tmp0`, is never one.
//!
//! The guards, Session 2's report's as they apply here:
//!
//! * `t` is one of those variables (of the event player, for a player
//!   one), `E` draws no random value and does not read `t`;
//! * `A` reads `t` once, in its own arguments (an action) or its condition
//!   (an `If`), not inside a value evaluated once per element (`Filtered
//!   Array` and kin) and not in an action that keeps re-evaluating its
//!   arguments; it names `t` nowhere else;
//! * `t` is dead after `A`: a scan forward finds, on every path, a whole
//!   `Set` of `t` before any read of it, or the end of the rule. An `If`
//!   kills `t` only if each of its blocks does and it has an `Else` (a
//!   write in the `Else` alone does not); a `Break`, `Continue`, `Skip`,
//!   `Skip If`, `Abort`, `Loop`, condition action, `Call Subroutine` or
//!   `Start Rule` on the way, or a loop that names `t`, stops the scan
//!   (the rewrite is refused); a scan that reaches the end of a loop's
//!   body goes on at the body's top, as the next pass does, where it must
//!   find a whole `Set` of `t` before any read, with no read of `t` in
//!   the loop's head (its condition, variable or bounds), and then after
//!   the loop;
//! * not in a subroutine's rule (its caller may read a result after it),
//!   and not in a rule whose actions jump by counting.

use super::{FxHashSet, Var, blocks, is_event_player, mentions, random, write_of};
use crate::control::Control;
use crate::groups::Shapes;
use crate::lower::{Lowered, VarInfo};
use overrust_catalog::catalog;
use overrust_syntax::FxHashMap;
use overrust_workshop::VarScope;
use overrust_workshop::build::Builder;
use overrust_workshop::graph::Memo;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Src, Stmt};
use overrust_workshop::special::Special;
use std::cell::RefCell;

/// The variables only pooled locals use: locals that live across no wait,
/// are no subroutine's parameter or result, and are not shown by a
/// re-evaluating action.
#[derive(Default)]
pub(crate) struct Pooled {
    vars: Vec<Var>,
    /// Every variable declared or given to a local: one that is none of
    /// these is an optimiser's temporary (`_hoist0`).
    named: FxHashSet<Var>,
    /// What was forwarded, for the debugger.
    moved: RefCell<Vec<Moved>>,
}

/// A forwarded assignment `t = E`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moved {
    pub var: Var,
    /// The assignment's origin.
    pub src: Src,
    /// The optimiser's temporary `E` is now assigned to, at that origin, if
    /// the statement that read `t` was `temporary = t`.
    pub to: Option<Var>,
}

impl Pooled {
    fn has(&self, v: Var) -> bool {
        self.vars.contains(&v)
    }

    /// These variables, for the tests.
    #[cfg(test)]
    pub(super) fn of(vars: &[Var]) -> Self {
        Pooled {
            vars: vars.to_vec(),
            ..Pooled::default()
        }
    }

    /// The same variables, to finish a program that is only weighed: what
    /// is forwarded there is not noted here.
    pub(crate) fn weighed(&self) -> Self {
        Pooled {
            vars: self.vars.clone(),
            named: self.named.clone(),
            moved: RefCell::default(),
        }
    }

    /// What was forwarded.
    pub(crate) fn moved(&self) -> Vec<Moved> {
        self.moved.borrow().clone()
    }
}

pub(super) fn pooled(l: &Lowered) -> Pooled {
    let mut ok: FxHashMap<Var, bool> = FxHashMap::default();
    for (i, x) in l.locals.iter().enumerate() {
        let Some(Some(w)) = l.local_slots.get(i) else {
            continue;
        };
        *ok.entry((x.scope, *w)).or_insert(true) &= x.ephemeral && !x.conv && !x.pinned;
    }
    let mut vars: Vec<Var> = ok.into_iter().filter(|(_, k)| *k).map(|(v, _)| v).collect();
    vars.sort_unstable_by_key(|v| (v.0 == VarScope::Player, v.1));
    let slots = (l.locals.iter().zip(&l.local_slots)).filter_map(|(x, w)| Some((x.scope, (*w)?)));
    let declared =
        |list: &[VarInfo], scope| -> Vec<Var> { list.iter().map(|g| (scope, g.idx.0)).collect() };
    let named = slots
        .chain(declared(&l.globals, VarScope::Global))
        .chain(declared(&l.players, VarScope::Player))
        .collect();
    Pooled {
        vars,
        named,
        moved: RefCell::default(),
    }
}

/// Forwards every value that allows it; how many.
pub(super) fn run(prog: &mut Program, pooled: &Pooled) -> u32 {
    if pooled.vars.is_empty() {
        return 0;
    }
    let sp = Special::get();
    let mut b = Builder::from_program(std::mem::take(prog));
    let mut rules = std::mem::take(&mut b.prog.rules);
    let shapes = Shapes::of(&b.prog, &rules);
    let mut done = 0;
    for r in rules.iter_mut() {
        if matches!(r.event, EventHeader::Subroutine(_)) || sp.counted_jumps(&r.actions) {
            continue;
        }
        while let Some((path, i, t, value)) = find(&b.prog, &r.actions, pooled, &shapes) {
            let block = block_mut(&mut r.actions, &path);
            let src = block[i].src();
            let to = copied_to(&b.prog, &block[i + 1], t, pooled);
            receive(&mut b, &mut block[i + 1], t, value);
            if to.is_some()
                && let Stmt::Action { src: at, .. } = &mut block[i + 1]
            {
                // The temporary takes `t`'s place: its value is found where
                // `t`'s was (an argument at the call, not in the callee).
                *at = src;
            }
            pooled.moved.borrow_mut().push(Moved { var: t, src, to });
            block.remove(i);
            done += 1;
        }
    }
    b.prog.rules = rules;
    *prog = b.prog;
    done
}

/// The optimiser's temporary `s` sets to a plain read of `t`, if that is
/// what `s` does.
fn copied_to(b: &Program, s: &Stmt, t: Var, pooled: &Pooled) -> Option<Var> {
    let w = write_of(b, s).filter(|w| w.plain && !pooled.named.contains(&w.var))?;
    let Stmt::Action { args, .. } = s else {
        return None;
    };
    let ours = w.var.0 == VarScope::Global || is_event_player(b, args[0]);
    (ours && is_read(b, args[w.value], t)).then_some(w.var)
}

/// Where a nested block is: per level, the statement and which of its
/// blocks.
type Path = Vec<(usize, usize)>;

/// The first site of the rule: the block's path, the index of `t = E`,
/// `t` and `E`.
fn find(
    b: &Program,
    root: &[Stmt],
    pooled: &Pooled,
    shapes: &Shapes,
) -> Option<(Path, usize, Var, ExprId)> {
    let mut path = Vec::new();
    find_in(b, root, root, &mut path, pooled, shapes)
}

fn find_in(
    b: &Program,
    root: &[Stmt],
    block: &[Stmt],
    path: &mut Path,
    pooled: &Pooled,
    shapes: &Shapes,
) -> Option<(Path, usize, Var, ExprId)> {
    for (i, s) in block.iter().enumerate() {
        if let Some((t, value)) = site(b, block, i, pooled, shapes)
            && dead_after(b, root, path, i + 1, t)
        {
            return Some((path.clone(), i, t, value));
        }
        for (k, inner) in blocks(s).into_iter().enumerate() {
            path.push((i, k));
            let hit = find_in(b, root, inner, path, pooled, shapes);
            path.pop();
            if hit.is_some() {
                return hit;
            }
        }
    }
    None
}

/// `(t, E)` if `block[i]` is `t = E` and `block[i + 1]` takes the value.
fn site(
    b: &Program,
    block: &[Stmt],
    i: usize,
    pooled: &Pooled,
    shapes: &Shapes,
) -> Option<(Var, ExprId)> {
    let s = &block[i];
    let w = write_of(b, s).filter(|w| w.plain && pooled.has(w.var))?;
    let Stmt::Action { args, .. } = s else {
        return None;
    };
    let t = w.var;
    let value = args[w.value];
    let on_event_player = t.0 == VarScope::Global || is_event_player(b, args[0]);
    let mut reads_t = false;
    super::vars_in(b, value, &mut |v, _| reads_t |= v == t);
    if !on_event_player || reads_t || random(b, value) {
        return None;
    }
    let next = block.get(i + 1)?;
    // Written to several players, the value is worked out again for each.
    if let Some(v) = shapes.rereads(b, next) {
        let mut reads = false;
        super::vars_in(b, value, &mut |x, _| reads |= x == (VarScope::Player, v));
        if reads {
            return None;
        }
    }
    let own: Vec<ExprId> = match next {
        Stmt::Action {
            id,
            args,
            disabled: false,
            ..
        } if !catalog().action(*id).reevaluates() && *id != super::ids().wait_until => {
            args.to_vec()
        }
        Stmt::If { cond, .. } => vec![*cond],
        _ => return None,
    };
    let mut n = Occurs::default();
    for e in own {
        occurs(b, e, t, false, &mut n, &mut Memo::default());
    }
    (n.once == 1 && !n.other).then_some((t, value))
}

#[derive(Default)]
struct Occurs {
    /// Reads of `t` evaluated once: none, one or more.
    once: u32,
    /// `t` named otherwise, read once per element, or of another player.
    other: bool,
}

fn occurs(
    b: &Program,
    e: ExprId,
    t: Var,
    repeated: bool,
    n: &mut Occurs,
    been: &mut Memo<(ExprId, bool), u8>,
) {
    if !been.enter_twice((e, repeated)) {
        return;
    }
    match b.expr(e) {
        Expr::Global(v) if t == (VarScope::Global, v.0) => {
            if repeated {
                n.other = true;
            } else {
                n.once += 1;
            }
        }
        Expr::Player(p, v) => {
            if t == (VarScope::Player, v.0) {
                if repeated || !is_event_player(b, *p) {
                    n.other = true;
                } else {
                    n.once += 1;
                }
            }
            occurs(b, *p, t, repeated, n, been);
        }
        Expr::VarRef(s, v) if t == (*s, v.0) => n.other = true,
        Expr::Value(v, args) => {
            let lambda = lambdas().contains(v);
            for (k, &a) in args.iter().enumerate() {
                occurs(b, a, t, repeated || (lambda && k > 0), n, been);
            }
        }
        _ => {}
    }
}

fn lambdas() -> [overrust_catalog::ValueId; 5] {
    let sp = Special::get();
    [
        sp.filtered_array,
        sp.mapped_array,
        sp.sorted_array,
        sp.is_true_for_all,
        sp.is_true_for_any,
    ]
}

/// What a scan forward found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate {
    /// A whole `Set` of `t` on every path, before any read.
    Killed,
    /// The end of the statements, with no read and no write of `t`.
    Through,
    /// A read, or something the scan cannot see past.
    Unsafe,
}

/// Whether `t` is dead after the statement before `from` in the block at
/// `path` of `root`: the rest of the block, then of each block around it.
/// When the statement there is an `If`, its blocks come first (its
/// condition was the read).
fn dead_after(b: &Program, root: &[Stmt], path: &[(usize, usize)], from: usize, t: Var) -> bool {
    let mut chain = vec![root];
    for &(i, k) in path {
        let inner = blocks(&chain[chain.len() - 1][i])[k];
        chain.push(inner);
    }
    let block = chain[chain.len() - 1];
    let mut fate = match block.get(from) {
        Some(Stmt::If { .. }) => step(b, &block[from], t, true),
        _ => Fate::Through,
    };
    if fate == Fate::Through {
        fate = scan(b, &block[from + 1..], t);
    }
    for level in (0..path.len()).rev() {
        if fate != Fate::Through {
            break;
        }
        let (i, _) = path[level];
        let parent = chain[level];
        if !matches!(parent[i], Stmt::If { .. })
            && (head_reads(b, &parent[i], t) || scan(b, chain[level + 1], t) != Fate::Killed)
        {
            // The end of a loop's body: the next pass runs the body from
            // its top, which must write `t` before any read of it, and the
            // loop's head must not read it.
            return false;
        }
        fate = scan(b, &parent[i + 1..], t);
    }
    // Through at the end of the rule: no read follows.
    fate != Fate::Unsafe
}

/// Whether the head of loop `s` (a `While`'s condition, a `For`'s
/// variable and bounds, evaluated at every pass) names `t`.
fn head_reads(b: &Program, s: &Stmt, t: Var) -> bool {
    let mut hit = false;
    let mut see = |e: ExprId| super::vars_in(b, e, &mut |v, _| hit |= v == t);
    match s {
        Stmt::While { cond, .. } => see(*cond),
        Stmt::For {
            player,
            var,
            start,
            stop,
            step,
            ..
        } => {
            let scope = if player.is_some() {
                VarScope::Player
            } else {
                VarScope::Global
            };
            if (scope, var.0) == t {
                return true;
            }
            for e in player.iter().chain([start, stop, step]) {
                see(*e);
            }
        }
        _ => return true,
    }
    hit
}

fn scan(b: &Program, stmts: &[Stmt], t: Var) -> Fate {
    for s in stmts {
        match step(b, s, t, false) {
            Fate::Through => {}
            f => return f,
        }
    }
    Fate::Through
}

/// One statement of the scan. `skip_cond`: an `If` whose condition was the
/// read the value went to.
fn step(b: &Program, s: &Stmt, t: Var, skip_cond: bool) -> Fate {
    match s {
        Stmt::Action { id, args, .. } => {
            if stops(*id) {
                return Fate::Unsafe;
            }
            let whole = write_of(b, s).filter(|w| w.plain && w.var == t);
            if let Some(w) = whole {
                let mut reads = false;
                super::vars_in(b, args[w.value], &mut |v, _| reads |= v == t);
                let ours = t.0 == VarScope::Global || is_event_player(b, args[0]);
                return if reads || !ours {
                    Fate::Unsafe
                } else {
                    Fate::Killed
                };
            }
            if mentions(b, s, t) {
                Fate::Unsafe
            } else {
                Fate::Through
            }
        }
        Stmt::If {
            cond,
            then,
            elifs,
            els,
            ..
        } => {
            let mut reads = false;
            if !skip_cond {
                super::vars_in(b, *cond, &mut |v, _| reads |= v == t);
            }
            for (c, _) in elifs {
                super::vars_in(b, *c, &mut |v, _| reads |= v == t);
            }
            if reads {
                return Fate::Unsafe;
            }
            let mut fates = vec![scan(b, then, t)];
            fates.extend(elifs.iter().map(|(_, body)| scan(b, body, t)));
            // No `Else`: the path that takes no block goes through.
            fates.push(els.as_ref().map_or(Fate::Through, |e| scan(b, e, t)));
            if fates.contains(&Fate::Unsafe) {
                Fate::Unsafe
            } else if fates.iter().all(|f| *f == Fate::Killed) {
                Fate::Killed
            } else {
                Fate::Through
            }
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => {
            if mentions(b, s, t) || calls(body) {
                Fate::Unsafe
            } else {
                Fate::Through
            }
        }
    }
}

/// Actions the scan does not follow: jumps, the rule's conditions, calls.
fn stops(id: overrust_catalog::ActionId) -> bool {
    let c = Control::get();
    let sp = Special::get();
    [
        c.r#break,
        c.r#continue,
        c.skip,
        c.skip_if,
        c.abort,
        c.abort_if,
        c.r#loop,
        c.loop_if,
        sp.call_subroutine,
        sp.start_rule,
    ]
    .contains(&id)
        || c.conditions.contains(&id)
}

/// Whether a block calls a subroutine or starts a rule, at any depth.
fn calls(stmts: &[Stmt]) -> bool {
    let sp = Special::get();
    stmts.iter().any(|s| match s {
        Stmt::Action { id, .. } => *id == sp.call_subroutine || *id == sp.start_rule,
        _ => blocks(s).into_iter().any(calls),
    })
}

fn block_mut<'a>(root: &'a mut Vec<Stmt>, path: &[(usize, usize)]) -> &'a mut Vec<Stmt> {
    let mut cur = root;
    for &(i, k) in path {
        cur = match &mut cur[i] {
            Stmt::If {
                then, elifs, els, ..
            } => {
                if k == 0 {
                    then
                } else if k <= elifs.len() {
                    &mut elifs[k - 1].1
                } else {
                    els.as_mut().expect("the path names an Else")
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => body,
            Stmt::Action { .. } => unreachable!("an action has no block"),
        };
    }
    cur
}

/// Writes `value` for the read of `t` in `s`'s own arguments or
/// condition.
fn receive(b: &mut Builder, s: &mut Stmt, t: Var, value: ExprId) {
    match s {
        Stmt::Action { args, .. } => {
            for a in args.iter_mut() {
                *a = replace(b, *a, t, value, &mut Memo::default());
            }
        }
        Stmt::If { cond, .. } => *cond = replace(b, *cond, t, value, &mut Memo::default()),
        _ => unreachable!("`site` takes actions and Ifs only"),
    }
}

/// Whether `e` reads `t` (of the event player, for a player variable).
fn is_read(b: &Program, e: ExprId, t: Var) -> bool {
    match b.expr(e) {
        Expr::Global(v) => t == (VarScope::Global, v.0),
        Expr::Player(p, v) => t == (VarScope::Player, v.0) && is_event_player(b, *p),
        _ => false,
    }
}

fn replace(
    b: &mut Builder,
    e: ExprId,
    t: Var,
    value: ExprId,
    done: &mut Memo<ExprId, ExprId>,
) -> ExprId {
    if is_read(&b.prog, e, t) {
        return value;
    }
    if let Some(x) = done.get(e) {
        return x;
    }
    let new = match b.prog.expr(e).clone() {
        Expr::Player(p, v) => {
            let np = replace(b, p, t, value, done);
            if np == p {
                e
            } else {
                b.add(Expr::Player(np, v))
            }
        }
        Expr::Value(v, args) => {
            let new: Vec<ExprId> = args
                .iter()
                .map(|&a| replace(b, a, t, value, done))
                .collect();
            if new[..] == args[..] {
                e
            } else {
                b.add(Expr::Value(v, new.into()))
            }
        }
        _ => e,
    };
    done.keep(e, new)
}
