//! Statement lowering.

use super::*;
use overrust_syntax::ast::{
    AssignOp, Block, Else, ExprId as AstExpr, ExprKind, MatchArm, StmtKind,
};

/// Whether every way through `s` ends in a `return` that runs (one not
/// `#[disabled]`). A `match` needs a `_` arm: without one a value no arm
/// names runs none. A `break` or `continue` before the `return` only
/// happens in a loop, where E0464 already counts every read.
fn returns(s: &overrust_syntax::ast::Stmt) -> bool {
    if s.disabled {
        return false;
    }
    let block = |b: &Block| b.stmts.iter().any(returns);
    match &s.kind {
        StmtKind::Return(_) => true,
        StmtKind::Block(b) => block(b),
        StmtKind::If {
            then,
            els: Some(els),
            ..
        } => {
            block(then)
                && match els {
                    Else::Block(b) => block(b),
                    Else::If(s) => returns(s),
                }
        }
        StmtKind::Match { arms, .. } => {
            arms.iter().any(|a| a.wildcard) && arms.iter().all(|a| block(&a.body))
        }
        _ => false,
    }
}

/// An assignable location.
#[derive(Clone, Copy, Debug)]
pub enum PlaceBase {
    Global(VarIdx),
    Player(ExprId, VarIdx),
    Local(u32),
}

/// A nested array element `a[i]..[j]`, lowered but not yet copied.
#[derive(Clone, Debug)]
pub struct Nested {
    /// The variable, without an index.
    base: Place,
    /// The indices, outermost first.
    idx: Vec<ExprId>,
    /// The type at each level: the variable's, then each element's.
    tys: Vec<Type>,
}

impl Nested {
    /// Whether a row of a player variable is copied and stored back.
    pub(crate) fn copies_a_players_row(&self) -> bool {
        self.idx.len() > 1 && matches!(self.base.base, PlaceBase::Player(..))
    }

    /// The type of the innermost element named (the array a method changes).
    pub(crate) fn last_ty(&self) -> Type {
        self.tys.last().copied().unwrap_or(Type::ANY)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub base: PlaceBase,
    pub index: Option<ExprId>,
    pub ty: Type,
}

impl<'a> Lowerer<'a> {
    pub fn block(&mut self, b: &Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if let StmtKind::LetElse { name, init, .. } = &s.kind {
                // The name of a `let Some(x) = v else` is read for the rest
                // of the block: may it read `v` itself rather than a copy?
                self.let_rest = self
                    .plain_variable(*init)
                    .map(|src| self.keeps_variable(&b.stmts[i + 1..], src, name.sym));
            }
            self.stmt(s);
        }
    }

    /// Lowers a loop body, without `Continue` actions (see [`super::cont`]).
    pub(crate) fn loop_body(&mut self, b: &Block) -> Vec<Stmt> {
        let body = self.sub_block(b);
        let cont = self.sp.r#continue;
        // `continue` moves the statements after it into the branches that
        // fall through, so a raw `skip` over them would land elsewhere.
        if super::cont::continues(&body, cont)
            && super::cont::has_action(&body, &[self.sp.skip, self.sp.skip_if])
        {
            self.err(
                "E0487",
                "`skip` and `skip_if` cannot be used in a loop that uses `continue`",
                b.span,
            )
            .with_note(
                "`continue` is compiled by moving the statements after it, which changes the number of actions a skip jumps over",
            )
            .with_help("use `if` instead of `skip`, or restructure the loop without `continue`");
        }
        super::cont::eliminate(body, cont)
    }

    /// Lowers a nested block into its own statement list.
    pub fn sub_block(&mut self, b: &Block) -> Vec<Stmt> {
        self.blocks.push(Vec::new());
        self.flow_frames.push(Vec::new());
        self.push_scope();
        self.block(b);
        self.pop_scope();
        // Calls the block did not leave the subroutine after go on after it.
        let open = self.flow_frames.pop().unwrap_or_default();
        if let Some(f) = self.flow_frames.last_mut() {
            f.extend(open);
        }
        self.blocks.pop().unwrap_or_default()
    }

    /// Lowers one statement; what it emits is stamped with its position.
    pub fn stmt(&mut self, s: &overrust_syntax::ast::Stmt) {
        let at = self.origin_at(s.span);
        let outer = std::mem::replace(&mut self.cur_src, at);
        // A statement inside a live argument (an inlined body) runs once,
        // in Rust order: settling applies again.
        let live = std::mem::take(&mut self.live_args);
        let base = std::mem::take(&mut self.live_base);
        let outer_live = self.live_outer;
        if live > 0 && outer_live.is_none() {
            self.live_outer = Some(self.inline_stack.last().copied());
        }
        self.stmt_at(s);
        self.live_outer = outer_live;
        self.live_base = base;
        self.live_args = live;
        self.cur_src = outer;
    }

    fn stmt_at(&mut self, s: &overrust_syntax::ast::Stmt) {
        if s.doc.is_none() && !s.disabled {
            return self.stmt_kind(s);
        }
        if s.disabled && matches!(s.kind, StmtKind::Let { .. }) {
            // The compiler may fold the local to its value, which the game
            // would never have set.
            self.err("E0113", "a `let` cannot be disabled", s.span)
                .with_help("disable the statements that use it, or remove it");
            // Declared anyway, so its uses are not reported as unknown.
            return self.stmt_kind(s);
        }
        let first = self.blocks.last().map_or(0, Vec::len);
        self.stmt_kind(s);
        let Some(b) = self.blocks.last_mut() else {
            return;
        };
        let from = first.min(b.len());
        let new = &mut b[from..];
        if let (Some(doc), Some(Stmt::Action { comment, .. })) = (&s.doc, new.first_mut()) {
            *comment = Some(doc.replace('\n', " ").into());
        }
        if s.disabled {
            let mut structured = false;
            for st in new.iter_mut() {
                match st {
                    Stmt::Action { disabled, .. } => *disabled = true,
                    _ => structured = true,
                }
            }
            if structured {
                self.err(
                    "E0113",
                    "`#[disabled]` can only disable statements that compile to plain actions",
                    s.span,
                )
                .with_note(
                    "the Workshop disables single actions; this statement compiles to a block",
                )
                .with_help("disable the statements inside the block instead, or the whole rule");
            }
        }
    }

