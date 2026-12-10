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
    ExprId as AstExpr, ExprKind, FnDecl, GenericParam, Ident, Item, ItemKind, Receiver,
    Type as AstType, TypeKind,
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
        self.check_bounds(fi, &f.generics, &inf, span);
        self.inferred_env = Some(inf.env());
    }

    /// Each bound type must implement the traits its parameter lists.
    fn check_bounds(&mut self, fi: usize, generics: &[GenericParam], inf: &Infer, span: Span) {
        for g in generics {
            let Some(k) = inf.names.iter().position(|n| *n == g.name.sym) else {
                continue;
            };
            let Some(t) = inf.bound[k] else { continue };
            for b in &g.bounds {
                let Some(ti) = self.trait_named(b) else {
                    continue;
                };
                if self.implements(ti, t) {
                    continue;
                }
                let (ts, tr, p, f) = (
                    self.ty_str(t),
                    self.name(self.traits[ti as usize].name).to_string(),
                    self.name(g.name.sym).to_string(),
                    self.name(self.fn_decl(fi).name.sym).to_string(),
                );
                self.err(
                    "E0541",
                    format!("the trait bound `{ts}: {tr}` is not satisfied"),
                    span,
                )
                .with_note(format!("`{f}` needs `{p}: {tr}`, and `{p}` is `{ts}` here"))
                .with_help(format!("implement it: `impl {tr} for {ts} {{ .. }}`"));
            }
        }
    }

    /// Whether the type `t` implements trait `tr`. A type that is not known
    /// (`Any`) is let through.
    pub(crate) fn implements(&self, tr: u16, t: Type) -> bool {
        if t.is_any() {
            return true;
        }
        t.depth == 0 && self.trait_impls.contains(&(tr, self.impl_key(t)))
    }

    /// The type an `impl` is recorded under: a generic struct'"'"'s instances
    /// share the struct.
    pub(crate) fn impl_key(&self, t: Type) -> Type {
        t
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

// ------------------------------------------------------------------ traits

/// A `trait`: the methods an `impl` of it provides.
pub(crate) struct TraitDef {
    pub name: Sym,
    /// The item that declares it.
    pub item: usize,
    pub methods: Vec<TraitMethod>,
}

pub(crate) struct TraitMethod {
    pub name: Sym,
    /// Its index among the items of the trait.
    pub inner: usize,
    /// Written with `;`: every `impl` must give it a body.
    pub required: bool,
}

/// Method names an `impl` of a built-in type may not take: the compiler's
/// own array and option methods are looked up first.
const RESERVED_METHODS: &[&str] = &[
    "is_some",
    "is_none",
    "unwrap_or",
    "push",
    "remove",
    "remove_at",
    "sum",
    "sum_by",
    "find",
    "min_by",
    "max_by",
];

/// What an `impl` block is for.
#[derive(Clone, Copy)]
struct Target {
    /// The type its methods are found under: the struct, the built-in
    /// type, or the plain enum.
    ty: Type,
    /// The struct, when it is one.
    st: Option<u16>,
}

impl Lowerer<'_> {
    /// Registers a `trait`.
    pub(crate) fn collect_trait(&mut self, i: usize, name: Ident, items: &[Item]) {
        let mut methods: Vec<TraitMethod> = Vec::new();
        for (j, m) in items.iter().enumerate() {
            let ItemKind::Fn(f) = &m.kind else { continue };
            if methods.iter().any(|t| t.name == f.name.sym) {
                let n = self.name(f.name.sym).to_string();
                self.err(
                    "E0303",
                    format!("`{n}` is defined more than once"),
                    f.name.span,
                );
                continue;
            }
            if m.attr(self.sym.subroutine).is_some() {
                self.err(
                    "E0544",
                    "a method of a trait cannot be a `#[subroutine]`",
                    f.name.span,
                )
                .with_note(
                    "each type that implements the trait has its own copy of a provided method",
                );
            }
            for p in f.params.iter().skip(1) {
                if p.receiver.is_some() {
                    self.err("E0115", "`self` must be the first parameter", p.name.span);
                }
            }
            self.check_closure_decl(f, false);
            self.check_generic_decl(f, false);
            methods.push(TraitMethod {
                name: f.name.sym,
                inner: j,
                required: f.required,
            });
        }
        self.traits.push(TraitDef {
            name: name.sym,
            item: i,
            methods,
        });
        self.declare(name, ItemRef::Trait(self.traits.len() as u16 - 1));
    }

    /// The trait a bound or an `impl` names.
    pub(crate) fn trait_named(&self, id: &Ident) -> Option<u16> {
        match self.item(id) {
            Some(ItemRef::Trait(t)) => Some(*t),
            _ => None,
        }
    }

    /// The methods registered for `t`: a struct's, or those of an `impl` of
    /// a built-in type or plain enum.
    pub(crate) fn methods_of_type(&self, t: Type) -> Option<&[(Sym, usize)]> {
        if t.depth != 0 {
            return None;
        }
        match t.base {
            Base::Struct(i) => self.structs.get(i as usize).map(|s| s.methods.as_slice()),
            _ => self.plain_methods.get(&t).map(Vec::as_slice),
        }
    }

    /// Whether any `impl` of a type that is not a struct has a method
    /// called `name`.
    pub(crate) fn is_plain_method(&self, name: Sym) -> bool {
        self.plain_methods
            .values()
            .any(|v| v.iter().any(|(n, _)| *n == name))
    }

    /// Every method of that name, of any type (for analyses that cannot
    /// tell the receiver's type).
    pub(crate) fn all_methods_named(&self, name: Sym) -> Vec<usize> {
        let mut v: Vec<usize> = Vec::new();
        for s in &self.structs {
            v.extend(
                s.methods
                    .iter()
                    .filter(|(m, _)| *m == name)
                    .map(|(_, f)| *f),
            );
        }
        for ms in self.plain_methods.values() {
            v.extend(ms.iter().filter(|(m, _)| *m == name).map(|(_, f)| *f));
        }
        v
    }

    /// What the target of `impl .. for ty` is, or an error.
    fn impl_target(&mut self, ty: Ident) -> Option<Target> {
        let n = self.name(ty.sym).to_string();
        match self.item(&ty).copied() {
            Some(ItemRef::Struct(si)) => {
                self.note_item(ty.span, ItemRef::Struct(si));
                Some(Target {
                    ty: Type::of(Base::Struct(si)),
                    st: Some(si),
                })
            }
            Some(ItemRef::Enum(e)) => {
                self.note_item(ty.span, ItemRef::Enum(e));
                Some(Target {
                    ty: Type::of(Base::Enum(e)),
                    st: None,
                })
            }
            Some(_) => {
                self.err("E0330", format!("`{n}` is not a struct"), ty.span)
                    .with_help("`impl` blocks add methods to a struct, an enum or a built-in type");
                None
            }
            None => {
                match builtin_type(&n) {
                    Some(t) if t.base == Base::Any => {
                        self.err("E0544", "`impl Any` is not supported", ty.span)
                        .with_note("`Any` is every type, so a method on it would be on none in particular");
                        None
                    }
                    Some(t) => Some(Target { ty: t, st: None }),
                    None => {
                        self.err("E0330", format!("cannot find struct `{n}`"), ty.span)
                            .with_help(
                                "`impl` blocks add methods to a struct, an enum or a built-in type",
                            );
                        None
                    }
                }
            }
        }
    }

    /// Registers the functions of `impl` blocks as methods: of a struct,
    /// or of a built-in type or plain enum. An `impl Trait for Type` adds
    /// the trait's provided methods it does not write itself.
    pub(crate) fn collect_impls(&mut self) {
        let ast = self.ast;
        for (i, item) in ast.items.iter().enumerate() {
            let ItemKind::Impl {
                ty,
                generics,
                targs,
                trait_,
                items,
            } = &item.kind
            else {
                continue;
            };
            self.cur_item = Some(i);
            let Some(target) = self.impl_target(*ty) else {
                continue;
            };
            if !generics.is_empty() || !targs.is_empty() {
                self.err(
                    "E0544",
                    "an `impl` with type parameters needs a generic struct",
                    ty.span,
                );
                continue;
            }
            let mut written: Vec<Sym> = Vec::new();
            for (j, m) in items.iter().enumerate() {
                let ItemKind::Fn(f) = &m.kind else { continue };
                if self.has_method(target, f.name.sym) {
                    let n = self.name(f.name.sym).to_string();
                    self.err(
                        "E0303",
                        format!("`{n}` is defined more than once"),
                        f.name.span,
                    );
                    continue;
                }
                written.push(f.name.sym);
                let sub = self.impl_subroutine(target, ty, m, f);
                for p in f.params.iter().skip(1) {
                    if p.receiver.is_some() {
                        self.err("E0115", "`self` must be the first parameter", p.name.span);
                    }
                }
                if target.st.is_none() {
                    self.check_plain_method(f);
                }
                self.check_closure_decl(f, sub.is_some());
                self.check_generic_decl(f, m.attr(self.sym.subroutine).is_some());
                self.add_method(target, i, j, sub, f.name.sym);
            }
            if let Some(tr) = trait_ {
                self.collect_trait_impl(target, *tr, *ty, items, &written, i);
            }
        }
        self.cur_item = None;
    }

    fn has_method(&self, t: Target, name: Sym) -> bool {
        self.methods_of_type(t.ty)
            .is_some_and(|ms| ms.iter().any(|(n, _)| *n == name))
    }

    /// The subroutine a method of a struct declares, if it is one.
    fn impl_subroutine(
        &mut self,
        target: Target,
        ty: &Ident,
        m: &Item,
        f: &FnDecl,
    ) -> Option<SubIdx> {
        if m.attr(self.sym.subroutine).is_none() || !f.generics.is_empty() {
            return None;
        }
        if target.st.is_none() {
            self.err(
                "E0544",
                "a method of a built-in type or an enum cannot be a `#[subroutine]`",
                f.name.span,
            )
            .with_help("remove `#[subroutine]`");
            return None;
        }
        let full = format!("{}_{}", self.name(ty.sym), self.name(f.name.sym));
        if full.len() > MAX_NAME_LEN {
            self.err(
                "E0302",
                format!("subroutine name `{full}` is not a valid Workshop name"),
                f.name.span,
            )
            .with_note(format!(
                "a method's subroutine is named `Struct_method`, at most {MAX_NAME_LEN} characters"
            ));
        }
        if self.subroutine_names.len() >= MAX_SUBROUTINES {
            self.err(
                "E0309",
                format!("too many subroutines (the Workshop allows {MAX_SUBROUTINES})"),
                f.name.span,
            );
            return None;
        }
        self.subroutine_names.push(Some(full));
        Some(SubIdx(self.subroutine_names.len() as u8 - 1))
    }

    /// What a method of a type that is not a struct may not be.
    fn check_plain_method(&mut self, f: &FnDecl) {
        let n = self.name(f.name.sym).to_string();
        if RESERVED_METHODS.contains(&n.as_str()) {
            self.err(
                "E0544",
                format!("`{n}` is a method the compiler gives arrays and options"),
                f.name.span,
            )
            .with_help("pick another name");
        }
        if f.params.first().and_then(|p| p.receiver) == Some(Receiver::RefMut) {
            self.err(
                "E0544",
                "`&mut self` needs a struct: a built-in value is not a place the method can change",
                f.params[0].name.span,
            )
            .with_help("take `self` and return the new value");
        }
    }

    /// Adds the function at item `i`, position `j`, as a method of `target`.
    fn add_method(&mut self, target: Target, i: usize, j: usize, sub: Option<SubIdx>, name: Sym) {
        self.fns.push(FnInfo {
            item: i,
            inner: Some(j),
            of_struct: target.st,
            self_ty: target.st.is_none().then_some(target.ty),
            sub,
            ctx: Context::Global,
            mixed: false,
        });
        let fi = self.fns.len() - 1;
        match target.st {
            Some(si) => self.structs[si as usize].methods.push((name, fi)),
            None => self
                .plain_methods
                .entry(target.ty)
                .or_default()
                .push((name, fi)),
        }
    }

    /// `impl Trait for Type`: every required method written with the
    /// trait's shape, none the trait lacks, each trait once; the provided
    /// methods the impl leaves out become methods of the type.
    fn collect_trait_impl(
        &mut self,
        target: Target,
        tr: Ident,
        ty: Ident,
        items: &[Item],
        written: &[Sym],
        at: usize,
    ) {
        let Some(ti) = self.trait_named(&tr) else {
            let n = self.name(tr.sym).to_string();
            self.err("E0542", format!("cannot find trait `{n}`"), tr.span)
                .with_help("declare it: `trait Name { fn method(self) -> Number; }`");
            return;
        };
        self.note_item(tr.span, ItemRef::Trait(ti));
        let tname = self.name(self.traits[ti as usize].name).to_string();
        let tyname = self.name(ty.sym).to_string();
        let key = target.ty;
        if !self.trait_impls.insert((ti, key)) {
            self.err(
                "E0543",
                format!("`{tname}` is implemented for `{tyname}` more than once"),
                tr.span,
            );
            return;
        }
        let tr_item = self.traits[ti as usize].item;
        let ast = self.ast;
        let ItemKind::Trait { items: titems, .. } = &ast.items[tr_item].kind else {
            return;
        };
        // What the impl writes must be in the trait, in the trait's shape.
        for m in items {
            let ItemKind::Fn(f) = &m.kind else { continue };
            let Some(tm) = self.traits[ti as usize]
                .methods
                .iter()
                .find(|t| t.name == f.name.sym)
            else {
                let n = self.name(f.name.sym).to_string();
                self.err(
                    "E0543",
                    format!("`{n}` is not a method of the trait `{tname}`"),
                    f.name.span,
                )
                .with_help("put it in a plain `impl` block");
                continue;
            };
            let ItemKind::Fn(tf) = &titems[tm.inner].kind else {
                continue;
            };
            self.check_impl_shape(&tname, tf, f);
        }
        // What it leaves out is provided, or missing.
        let mut missing: Vec<String> = Vec::new();
        let n = self.traits[ti as usize].methods.len();
        for k in 0..n {
            let (name, inner, required) = {
                let t = &self.traits[ti as usize].methods[k];
                (t.name, t.inner, t.required)
            };
            if written.contains(&name) {
                continue;
            }
            if required {
                missing.push(self.name(name).to_string());
                continue;
            }
            self.fns.push(FnInfo {
                item: tr_item,
                inner: Some(inner),
                of_struct: target.st,
                self_ty: target.st.is_none().then_some(target.ty),
                sub: None,
                ctx: Context::Global,
                mixed: false,
            });
            let fi = self.fns.len() - 1;
            match target.st {
                Some(si) => self.structs[si as usize].methods.push((name, fi)),
                None => self
                    .plain_methods
                    .entry(target.ty)
                    .or_default()
                    .push((name, fi)),
            }
        }
        if !missing.is_empty() {
            let list: Vec<String> = missing.iter().map(|m| format!("`{m}`")).collect();
            self.err(
                "E0543",
                format!("`impl {tname} for {tyname}` is missing {}", list.join(", ")),
                tr.span,
            )
            .with_help("write each method the trait requires");
        }
        let _ = at;
    }

    /// A method an `impl` writes takes the receiver and as many arguments
    /// as the trait's.
    fn check_impl_shape(&mut self, tname: &str, want: &FnDecl, got: &FnDecl) {
        let n = self.name(got.name.sym).to_string();
        let kind = |f: &FnDecl| f.params.first().and_then(|p| p.receiver);
        let mutating = |r: Option<Receiver>| r == Some(Receiver::RefMut);
        if want.params.len() != got.params.len()
            || kind(want).is_some() != kind(got).is_some()
            || mutating(kind(want)) != mutating(kind(got))
        {
            self.err(
                "E0543",
                format!("`{n}` does not have the shape the trait `{tname}` gives it"),
                got.name.span,
            )
            .with_note(format!(
                "the trait declares {} parameter{}{}",
                want.params.len(),
                if want.params.len() == 1 { "" } else { "s" },
                match kind(want) {
                    Some(Receiver::RefMut) => ", the first `&mut self`",
                    Some(Receiver::Ref) => ", the first `&self`",
                    Some(Receiver::Value) => ", the first `self`",
                    None => ", with no `self`",
                }
            ));
        }
    }
}

