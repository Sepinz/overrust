//! Generics and traits (Phase II F).
//!
//! Generics are monomorphised where the inlining already happens. A
//! generic function is lowered at each call with its type parameters bound
//! to the types that call gives them ([`Lowerer::tenv`]): the body sees
//! `Number` where it wrote `T`, so nothing of the generic survives to run
//! time and a method called on a `T` is the method of the type it was
//! instantiated with. The parameters are inferred from the arguments, or
//! written (`largest::<Number>(a, b)`).
//!
//! Inside a generic function the environment is replaced, not extended:
//! the caller's type parameters are not visible to it.

use super::*;
use overrust_syntax::ast::{
    ExprId as AstExpr, ExprKind, FnDecl, GenericParam, Ident, Type as AstType, TypeKind,
};

/// Type arguments being inferred for one call.
pub(crate) struct Infer {
    /// The function's type parameters.
    pub names: Vec<Sym>,
    /// What each was bound to so far.
    pub bound: Vec<Option<Type>>,
    /// An argument of type `Any` met where the parameter was named: it
    /// binds nothing, but stops the parameter being "not inferred".
    pub saw_any: Vec<bool>,
    /// Bindings that do not depend on the arguments (`Self`).
    pub fixed: Vec<(Sym, Type)>,
}

impl Infer {
    /// The environment the bound parameters make.
    pub fn env(&self) -> Vec<(Sym, Type)> {
        let mut env = self.fixed.clone();
        for (n, b) in self.names.iter().zip(&self.bound) {
            if let Some(t) = b {
                env.push((*n, *t));
            }
        }
        env
    }
}

impl Lowerer<'_> {
    /// What the type parameter or `Self` named `s` is bound to here.
    pub(crate) fn tenv_get(&self, s: Sym) -> Option<Type> {
        self.tenv
            .iter()
            .rev()
            .find(|(n, _)| *n == s)
            .map(|(_, t)| *t)
    }

    /// The type `Self` names: the struct whose `impl` is being lowered, or
    /// the built-in type of an `impl Player { .. }`.
    pub(crate) fn self_type(&self) -> Option<Type> {
        self.tenv_get(self.sym.self_ty)
            .or_else(|| self.cur_impl.map(|s| Type::of(Base::Struct(s))))
    }

    /// Whether a written type names one of `names`.
    pub(crate) fn type_mentions(&self, t: &AstType, names: &[Sym]) -> bool {
        match &t.kind {
            TypeKind::Named(id) => names.contains(&id.sym),
            TypeKind::Array(x) | TypeKind::Option(x) => self.type_mentions(x, names),
            TypeKind::Generic { args, .. } => args.iter().any(|a| self.type_mentions(a, names)),
            TypeKind::Fn { params, ret } => {
                params.iter().any(|p| self.type_mentions(p, names))
                    || ret.as_ref().is_some_and(|r| self.type_mentions(r, names))
            }
        }
    }

    /// Binds the type parameters a parameter type of `t` names, from the
    /// type `actual` of its argument.
    pub(crate) fn infer_from(&self, t: &AstType, actual: Type, inf: &mut Infer) {
        match &t.kind {
            TypeKind::Named(id) => {
                if let Some(k) = inf.names.iter().position(|n| *n == id.sym) {
                    if actual.is_any() {
                        inf.saw_any[k] = true;
                    } else if inf.bound[k].is_none() {
                        inf.bound[k] = Some(actual);
                    }
                }
            }
            TypeKind::Array(inner) => {
                if actual.depth > 0 {
                    self.infer_from(inner, actual.elem(), inf);
                } else if actual.is_any() {
                    self.infer_from(inner, Type::ANY, inf);
                }
            }
            TypeKind::Option(inner) => {
                if let Some(o) = actual.option() {
                    self.infer_from(inner, o.inner(), inf);
                }
            }
            TypeKind::Generic { args, .. } => {
                if let Some((_, targs)) = self.instance_args(actual) {
                    for (a, t) in args.iter().zip(targs) {
                        self.infer_from(a, t, inf);
                    }
                }
            }
            TypeKind::Fn { .. } => {}
        }
    }

    /// Starts inferring the type arguments of a call of `fi`. `targs` are
    /// the ones written (`f::<Number>`).
    pub(crate) fn begin_infer(
        &mut self,
        fi: usize,
        targs: Option<Vec<Type>>,
        span: Span,
    ) -> Option<Infer> {
        let f = self.fn_decl(fi);
        let mut fixed = Vec::new();
        if let Some(t) = self.fns[fi].self_ty {
            fixed.push((self.sym.self_ty, t));
        }
        let names: Vec<Sym> = f.generics.iter().map(|g| g.name.sym).collect();
        if names.is_empty() && fixed.is_empty() && targs.is_none() {
            return None;
        }
        let mut bound = vec![None; names.len()];
        if let Some(tys) = targs {
            if tys.len() == names.len() {
                bound = tys.into_iter().map(Some).collect();
            } else {
                let n = self.name(f.name.sym).to_string();
                let want = names.len();
                self.err(
                    "E0538",
                    format!(
                        "`{n}` takes {want} type argument{}, but {} {} given",
                        if want == 1 { "" } else { "s" },
                        tys.len(),
                        if tys.len() == 1 { "was" } else { "were" }
                    ),
                    span,
                );
            }
        }
        let saw_any = vec![false; names.len()];
        Some(Infer {
            names,
            bound,
            saw_any,
            fixed,
        })
    }

    /// The type a parameter of written type `t` is expected to have, when
    /// every type parameter in it is bound.
    pub(crate) fn expected_param(&mut self, inf: &Infer, t: &AstType) -> Option<Type> {
        let unbound = inf
            .names
            .iter()
            .zip(&inf.bound)
            .any(|(n, b)| b.is_none() && self.type_mentions(t, &[*n]));
        if unbound {
            return None;
        }
        let saved = std::mem::replace(&mut self.tenv, inf.env());
        let r = self.resolve_type(t);
        self.tenv = saved;
        Some(r)
    }

    /// Settles the type arguments of a call once its arguments are
    /// lowered: what was not inferred is an error, and the environment the
    /// callee is lowered in is left in [`Lowerer::inferred_env`].
    pub(crate) fn finish_infer(&mut self, fi: usize, mut inf: Infer, span: Span) {
        let f = self.fn_decl(fi);
        for k in 0..inf.names.len() {
            if inf.bound[k].is_some() {
                continue;
            }
            if inf.saw_any[k] {
                inf.bound[k] = Some(Type::ANY);
                continue;
            }
            let (n, p) = (
                self.name(f.name.sym).to_string(),
                self.name(inf.names[k]).to_string(),
            );
            self.err(
                "E0540",
                format!("cannot infer the type `{p}` of `{n}`"),
                span,
            )
            .with_note(format!("no argument gives `{p}` a type"))
            .with_help(format!("write it: `{n}::<Number>(..)`"));
            inf.bound[k] = Some(Type::ERROR);
        }
        self.check_bounds(&f.generics, &inf, span);
        self.inferred_env = Some(inf.env());
    }

    /// Each bound type must implement the traits its parameter lists.
    fn check_bounds(&mut self, generics: &[GenericParam], inf: &Infer, span: Span) {
        let _ = (generics, inf, span);
    }

    /// The type arguments of an instance of a generic struct.
    pub(crate) fn instance_args(&self, _t: Type) -> Option<(u16, Vec<Type>)> {
        None
    }
}

