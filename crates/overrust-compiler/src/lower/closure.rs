//! Closure parameters on inlined functions (phase II B4).
//!
//! ```text
//! fn count_where(arr: [Number], pred: fn(Number) -> Bool) -> Number {
//!     arr.filter(pred).len()
//! }
//! let n = count_where(scores, |s| s > limit);
//! ```
//!
//! A parameter of type `fn(A, B) -> R` takes a closure literal, or the name
//! of a closure parameter of the enclosing function (forwarding). Nothing
//! is stored at run time: the parameter is a [`Binding::Closure`], and each
//! call of it, `pred(x)`, lowers the closure's body again where the call
//! stands, with the closure's parameters bound to the arguments. The
//! closure's body is lowered in the scopes the literal was written in
//! (kept on [`Lowerer::closure_scopes`] while the call is lowered), so it
//! reads the caller's names and not the function's, and the function's
//! locals cannot see the closure's. Handing the closure to an array method
//! (`arr.filter(pred)`) lowers its body as that method's closure.

use super::structs::Val;
use super::{Binding, Lowerer};
use crate::types::Type;
use overrust_syntax::ast::{
    Arg, ExprId as AstExpr, ExprKind, FnDecl, Ident, ItemKind, Type as AstType, TypeKind,
};
use overrust_syntax::{DiagExt, Span};
use overrust_workshop::graph::{Look, any};
use overrust_workshop::{Stmt, VarIdx, VarScope};

/// Most closure bodies one call, with everything it inlines, may lower.
/// A body is lowered at every call of its closure, so closures that call
/// closures multiply (a closure called twice by a function that is itself
/// called twice by a closure is four copies).
pub(crate) const MAX_EXPANSIONS: u32 = 256;

/// The type a closure parameter is declared with.
#[derive(Clone, Debug)]
pub(crate) struct ClosureSig {
    pub params: Vec<Type>,
    /// `None`: the closure gives no value.
    pub ret: Option<Type>,
}

/// A closure bound to a parameter.
#[derive(Clone, Debug)]
pub(crate) struct ClosureInfo {
    pub params: Vec<Ident>,
    pub body: AstExpr,
    pub sig: ClosureSig,
    /// An error was reported for it: calling it reports nothing more.
    pub poisoned: bool,
    /// Index in [`Lowerer::closure_scopes`] of the scopes of the call the
    /// literal was written in.
    frame: usize,
    /// What `Self` names where it was written.
    cur_impl: Option<u16>,
    /// How many inlined calls were open there (recursion is judged from
    /// that point).
    inline_len: usize,
    /// The body holds a closure of its own, or a call that may.
    body_closure: bool,
    /// Evaluating the body may run actions first: it calls a function with
    /// statements, or a closure.
    pub may_emit: bool,
    /// The variables of the receiver of the `&mut self` method this closure
    /// was given to (see [`Lowerer::check_receiver_unread`]).
    pub guard: Vec<(bool, VarIdx)>,
    /// The type parameters where it was written.
    tenv: Vec<(overrust_syntax::Sym, Type)>,
}

/// Whether a written type is a closure type.
pub(crate) fn is_fn_type(t: &AstType) -> bool {
    matches!(t.kind, TypeKind::Fn { .. })
}

