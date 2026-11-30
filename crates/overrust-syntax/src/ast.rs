//! The OverRust abstract syntax tree.
//!
//! Expressions live in a flat arena ([`Ast::exprs`]) and are referred to by
//! [`ExprId`]. Statements and items own their children directly; they are far
//! less numerous than expressions.

use crate::intern::Sym;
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
    /// `e as T`: the value of `e`, type-checked as `T` (no runtime effect).
    Cast {
        expr: ExprId,
        ty: Type,
    },
    /// `Name { field: value, other, ..base }`: a struct value.
    Struct {
        name: Ident,
        fields: Vec<FieldInit>,
        /// `..base`: the fields not written are taken from `base`.
        base: Option<ExprId>,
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

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    pub ret: Option<Type>,
    pub body: Block,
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
        fields: Vec<StructField>,
    },
    /// `impl Name { fn ... }`: methods and associated functions of a
    /// struct. Every item inside is a `Fn`.
    Impl {
        ty: Ident,
        items: Vec<Item>,
    },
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
#[derive(Default, Debug)]
pub struct Ast {
    pub exprs: Vec<Expr>,
    pub items: Vec<Item>,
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
