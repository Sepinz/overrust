//! Structs.
//!
//! A struct value never exists at run time as one Workshop value. The
//! compiler keeps it as its *leaves*: its fields, a nested struct's fields
//! flattened in turn, each a value of its own (scalar replacement). So
//!
//! * a `global zone: Zone` is one Workshop variable per leaf
//!   (`zone_centre`, `zone_radius`): reading `zone.radius` is reading one
//!   variable (2 elements), writing it one `Set Global Variable`;
//! * a `let` of a struct is one local per leaf, and a leaf the program
//!   never writes whose value is a constant is no variable at all;
//! * an array of structs is one array per leaf ("struct of arrays");
//! * copying a struct copies its leaves, `==` compares them.
//!
//! Packing a struct into one array variable would save variables but
//! cost 3 more elements per field read and a rebuilt array per field write
//! (see `docs/design/v0.3-calling-convention-and-structs.md`).

use super::stmt::{Place, PlaceBase};
use super::*;
use overrust_syntax::ast::{ExprId as AstExpr, ExprKind, FieldInit};
use overrust_workshop::graph::{Look, any};

pub struct FieldDef {
    pub name: Sym,
    pub ty: Type,
    /// The field's first leaf and how many it has.
    pub first: usize,
    pub count: usize,
    pub span: Span,
}

pub struct LeafDef {
    /// Field names from the struct down to the leaf.
    pub path: Vec<Sym>,
    pub ty: Type,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    Pending,
    InProgress,
    Done,
}

pub struct StructDef {
    pub name: Sym,
    pub span: Span,
    pub item: usize,
    pub fields: Vec<FieldDef>,
    pub leaves: Vec<LeafDef>,
    /// Functions of its `impl` blocks, by name.
    pub methods: Vec<(Sym, usize)>,
    pub(super) layout: Layout,
    /// `#[packed]`: a variable of this type keeps its leaves in one array
    /// variable (Phase II A5).
    pub packed: bool,
    /// An enum with payloads (Phase II B3): leaf 0 is its tag, the others
    /// are slots its variants' fields share. See `payload.rs`.
    pub is_enum: bool,
    /// Index of the enum in `Lowerer::enums`, once registered.
    pub enum_idx: Option<u16>,
    /// The variants of an enum, once laid out.
    pub variants: Vec<super::payload::VariantDef>,
    /// The type parameters of a generic struct: it is a template, laid out
    /// only as the instances that name it.
    pub generics: Vec<Sym>,
    /// For an instance (`Pool<Number>`): the template it was made from.
    pub template: Option<u16>,
    /// For an instance: what each type parameter stands for.
    pub env: Vec<(Sym, Type)>,
}

impl StructDef {
    pub(super) fn set_laid_out(&mut self) {
        self.layout = Layout::Done;
    }
}

/// A `global` or `player` variable of a struct type.
pub struct StructVar {
    pub name: Sym,
    /// The struct type, or an array of it.
    pub ty: Type,
    pub global: bool,
    /// One Workshop variable per leaf; for a packed variable, the one
    /// variable that holds every leaf, leaf `k` at index `k`.
    pub leaves: Vec<VarIdx>,
    pub packed: bool,
    pub span: Span,
}

/// What later operands may do to a value already read (see
/// `Lowerer::hazard`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hazard {
    None,
    /// They call a subroutine.
    Calls,
    /// They call a `&mut self` method.
    Mutates,
}

/// One leaf of a struct value: where it is stored, or its value.
#[derive(Clone, Copy, Debug)]
pub enum Leaf {
    P(Place),
    V(ExprId, Type),
}

pub struct AggBind {
    pub ty: Type,
    pub leaves: Vec<Leaf>,
    /// `&self`, a `for` element: not assignable.
    pub readonly: bool,
    /// The closure depth of an array-of-structs closure's element (its
    /// fields read `Current Array Element`), or 0: a nested closure cannot
    /// read it (E0406).
    pub lambda: u32,
}

/// A lowered value: a single value or a struct's leaves.
#[derive(Clone, Debug)]
pub enum Val {
    S(ExprId, Type),
    A(Type, Vec<Leaf>),
}

impl Val {
    pub fn ty(&self) -> Type {
        match self {
            Val::S(_, t) | Val::A(t, _) => *t,
        }
    }

    /// The single value, or `null` of the error type for a struct (one
    /// was not asked for, so an error has been reported).
    pub fn scalar_or_error(self, null: ExprId) -> (ExprId, Type) {
        match self {
            Val::S(e, t) => (e, t),
            Val::A(..) => (null, Type::ERROR),
        }
    }
}

/// Workshop variable names are at most 32 characters.
pub(super) const MAX_VAR_NAME: usize = 32;

/// The most values one struct or enum may hold.
const MAX_LEAVES: usize = 4096;

impl<'a> Lowerer<'a> {
    // ------------------------------------------------------------ declaring

    pub(crate) fn collect_struct_names(&mut self) {
        let ast = self.ast;
        for (i, item) in ast.items.iter().enumerate() {
            if let ItemKind::Enum { name, variants } = &item.kind
                && variants.iter().any(|v| v.has_fields())
            {
                self.structs.push(StructDef {
                    name: name.sym,
                    span: name.span,
                    item: i,
                    fields: Vec::new(),
                    leaves: Vec::new(),
                    methods: Vec::new(),
                    layout: Layout::Pending,
                    packed: false,
                    is_enum: true,
                    enum_idx: None,
                    variants: Vec::new(),
                    generics: Vec::new(),
                    template: None,
                    env: Vec::new(),
                });
                // Declared as the struct type it is stored as: its name is
                // a type like a struct's (`ItemRef::Struct`).
                self.declare(*name, ItemRef::Struct(self.structs.len() as u16 - 1));
                continue;
            }
            if let ItemKind::Enum { name, .. } = &item.kind {
                self.plain_enums
                    .insert((ast.packages.of(name.span), name.sym), ());
                continue;
            }
            let ItemKind::Struct {
                name,
                fields,
                generics,
            } = &item.kind
            else {
                continue;
            };
            let mut seen: Vec<Sym> = Vec::new();
            for f in fields {
                if seen.contains(&f.name.sym) {
                    let n = self.name(f.name.sym).to_string();
                    self.err(
                        "E0332",
                        format!("field `{n}` is declared twice"),
                        f.name.span,
                    );
                }
                seen.push(f.name.sym);
            }
            self.structs.push(StructDef {
                name: name.sym,
                span: name.span,
                item: i,
                fields: Vec::new(),
                leaves: Vec::new(),
                methods: Vec::new(),
                layout: if generics.is_empty() {
                    Layout::Pending
                } else {
                    Layout::Done
                },
                packed: item.attr(self.sym.packed).is_some(),
                is_enum: false,
                enum_idx: None,
                variants: Vec::new(),
                generics: generics.iter().map(|g| g.name.sym).collect(),
                template: None,
                env: Vec::new(),
            });
            self.declare(*name, ItemRef::Struct(self.structs.len() as u16 - 1));
        }
    }

    /// Whether a written type names a struct (or an array of one).
    pub(crate) fn names_struct(&self, t: &overrust_syntax::ast::Type) -> bool {
        match &t.kind {
            TypeKind::Named(id) => {
                let packages = &self.ast.packages;
                let key = packages.resolve(id.sym, id.span, |p, s| {
                    self.items.contains_key(&(p, s)) || self.plain_enums.contains_key(&(p, s))
                });
                matches!(
                    key.and_then(|k| self.items.get(&k)),
                    Some(ItemRef::Struct(_))
                )
            }
            TypeKind::Array(inner) => self.names_struct(inner),
            TypeKind::Generic { name, .. } => {
                matches!(self.item(name), Some(ItemRef::Struct(_)))
            }
            // An option of a struct is refused (E0490).
            TypeKind::Option(_) => false,
            TypeKind::Fn { .. } => false,
        }
    }

    pub(crate) fn layout_structs(&mut self) {
        for si in 0..self.structs.len() {
            self.layout(si);
        }
    }

    /// Whether the struct or enum `si`, which has `n` values so far, can
    /// have `more`; E0552 if not. Each level of structs of structs may
    /// double them, and the Workshop has 128 variables for all.
    pub(super) fn leaves_fit(&mut self, si: usize, n: usize, more: usize, at: Span) -> bool {
        if n + more <= MAX_LEAVES {
            return true;
        }
        // Said once: what holds this type grows from here again.
        if self.diags.list.iter().any(|d| d.code == "E0552") {
            return false;
        }
        let name = self.name(self.structs[si].name).to_string();
        self.err(
            "E0552",
            format!(
                "`{name}` holds more than {MAX_LEAVES} values, counting those of the structs in it"
            ),
            at,
        )
        .with_note(
            "each is a Workshop variable of its own where the value is stored, and there are 128",
        )
        .with_help("keep an index into an array instead of the value itself");
        false
    }

