//! Questions about the source answered before (or without) lowering it:
//! which expressions a block holds, whether a name is read or assigned,
//! and which functions an expression calls.

use super::*;
use overrust_syntax::ast::{Block, Else, ExprId as AstExpr, StmtKind};

/// Every expression in `b` (nested ones included), parents first.
pub fn block_exprs(ast: &Ast, b: &Block, out: &mut Vec<AstExpr>) {
    for s in &b.stmts {
        stmt_exprs(ast, s, out);
    }
}

pub fn stmt_exprs(ast: &Ast, s: &overrust_syntax::ast::Stmt, out: &mut Vec<AstExpr>) {
    match &s.kind {
        StmtKind::Let { init, .. } => {
            if let Some(e) = init {
                expr_tree(ast, *e, out);
            }
        }
        StmtKind::Assign { target, value, .. } => {
            expr_tree(ast, *target, out);
            expr_tree(ast, *value, out);
        }
        StmtKind::Expr(e) => expr_tree(ast, *e, out),
        StmtKind::LetElse { init, els, .. } => {
            expr_tree(ast, *init, out);
            block_exprs(ast, els, out);
        }
        StmtKind::If {
            cond,
            then,
            els,
            pat,
            ..
        } => {
            if let Some(p) = pat {
                expr_tree(ast, *p, out);
            }
            expr_tree(ast, *cond, out);
            block_exprs(ast, then, out);
            match els {
                Some(Else::Block(b)) => block_exprs(ast, b, out),
                Some(Else::If(s)) => stmt_exprs(ast, s, out),
                None => {}
            }
        }
        StmtKind::While { cond, body } => {
            expr_tree(ast, *cond, out);
            block_exprs(ast, body, out);
        }
        StmtKind::For {
            bind,
            iter,
            step,
            body,
            ..
        } => {
            if let ForBind::Player(p) = bind {
                expr_tree(ast, *p, out);
            }
            expr_tree(ast, *iter, out);
            if let Some(s) = step {
                expr_tree(ast, *s, out);
            }
            block_exprs(ast, body, out);
        }
        StmtKind::Loop { body } | StmtKind::Block(body) => block_exprs(ast, body, out),
        StmtKind::Match { scrutinee, arms } => {
            expr_tree(ast, *scrutinee, out);
            for a in arms {
                for &p in &a.patterns {
                    expr_tree(ast, p, out);
                }
                block_exprs(ast, &a.body, out);
            }
        }
        StmtKind::Return(Some(e)) => expr_tree(ast, *e, out),
        StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue => {}
    }
}

/// The field paths of `sym` that `b` uses (`p.center.x` uses
/// `[center, x]`), or `None` when it uses `sym` as a whole anywhere: as
/// an argument, a value, a receiver. Over-approximates: a shadowing name
/// counts as a use.
pub fn used_paths(ast: &Ast, b: &Block, sym: Sym) -> Option<Vec<Vec<Sym>>> {
    let mut es = Vec::new();
    block_exprs(ast, b, &mut es);
    // Field expressions that are the base of another field: only the
    // longest chain counts.
    let mut inner: std::collections::HashSet<AstExpr> = std::collections::HashSet::new();
    for &e in &es {
        if let ExprKind::Field { base, .. } = &ast.expr(e).kind
            && matches!(ast.expr(*base).kind, ExprKind::Field { .. })
        {
            inner.insert(*base);
        }
    }
    let mut covered: std::collections::HashSet<AstExpr> = std::collections::HashSet::new();
    let mut paths = Vec::new();
    for &e in &es {
        if inner.contains(&e) || !matches!(ast.expr(e).kind, ExprKind::Field { .. }) {
            continue;
        }
        let mut path = Vec::new();
        let mut cur = e;
        while let ExprKind::Field { base, field } = &ast.expr(cur).kind {
            path.push(field.sym);
            cur = *base;
        }
        if matches!(ast.expr(cur).kind, ExprKind::Name(id) if id.sym == sym) {
            path.reverse();
            covered.insert(cur);
            paths.push(path);
        }
    }
    let whole = es.iter().any(|&e| {
        matches!(ast.expr(e).kind, ExprKind::Name(id) if id.sym == sym) && !covered.contains(&e)
    });
    (!whole).then_some(paths)
}

