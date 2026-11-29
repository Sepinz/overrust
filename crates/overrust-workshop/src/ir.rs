//! The Workshop IR: a direct, typed model of a Workshop program.
//!
//! Expressions are hash-consable arena nodes; statements are kept structured
//! (If/While/For own their bodies) so optimisations can reason about control
//! flow. The emitter flattens structure into `If`/`End` actions.

use overrust_catalog::{ActionId, EnumId, EventId, ValueId};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ExprId(pub u32);

/// Index of a global or player variable (0..=127 once allocated; the compiler
/// uses indices >= 128 for not-yet-allocated locals).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct VarIdx(pub u16);

/// Index of a subroutine (0..=127).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct SubIdx(pub u8);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum VarScope {
    Global,
    Player,
}

/// An expression node. Children are stored inline in `args` of the arena.
#[derive(Clone, PartialEq, Debug)]
pub enum Expr {
    /// A number literal.
    Num(f64),
    /// Call of a catalog value with arguments.
    Value(ValueId, Box<[ExprId]>),
    /// A bare enum literal argument (`Ignore Condition`, `Ana` inside `Hero(...)`).
    Literal(EnumId, u16),
    /// Raw text argument of `Custom String` (already validated / escaped).
    Text(Box<str>),
    /// `Global.name`
    Global(VarIdx),
    /// `player.name`
    Player(ExprId, VarIdx),
    /// A bare variable name argument (first argument of Set Global Variable etc.).
    VarRef(VarScope, VarIdx),
    /// A bare subroutine name argument.
    SubRef(SubIdx),
}

impl Eq for Expr {}

impl std::hash::Hash for Expr {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        std::mem::discriminant(self).hash(h);
        match self {
            Expr::Num(n) => n.to_bits().hash(h),
            Expr::Value(v, a) => {
                v.hash(h);
                a.hash(h)
            }
            Expr::Literal(e, v) => {
                e.hash(h);
                v.hash(h)
            }
            Expr::Text(t) => t.hash(h),
            Expr::Global(v) => v.hash(h),
            Expr::Player(p, v) => {
                p.hash(h);
                v.hash(h)
            }
            Expr::VarRef(s, v) => {
                s.hash(h);
                v.hash(h)
            }
            Expr::SubRef(s) => s.hash(h),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Action {
        id: ActionId,
        args: Box<[ExprId]>,
        disabled: bool,
        comment: Option<Box<str>>,
    },
    If {
        cond: ExprId,
        then: Vec<Stmt>,
        elifs: Vec<(ExprId, Vec<Stmt>)>,
        els: Option<Vec<Stmt>>,
    },
    While {
        cond: ExprId,
        body: Vec<Stmt>,
    },
    /// `For Global Variable` / `For Player Variable` (player = `Some`).
    For {
        player: Option<ExprId>,
        var: VarIdx,
        start: ExprId,
        stop: ExprId,
        step: ExprId,
        body: Vec<Stmt>,
    },
}

/// Rule event header.
#[derive(Clone, Debug, PartialEq)]
pub enum EventHeader {
    Global(EventId),
    /// Player event with team and player filter, both stored as Workshop text
    /// (`All`, `Team 1`, `Slot 3`, `Ana`, ...).
    Player {
        event: EventId,
        team: Box<str>,
        player: Box<str>,
    },
    Subroutine(SubIdx),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub name: String,
    pub event: EventHeader,
    pub conditions: Vec<ExprId>,
    pub actions: Vec<Stmt>,
    pub disabled: bool,
    /// The source item this rule was compiled from (a rule or a
    /// subroutine), for reports; `None` for generated rules.
    pub origin: Option<overrust_syntax::Span>,
}

/// A complete Workshop program.
#[derive(Clone, Default, Debug)]
pub struct Program {
    pub exprs: Vec<Expr>,
    pub settings: Option<String>,
    /// Omit the `End` of blocks that close at the very end of a rule
    /// (the game closes them implicitly: verified in game, check A7).
    pub omit_trailing_end: bool,
    /// Names indexed by `VarIdx` (`None` = unused slot).
    pub global_names: Vec<Option<String>>,
    pub player_names: Vec<Option<String>>,
    pub subroutine_names: Vec<Option<String>>,
    pub rules: Vec<Rule>,
    /// Expressions a type checker proved to be a Bool where they are an
    /// operand of `Not`, `And` or `Or` (OverRust source). Workshop and
    /// OverPy input carry any type there, so their programs leave it empty
    /// and the optimiser keeps `!!x`, `True && x` and `!x` as conditions.
    pub bools: Vec<ExprId>,
}

impl Program {
    #[inline]
    pub fn expr(&self, id: ExprId) -> &Expr {
        &self.exprs[id.0 as usize]
    }

    pub fn add(&mut self, e: Expr) -> ExprId {
        let id = ExprId(self.exprs.len() as u32);
        self.exprs.push(e);
        id
    }
}