    pub(super) fn layout(&mut self, si: usize) {
        match self.structs[si].layout {
            Layout::Done => return,
            Layout::InProgress if self.structs[si].is_enum => {
                let n = self.name(self.structs[si].name).to_string();
                self.err("E0497", format!("enum `{n}` contains itself"), self.structs[si].span)
                    .with_note("an enum with payloads is stored as a tag and the fields of its variants, so no variant can hold a value of the enum itself")
                    .with_help("store an index into an array instead");
                return;
            }
            Layout::InProgress => {
                let n = self.name(self.structs[si].name).to_string();
                self.err(
                    "E0334",
                    format!("struct `{n}` contains itself"),
                    self.structs[si].span,
                )
                .with_note(
                    "a struct is stored as its fields, so it cannot hold a value of its own type",
                )
                .with_help("store an index into an array instead");
                return;
            }
            Layout::Pending => {}
        }
        self.structs[si].layout = Layout::InProgress;
        if self.structs[si].is_enum {
            self.layout_enum(si);
            return;
        }
        let ast: &'a Ast = self.ast;
        let ItemKind::Struct { fields, .. } = &ast.items[self.structs[si].item].kind else {
            unreachable!("struct items")
        };
        let mut defs = Vec::new();
        let mut leaves = Vec::new();
        // An instance of a generic struct reads its fields with its type
        // parameters bound.
        let saved_env = std::mem::replace(&mut self.tenv, self.structs[si].env.clone());
        for f in fields {
            let ty = self.resolve_type(&f.ty);
            let first = leaves.len();
            match ty.base {
                Base::Struct(inner) if ty.depth == 0 => {
                    self.layout(inner as usize);
                    if self.structs[si].layout != Layout::InProgress {
                        // Cycle reported; keep going with what there is.
                    }
                    let more = self.structs[inner as usize].leaves.len();
                    if !self.leaves_fit(si, leaves.len(), more, f.ty.span) {
                        defs.clear();
                        leaves.clear();
                        break;
                    }
                    for l in &self.structs[inner as usize].leaves {
                        let mut path = vec![f.name.sym];
                        path.extend(&l.path);
                        leaves.push(LeafDef { path, ty: l.ty });
                    }
                }
                Base::Struct(_) => {
                    self.err(
                        "E0335",
                        "a struct field cannot be an array of structs",
                        f.ty.span,
                    )
                    .with_note("an array of structs is one array per field; an array of them inside a struct would be an array of arrays, which the Workshop cannot index in place")
                    .with_help("declare the array as a `global` or `player` variable");
                }
                _ => leaves.push(LeafDef {
                    path: vec![f.name.sym],
                    ty,
                }),
            }
            defs.push(FieldDef {
                name: f.name.sym,
                ty,
                first,
                count: leaves.len() - first,
                span: f.name.span,
            });
        }
        self.tenv = saved_env;
        let s = &mut self.structs[si];
        s.fields = defs;
        s.leaves = leaves;
        s.layout = Layout::Done;
    }

    /// Gives the leaves of struct-typed `global`/`player` variables their
    /// Workshop variables, after every other variable.
    pub(crate) fn collect_struct_vars(
        &mut self,
        list: &[usize],
        used_g: &mut [bool; TEST_ROOM],
        used_p: &mut [bool; TEST_ROOM],
        mut next_g: usize,
        mut next_p: usize,
    ) {
        let ast = self.ast;
        for &i in list {
            let item = &ast.items[i];
            let (global, d) = match &item.kind {
                ItemKind::Global(d) => (true, d),
                ItemKind::Player(d) => (false, d),
                _ => continue,
            };
            if let Some(a) = item.attr(self.sym.index) {
                self.err("E0336", "`#[index]` cannot place a struct variable", a.span)
                    .with_note("a struct variable is one Workshop variable per field");
            }
            self.check_ident_name(d.name, "variable");
            let ty = d.ty.as_ref().map_or(Type::ERROR, |t| self.resolve_type(t));
            if ty.depth > 1 {
                self.err(
                    "E0335",
                    "arrays of arrays of structs are not supported",
                    d.ty.as_ref().map_or(d.name.span, |t| t.span),
                );
            }
            // `--experimental packed-structs` packs every struct variable
            // (not locals, which share variables anyway).
            let packed = ty.depth == 0
                && (self.packed_all || self.struct_of(ty).is_some_and(|sd| sd.packed));
            // A packed variable: one Workshop variable for every leaf.
            let paths = if packed {
                vec![(Vec::new(), Type::ANY.array())]
            } else {
                self.leaf_paths(ty)
            };
            let mut leaves = Vec::new();
            for (k, (path, lt)) in paths.into_iter().enumerate() {
                let (used, next) = if global {
                    (&mut *used_g, &mut next_g)
                } else {
                    (&mut *used_p, &mut next_p)
                };
                while *next < self.room && used[*next] {
                    *next += 1;
                }
                if *next >= self.room {
                    self.err(
                        "E0306",
                        format!(
                            "too many {} variables (the Workshop allows {MAX_VARS})",
                            if global { "global" } else { "player" }
                        ),
                        d.name.span,
                    )
                    .with_note("a struct variable takes one Workshop variable per field");
                    break;
                }
                used[*next] = true;
                let idx = VarIdx(*next as u16);
                let base = self.workshop_name(d.name);
                let name = self.leaf_var_name(base, &path, k);
                let pkg = self.ast.packages.of(d.name.span);
                // A name the user wrote is never renamed to make room: the
                // leaf's name meeting one is refused, in the user's words.
                if let Some(prev) = self.items.get(&(pkg, name)).copied()
                    && !matches!(prev, ItemRef::StructVar(_))
                {
                    self.leaf_meets_a_name(
                        d.name.sym,
                        ty,
                        &path,
                        name,
                        (prev, global),
                        d.name.span,
                    );
                }
                let name = self.unique_leaf_name(name, global, pkg);
                let info = VarInfo {
                    name,
                    ty: lt,
                    idx,
                    span: d.name.span,
                };
                if global {
                    self.globals.push(info);
                } else {
                    self.players.push(info);
                }
                leaves.push(idx);
            }
            self.struct_vars.push(StructVar {
                name: d.name.sym,
                ty,
                global,
                leaves,
                packed,
                span: d.name.span,
            });
            self.declare(
                d.name,
                ItemRef::StructVar(self.struct_vars.len() as u16 - 1),
            );
        }
    }

    // ------------------------------------------------------------- layouts

    /// The struct a type is (or holds the elements of).
    pub fn struct_of(&self, t: Type) -> Option<&StructDef> {
        match t.base {
            Base::Struct(i) => self.structs.get(i as usize),
            _ => None,
        }
    }

    /// The leaves of a value of type `t`: their field paths and types (for
    /// an array of structs, arrays of the leaf types). A non-struct type is
    /// its own single leaf.
    pub fn leaf_paths(&self, t: Type) -> Vec<(Vec<Sym>, Type)> {
        match self.struct_of(t) {
            Some(s) => s
                .leaves
                .iter()
                .map(|l| {
                    let ty = Type {
                        base: l.ty.base,
                        depth: l.ty.depth + t.depth,
                    };
                    (l.path.clone(), ty)
                })
                .collect(),
            None => vec![(Vec::new(), t)],
        }
    }

    pub fn leaf_types(&self, t: Type) -> Vec<Type> {
        self.leaf_paths(t).into_iter().map(|(_, t)| t).collect()
    }

    /// `zone_radius`: a local name for a leaf.
    pub fn leaf_local_name(&mut self, base: Sym, path: &[Sym]) -> Sym {
        if path.is_empty() {
            return base;
        }
        let mut s = self.name(base).to_string();
        for p in path {
            s.push('_');
            s.push_str(self.name(*p));
        }
        self.int.intern(&s)
    }

    // ------------------------------------------------------- static types

    /// A type written in the source, resolved without reporting errors
    /// (`None` if it names nothing). `Self` is the struct `self_ty`.
    pub(crate) fn quiet_type(
        &self,
        t: &overrust_syntax::ast::Type,
        self_ty: Option<Type>,
        env: &[(Sym, Type)],
    ) -> Option<Type> {
        match &t.kind {
            TypeKind::Array(inner) => self.quiet_type(inner, self_ty, env).map(Type::array),
            TypeKind::Option(inner) => {
                let o = crate::types::Opt::of(self.quiet_type(inner, self_ty, env)?)?;
                Some(Type::of(Base::Option(o)))
            }
            TypeKind::Fn { .. } => None,
            TypeKind::Generic { name, args } => match self.item(name) {
                Some(ItemRef::Struct(s)) => {
                    // The instance, if it was made; else the generic struct,
                    // which is as much as the source says (it is a struct).
                    let tys: Option<Vec<Type>> = args
                        .iter()
                        .map(|a| self.quiet_type(a, self_ty, env))
                        .collect();
                    let inst = tys.and_then(|t| self.inst_cache.get(&(*s, t)).copied());
                    Some(Type::of(Base::Struct(inst.unwrap_or(*s))))
                }
                _ => None,
            },
            TypeKind::Named(id) => {
                let n = self.name(id.sym);
                if n == "Self" && self_ty.is_some() {
                    return self_ty;
                }
                if let Some((_, t)) = env.iter().rev().find(|(s, _)| *s == id.sym) {
                    return Some(*t);
                }
                if let Some(t) = self.tenv_get(id.sym) {
                    return Some(t);
                }
                if let Some(t) = builtin_type(n) {
                    return Some(t);
                }
                match self.item(id) {
                    Some(ItemRef::Struct(s)) => Some(Type::of(Base::Struct(*s))),
                    Some(ItemRef::Enum(e)) => Some(Type::of(Base::Enum(*e))),
                    _ if n == "Self" => self_ty,
                    _ => None,
                }
            }
        }
    }

