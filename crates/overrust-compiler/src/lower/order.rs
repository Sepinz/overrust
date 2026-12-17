//! Evaluation order across inlined calls.
//!
//! An expression becomes one Workshop value, evaluated when the action that
//! holds it runs. An inlined function with statements puts them before that
//! action, so without care they run before every operand of the
//! expression, and on every branch of `&&`, `||`, `if` and `match`. OverRust
//! evaluates as Rust does: left to right, and a branch only when it is
//! taken. Two tools keep it so:
//!
//! * [`Lowerer::settle`]: after a later operand emitted statements, an
//!   earlier operand they could change is computed into a local *before*
//!   them, where Rust would have evaluated it.
//! * [`Lowerer::branch_value`]: a conditional value whose branches emitted
//!   statements becomes an `If` statement that computes it into a local, so
//!   each branch's statements run only when the branch is taken.
//!
//! Neither changes an expression whose operands emit no statements, which
//! is almost every expression: the output stays as it was.

use super::structs::{Leaf, Val};
use super::{Lowerer, VIRTUAL_BASE};
use crate::types::Type;
use overrust_catalog::{Tags, catalog};
use overrust_workshop::{Expr, ExprId, Src, Stmt, VarIdx, VarScope};

/// Where the current block stood before an operand was lowered.
#[derive(Clone, Copy)]
pub(crate) struct Mark {
    len: usize,
    pos: u32,
    /// How many locals existed: those after are the statements' own.
    locals: usize,
}

/// What a run of statements may change.
#[derive(Default)]
struct Effects {
    /// Variables written (a player variable for any player).
    vars: Vec<(VarScope, VarIdx)>,
    /// Game state may change: any action that writes no variable.
    world: bool,
    /// Anything may change: other rules run during a wait, and a
    /// subroutine may write any variable.
    all: bool,
    /// Loops entered so far: a `Break` or `Continue` outside all of them
    /// leaves something the statements do not hold (a `?` in an inlined
    /// function leaves the function), so running it is observable.
    depth: u32,
}

impl Effects {
    fn of(
        sp: &overrust_workshop::Special,
        b: &overrust_workshop::build::Builder,
        stmts: &[Stmt],
    ) -> Effects {
        let mut fx = Effects::default();
        fx.scan(sp, b, stmts);
        fx
    }

    fn scan(
        &mut self,
        sp: &overrust_workshop::Special,
        b: &overrust_workshop::build::Builder,
        stmts: &[Stmt],
    ) {
        let wait_until = catalog().action_by_ident("wait_until");
        for s in stmts {
            match s {
                Stmt::Action { id, args, .. } => {
                    if *id == sp.wait
                        || Some(*id) == wait_until
                        || *id == sp.call_subroutine
                        || *id == sp.start_rule
                    {
                        self.all = true;
                    }
                    // An inlined body's own loops: they cannot leave it.
                    // Outside every loop of the statements, the jump
                    // leaves them.
                    if *id == sp.r#break || *id == sp.r#continue {
                        if self.depth == 0 {
                            self.world = true;
                        }
                        continue;
                    }
                    let mut wrote = false;
                    for &a in args.iter() {
                        if let Expr::VarRef(scope, v) = b.get(a) {
                            self.vars.push((*scope, *v));
                            wrote = true;
                        }
                    }
                    if !wrote {
                        self.world = true;
                    }
                }
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    self.scan(sp, b, then);
                    for (_, body) in elifs {
                        self.scan(sp, b, body);
                    }
                    if let Some(body) = els {
                        self.scan(sp, b, body);
                    }
                }
                Stmt::While { body, .. } => {
                    self.depth += 1;
                    self.scan(sp, b, body);
                    self.depth -= 1;
                }
                Stmt::For {
                    player, var, body, ..
                } => {
                    let scope = if player.is_some() {
                        VarScope::Player
                    } else {
                        VarScope::Global
                    };
                    self.vars.push((scope, *var));
                    self.depth += 1;
                    self.scan(sp, b, body);
                    self.depth -= 1;
                }
            }
        }
    }

    /// Only locals are written: nothing outside the statements can tell
    /// whether they ran.
    fn local_only(&self, first: u16) -> bool {
        !self.world && !self.all && self.vars.iter().all(|(_, v)| v.0 >= first)
    }

    fn var(&self, scope: VarScope, v: VarIdx) -> bool {
        // A local is written only where it is named; nothing else can
        // reach it.
        (v.0 < VIRTUAL_BASE && self.all) || self.vars.contains(&(scope, v))
    }
}

