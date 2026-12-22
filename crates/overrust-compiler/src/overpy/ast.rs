//! The OverPy syntax tree, as the parser reads it: no names are resolved.

use overrust_syntax::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub k: E,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum E {
    Num(f64),
    /// A string literal (adjacent literals already joined): prefix
    /// letters, decoded text, and for f-strings the parsed `{...}` parts.
    Str {
        prefix: Box<str>,
        text: Box<str>,
        /// f-strings: the text with each `{expr}` replaced by `{}`, and
        /// the expressions.
        fargs: Vec<Expr>,
    },
    Name(Box<str>),
    Member(Box<Expr>, Box<str>),
    Call(Box<Expr>, Vec<Arg>),
    Index(Box<Expr>, Box<Expr>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `a if c else b`
    IfElse {
        cond: Box<Expr>,
        then: Box<Expr>,
        els: Box<Expr>,
    },
    List(Vec<Expr>),
    /// `{key: value, ..., default: value}` (a `None` key is `default`).
    Dict(Vec<(Option<Expr>, Expr)>),
    /// `[elem for var in iter if cond]`, or `for var, index in`.
    Comp {
        elem: Box<Expr>,
        var: Box<str>,
        index: Option<Box<str>>,
        iter: Box<Expr>,
        cond: Option<Box<Expr>>,
    },
    Lambda(Vec<Box<str>>, Box<Expr>),
    /// `int[0:10]`, `enum["a", "b"]`: a workshop setting type.
    SettingType(Box<str>, Vec<Expr>),
    /// Unparseable text: an error was reported.
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    pub name: Option<Box<str>>,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub k: S,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum S {
    Expr(Expr),
    /// `target op= value` (`op` is "" for plain `=`).
    Assign {
        target: Expr,
        op: &'static str,
        value: Expr,
    },
    If {
        cond: Expr,
        then: Vec<Stmt>,
        elifs: Vec<(Expr, Vec<Stmt>)>,
        els: Option<Vec<Stmt>>,
    },
    While(Expr, Vec<Stmt>),
    /// `do:` body `while cond`
    DoWhile(Vec<Stmt>, Expr),
    For {
        var: Expr,
        iter: Expr,
        body: Vec<Stmt>,
    },
    Switch {
        value: Expr,
        /// `None` is `default`.
        cases: Vec<(Option<Expr>, Vec<Stmt>, Span)>,
    },
    Break,
    Continue,
    Return,
    Pass,
    Goto(Expr),
    Label(Box<str>),
    Del(Expr),
    /// `@Name "x"` and other annotations met among statements.
    Annotation(Box<str>, Option<Expr>),
    /// A comment line kept for the next action (`# text` directly above).
    Comment(Box<str>),
    /// `#!disableOptimizations` (false) or `#!enableOptimizations`: how the
    /// statements after it are written, to the end of its block.
    Optimizations(bool),
}

impl Stmt {
    /// A directive among the statements: not one of them.
    pub fn is_directive(&self) -> bool {
        matches!(self.k, S::Optimizations(_))
    }
}

/// The only statement of `body`, directives aside.
pub fn sole(body: &[Stmt]) -> Option<&Stmt> {
    let mut it = body.iter().filter(|s| !s.is_directive());
    it.next().filter(|_| it.next().is_none())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub name: Box<str>,
    /// The rest of the line: an expression (`@Condition x > 1`) or bare
    /// words (`@Event eachPlayer`, `@Hero ana`) as names.
    pub value: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MacroBody {
    Expr(Expr),
    Block(Vec<Stmt>),
}

impl MacroBody {
    /// The expression the macro stands for, if it is one: directives beside
    /// it matter only where it is used as a statement.
    pub fn value(&self) -> Option<&Expr> {
        match self {
            MacroBody::Expr(e) => Some(e),
            MacroBody::Block(b) => match &sole(b)?.k {
                S::Expr(e) => Some(e),
                _ => None,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// `#!rulePrefix "p"`: the rules after it are named `[p] name` (an
    /// empty prefix ends it).
    RulePrefix(Option<Box<str>>),
    /// `#!disableOptimizations` (false) or `#!enableOptimizations`, for
    /// the rules after it.
    Optimizations(bool),
    Rule {
        name: Expr,
        annotations: Vec<Annotation>,
        body: Vec<Stmt>,
        span: Span,
    },
    Def {
        name: Box<str>,
        annotations: Vec<Annotation>,
        body: Vec<Stmt>,
        span: Span,
    },
    Var {
        player: bool,
        name: Box<str>,
        index: Option<u32>,
        /// `globalvar x = value`: set by an initialising rule.
        init: Option<Expr>,
        span: Span,
    },
    Subroutine {
        name: Box<str>,
        index: Option<u32>,
        span: Span,
    },
    Enum {
        name: Box<str>,
        members: Vec<(Box<str>, Option<Expr>)>,
        span: Span,
    },
    Macro {
        /// `Player` in `macro Player.name(...)`.
        receiver: Option<Box<str>>,
        name: Box<str>,
        params: Option<Vec<Box<str>>>,
        /// The default of each parameter (`level=1`), in order.
        defaults: Vec<Option<Expr>>,
        body: MacroBody,
        span: Span,
    },
    /// `settings {...}` or `settings "file.json"`.
    Settings(SettingsBody, Span),
}

/// What a `settings` item holds.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsBody {
    /// `settings { ... }`, parsed as an expression.
    Inline(Expr),
    /// `settings "file.json"`: the path as written, read by `read`.
    File(Box<str>),
}