    /// The declared result type of function `fi`.
    pub(crate) fn fn_ret_type(&self, fi: usize) -> Option<Type> {
        let f = self.fn_decl(fi);
        let r = f.ret.as_ref()?;
        // A result that names the function's own type parameters is the
        // type its call gives them, which is not known from the source.
        let mut names: Vec<Sym> = f.generics.iter().map(|g| g.name.sym).collect();
        names.extend(self.impl_params(fi));
        if self.type_mentions(r, &names) {
            return None;
        }
        let info = &self.fns[fi];
        let own = info
            .self_ty
            .or_else(|| info.of_struct.map(|s| Type::of(Base::Struct(s))));
        self.quiet_type(r, own, &[])
    }

    /// The struct type of `e` if it is a struct value, found from the
    /// source alone: whether to lower it as one.
    pub fn peek_struct(&self, e: AstExpr) -> Option<Type> {
        self.peek_type(e).filter(|t| t.is_struct())
    }

    pub(crate) fn peek_type(&self, e: AstExpr) -> Option<Type> {
        match &self.ast.expr(e).kind {
            ExprKind::Struct {
                owner: Some(owner), ..
            } => self
                .enum_named(*owner)
                .map(|si| Type::of(Base::Struct(si as u16))),
            ExprKind::Struct { name, .. } => self.struct_named(*name),
            ExprKind::Path(segs) => self.enum_of_path(segs),
            ExprKind::Paren(x) => self.peek_type(*x),
            ExprKind::Cast { ty, .. } => self.quiet_type(ty, self.self_type(), &[]),
            ExprKind::Name(id) => match self.lookup(id.sym) {
                Some(b) => Some(self.binding_type(b)),
                None => match self.item(id) {
                    Some(ItemRef::StructVar(k)) => Some(self.struct_vars[*k as usize].ty),
                    _ => None,
                },
            },
            ExprKind::Field { base, field } => {
                if let Some(ItemRef::StructVar(k)) = self.item(field)
                    && !self.struct_vars[*k as usize].global
                    && self.peek_struct(*base).is_none()
                {
                    return Some(self.struct_vars[*k as usize].ty);
                }
                let bt = self.peek_type(*base)?;
                if bt.depth != 0 {
                    return None;
                }
                let s = self.struct_of(bt)?;
                s.fields.iter().find(|f| f.name == field.sym).map(|f| f.ty)
            }
            ExprKind::Index { base, .. } => {
                let bt = self.peek_type(*base)?;
                (bt.depth > 0).then(|| bt.elem())
            }
            ExprKind::Call { callee, args } => match &self.ast.expr(*callee).kind {
                ExprKind::Name(id) if self.lookup(id.sym).is_none() => match self.item(id) {
                    Some(ItemRef::Fn(fi)) => self.fn_ret_peek(*fi as usize, *callee, None, args),
                    _ => None,
                },
                ExprKind::Path(segs) => match self.enum_of_path(segs) {
                    Some(t) => Some(t),
                    None => self.fn_ret_peek(self.path_fn(segs)?, *callee, None, args),
                },
                _ => None,
            },
            ExprKind::MethodCall { recv, method, args } => {
                if let Some(rt) = self.peek_struct(*recv) {
                    if rt.depth == 0 {
                        let fi = self.method_of(rt, method.sym)?;
                        return self.fn_ret_peek(fi, e, Some(*recv), args);
                    }
                    // Array-of-structs methods that give structs.
                    return match self.name(method.sym) {
                        "filter" | "sort_by" | "shuffled" | "slice" => Some(rt),
                        "first" | "last" | "random" | "find" | "min_by" | "max_by" => {
                            Some(rt.elem())
                        }
                        _ => None,
                    };
                }
                match self.item(method) {
                    Some(ItemRef::Fn(fi)) => self.fn_ret_peek(*fi as usize, e, Some(*recv), args),
                    _ => None,
                }
            }
            ExprKind::If { then, els, .. } => {
                self.peek_type(*then).or_else(|| self.peek_type(*els))
            }
            ExprKind::Match { arms, .. } => arms.iter().find_map(|a| self.peek_type(a.value)),
            ExprKind::Array(xs) => xs.iter().find_map(|&x| self.peek_type(x)).map(Type::array),
            _ => None,
        }
    }

    fn struct_named(&self, id: Ident) -> Option<Type> {
        match self.item(&id) {
            Some(ItemRef::Struct(s)) => Some(Type::of(Base::Struct(*s))),
            _ if self.name(id.sym) == "Self" => self.self_type(),
            _ => None,
        }
    }

    /// The method `name` of the struct `t`.
    pub fn method_of(&self, t: Type, name: Sym) -> Option<usize> {
        self.methods_of_type(t)?
            .iter()
            .find(|(m, _)| *m == name)
            .map(|(_, f)| *f)
    }

    // -------------------------------------------------------------- values

    /// Lowers `e` as a value: a single one, or a struct's leaves when its
    /// type (expected or its own) is a struct.
    pub fn val(&mut self, e: AstExpr, expected: Option<Type>) -> Val {
        let want = expected
            .filter(|t| t.is_struct())
            .or_else(|| self.peek_struct(e));
        if want.is_some() {
            return match self.agg(e, want) {
                Some((t, l)) => Val::A(t, l),
                None => Val::S(self.b.null(), Type::ERROR),
            };
        }
        let (x, t) = self.expr(e, expected);
        Val::S(x, t)
    }

    /// Checks a value against the type it must have.
    pub fn check_val(&mut self, expected: Type, v: &Val, span: Span) -> bool {
        self.check_assign(expected, v.ty(), span)
    }

    /// A value's leaves (a single value is its own leaf).
    pub fn leaves(&self, v: Val) -> Vec<Leaf> {
        match v {
            Val::S(e, t) => vec![Leaf::V(e, t)],
            Val::A(_, l) => l,
        }
    }

    pub fn leaf_ty(&self, l: &Leaf) -> Type {
        match l {
            Leaf::P(p) => p.ty,
            Leaf::V(_, t) => *t,
        }
    }

    /// The value of a leaf now.
    pub fn leaf_read(&mut self, l: &Leaf) -> ExprId {
        match l {
            Leaf::P(p) => self.read_place(p),
            Leaf::V(e, _) => *e,
        }
    }

    /// Reports a struct value used where a single value is needed.
    pub(crate) fn not_scalar(&mut self, t: Type, span: Span) -> (ExprId, Type) {
        if !t.is_error() {
            let s = self.ty_str(t);
            self.err(
                "E0333",
                format!("a `{s}` cannot be used as a single value here"),
                span,
            )
            .with_note(
                "a struct is stored as its fields; the Workshop has no value holding them all",
            )
            .with_help("use one of its fields, or pass it to a function or variable of its type");
            if self.instance_args(t).is_some() {
                let s = self.ty_str(t);
                if let Some(d) = self.diags.list.last_mut() {
                    d.help.push(format!(
                        "if this is the result of a generic function or method, annotate the `let` with its type: `let x: {s} = ..`"
                    ));
                }
            }
        }
        (self.b.null(), Type::ERROR)
    }

    /// A struct-valued expression in a single-value position.
    pub(crate) fn struct_value_expr(
        &mut self,
        id: AstExpr,
        _expected: Option<Type>,
    ) -> (ExprId, Type) {
        let span = self.span_of(id);
        match self.agg(id, None) {
            Some((t, _)) => self.not_scalar(t, span),
            None => (self.b.null(), Type::ERROR),
        }
    }

    /// Converts a value to a single one (E0333 for a struct).
    pub fn scalar(&mut self, v: Val, span: Span) -> (ExprId, Type) {
        match v {
            Val::S(e, t) => (e, t),
            Val::A(t, _) => self.not_scalar(t, span),
        }
    }

    /// Whether `e` need not be copied to keep its value across a later
    /// subroutine call: a constant, or a local (which only this body
    /// writes; see [`Self::hazard`] for a later operand that does).
    pub(crate) fn keeps_value(&self, e: ExprId) -> bool {
        if crate::opt::is_constant(&self.b, e) {
            return true;
        }
        match self.b.get(e) {
            // The rule's event player is the same for the whole run of the
            // rule, and of any subroutine it calls.
            Expr::Value(f, a) => *f == self.sp.event_player && a.is_empty(),
            Expr::Global(v) => v.0 >= VIRTUAL_BASE && v.0 != u16::MAX,
            Expr::Player(p, v) => {
                v.0 >= VIRTUAL_BASE
                    && v.0 != u16::MAX
                    && matches!(self.b.get(*p), Expr::Value(f, a) if *f == self.sp.event_player && a.is_empty())
            }
            _ => false,
        }
    }

    /// Copies `e` into a new local now (unless it keeps its value
    /// anyway), so that statements emitted before it is used cannot change
    /// it: a later operand that calls a subroutine runs first. Not inside
    /// an argument the game keeps evaluating, which stays a live read.
    pub(crate) fn snapshot(&mut self, e: ExprId, ty: Type) -> ExprId {
        if self.in_condition || self.live_args > 0 || self.keeps_value(e) {
            return e;
        }
        self.force_snapshot(e, ty)
    }

    pub(crate) fn force_snapshot(&mut self, e: ExprId, ty: Type) -> ExprId {
        if crate::opt::is_constant(&self.b, e) {
            return e;
        }
        let n = self.int.intern("_arg");
        let l = self.new_local(n, ty);
        self.write_local(l, e);
        self.read_local(l)
    }

    /// What a value read before the operands `later` are evaluated needs
    /// to keep its value: nothing, a copy unless it is a constant or a
    /// local (a later subroutine call), or a copy unless it is a constant
    /// (a later `&mut self` method, which writes the caller's locals).
    pub(crate) fn hazard(&self, later: &[AstExpr]) -> Hazard {
        if later.iter().any(|&g| self.mutates_receiver(g)) {
            Hazard::Mutates
        } else if later.iter().any(|&g| self.calls_sub(g)) {
            Hazard::Calls
        } else {
            Hazard::None
        }
    }

