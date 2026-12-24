//! Re-entrant calls (Phase II A3).
//!
//! A subroutine's locals, parameters and results are variables of its
//! own, not of each call. A call that re-enters its own recursion cycle
//! would let the inner run overwrite the values the caller still needs
//! (E0464 before A3). Such a call now saves them on a stack and restores
//! them after:
//!
//! ```text
//! Modify Variable(_stack, Append To Array, Array(v1, ..., vn))   // push
//! (argument writes)
//! Call Subroutine(f)
//! v1 = Value In Array(_stack, Count Of(_stack) - n)               // pop
//! ...
//! vn = Value In Array(_stack, Count Of(_stack) - 1)
//! _stack = Array Slice(_stack, 0, Count Of(_stack) - n)
//! ```
//!
//! * Only calls that re-enter pay; every other call is unchanged.
//! * The push comes before the argument writes, which may write the
//!   caller's own parameter variables (`f(n - 1)` inside `f`).
//! * The pop is exactly the `n + 1` actions after the call, with the
//!   call's origin (the debugger relies on both).
//! * There is one stack per scope (`_stack`, a global, or a player
//!   variable of the event player for player subroutines), only when a
//!   spill exists. Frames nest, so one stack serves every cycle.
//! * Only numbers, vectors, booleans, strings, players and other single
//!   values are saved: an array value would make the stack a nested
//!   array, whose element limit is not measured yet. A live array keeps
//!   E0464.
//! * Uses only measured array behaviour: `Append To Array` (X1), the
//!   1,000-element cap (L4), in-range `Value In Array` and `Array Slice`.

use super::*;
use overrust_workshop::Src;
use std::collections::HashSet;
type FxHashSet<T> = HashSet<T, overrust_syntax::intern::FxBuild>;

/// Marks a statement of a call made in a subroutine body, until the spills
/// are placed: `p` push before it, `c` the call (pop after it).
pub(crate) const MARK: &str = "\u{1}spill:";

/// Owner of the stack locals: their slot is exclusive and live
/// throughout.
pub const STACK_OWNER: u32 = u32::MAX - 1;

/// A re-entering call that saves values (for debug info).
#[derive(Clone, Debug)]
pub struct Spill {
    /// The subroutine making the call, and the one it calls.
    pub owner: u32,
    pub callee: usize,
    /// The call action's origin, and which call of that origin in the
    /// body it is (emission order, from 0).
    pub src: Src,
    pub nth: u32,
    /// The stack local, and the saved locals in push order.
    pub stack: u32,
    pub locals: Vec<u32>,
    /// For each saved local, the local it is an exact copy of at the call
    /// ([`copy_source`]), for the debugger: a compiler temporary that
    /// holds `n` shows as `n`.
    pub copies: Vec<Option<u32>>,
}

pub(crate) fn mark(s: &mut Stmt, ci: usize, flags: &str) {
    if let Stmt::Action { comment, .. } = s {
        *comment = Some(format!("{MARK}{ci}:{flags}").into());
    }
}

/// The call index and flags of a marked statement.
fn marked(s: &Stmt) -> Option<(usize, String)> {
    let Stmt::Action {
        comment: Some(c), ..
    } = s
    else {
        return None;
    };
    let rest = c.strip_prefix(MARK)?;
    let (ci, flags) = rest.split_once(':')?;
    Some((ci.parse().ok()?, flags.to_string()))
}

fn clear_mark(s: &mut Stmt) {
    if let Stmt::Action { comment, .. } = s
        && comment.as_deref().is_some_and(|c| c.starts_with(MARK))
    {
        *comment = None;
    }
}

fn src_of(s: &Stmt) -> Src {
    match s {
        Stmt::Action { src, .. }
        | Stmt::If { src, .. }
        | Stmt::While { src, .. }
        | Stmt::For { src, .. } => *src,
    }
}

fn set_src(s: &mut Stmt, at: Src) {
    let (Stmt::Action { src, .. }
    | Stmt::If { src, .. }
    | Stmt::While { src, .. }
    | Stmt::For { src, .. }) = s;
    *src = at;
}

