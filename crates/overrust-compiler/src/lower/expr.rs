//! Expression lowering and type checking.

use super::*;
use overrust_syntax::ast::{BinOp, ExprId as AstExpr, ExprKind, UnOp};

impl<'a> Lowerer<'a> {
    pub fn span_of(&self, e: AstExpr) -> Span {
        self.ast.expr(e).span
    }

    /// Lowers an expression. `expected` guides literal resolution (bare enum
    /// variants, lambdas) but is not itself enforced here.
    pub fn expr(&mut self, id: AstExpr, expected: Option<Type>) -> (ExprId, Type) {
        let ast = self.ast;
        let e = ast.expr(id);
        match &e.kind {
            ExprKind::Num(n) => (self.b.num(*n), Type::NUMBER),
            ExprKind::Bool(v) => (self.b.bool(*v), Type::BOOL),
            ExprKind::Null => (self.b.null(), Type::ANY),
            ExprKind::Str(s) => {
                let text = self.name(*s).to_string();
                // Where the game expects one of its own strings
                // (`string("{0} - {1}", a, b)`), a literal names that string.
                if let Some(
                    t @ Type {
                        base: Base::Literal(l),
                        depth: 0,
                    },
                ) = expected
                    && l == self.sp.localized_string.0
                {
                    return (self.b.text(&text), t);
                }
                (self.string_literal(&text, e.span), Type::STRING)
            }
            ExprKind::Paren(inner) => self.expr(*inner, expected),
            ExprKind::Try(inner) => self.try_value(*inner, e.span),
            ExprKind::Cast { .. } if self.peek_struct(id).is_some() => {
                self.struct_value_expr(id, expected)
            }
            ExprKind::Cast { expr, ty } => {
                let t = self.resolve_type(ty);
                let (x, _) = self.expr(*expr, Some(t));
                // A cast says what the list is taken for.
                self.mixed.remove(&self.span_of(*expr));
                (x, t)
            }
            ExprKind::Name(ident) => self.name_expr(*ident, expected),
            ExprKind::Path(_) if self.peek_struct(id).is_some() => {
                self.struct_value_expr(id, expected)
            }
            ExprKind::Call { callee, .. } if self.is_variant_path(*callee) => {
                self.struct_value_expr(id, expected)
            }
            ExprKind::Path(segs) => self.path_expr(segs, e.span, expected),
            ExprKind::Array(elems) => self.array_expr(elems, expected, e.span),
            ExprKind::Unary { op, expr } => self.unary(*op, *expr, e.span),
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, *lhs, *rhs, e.span),
            ExprKind::Index { base, .. } if self.peek_struct(id).is_some() => {
                let _ = base;
                self.struct_value_expr(id, expected)
            }
            ExprKind::Index { base, index } => {
                let (b, bt) = self.expr(*base, None);
                let mut m = self.mark();
                let (i, it) = self.expr(*index, Some(Type::NUMBER));
                let b = self.settle(&mut m, b, bt);
                if !bt.is_array_like() {
                    let s = self.ty_str(bt);
                    self.err(
                        "E0401",
                        format!("cannot index into a value of type `{s}`"),
                        self.span_of(*base),
                    );
                }
                if !Type::NUMBER.accepts(it) {
                    let s = self.ty_str(it);
                    self.err(
                        "E0402",
                        format!("array index must be a `Number`, found `{s}`"),
                        self.span_of(*index),
                    );
                }
                let v = self.sp.value_in_array;
                (self.b.value(v, &[b, i]), bt.elem())
            }
            ExprKind::If { .. } | ExprKind::Match { .. } if self.peek_struct(id).is_some() => {
                self.struct_value_expr(id, expected)
            }
            ExprKind::If {
                cond,
                then,
                els,
                bind: Some(name),
                ..
            } => self
                .if_let_val(*name, *cond, *then, *els, expected, e.span, false)
                .scalar_or_error(self.b.null()),
            ExprKind::If {
                cond,
                then,
                els,
                bind: None,
                pat: Some(pat),
            } => self
                .enum_if_let_val(*pat, *cond, *then, *els, expected, e.span, false)
                .scalar_or_error(self.b.null()),
            ExprKind::If {
                cond,
                then,
                els,
                bind: None,
                pat: None,
            } => {
                if self.calls_sub(*then) || self.calls_sub(*els) {
                    self.conditional_sub_call(e.span);
                }
                let (c, ct) = self.expr(*cond, Some(Type::BOOL));
                self.expect_bool(ct, self.span_of(*cond));
                // Each branch's statements run only when it is taken.
                let m = self.mark();
                let (t, tt) = self.expr(*then, expected);
                let then_stmts = self.take_since(&m);
                let (f, ft) = self.expr(*els, expected.or(Some(tt)));
                let else_stmts = self.take_since(&m);
                let ty = self.unify(tt, ft, self.span_of(*els));
                let v = self.branch_value(m, vec![(c, then_stmts, t)], (else_stmts, f), ty);
                (v, ty)
            }
            ExprKind::Match { scrutinee, arms } => {
                self.match_value(*scrutinee, arms, expected, e.span)
            }
            ExprKind::Field { base, field } => self.field(*base, *field, e.span),
            ExprKind::Call { callee, args } => self
                .call_expr(*callee, args, e.span, false, expected)
                .unwrap_or((self.b.null(), Type::ERROR)),
            ExprKind::MethodCall { recv, method, args } => self
                .method_call(*recv, *method, args, e.span, false)
                .unwrap_or((self.b.null(), Type::ERROR)),
            ExprKind::Macro { name, args } => self.macro_expr(*name, args, e.span),
            ExprKind::Lambda { .. } => {
                self.runtime_closure(e.span);
                (self.b.null(), Type::ERROR)
            }
            ExprKind::Range { .. } => {
                self.err("E0404", "ranges can only be used in `for` loops", e.span);
                (self.b.null(), Type::ERROR)
            }
            ExprKind::Struct { .. } => self.struct_value_expr(id, expected),
            ExprKind::Error => (self.b.null(), Type::ERROR),
        }
    }

    /// The common type of two branches.
    pub fn unify(&mut self, a: Type, b: Type, span: Span) -> Type {
        if a == b || b.is_error() {
            return a;
        }
        if a.is_error() {
            return b;
        }
        if a.is_any() || b.is_any() {
            return Type::ANY;
        }
        // `None` takes the type of the other branch's option.
        if a.option() == Some(crate::types::Opt::Any) && b.option().is_some() {
            return b;
        }
        if a.accepts(b) {
            return a;
        }
        if b.accepts(a) {
            return b;
        }
        let (sa, sb) = (self.ty_str(a), self.ty_str(b));
        self.err(
            "E0405",
            format!("branches have incompatible types `{sa}` and `{sb}`"),
            span,
        );
        Type::ERROR
    }

    pub fn name_expr(&mut self, ident: Ident, expected: Option<Type>) -> (ExprId, Type) {
        if let Some((b, decl)) = self.lookup_decl(ident.sym) {
            self.read_decls.extend(decl);
            self.note_binding(ident, b, decl);
            return match b {
                Binding::Local(id) => (self.read_local(id), self.locals[id as usize].ty),
                Binding::Value(e, t) => (e, t),
                Binding::Agg(a) => {
                    let t = self.agg_binds[a as usize].ty;
                    self.not_scalar(t, ident.span)
                }
                Binding::Closure(_) => self.closure_as_value(ident),
                Binding::Lambda { depth, index, ty } => {
                    if depth != self.lambda_depth {
                        let n = self.name(ident.sym).to_string();
                        self.err("E0406", format!("`{n}` belongs to an outer closure and cannot be used here"), ident.span)
                            .with_note("the Workshop's `Current Array Element` always refers to the innermost array operation")
                            .with_help("store the outer value in a `let` before the inner closure");
                        return (self.b.null(), Type::ERROR);
                    }
                    let v = if index {
                        self.sp.current_array_index
                    } else {
                        self.sp.current_array_element
                    };
                    (self.b.value0(v), ty)
                }
            };
        }
        if let Some(r) = self.item(&ident).copied() {
            self.note_item(ident.span, r);
        }
        match self.item(&ident).copied() {
            Some(ItemRef::Global(i)) => {
                let g = &self.globals[i as usize];
                let (idx, ty) = (g.idx, g.ty);
                return (self.b.add(Expr::Global(idx)), ty);
            }
            Some(ItemRef::Player(i)) => {
                let p = &self.players[i as usize];
                let (idx, ty) = (p.idx, p.ty);
                if !self.has_player(ident.sym, ident.span) {
                    let n = self.name(ident.sym).to_string();
                    self.err(
                        "E0407",
                        format!("player variable `{n}` used without a player"),
                        ident.span,
                    )
                    .with_help(format!(
                        "this rule has no event player; write `some_player.{n}`"
                    ));
                    return (self.b.null(), Type::ERROR);
                }
                let ep = self.b.value0(self.sp.event_player);
                self.warn_left_var(ep, ident);
                return (self.b.add(Expr::Player(ep, idx)), ty);
            }
            Some(ItemRef::Const(c)) => return self.const_value(c, ident.span),
            Some(ItemRef::StructVar(k)) => {
                let t = self.struct_vars[k as usize].ty;
                return self.not_scalar(t, ident.span);
            }
            Some(ItemRef::Enum(_))
            | Some(ItemRef::Fn(_))
            | Some(ItemRef::Struct(_))
            | Some(ItemRef::Trait(_)) => {
                let n = self.name(ident.sym).to_string();
                self.err("E0408", format!("`{n}` is not a value"), ident.span);
                return (self.b.null(), Type::ERROR);
            }
            None => {}
        }
        let n = self.name(ident.sym).to_string();
        // Bare variant of an expected catalog enum: `wait(1, AbortWhenFalse)`.
        if let Some(Type {
            base: Base::Literal(e),
            depth: 0,
        }) = expected
        {
            let eid = overrust_catalog::EnumId(e);
            if let Some(v) = self.find_variant(eid, &n) {
                self.note_catalog_variant(ident.span, eid, v);
                self.check_extension(eid, v, ident.span);
                return (self.b.literal(eid, v), Type::of(Base::Literal(e)));
            }
        }
        // After the enum variants: `HudReevaluation::None` may be written
        // `None` where one is expected.
        if n == "None" {
            return self.none_value(expected);
        }
        // A parameterless catalog value: `event_player`, `true`.
        if let Some(vid) = self.cat.value_by_ident(&n) {
            let f = self.cat.value(vid);
            if f.params.is_empty() {
                self.note_catalog(ident.span, None, Some(vid));
                return (self.b.value0(vid), Type::from_catalog(f.ret));
            }
            self.err("E0409", format!("`{n}` takes arguments"), ident.span)
                .with_help(format!("call it: `{n}(...)`"));
            return (self.b.null(), Type::ERROR);
        }
        self.unknown_name(&n, ident.span);
        (self.b.null(), Type::ERROR)
    }

    pub fn unknown_name(&mut self, n: &str, span: Span) {
        let mut cands: Vec<String> = Vec::new();
        for s in self.scopes.iter().flatten() {
            cands.push(self.name(s.0).to_string());
        }
        for (_, k) in self.items.keys() {
            cands.push(self.name(*k).to_string());
        }
        for v in &self.cat.values {
            if v.params.is_empty() {
                cands.push(v.ident.to_string());
            }
        }
        let s = suggest(n, cands.iter().map(String::as_str)).map(str::to_string);
        let d = self
            .err("E0410", format!("cannot find `{n}` in this scope"), span)
            .with_label("not found");
        if let Some(s) = s {
            d.did_you_mean(&s);
        }
    }

    /// Finds an enum variant by ident, tolerating case and `_` differences.
    pub fn find_variant(&self, e: overrust_catalog::EnumId, name: &str) -> Option<u16> {
        let en = self.cat.enum_(e);
        if let Some(v) = en.variant(name) {
            return Some(v);
        }
        let norm = |s: &str| {
            s.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        };
        let want = norm(name);
        en.variants
            .iter()
            .position(|v| norm(v.ident) == want || norm(v.wname) == want)
            .map(|i| i as u16)
    }

    fn path_expr(&mut self, segs: &[Ident], span: Span, expected: Option<Type>) -> (ExprId, Type) {
        if segs.len() != 2 {
            self.err("E0411", "paths must have the form `Enum::Variant`", span);
            return (self.b.null(), Type::ERROR);
        }
        let (en, var) = (segs[0], segs[1]);
        let en_name = self.name(en.sym).to_string();
        let var_name = self.name(var.sym).to_string();
        // User enum
        if let Some(ItemRef::Enum(ei)) = self.item(&en).copied() {
            self.note_item(en.span, ItemRef::Enum(ei));
            let ue = &self.enums[ei as usize];
            if let Some((_, v)) = ue.variants.iter().find(|(s, _)| *s == var.sym) {
                let v = *v;
                let decl = self.variant_span(en.sym, var.sym);
                self.note_variant(var.span, &en_name, &var_name, decl, Some(v));
                return (self.b.num(v), Type::of(Base::Enum(ei)));
            }
            let cands: Vec<String> = ue
                .variants
                .iter()
                .map(|(s, _)| self.name(*s).to_string())
                .collect();
            let s = suggest(&var_name, cands.iter().map(String::as_str)).map(str::to_string);
            let hides = self.enum_package_note(en);
            let d = self.err(
                "E0412",
                format!("no variant `{var_name}` in enum `{en_name}`"),
                var.span,
            );
            if let Some(s) = s {
                d.help.push(format!("did you mean `{en_name}::{s}`?"));
            }
            if let Some(note) = hides {
                d.notes.push(note);
            }
            return (self.b.null(), Type::ERROR);
        }
        // Catalog enum
        let Some(eid) = self.cat.enum_by_name(&en_name) else {
            let is_mod = self
                .ast
                .items
                .iter()
                .any(|it| matches!(&it.kind, ItemKind::Mod { name } if name.sym == en.sym));
            if is_mod {
                // Items of every `mod` file share one namespace.
                self.err(
                    "E0413",
                    format!("items of `mod {en_name}` are used without a path"),
                    en.span,
                )
                .with_help(format!("write `{var_name}`"));
                return (self.b.null(), Type::ERROR);
            }
            if self.hides_a_package(en) {
                return (self.b.null(), Type::ERROR);
            }
            let cands: Vec<&str> = self.cat.enums.iter().map(|e| e.name).collect();
            let s = suggest(&en_name, cands);
            let d = self.err("E0413", format!("unknown enum `{en_name}`"), en.span);
            if let Some(s) = s {
                d.help.push(format!("did you mean `{s}`?"));
            }
            return (self.b.null(), Type::ERROR);
        };
        let Some(v) = self.find_variant(eid, &var_name) else {
            if let Some(why) = overrust_catalog::removed_variant(&en_name, &var_name) {
                self.err(
                    "E0412",
                    format!("`{en_name}::{var_name}` was removed: {why}"),
                    var.span,
                );
                return (self.b.null(), Type::ERROR);
            }
            let cands: Vec<&str> = self
                .cat
                .enum_(eid)
                .variants
                .iter()
                .map(|v| v.ident)
                .collect();
            let s = suggest(&var_name, cands.iter().copied());
            let d = self.err(
                "E0412",
                format!("no variant `{var_name}` in enum `{en_name}`"),
                var.span,
            );
            if let Some(s) = s {
                d.help.push(format!("did you mean `{en_name}::{s}`?"));
            } else if cands.len() <= 12 {
                let list: Vec<String> = cands.iter().map(|c| format!("`{c}`")).collect();
                d.help.push(format!("`{en_name}` has {}", list.join(", ")));
            } else {
                d.help.push(format!(
                    "the variants of `{en_name}` are listed in docs/reference/constants.md"
                ));
            }
            return (self.b.null(), Type::ERROR);
        };
        self.note_catalog_variant(var.span, eid, v);
        self.check_extension(eid, v, var.span);
        let lit = self.b.literal(eid, v);
        // Where the bare constant is expected (`workshop_setting_hero`'s
        // default), it is not wrapped.
        if expected == Some(Type::of(Base::Literal(eid.0))) {
            return (lit, Type::of(Base::Literal(eid.0)));
        }
        let sp = self.sp;
        // Constant enums are wrapped by their value (`Hero(Ana)`).
        let wrap = [
            (sp.hero_enum, sp.hero, Base::Hero),
            (sp.color_enum, sp.color, Base::Color),
            (sp.button_enum, sp.button, Base::Button),
            (sp.team_enum, sp.team, Base::Team),
            (sp.map_enum, sp.map, Base::Map),
            (sp.game_mode_enum, sp.game_mode, Base::GameMode),
        ];
        for (e, val, base) in wrap {
            if e == eid {
                return (self.b.value(val, &[lit]), Type::of(base));
            }
        }
        // A game string used as a value is that string: `String("Victory")`.
        // The game has no bare form outside `string`'s first argument.
        if eid == sp.localized_string {
            let text = self.b.text(self.cat.enum_(eid).variants[v as usize].wname);
            let arity = self.cat.value(sp.string).params.len();
            let mut args = vec![text];
            while args.len() < arity {
                args.push(self.b.null());
            }
            return (self.b.value(sp.string, &args), Type::STRING);
        }
        (lit, Type::of(Base::Literal(eid.0)))
    }

    pub(crate) fn array_expr(
        &mut self,
        elems: &[AstExpr],
        expected: Option<Type>,
        span: Span,
    ) -> (ExprId, Type) {
        if elems.is_empty() {
            let v = self.sp.empty_array;
            let t = expected
                .filter(|t| t.depth > 0)
                .unwrap_or(Type::ANY.array());
            return (self.b.value0(v), t);
        }
        let elem_expected = expected.filter(|t| t.depth > 0).map(Type::elem);
        let mut ty: Option<Type> = None;
        let mut mixed = None;
        let mut done: Vec<(ExprId, Type)> = Vec::with_capacity(elems.len());
        for &e in elems {
            let mut m = self.mark();
            let (x, t) = self.expr(e, elem_expected.or(ty));
            self.settle_all(&mut m, &mut done);
            done.push((x, t));
            ty = Some(match ty {
                None => t,
                Some(prev) if prev == t => prev,
                Some(prev) if prev.accepts(t) => prev,
                Some(prev) if t.accepts(prev) => t,
                Some(prev) => {
                    mixed = mixed.or(Some((prev, t)));
                    Type::ANY
                }
            });
        }
        // An option among the elements: arrays of options are refused, and
        // one mixed with players must not make an `[Any]` a `[Player]`
        // accepts.
        if let Some(i) = done.iter().position(|d| d.1.option().is_some()) {
            let s = self.ty_str(done[i].1);
            self.err(
                "E0490",
                format!("`[{s}]` is not supported yet"),
                self.span_of(elems[i]),
            )
            .with_note(
                "how the game keeps Null in an array (appending, searching, filtering) \
                 waits on the in-game check (`verify/nulls.ow`)",
            )
            .with_help("keep the players in a `[Player]` and leave out the ones there are none of");
            let args: Vec<ExprId> = done.into_iter().map(|d| d.0).collect();
            let v = self.sp.array;
            return (self.b.value(v, &args), Type::ERROR);
        }
        self.note_mixed(span, mixed, expected, elems, &done);
        let args: Vec<ExprId> = done.into_iter().map(|d| d.0).collect();
        if args.len() > 1000 {
            self.err(
                "E0414",
                "arrays are limited to 1000 elements in the Workshop",
                self.span_of(elems[0]),
            );
        }
        let v = self.sp.array;
        (self.b.value(v, &args), ty.unwrap_or(Type::ANY).array())
    }

    fn unary(&mut self, op: UnOp, operand: AstExpr, span: Span) -> (ExprId, Type) {
        match op {
            UnOp::Not => {
                let (x, t) = self.expr(operand, Some(Type::BOOL));
                self.expect_bool(t, self.span_of(operand));
                let v = self.sp.not;
                (self.b.value(v, &[x]), Type::BOOL)
            }
            UnOp::Neg => {
                let (x, t) = self.expr(operand, Some(Type::NUMBER));
                if !(t.is_numeric() || t == Type::VECTOR) {
                    let s = self.ty_str(t);
                    self.err(
                        "E0415",
                        format!("cannot negate a value of type `{s}`"),
                        span,
                    );
                }
                // The Workshop has no negate; `-x` is `x * -1`.
                let m1 = self.b.num(-1.0);
                let v = self.sp.multiply;
                (self.b.value(v, &[x, m1]), t)
            }
        }
    }

    fn binary(&mut self, op: BinOp, l: AstExpr, r: AstExpr, span: Span) -> (ExprId, Type) {
        let sp = self.sp;
        match op {
            BinOp::And | BinOp::Or => {
                if self.calls_sub(r) {
                    self.conditional_sub_call(self.span_of(r));
                }
                let (a, at) = self.expr(l, Some(Type::BOOL));
                let m = self.mark();
                let (b, bt) = self.expr(r, Some(Type::BOOL));
                self.expect_bool(at, self.span_of(l));
                self.expect_bool(bt, self.span_of(r));
                let rhs = self.take_since(&m);
                if self.plain_since(&rhs, &m) {
                    self.restore(rhs);
                    let v = if op == BinOp::And { sp.and } else { sp.or };
                    return (self.b.value(v, &[a, b]), Type::BOOL);
                }
                // The right side runs only when it decides the value.
                let v = if op == BinOp::And {
                    let f = self.b.bool(false);
                    self.branch_value(m, vec![(a, rhs, b)], (Vec::new(), f), Type::BOOL)
                } else {
                    let t = self.b.bool(true);
                    self.branch_value(m, vec![(a, Vec::new(), t)], (rhs, b), Type::BOOL)
                };
                (v, Type::BOOL)
            }
            BinOp::Eq | BinOp::Ne
                if self.peek_struct(l).is_some() || self.peek_struct(r).is_some() =>
            {
                self.struct_eq(op == BinOp::Ne, l, r, span)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                if self.peek_struct(l).is_some() || self.peek_struct(r).is_some() =>
            {
                self.err(
                    "E0338",
                    format!("structs cannot be compared with `{}`", op.as_str()),
                    span,
                )
                .with_help("compare a field, e.g. `a.score > b.score`");
                (self.b.null(), Type::ERROR)
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let (a, at) = self.expr(l, None);
                let h = self.hazard(&[r]);
                let a = self.copy_before(a, at, h);
                let mut m = self.mark();
                let (b, bt) = self.expr(r, Some(at));
                let a = self.settle(&mut m, a, at);
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    if !(at.accepts(bt) || bt.accepts(at)) {
                        let (sa, sb) = (self.ty_str(at), self.ty_str(bt));
                        self.err("E0416", format!("cannot compare `{sa}` with `{sb}`"), span);
                    }
                } else if !(at.is_numeric() && bt.is_numeric()) {
                    let (sa, sb) = (self.ty_str(at), self.ty_str(bt));
                    self.err(
                        "E0417",
                        format!(
                            "`{}` requires numbers, found `{sa}` and `{sb}`",
                            op.as_str()
                        ),
                        span,
                    );
                }
                let opname = match op {
                    BinOp::Eq => "Eq",
                    BinOp::Ne => "Ne",
                    BinOp::Lt => "Lt",
                    BinOp::Le => "Le",
                    BinOp::Gt => "Gt",
                    _ => "Ge",
                };
                (self.b.compare(a, opname, b), Type::BOOL)
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod | BinOp::Pow => {
                let (a, at) = self.expr(l, None);
                // A subroutine call on the right runs before this
                // expression, and a `&mut self` method there writes its
                // receiver: the left is read first.
                let h = self.hazard(&[r]);
                let a = self.copy_before(a, at, h);
                let mut m = self.mark();
                let (b, bt) = self.expr(r, None);
                let a = self.settle(&mut m, a, at);
                if op == BinOp::Add && (at == Type::STRING || bt == Type::STRING) {
                    return (self.concat(a, b), Type::STRING);
                }
                let ty = self.arith_type(op, at, bt, span);
                let v = match op {
                    BinOp::Add => sp.add,
                    BinOp::Sub => sp.subtract,
                    BinOp::Mul => sp.multiply,
                    BinOp::Div => sp.divide,
                    BinOp::Mod => sp.modulo,
                    _ => sp.raise_to_power,
                };
                (self.b.value(v, &[a, b]), ty)
            }
        }
    }

    fn arith_type(&mut self, op: BinOp, a: Type, b: Type, span: Span) -> Type {
        let num = |t: Type| t.is_numeric();
        let vec = |t: Type| t == Type::VECTOR || t.is_any();
        if a.is_error() || b.is_error() {
            return Type::ERROR;
        }
        let r = match op {
            BinOp::Add | BinOp::Sub => {
                if num(a) && num(b) {
                    Some(if a.is_any() || b.is_any() {
                        Type::ANY
                    } else {
                        Type::NUMBER
                    })
                } else if vec(a) && vec(b) {
                    let other = if a.is_any() { a } else { b };
                    Some(super::call::vector_sum_type(other))
                } else {
                    None
                }
            }
            BinOp::Mul => {
                if num(a) && num(b) {
                    Some(if a.is_any() || b.is_any() {
                        Type::ANY
                    } else {
                        Type::NUMBER
                    })
                } else if (vec(a) && num(b)) || (num(a) && vec(b)) || (vec(a) && vec(b)) {
                    Some(Type::VECTOR)
                } else {
                    None
                }
            }
            BinOp::Div => {
                if num(a) && num(b) {
                    Some(if a.is_any() || b.is_any() {
                        Type::ANY
                    } else {
                        Type::NUMBER
                    })
                } else if vec(a) && (num(b) || vec(b)) {
                    Some(Type::VECTOR)
                } else {
                    None
                }
            }
            _ => (num(a) && num(b)).then_some(Type::NUMBER),
        };
        match r {
            Some(t) => t,
            None => {
                let (sa, sb) = (self.ty_str(a), self.ty_str(b));
                self.err(
                    "E0418",
                    format!("cannot apply `{}` to `{sa}` and `{sb}`", op.as_str()),
                    span,
                );
                Type::ERROR
            }
        }
    }

    fn field(&mut self, base: AstExpr, field: Ident, span: Span) -> (ExprId, Type) {
        let fname = self.name(field.sym).to_string();
        // A field of a struct value.
        if self.peek_struct(base).is_some() {
            let Some((bt, leaves)) = self.agg(base, None) else {
                return (self.b.null(), Type::ERROR);
            };
            let Some((ft, mut ls)) = self.pick_field(bt, leaves, field) else {
                return (self.b.null(), Type::ERROR);
            };
            if ft.is_struct() || ls.len() != 1 {
                return self.not_scalar(ft, span);
            }
            let l = ls.pop().expect("one leaf");
            return (self.leaf_read(&l), ft);
        }
        // A struct-typed player variable of a player.
        if let Some(ItemRef::StructVar(k)) = self.item(&field).copied() {
            let t = self.struct_vars[k as usize].ty;
            let (_, bt) = self.expr(base, Some(Type::PLAYER));
            self.expect_player_base(bt, &fname, span);
            return self.not_scalar(t, span);
        }
        // Player variable on a player expression.
        if let Some(ItemRef::Player(pi)) = self.item(&field).copied() {
            let (b, bt) = self.expr(base, Some(Type::PLAYER));
            self.expect_player_base(bt, &fname, span);
            self.note_item(field.span, ItemRef::Player(pi));
            let p = &self.players[pi as usize];
            let (idx, ty) = (p.idx, p.ty);
            self.warn_left_var(b, field);
            return (self.b.add(Expr::Player(b, idx)), ty);
        }
        let (b, bt) = self.expr(base, None);
        // Vector components.
        let comp = match fname.as_str() {
            "x" => Some(self.sp_value("x_component_of")),
            "y" => Some(self.sp_value("y_component_of")),
            "z" => Some(self.sp_value("z_component_of")),
            _ => None,
        };
        if let Some(Some(v)) = comp
            && Type::VECTOR.accepts(bt)
        {
            return (self.b.value(v, &[b]), Type::NUMBER);
        }
        // Said already, where the value went wrong.
        if bt.is_error() {
            return (self.b.null(), Type::ERROR);
        }
        let s = self.ty_str(bt);
        let d = self.err(
            "E0420",
            format!("no field `{fname}` on type `{s}`"),
            field.span,
        );
        if bt.base == Base::Player || bt.is_any() {
            d.help
                .push(format!("declare it with `player {fname}: Type;`"));
        } else {
            d.help
                .push(format!("to call a function, write `.{fname}()`"));
        }
        (self.b.null(), Type::ERROR)
    }

    pub fn sp_value(&self, ident: &str) -> Option<overrust_catalog::ValueId> {
        self.cat.value_by_ident(ident)
    }

    fn macro_expr(&mut self, name: Ident, args: &[Arg], span: Span) -> (ExprId, Type) {
        let n = self.name(name.sym).to_string();
        match n.as_str() {
            "format" => (self.format_macro(args, span), Type::STRING),
            "tr" => (self.tr_macro(args, span), Type::STRING),
            "element_count" => {
                if !args.is_empty() {
                    self.err("E0422", "`element_count!` takes no arguments", span);
                }
                // Placeholder with the cost of a number literal; replaced by
                // the program's final element count after counting.
                let e = self
                    .b
                    .add(Expr::Global(VarIdx(crate::ELEMENT_COUNT_PLACEHOLDER)));
                (e, Type::NUMBER)
            }
            _ => {
                self.err("E0421", format!("unknown macro `{n}!`"), name.span)
                    .with_help("available macros: `format!`, `tr!`, `element_count!`");
                (self.b.null(), Type::ERROR)
            }
        }
    }
}