impl Lowerer<'_> {
    /// Marks the current block before a later operand is lowered.
    pub(crate) fn mark(&self) -> Mark {
        Mark {
            len: self.blocks.last().map_or(0, Vec::len),
            pos: self.pos,
            locals: self.locals.len(),
        }
    }

    /// The statements emitted into the current block since `m`.
    fn since(&self, m: &Mark) -> &[Stmt] {
        self.blocks.last().map_or(&[], |b| &b[m.len.min(b.len())..])
    }

    /// `e` as it was at `m`: if the statements emitted since could change
    /// it, it is computed into a local just before them.
    pub(crate) fn settle(&mut self, m: &mut Mark, e: ExprId, ty: Type) -> ExprId {
        if self.live_args > 0 || self.since(m).is_empty() {
            return e;
        }
        let fx = Effects::of(self.sp, &self.b, self.since(m));
        if !self.changed_by(e, &fx) {
            return e;
        }
        let n = self.int.intern("_t");
        let l = self.new_local(n, ty);
        // Live from where the value is taken, over the statements after it.
        self.locals[l as usize].start = m.pos;
        self.write_local(l, e);
        if let Some(block) = self.blocks.last_mut()
            && let Some(w) = block.pop()
        {
            block.insert(m.len, w);
        }
        m.len += 1;
        self.read_local(l)
    }

    /// [`Self::settle`] for each value.
    pub(crate) fn settle_all(&mut self, m: &mut Mark, vals: &mut [(ExprId, Type)]) {
        for v in vals.iter_mut() {
            v.0 = self.settle(m, v.0, v.1);
        }
    }

    /// Could running statements with effects `fx` change the value of `e`?
    fn changed_by(&self, e: ExprId, fx: &Effects) -> bool {
        match self.b.get(e) {
            Expr::Num(_)
            | Expr::Literal(..)
            | Expr::Text(_)
            | Expr::VarRef(..)
            | Expr::SubRef(_) => false,
            Expr::Global(v) => fx.var(VarScope::Global, *v),
            Expr::Player(p, v) => fx.var(VarScope::Player, *v) || self.changed_by(*p, fx),
            Expr::Value(v, args) => {
                let f = catalog().value(*v);
                // Values of arguments only, and the event player, which
                // stays the same for the whole run of the rule.
                let pure = (f.tags.has(Tags::CONST) && !f.tags.has(Tags::CTX))
                    || *v == self.sp.event_player;
                (!pure && (fx.world || fx.all)) || args.iter().any(|&a| self.changed_by(a, fx))
            }
        }
    }

    /// True if running `stmts` changes nothing but locals created since
    /// `m`, so that running them when Rust would not is unobservable. A
    /// local that existed before (the caller's, written through `&mut self`
    /// or a push) can be read later: its writes are effects.
    pub(crate) fn local_only_since(&self, stmts: &[Stmt], m: &Mark) -> bool {
        let first = VIRTUAL_BASE.saturating_add(u16::try_from(m.locals).unwrap_or(u16::MAX));
        Effects::of(self.sp, &self.b, stmts).local_only(first)
    }

    /// True if `stmts` are straight-line writes of locals created since
    /// `m`: no loop, `If` or jump, and nothing but those locals changes
    /// (see [`Self::local_only_since`]). Running them when Rust would not
    /// is unobservable and ends: a branch that is not taken can run them.
    /// A loop or an `If` could run long (or forever) on values the branch
    /// would never see, so it runs only where the branch is taken.
    pub(crate) fn plain_since(&self, stmts: &[Stmt], m: &Mark) -> bool {
        stmts.iter().all(|s| {
            matches!(s, Stmt::Action { id, .. }
                if *id != self.sp.r#break && *id != self.sp.r#continue)
        }) && self.local_only_since(stmts, m)
    }

    /// The variables `stmts` write (a player variable for any player).
    pub(crate) fn vars_written(&self, stmts: &[Stmt]) -> Vec<(VarScope, VarIdx)> {
        Effects::of(self.sp, &self.b, stmts).vars
    }

    /// Puts statements taken by [`Self::take_since`] back, unchanged.
    pub(crate) fn restore(&mut self, stmts: Vec<Stmt>) {
        if let Some(b) = self.blocks.last_mut() {
            b.extend(stmts);
        }
    }

    /// The statements emitted since `m`.
    pub(crate) fn stmts_since(&self, m: &Mark) -> &[Stmt] {
        match self.blocks.last() {
            Some(b) if m.len < b.len() => &b[m.len..],
            _ => &[],
        }
    }

    /// Takes the statements emitted since `m` out of the current block.
    pub(crate) fn take_since(&mut self, m: &Mark) -> Vec<Stmt> {
        match self.blocks.last_mut() {
            Some(b) if m.len < b.len() => b.split_off(m.len),
            _ => Vec::new(),
        }
    }

    /// A conditional value: `branches` are (condition, statements, value)
    /// tried in order, `default` the value when none holds. When no branch
    /// has statements this is the `If-Then-Else` value the Workshop
    /// evaluates; otherwise an `If` statement, emitted at `m`, computes the
    /// value into a local, so each branch's statements run only when it is
    /// taken.
    pub(crate) fn branch_value(
        &mut self,
        m: Mark,
        branches: Vec<(ExprId, Vec<Stmt>, ExprId)>,
        default: (Vec<Stmt>, ExprId),
        ty: Type,
    ) -> ExprId {
        // Straight-line statements that change only their own locals can
        // all run, as they did before this was ordered: the value is the
        // same, and so is the output for programs it does not concern.
        let plain =
            branches.iter().all(|b| self.plain_since(&b.1, &m)) && self.plain_since(&default.0, &m);
        if plain {
            let (rest, last) = default;
            let mut vals = Vec::with_capacity(branches.len());
            for (c, stmts, v) in branches {
                self.restore(stmts);
                vals.push((c, v));
            }
            self.restore(rest);
            let ite = self.sp.if_then_else;
            let mut acc = last;
            for (c, v) in vals.into_iter().rev() {
                acc = self.b.value(ite, &[c, v, acc]);
            }
            return acc;
        }
        let n = self.int.intern("_t");
        let l = self.new_local(n, ty);
        self.locals[l as usize].start = m.pos;
        let mut arms = Vec::with_capacity(branches.len());
        for (c, mut body, v) in branches {
            body.push(self.store(l, v));
            arms.push((c, body));
        }
        let (mut els, v) = default;
        els.push(self.store(l, v));
        let mut arms = arms.into_iter();
        let (cond, then) = arms.next().expect("a conditional value has a branch");
        self.emit(Stmt::If {
            cond,
            then,
            elifs: arms.collect(),
            els: Some(els),
            src: Src::NONE,
        });
        self.read_local(l)
    }

    /// [`Self::branch_value`] for a struct: the fields of the branch taken
    /// when `cond` holds, and those of the other. See
    /// [`Self::branch_leaves_n`].
    pub(crate) fn branch_leaves(
        &mut self,
        m: Mark,
        cond: ExprId,
        then: (Vec<Stmt>, Vec<Leaf>),
        els: (Vec<Stmt>, Vec<Leaf>),
    ) -> Vec<Leaf> {
        let (then_stmts, tl) = then;
        self.branch_leaves_n(m, vec![(cond, then_stmts, tl)], els)
    }

    /// [`Self::branch_value`] for a struct and any number of branches:
    /// `branches` are (condition, statements, fields) tried in order,
    /// `default` the fields when none holds. Without statements, or with
    /// straight-line ones that change only their own locals, each field is a chain of
    /// `If-Then-Else`; otherwise an `If` statement, emitted at `m`, copies
    /// the fields of the branch taken into locals. Every branch has the
    /// same number of fields.
    pub(crate) fn branch_leaves_n(
        &mut self,
        m: Mark,
        branches: Vec<(ExprId, Vec<Stmt>, Vec<Leaf>)>,
        default: (Vec<Stmt>, Vec<Leaf>),
    ) -> Vec<Leaf> {
        let (else_stmts, fl) = default;
        let ite = self.sp.if_then_else;
        // The counts differ only in a tree with errors.
        let width = branches
            .iter()
            .map(|b| b.2.len())
            .fold(fl.len(), usize::min);
        let plain = branches.iter().all(|b| self.plain_since(&b.1, &m))
            && self.plain_since(&else_stmts, &m);
        if plain {
            let mut arms = Vec::with_capacity(branches.len());
            for (c, stmts, leaves) in branches {
                self.restore(stmts);
                arms.push((c, leaves));
            }
            self.restore(else_stmts);
            return (0..width)
                .map(|i| {
                    let t = self.leaf_ty(&arms[0].1[i]);
                    // Read in source order, the last arm last.
                    let vals: Vec<ExprId> =
                        arms.iter().map(|(_, ls)| self.leaf_read(&ls[i])).collect();
                    let mut acc = self.leaf_read(&fl[i]);
                    for ((c, _), v) in arms.iter().zip(vals).rev() {
                        acc = self.b.value(ite, &[*c, v, acc]);
                    }
                    Leaf::V(acc, t)
                })
                .collect();
        }
        let n = self.int.intern("_t");
        let mut bodies: Vec<(ExprId, Vec<Stmt>)> = Vec::with_capacity(branches.len());
        let mut leaf_sets: Vec<Vec<Leaf>> = Vec::with_capacity(branches.len());
        for (c, stmts, leaves) in branches {
            bodies.push((c, stmts));
            leaf_sets.push(leaves);
        }
        let mut else_body = else_stmts;
        let mut out = Vec::with_capacity(fl.len());
        for (i, b) in fl.iter().enumerate().take(width) {
            let t = self.leaf_ty(&leaf_sets[0][i]);
            let l = self.new_local(n, t);
            self.locals[l as usize].start = m.pos;
            for (body, ls) in bodies.iter_mut().zip(&leaf_sets) {
                let x = self.leaf_read(&ls[i]);
                let st = self.store(l, x);
                body.1.push(st);
            }
            let y = self.leaf_read(b);
            else_body.push(self.store(l, y));
            out.push((l, t));
        }
        let mut arms = bodies.into_iter();
        let (cond, then) = arms.next().expect("a conditional value has a branch");
        self.emit(Stmt::If {
            cond,
            then,
            elifs: arms.collect(),
            els: Some(else_body),
            src: Src::NONE,
        });
        out.into_iter()
            .map(|(l, t)| Leaf::V(self.read_local(l), t))
            .collect()
    }

    /// [`Self::branch_value`] for values that are structs' fields (`ty` a
    /// struct) or single values. Branches that disagree (an error was
    /// reported for one) give an error value.
    pub(crate) fn branch_val(
        &mut self,
        m: Mark,
        branches: Vec<(ExprId, Vec<Stmt>, Val)>,
        default: (Vec<Stmt>, Val),
        ty: Type,
    ) -> Val {
        let (dstmts, dv) = default;
        let Val::A(_, dl) = dv else {
            let Val::S(d, _) = dv else { unreachable!() };
            let mut singles = Vec::with_capacity(branches.len());
            for (c, s, v) in branches {
                match v {
                    Val::S(e, _) => singles.push((c, s, e)),
                    Val::A(..) => return Val::S(self.b.null(), Type::ERROR),
                }
            }
            return Val::S(self.branch_value(m, singles, (dstmts, d), ty), ty);
        };
        let mut sets = Vec::with_capacity(branches.len());
        for (c, s, v) in branches {
            match v {
                Val::A(_, l) if l.len() == dl.len() => sets.push((c, s, l)),
                _ => return Val::S(self.b.null(), Type::ERROR),
            }
        }
        Val::A(ty, self.branch_leaves_n(m, sets, (dstmts, dl)))
    }

    /// [`Lowerer::settle`] for every value of `v`, struct fields included.
    /// A field read through its variable becomes a copy only when the
    /// statements since `m` could change it.
    pub(crate) fn settle_val(&mut self, m: &mut Mark, v: Val) -> Val {
        match v {
            Val::S(e, t) => Val::S(self.settle(m, e, t), t),
            Val::A(t, leaves) => {
                let leaves = leaves.into_iter().map(|l| self.settle_leaf(m, l)).collect();
                Val::A(t, leaves)
            }
        }
    }

    /// [`Lowerer::settle`] for one struct field.
    pub(crate) fn settle_leaf(&mut self, m: &mut Mark, l: Leaf) -> Leaf {
        let ty = self.leaf_ty(&l);
        let e = self.leaf_read(&l);
        let s = self.settle(m, e, ty);
        if s == e { l } else { Leaf::V(s, ty) }
    }

    /// Settles every field filled so far.
    pub(crate) fn settle_leaves(&mut self, m: &mut Mark, out: &mut [Option<Leaf>]) {
        for slot in out.iter_mut() {
            if let Some(l) = slot.take() {
                *slot = Some(self.settle_leaf(m, l));
            }
        }
    }

    /// The statement writing `v` to local `l`, not emitted.
    fn store(&mut self, l: u32, v: ExprId) -> Stmt {
        self.write_local(l, v);
        self.blocks
            .last_mut()
            .and_then(Vec::pop)
            .expect("write_local emits into the current block")
    }
}