fn children(s: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match s {
        Stmt::Action { .. } => Vec::new(),
        Stmt::If {
            then, elifs, els, ..
        } => {
            let mut v = vec![then];
            v.extend(elifs.iter_mut().map(|(_, b)| b));
            v.extend(els.iter_mut());
            v
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => vec![body],
    }
}

impl Lowerer<'_> {
    /// Places the push and pop of every spilling call (`spills`: call
    /// index and the locals it saves), and clears every mark.
    pub(crate) fn place_spills(&mut self, spills: Vec<(usize, Vec<u32>)>) {
        let mut rules = std::mem::take(&mut self.rules);
        // The reads of the emitted bodies narrow the sets: a value no
        // action reads after the call (or in a loop around it) is not saved.
        let mut after: FxHashMap<usize, FxHashSet<u16>> = FxHashMap::default();
        for r in &rules {
            let mut flat = Flat::default();
            flat.walk(self, &r.actions, &[]);
            flat.after_calls(&mut after);
        }
        let by_call: FxHashMap<usize, Vec<u32>> = (spills.into_iter())
            .map(|(ci, locals)| {
                let read = after.get(&ci);
                let kept: Vec<u32> = (locals.into_iter())
                    .filter(|&l| read.is_none_or(|r| r.contains(&self.local_var(l).0)))
                    .collect();
                (ci, kept)
            })
            .collect();
        for r in &mut rules {
            let mut calls = FxHashMap::default();
            collect_calls(&r.actions, &mut calls);
            let mut nth: FxHashMap<Option<usize>, u32> = FxHashMap::default();
            let mut copies = FxHashMap::default();
            self.patch(&mut r.actions, &by_call, &calls, &mut nth, &mut copies);
        }
        self.rules = rules;
    }

    fn patch(
        &mut self,
        stmts: &mut Vec<Stmt>,
        by_call: &FxHashMap<usize, Vec<u32>>,
        calls: &FxHashMap<usize, Src>,
        nth: &mut FxHashMap<Option<usize>, u32>,
        copies: &mut FxHashMap<usize, Vec<Option<u32>>>,
    ) {
        let old = std::mem::take(stmts);
        for mut s in old {
            for b in children(&mut s) {
                self.patch(b, by_call, calls, nth, copies);
            }
            let is_call = matches!(&s, Stmt::Action { id, .. } if *id == self.sp.call_subroutine);
            let k = if is_call {
                // By index: any two `Src` are equal.
                let c = nth.entry(src_of(&s).index()).or_insert(0);
                *c += 1;
                *c - 1
            } else {
                0
            };
            let Some((ci, flags)) = marked(&s) else {
                stmts.push(s);
                continue;
            };
            clear_mark(&mut s);
            let Some(locals) = by_call.get(&ci).filter(|l| !l.is_empty()) else {
                stmts.push(s);
                continue;
            };
            let at = calls.get(&ci).copied().unwrap_or(src_of(&s));
            let scope = self.locals[locals[0] as usize].scope;
            let stack = self.stack_local(scope);
            if flags.contains('p') {
                let found = (locals.iter())
                    .map(|&l| self.copy_source(stmts, l))
                    .collect();
                copies.insert(ci, found);
                let mut push = self.push(stack, locals);
                set_src(&mut push, at);
                stmts.push(push);
            }
            stmts.push(s);
            if flags.contains('c') {
                for mut p in self.pop(stack, locals) {
                    set_src(&mut p, at);
                    stmts.push(p);
                }
                let (owner, _, callee, _, _) = self.sub_calls[ci];
                self.spills.push(Spill {
                    owner,
                    callee,
                    src: at,
                    nth: k,
                    stack,
                    locals: locals.clone(),
                    copies: (copies.remove(&ci)).unwrap_or_else(|| vec![None; locals.len()]),
                });
            }
        }
    }

    /// The local that `t` is an exact copy of where the push goes (after
    /// `before`, the statements already placed in its block): the last
    /// write of `t` in the block is `t = b`, a plain read of local `b`, and
    /// the statements after it are actions that neither call a subroutine
    /// nor write `b`. Otherwise `None`. Only for the debugger, which then
    /// shows the saved value as `b`'s in the caller's frame.
    fn copy_source(&self, before: &[Stmt], t: u32) -> Option<u32> {
        let scope = self.locals[t as usize].scope;
        let tv = self.local_var(t);
        let mut written: Vec<VarIdx> = Vec::new();
        for s in before.iter().rev() {
            let Stmt::Action { id, args, .. } = s else {
                return None;
            };
            if *id == self.sp.call_subroutine {
                return None;
            }
            let target = |e: ExprId| match self.b.get(e) {
                Expr::VarRef(sc, v) if *sc == scope => Some(*v),
                _ => None,
            };
            let set = match scope {
                VarScope::Global => *id == self.sp.set_global_var,
                VarScope::Player => *id == self.sp.set_player_var,
            };
            let k = (scope == VarScope::Player) as usize;
            if set && args.len() == k + 2 && target(args[k]) == Some(tv) {
                let b = match self.b.get(args[k + 1]) {
                    Expr::Global(v) if scope == VarScope::Global => *v,
                    Expr::Player(p, v)
                        if scope == VarScope::Player
                            && matches!(self.b.get(*p), Expr::Value(f, a)
                                if *f == self.sp.event_player && a.is_empty()) =>
                    {
                        *v
                    }
                    _ => return None,
                };
                if b.0 < VIRTUAL_BASE || b.0 == u16::MAX || written.contains(&b) {
                    return None;
                }
                let b = u32::from(b.0 - VIRTUAL_BASE);
                let ok = (b as usize) < self.locals.len()
                    && b != t
                    && self.locals[b as usize].scope == scope
                    && !self.locals[b as usize].removed;
                return ok.then_some(b);
            }
            // Every variable this action may write.
            for &a in args.iter() {
                if let Some(v) = target(a) {
                    if v == tv {
                        return None;
                    }
                    written.push(v);
                }
            }
        }
        None
    }

    /// The stack of `scope`, made on first use.
    fn stack_local(&mut self, scope: VarScope) -> u32 {
        let k = (scope == VarScope::Player) as usize;
        if let Some(s) = self.stacks[k] {
            return s;
        }
        let id = self.locals.len() as u32;
        let name = self.int.intern("_stack");
        self.locals.push(Local {
            name,
            ty: Type::ANY.array(),
            scope,
            owner: STACK_OWNER,
            start: 0,
            end: u32::MAX,
            ephemeral: false,
            apart: self.testing,
            call_yield: false,
            conv: false,
            reeval: false,
            pinned: true,
            removed: false,
            counts_up: false,
            alias: None,
        });
        self.stacks[k] = Some(id);
        id
    }

    fn var_read(&mut self, id: u32) -> ExprId {
        let v = self.local_var(id);
        match self.locals[id as usize].scope {
            VarScope::Global => self.b.add(Expr::Global(v)),
            VarScope::Player => {
                let ep = self.b.value0(self.sp.event_player);
                self.b.add(Expr::Player(ep, v))
            }
        }
    }

    fn var_set(&mut self, id: u32, value: ExprId) -> Stmt {
        let v = self.local_var(id);
        match self.locals[id as usize].scope {
            VarScope::Global => {
                let r = self.b.add(Expr::VarRef(VarScope::Global, v));
                action(self.sp.set_global_var, &[r, value])
            }
            VarScope::Player => {
                let ep = self.b.value0(self.sp.event_player);
                let r = self.b.add(Expr::VarRef(VarScope::Player, v));
                action(self.sp.set_player_var, &[ep, r, value])
            }
        }
    }

    /// `Modify Variable(stack, Append To Array, Array(v1, ..., vn))`, or
    /// the one value itself.
    fn push(&mut self, stack: u32, locals: &[u32]) -> Stmt {
        let vals: Vec<ExprId> = locals.iter().map(|&l| self.var_read(l)).collect();
        let frame = if vals.len() == 1 {
            vals[0]
        } else {
            self.b.value(self.sp.array, &vals)
        };
        let op = self.operation("AppendToArray");
        let v = self.local_var(stack);
        match self.locals[stack as usize].scope {
            VarScope::Global => {
                let r = self.b.add(Expr::VarRef(VarScope::Global, v));
                action(self.sp.modify_global_var, &[r, op, frame])
            }
            VarScope::Player => {
                let ep = self.b.value0(self.sp.event_player);
                let r = self.b.add(Expr::VarRef(VarScope::Player, v));
                action(self.sp.modify_player_var, &[ep, r, op, frame])
            }
        }
    }

    /// `vk = Value In Array(stack, Count Of(stack) - (n - k))` for each
    /// saved local, then `stack = Array Slice(stack, 0, Count Of(stack) - n)`.
    fn pop(&mut self, stack: u32, locals: &[u32]) -> Vec<Stmt> {
        let n = locals.len();
        let mut out = Vec::with_capacity(n + 1);
        for (k, &l) in locals.iter().enumerate() {
            let s = self.var_read(stack);
            let count = self.b.value(self.sp.count_of, &[s]);
            let back = self.b.num((n - k) as f64);
            let at = self.b.value(self.sp.subtract, &[count, back]);
            let s = self.var_read(stack);
            let v = self.b.value(self.sp.value_in_array, &[s, at]);
            out.push(self.var_set(l, v));
        }
        let s = self.var_read(stack);
        let count = self.b.value(self.sp.count_of, &[s]);
        let nn = self.b.num(n as f64);
        let keep = self.b.value(self.sp.subtract, &[count, nn]);
        let zero = self.b.num(0.0);
        let s = self.var_read(stack);
        let slice = self.cat.must_value("array_slice");
        let rest = self.b.value(slice, &[s, zero, keep]);
        out.push(self.var_set(stack, rest));
        out
    }
}

