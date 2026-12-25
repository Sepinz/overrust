//! The Workshop IR: a direct, typed model of a Workshop program.
//!
//! Expressions are hash-consable arena nodes; statements are kept structured
//! (If/While/For own their bodies) so optimisations can reason about control
//! flow. The emitter flattens structure into `If`/`End` actions.

use overrust_catalog::{ActionId, EnumId, EventId, ValueId};
use overrust_syntax::Span;

/// Where a statement came from: an index into [`Program::origins`], for
/// source maps, reports, profiles and debuggers.
///
/// It never takes part in equality or hashing: two statements that do the
/// same thing are the same statement to every pass (outlining, merging,
/// deduplication), wherever they were written.
#[derive(Clone, Copy, Debug)]
pub struct Src(u32);

impl Src {
    /// No known origin (generated code, OverPy input).
    pub const NONE: Src = Src(u32::MAX);

    pub fn is_none(self) -> bool {
        self.0 == u32::MAX
    }

    /// Index into [`Program::origins`], or `None` for [`Src::NONE`].
    pub fn index(self) -> Option<usize> {
        (!self.is_none()).then_some(self.0 as usize)
    }

    /// `self`, or `other` when `self` has no position.
    pub fn or(self, other: Src) -> Src {
        if self.is_none() { other } else { self }
    }
}

/// One place code came from.
///
/// `parent` makes origins a tree of frames: the statements of an inlined
/// function have the call as their parent (and the call its own caller's
/// statement, and so on), so a report can show the whole chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The source statement (a global offset into the source map).
    pub span: Span,
    /// The frame this statement was inlined into, or [`Src::NONE`].
    pub parent: Src,
}

impl Default for Src {
    fn default() -> Self {
        Src::NONE
    }
}

impl PartialEq for Src {
    fn eq(&self, _: &Src) -> bool {
        true
    }
}

impl Eq for Src {}

impl std::hash::Hash for Src {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ExprId(pub u32);

/// Index of a global or player variable (0..=127 once allocated; the compiler
/// uses indices >= 128 for not-yet-allocated locals).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct VarIdx(pub u16);

/// Index of a subroutine (0..=127).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct SubIdx(pub u8);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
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
            Expr::Num(n) => {
                // A whole number's low 32 bits are zero, and the Fx hash's
                // low bits (the table's bucket) depend on its input's low
                // bits only: every such number fell in one bucket, so
                // building a rule of many distinct numbers was quadratic.
                // Folding the high half in spreads them.
                let b = n.to_bits();
                (b ^ (b >> 32)).hash(h)
            }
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
        src: Src,
    },
    If {
        cond: ExprId,
        then: Vec<Stmt>,
        elifs: Vec<(ExprId, Vec<Stmt>)>,
        els: Option<Vec<Stmt>>,
        src: Src,
    },
    While {
        cond: ExprId,
        body: Vec<Stmt>,
        src: Src,
    },
    /// `For Global Variable` / `For Player Variable` (player = `Some`).
    For {
        player: Option<ExprId>,
        var: VarIdx,
        start: ExprId,
        stop: ExprId,
        step: ExprId,
        body: Vec<Stmt>,
        src: Src,
    },
}

impl Stmt {
    /// Where this statement came from (`Src::NONE` if unknown).
    pub fn src(&self) -> Src {
        match self {
            Stmt::Action { src, .. }
            | Stmt::If { src, .. }
            | Stmt::While { src, .. }
            | Stmt::For { src, .. } => *src,
        }
    }