/// How many times evaluating `e` may read the name `sym`: each mention
/// once, and a mention inside a closure, which runs once per element, as
/// many (2). Shadowing is not considered, so this may count too many.
pub(crate) fn reads_of(
    ast: &overrust_syntax::ast::Ast,
    e: overrust_syntax::ast::ExprId,
    sym: overrust_syntax::Sym,
) -> usize {
    use overrust_syntax::ast::ExprKind as K;
    let r = |x| reads_of(ast, x, sym);
    let args = |a: &[overrust_syntax::ast::Arg]| a.iter().map(|a| r(a.value)).sum::<usize>();
    match &ast.expr(e).kind {
        K::Name(i) => usize::from(i.sym == sym),
        K::Path(segs) => usize::from(segs.first().is_some_and(|i| i.sym == sym)),
        K::Num(_) | K::Str(_) | K::Bool(_) | K::Null | K::Error => 0,
        K::Call { callee, args: a } => r(*callee) + args(a),
        K::MethodCall { recv, args: a, .. } => r(*recv) + args(a),
        K::Macro { args: a, .. } => args(a),
        K::Field { base, .. } => r(*base),
        K::Index { base, index } => r(*base) + r(*index),
        K::Unary { expr, .. } | K::Paren(expr) | K::Try(expr) | K::Cast { expr, .. } => r(*expr),
        K::Binary { lhs, rhs, .. } => r(*lhs) + r(*rhs),
        K::Range { lo, hi, .. } => r(*lo) + r(*hi),
        K::Array(xs) => xs.iter().map(|&x| r(x)).sum(),
        K::If {
            cond, then, els, ..
        } => r(*cond) + r(*then) + r(*els),
        K::Match { scrutinee, arms } => {
            r(*scrutinee)
                + arms
                    .iter()
                    .map(|a| a.patterns.iter().map(|&p| r(p)).sum::<usize>() + r(a.value))
                    .sum::<usize>()
        }
        K::Lambda { body, .. } => 2 * r(*body),
        K::Struct { fields, base, .. } => {
            fields.iter().map(|f| r(f.value)).sum::<usize>() + base.map_or(0, r)
        }
    }
}

/// [`reads_of`] for a function body: its statements' expressions.
pub(crate) fn reads_in_block(
    ast: &overrust_syntax::ast::Ast,
    b: &overrust_syntax::ast::Block,
    sym: overrust_syntax::Sym,
) -> usize {
    b.stmts.iter().map(|s| reads_in_stmt(ast, s, sym)).sum()
}

fn reads_in_stmt(
    ast: &overrust_syntax::ast::Ast,
    s: &overrust_syntax::ast::Stmt,
    sym: overrust_syntax::Sym,
) -> usize {
    use overrust_syntax::ast::{Else, StmtKind};
    match &s.kind {
        StmtKind::Expr(e) | StmtKind::Return(Some(e)) => reads_of(ast, *e, sym),
        StmtKind::If {
            cond, then, els, ..
        } => {
            reads_of(ast, *cond, sym)
                + reads_in_block(ast, then, sym)
                + match els {
                    Some(Else::Block(b)) => reads_in_block(ast, b, sym),
                    Some(Else::If(s)) => reads_in_stmt(ast, s, sym),
                    None => 0,
                }
        }
        // Expression functions hold no other statements; count them as
        // many reads so that a caller stays cautious.
        _ => 2,
    }
}