    /// `e` read now, kept from what operands with hazard `h` do.
    pub(crate) fn copy_before(&mut self, e: ExprId, ty: Type, h: Hazard) -> ExprId {
        match h {
            Hazard::None => e,
            _ if self.live_args > 0 => e,
            Hazard::Calls => self.snapshot(e, ty),
            Hazard::Mutates if self.in_condition => e,
            Hazard::Mutates => self.force_snapshot(e, ty),
        }
    }

    pub(crate) fn copy_leaf_before(&mut self, l: Leaf, h: Hazard) -> Leaf {
        if h == Hazard::None {
            return l;
        }
        let ty = self.leaf_ty(&l);
        let e = self.leaf_read(&l);
        Leaf::V(self.copy_before(e, ty, h), ty)
    }

    pub(crate) fn copy_val_before(&mut self, v: Val, h: Hazard) -> Val {
        match v {
            Val::S(e, t) => Val::S(self.copy_before(e, t, h), t),
            Val::A(t, ls) => Val::A(
                t,
                ls.into_iter()
                    .map(|l| self.copy_leaf_before(l, h))
                    .collect(),
            ),
        }
    }

    /// The leaves of a struct-valued expression (`None` after an error).
    pub fn agg(&mut self, e: AstExpr, expected: Option<Type>) -> Option<(Type, Vec<Leaf>)> {
        let ast = self.ast;
        let span = self.span_of(e);
        match &ast.expr(e).kind {
            ExprKind::Paren(x) => self.agg(*x, expected),
            ExprKind::Cast { expr, ty } => {
                let t = self.resolve_type(ty);
                let (at, l) = self.agg(*expr, Some(t))?;
                self.check_assign(t, at, span);
                Some((t, l))
            }
            ExprKind::Struct {
                owner: Some(owner),
                name,
                fields,
                ..
            } => self.variant_literal(*owner, *name, fields, span),
            ExprKind::Struct {
                name, fields, base, ..
            } => self.struct_literal(*name, fields, *base, span, expected),
            ExprKind::Name(id) => self.agg_name(*id, expected, e),
            ExprKind::Field { base, field } => {
                if let Some(ItemRef::StructVar(k)) = self.item(field).copied()
                    && !self.struct_vars[k as usize].global
                    && self.peek_struct(*base).is_none()
                {
                    self.note_item(field.span, ItemRef::StructVar(k));
                    let (p, pt) = self.expr(*base, Some(Type::PLAYER));
                    let n = self.name(field.sym).to_string();
                    self.expect_player_base(pt, &n, span);
                    self.warn_left_var(p, *field);
                    return Some(self.struct_var_leaves(k, Some(p)));
                }
                let (bt, leaves) = self.agg(*base, None)?;
                self.pick_field(bt, leaves, *field)
            }
            ExprKind::Index { base, index } => {
                let (bt, leaves) = self.agg(*base, None)?;
                if bt.depth == 0 {
                    let s = self.ty_str(bt);
                    self.err(
                        "E0401",
                        format!("cannot index into a value of type `{s}`"),
                        self.span_of(*base),
                    );
                    return None;
                }
                let i = self.index_value(*index);
                let mut out = Vec::with_capacity(leaves.len());
                for l in leaves {
                    out.push(match l {
                        Leaf::P(p) if p.index.is_none() => Leaf::P(Place {
                            index: Some(i),
                            ty: p.ty.elem(),
                            ..p
                        }),
                        l => {
                            let t = self.leaf_ty(&l).elem();
                            let a = self.leaf_read(&l);
                            Leaf::V(self.b.value(self.sp.value_in_array, &[a, i]), t)
                        }
                    });
                }
                Some((bt.elem(), out))
            }
            ExprKind::Path(_) | ExprKind::Call { .. } if self.is_variant_ctor(e) => {
                self.variant_value(e).map(|(t, l, _)| (t, l))
            }
            ExprKind::Call { callee, args } => {
                self.call_expected = expected;
                let v = self.call_val(*callee, args, span)?;
                self.expect_agg(v, expected, span)
            }
            ExprKind::MethodCall { recv, method, args } => {
                let v = self.method_call_val(*recv, *method, args, span, false)?;
                self.expect_agg(v, expected, span)
            }
            ExprKind::If {
                cond,
                then,
                els,
                bind,
                pat,
            } if bind.is_some() || pat.is_some() => {
                if self.refuse_merge_here("an `if let`", span) {
                    return None;
                }
                let want = expected
                    .filter(|t| t.is_struct())
                    .or_else(|| self.peek_struct(*then))
                    .or_else(|| self.peek_struct(*els));
                let v = match (bind, pat) {
                    (Some(name), _) => self.if_let_val(*name, *cond, *then, *els, want, span, true),
                    (None, Some(pat)) => {
                        self.enum_if_let_val(*pat, *cond, *then, *els, want, span, true)
                    }
                    (None, None) => unreachable!("an `if let` has a pattern"),
                };
                match v {
                    Val::A(t, l) => Some((t, l)),
                    Val::S(..) => None,
                }
            }
            ExprKind::If {
                cond,
                then,
                els,
                bind: None,
                pat: None,
            } => {
                if self.calls_sub(*then) || self.calls_sub(*els) {
                    self.conditional_sub_call(span);
                }
                let (c, ct) = self.expr(*cond, Some(Type::BOOL));
                self.expect_bool(ct, self.span_of(*cond));
                let c = if crate::opt::nondeterministic(&self.b, c) {
                    self.force_snapshot(c, Type::BOOL)
                } else {
                    c
                };
                let want = expected
                    .or_else(|| self.peek_struct(*then))
                    .or_else(|| self.peek_struct(*els));
                // Each branch's statements run only when it is taken.
                let m = self.mark();
                let (tt, tl) = self.agg(*then, want)?;
                let then_stmts = self.take_since(&m);
                let (ft, fl) = self.agg(*els, Some(tt))?;
                let else_stmts = self.take_since(&m);
                if !tt.accepts(ft) {
                    self.check_assign(tt, ft, self.span_of(*els));
                    return None;
                }
                let out = self.branch_leaves(m, c, (then_stmts, tl), (else_stmts, fl));
                Some((tt, out))
            }
            ExprKind::Array(elems) => self.struct_array_literal(elems, expected, span),
            ExprKind::Match { scrutinee, arms } => {
                if self.refuse_merge_here("a `match`", span) {
                    return None;
                }
                let want = expected
                    .filter(|t| t.is_struct())
                    .or_else(|| arms.iter().find_map(|a| self.peek_struct(a.value)));
                match self.match_val(*scrutinee, arms, want, span, true) {
                    Val::A(t, l) => Some((t, l)),
                    Val::S(..) => None,
                }
            }
            _ => {
                let (_, t) = self.expr(e, expected);
                if let Some(want) = expected {
                    self.check_assign(want, t, span);
                } else if !t.is_error() {
                    let s = self.ty_str(t);
                    self.err("E0313", format!("expected a struct, found `{s}`"), span);
                }
                None
            }
        }
    }

    /// A `match` or an `if let` that produces a struct, or an enum, needs
    /// statements to run only the arm taken (E0335 where there is no place
    /// for one: a condition, which the game evaluates again and again, or
    /// a closure). True if it was refused.
    fn refuse_merge_here(&mut self, what: &str, span: Span) -> bool {
        if !self.in_condition && self.lambda_depth == 0 {
            return false;
        }
        self.err(
            "E0335",
            format!("{what} that produces a struct or enum value cannot be used in a condition or a closure"),
            span,
        )
        .with_note("its fields are chosen by statements before this one, and a condition or a closure has none")
        .with_help("store the value in a `let` first, outside the condition or closure");
        true
    }

    /// An arm's value of a `match` or `if let`: the fields of a struct
    /// when `agg`, else a single value.
    pub(crate) fn arm_val(&mut self, e: AstExpr, expected: Option<Type>, agg: bool) -> Val {
        if !agg {
            let (x, t) = self.expr(e, expected);
            return Val::S(x, t);
        }
        match self.agg(e, expected.filter(|t| t.is_struct())) {
            Some((t, l)) => Val::A(t, l),
            None => Val::S(self.b.null(), Type::ERROR),
        }
    }

    fn expect_agg(
        &mut self,
        v: Val,
        expected: Option<Type>,
        span: Span,
    ) -> Option<(Type, Vec<Leaf>)> {
        match v {
            Val::A(t, l) => Some((t, l)),
            Val::S(_, t) => {
                if let Some(want) = expected {
                    self.check_assign(want, t, span);
                } else if !t.is_error() {
                    let s = self.ty_str(t);
                    self.err("E0313", format!("expected a struct, found `{s}`"), span);
                }
                None
            }
        }
    }