impl Lowerer<'_> {
    /// `recv.method(args)` where an `impl` of a built-in type or plain
    /// enum has a method of that name. The receiver is lowered here, once,
    /// to learn its type: when its type has no such method the lowering is
    /// kept for the rest of the method call (`None`).
    pub(crate) fn plain_method_call(
        &mut self,
        recv: AstExpr,
        method: Ident,
        args: &[overrust_syntax::ast::Arg],
        span: Span,
        stmt: bool,
    ) -> Option<Option<(ExprId, Type)>> {
        let (e, t) = self.expr(recv, None);
        let Some(fi) = self.method_of(t, method.sym) else {
            self.pre_recv = Some((recv, e, t));
            return None;
        };
        self.note_item(method.span, ItemRef::Fn(fi as u16));
        if self
            .fn_decl(fi)
            .params
            .first()
            .and_then(|p| p.receiver)
            .is_none()
        {
            let (m, s) = (self.name(method.sym).to_string(), self.ty_str(t));
            self.err(
                "E0444",
                format!("`{m}` is an associated function of `{s}`, not a method"),
                method.span,
            )
            .with_help(format!("call it as `{s}::{m}(...)`"));
            return Some(None);
        }
        let v = self.user_call_val(
            fi,
            Some(super::call::Recv::Val(Val::S(e, t))),
            args,
            span,
            stmt,
        );
        Some(v.map(|v| self.scalar(v, span)))
    }

    /// The receiver of a method call as an expression: what
    /// [`Self::plain_method_call`] already lowered, or `recv` lowered now.
    pub(crate) fn recv_expr(&mut self, recv: AstExpr, expected: Option<Type>) -> (ExprId, Type) {
        if let Some((r, e, t)) = self.pre_recv
            && r == recv
        {
            self.pre_recv = None;
            return (e, t);
        }
        self.expr(recv, expected)
    }
}

