//! The OverRust abstract syntax tree.
//!
//! Expressions live in a flat arena ([`Ast::exprs`]) and are referred to by
//! [`ExprId`]. Statements and items own their children directly; they are far
//! less numerous than expressions.

use crate::intern::{FxHashMap, Sym};
use crate::source::Span;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ExprId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ident {
    pub sym: Sym,
    pub span: Span,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        use BinOp::*;
        match self {
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Mod => "%",
            Pow => "**",
            Eq => "==",
            Ne => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            And => "&&",
            Or => "||",
        }
    }
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub name: Option<Ident>,
    pub value: ExprId,
}

/// An arm of a `match` expression: `a | b => value`.
#[derive(Clone, Debug)]
pub struct MatchExprArm {
    pub patterns: Vec<ExprId>,
    /// The `_` arm.
    pub wildcard: bool,
    pub value: ExprId,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Num(f64),
    Str(Sym),
    Bool(bool),
    Null,
    Name(Ident),
    /// `a::b::c` (at least two segments).
    Path(Vec<Ident>),
    Call {
        callee: ExprId,
        args: Vec<Arg>,
    },
    MethodCall {
        recv: ExprId,
        method: Ident,
        args: Vec<Arg>,
    },
    Field {
        base: ExprId,
        field: Ident,
    },
    Index {
        base: ExprId,
        index: ExprId,
    },
    Unary {
        op: UnOp,
        expr: ExprId,
    },
    Binary {
        op: BinOp,
        lhs: ExprId,
        rhs: ExprId,
    },
    Array(Vec<ExprId>),
    /// `if c { a } else { b }` in expression position.
    If {
        cond: ExprId,
        then: ExprId,
        els: ExprId,
        /// `if let Some(bind) = cond`: `cond` is an `Option`, and `then`
        /// is the value with what it holds bound to `bind`.
        bind: Option<Ident>,
        /// `if let State::Chasing { target } = cond`: an enum pattern,
        /// when `bind` is `None`.
        pat: Option<ExprId>,
    },
    /// `match x { a | b => v, _ => w }` used as a value.
    Match {
        scrutinee: ExprId,
        arms: Vec<MatchExprArm>,
    },
    Lambda {
        params: Vec<Ident>,
        body: ExprId,
    },
    /// `name!(args)`
    Macro {
        name: Ident,
        args: Vec<Arg>,
    },
    /// `lo..hi` / `lo..=hi`; only valid as a `for` iterator.
    Range {
        lo: ExprId,
        hi: ExprId,
        inclusive: bool,
    },
    /// `(e)`, kept so diagnostics and formatting can see parentheses.
    Paren(ExprId),
    /// `e?`: what option `e` holds. When it holds nothing, a rule stops
    /// there and a function that returns an option returns `None`.
    Try(ExprId),
    /// `e as T`: the value of `e`, type-checked as `T` (no runtime effect).
    Cast {
        expr: ExprId,
        ty: Type,
    },
    /// `Name { field: value, other, ..base }`: a struct value.
    Struct {
        name: Ident,
        /// `State::Chasing { .. }`: `name` is the variant and this the
        /// enum it belongs to.
        owner: Option<Ident>,
        fields: Vec<FieldInit>,
        /// `..base`: the fields not written are taken from `base`.
        base: Option<ExprId>,
        /// `{ a, .. }`: a pattern that leaves the other fields out.
        rest: bool,
    },
    Error,
}