    fn agg_name(
        &mut self,
        id: Ident,
        expected: Option<Type>,
        e: AstExpr,
    ) -> Option<(Type, Vec<Leaf>)> {
        if let Some((b, decl)) = self.lookup_decl(id.sym) {
            self.read_decls.extend(decl);
            self.note_binding(id, b, decl);
            if let Binding::Agg(a) = b {
                let ab = &self.agg_binds[a as usize];
                if ab.lambda != 0 && ab.lambda != self.lambda_depth {
                    let n = self.name(id.sym).to_string();
                    self.err(
                        "E0406",
                        format!("`{n}` belongs to an outer closure and cannot be used here"),
                        id.span,
                    )
                    .with_note("the Workshop's `Current Array Element` always refers to the innermost array operation")
                    .with_help("store the outer value in a `let` before the inner closure");
                    return None;
                }
                let ab = &self.agg_binds[a as usize];
                return Some((ab.ty, ab.leaves.clone()));
            }
        } else if let Some(ItemRef::StructVar(k)) = self.item(&id).copied() {
            self.note_item(id.span, ItemRef::StructVar(k));
            if self.struct_vars[k as usize].global {
                return Some(self.struct_var_leaves(k, None));
            }
            if !self.has_player(id.sym, id.span) {
                let n = self.name(id.sym).to_string();
                self.err(
                    "E0407",
                    format!("player variable `{n}` used without a player"),
                    id.span,
                )
                .with_help(format!(
                    "this rule has no event player; write `some_player.{n}`"
                ));
                return None;
            }
            let ep = self.b.value0(self.sp.event_player);
            self.warn_left_var(ep, id);
            return Some(self.struct_var_leaves(k, Some(ep)));
        }
        let (_, t) = self.expr(e, expected);
        if !t.is_error() {
            let s = self.ty_str(t);
            let want = expected.map(|w| self.ty_str(w));
            let msg = match want {
                Some(w) => format!("mismatched types: expected `{w}`, found `{s}`"),
                None => format!("expected a struct, found `{s}`"),
            };
            self.err("E0313", msg, id.span);
        }
        None
    }

    /// The leaves of struct variable `k` (of player `p` for a player one).
    fn struct_var_leaves(&mut self, k: u16, p: Option<ExprId>) -> (Type, Vec<Leaf>) {
        let sv = &self.struct_vars[k as usize];
        let ty = sv.ty;
        let idxs = sv.leaves.clone();
        let tys = self.leaf_types(ty);
        if sv.packed {
            // Leaf `k` is element `k` of the one variable.
            let v = idxs[0];
            let leaves = (tys.into_iter().enumerate())
                .map(|(k, t)| {
                    let i = self.b.num(k as f64);
                    Leaf::P(Place {
                        base: match p {
                            None => PlaceBase::Global(v),
                            Some(p) => PlaceBase::Player(p, v),
                        },
                        index: Some(i),
                        ty: t,
                    })
                })
                .collect();
            return (ty, leaves);
        }
        let leaves = idxs
            .iter()
            .zip(tys)
            .map(|(&v, t)| {
                Leaf::P(Place {
                    base: match p {
                        None => PlaceBase::Global(v),
                        Some(p) => PlaceBase::Player(p, v),
                    },
                    index: None,
                    ty: t,
                })
            })
            .collect();
        (ty, leaves)
    }

    /// The leaves of field `field` of a struct value.
    pub(crate) fn pick_field<T: Clone>(
        &mut self,
        bt: Type,
        leaves: Vec<T>,
        field: Ident,
    ) -> Option<(Type, Vec<T>)> {
        let fname = self.name(field.sym).to_string();
        let is_enum = self.struct_of(bt).is_some_and(|s| s.is_enum);
        let found = (bt.depth == 0)
            .then(|| self.struct_of(bt))
            .flatten()
            .filter(|s| !s.is_enum)
            .and_then(|s| s.fields.iter().find(|f| f.name == field.sym))
            .map(|f| (f.ty, f.first, f.count));
        let Some((ty, first, count)) = found else {
            if bt.is_error() {
                return None;
            }
            let s = self.ty_str(bt);
            let cands: Vec<String> = self
                .struct_of(bt)
                .filter(|s| !s.is_enum)
                .map(|s| {
                    s.fields
                        .iter()
                        .map(|f| self.name(f.name).to_string())
                        .collect()
                })
                .unwrap_or_default();
            let sug = suggest(&fname, cands.iter().map(String::as_str)).map(str::to_string);
            let d = self.err(
                "E0420",
                format!("no field `{fname}` on type `{s}`"),
                field.span,
            );
            if let Some(sug) = sug {
                d.did_you_mean(&sug);
            }
            if is_enum {
                d.help.push(
                    "the fields of an enum's variants are read with `match` or `if let`".into(),
                );
            }
            return None;
        };
        // A value whose lowering failed (already reported) has no leaves.
        leaves.get(first..first + count).map(|l| (ty, l.to_vec()))
    }

    /// An array index used once per leaf: a random one is drawn once.
    fn index_value(&mut self, index: AstExpr) -> ExprId {
        let (i, it) = self.expr(index, Some(Type::NUMBER));
        if !Type::NUMBER.accepts(it) {
            let s = self.ty_str(it);
            self.err(
                "E0402",
                format!("array index must be a `Number`, found `{s}`"),
                self.span_of(index),
            );
        }
        if crate::opt::nondeterministic(&self.b, i) && !self.in_condition {
            return self.force_snapshot(i, Type::NUMBER);
        }
        i
    }

    /// `Name { field: value, other, ..base }`
    fn struct_literal(
        &mut self,
        name: Ident,
        fields: &[FieldInit],
        base: Option<AstExpr>,
        span: Span,
        expected: Option<Type>,
    ) -> Option<(Type, Vec<Leaf>)> {
        let Some(ty) = self.struct_named(name) else {
            let n = self.name(name.sym).to_string();
            let cands: Vec<String> = self
                .structs
                .iter()
                .map(|s| self.name(s.name).to_string())
                .collect();
            let sug = suggest(&n, cands.iter().map(String::as_str)).map(str::to_string);
            let d = self.err("E0330", format!("cannot find struct `{n}`"), name.span);
            if let Some(s) = sug {
                d.help.push(format!("did you mean `{s}`?"));
            }
            for f in fields {
                self.val(f.value, None);
            }
            return None;
        };
        if let Base::Struct(si) = ty.base {
            self.note_item(name.span, ItemRef::Struct(si));
        }
        let ty = self.literal_instance(ty, name, fields, expected, span)?;
        let n = self.struct_of(ty).map_or(0, |s| s.leaves.len());
        let mut out: Vec<Option<Leaf>> = vec![None; n];
        let mut given: Vec<Sym> = Vec::new();
        for (k, f) in fields.iter().enumerate() {
            let def = self
                .struct_of(ty)
                .and_then(|s| s.fields.iter().find(|d| d.name == f.name.sym))
                .map(|d| (d.ty, d.first, d.count));
            let rest: Vec<AstExpr> = fields[k + 1..]
                .iter()
                .map(|g| g.value)
                .chain(base)
                .collect();
            let later = self.hazard(&rest);
            let Some((fty, first, count)) = def else {
                let fname = self.name(f.name.sym).to_string();
                let s = self.ty_str(ty);
                self.err(
                    "E0420",
                    format!("no field `{fname}` on type `{s}`"),
                    f.name.span,
                );
                self.val(f.value, None);
                continue;
            };
            if given.contains(&f.name.sym) {
                let fname = self.name(f.name.sym).to_string();
                self.err(
                    "E0332",
                    format!("field `{fname}` is given twice"),
                    f.name.span,
                );
            }
            given.push(f.name.sym);
            let mut m = self.mark();
            let v = self.val(f.value, Some(fty));
            self.check_val(fty, &v, self.span_of(f.value));
            // Fields are evaluated in the order written.
            self.settle_leaves(&mut m, &mut out);
            let v = self.copy_val_before(v, later);
            let ls = self.leaves(v);
            if ls.len() == count {
                for (j, l) in ls.into_iter().enumerate() {
                    out[first + j] = Some(l);
                }
            }
        }
        if let Some(b) = base {
            let mut m = self.mark();
            let (bt, bl) = self.agg(b, Some(ty))?;
            self.settle_leaves(&mut m, &mut out);
            if !ty.accepts(bt) {
                self.check_assign(ty, bt, self.span_of(b));
                return None;
            }
            for (slot, l) in out.iter_mut().zip(bl) {
                if slot.is_none() {
                    *slot = Some(l);
                }
            }
        } else if let Some(s) = self.struct_of(ty) {
            let missing: Vec<String> = s
                .fields
                .iter()
                .filter(|f| !given.contains(&f.name))
                .map(|f| format!("`{}`", self.name(f.name)))
                .collect();
            if !missing.is_empty() {
                let sname = self.name(s.name).to_string();
                self.err(
                    "E0331",
                    format!(
                        "missing {} {} in `{sname}`",
                        if missing.len() == 1 {
                            "field"
                        } else {
                            "fields"
                        },
                        missing.join(", ")
                    ),
                    span,
                )
                .with_help(
                    "give every field a value, or take the others from another value with `..base`",
                );
                return None;
            }
        }
        let null = self.b.null();
        let tys = self.leaf_types(ty);
        let leaves = out
            .into_iter()
            .zip(tys)
            .map(|(l, t)| l.unwrap_or(Leaf::V(null, t)))
            .collect();
        Some((ty, leaves))
    }