impl Lowerer<'_> {
    /// A `match` used as a value: nested `If-Then-Else`, the `_` arm last.
    pub(crate) fn match_value(
        &mut self,
        scrutinee: AstExpr,
        arms: &[overrust_syntax::ast::MatchExprArm],
        expected: Option<Type>,
        span: Span,
    ) -> (ExprId, Type) {
        self.match_val(scrutinee, arms, expected, span, false)
            .scalar_or_error(self.b.null())
    }

    /// [`Self::match_value`], or with `agg` a `match` whose arms are
    /// structs: the fields of the arm taken.
    pub(crate) fn match_val(
        &mut self,
        scrutinee: AstExpr,
        arms: &[overrust_syntax::ast::MatchExprArm],
        expected: Option<Type>,
        span: Span,
        agg: bool,
    ) -> Val {
        if self
            .peek_struct(scrutinee)
            .and_then(|t| self.enum_of_type(t))
            .is_some()
        {
            return self.enum_match_val(scrutinee, arms, expected, span, agg);
        }
        let (s, st) = self.expr(scrutinee, None);
        if let Some(r) = self.option_match_val(s, st, scrutinee, arms, expected, span, agg) {
            return r;
        }
        let mut temp = None;
        let s = if crate::opt::is_stable_read(&self.b, s) || crate::opt::is_constant(&self.b, s) {
            s
        } else if self.may_copy_scrutinee(s) {
            // Computed once, not once per arm (but read in place where the
            // game keeps evaluating: see `may_copy_scrutinee`).
            let n = self.int.intern("_match");
            let t = self.new_local(n, st);
            self.write_local(t, s);
            temp = Some(t);
            self.read_local(t)
        } else {
            if crate::opt::nondeterministic(&self.b, s) {
                self.err(
                    "E0488",
                    "a `match` on a random value cannot be used here",
                    self.span_of(scrutinee),
                )
                .with_note("each arm would draw its own value")
                .with_help("store the value in a `let` first");
            }
            s
        };
        let mut branches: Vec<(ExprId, Vec<Stmt>, Val)> = Vec::new();
        let mut default = None;
        let m = self.mark();
        let mut ty: Option<Type> = None;
        let mut pats: Vec<ExprId> = Vec::new();
        if let Some(a) = arms.iter().find(|a| self.calls_sub(a.value)) {
            self.conditional_sub_call(self.span_of(a.value));
        }
        for (ai, arm) in arms.iter().enumerate() {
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
            let v = self.arm_val(arm.value, expected.or(ty), agg);
            let vt = v.ty();
            let stmts = self.take_since(&m);
            ty = Some(match ty {
                None => vt,
                Some(t) => self.unify(t, vt, self.span_of(arm.value)),
            });
            if arm.wildcard {
                if ai + 1 != arms.len() {
                    self.warn("W0104", "unreachable match arms after `_`", arm.span);
                }
                default = Some((stmts, v));
                break;
            }
            if let Some(c) = cond {
                branches.push((c, stmts, v));
            }
        }
        if let Some(t) = temp {
            // The arm conditions reuse the temp's read.
            self.touch_local(t);
        }
        let default = match default {
            Some(d) => d,
            None => match self.missing_cases(st, &pats) {
                // Every case is named: the last arm is taken when the
                // others are not, without testing its own patterns.
                Some(missing) if missing.is_empty() && !branches.is_empty() => {
                    let (_, stmts, v) = branches.pop().expect("not empty");
                    (stmts, v)
                }
                missing => {
                    let d = self.err("E0489", "a `match` used as a value needs a `_` arm", span);
                    match missing {
                        Some(m) if !m.is_empty() => {
                            d.help.push(format!(
                                "add {} for {}, or `_ => value` as the last arm",
                                if m.len() == 1 { "an arm" } else { "arms" },
                                m.iter()
                                    .map(|c| format!("`{c}`"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ));
                        }
                        _ => d.help.push("add `_ => value` as the last arm".into()),
                    }
                    return Val::S(self.b.null(), Type::ERROR);
                }
            },
        };
        let ty = ty.unwrap_or(Type::ERROR);
        if branches.is_empty() {
            // Only `_`: its statements simply run.
            let (stmts, v) = default;
            self.restore(stmts);
            return v;
        }
        self.branch_val(m, branches, default, ty)
    }
}