impl Lowerer<'_> {
    /// Every trait a bound names must be declared (E0542). Checked after
    /// every item is collected, so a trait may be declared after its use.
    pub(crate) fn check_declared_bounds(&mut self) {
        let ast = self.ast;
        let mut lists: Vec<(usize, &[GenericParam])> = Vec::new();
        for (i, it) in ast.items.iter().enumerate() {
            match &it.kind {
                ItemKind::Fn(f) => lists.push((i, &f.generics)),
                ItemKind::Struct { generics, .. } => lists.push((i, generics)),
                ItemKind::Impl {
                    generics, items, ..
                } => {
                    lists.push((i, generics));
                    for m in items {
                        if let ItemKind::Fn(f) = &m.kind {
                            lists.push((i, &f.generics));
                        }
                    }
                }
                ItemKind::Trait { items, .. } => {
                    for m in items {
                        if let ItemKind::Fn(f) = &m.kind {
                            lists.push((i, &f.generics));
                        }
                    }
                }
                _ => {}
            }
        }
        for (i, generics) in lists {
            self.cur_item = Some(i);
            for g in generics {
                for b in &g.bounds {
                    match self.trait_named(b) {
                        Some(t) => self.note_item(b.span, ItemRef::Trait(t)),
                        None => {
                            let n = self.name(b.sym).to_string();
                            self.err("E0542", format!("cannot find trait `{n}`"), b.span)
                                .with_help(
                                    "declare it: `trait Name { fn method(self) -> Number; }`",
                                );
                        }
                    }
                }
            }
        }
        self.cur_item = None;
    }
}