    /// `[Zone { .. }, Zone { .. }]`: one array per leaf.
    fn struct_array_literal(
        &mut self,
        elems: &[AstExpr],
        expected: Option<Type>,
        span: Span,
    ) -> Option<(Type, Vec<Leaf>)> {
        let ty = expected
            .filter(|t| t.is_struct() && t.depth > 0)
            .or_else(|| {
                elems
                    .iter()
                    .find_map(|&x| self.peek_struct(x))
                    .map(Type::array)
            });
        let Some(mut ty) = ty else {
            let (_, t) = self.array_expr(elems, expected, span);
            if let Some(want) = expected {
                self.check_assign(want, t, span);
            }
            return None;
        };
        if ty.depth > 1 {
            self.err(
                "E0335",
                "arrays of arrays of structs are not supported",
                span,
            );
            return None;
        }
        let mut tys = self.leaf_types(ty);
        if elems.is_empty() {
            let leaves = tys
                .into_iter()
                .map(|t| Leaf::V(self.b.value0(self.sp.empty_array), t))
                .collect();
            return Some((ty, leaves));
        }
        if elems.len() > 1000 {
            self.err(
                "E0414",
                "arrays are limited to 1000 elements in the Workshop",
                span,
            );
        }
        let mut cols: Vec<Vec<ExprId>> = vec![Vec::with_capacity(elems.len()); tys.len()];
        for (k, &x) in elems.iter().enumerate() {
            let later = self.hazard(&elems[k + 1..]);
            let mut m = self.mark();
            let (et, ls) = self.agg(x, Some(ty.elem()))?;
            // Of a generic struct only the name was known (`[Pair { .. }]`):
            // the first element says which one the array is of.
            if k == 0
                && let Some((generic, _)) = self.instance_args(et)
                && ty.elem() == Type::of(Base::Struct(generic))
            {
                ty = et.array();
                tys = self.leaf_types(ty);
                cols = vec![Vec::with_capacity(elems.len()); tys.len()];
            }
            if !ty.elem().accepts(et) {
                self.check_assign(ty.elem(), et, self.span_of(x));
                return None;
            }
            // Elements are evaluated in the order written: the fields of
            // earlier ones are read before this one's statements run.
            for (c, &t) in cols.iter_mut().zip(&tys) {
                for e in c.iter_mut() {
                    *e = self.settle(&mut m, *e, t);
                }
            }
            for (c, l) in cols.iter_mut().zip(ls) {
                let l = self.copy_leaf_before(l, later);
                c.push(self.leaf_read(&l));
            }
        }
        let leaves = cols
            .into_iter()
            .zip(tys)
            .map(|(c, t)| Leaf::V(self.b.value(self.sp.array, &c), t))
            .collect();
        Some((ty, leaves))
    }

    // ---------------------------------------------------------------- places

    /// The leaves of an assignable struct value: where to store each.
    pub fn place_leaves(&mut self, e: AstExpr) -> Option<(Type, Vec<Place>)> {
        let (ty, places) = self.place_leaves_of(e)?;
        match places.into_iter().collect::<Option<Vec<Place>>>() {
            Some(p) => Some((ty, p)),
            None => {
                let n = self.root_name(e);
                self.err("E0475", format!("cannot assign to `{n}`"), self.span_of(e))
                    .with_note(
                        "`&self`, loop elements and parameters bound to constants are read-only",
                    );
                None
            }
        }
    }

    /// The name a place expression starts from.
    fn root_name(&self, e: AstExpr) -> String {
        match &self.ast.expr(e).kind {
            ExprKind::Paren(x)
            | ExprKind::Field { base: x, .. }
            | ExprKind::Index { base: x, .. } => self.root_name(*x),
            ExprKind::Name(id) => self.name(id.sym).to_string(),
            _ => "this value".to_string(),
        }
    }

    /// The leaves of a struct place, each `None` where the leaf has no
    /// variable (a constant the program never writes there). A field of
    /// the value needs only its own leaves to be variables: `l.q.p.y = 5`
    /// is fine when `l.m` is a constant, and `ls[i].x = 5` when another
    /// field of `ls` is.
    fn place_leaves_of(&mut self, e: AstExpr) -> Option<(Type, Vec<Option<Place>>)> {
        let ast = self.ast;
        let span = self.span_of(e);
        let all =
            |r: Option<(Type, Vec<Place>)>| r.map(|(t, p)| (t, p.into_iter().map(Some).collect()));
        match &ast.expr(e).kind {
            ExprKind::Paren(x) => self.place_leaves_of(*x),
            ExprKind::Name(id) => {
                if let Some((b, decl)) = self.lookup_decl(id.sym) {
                    self.note_binding(*id, b, decl);
                    let n = self.name(id.sym).to_string();
                    let Binding::Agg(a) = b else {
                        self.err("E0475", format!("cannot assign a struct to `{n}`"), span);
                        return None;
                    };
                    let ab = &self.agg_binds[a as usize];
                    let ty = ab.ty;
                    if ab.readonly {
                        self.err("E0475", format!("cannot assign to `{n}`"), span)
                            .with_note("`&self`, loop elements and parameters bound to constants are read-only");
                        return None;
                    }
                    let places = ab
                        .leaves
                        .iter()
                        .map(|l| match l {
                            Leaf::P(p) => Some(*p),
                            Leaf::V(..) => None,
                        })
                        .collect();
                    return Some((ty, places));
                }
                match self.item(id).copied() {
                    Some(ItemRef::StructVar(k)) => {
                        self.note_item(id.span, ItemRef::StructVar(k));
                        let p = if self.struct_vars[k as usize].global {
                            None
                        } else if !self.has_player(id.sym, span) {
                            let n = self.name(id.sym).to_string();
                            self.err(
                                "E0407",
                                format!("player variable `{n}` used without a player"),
                                span,
                            )
                            .with_help(format!("write `some_player.{n} = ...`"));
                            return None;
                        } else {
                            let ep = self.b.value0(self.sp.event_player);
                            self.warn_left_var(ep, *id);
                            Some(ep)
                        };
                        let (ty, leaves) = self.struct_var_leaves(k, p);
                        all(Some((ty, places_of(leaves))))
                    }
                    _ => {
                        self.place(e)?;
                        None
                    }
                }
            }
            ExprKind::Field { base, field } => {
                if let Some(ItemRef::StructVar(k)) = self.item(field).copied()
                    && !self.struct_vars[k as usize].global
                    && self.peek_struct(*base).is_none()
                {
                    self.note_item(field.span, ItemRef::StructVar(k));
                    let (p, pt) = self.worked_out_once(|l| l.expr(*base, Some(Type::PLAYER)));
                    let fname = self.name(field.sym).to_string();
                    self.expect_player_base(pt, &fname, self.span_of(*base));
                    self.note_target(p, pt);
                    self.warn_left_var(p, *field);
                    let (ty, leaves) = self.struct_var_leaves(k, Some(p));
                    return all(Some((ty, places_of(leaves))));
                }
                let (bt, places) = self.place_leaves_of(*base)?;
                self.pick_field(bt, places, *field)
            }
            ExprKind::Index { base, index } => {
                let (bt, places) = self.place_leaves_of(*base)?;
                if bt.depth == 0 {
                    let s = self.ty_str(bt);
                    self.err(
                        "E0401",
                        format!("cannot index into a value of type `{s}`"),
                        self.span_of(*base),
                    );
                    return None;
                }
                if places.iter().flatten().any(|p| p.index.is_some()) {
                    self.err(
                        "E0478",
                        "nested index assignment is not supported by the Workshop",
                        span,
                    );
                    return None;
                }
                let i = self.index_value(*index);
                // Read once per leaf store: copied unless it keeps its value.
                let i = self.snapshot(i, Type::NUMBER);
                let places = places
                    .into_iter()
                    .map(|p| {
                        p.map(|p| Place {
                            index: Some(i),
                            ty: p.ty.elem(),
                            ..p
                        })
                    })
                    .collect();
                Some((bt.elem(), places))
            }
            _ => {
                self.err("E0470", "invalid assignment target", span)
                    .with_help("assign to a variable, a field, or `array[index]`");
                None
            }
        }
    }

    /// The variable a place stores into.
    fn place_var(&self, p: &Place) -> (VarScope, VarIdx) {
        match p.base {
            PlaceBase::Global(v) => (VarScope::Global, v),
            PlaceBase::Player(_, v) => (VarScope::Player, v),
            PlaceBase::Local(l) => (self.locals[l as usize].scope, self.local_var(l)),
        }
    }

    /// Whether IR `e` reads variable `var`.
    pub(crate) fn reads_var(&self, e: ExprId, var: (VarScope, VarIdx)) -> bool {
        any(&self.b.prog, e, |_, node| {
            Look::found(match node {
                Expr::Global(v) => var == (VarScope::Global, *v),
                Expr::Player(_, v) => var == (VarScope::Player, *v),
                _ => false,
            })
        })
    }

    /// Values that read a variable stored into before them are read
    /// first: `a = Zone { x: a.y, y: a.x }` swaps.
    fn ordered_values(&mut self, places: &[Place], vals: &[Leaf]) -> Vec<ExprId> {
        let vars: Vec<(VarScope, VarIdx)> = places.iter().map(|p| self.place_var(p)).collect();
        let mut exprs: Vec<ExprId> = vals.iter().map(|l| self.leaf_read(l)).collect();
        // The counts differ only in a tree with errors (the language
        // server lowers those too); values past the places are not stored.
        for k in 1..exprs.len().min(vars.len()) {
            if (0..k).any(|j| self.reads_var(exprs[k], vars[j])) {
                let t = self.leaf_ty(&vals[k]);
                exprs[k] = self.force_snapshot(exprs[k], t);
            }
        }
        exprs
    }