    fn stmt_kind(&mut self, s: &overrust_syntax::ast::Stmt) {
        match &s.kind {
            StmtKind::Let { name, ty, init, .. } => {
                self.let_stmt(*name, ty.as_ref(), *init, s.span)
            }
            StmtKind::Assign { op, target, value } => self.assign(*op, *target, *value, s.span),
            StmtKind::Expr(e) => self.expr_stmt(*e),
            StmtKind::If {
                cond,
                then,
                els,
                bind: None,
                pat: None,
            } => {
                self.if_stmt(*cond, then, els.as_ref());
                self.returns_on_every_path(s);
            }
            StmtKind::If {
                cond,
                then,
                els,
                bind: Some(name),
                ..
            } => {
                self.if_let(*name, *cond, then, els.as_ref());
                self.returns_on_every_path(s);
            }
            StmtKind::If {
                cond,
                then,
                els,
                bind: None,
                pat: Some(pat),
            } => {
                self.enum_if_let(*pat, *cond, then, els.as_ref());
                self.returns_on_every_path(s);
            }
            StmtKind::LetElse { name, init, els } => self.let_else(*name, *init, els, s.span),
            StmtKind::While { cond, body } => {
                self.begin_loop();
                let c = self.loop_cond(*cond);
                let body = self.loop_body(body);
                self.emit(Stmt::While {
                    cond: c,
                    body,
                    src: Src::NONE,
                });
                self.end_loop();
            }
            StmtKind::Loop { body } => {
                let c = self.b.bool(true);
                self.begin_loop();
                let body = self.loop_body(body);
                self.emit(Stmt::While {
                    cond: c,
                    body,
                    src: Src::NONE,
                });
                self.end_loop();
            }
            StmtKind::For {
                var,
                bind: ForBind::Local,
                iter,
                step,
                body,
            } => self.for_stmt(*var, *iter, *step, body, s.span),
            StmtKind::For {
                var,
                bind,
                iter,
                step,
                body,
            } => self.for_in_variable(*var, *bind, *iter, *step, body),
            StmtKind::Match { scrutinee, arms } => {
                self.match_stmt(*scrutinee, arms, s.span);
                self.returns_on_every_path(s);
            }
            StmtKind::Break | StmtKind::Continue => {
                let brk = matches!(s.kind, StmtKind::Break);
                if self.loop_depth == 0 {
                    self.err(
                        "E0472",
                        format!(
                            "`{}` outside of a loop",
                            if brk { "break" } else { "continue" }
                        ),
                        s.span,
                    );
                    return;
                }
                let a = if brk {
                    self.sp.r#break
                } else {
                    self.sp.r#continue
                };
                self.emit(action(a, &[]));
            }
            StmtKind::Return(v) if self.fn_exit.is_some() => self.early_return(*v, s.span),
            StmtKind::Return(v) if self.in_subroutine && self.cur_sub.is_some() => {
                self.sub_return(*v, s.span);
                // A disabled `return` does not run: what follows it does.
                if !s.disabled {
                    self.calls_end_here();
                }
            }
            StmtKind::Return(v) => {
                if let Some(v) = v {
                    self.err(
                        "E0473",
                        "rules and subroutines cannot return a value",
                        self.span_of(*v),
                    );
                }
                self.emit(action(self.sp.abort, &[]));
            }
            StmtKind::Block(b) => {
                self.push_scope();
                self.block(b);
                self.pop_scope();
            }
        }
    }

    /// For E0464: every call in this block so far, outside loops, is
    /// followed by the subroutine's `return`; no read lowered after this
    /// point runs after them.
    fn calls_end_here(&mut self) {
        let exit = self.sub_reads.len();
        if let Some(f) = self.flow_frames.last_mut() {
            for i in f.drain(..) {
                self.sub_flow[i].exit = Some(exit);
            }
        }
    }

    /// After an `if` or `match` in a subroutine's own body: when every arm
    /// returns, the calls before it (and in it) end with it, as after a
    /// `return` in this block.
    fn returns_on_every_path(&mut self, s: &overrust_syntax::ast::Stmt) {
        if self.fn_exit.is_none() && self.in_subroutine && self.cur_sub.is_some() && returns(s) {
            self.calls_end_here();
        }
    }