/// One field of a struct literal. `name` alone (`Zone { radius }`) is
/// shorthand for `radius: radius`; its value is then a `Name` expression
/// with the field's own span.
#[derive(Clone, Debug)]
pub struct FieldInit {
    pub name: Ident,
    pub value: ExprId,
    pub shorthand: bool,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TypeKind {
    Named(Ident),
    Array(Box<Type>),
    /// `Option<T>`: a `T` or nothing (Null in the game).
    Option(Box<Type>),
    /// `Pool<Number>`: a generic struct with its type arguments.
    Generic {
        name: Ident,
        args: Vec<Type>,
    },
    /// `fn(A, B) -> R`: a closure parameter's type (inline functions
    /// only). `ret` is `None` when the closure gives no value.
    Fn {
        params: Vec<Type>,
        ret: Option<Box<Type>>,
    },
}

#[derive(Clone, Debug)]
pub struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Else {
    Block(Block),
    If(Box<Stmt>),
}

#[derive(Clone, Debug)]
pub struct MatchArm {
    /// `None` is the `_` wildcard.
    pub patterns: Vec<ExprId>,
    pub wildcard: bool,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Let {
        name: Ident,
        /// Written `let mut`; locals are all mutable, so only the printer
        /// reads this.
        mutable: bool,
        ty: Option<Type>,
        init: Option<ExprId>,
    },
    Assign {
        op: AssignOp,
        target: ExprId,
        value: ExprId,
    },
    Expr(ExprId),
    If {
        cond: ExprId,
        then: Block,
        els: Option<Else>,
        /// `if let Some(bind) = cond`: `cond` is an `Option`, and `then`
        /// runs with its value bound to `bind` when it holds one.
        bind: Option<Ident>,
        /// An enum pattern (`if let State::Chasing { target } = cond`)
        /// instead of `Some(bind)`.
        pat: Option<ExprId>,
    },
    /// `let Some(name) = init else { els };`: `els` must not finish.
    LetElse {
        name: Ident,
        init: ExprId,
        els: Block,
    },
    While {
        cond: ExprId,
        body: Block,
    },
    /// `for i in lo..hi step s { }` or `for x in array { }`
    For {
        var: Ident,
        /// Where the loop counter lives.
        bind: ForBind,
        iter: ExprId,
        step: Option<ExprId>,
        body: Block,
    },
    Loop {
        body: Block,
    },
    Match {
        scrutinee: ExprId,
        arms: Vec<MatchArm>,
    },
    Break,
    Continue,
    Return(Option<ExprId>),
    Block(Block),
}

/// The variable a `for` loop counts in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ForBind {
    /// `for i in ...`: a new local.
    Local,
    /// `for global i in ...`: the declared global variable `i`.
    Global,
    /// `for p.i in ...`: player variable `i` of the player `p`.
    Player(ExprId),
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
    /// `/// text` before the statement: the Workshop comment of the first
    /// action it compiles to.
    pub doc: Option<String>,
    /// `#[disabled]`: every action it compiles to is written disabled.
    pub disabled: bool,
}

#[derive(Clone, Debug)]
pub struct Attr {
    pub name: Ident,
    pub args: Vec<Arg>,
    pub span: Span,
    /// The parameters of `#[each(name: a | b, ...)]`; empty for every
    /// other attribute.
    pub each: Vec<EachParam>,
}

/// One parameter of `#[each]`: `team: Team1 | Team2`.
#[derive(Clone, Debug)]
pub struct EachParam {
    pub name: Ident,
    /// The alternatives, in order; empty when none was written (E0341).
    pub alts: Vec<ExprId>,
}

#[derive(Clone, Debug)]
pub struct VarDecl {
    pub name: Ident,
    pub ty: Option<Type>,
    pub init: Option<ExprId>,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: Ident,
    pub ty: Option<Type>,
    pub default: Option<ExprId>,
    /// How a method's `self` is taken: `self`, `&self` or `&mut self`.
    /// `None` for every other parameter.
    pub receiver: Option<Receiver>,
}

/// The receiver of a method.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Receiver {
    /// `self`: a copy.
    Value,
    /// `&self`: read only (the same as `self` here).
    Ref,
    /// `&mut self`: writes go to the value the method was called on.
    RefMut,
}

/// A field of a struct declaration.
#[derive(Clone, Debug)]
pub struct StructField {
    pub name: Ident,
    pub ty: Type,
    pub doc: Option<String>,
}

/// A type parameter, `T` or `T: Scored + Other`.
#[derive(Clone, Debug)]
pub struct GenericParam {
    pub name: Ident,
    /// The traits the type must implement.
    pub bounds: Vec<Ident>,
}

/// Explicit type arguments written in an expression (`f::<Number>`,
/// `Pool::<Number>::new`).
#[derive(Clone, Debug)]
pub struct Turbofish {
    /// The path segment they follow (0 for a plain name).
    pub seg: usize,
    pub args: Vec<Type>,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub ret: Option<Type>,
    pub body: Block,
    /// A method a `trait` requires: written with `;` instead of a body.
    pub required: bool,
}