/// `e` and every expression inside it, parents first.
pub fn expr_tree(ast: &Ast, e: AstExpr, out: &mut Vec<AstExpr>) {
    let mut stack = vec![e];
    while let Some(e) = stack.pop() {
        out.push(e);
        let before = stack.len();
        match &ast.expr(e).kind {
            ExprKind::Call { callee, args } => {
                stack.push(*callee);
                stack.extend(args.iter().map(|a| a.value));
            }
            ExprKind::MethodCall { recv, args, .. } => {
                stack.push(*recv);
                stack.extend(args.iter().map(|a| a.value));
            }
            ExprKind::Macro { args, .. } => stack.extend(args.iter().map(|a| a.value)),
            ExprKind::Field { base, .. }
            | ExprKind::Paren(base)
            | ExprKind::Try(base)
            | ExprKind::Unary { expr: base, .. }
            | ExprKind::Cast { expr: base, .. }
            | ExprKind::Lambda { body: base, .. } => stack.push(*base),
            ExprKind::Index { base, index } => stack.extend([*base, *index]),
            ExprKind::Binary { lhs, rhs, .. }
            | ExprKind::Range {
                lo: lhs, hi: rhs, ..
            } => stack.extend([*lhs, *rhs]),
            ExprKind::Array(xs) => stack.extend(xs.iter().copied()),
            ExprKind::If {
                cond, then, els, ..
            } => stack.extend([*cond, *then, *els]),
            ExprKind::Match { scrutinee, arms } => {
                stack.push(*scrutinee);
                for a in arms {
                    stack.extend(a.patterns.iter().copied());
                    stack.push(a.value);
                }
            }
            ExprKind::Struct { fields, base, .. } => {
                stack.extend(fields.iter().map(|f| f.value));
                stack.extend(*base);
            }
            ExprKind::Num(_)
            | ExprKind::Str(_)
            | ExprKind::Bool(_)
            | ExprKind::Null
            | ExprKind::Name(_)
            | ExprKind::Path(_)
            | ExprKind::Error => {}
        }
        // Children in source order.
        stack[before..].reverse();
    }
}

/// The names a format string reads inline: `{score}` (not `{}`, `{0}` or
/// `{{`). Over-approximate: any word in braces counts.
pub fn format_names(fmt: &str) -> impl Iterator<Item = &str> {
    fmt.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(inner, _)| inner.trim()))
        .filter(|inner| !inner.is_empty() && !inner.chars().all(|c| c.is_ascii_digit()))
}

/// Whether `b` names `sym` anywhere (a conservative "is it read").
pub fn mentions(ast: &Ast, b: &Block, sym: Sym) -> bool {
    let mut es = Vec::new();
    block_exprs(ast, b, &mut es);
    es.iter()
        .any(|&e| matches!(ast.expr(e).kind, ExprKind::Name(id) if id.sym == sym))
}

/// The root name of an assignment target and the fields written below
/// it: `a.b.c = ...` is `(a, [b, c])`. An index ends the path there
/// (`a[i].b` writes all of `a`).
pub fn target_path(ast: &Ast, e: AstExpr) -> Option<(Sym, Vec<Sym>)> {
    match &ast.expr(e).kind {
        ExprKind::Name(id) => Some((id.sym, Vec::new())),
        ExprKind::Paren(x) => target_path(ast, *x),
        ExprKind::Index { base, .. } => target_path(ast, *base).map(|(s, _)| (s, Vec::new())),
        ExprKind::Field { base, field } => {
            let (s, mut path) = target_path(ast, *base)?;
            path.push(field.sym);
            Some((s, path))
        }
        _ => None,
    }
}

impl<'a> Lowerer<'a> {
    /// Whether the bodies of tests count in what the whole program does:
    /// while the test being run (or a copy it calls) is lowered, or when
    /// the mode was lowered apart and the tests are only checked. The
    /// mode's own code in a test's build never sees them.
    pub(crate) fn tests_count(&self) -> bool {
        self.testing || (self.count_tests && self.test.is_none())
    }