impl Lowerer<'_> {
    /// The type function `fi` gives when called as `call` with `args` (and
    /// `recv` as its first argument, for a method call), from the source
    /// alone. A generic function's result that names its type parameters is
    /// found from what the arguments are, as far as the source says.
    pub(crate) fn fn_ret_peek(
        &self,
        fi: usize,
        call: AstExpr,
        recv: Option<AstExpr>,
        args: &[overrust_syntax::ast::Arg],
    ) -> Option<Type> {
        let f = self.fn_decl(fi);
        let r = f.ret.as_ref()?;
        let names: Vec<Sym> = f.generics.iter().map(|g| g.name.sym).collect();
        if names.is_empty() || !self.type_mentions(r, &names) {
            return self.fn_ret_type(fi);
        }
        let n = names.len();
        let mut inf = Infer {
            names,
            bound: vec![None; n],
            saw_any: vec![false; n],
            fixed: Vec::new(),
        };
        let callee = match &self.ast.expr(call).kind {
            ExprKind::Call { callee, .. } => *callee,
            _ => call,
        };
        if let Some(tf) = self.ast.turbofish.get(&callee) {
            for (k, t) in tf.args.iter().enumerate().take(n) {
                inf.bound[k] = self.quiet_type(t, self.self_type(), &[]);
            }
        }
        let mut next = 0;
        let mut args_in_order: Vec<(Option<Sym>, AstExpr)> = Vec::new();
        args_in_order.extend(recv.map(|r| (None, r)));
        args_in_order.extend(args.iter().map(|a| (a.name.map(|n| n.sym), a.value)));
        for (name, value) in args_in_order {
            let idx = match name {
                Some(nm) => f.params.iter().position(|p| p.name.sym == nm)?,
                None => {
                    let i = next;
                    next += 1;
                    i
                }
            };
            if let Some(t) = f.params.get(idx).and_then(|p| p.ty.as_ref())
                && let Some(at) = self.peek_type(value)
            {
                self.infer_from(t, at, &mut inf);
            }
        }
        if inf.bound.iter().any(Option::is_none) {
            return None;
        }
        let info = &self.fns[fi];
        let own = info
            .self_ty
            .or_else(|| info.of_struct.map(|s| Type::of(Base::Struct(s))));
        self.quiet_type(r, own, &inf.env())
    }
}