    /// Gives this statement `src` if it has no position yet.
    pub fn stamp(&mut self, at: Src) {
        let (Stmt::Action { src, .. }
        | Stmt::If { src, .. }
        | Stmt::While { src, .. }
        | Stmt::For { src, .. }) = self;
        *src = src.or(at);
    }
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

/// The subroutines outlining made of statements that repeat, and what each
/// place that calls one had there.
#[derive(Clone, Default, Debug)]
pub struct Shared {
    /// Their rules (indices into [`Program::rules`]).
    pub bodies: Vec<u32>,
    pub copies: Vec<SharedCopy>,
}

/// One place a shared subroutine runs for.
#[derive(Clone, Debug)]
pub struct SharedCopy {
    /// The calls that lead to it, from a rule of the source inwards: the
    /// rule each is in, and which of that rule's enabled `Call Subroutine`
    /// actions it is, in the order they are written.
    pub path: Vec<(u32, u32)>,
    /// The rule of the subroutine.
    pub body: u32,
    /// For each origin in the body, the one it stands for here
    /// ([`Src::NONE`]: more than one).
    pub stands: Vec<(Src, Src)>,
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
    /// Where statements came from (see [`Src`]).
    pub origins: Vec<Origin>,
    /// Subroutines `--goal size` wrote in place of their only call, for the
    /// debugger's stack: an origin of the body, and that of the call. Not
    /// an [`Origin::parent`], which is what the source inlines: reports
    /// compare builds by it.
    pub in_place: Vec<(Src, Src)>,
    /// What outlining shared between places, for the debugger alone. `None`:
    /// not asked for. Asked for, and empty before outlining.
    pub shared: Option<Shared>,
    /// Expressions known to hold a Bool where they are an operand of `Not`,
    /// `And` or `Or`, beyond values that return one by the catalog. Every
    /// front end leaves it empty: a declared type is no proof, since an
    /// `Any` may be stored under any type (rc.5 round 5).
    pub bools: Vec<ExprId>,
    /// Write each rule's, condition's and action's elements as comments
    /// (OverPy's `#!debugElementCount`).
    pub element_comments: bool,
    /// In a test's build, how many rules are the mode's (the test's copies
    /// and rule follow): passes that decide over the whole program, such
    /// as outlining, leave the test's out, so the mode is as `compile`
    /// gives it.
    pub mode_rules: Option<usize>,
    /// What reading Workshop text saw and the IR cannot show. Empty for a
    /// program that was not read from text, and stale once anything has
    /// changed the program: it describes the program as read.
    pub reading: Reading,
}

/// What the Workshop text said that the IR keeps no place for, so that the
/// text can be counted as it was written ([`crate::written`]).
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Reading {
    /// Slots the text's `variables` block declares, global then player, and
    /// those of its `subroutines` block.
    pub declared_globals: Vec<u16>,
    pub declared_players: Vec<u16>,
    pub declared_subroutines: Vec<u16>,
    /// One entry for each rule of the program as read, in order.
    pub rules: Vec<RuleReading>,
    /// Each name the source gives a variable or subroutine, where it first
    /// gives it: a reader keeps the names it is given, so whether each is
    /// one the Workshop takes is checked of the source (E0302).
    pub names: Vec<NameRead>,
}

/// A name the source gives a variable or subroutine ([`Reading::names`]).
#[derive(Clone, Debug, PartialEq)]
pub struct NameRead {
    /// `"global variable"`, `"player variable"` or `"subroutine"`.
    pub what: &'static str,
    pub name: String,
    pub at: Span,
}

/// One rule's [`Reading`].
#[derive(Clone, Default, Debug, PartialEq)]
pub struct RuleReading {
    /// Where the rule's head (`rule("name")`) is in the text.
    pub at: Option<Span>,
    /// Blocks the rule's end closed, which have no `End` in the text.
    pub implicit_ends: u32,
    /// `End` actions with no block to close, which the IR drops.
    pub stray_ends: u32,
    /// Disabled conditions, which the IR drops.
    pub disabled_conditions: Vec<ExprId>,
    /// What the IR dropped: an `Else` with no `If` jumps to its `End`, so
    /// the reader drops it, what it jumps over and the `End`. The text has
    /// them all, counted and naming what they name.
    pub lost: Vec<Stmt>,
    /// Bare legacy constants (`White` for `Color(White)`) the reader
    /// wrapped: the text has one element less for each.
    pub bare_constants: u32,
}

impl Program {
    #[inline]
    pub fn expr(&self, id: ExprId) -> &Expr {
        &self.exprs[id.0 as usize]
    }

    /// The origin for `span` inlined into `parent` (the last one again
    /// when it is the same, as it is for each action of one statement).
    pub fn origin(&mut self, span: Span, parent: Src) -> Src {
        let o = Origin { span, parent };
        if self.origins.last() != Some(&o) {
            self.origins.push(o);
        }
        Src(self.origins.len() as u32 - 1)
    }

    /// The origin `src` names, if any.
    pub fn origin_of(&self, src: Src) -> Option<&Origin> {
        src.index().and_then(|i| self.origins.get(i))
    }

    pub fn add(&mut self, e: Expr) -> ExprId {
        let id = ExprId(self.exprs.len() as u32);
        self.exprs.push(e);
        id
    }
}