#[derive(Clone, Debug)]
pub struct EventSpec {
    pub name: Ident,
    pub args: Vec<Arg>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct RuleDecl {
    /// Display name; `None` uses a generated name.
    pub name: Option<(String, Span)>,
    pub event: Option<EventSpec>,
    pub cond: Option<ExprId>,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub struct EnumVariant {
    pub name: Ident,
    pub value: Option<ExprId>,
    pub fields: VariantFields,
}

/// What a variant of an enum carries.
#[derive(Clone, Debug)]
pub enum VariantFields {
    /// `Idle`
    Unit,
    /// `Cooldown(Number)`
    Tuple(Vec<Type>),
    /// `Chasing { target: Player }`
    Named(Vec<StructField>),
}

impl EnumVariant {
    /// Whether the variant carries any field.
    pub fn has_fields(&self) -> bool {
        match &self.fields {
            VariantFields::Unit => false,
            VariantFields::Tuple(t) => !t.is_empty(),
            VariantFields::Named(f) => !f.is_empty(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum ItemKind {
    Global(VarDecl),
    Player(VarDecl),
    Const {
        name: Ident,
        ty: Option<Type>,
        value: ExprId,
    },
    Enum {
        name: Ident,
        variants: Vec<EnumVariant>,
    },
    Fn(FnDecl),
    Rule(RuleDecl),
    /// Raw Workshop `settings { ... }` text, passed through verbatim.
    Settings {
        raw: Span,
    },
    Mod {
        name: Ident,
    },
    /// `struct Name { field: Type, ... }`
    Struct {
        name: Ident,
        generics: Vec<GenericParam>,
        fields: Vec<StructField>,
    },
    /// `impl Name { fn ... }`: methods and associated functions of a
    /// struct or a built-in type, or `impl<T> Trait for Name<T> { .. }`.
    /// Every item inside is a `Fn`.
    Impl {
        ty: Ident,
        generics: Vec<GenericParam>,
        /// The arguments written after the type's name: `impl<T> Pool<T>`.
        targs: Vec<Type>,
        /// `impl Trait for Type`.
        trait_: Option<Ident>,
        items: Vec<Item>,
    },
    /// `trait Name { fn required(self) -> Number; fn provided(self) { .. } }`
    Trait {
        name: Ident,
        items: Vec<Item>,
    },
    /// `use kit::countdown;`, `use kit::{a, b as c};`, `use kit::*;` or
    /// `use kit;`: names of another package.
    Use(UseDecl),
}

/// A `use` item. `path` is what precedes the last `::` (or the whole path
/// for a single name); `names` the names it brings in.
#[derive(Clone, Debug)]
pub struct UseDecl {
    pub path: Vec<Ident>,
    pub kind: UseKind,
}

#[derive(Clone, Debug)]
pub enum UseKind {
    /// `use a::b;` or `use a::b as c;`: the last segment of `path`.
    Single { alias: Option<Ident> },
    /// `use a::{b, c as d};`
    Group(Vec<(Ident, Option<Ident>)>),
    /// `use a::*;`
    Glob,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: ItemKind,
    pub attrs: Vec<Attr>,
    pub doc: Option<String>,
    pub is_pub: bool,
    pub span: Span,
}

impl Item {
    pub fn attr(&self, sym: Sym) -> Option<&Attr> {
        self.attrs.iter().find(|a| a.name.sym == sym)
    }
}

/// A parsed file.
#[derive(Clone, Default, Debug)]
pub struct Ast {
    pub exprs: Vec<Expr>,
    pub items: Vec<Item>,
    /// Which package each part of the program belongs to, and the names
    /// each package brings in from others. Empty for a program of one
    /// package.
    pub packages: Packages,
    /// Spans of identifiers that hold a `{name}` placeholder, in the
    /// order the lexer met them. `#[each]` expands the ones in its items;
    /// the rest are errors (E0343).
    pub placeholders: Vec<Span>,
    /// The items `#[each]` made, by index in `items`: which alternatives
    /// each copy was made with.
    pub expanded: FxHashMap<usize, Expansion>,
    /// Type arguments written in expressions, by the name or path they
    /// follow.
    pub turbofish: FxHashMap<ExprId, Turbofish>,
}

/// How one item made by `#[each]` differs from the one it was written as.
#[derive(Clone, Debug)]
pub struct Expansion {
    /// `team = Team1, slot = 0`, for diagnostics.
    pub label: String,
    /// ` [Team1, 0]`: appended to the name of a rule written without one,
    /// and to a name that holds no `{param}`.
    pub suffix: String,
}

/// The packages of a program (v0.7). Package 0 is the program's own; a
/// program without dependencies has only that one, and every lookup
/// behaves as before.
#[derive(Default, Debug, Clone)]
pub struct Packages {
    /// Each package's name as the program writes it (`kit`, `std::math`);
    /// the root's is empty.
    pub names: Vec<String>,
    /// `[lo, hi)` global source ranges and the package they belong to,
    /// sorted by `lo`.
    pub files: Vec<(u32, u32, u16)>,
    /// Identifiers reached through a path (`kit::countdown`), by the start
    /// of their span: they name an item of that package.
    pub qualified: FxHashMap<u32, u16>,
    /// Per package: names brought in by `use`, to the package and name
    /// they stand for.
    pub imports: Vec<FxHashMap<Sym, (u16, Sym)>>,
    /// Per package: packages whose public items `use p::*` brings in.
    pub globs: Vec<Vec<u16>>,
    /// Per package and name: two packages that `use p::*` lines bring that
    /// name in from, when nothing says which is meant.
    pub clashes: FxHashMap<(u16, Sym), (u16, u16)>,
    /// Items not marked `pub`, by their package: no glob brings them in.
    pub private: FxHashMap<(u16, Sym), ()>,
    /// The Workshop name of a dependency's variable or subroutine.
    pub workshop_names: FxHashMap<(u16, Sym), Sym>,
    /// Per package: the names of the packages it depends on, by the name
    /// it gives them (what a path in it can reach).
    pub deps: Vec<Vec<String>>,
    /// The first package read only for tests: it and those after it are
    /// not in what `compile` gives, so they shape no part of the mode.
    pub tests_only_from: Option<u16>,
}

impl Packages {
    /// The package the source at `span` belongs to.
    pub fn of(&self, span: Span) -> u16 {
        if self.files.is_empty() {
            return 0;
        }
        let i = self.files.partition_point(|f| f.0 <= span.lo);
        match i.checked_sub(1).map(|i| self.files[i]) {
            Some((lo, hi, p)) if span.lo >= lo && span.lo < hi.max(lo + 1) => p,
            _ => 0,
        }
    }

    /// Whether the program has packages besides its own.
    pub fn any(&self) -> bool {
        self.names.len() > 1
    }

    /// The package and name `sym`, written at `span`, refers to among the
    /// items `has` knows, following paths and `use`.
    pub fn resolve(
        &self,
        sym: Sym,
        span: Span,
        has: impl Fn(u16, Sym) -> bool,
    ) -> Option<(u16, Sym)> {
        if let Some(&p) = self.qualified.get(&span.lo) {
            return has(p, sym).then_some((p, sym));
        }
        let p = self.of(span);
        if has(p, sym) {
            return Some((p, sym));
        }
        let pi = usize::from(p);
        if let Some(&(q, s)) = self.imports.get(pi).and_then(|m| m.get(&sym)) {
            return has(q, s).then_some((q, s));
        }
        self.globs
            .get(pi)?
            .iter()
            .find(|&&q| !self.private.contains_key(&(q, sym)) && has(q, sym))
            .map(|&q| (q, sym))
    }

    /// The two packages `sym`, written at `span`, may be from, when only
    /// `use p::*` lines bring it in and more than one does.
    pub fn clash(&self, sym: Sym, span: Span) -> Option<(&str, &str)> {
        if self.clashes.is_empty() || self.qualified.contains_key(&span.lo) {
            return None;
        }
        let (a, b) = self.clashes.get(&(self.of(span), sym))?;
        let name = |p: u16| self.names[usize::from(p)].as_str();
        Some((name(*a), name(*b)))
    }

    /// The package a glob in the package of `span` reads that has `sym`
    /// but keeps it to itself.
    pub fn private_in_globs(&self, sym: Sym, span: Span) -> Option<&str> {
        self.globs
            .get(usize::from(self.of(span)))?
            .iter()
            .find(|&&q| self.private.contains_key(&(q, sym)))
            .map(|&q| self.names[usize::from(q)].as_str())
    }
}

impl Ast {
    #[inline]
    pub fn expr(&self, id: ExprId) -> &Expr {
        &self.exprs[id.0 as usize]
    }

    pub fn alloc(&mut self, kind: ExprKind, span: Span) -> ExprId {
        let id = ExprId(self.exprs.len() as u32);
        self.exprs.push(Expr { kind, span });
        id
    }
}