/// A body in tree order: what each statement reads, and the range of each
/// loop. A compound statement's own reads (condition, `For` counter) come
/// before its children.
#[derive(Default)]
struct Flat {
    reads: Vec<Vec<u16>>,
    /// For each statement: the start of the outermost loop around it.
    outer_loop: Vec<Option<usize>>,
    /// For each loop start: one past its last statement.
    loop_end: FxHashMap<usize, usize>,
    /// Marked calls: index in `reads`, call index.
    calls: Vec<(usize, usize)>,
}

impl Flat {
    fn walk(&mut self, l: &Lowerer<'_>, stmts: &[Stmt], loops: &[usize]) {
        for s in stmts {
            let at = self.reads.len();
            let mut vars = Vec::new();
            let sp = l.sp;
            match s {
                Stmt::Action { id, args, .. } => {
                    // A plain Set writes its variable; every other action
                    // naming one (Modify, Set At Index, For) reads it.
                    let plain = *id == sp.set_global_var || *id == sp.set_player_var;
                    for (k, &a) in args.iter().enumerate() {
                        let target = plain
                            && ((*id == sp.set_global_var && k == 0)
                                || (*id == sp.set_player_var && k == 1));
                        expr_vars(l, a, !target, &mut vars);
                    }
                }
                Stmt::If { cond, elifs, .. } => {
                    expr_vars(l, *cond, true, &mut vars);
                    for (c, _) in elifs {
                        expr_vars(l, *c, true, &mut vars);
                    }
                }
                Stmt::While { cond, .. } => expr_vars(l, *cond, true, &mut vars),
                Stmt::For {
                    player,
                    var,
                    start,
                    stop,
                    step,
                    ..
                } => {
                    vars.push(var.0);
                    for &e in [start, stop, step].into_iter().chain(player.iter()) {
                        expr_vars(l, e, true, &mut vars);
                    }
                }
            }
            self.reads.push(vars);
            self.outer_loop.push(loops.first().copied());
            if let Some((ci, flags)) = marked(s)
                && flags.contains('c')
            {
                self.calls.push((at, ci));
            }
            let is_loop = matches!(s, Stmt::While { .. } | Stmt::For { .. });
            let mut inner = loops.to_vec();
            if is_loop {
                inner.push(at);
            }
            match s {
                Stmt::Action { .. } => {}
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    self.walk(l, then, &inner);
                    for (_, b) in elifs {
                        self.walk(l, b, &inner);
                    }
                    if let Some(b) = els {
                        self.walk(l, b, &inner);
                    }
                }
                Stmt::While { body, .. } | Stmt::For { body, .. } => self.walk(l, body, &inner),
            }
            if is_loop {
                self.loop_end.insert(at, self.reads.len());
            }
        }
    }

    /// For each marked call: the variables read after it, or anywhere in
    /// the outermost loop around it (which runs again).
    fn after_calls(&self, out: &mut FxHashMap<usize, FxHashSet<u16>>) {
        for &(at, ci) in &self.calls {
            let from = match self.outer_loop[at] {
                Some(ls) => ls,
                None => at + 1,
            };
            let set: FxHashSet<u16> = self.reads[from..].iter().flatten().copied().collect();
            out.insert(ci, set);
        }
    }
}