    /// `return` in an inlined function that returns early (see `fn_exit`).
    fn early_return(&mut self, v: Option<AstExpr>, span: Span) {
        let Some(ret) = self.fn_exit else { return };
        if self.loop_depth > 0 {
            self.err(
                "E0461",
                "`return` inside a loop of an inlined function is not supported",
                span,
            )
            .with_note("the Workshop's `Break` leaves only the innermost loop")
            .with_help("set a flag and `break`, or make the function a `#[subroutine]`");
            return;
        }
        if let Some((rt, _)) = self.fn_exit_agg.clone() {
            match v {
                Some(v) => {
                    let val = self.val(v, Some(rt));
                    self.check_val(rt, &val, self.span_of(v));
                    self.store_exit(val, span);
                }
                None => {
                    let t = self.ty_str(rt);
                    self.err(
                        "E0462",
                        format!("`return` needs a value of type `{t}`"),
                        span,
                    );
                }
            }
            self.emit(action(self.sp.r#break, &[]));
            return;
        }
        match (v, ret) {
            (Some(v), Some((l, rt))) => {
                let (e, t) = self.expr(v, Some(rt));
                self.check_assign(rt, t, self.span_of(v));
                self.write_local(l, e);
            }
            (Some(v), None) => {
                self.expr(v, None);
                self.err(
                    "E0473",
                    "a function without a return type cannot return a value",
                    self.span_of(v),
                )
                .with_help("declare the type: `fn name(...) -> Type`");
            }
            (None, Some((_, rt))) => {
                let t = self.ty_str(rt);
                self.err(
                    "E0462",
                    format!("`return` needs a value of type `{t}`"),
                    span,
                );
            }
            (None, None) => {}
        }
        self.emit(action(self.sp.r#break, &[]));
    }

    /// Loop conditions are re-evaluated by the Workshop, so they cannot
    /// depend on statements emitted before the loop.
    fn loop_cond(&mut self, cond: AstExpr) -> ExprId {
        if self.calls_sub(cond) {
            self.err(
                "E0457",
                "a loop condition cannot call a subroutine",
                self.span_of(cond),
            )
            .with_note("the Workshop re-evaluates the condition without running actions")
            .with_help("use `loop { if !f() { break; } ... }`");
            return self.b.bool(false);
        }
        let saved = std::mem::replace(&mut self.in_condition, true);
        let (c, t) = self.expr(cond, Some(Type::BOOL));
        self.in_condition = saved;
        self.expect_bool(t, self.span_of(cond));
        c
    }

    /// The exclusive stop of `..=stop`: one past it in the direction the
    /// loop counts (`stop + 1` counting up, `stop - 1` counting down).
    fn inclusive_stop(&mut self, stop: ExprId, step: ExprId) -> ExprId {
        let one = self.b.num(1.0);
        let folded = crate::opt::fold_expr(&mut self.b, step);
        let delta = match self.b.get(folded) {
            Expr::Num(n) if *n < 0.0 => self.b.num(-1.0),
            Expr::Num(_) => one,
            _ => {
                let zero = self.b.num(0.0);
                let neg = self.b.num(-1.0);
                let down = self.b.compare(step, "Lt", zero);
                self.b.value(self.sp.if_then_else, &[down, neg, one])
            }
        };
        let e = self.b.value(self.sp.add, &[stop, delta]);
        crate::opt::fold_expr(&mut self.b, e)
    }

    /// A range loop's step (1 if none); a constant 0 never ends the loop.
    fn for_step(&mut self, step: Option<AstExpr>) -> ExprId {
        let Some(s) = step else {
            return self.b.num(1.0);
        };
        let e = self.expr(s, Some(Type::NUMBER)).0;
        let folded = crate::opt::fold_expr(&mut self.b, e);
        if matches!(self.b.get(folded), Expr::Num(n) if *n == 0.0) {
            self.warn("W0107", "a step of 0: the loop never ends", self.span_of(s))
                .with_help("use `loop { }` for a loop that runs until `break`");
        }
        e
    }

    fn let_stmt(
        &mut self,
        name: Ident,
        ty: Option<&overrust_syntax::ast::Type>,
        init: Option<AstExpr>,
        span: Span,
    ) {
        let declared = ty.map(|t| self.resolve_type(t));
        let Some(init) = init else {
            self.err("E0471", "`let` requires an initial value", span)
                .with_help("e.g. `let x = 0;`");
            return;
        };
        if self.in_condition {
            self.err("E0474", "`let` is not allowed here", span);
            return;
        }
        if declared.is_some_and(|t| t.is_struct()) || self.peek_struct(init).is_some() {
            self.let_struct(name, declared, init);
            return;
        }
        let (v, t) = self.expr(init, declared);
        if let Some(d) = declared {
            self.check_assign(d, t, self.span_of(init));
        }
        let ty = declared.unwrap_or(t);
        // A constant-only enum (`HudLocation::Left`) has no value in the
        // game: it can be named, never stored.
        if let Base::Literal(_) = ty.base
            && ty.depth == 0
        {
            // Bound as a constant: assigning to it later is E0475. (Not
            // `assigned_later`, which counts passing it to a call.)
            if matches!(self.b.get(v), Expr::Literal(..)) {
                self.bind_value(name, v, ty, false);
            } else {
                let s = self.ty_str(ty);
                self.err(
                    "E0451",
                    format!("a `{s}` constant cannot be stored in a variable"),
                    self.span_of(init),
                )
                .with_help("write the constant where it is used, or bind one constant with `let` and never assign it");
                let null = self.b.null();
                self.bind_value(name, null, Type::ERROR, false);
            }
            return;
        }
        // Immutable constants need no variable at all.
        if crate::opt::is_constant(&self.b, v) && !self.assigned_later(name.sym, name.span) {
            self.bind_value(name, v, ty, false);
            return;
        }
        let l = self.new_local(name.sym, ty);
        self.write_local(l, v);
        self.bind_at(name, Binding::Local(l), false);
    }

    /// Conservative: is `sym` the target of any assignment, or passed to a
    /// call, in the body that declares it at `at`? Positions are not
    /// tracked, so any such statement anywhere in that body disables
    /// constant binding. Only that body: what another body (one never
    /// called, too) does with a name of its own must not change this one.
    fn assigned_later(&self, sym: Sym, at: Span) -> bool {
        // The answer depends on the name and the body only, so every
        // assigned name of a body is collected once: scanning the body for
        // each `let` was quadratic in a long rule.
        type Names = overrust_syntax::FxHashMap<Sym, ()>;
        fn scan(ast: &Ast, b: &Block, out: &mut Names) {
            b.stmts.iter().for_each(|s| scan_stmt(ast, s, out));
        }
        /// The name an assignment target's place starts from.
        fn root(ast: &Ast, e: AstExpr) -> Option<Sym> {
            match &ast.expr(e).kind {
                ExprKind::Name(id) => Some(id.sym),
                ExprKind::Index { base, .. }
                | ExprKind::Paren(base)
                | ExprKind::Field { base, .. } => root(ast, *base),
                _ => None,
            }
        }
        fn mutates(ast: &Ast, e: AstExpr, out: &mut Names) {
            match &ast.expr(e).kind {
                ExprKind::MethodCall { recv, .. } => out.extend(root(ast, *recv).map(|s| (s, ()))),
                ExprKind::Call { args, .. } => out.extend(
                    args.iter()
                        .filter_map(|a| root(ast, a.value))
                        .map(|s| (s, ())),
                ),
                _ => {}
            }
        }
        fn scan_stmt(ast: &Ast, s: &overrust_syntax::ast::Stmt, out: &mut Names) {
            match &s.kind {
                StmtKind::Assign { target, .. } => out.extend(root(ast, *target).map(|s| (s, ()))),
                StmtKind::Expr(e) => mutates(ast, *e, out),
                StmtKind::If { then, els, .. } => {
                    scan(ast, then, out);
                    match els {
                        Some(Else::Block(b)) => scan(ast, b, out),
                        Some(Else::If(s)) => scan_stmt(ast, s, out),
                        None => {}
                    }
                }
                StmtKind::While { body, .. }
                | StmtKind::Loop { body }
                | StmtKind::LetElse { els: body, .. }
                | StmtKind::Block(body) => scan(ast, body, out),
                StmtKind::For { var, body, .. } => {
                    out.insert(var.sym, ());
                    scan(ast, body, out)
                }
                StmtKind::Match { arms, .. } => arms.iter().for_each(|a| scan(ast, &a.body, out)),
                _ => {}
            }
        }
        let own = self.own_body(at);
        let key = own.first().map_or((0, 0), |b| (b.span.lo, b.span.hi));
        let key = if own.len() == 1 {
            key
        } else {
            (u32::MAX, u32::from(self.testing))
        };
        let mut cache = self.assigned.borrow_mut();
        cache
            .entry(key)
            .or_insert_with(|| {
                let mut out = Names::default();
                own.iter().for_each(|b| scan(self.ast, b, &mut out));
                out
            })
            .contains_key(&sym)
    }

    /// Resolves an assignment target.
    pub fn place(&mut self, e: AstExpr) -> Option<Place> {
        let span = self.span_of(e);
        match &self.ast.expr(e).kind {
            ExprKind::Paren(inner) => self.place(*inner),
            ExprKind::Name(id) => {
                if let Some((b, decl)) = self.lookup_decl(id.sym) {
                    self.note_binding(*id, b, decl);
                    return match b {
                        Binding::Local(l) => Some(Place {
                            base: PlaceBase::Local(l),
                            index: None,
                            ty: self.locals[l as usize].ty,
                        }),
                        Binding::Agg(a) => {
                            let t = self.agg_binds[a as usize].ty;
                            self.not_scalar(t, span);
                            None
                        }
                        _ => {
                            let n = self.name(id.sym).to_string();
                            self.err("E0475", format!("cannot assign to `{n}`"), span)
                                .with_note("function parameters bound to constants, loop elements, closure parameters and `let`s of a constant-only enum (`HudLocation::Left`) are read-only");
                            None
                        }
                    };
                }
                if let Some(r) = self.item(id).copied() {
                    self.note_item(id.span, r);
                }
                match self.item(id).copied() {
                    Some(ItemRef::Global(g)) => {
                        let g = &self.globals[g as usize];
                        Some(Place {
                            base: PlaceBase::Global(g.idx),
                            index: None,
                            ty: g.ty,
                        })
                    }
                    Some(ItemRef::Player(p)) => {
                        if !self.has_player(id.sym, span) {
                            let n = self.name(id.sym).to_string();
                            self.err(
                                "E0407",
                                format!("player variable `{n}` used without a player"),
                                span,
                            )
                            .with_help(format!("write `some_player.{n} = ...`"));
                            return None;
                        }
                        let (idx, ty) = (self.players[p as usize].idx, self.players[p as usize].ty);
                        let ep = self.b.value0(self.sp.event_player);
                        self.warn_left_var(ep, *id);
                        Some(Place {
                            base: PlaceBase::Player(ep, idx),
                            index: None,
                            ty,
                        })
                    }
                    Some(ItemRef::Const(_)) => {
                        let n = self.name(id.sym).to_string();
                        self.err("E0476", format!("cannot assign to constant `{n}`"), span);
                        None
                    }
                    Some(ItemRef::StructVar(k)) => {
                        let t = self.struct_vars[k as usize].ty;
                        self.not_scalar(t, span);
                        None
                    }
                    _ => {
                        let n = self.name(id.sym).to_string();
                        self.unknown_name(&n, id.span);
                        None
                    }
                }
            }
            ExprKind::Field { base, .. } if self.peek_struct(*base).is_some() => {
                let (ft, mut places) = self.place_leaves(e)?;
                if ft.is_struct() || places.len() != 1 {
                    self.not_scalar(ft, span);
                    return None;
                }
                places.pop()
            }
            ExprKind::Field { base, field } => {
                if let Some(r @ ItemRef::Player(_)) = self.item(field).copied() {
                    self.note_item(field.span, r);
                }
                let Some(ItemRef::Player(p)) = self.item(field).copied() else {
                    let n = self.name(field.sym).to_string();
                    self.err(
                        "E0477",
                        format!("`{n}` is not a player variable"),
                        field.span,
                    )
                    .with_help(format!("declare it with `player {n}: Type;`"));
                    return None;
                };
                let players = Some(Type::of(Base::Players));
                let (pl, pt) = self.worked_out_once(|l| l.expr(*base, players));
                if !Type::of(Base::Players).accepts(pt) {
                    let s = self.ty_str(pt);
                    let d = self.err(
                        "E0419",
                        format!("player variable assigned on a value of type `{s}`"),
                        self.span_of(*base),
                    );
                    if let Some(h) = super::option::unwrap_help(Type::of(Base::Players), pt) {
                        d.help.push(h.into());
                    }
                }
                self.note_target(pl, pt);
                self.warn_left_var(pl, *field);
                let (idx, ty) = (self.players[p as usize].idx, self.players[p as usize].ty);
                Some(Place {
                    base: PlaceBase::Player(pl, idx),
                    index: None,
                    ty,
                })
            }
            ExprKind::Index { base, index } => {
                let mut p = self.place(*base)?;
                if p.index.is_some() {
                    self.err(
                        "E0478",
                        "nested index assignment is not supported by the Workshop",
                        span,
                    )
                    .with_help("copy the inner array to a variable, modify it, and assign it back");
                    return None;
                }
                if !p.ty.is_array_like() {
                    let s = self.ty_str(p.ty);
                    self.err(
                        "E0401",
                        format!("cannot index into a value of type `{s}`"),
                        self.span_of(*base),
                    );
                }
                let (i, it) = self.expr(*index, Some(Type::NUMBER));
                if !Type::NUMBER.accepts(it) {
                    self.err(
                        "E0402",
                        "array index must be a `Number`",
                        self.span_of(*index),
                    );
                }
                p.index = Some(i);
                p.ty = p.ty.elem();
                Some(p)
            }
            _ => {
                self.err("E0470", "invalid assignment target", span)
                    .with_help("assign to a variable, `player.var`, or `array[index]`");
                None
            }
        }
    }

    /// Normalises a place to (player, scope, var).
    fn place_parts(&mut self, p: &Place) -> (Option<ExprId>, VarScope, VarIdx) {
        match p.base {
            PlaceBase::Global(v) => (None, VarScope::Global, v),
            PlaceBase::Player(pl, v) => (Some(pl), VarScope::Player, v),
            PlaceBase::Local(l) => {
                self.touch_local(l);
                let v = self.local_var(l);
                match self.locals[l as usize].scope {
                    VarScope::Global => (None, VarScope::Global, v),
                    VarScope::Player => (
                        Some(self.b.value0(self.sp.event_player)),
                        VarScope::Player,
                        v,
                    ),
                }
            }
        }
    }

    pub fn set_place(&mut self, p: &Place, value: ExprId) {
        let (pl, scope, v) = self.place_parts(p);
        let r = self.b.add(Expr::VarRef(scope, v));
        let sp = self.sp;
        let s = match (pl, p.index) {
            (None, None) => action(sp.set_global_var, &[r, value]),
            (None, Some(i)) => action(sp.set_global_var_at_index, &[r, i, value]),
            (Some(pl), None) => action(sp.set_player_var, &[pl, r, value]),
            (Some(pl), Some(i)) => action(sp.set_player_var_at_index, &[pl, r, i, value]),
        };
        self.emit(s);
    }

    pub fn modify_place(&mut self, p: &Place, op: ExprId, value: ExprId) {
        let (pl, scope, v) = self.place_parts(p);
        let r = self.b.add(Expr::VarRef(scope, v));
        let sp = self.sp;
        let s = match (pl, p.index) {
            (None, None) => action(sp.modify_global_var, &[r, op, value]),
            (None, Some(i)) => action(sp.modify_global_var_at_index, &[r, i, op, value]),
            (Some(pl), None) => action(sp.modify_player_var, &[pl, r, op, value]),
            (Some(pl), Some(i)) => action(sp.modify_player_var_at_index, &[pl, r, i, op, value]),
        };
        self.emit(s);
    }

    /// IR reading the current value of a place.
    pub fn read_place(&mut self, p: &Place) -> ExprId {
        let base = match p.base {
            PlaceBase::Global(v) => self.b.add(Expr::Global(v)),
            PlaceBase::Player(pl, v) => self.b.add(Expr::Player(pl, v)),
            PlaceBase::Local(l) => self.read_local(l),
        };
        match p.index {
            Some(i) => {
                let via = self.sp.value_in_array;
                self.b.value(via, &[base, i])
            }
            None => base,
        }
    }

    /// `target op= value`. As in Rust, the value is evaluated first and
    /// the place (its indices and player) after it, also for compound
    /// assignment; the place's parts are then kept from what the value's
    /// statements did.
    fn assign(&mut self, op: AssignOp, target: AstExpr, value: AstExpr, span: Span) {
        if self.in_condition {
            self.err("E0474", "assignment is not allowed here", span);
            return;
        }
        self.for_target(target, |l| l.assign_to(op, target, value, span));
    }

    fn assign_to(&mut self, op: AssignOp, target: AstExpr, value: AstExpr, span: Span) {
        if self.peek_struct(target).is_some() {
            self.struct_assign(op, target, value, span);
            return;
        }
        let Some(expected) = self.place_type(target) else {
            // Not a place: report it, and still check the value for errors.
            match self.place(target) {
                Some(place) => {
                    let (v, vt) = self.expr(value, Some(place.ty));
                    self.assign_place(op, &place, v, vt, self.span_of(value), span);
                }
                None => {
                    self.expr(value, None);
                }
            }
            return;
        };
        let (v, vt) = self.expr(value, Some(expected));
        let value_span = self.span_of(value);
        if let Some((inner, index)) = self.nested_index(target) {
            let mut held = [(v, vt)];
            let Some(n) = self.nested_target(inner, index, &mut held) else {
                return;
            };
            self.check_group_row(&n, target, span);
            let (place, rows) = self.nested_open(&n);
            self.assign_place(op, &place, held[0].0, vt, value_span, span);
            self.nested_close(rows);
            return;
        }
        let mut m = self.mark();
        let Some(place) = self.place(target) else {
            return;
        };
        let v = self.settle(&mut m, v, vt);
        self.assign_place(op, &place, v, vt, value_span, span);
    }

    /// The type of the place `e` names, found without lowering anything;
    /// `None` when `e` is not a place.
    pub(crate) fn place_type(&self, e: AstExpr) -> Option<Type> {
        match &self.ast.expr(e).kind {
            ExprKind::Paren(x) => self.place_type(*x),
            ExprKind::Name(id) => match self.lookup_decl(id.sym) {
                Some((Binding::Local(l), _)) => Some(self.locals[l as usize].ty),
                Some(_) => None,
                None => match self.item(id) {
                    Some(ItemRef::Global(g)) => Some(self.globals[*g as usize].ty),
                    Some(ItemRef::Player(p)) if self.ctx == Context::Player => {
                        Some(self.players[*p as usize].ty)
                    }
                    _ => None,
                },
            },
            ExprKind::Field { base, .. } if self.peek_struct(*base).is_some() => {
                self.peek_type(e).filter(|t| !t.is_struct())
            }
            ExprKind::Field { field, .. } => match self.item(field) {
                Some(ItemRef::Player(p)) => Some(self.players[*p as usize].ty),
                _ => None,
            },
            ExprKind::Index { base, .. } => {
                let t = self.place_type(*base)?;
                Some(if t.is_array_like() {
                    t.elem()
                } else {
                    Type::ERROR
                })
            }
            _ => None,
        }
    }

    /// `a[i][j]` (any depth) as `(a[i], j)`, the parentheses dropped, and
    /// `s.f[j]` as `(s.f, j)` for a field of a struct: that field can be an
    /// element of an array itself (a packed struct, an array of structs).
    pub(crate) fn nested_index(&self, target: AstExpr) -> Option<(AstExpr, AstExpr)> {
        let strip = |mut e: AstExpr| {
            while let ExprKind::Paren(inner) = &self.ast.expr(e).kind {
                e = *inner;
            }
            e
        };
        let ExprKind::Index { base, index } = &self.ast.expr(strip(target)).kind else {
            return None;
        };
        let inner = strip(*base);
        let nested = match &self.ast.expr(inner).kind {
            ExprKind::Index { .. } => true,
            ExprKind::Field { base, .. } => self.peek_struct(*base).is_some(),
            _ => false,
        };
        nested.then_some((inner, *index))
    }

    /// The parts of `a[i]..[j]` (`inner` is `a[i]..`, `index` is `j`),
    /// lowered in Rust's order: the variable, then each index from the
    /// outside in. Each part, and the values in `held` lowered before it,
    /// is kept from what the parts after it do. Nothing is copied yet:
    /// [`Self::nested_open`] does that.
    pub(crate) fn nested_target(
        &mut self,
        inner: AstExpr,
        index: AstExpr,
        held: &mut [(ExprId, Type)],
    ) -> Option<Nested> {
        let mut indices = vec![index];
        let mut b = inner;
        loop {
            while let ExprKind::Paren(x) = &self.ast.expr(b).kind {
                b = *x;
            }
            match &self.ast.expr(b).kind {
                ExprKind::Index { base, index } => {
                    indices.push(*index);
                    b = *base;
                }
                _ => break,
            }
        }
        indices.reverse();
        let mut items: Vec<(ExprId, Type)> = held.to_vec();
        let mut m = self.mark();
        let base = self.place(b)?;
        self.settle_all(&mut m, &mut items);
        let player = match base.base {
            PlaceBase::Player(pl, _) => {
                items.push((pl, Type::PLAYER));
                true
            }
            _ => false,
        };
        let mut tys = vec![base.ty];
        // A field kept in an array: its position there is the outermost
        // index.
        if let Some(i) = base.index {
            items.push((i, Type::NUMBER));
            tys.insert(0, Type::ANY);
        }
        for &ix in &indices {
            let t = *tys.last().expect("the base type");
            if !t.is_array_like() && !t.is_error() {
                let s = self.ty_str(t);
                self.err(
                    "E0401",
                    format!("cannot index into a value of type `{s}`"),
                    self.span_of(b),
                );
                return None;
            }
            tys.push(t.elem());
            let mut m = self.mark();
            let (i, it) = self.expr(ix, Some(Type::NUMBER));
            if !Type::NUMBER.accepts(it) {
                self.err("E0402", "array index must be a `Number`", self.span_of(ix));
            }
            self.settle_all(&mut m, &mut items);
            items.push((i, Type::NUMBER));
        }
        let n = held.len();
        held.copy_from_slice(&items[..n]);
        let mut base = Place {
            index: None,
            ..base
        };
        if player && let PlaceBase::Player(_, v) = base.base {
            base.base = PlaceBase::Player(items[n].0, v);
        }
        let first = n + usize::from(player);
        Some(Nested {
            base,
            idx: items[first..].iter().map(|x| x.0).collect(),
            tys,
        })
    }

    /// Keeps the parts of `n` from the statements emitted since `m`.
    pub(crate) fn settle_nested(&mut self, m: &mut super::order::Mark, n: &mut Nested) {
        if let PlaceBase::Player(pl, v) = n.base.base {
            n.base.base = PlaceBase::Player(self.settle(m, pl, Type::PLAYER), v);
        }
        for i in n.idx.iter_mut() {
            *i = self.settle(m, *i, Type::NUMBER);
        }
    }

    /// The Workshop sets one level of an array element only, so `a[i][j]`
    /// is set through copies: `t = a[i]`, then `t[j]` is set, then
    /// [`Self::nested_close`] stores `a[i] = t`. One index alone (`s.f[j]`,
    /// the field a variable of its own) needs no copy. Returns the place `t[j]`
    /// and the copies to store back, outermost first.
    pub(crate) fn nested_open(&mut self, n: &Nested) -> (Place, Vec<(Place, u32)>) {
        let mut rows = Vec::new();
        let mut src = Place {
            base: n.base.base,
            index: Some(n.idx[0]),
            ty: n.tys[1],
        };
        for k in 1..n.idx.len() {
            let sym = self.int.intern("_row");
            let t = self.new_local(sym, src.ty);
            let cur = self.read_place(&src);
            let whole = Place {
                base: PlaceBase::Local(t),
                index: None,
                ty: src.ty,
            };
            self.set_place(&whole, cur);
            rows.push((src, t));
            src = Place {
                base: PlaceBase::Local(t),
                index: Some(n.idx[k]),
                ty: n.tys[k + 1],
            };
        }
        (src, rows)
    }

    /// Stores the copies [`Self::nested_open`] made back, innermost first.
    pub(crate) fn nested_close(&mut self, rows: Vec<(Place, u32)>) {
        for (src, t) in rows.into_iter().rev() {
            let v = self.read_local(t);
            self.set_place(&src, v);
        }
    }

    /// Keeps a place's index and player from the statements emitted since
    /// `m`.
    pub(crate) fn settle_place(&mut self, m: &mut super::order::Mark, p: &mut Place) {
        if let PlaceBase::Player(pl, v) = p.base {
            let kept = self.settle(m, pl, Type::PLAYER);
            self.same_target(pl, kept);
            p.base = PlaceBase::Player(kept, v);
        }
        if let Some(i) = p.index {
            p.index = Some(self.settle(m, i, Type::NUMBER));
        }
    }

    /// Assigns a lowered value to a resolved place.
    pub(crate) fn assign_place(
        &mut self,
        op: AssignOp,
        place: &Place,
        v: ExprId,
        vt: Type,
        value_span: Span,
        span: Span,
    ) {
        let place = *place;
        self.rely_on_one(&place, v);
        if op == AssignOp::Set {
            self.check_assign(place.ty, vt, value_span);
            match self.as_modify(&place, v) {
                Some((opname, rhs)) => {
                    let lit = self.operation(opname);
                    self.modify_place(&place, lit, rhs);
                }
                None => self.set_place(&place, v),
            }
            return;
        }
        // `s += x` appends to a string. A string added to a place of
        // another type is a type error (below), as `n = n + "x"` is: it
        // would store a string in a number.
        if op == AssignOp::Add
            && (place.ty == Type::STRING || (place.ty.is_any() && vt == Type::STRING))
        {
            let cur = self.read_place(&place);
            let joined = self.concat(cur, v);
            self.set_place(&place, joined);
            return;
        }
        // `Any` is untyped: the Workshop applies the operation as it is.
        let ok = place.ty.is_any()
            || vt.is_any()
            || match op {
                AssignOp::Add | AssignOp::Sub => {
                    (place.ty.is_numeric() && vt.is_numeric())
                        || (Type::VECTOR.accepts(place.ty) && Type::VECTOR.accepts(vt))
                }
                AssignOp::Mul | AssignOp::Div => {
                    place.ty.is_numeric() || Type::VECTOR.accepts(place.ty)
                }
                _ => place.ty.is_numeric() && vt.is_numeric(),
            };
        if !ok {
            let (a, b) = (self.ty_str(place.ty), self.ty_str(vt));
            self.err(
                "E0479",
                format!("cannot apply compound assignment to `{a}` with `{b}`"),
                span,
            );
        }
        let opname = match op {
            AssignOp::Add => "Add",
            AssignOp::Sub => "Subtract",
            AssignOp::Mul => "Multiply",
            AssignOp::Div => "Divide",
            AssignOp::Mod => "Modulo",
            AssignOp::Pow => "RaiseToPower",
            AssignOp::Set => unreachable!(),
        };
        let lit = self.operation(opname);
        self.modify_place(&place, lit, v);
    }

    /// An `Operation` enum literal.
    pub(crate) fn operation(&mut self, name: &str) -> ExprId {
        let opid = self.sp.operation;
        let vi = self
            .cat
            .enum_(opid)
            .variant(name)
            .expect("Operation variant");
        self.b.literal(opid, vi)
    }

    /// Notes that a player variable is written on `pl`, of type `t`: only a
    /// `Player` is known to be one player.
    pub(crate) fn note_target(&mut self, pl: ExprId, t: Type) {
        if t != Type::PLAYER {
            self.maybe_groups.insert(pl);
        } else {
            self.claimed.who = Some(pl);
        }
    }

    /// `kept` holds what `pl` was.
    pub(crate) fn same_target(&mut self, pl: ExprId, kept: ExprId) {
        if self.maybe_groups.contains(&pl) {
            self.maybe_groups.insert(kept);
        }
    }

    /// Recognises `x = x op y` (and `x = y op x` for commutative `op`), which
    /// one Modify action does with fewer elements. Only for numbers and
    /// vectors, never when the place's index is random (Set evaluates it
    /// twice, Modify once), and only when the index is proved not to be
    /// negative: at -1 a read gives 0 but a write goes to element 0, so the
    /// Set makes element 0 `0 op y`, where a Modify, which reads element 0
    /// too, makes it `element 0 op y` (sitting 2026-12-21, E06 row A1). And
    /// only on what is known to be one player: on a group a Set works its value
    /// out again for each player in turn, a Modify adds to each player's own.
    fn as_modify(&mut self, place: &Place, v: ExprId) -> Option<(&'static str, ExprId)> {
        if !(place.ty.is_numeric() || Type::VECTOR.accepts(place.ty)) || place.ty.is_error() {
            return None;
        }
        // A random index or player is picked twice in `x = x op y` (the
        // read and the write may differ) but once in a Modify.
        let player = match place.base {
            PlaceBase::Player(p, _) => Some(p),
            _ => None,
        };
        if player.is_some_and(|p| self.maybe_groups.contains(&p)) {
            return None;
        }
        if place
            .index
            .into_iter()
            .chain(player)
            .any(|i| crate::opt::nondeterministic(&self.b, i))
        {
            return None;
        }
        let cur = self.read_place(place);
        let found = self.modify_op(cur, v)?;
        let fits = place.index.is_none_or(|i| self.never_negative(i));
        // On several players each would add to its own.
        self.claimed.relied |= fits && player.is_some();
        fits.then_some(found)
    }

    /// `v` as `cur op y` (or `y op cur` for commutative `op`): the
    /// operation and `y`.
    pub(crate) fn modify_op(&self, cur: ExprId, v: ExprId) -> Option<(&'static str, ExprId)> {
        let Expr::Value(f, args) = self.b.get(v).clone() else {
            return None;
        };
        if args.len() != 2 {
            return None;
        }
        let (name, commutative) = match self.cat.value(f).ident {
            "add" => ("Add", true),
            "subtract" => ("Subtract", false),
            "multiply" => ("Multiply", true),
            "divide" => ("Divide", false),
            "modulo" => ("Modulo", false),
            "raise_to_power" => ("RaiseToPower", false),
            "min" => ("Min", true),
            "max" => ("Max", true),
            _ => return None,
        };
        if args[0] == cur {
            Some((name, args[1]))
        } else if commutative && args[1] == cur {
            Some((name, args[0]))
        } else {
            None
        }
    }

    pub(crate) fn expr_stmt(&mut self, e: AstExpr) {
        let span = self.span_of(e);
        match &self.ast.expr(e).kind {
            ExprKind::Call { callee, .. } if self.is_variant_path(*callee) => {
                // Not said of a call that names no variant (`s::bump()`
                // where the enum `s` has no `bump`): it is an error.
                let variant = self.names_a_variant(*callee);
                self.expr(e, None);
                if variant {
                    self.warn("W0103", "expression statement has no effect", span);
                }
            }
            ExprKind::Call { callee, args } => {
                // A call that runs an action (a function that writes a
                // variable, say) has an effect (D1); one that only computes
                // its result, in however many statements, has none.
                let acts = self.expr_acts(e);
                if let Some((_, t)) = self.call_expr(*callee, args, span, true, None)
                    && t != Type::VOID
                    && !t.is_error()
                    && !acts
                {
                    self.warn("W0102", "unused value", span)
                        .with_note("calling a value function as a statement has no effect");
                }
            }
            ExprKind::MethodCall { recv, method, args } => {
                // A `&mut self` method that returns a value still mutates.
                let acts = self.expr_acts(e);
                if let Some((_, t)) = self.method_call(*recv, *method, args, span, true)
                    && t != Type::VOID
                    && !t.is_error()
                    && !acts
                {
                    self.warn("W0102", "unused value", span)
                        .with_note("calling a value function as a statement has no effect");
                }
            }
            ExprKind::Paren(inner) => self.expr_stmt(*inner),
            _ => {
                self.expr(e, None);
                self.warn("W0103", "expression statement has no effect", span);
            }
        }
    }

    fn if_stmt(&mut self, cond: AstExpr, then: &Block, els: Option<&Else>) {
        let (c, ct) = self.expr(cond, Some(Type::BOOL));
        self.expect_bool(ct, self.span_of(cond));
        if self.cur_sub.is_some() {
            self.note_sub_reads(c);
            self.noted_conds.insert(c);
        }
        let mut arms = vec![self.sub_calls.len()];
        let then = self.sub_block(then);
        let mut ends = vec![self.sub_reads.len()];
        let mut elifs = Vec::new();
        let mut else_block = None;
        let mut cur = els;
        while let Some(e) = cur {
            arms.push(self.sub_calls.len());
            match e {
                Else::Block(b) => {
                    else_block = Some(self.sub_block(b));
                    ends.push(self.sub_reads.len());
                    cur = None;
                }
                Else::If(s) => {
                    let StmtKind::If {
                        cond,
                        then,
                        els,
                        bind,
                        pat,
                    } = &s.kind
                    else {
                        unreachable!()
                    };
                    // A condition that calls a subroutine runs its call
                    // first: only in the `else` branch. So does the test
                    // of an `else if let`, after its copy.
                    if bind.is_some() || pat.is_some() || self.calls_sub(*cond) {
                        self.blocks.push(Vec::new());
                        self.push_scope();
                        self.stmt(s);
                        self.pop_scope();
                        else_block = self.blocks.pop();
                        ends.push(self.sub_reads.len());
                        cur = None;
                        continue;
                    }
                    // `else if` conditions are evaluated lazily by the Workshop.
                    let c = self.loop_cond(*cond);
                    self.note_cond_here(c);
                    let b = self.sub_block(then);
                    ends.push(self.sub_reads.len());
                    elifs.push((c, b));
                    cur = els.as_ref();
                }
            }
        }
        self.skip_other_arms(&arms, &ends);
        self.emit(Stmt::If {
            cond: c,
            then,
            elifs,
            els: else_block,
            src: Src::NONE,
        });
    }

    fn for_stmt(
        &mut self,
        var: Ident,
        iter: AstExpr,
        step: Option<AstExpr>,
        body: &Block,
        span: Span,
    ) {
        if self.in_condition {
            return;
        }
        let iter_e = self.ast.expr(iter);
        self.push_scope();
        // The loop header (bounds, step, array) is re-read every iteration.
        self.begin_loop();
        match &iter_e.kind {
            ExprKind::Range { lo, hi, inclusive } => {
                let (start, st) = self.expr(*lo, Some(Type::NUMBER));
                let mut m = self.mark();
                let (mut stop, et) = self.expr(*hi, Some(Type::NUMBER));
                let start = self.settle(&mut m, start, st);
                if !st.is_numeric() || !et.is_numeric() {
                    self.err("E0480", "range bounds must be numbers", iter_e.span);
                }
                let step = self.for_step(step);
                if *inclusive {
                    stop = self.inclusive_stop(stop, step);
                }
                let l = self.new_local(var.sym, Type::NUMBER);
                // Not when the body may wait: another run of the rule or
                // subroutine may write another local in the same slot then.
                let counts_up = self.trust_counters
                    && self.never_negative(start)
                    && self.never_negative(step)
                    && !super::sign::body_may_wait(self, body)
                    && !self.block_may_write(body, var.sym);
                self.locals[l as usize].counts_up = counts_up;
                self.bind_at(var, Binding::Local(l), false);
                // A counting loop need not read its index: no W0108.
                self.read_decls.insert(var.span);
                let first = self.pos;
                let body = self.loop_body(body);
                // The check read the source; this is what it became.
                self.counter_waited |=
                    counts_up && self.crossings(first, self.pos + 1) != (false, false);
                let (player, v) = self.for_var(l);
                self.touch_loop_local(l);
                self.emit(Stmt::For {
                    player,
                    var: v,
                    start,
                    stop,
                    step,
                    body,
                    src: Src::NONE,
                });
            }
            _ if self.peek_struct(iter).is_some() => {
                if step.is_some() {
                    self.err("E0481", "`step` is only valid with ranges", span);
                }
                self.struct_for(var, iter, body);
            }
            _ => {
                if step.is_some() {
                    self.err("E0481", "`step` is only valid with ranges", span);
                }
                let (arr, at) = self.expr(iter, None);
                if !at.is_array_like() {
                    let s = self.ty_str(at);
                    self.err(
                        "E0482",
                        format!("cannot iterate over a value of type `{s}`"),
                        iter_e.span,
                    );
                }
                // Evaluate the array once unless it is a plain variable read
                // that the body cannot change: arrays are values, so the
                // loop runs over the array as it was when it started.
                // A global or player variable can also be changed by other
                // rules while the body waits.
                let written = self.root_sym(iter).is_some_and(|sym| {
                    self.block_may_write(body, sym)
                        || (!matches!(self.lookup(sym), Some(Binding::Local(_)))
                            && self.block_may_wait(body))
                });
                let arr = if crate::opt::is_stable_read(&self.b, arr) && !written {
                    arr
                } else {
                    let tmp_name = self.int.intern("__iter");
                    let t = self.new_local(tmp_name, at);
                    self.note_local_name(var, Binding::Local(t));
                    self.write_local(t, arr);
                    self.bind(tmp_name, Binding::Local(t));
                    self.read_local(t)
                };
                let idx_name = self.int.intern("__i");
                let i = self.new_local(idx_name, Type::NUMBER);
                self.note_local_name(var, Binding::Local(i));
                self.bind(idx_name, Binding::Local(i));
                let start = self.b.num(0.0);
                let count = self.sp.count_of;
                let stop = self.b.value(count, &[arr]);
                let step = self.b.num(1.0);
                let ir = self.read_local(i);
                let via = self.sp.value_in_array;
                let elem = self.b.value(via, &[arr, ir]);
                self.push_scope();
                self.bind_at(var, Binding::Value(elem, at.elem()), false);
                self.read_decls.insert(var.span);
                let body = self.loop_body(body);
                // `elem` reads `__i` (and `__iter`) without `read_local`.
                self.touch_loop_local(i);
                let iter_sym = self.int.intern("__iter");
                if let Some(Binding::Local(t)) = self.lookup(iter_sym) {
                    self.touch_loop_local(t);
                }
                self.pop_scope();
                let (player, v) = self.for_var(i);
                self.emit(Stmt::For {
                    player,
                    var: v,
                    start,
                    stop,
                    step,
                    body,
                    src: Src::NONE,
                });
            }
        }
        self.end_loop();
        self.pop_scope();
    }

    /// `for global i in a..b` / `for p.i in a..b`: counts in a declared
    /// variable, which other rules see and which keeps its last value.
    fn for_in_variable(
        &mut self,
        var: Ident,
        bind: ForBind,
        iter: AstExpr,
        step: Option<AstExpr>,
        body: &Block,
    ) {
        if self.in_condition {
            return;
        }
        let iter_e = self.ast.expr(iter);
        let ExprKind::Range { lo, hi, inclusive } = iter_e.kind else {
            self.err(
                "E0486",
                "only a range can be counted in a variable: `for global i in a..b`",
                iter_e.span,
            );
            return;
        };
        let n = self.name(var.sym).to_string();
        let item = self.item(&var).copied();
        if let Some(r) = item {
            self.note_item(var.span, r);
        }
        let target = match (bind, item) {
            (ForBind::Global, Some(ItemRef::Global(g))) => {
                Some((None, self.globals[g as usize].idx))
            }
            (ForBind::Player(p), Some(ItemRef::Player(pi))) => {
                let (pe, pt) = self.expr(p, Some(Type::PLAYER));
                let ps = self.span_of(p);
                self.expect_player_base(pt, &n, ps);
                Some((Some(pe), self.players[pi as usize].idx))
            }
            (ForBind::Global, _) => {
                self.err(
                    "E0484",
                    format!("`for global {n}` needs a declared global variable"),
                    var.span,
                );
                None
            }
            _ => {
                self.err(
                    "E0485",
                    format!("`for p.{n}` needs a declared player variable"),
                    var.span,
                );
                None
            }
        };
        self.push_scope();
        self.begin_loop();
        let (start, st) = self.expr(lo, Some(Type::NUMBER));
        let (mut stop, et) = self.expr(hi, Some(Type::NUMBER));
        if !st.is_numeric() || !et.is_numeric() {
            self.err("E0480", "range bounds must be numbers", iter_e.span);
        }
        let step = self.for_step(step);
        if inclusive {
            stop = self.inclusive_stop(stop, step);
        }
        let body = self.loop_body(body);
        if let Some((player, v)) = target {
            self.emit(Stmt::For {
                player,
                var: v,
                start,
                stop,
                step,
                body,
                src: Src::NONE,
            });
        }
        self.end_loop();
        self.pop_scope();
    }

    pub(crate) fn for_var(&mut self, l: u32) -> (Option<ExprId>, VarIdx) {
        let v = self.local_var(l);
        match self.locals[l as usize].scope {
            VarScope::Global => (None, v),
            VarScope::Player => (Some(self.b.value0(self.sp.event_player)), v),
        }
    }

    fn match_stmt(&mut self, scrutinee: AstExpr, arms: &[MatchArm], span: Span) {
        if let Some(si) = self
            .peek_struct(scrutinee)
            .and_then(|t| self.enum_of_type(t))
        {
            self.enum_match_stmt(si, scrutinee, arms, span);
            return;
        }
        let (s, st) = self.expr(scrutinee, None);
        if self
            .option_match_stmt(s, st, scrutinee, arms, span)
            .is_some()
        {
            return;
        }
        self.push_scope();
        let s = if crate::opt::is_stable_read(&self.b, s) || crate::opt::is_constant(&self.b, s) {
            s
        } else {
            let n = self.int.intern("__match");
            let t = self.new_local(n, st);
            self.write_local(t, s);
            self.bind(n, Binding::Local(t));
            self.read_local(t)
        };
        let mut branches: Vec<(ExprId, Vec<Stmt>)> = Vec::new();
        let mut default: Option<Vec<Stmt>> = None;
        let (mut arm_calls, mut arm_ends) = (Vec::new(), Vec::new());
        let mut pats: Vec<ExprId> = Vec::new();
        for (ai, arm) in arms.iter().enumerate() {
            if arm.wildcard {
                if ai + 1 != arms.len() {
                    self.warn("W0104", "unreachable match arms after `_`", arm.span);
                }
                arm_calls.push(self.sub_calls.len());
                default = Some(self.sub_block(&arm.body));
                arm_ends.push(self.sub_reads.len());
                break;
            }
            let saved = std::mem::replace(&mut self.in_condition, true);
            let mut cond: Option<ExprId> = None;
            for &p in &arm.patterns {
                let (pv, pt) = self.expr(p, Some(st));
                if !(st.accepts(pt) || pt.accepts(st)) {
                    let (a, b) = (self.ty_str(st), self.ty_str(pt));
                    self.err(
                        "E0483",
                        format!("pattern of type `{b}` cannot match `{a}`"),
                        self.span_of(p),
                    );
                }
                pats.push(pv);
                let c = self.b.compare(s, "Eq", pv);
                cond = Some(match cond {
                    None => c,
                    Some(prev) => {
                        let or = self.sp.or;
                        self.b.value(or, &[prev, c])
                    }
                });
            }
            self.in_condition = saved;
            if let Some(c) = cond {
                self.note_cond_here(c);
            }
            arm_calls.push(self.sub_calls.len());
            let body = self.sub_block(&arm.body);
            arm_ends.push(self.sub_reads.len());
            if let Some(c) = cond {
                branches.push((c, body));
            }
        }
        self.skip_other_arms(&arm_calls, &arm_ends);
        // A `match` statement that names some cases of an enum or `Bool`
        // and has no `_` leaves the others unhandled: W0111.
        if default.is_none()
            && !branches.is_empty()
            && self.literal_patterns(&pats)
            && let Some(missing) = self.missing_cases(st, &pats)
        {
            self.warn_unmatched(&missing, span);
        }
        if branches.is_empty() {
            if let Some(d) = default {
                for st in d {
                    self.emit(st);
                }
            } else {
                self.warn("W0105", "empty match", span);
            }
        } else {
            let (c, then) = branches.remove(0);
            self.emit(Stmt::If {
                cond: c,
                then,
                elifs: branches,
                els: default,
                src: Src::NONE,
            });
        }
        // Arm conditions reuse the scrutinee temp without `read_local`.
        let match_sym = self.int.intern("__match");
        if let Some(Binding::Local(t)) = self.lookup(match_sym) {
            self.touch_local(t);
        }
        self.pop_scope();
    }
}