    /// Whether `span` is in a package read only for tests, while what the
    /// mode does is decided: `compile` has no such package, so the mode's
    /// decisions in a test's build cannot read it either.
    pub(crate) fn tests_only(&self, span: Span) -> bool {
        self.tests_only_package(self.ast.packages.of(span))
    }

    /// [`Self::tests_only`] for a whole package.
    pub(crate) fn tests_only_package(&self, p: u16) -> bool {
        let from = self.ast.packages.tests_only_from;
        !self.tests_count() && from.is_some_and(|f| p >= f)
    }

    /// Every body of the program: rules, functions and methods. Without
    /// the tests and the packages only they read, unless one is being run
    /// or they are being checked: they do not shape the mode.
    pub(crate) fn all_bodies(&self) -> Vec<&'a Block> {
        let ast: &'a Ast = self.ast;
        let mut out = Vec::new();
        for it in &ast.items {
            if self.tests_only(it.span) {
                continue;
            }
            match &it.kind {
                ItemKind::Rule(r) => out.push(&r.body),
                ItemKind::Fn(_) if !self.tests_count() && it.attr(self.sym.test).is_some() => {}
                ItemKind::Fn(f) => out.push(&f.body),
                // A trait's provided methods too (a required one's body
                // is empty).
                ItemKind::Impl { items, .. } | ItemKind::Trait { items, .. } => {
                    for m in items {
                        if let ItemKind::Fn(f) = &m.kind {
                            out.push(&f.body);
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The body (rule, function or method, whole) that holds `at`: what a
    /// `let` there can be written by, since a local is its body's alone.
    /// Every body if none holds it, which a `let` never is outside of.
    pub(crate) fn own_body(&self, at: Span) -> Vec<&'a Block> {
        let bodies = self.all_bodies();
        let own = (bodies.iter())
            .filter(|b| b.span.lo <= at.lo && at.hi <= b.span.hi)
            .min_by_key(|b| b.span.hi - b.span.lo);
        match own {
            Some(b) => vec![*b],
            None => bodies,
        }
    }

    /// The fields of a struct-valued `let` written in the body that holds
    /// it, at `at` (`None`: the whole value may be written). Assignments,
    /// `for` variables and methods that mutate their receiver count.
    pub(crate) fn struct_writes(&self, sym: Sym, at: Span) -> Option<Vec<Vec<Sym>>> {
        let ast = self.ast;
        let mut paths: Vec<Vec<Sym>> = Vec::new();
        let mut whole = false;
        // True when the whole value is written.
        let note = |p: Option<(Sym, Vec<Sym>)>, paths: &mut Vec<Vec<Sym>>| -> bool {
            match p {
                Some((s, path)) if s == sym => {
                    if path.is_empty() {
                        return true;
                    }
                    paths.push(path);
                    false
                }
                _ => false,
            }
        };
        for b in self.own_body(at) {
            let mut stmts = Vec::new();
            collect_stmts(b, &mut stmts);
            for s in stmts {
                match &s.kind {
                    StmtKind::Assign { target, .. } => {
                        whole |= note(target_path(ast, *target), &mut paths)
                    }
                    StmtKind::For { var, .. } if var.sym == sym => whole = true,
                    _ => {}
                }
            }
            let mut es = Vec::new();
            block_exprs(ast, b, &mut es);
            for e in es {
                match &ast.expr(e).kind {
                    ExprKind::MethodCall { recv, method, .. } if self.may_mutate(method.sym) => {
                        whole |= note(target_path(ast, *recv), &mut paths)
                    }
                    // `call_subroutine`-style actions take variables by name.
                    ExprKind::Call { args, .. } => {
                        for a in args {
                            if matches!(ast.expr(a.value).kind, ExprKind::Name(id) if id.sym == sym)
                            {
                                whole = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        (!whole).then_some(paths)
    }

    /// Whether a method called `name` may write its receiver: an array
    /// mutation, or a method declared with `&mut self` (or a free function
    /// called as a method).
    /// Whether a format string in `b` (a string literal argument of a
    /// macro) reads `sym` inline, as `{sym}`.
    pub(crate) fn in_format_string(&self, b: &Block, sym: Sym) -> bool {
        let want = self.name(sym);
        let mut es = Vec::new();
        block_exprs(self.ast, b, &mut es);
        es.iter().any(|&e| {
            let ExprKind::Macro { args, .. } = &self.ast.expr(e).kind else {
                return false;
            };
            args.iter().any(|a| match self.ast.expr(a.value).kind {
                ExprKind::Str(s) => format_names(self.name(s)).any(|n| n == want),
                _ => false,
            })
        })
    }

    /// Whether `e` calls a `&mut self` method, which writes the variable
    /// it is called on (a caller's local, too).
    pub(crate) fn mutates_receiver(&self, e: AstExpr) -> bool {
        let mut es = Vec::new();
        expr_tree(self.ast, e, &mut es);
        es.iter().any(|&x| {
            matches!(&self.ast.expr(x).kind,
                ExprKind::MethodCall { method, .. } if self.is_mut_method(method.sym))
        })
    }

    fn is_mut_method(&self, name: Sym) -> bool {
        self.all_methods_named(name).into_iter().any(|fi| {
            self.fn_decl(fi).params.first().and_then(|p| p.receiver) == Some(Receiver::RefMut)
        })
    }

    fn may_mutate(&self, name: Sym) -> bool {
        let n = self.name(name);
        if matches!(n, "push" | "remove" | "remove_at") {
            return true;
        }
        if matches!(self.item_named(name), Some(ItemRef::Fn(_))) {
            return true;
        }
        self.is_mut_method(name)
    }

    /// Whether `b` assigns `sym` (or a field of it) or mutates it.
    pub(crate) fn assigns_in(&self, b: &Block, sym: Sym) -> bool {
        let ast = self.ast;
        let mut stmts = Vec::new();
        collect_stmts(b, &mut stmts);
        let assigned = stmts.iter().any(|s| match &s.kind {
            StmtKind::Assign { target, .. } => {
                target_path(ast, *target).is_some_and(|(s, _)| s == sym)
            }
            _ => false,
        });
        if assigned {
            return true;
        }
        let mut es = Vec::new();
        block_exprs(ast, b, &mut es);
        es.iter().any(|&e| match &ast.expr(e).kind {
            ExprKind::MethodCall { recv, method, .. } => {
                self.may_mutate(method.sym)
                    && target_path(ast, *recv).is_some_and(|(s, _)| s == sym)
            }
            _ => false,
        })
    }

    /// The functions a call expression may call (a method name can name
    /// methods of several structs).
    pub(crate) fn callees_of(&self, e: AstExpr) -> Vec<usize> {
        match &self.ast.expr(e).kind {
            ExprKind::Call { callee, .. } => match &self.ast.expr(*callee).kind {
                ExprKind::Name(id) => match self.item(id) {
                    Some(ItemRef::Fn(fi)) => vec![*fi as usize],
                    _ => Vec::new(),
                },
                ExprKind::Path(segs) => self.path_fn(segs).into_iter().collect(),
                _ => Vec::new(),
            },
            ExprKind::MethodCall { method, .. } => {
                let mut v: Vec<usize> = Vec::new();
                if let Some(ItemRef::Fn(fi)) = self.item(method) {
                    v.push(*fi as usize);
                }
                v.extend(self.all_methods_named(method.sym));
                v
            }
            _ => Vec::new(),
        }
    }

    /// Every expression that can call something: the bodies of
    /// [`Self::all_bodies`], the conditions of rules, the initial values
    /// of variables and the defaults of parameters.
    pub(crate) fn all_exprs(&self) -> Vec<AstExpr> {
        let mut out = Vec::new();
        for b in self.all_bodies() {
            block_exprs(self.ast, b, &mut out);
        }
        for it in &self.ast.items {
            let e = match &it.kind {
                ItemKind::Rule(r) => r.cond,
                ItemKind::Global(d) | ItemKind::Player(d) => d.init,
                _ => None,
            };
            if let Some(e) = e {
                expr_tree(self.ast, e, &mut out);
            }
        }
        for fi in 0..self.fns.len() {
            for d in self.fn_decl(fi).params.iter().filter_map(|p| p.default) {
                expr_tree(self.ast, d, &mut out);
            }
        }
        out
    }

    /// `Struct::method` (or `Self::method` inside an `impl`).
    pub(crate) fn path_fn(&self, segs: &[Ident]) -> Option<usize> {
        let [ty, m] = segs else { return None };
        let t = self.path_head_type(ty)?;
        self.methods_of_type(t)?
            .iter()
            .find(|(n, _)| *n == m.sym)
            .map(|(_, f)| *f)
    }

    /// The type the first segment of `Type::name` names: a struct or enum,
    /// a built-in type, `Self`, or a type parameter.
    pub(crate) fn path_head_type(&self, ty: &Ident) -> Option<Type> {
        match self.item(ty) {
            Some(ItemRef::Struct(si)) => return Some(Type::of(Base::Struct(*si))),
            Some(ItemRef::Enum(e)) => return Some(Type::of(Base::Enum(*e))),
            Some(_) => return None,
            None => {}
        }
        if let Some(t) = self.tenv_get(ty.sym) {
            return Some(t);
        }
        if self.name(ty.sym) == "Self" {
            return self.self_type();
        }
        builtin_type(self.name(ty.sym))
    }

    /// Whether evaluating `e` may call a subroutine (directly or through
    /// inlined functions).
    pub(crate) fn calls_sub(&self, e: AstExpr) -> bool {
        let mut es = Vec::new();
        expr_tree(self.ast, e, &mut es);
        es.iter().any(|&x| {
            self.callees_of(x)
                .iter()
                .any(|&fi| self.fn_calls_sub.get(fi).copied().unwrap_or(false))
        })
    }

    /// Fills [`Self::fn_calls_sub`]: subroutines, and inlined functions
    /// whose bodies call one.
    pub(crate) fn compute_fn_calls_sub(&mut self) {
        let n = self.fns.len();
        let mut calls: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (fi, c) in calls.iter_mut().enumerate() {
            let mut es = Vec::new();
            block_exprs(self.ast, &self.fn_decl(fi).body, &mut es);
            for e in es {
                c.extend(self.callees_of(e));
            }
        }
        let mut v: Vec<bool> = (0..n).map(|fi| self.fns[fi].sub.is_some()).collect();
        let mut changed = true;
        while changed {
            changed = false;
            for fi in 0..n {
                if !v[fi] && calls[fi].iter().any(|&g| v[g]) {
                    v[fi] = true;
                    changed = true;
                }
            }
        }
        self.fn_calls_sub = v;
    }
}

/// Every statement of `b`, nested ones included.
pub fn collect_stmts<'b>(b: &'b Block, out: &mut Vec<&'b overrust_syntax::ast::Stmt>) {
    for s in &b.stmts {
        out.push(s);
        match &s.kind {
            StmtKind::If { then, els, .. } => {
                collect_stmts(then, out);
                let mut cur = els.as_ref();
                while let Some(e) = cur {
                    match e {
                        Else::Block(b) => {
                            collect_stmts(b, out);
                            cur = None;
                        }
                        Else::If(s) => {
                            out.push(s);
                            if let StmtKind::If { then, els, .. } = &s.kind {
                                collect_stmts(then, out);
                                cur = els.as_ref();
                            } else {
                                cur = None;
                            }
                        }
                    }
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::For { body, .. }
            | StmtKind::Loop { body }
            | StmtKind::LetElse { els: body, .. }
            | StmtKind::Block(body) => collect_stmts(body, out),
            StmtKind::Match { arms, .. } => {
                for a in arms {
                    collect_stmts(&a.body, out);
                }
            }
            _ => {}
        }
    }
}

/// Whether every path through `s` ends in a `return`.
pub fn always_returns(s: &overrust_syntax::ast::Stmt) -> bool {
    let block = |b: &Block| b.stmts.last().is_some_and(always_returns);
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
                    Else::If(inner) => always_returns(inner),
                }
        }
        StmtKind::Match { arms, .. } => {
            arms.iter().any(|a| a.wildcard) && arms.iter().all(|a| block(&a.body))
        }
        _ => false,
    }
}