    /// Stores a struct's leaves into places.
    pub fn store_leaves(&mut self, places: &[Place], vals: &[Leaf], span: Span) {
        let exprs = self.ordered_values(places, vals);
        for ((p, v), l) in places.iter().zip(exprs).zip(vals) {
            let t = self.leaf_ty(l);
            self.assign_place(AssignOp::Set, p, v, t, span, span);
        }
    }

    /// `target = value` for a struct target.
    pub(crate) fn struct_assign(
        &mut self,
        op: AssignOp,
        target: AstExpr,
        value: AstExpr,
        span: Span,
    ) {
        if op != AssignOp::Set {
            self.err(
                "E0479",
                "compound assignment does not apply to structs",
                span,
            )
            .with_help("assign the fields one by one");
            self.val(value, None);
            return;
        }
        // As in Rust, the value first, then the place; the value's leaves
        // are kept from what lowering the place did.
        let expected = self.peek_struct(target);
        // A variant written as a value leaves the slots it does not use
        // alone (`filler`).
        let (vt, leaves, filler) = if self.is_variant_ctor(value) {
            match self.variant_value(value) {
                Some(r) => r,
                None => {
                    self.place_leaves(target);
                    return;
                }
            }
        } else {
            match self.agg(value, expected) {
                Some((t, l)) => (t, l, Vec::new()),
                None => {
                    self.place_leaves(target);
                    return;
                }
            }
        };
        let mut m = self.mark();
        let Some((pt, places)) = self.place_leaves(target) else {
            return;
        };
        if !self.check_assign(pt, vt, self.span_of(value)) {
            return;
        }
        let mut held: Vec<Option<Leaf>> = leaves.into_iter().map(Some).collect();
        self.settle_leaves(&mut m, &mut held);
        let leaves: Vec<Leaf> = held.into_iter().flatten().collect();
        // A whole packed variable: one write instead of one per leaf.
        if let Some(to) = self.packed_whole(&places)
            && leaves.len() == places.len()
        {
            let value = match self.packed_whole_leaves(&leaves) {
                Some(from) => self.leaf_read(&Leaf::P(from)),
                None => {
                    let reads: Vec<ExprId> = leaves.iter().map(|l| self.leaf_read(l)).collect();
                    self.b.value(self.sp.array, &reads)
                }
            };
            let t = Type::ANY.array();
            self.assign_place(AssignOp::Set, &to, value, t, span, span);
            return;
        }
        if filler.len() == places.len() && filler.iter().any(|&f| f) {
            let (places, leaves): (Vec<Place>, Vec<Leaf>) = places
                .iter()
                .zip(&leaves)
                .zip(&filler)
                .filter(|(_, f)| !**f)
                .map(|((p, l), _)| (*p, *l))
                .unzip();
            self.store_leaves(&places, &leaves, span);
            return;
        }
        self.store_leaves(&places, &leaves, span);
    }

    /// When `places` are every leaf of one packed struct variable, in
    /// order (leaf `k` at index `k`), that variable as a place.
    fn packed_whole(&self, places: &[Place]) -> Option<Place> {
        let first = places.first()?;
        let n = match first.base {
            PlaceBase::Global(v) | PlaceBase::Player(_, v) => {
                let global = matches!(first.base, PlaceBase::Global(_));
                let sv = (self.struct_vars.iter())
                    .find(|sv| sv.packed && sv.global == global && sv.leaves[0] == v)?;
                self.leaf_types(sv.ty).len()
            }
            PlaceBase::Local(id) => *self.packed_locals.get(&id)?,
        };
        if n != places.len() {
            return None;
        }
        for (k, p) in places.iter().enumerate() {
            let same = match (&p.base, &first.base) {
                (PlaceBase::Global(a), PlaceBase::Global(b)) => a == b,
                (PlaceBase::Player(pa, a), PlaceBase::Player(pb, b)) => a == b && pa == pb,
                (PlaceBase::Local(a), PlaceBase::Local(b)) => a == b,
                _ => false,
            };
            let at = p.index.map(|i| self.b.get(i));
            if !same || !matches!(at, Some(Expr::Num(n)) if *n == k as f64) {
                return None;
            }
        }
        Some(Place {
            base: first.base,
            index: None,
            ty: Type::ANY.array(),
        })
    }

    /// [`Self::packed_whole`] for the leaves of a value.
    fn packed_whole_leaves(&self, leaves: &[Leaf]) -> Option<Place> {
        let places: Vec<Place> = (leaves.iter())
            .map(|l| match l {
                Leaf::P(p) => Some(*p),
                Leaf::V(..) => None,
            })
            .collect::<Option<_>>()?;
        self.packed_whole(&places)
    }

    /// `let name = value` for a struct value: a local per leaf, none for a
    /// constant leaf the program never writes.
    pub(crate) fn let_struct(&mut self, name: Ident, declared: Option<Type>, init: AstExpr) {
        let Some((t, leaves)) = self.agg(init, declared) else {
            let ty = declared.unwrap_or(Type::ERROR);
            let a = self.new_agg(ty, Vec::new(), true);
            self.bind_at(name, Binding::Agg(a), false);
            return;
        };
        if let Some(d) = declared {
            self.check_assign(d, t, self.span_of(init));
        }
        let ty = declared.unwrap_or(t);
        if ty.depth == 0 && self.struct_of(ty).is_some_and(|sd| sd.packed) {
            self.let_packed(name, ty, leaves);
            return;
        }
        let writes = self.struct_writes(name.sym, name.span);
        let paths = self.leaf_paths(ty);
        let mut out = Vec::with_capacity(leaves.len());
        let mut stores: Vec<(u32, Leaf)> = Vec::new();
        for (l, (path, lt)) in leaves.into_iter().zip(paths) {
            let written = match &writes {
                None => true,
                Some(ws) => ws
                    .iter()
                    .any(|w| path.starts_with(w) || w.starts_with(&path)),
            };
            if let Leaf::V(e, _) = l
                && !written
                && crate::opt::is_constant(&self.b, e)
            {
                out.push(Leaf::V(e, lt));
                continue;
            }
            let n = self.leaf_local_name(name.sym, &path);
            let id = self.new_local(n, lt);
            stores.push((id, l));
            out.push(Leaf::P(Place {
                base: PlaceBase::Local(id),
                index: None,
                ty: lt,
            }));
        }
        for (id, l) in stores {
            let v = self.leaf_read(&l);
            self.write_local(id, v);
        }
        let a = self.new_agg(ty, out, false);
        self.bind_at(name, Binding::Agg(a), false);
    }

    /// `let name = value` for a packed struct (A5): one local holding every
    /// leaf, written whole (`p = Array(...)`), leaf `k` at index `k`.
    fn let_packed(&mut self, name: Ident, ty: Type, leaves: Vec<Leaf>) {
        let reads: Vec<ExprId> = leaves.iter().map(|l| self.leaf_read(l)).collect();
        let arr = self.b.value(self.sp.array, &reads);
        let id = self.new_local(name.sym, Type::ANY.array());
        self.write_local(id, arr);
        self.packed_locals.insert(id, leaves.len());
        let out = (self.leaf_types(ty).into_iter().enumerate())
            .map(|(k, lt)| {
                let i = self.b.num(k as f64);
                Leaf::P(Place {
                    base: PlaceBase::Local(id),
                    index: Some(i),
                    ty: lt,
                })
            })
            .collect();
        let a = self.new_agg(ty, out, false);
        self.bind_at(name, Binding::Agg(a), false);
    }

    /// The initialiser of a struct-typed `global`/`player` variable:
    /// stores its leaves, skipping zeros (variables start at 0). True if
    /// it stored any.
    pub(crate) fn init_struct_var(&mut self, k: u16, init: AstExpr) -> bool {
        let sv = &self.struct_vars[k as usize];
        let (ty, global, span) = (sv.ty, sv.global, sv.span);
        let p = (!global).then(|| self.b.value0(self.sp.event_player));
        let (_, leaves) = self.struct_var_leaves(k, p);
        let places = places_of(leaves);
        let Some((vt, vals)) = self.agg(init, Some(ty)) else {
            return false;
        };
        if !self.check_assign(ty, vt, self.span_of(init)) {
            return false;
        }
        let exprs: Vec<ExprId> = vals.iter().map(|l| self.leaf_read(l)).collect();
        if self.struct_vars[k as usize].packed {
            self.write_packed_whole(k, p, exprs, span);
            return true;
        }
        let mut any = false;
        for ((pl, e), l) in places.iter().zip(exprs).zip(&vals) {
            if matches!(self.b.get(e), Expr::Num(n) if *n == 0.0) {
                continue;
            }
            let t = self.leaf_ty(l);
            self.assign_place(AssignOp::Set, pl, e, t, span, span);
            any = true;
        }
        any
    }

    /// Writes every leaf of packed struct variable `k` (of player `p`) in
    /// one action: `v = Array(e0, ..., en)`. A packed variable is always
    /// written whole first, so that later field writes are in range.
    pub(crate) fn write_packed_whole(
        &mut self,
        k: u16,
        p: Option<ExprId>,
        exprs: Vec<ExprId>,
        span: Span,
    ) {
        let v = self.struct_vars[k as usize].leaves[0];
        let arr = self.b.value(self.sp.array, &exprs);
        let place = Place {
            base: match p {
                None => PlaceBase::Global(v),
                Some(p) => PlaceBase::Player(p, v),
            },
            index: None,
            ty: Type::ANY.array(),
        };
        self.assign_place(AssignOp::Set, &place, arr, Type::ANY.array(), span, span);
    }