/// The variables `e` reads (`Global`, `Player`), and with `refs` also the
/// ones it names (`VarRef`, read by Modify and the like).
fn expr_vars(l: &Lowerer<'_>, e: ExprId, refs: bool, out: &mut Vec<u16>) {
    let mut stack = vec![e];
    while let Some(id) = stack.pop() {
        match l.b.get(id) {
            Expr::Global(v) => out.push(v.0),
            Expr::Player(p, v) => {
                out.push(v.0);
                stack.push(*p);
            }
            Expr::VarRef(_, v) if refs => out.push(v.0),
            Expr::Value(_, args) => stack.extend(args.iter().copied()),
            _ => {}
        }
    }
}

/// The origin of each marked call action, by call index.
fn collect_calls(stmts: &[Stmt], out: &mut FxHashMap<usize, Src>) {
    for s in stmts {
        if let Some((ci, flags)) = marked(s)
            && flags.contains('c')
        {
            out.insert(ci, src_of(s));
        }
        match s {
            Stmt::Action { .. } => {}
            Stmt::If {
                then, elifs, els, ..
            } => {
                collect_calls(then, out);
                for (_, b) in elifs {
                    collect_calls(b, out);
                }
                if let Some(b) = els {
                    collect_calls(b, out);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => collect_calls(body, out),
        }
    }
}