impl Lowerer<'_> {
    /// E0534: a function with a closure parameter is always inlined.
    /// E0532: a closure cannot be a result.
    pub(crate) fn check_closure_decl(&mut self, f: &FnDecl, subroutine: bool) {
        if let Some(r) = f.ret.as_ref()
            && is_fn_type(r)
        {
            self.resolve_type(r);
        }
        if subroutine
            && let Some(p) = f
                .params
                .iter()
                .find(|p| p.ty.as_ref().is_some_and(is_fn_type))
        {
            let n = self.name(f.name.sym).to_string();
            let pn = self.name(p.name.sym).to_string();
            self.err(
                "E0534",
                format!("`{n}` takes a closure (`{pn}`), so it cannot be a `#[subroutine]`"),
                f.name.span,
            )
            .with_note("a closure is substituted into the function where it is called; a subroutine is one shared copy")
            .with_help("remove `#[subroutine]`");
        }
    }

    /// Whether function `fi` has a closure parameter.
    pub(crate) fn has_closure_param(&self, fi: usize) -> bool {
        self.fn_decl(fi)
            .params
            .iter()
            .any(|p| p.ty.as_ref().is_some_and(is_fn_type))
    }

    /// Whether function `fi` calls a closure parameter of its own directly
    /// (not by handing it to an array method), which may run anything.
    pub(crate) fn calls_own_closure(&self, fi: usize) -> bool {
        let f = self.fn_decl(fi);
        let names: Vec<_> = f
            .params
            .iter()
            .filter(|p| p.ty.as_ref().is_some_and(is_fn_type))
            .map(|p| p.name.sym)
            .collect();
        !names.is_empty()
            && self.block_any(&f.body, &mut |l, e| match &l.ast.expr(e).kind {
                ExprKind::Call { callee, .. } => matches!(
                    &l.ast.expr(*callee).kind,
                    ExprKind::Name(i) if names.contains(&i.sym)
                ),
                _ => false,
            })
    }

    /// The signature a closure parameter's type spells out.
    fn closure_sig(&mut self, t: &AstType) -> ClosureSig {
        let TypeKind::Fn { params, ret } = &t.kind else {
            return ClosureSig {
                params: Vec::new(),
                ret: None,
            };
        };
        ClosureSig {
            params: params.iter().map(|p| self.resolve_type(p)).collect(),
            ret: ret.as_ref().map(|r| self.resolve_type(r)),
        }
    }

    fn poisoned_closure(&mut self, sig: ClosureSig) -> u32 {
        self.closures.push(ClosureInfo {
            params: Vec::new(),
            body: AstExpr(0),
            sig,
            poisoned: true,
            frame: 0,
            cur_impl: None,
            inline_len: 0,
            body_closure: false,
            may_emit: true,
            guard: Vec::new(),
            tenv: Vec::new(),
        });
        self.closures.len() as u32 - 1
    }

    /// The closure an argument gives a closure parameter declared `ty`:
    /// a literal, or a closure parameter of the function being lowered.
    /// Called before the arguments' callee scopes are taken.
    ///
    /// `caller_impl` is what `Self` names where the literal is written; the
    /// type is read as the function declares it.
    pub(crate) fn closure_arg(
        &mut self,
        arg: AstExpr,
        ty: &AstType,
        caller_impl: Option<u16>,
    ) -> u32 {
        let sig = self.closure_sig(ty);
        let span = self.span_of(arg);
        let want = sig.params.len();
        match &self.ast.expr(arg).kind {
            ExprKind::Lambda { params, body } => {
                if params.len() != want {
                    let written = self.sm.snippet(ty.span).to_string();
                    self.err(
                        "E0530",
                        format!(
                            "this closure takes {} parameter{}, but the type `{written}` takes {want}",
                            params.len(),
                            if params.len() == 1 { "" } else { "s" },
                        ),
                        span,
                    )
                    .with_help(format!("write a closure of {want} parameter{}", if want == 1 { "" } else { "s" }));
                    return self.poisoned_closure(sig);
                }
                if let Some(tspan) = self.try_in(*body) {
                    self.err("E0496", "`?` cannot be used in a closure", tspan)
                        .with_help("handle the option in the function that takes the closure");
                    return self.poisoned_closure(sig);
                }
                let body_closure = self.body_has_closure(*body);
                let may_emit = self.expr_emits(*body)
                    || self.expr_any(*body, &mut |l, x| l.is_closure_call(x));
                self.closures.push(ClosureInfo {
                    params: params.clone(),
                    body: *body,
                    sig,
                    poisoned: false,
                    frame: self.closure_scopes.len(),
                    cur_impl: caller_impl,
                    inline_len: self.inline_stack.len(),
                    body_closure,
                    may_emit,
                    guard: Vec::new(),
                    tenv: self.tenv.clone(),
                });
                self.closures.len() as u32 - 1
            }
            ExprKind::Name(n) => {
                if let Some((Binding::Closure(ci), decl)) = self.lookup_decl(n.sym) {
                    self.read_decls.extend(decl);
                    let mut info = self.closures[ci as usize].clone();
                    if info.poisoned {
                        return self.poisoned_closure(sig);
                    }
                    if info.sig.params.len() != want {
                        let nm = self.name(n.sym).to_string();
                        self.err(
                            "E0530",
                            format!(
                                "`{nm}` takes {} argument{}, but a closure of {want} is expected",
                                info.sig.params.len(),
                                if info.sig.params.len() == 1 { "" } else { "s" }
                            ),
                            span,
                        );
                        return self.poisoned_closure(sig);
                    }
                    info.sig = sig;
                    self.closures.push(info);
                    return self.closures.len() as u32 - 1;
                }
                self.not_a_closure(arg, ty, span);
                self.poisoned_closure(sig)
            }
            _ => {
                self.not_a_closure(arg, ty, span);
                self.poisoned_closure(sig)
            }
        }
    }

    fn not_a_closure(&mut self, arg: AstExpr, ty: &AstType, span: Span) {
        let named_fn = matches!(&self.ast.expr(arg).kind, ExprKind::Name(n)
            if matches!(self.item(n), Some(super::ItemRef::Fn(_))));
        let d = self.err(
            "E0530",
            format!("expected a closure of type `{}`", self.sm.snippet(ty.span)),
            span,
        );
        if named_fn {
            d.help.push(
                "a function cannot be passed by name; write a closure that calls it: `|x| f(x)`"
                    .into(),
            );
        } else {
            d.help.push("write a closure literal, `|x| ..`, or pass a closure parameter of the enclosing function".into());
        }
    }

    /// The span of a `?` in the expression, if it has one.
    fn try_in(&self, e: AstExpr) -> Option<Span> {
        let mut found = None;
        self.expr_any(e, &mut |l, x| {
            if matches!(l.ast.expr(x).kind, ExprKind::Try(_)) {
                found = Some(l.span_of(x));
                true
            } else {
                false
            }
        });
        found
    }

    /// Whether a closure's body holds a closure, or calls a function that
    /// does: the element of the closure it is in would be taken for that
    /// closure's.
    fn body_has_closure(&self, e: AstExpr) -> bool {
        self.expr_any(e, &mut |l, x| {
            matches!(l.ast.expr(x).kind, ExprKind::Lambda { .. })
                || l.callee_of(x)
                    .is_some_and(|fi| l.fn_has_closure(fi) || l.has_closure_param(fi))
        })
    }

    /// Runs `f` with the scopes of closure `info`'s call in place of the
    /// current ones, as the closure's body sees them.
    fn in_closure_scopes<T>(&mut self, info: &ClosureInfo, f: impl FnOnce(&mut Self) -> T) -> T {
        self.swap_scopes(info.frame);
        let tail = self
            .inline_stack
            .split_off(info.inline_len.min(self.inline_stack.len()));
        let saved_impl = std::mem::replace(&mut self.cur_impl, info.cur_impl);
        let saved_tenv = std::mem::replace(&mut self.tenv, info.tenv.clone());
        self.closure_body += 1;
        let r = f(self);
        self.closure_body -= 1;
        self.cur_impl = saved_impl;
        self.tenv = saved_tenv;
        self.inline_stack.extend(tail);
        self.swap_scopes(info.frame);
        r
    }

    fn swap_scopes(&mut self, k: usize) {
        let mine = self.take_scopes();
        let theirs = std::mem::replace(&mut self.closure_scopes[k], mine);
        self.put_scopes(theirs);
    }

    /// `pred(args)` where `pred` is a closure parameter: the closure's body
    /// with its parameters bound to the arguments.
    pub(crate) fn closure_call(
        &mut self,
        ci: u32,
        name: Ident,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<(overrust_workshop::ExprId, Type)> {
        let info = self.closures[ci as usize].clone();
        if info.poisoned {
            return None;
        }
        let nm = self.name(name.sym).to_string();
        if args.len() != info.sig.params.len() || args.iter().any(|a| a.name.is_some()) {
            self.err(
                "E0530",
                format!(
                    "the closure `{nm}` takes {} argument{}, given {}",
                    info.sig.params.len(),
                    if info.sig.params.len() == 1 { "" } else { "s" },
                    args.len()
                ),
                span,
            )
            .with_help("closure arguments are positional");
            return None;
        }
        if info.sig.ret.is_none() && !stmt {
            self.err(
                "E0530",
                format!("the closure `{nm}` gives no value, but its result is used"),
                span,
            )
            .with_help(format!(
                "declare its type `fn(..) -> Type` to give one, or call `{nm}(..)` as a statement"
            ));
            return None;
        }
        // Arguments are evaluated here, left to right, once.
        let mut vals: Vec<Val> = Vec::with_capacity(args.len());
        for (k, a) in args.iter().enumerate() {
            let want = info.sig.params[k];
            let expected = (!want.is_any()).then_some(want);
            let mut m = self.mark();
            let v = self.val(a.value, expected);
            if !want.accepts(v.ty()) {
                let (w, g) = (self.ty_str(want), self.ty_str(v.ty()));
                self.err(
                    "E0530",
                    format!("the closure `{nm}` takes `{w}`, but this is `{g}`"),
                    self.span_of(a.value),
                );
            }
            for slot in vals.iter_mut() {
                let w = std::mem::replace(slot, Val::S(self.b.null(), Type::ERROR));
                *slot = self.settle_val(&mut m, w);
            }
            let rest: Vec<AstExpr> = args[k + 1..].iter().map(|g| g.value).collect();
            let h = self.hazard(&rest);
            vals.push(self.copy_val_before(v, h));
        }
        let window = stmt && info.sig.ret.is_none() && self.in_text_window();
        let before = self.blocks.last().map_or(0, Vec::len);
        let r = self.closure_body_lowered(&info, &nm, vals, span);
        if window {
            self.check_text_window(&nm, before, span);
        }
        Some(r)
    }

    /// Whether the innermost inlined function is `std::entity`'s
    /// `checked_text`, which runs its closure between a `Text Count` read
    /// and the check that the count rose by one.
    fn in_text_window(&self) -> bool {
        let Some(&fi) = self.inline_stack.last() else {
            return false;
        };
        let info = &self.fns[fi];
        if info.inner.is_some() {
            return false;
        }
        let it = &self.ast.items[info.item];
        let ItemKind::Fn(f) = &it.kind else {
            return false;
        };
        let pk = &self.ast.packages;
        self.int.resolve(f.name.sym) == "checked_text"
            && pk
                .names
                .get(pk.of(it.span) as usize)
                .is_some_and(|n| n == "std::entity")
    }

    /// E0530 unless what the closure emitted since `before` is one action
    /// that creates a text, with nothing that could wait, run another rule
    /// or create or destroy a text beside it: setting variables and `if`
    /// are all it may add. Another rule's text between the count read and
    /// the check would be taken for this one (L1 keeps the old Last Text
    /// ID at the cap).
    fn check_text_window(&mut self, nm: &str, before: usize, span: Span) {
        fn walk(cat: &overrust_catalog::Catalog, s: &[Stmt], creates: &mut u32) -> Option<String> {
            for st in s {
                match st {
                    Stmt::Action { id, .. } => {
                        let a = cat.action(*id);
                        let ident = a.ident;
                        if matches!(
                            ident,
                            "create_hud_text"
                                | "create_in_world_text"
                                | "create_progress_bar_hud_text"
                                | "create_progress_bar_in_world_text"
                        ) {
                            *creates += 1;
                        } else if !(ident.starts_with("set_global_var")
                            || ident.starts_with("set_player_var")
                            || ident.starts_with("modify_global_var")
                            || ident.starts_with("modify_player_var"))
                        {
                            return Some(a.wname.to_string());
                        }
                    }
                    Stmt::If {
                        then, elifs, els, ..
                    } => {
                        let parts = std::iter::once(then)
                            .chain(elifs.iter().map(|(_, b)| b))
                            .chain(els.iter());
                        for b in parts {
                            if let Some(x) = walk(cat, b, creates) {
                                return Some(x);
                            }
                        }
                    }
                    Stmt::While { .. } => return Some("While".to_string()),
                    Stmt::For { .. } => return Some("For".to_string()),
                }
            }
            None
        }
        let Some(block) = self.blocks.last() else {
            return;
        };
        let mut creates = 0;
        let bad = walk(self.cat, &block[before.min(block.len())..], &mut creates);
        let what = match (bad, creates) {
            (Some(a), _) => format!("it also runs `{a}`"),
            (None, n) if n > 1 => format!("it creates {n} texts"),
            _ => return,
        };
        self.err(
            "E0530",
            format!("the closure `{nm}` must be one action that creates one text, but {what}"),
            span,
        )
        .with_note(
            "it runs between a `Text Count` read and the check that the count rose by one: \
             a wait, a loop or an action that can run another rule there could let another \
             text be taken for this one",
        )
        .with_help(
            "pass only the creating action, e.g. `|| create_hud_text(..)`; \
             compute its arguments before",
        );
    }

    /// The closure's body, with its parameters bound to `vals`, lowered in
    /// the scopes it was written in.
    fn closure_body_lowered(
        &mut self,
        info: &ClosureInfo,
        nm: &str,
        vals: Vec<Val>,
        span: Span,
    ) -> (overrust_workshop::ExprId, Type) {
        if !self.count_expansion(span) {
            return (self.b.null(), Type::ERROR);
        }
        let no_locals = self.in_condition || self.lambda_depth > 0;
        let body_emits = info.may_emit;
        self.in_closure_scopes(info, |l| {
            l.push_scope();
            for (k, (p, v)) in info.params.iter().zip(vals).enumerate() {
                if p.sym == l.sym.underscore {
                    continue;
                }
                let declared = info.sig.params.get(k).copied();
                l.bind_closure_param(info, nm, *p, (v, declared), no_locals, body_emits, span);
            }
            let since = l.mark();
            let r = match info.sig.ret {
                Some(rt) => {
                    let expected = (!rt.is_any()).then_some(rt);
                    let (e, t) = l.expr(info.body, expected);
                    if !rt.accepts(t) {
                        let (w, g) = (l.ty_str(rt), l.ty_str(t));
                        l.err(
                            "E0530",
                            format!("the closure `{nm}` should give `{w}`, but this gives `{g}`"),
                            l.span_of(info.body),
                        )
                        .with_help("the closure's type is the one the function declares for it");
                    }
                    (e, if rt.is_any() { t } else { rt })
                }
                None => {
                    l.expr_stmt(info.body);
                    (l.b.null(), Type::VOID)
                }
            };
            l.check_receiver_unread(info, r.0, &since);
            l.pop_scope();
            r
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_closure_param(
        &mut self,
        info: &ClosureInfo,
        nm: &str,
        p: Ident,
        (v, declared): (Val, Option<Type>),
        no_locals: bool,
        body_emits: bool,
        span: Span,
    ) {
        match v {
            Val::S(e, t) => {
                let ty = match declared {
                    Some(d) if !d.is_any() => d,
                    _ => t,
                };
                let reads = super::order::reads_of(self.ast, info.body, p.sym);
                let random = crate::opt::nondeterministic(&self.b, e);
                if random && reads > 1 && no_locals {
                    let pn = self.name(p.sym).to_string();
                    self.err(
                        "E0460",
                        format!("the closure `{nm}` reads `{pn}` more than once, so a random argument would be drawn each time"),
                        span,
                    )
                    .with_help("draw the value once into a variable, outside the condition or closure");
                }
                if info.body_closure && self.lambda_depth > 0 && self.reads_closure_element(e) {
                    let pn = self.name(p.sym).to_string();
                    self.err(
                        "E0406",
                        format!("`{pn}` is the element of an array closure, but the closure `{nm}` has an array closure of its own, which would take it for its element"),
                        span,
                    )
                    .with_help("loop over the array with `for` and call the function there");
                }
                // A value drawn at random is taken once, where the closure
                // is called, not again at each read (a read inside an
                // array closure runs per element: `reads_of` counts it
                // twice).
                // A value that reads what the method changes is copied
                // before the closure runs, so the check sees only the body.
                let reads_guard = !info.guard.is_empty() && self.reads_vars(e, &info.guard);
                let by_value = no_locals
                    || crate::opt::is_constant(&self.b, e)
                    || (reads <= 1 && !body_emits && !random && !reads_guard);
                if by_value {
                    self.bind_value(p, e, ty, true);
                } else {
                    let l = self.new_local(p.sym, ty);
                    self.write_local(l, e);
                    self.bind_at(p, Binding::Local(l), true);
                }
            }
            Val::A(t, leaves) => {
                if info.body_closure
                    && self.lambda_depth > 0
                    && leaves.iter().any(|l| self.leaf_reads_closure(l))
                {
                    let pn = self.name(p.sym).to_string();
                    self.err(
                        "E0406",
                        format!("`{pn}` is the element of an array closure, but the closure `{nm}` has an array closure of its own, which would take it for its element"),
                        span,
                    )
                    .with_help("loop over the array with `for` and call the function there");
                }
                let ty = declared.filter(|d| !d.is_any()).unwrap_or(t);
                let a = self.new_agg(ty, leaves, true);
                self.bind_at(p, Binding::Agg(a), true);
            }
        }
    }

    /// The parameters and body of closure `ci` as a closure of an array
    /// method over an array of `arr_ty`, and what to lower them with.
    pub(crate) fn closure_for_array(&mut self, arg: AstExpr, arr_ty: Type) -> Option<ClosureInfo> {
        let ExprKind::Name(n) = self.ast.expr(arg).kind else {
            return None;
        };
        let (Binding::Closure(ci), decl) = self.lookup_decl(n.sym)? else {
            return None;
        };
        self.read_decls.extend(decl);
        let info = self.closures[ci as usize].clone();
        if info.poisoned {
            return Some(info);
        }
        let nm = self.name(n.sym).to_string();
        let span = self.span_of(arg);
        let k = info.sig.params.len();
        if !(1..=2).contains(&k) {
            self.err(
                "E0530",
                format!("`{nm}` takes {k} arguments, but an array method gives its closure the element, and optionally the index"),
                span,
            );
            return Some(ClosureInfo {
                poisoned: true,
                ..info
            });
        }
        let elem = arr_ty.elem();
        if !info.sig.params[0].accepts(elem)
            || (k == 2 && !info.sig.params[1].accepts(Type::NUMBER))
        {
            let (w, g) = (self.ty_str(info.sig.params[0]), self.ty_str(elem));
            self.err(
                "E0530",
                format!("the closure `{nm}` takes `{w}`, but the array's elements are `{g}`"),
                span,
            );
            return Some(ClosureInfo {
                poisoned: true,
                ..info
            });
        }
        Some(info)
    }

    /// Lowers closure `info` (from [`Self::closure_for_array`]) with
    /// `lower` in the scopes it was written in, and checks what it gives.
    pub(crate) fn lower_closure_for_array<F>(
        &mut self,
        info: &ClosureInfo,
        span: Span,
        lower: F,
    ) -> (overrust_workshop::ExprId, Type)
    where
        F: FnOnce(&mut Self, &[Ident], AstExpr) -> (overrust_workshop::ExprId, Type),
    {
        if info.poisoned {
            return (self.b.null(), Type::ERROR);
        }
        if !self.count_expansion(span) {
            return (self.b.null(), Type::ERROR);
        }
        let (e, t) = self.in_closure_scopes(info, |l| {
            let since = l.mark();
            let r = lower(l, &info.params, info.body);
            l.check_receiver_unread(info, r.0, &since);
            r
        });
        if let Some(rt) = info.sig.ret
            && !rt.accepts(t)
        {
            let (w, g) = (self.ty_str(rt), self.ty_str(t));
            self.err(
                "E0530",
                format!("this closure should give `{w}`, but it gives `{g}`"),
                self.span_of(info.body),
            )
            .with_note("the function takes it as an array method's closure")
            .with_help("the closure's type is the one the function declares for it");
        }
        let _ = span;
        (e, t)
    }

    /// E0531: a closure parameter named where a value is wanted.
    pub(crate) fn closure_as_value(&mut self, name: Ident) -> (overrust_workshop::ExprId, Type) {
        let n = self.name(name.sym).to_string();
        self.err(
            "E0531",
            format!("`{n}` is a closure and cannot be used as a value"),
            name.span,
        )
        .with_note(format!("a closure parameter can only be called, `{n}(x)`, or passed on to an array method or to another function's closure parameter"))
        .with_help("it cannot be stored, returned, compared or put in an array");
        (self.b.null(), Type::ERROR)
    }

    /// E0532: a closure literal where no function takes it.
    pub(crate) fn runtime_closure(&mut self, span: Span) {
        self.err(
            "E0532",
            "a closure cannot be stored or used as a value",
            span,
        )
        .with_note("closures exist only as arguments: array methods and inlined functions with a closure parameter substitute them where they are called")
        .with_help("pass it straight to the function: `count_where(arr, |x| x > 3)`");
    }
}

impl Lowerer<'_> {
    /// A closure standing for an argument that is missing (reported).
    pub(crate) fn closure_missing(&mut self, ty: &AstType) -> u32 {
        let sig = self.closure_sig(ty);
        self.poisoned_closure(sig)
    }

    /// `name(args)` where `name` is a closure parameter, if it is one.
    pub(crate) fn try_closure_call(
        &mut self,
        callee: AstExpr,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<Option<(overrust_workshop::ExprId, Type)>> {
        let ExprKind::Name(name) = self.ast.expr(callee).kind else {
            return None;
        };
        let (Binding::Closure(ci), decl) = self.lookup_decl(name.sym)? else {
            return None;
        };
        self.read_decls.extend(decl);
        let r = self.worked_out_once(|l| l.closure_call(ci, name, args, span, stmt));
        Some(r.map(|(e, t)| (self.one_value(e, t), t)))
    }
}

impl Lowerer<'_> {
    /// E0533 when a closure body changes (`push`, `remove`, ...) an array
    /// or struct that lives in a local of the code that passes it. A
    /// struct bound to a global's places (`&mut self` on a global, inside
    /// an inlined method) is not one. Reports and answers whether it did.
    pub(crate) fn captured_write(&mut self, recv: AstExpr, args: &[Arg], span: Span) -> bool {
        if self.closure_body == 0 {
            return false;
        }
        let Some(root) = self.captured_root(recv) else {
            return false;
        };
        let local = match self.lookup(root) {
            Some(Binding::Local(_) | Binding::Value(..)) => true,
            Some(Binding::Agg(a)) => self.agg_locals(a).next().is_some(),
            _ => false,
        };
        if !local {
            return false;
        }
        self.mark_read(recv);
        for a in args {
            self.mark_read(a.value);
        }
        let n = self.name(root).to_string();
        self.err(
            "E0533",
            format!("a closure cannot change `{n}`, a variable it captures"),
            span,
        )
        .with_note(
            "a closure reads the locals of the code that passes it; its body is an expression",
        )
        .with_help(
            "do the change in the function that takes the closure, or keep the value in a `global`",
        );
        true
    }

    /// The name of the local or `let` an assignment target or receiver is
    /// rooted in; a field of a player or a global is not one.
    fn captured_root(&self, e: AstExpr) -> Option<overrust_syntax::Sym> {
        match &self.ast.expr(e).kind {
            ExprKind::Name(i) => Some(i.sym),
            ExprKind::Paren(x) => self.captured_root(*x),
            ExprKind::Index { base, .. } => self.captured_root(*base),
            ExprKind::Field { base, .. } if self.peek_struct(*base).is_some() => {
                self.captured_root(*base)
            }
            _ => None,
        }
    }

    /// The locals a struct binding stands on.
    fn agg_locals(&self, a: u32) -> impl Iterator<Item = u32> + '_ {
        self.agg_binds[a as usize]
            .leaves
            .iter()
            .filter_map(|l| match l {
                super::structs::Leaf::P(super::stmt::Place {
                    base: super::stmt::PlaceBase::Local(id),
                    ..
                }) => Some(*id),
                _ => None,
            })
    }

    /// Marks the names in `e` as read, for an expression that is refused
    /// and so never lowered (no "unused variable" for what the error says).
    pub(crate) fn mark_read(&mut self, e: AstExpr) {
        let mut names = Vec::new();
        self.expr_any(e, &mut |l, x| {
            if let ExprKind::Name(i) = &l.ast.expr(x).kind {
                names.push(*i);
            }
            false
        });
        for n in names {
            if let Some((_, decl)) = self.lookup_decl(n.sym) {
                self.read_decls.extend(decl);
            }
        }
    }

    /// The variables the receiver of a `&mut self` method stands on, as
    /// (is a player variable, variable).
    pub(crate) fn receiver_vars(&self, bases: &[super::stmt::PlaceBase]) -> Vec<(bool, VarIdx)> {
        use super::stmt::PlaceBase;
        bases
            .iter()
            .map(|b| match b {
                PlaceBase::Global(v) => (false, *v),
                PlaceBase::Player(_, v) => (true, *v),
                PlaceBase::Local(id) => (
                    self.locals[*id as usize].scope == VarScope::Player,
                    self.local_var(*id),
                ),
            })
            .collect()
    }

    /// Whether the value reads one of `vars`.
    fn reads_vars(&self, e: overrust_workshop::ExprId, vars: &[(bool, VarIdx)]) -> bool {
        use overrust_workshop::Expr;
        any(&self.b.prog, e, |_, node| {
            Look::found(match node {
                Expr::Global(v) => vars.contains(&(false, *v)),
                Expr::Player(_, v) => vars.contains(&(true, *v)),
                _ => false,
            })
        })
    }

    fn stmts_read_vars(&self, stmts: &[overrust_workshop::Stmt], vars: &[(bool, VarIdx)]) -> bool {
        use overrust_workshop::Stmt;
        stmts.iter().any(|s| match s {
            Stmt::Action { args, .. } => args.iter().any(|&a| self.reads_vars(a, vars)),
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                self.reads_vars(*cond, vars)
                    || self.stmts_read_vars(then, vars)
                    || elifs
                        .iter()
                        .any(|(c, b)| self.reads_vars(*c, vars) || self.stmts_read_vars(b, vars))
                    || els.as_ref().is_some_and(|b| self.stmts_read_vars(b, vars))
            }
            Stmt::While { cond, body, .. } => {
                self.reads_vars(*cond, vars) || self.stmts_read_vars(body, vars)
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                player.is_some_and(|p| self.reads_vars(p, vars))
                    || [start, stop, step]
                        .iter()
                        .any(|&&x| self.reads_vars(x, vars))
                    || self.stmts_read_vars(body, vars)
            }
        })
    }

    fn stmts_call_sub(&self, stmts: &[overrust_workshop::Stmt]) -> bool {
        use overrust_workshop::Stmt;
        stmts.iter().any(|s| match s {
            Stmt::Action { id, .. } => *id == self.sp.call_subroutine,
            Stmt::If {
                then, elifs, els, ..
            } => {
                self.stmts_call_sub(then)
                    || elifs.iter().any(|(_, b)| self.stmts_call_sub(b))
                    || els.as_ref().is_some_and(|b| self.stmts_call_sub(b))
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => self.stmts_call_sub(body),
        })
    }

    /// E0533 when a closure given to a `&mut self` method reads what the
    /// method changes: it runs inside the method, after its changes, so it
    /// would see the changed value, not the one the program text shows
    /// (Rust refuses the borrow). Judged on what the body lowers to, so a
    /// function it calls, a field path and `self` are all seen. Any field
    /// of the struct counts, also one the method leaves alone.
    fn check_receiver_unread(
        &mut self,
        info: &ClosureInfo,
        result: overrust_workshop::ExprId,
        since: &super::order::Mark,
    ) {
        if info.guard.is_empty() {
            return;
        }
        let read = self.reads_vars(result, &info.guard)
            || self.stmts_read_vars(self.stmts_since(since), &info.guard);
        // A subroutine call carries no reads: what its body reads (and
        // what the subroutines it calls read) is not looked at, so any
        // call in a guarded closure is refused.
        if self.stmts_call_sub(self.stmts_since(since)) {
            self.err(
                "E0533",
                "this closure calls a subroutine, which may read what the `&mut self` method it is given to changes",
                self.span_of(info.body),
            )
            .with_note("the closure runs inside the method, after its changes to `self`; a subroutine's reads are not followed")
            .with_help("call the subroutine before the method and use its result");
            return;
        }
        if read {
            self.err(
                "E0533",
                "this closure reads what the `&mut self` method it is given to changes",
                self.span_of(info.body),
            )
            .with_note("the closure runs inside the method, after its changes to `self`, so it would read the changed value (an inlined function it calls is followed; a subroutine call is refused)")
            .with_help("read the value into a `let` before the call and use that");
        }
    }

    /// Counts a closure body lowered; false (after reporting once) when
    /// one call has lowered over [`MAX_EXPANSIONS`].
    pub(crate) fn count_expansion(&mut self, span: Span) -> bool {
        self.closure_expansions += 1;
        if self.closure_expansions <= MAX_EXPANSIONS {
            return true;
        }
        if self.closure_expansions == MAX_EXPANSIONS + 1 {
            self.err(
                "E0534",
                format!("one call expands over {MAX_EXPANSIONS} closure bodies"),
                span,
            )
            .with_note("a closure's body is lowered again at every call of it, so closures that call closures multiply")
            .with_help("call the closure fewer times, or give the outer function no closure");
        }
        false
    }
}