    /// The first write of a packed struct variable declared without an
    /// initialiser: every leaf 0 or empty (`v = Array(0, ..., 0)`), so that it is an
    /// array of the right length before any field is read or written.
    pub(crate) fn init_packed_zero(&mut self, k: u16) -> bool {
        let sv = &self.struct_vars[k as usize];
        if !sv.packed {
            return false;
        }
        let (ty, global, span) = (sv.ty, sv.global, sv.span);
        let p = (!global).then(|| self.b.value0(self.sp.event_player));
        // A list is no 0: one appended to would keep it (`list_start.rs`).
        let zeros: Vec<ExprId> = (self.leaf_types(ty).into_iter())
            .map(|t| match t.depth {
                0 => self.b.num(0.0),
                _ => self.b.value0(self.sp.empty_array),
            })
            .collect();
        self.write_packed_whole(k, p, zeros, span);
        true
    }

    pub(crate) fn new_agg(&mut self, ty: Type, leaves: Vec<Leaf>, readonly: bool) -> u32 {
        self.agg_binds.push(AggBind {
            ty,
            leaves,
            readonly,
            lambda: 0,
        });
        self.agg_binds.len() as u32 - 1
    }

    /// `a == b` / `a != b` for structs: every leaf compared.
    pub(crate) fn struct_eq(
        &mut self,
        ne: bool,
        l: AstExpr,
        r: AstExpr,
        span: Span,
    ) -> (ExprId, Type) {
        if let Some(done) = self.enum_eq(ne, l, r, span) {
            return done;
        }
        let Some((at, al)) = self.agg(l, None) else {
            self.val(r, None);
            return (self.b.null(), Type::ERROR);
        };
        // As for numbers, the left side is the value it had before the
        // right side ran: `g == bump()` compares the old `g`.
        let h = self.hazard(&[r]);
        let al: Vec<Leaf> = al
            .into_iter()
            .map(|x| self.copy_leaf_before(x, h))
            .collect();
        let mut m = self.mark();
        let Some((bt, bl)) = self.agg(r, Some(at)) else {
            return (self.b.null(), Type::ERROR);
        };
        let mut held: Vec<Option<Leaf>> = al.into_iter().map(Some).collect();
        self.settle_leaves(&mut m, &mut held);
        let al: Vec<Leaf> = held.into_iter().flatten().collect();
        if at != bt {
            let (sa, sb) = (self.ty_str(at), self.ty_str(bt));
            self.err("E0416", format!("cannot compare `{sa}` with `{sb}`"), span);
            return (self.b.null(), Type::ERROR);
        }
        if self.holds_enum(at) {
            self.refuse_enum_compare(at, "cannot compare values of", span);
            return (self.b.null(), Type::ERROR);
        }
        if at.depth > 0 {
            self.err("E0335", "arrays of structs cannot be compared", span)
                .with_help("compare the elements in a loop");
            return (self.b.null(), Type::ERROR);
        }
        let (cmp, join) = if ne {
            ("Ne", self.sp.or)
        } else {
            ("Eq", self.sp.and)
        };
        let mut acc: Option<ExprId> = None;
        for (a, b) in al.iter().zip(&bl) {
            let (x, y) = (self.leaf_read(a), self.leaf_read(b));
            let c = self.b.compare(x, cmp, y);
            acc = Some(match acc {
                None => c,
                Some(p) => self.b.value(join, &[p, c]),
            });
        }
        (acc.unwrap_or_else(|| self.b.bool(!ne)), Type::BOOL)
    }

    // ------------------------------------------------------ struct arrays

    /// Methods of an array of structs: `push`, `remove_at`, `len`, and
    /// those of [`super::struct_arrays::METHODS`].
    pub(crate) fn struct_array_method(
        &mut self,
        recv: AstExpr,
        at: Type,
        m: &str,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<Val> {
        match m {
            "push" | "remove_at" if stmt => {
                if args.len() != 1 {
                    self.err(
                        "E0463",
                        format!("`.{m}()` takes exactly one argument"),
                        span,
                    );
                    return None;
                }
                if self.captured_write(recv, args, span) {
                    return None;
                }
                let (_, places) = self.place_leaves(recv)?;
                if places.iter().any(|p| p.index.is_some()) {
                    self.err(
                        "E0478",
                        "nested index assignment is not supported by the Workshop",
                        span,
                    );
                    return None;
                }
                let vars: Vec<(VarScope, VarIdx)> =
                    places.iter().map(|p| self.place_var(p)).collect();
                let opid = self.sp.operation;
                if m == "push" {
                    let (vt, leaves) = self.agg(args[0].value, Some(at.elem()))?;
                    if !self.check_assign(at.elem(), vt, self.span_of(args[0].value)) {
                        return None;
                    }
                    let vals = self.ordered_values(&places, &leaves);
                    let vi = self.cat.enum_(opid).variant("AppendToArray")?;
                    let lit = self.b.literal(opid, vi);
                    for (p, v) in places.iter().zip(vals) {
                        let v = self.one_element("AppendToArray", p.ty, v);
                        self.modify_place(p, lit, v);
                    }
                } else {
                    let (i, it) = self.expr(args[0].value, Some(Type::NUMBER));
                    self.check_assign(Type::NUMBER, it, self.span_of(args[0].value));
                    // Removing from the first array changes what an index
                    // computed from it (`len() - 1`) means for the next.
                    let i = if vars.iter().any(|&v| self.reads_var(i, v)) {
                        self.force_snapshot(i, Type::NUMBER)
                    } else {
                        self.snapshot(i, Type::NUMBER)
                    };
                    let vi = self.cat.enum_(opid).variant("RemoveFromArrayByIndex")?;
                    let lit = self.b.literal(opid, vi);
                    for p in &places {
                        self.modify_place(p, lit, i);
                    }
                }
                Some(Val::S(self.b.null(), Type::VOID))
            }
            "len" | "count" => {
                if !args.is_empty() {
                    self.err("E0448", format!("`.{m}()` takes no arguments"), span);
                }
                let (_, leaves) = self.agg(recv, None)?;
                let n = match leaves.first() {
                    Some(l) => {
                        let a = self.leaf_read(l);
                        self.b.value(self.sp.count_of, &[a])
                    }
                    None => self.b.num(0.0),
                };
                Some(Val::S(n, Type::NUMBER))
            }
            m if super::struct_arrays::METHODS.contains(&m) => {
                self.struct_array_closure_method(recv, m, args, span)
            }
            _ => {
                let s = self.ty_str(at);
                self.err("E0335", format!("`.{m}()` is not supported on `{s}`"), span)
                    .with_note("an array of structs is one array per field")
                    .with_help("arrays of structs support `push`, `remove_at`, `len`, `filter`, `sort_by`, `shuffled`, `slice`, `first`, `last`, `random`, `find`, `min_by`, `max_by`, `sum_by`, `any`, `all`, `contains`, `index_of`, `map`, indexing and `for` loops");
                None
            }
        }
    }

    /// `for z in zones { }` over an array of structs.
    pub(crate) fn struct_for(
        &mut self,
        var: Ident,
        iter: AstExpr,
        body: &overrust_syntax::ast::Block,
    ) -> bool {
        let Some((at, leaves)) = self.agg(iter, None) else {
            return false;
        };
        if at.depth != 1 {
            let s = self.ty_str(at);
            self.err(
                "E0482",
                format!("cannot iterate over a value of type `{s}`"),
                self.span_of(iter),
            );
            return false;
        }
        // Rust loops over the array as it was: a body that may change it
        // gets a copy, as does one over a global or player array whose body
        // waits (other rules may change it then).
        let written = self.root_sym(iter).is_some_and(|sym| {
            self.block_may_write(body, sym)
                || (!matches!(self.lookup(sym), Some(Binding::Local(_) | Binding::Agg(_)))
                    && self.block_may_wait(body))
        });
        let mut temps = Vec::new();
        let mut arrs = Vec::with_capacity(leaves.len());
        for l in &leaves {
            let t = self.leaf_ty(l);
            let e = self.leaf_read(l);
            if crate::opt::is_stable_read(&self.b, e) && !written {
                arrs.push((e, t));
            } else {
                let n = self.int.intern("__iter");
                let id = self.new_local(n, t);
                self.note_local_name(var, Binding::Local(id));
                self.write_local(id, e);
                temps.push(id);
                arrs.push((self.read_local(id), t));
            }
        }
        let idx_name = self.int.intern("__i");
        let i = self.new_local(idx_name, Type::NUMBER);
        self.note_local_name(var, Binding::Local(i));
        self.bind(idx_name, Binding::Local(i));
        let start = self.b.num(0.0);
        let stop = match arrs.first() {
            Some(&(a, _)) => self.b.value(self.sp.count_of, &[a]),
            None => self.b.num(0.0),
        };
        let step = self.b.num(1.0);
        let ir = self.read_local(i);
        let elems = arrs
            .iter()
            .map(|&(a, t)| Leaf::V(self.b.value(self.sp.value_in_array, &[a, ir]), t.elem()))
            .collect();
        self.push_scope();
        let ab = self.new_agg(at.elem(), elems, true);
        self.bind_at(var, Binding::Agg(ab), false);
        self.read_decls.insert(var.span);
        let body = self.loop_body(body);
        self.touch_loop_local(i);
        for t in temps {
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
        true
    }
}

fn places_of(leaves: Vec<Leaf>) -> Vec<Place> {
    leaves
        .into_iter()
        .filter_map(|l| match l {
            Leaf::P(p) => Some(p),
            Leaf::V(..) => None,
        })
        .collect()
}