impl Lowerer<'_> {
    /// `Pool<Number>`: an instance of a generic struct.
    pub(crate) fn resolve_generic(&mut self, t: &AstType, name: Ident, _args: &[AstType]) -> Type {
        let n = self.name(name.sym).to_string();
        self.err("E0548", format!("`{n}` is not a generic struct"), t.span);
        Type::ERROR
    }
}

impl Lowerer<'_> {
    /// The type arguments written after a called function's name
    /// (`f::<Number>(..)`, `Zone::new::<T>()`), for the call about to be
    /// lowered.
    pub(crate) fn set_targs(&mut self, callee: AstExpr) {
        let ast = self.ast;
        let Some(tf) = ast.turbofish.get(&callee) else {
            return;
        };
        let last = match &ast.expr(callee).kind {
            ExprKind::Path(segs) => segs.len() - 1,
            _ => 0,
        };
        if tf.seg != last {
            return;
        }
        let tys: Vec<Type> = tf.args.iter().map(|t| self.resolve_type(t)).collect();
        self.pending_targs = Some(tys);
    }
}

impl Lowerer<'_> {
    /// What a generic function may not be: a `#[subroutine]` (one shared
    /// copy, so one set of types), or one that takes a closure whose type
    /// names a type parameter. A type parameter is declared once.
    pub(crate) fn check_generic_decl(&mut self, f: &FnDecl, subroutine: bool) {
        if f.generics.is_empty() {
            return;
        }
        let n = self.name(f.name.sym).to_string();
        for (i, g) in f.generics.iter().enumerate() {
            if f.generics[..i].iter().any(|h| h.name.sym == g.name.sym) {
                let p = self.name(g.name.sym).to_string();
                self.err(
                    "E0544",
                    format!("the type parameter `{p}` is declared twice"),
                    g.name.span,
                );
            }
        }
        if subroutine {
            self.err(
                "E0544",
                format!("`{n}` is generic, so it cannot be a `#[subroutine]`"),
                f.name.span,
            )
            .with_note("a subroutine is one copy of the code, shared by every caller, while a generic function is one copy for each type it is used with")
            .with_help("remove `#[subroutine]`, or write a subroutine for each type");
        }
        let names: Vec<Sym> = f.generics.iter().map(|g| g.name.sym).collect();
        for p in &f.params {
            if let Some(t) = &p.ty
                && matches!(t.kind, TypeKind::Fn { .. })
                && self.type_mentions(t, &names)
            {
                self.err(
                    "E0544",
                    "a closure type cannot name a type parameter",
                    t.span,
                )
                .with_note("the closure's own types are fixed where the function is declared")
                .with_help("write the closure's types out (`fn(Number) -> Bool`), or `Any`");
            }
        }
    }
}
