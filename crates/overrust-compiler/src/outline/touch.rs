//! What statements read and create that is tied to a thread or an event:
//! the `Last ...` values (`Last Created Entity`, `Last Text ID`, ...) and
//! the event values (`Event Player`, `Victim`, ...).
//!
//! Neither is known to survive a `Call Subroutine` the way a variable does
//! (G1 and G3 of the size study), so outlining keeps a creation and the
//! reads of what it made together (see `outline::closed`), and a sequence
//! that reads event values is shared only between rules of one event.

use overrust_catalog::{ActionId, catalog};
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};

/// Most kinds of `Last ...` value (`sim::CREATIONS` has nine).
pub const MAX_KINDS: usize = 16;
/// Per kind of `Last ...` value, a count.
pub type Counts = [u32; MAX_KINDS];
/// Bits 0 to 15: a kind of `Last ...` value.
pub const KIND_BITS: u32 = 0xFFFF;
/// `Event Player` is read.
pub const EV_PLAYER: u32 = 1 << 16;
/// Another event value (`Victim`, `Event Damage`, ...) is read.
pub const EV_OTHER: u32 = 1 << 17;
pub const EVENT_BITS: u32 = EV_PLAYER | EV_OTHER;

/// What a statement (and the statements in it) touches.
#[derive(Clone, Copy, Default)]
pub struct Touch {
    /// Kinds of `Last ...` value it reads.
    pub reads: u32,
    /// Kinds it creates (an action that sets one).
    pub creates: u32,
    /// `EV_PLAYER`, `EV_OTHER`.
    pub events: u32,
}

pub struct Touches {
    /// Per expression of the program: kinds read, and event bits.
    expr: Vec<u32>,
    /// The actions that set a `Last ...` value, and its kind.
    creation: Vec<(ActionId, usize)>,
}

impl Touches {
    /// Knows nothing: every statement touches nothing.
    pub fn empty() -> Self {
        Touches {
            expr: Vec::new(),
            creation: Vec::new(),
        }
    }

    pub fn new(p: &Program) -> Self {
        let c = catalog();
        let mut kind_of = Vec::new();
        let mut creation = Vec::new();
        for (k, (value, actions)) in overrust_workshop::sim::CREATIONS.iter().enumerate() {
            assert!(k < MAX_KINDS);
            kind_of.push((c.value_by_ident(value), 1u32 << k));
            creation.extend(
                actions
                    .iter()
                    .filter_map(|a| c.action_by_ident(a))
                    .map(|a| (a, k)),
            );
        }
        let event_player = c.value_by_ident("event_player");
        let others: Vec<_> = overrust_workshop::check::EVENT_VALUES
            .iter()
            .filter(|n| **n != "event_player")
            .filter_map(|n| c.value_by_ident(n))
            .collect();
        let mut t = Touches {
            expr: Vec::new(),
            creation,
        };
        let mut memo: Vec<Option<u32>> = vec![None; p.exprs.len()];
        for i in 0..p.exprs.len() {
            Self::expr_bits(p, ExprId(i as u32), &mut memo, &|v| {
                let mut f = 0;
                for (id, bit) in &kind_of {
                    if *id == Some(v) {
                        f |= bit;
                    }
                }
                if Some(v) == event_player {
                    f |= EV_PLAYER;
                }
                if others.contains(&v) {
                    f |= EV_OTHER;
                }
                f
            });
        }
        t.expr = memo.into_iter().map(|f| f.unwrap_or(0)).collect();
        t
    }

    fn expr_bits(
        p: &Program,
        id: ExprId,
        memo: &mut Vec<Option<u32>>,
        own: &impl Fn(overrust_catalog::ValueId) -> u32,
    ) -> u32 {
        if let Some(f) = memo[id.0 as usize] {
            return f;
        }
        let f = match p.expr(id) {
            Expr::Value(v, args) => args
                .iter()
                .fold(own(*v), |f, a| f | Self::expr_bits(p, *a, memo, own)),
            Expr::Player(e, _) => Self::expr_bits(p, *e, memo, own),
            _ => 0,
        };
        memo[id.0 as usize] = Some(f);
        f
    }

    fn bits(&self, e: ExprId) -> u32 {
        self.expr.get(e.0 as usize).copied().unwrap_or(0)
    }

    /// The bits of what `s` itself evaluates, not the statements in it.
    fn own(&self, s: &Stmt) -> u32 {
        match s {
            Stmt::Action { args, .. } => args.iter().fold(0, |f, a| f | self.bits(*a)),
            Stmt::If { cond, elifs, .. } => elifs
                .iter()
                .fold(self.bits(*cond), |f, (c, _)| f | self.bits(*c)),
            Stmt::While { cond, .. } => self.bits(*cond),
            Stmt::For {
                player,
                start,
                stop,
                step,
                ..
            } => {
                player.map_or(0, |e| self.bits(e))
                    | self.bits(*start)
                    | self.bits(*stop)
                    | self.bits(*step)
            }
        }
    }

    /// The kind `s` creates, if it is an action that sets a `Last ...`.
    pub fn creates_top(&self, s: &Stmt) -> Option<usize> {
        match s {
            Stmt::Action { id, .. } => self.creation.iter().find(|(a, _)| a == id).map(|(_, k)| *k),
            _ => None,
        }
    }

    /// What `s` and the statements in it touch.
    pub fn touch(&self, s: &Stmt) -> Touch {
        let own = self.own(s);
        let mut t = Touch {
            reads: own & KIND_BITS,
            creates: self.creates_top(s).map_or(0, |k| 1 << k),
            events: own & EVENT_BITS,
        };
        for b in super::weights::blocks_of(s) {
            for s in b {
                let n = self.touch(s);
                t.reads |= n.reads;
                t.creates |= n.creates;
                t.events |= n.events;
            }
        }
        t
    }

    /// Adds to `out`, per kind, the statements in `s` (itself included)
    /// that read it.
    pub fn read_counts(&self, s: &Stmt, out: &mut Counts) {
        let reads = self.own(s) & KIND_BITS;
        for (k, n) in out.iter_mut().enumerate() {
            *n += (reads >> k) & 1;
        }
        for b in super::weights::blocks_of(s) {
            for s in b {
                self.read_counts(s, out);
            }
        }
    }

    /// The statements of `block` (and of the blocks in them) that read each
    /// kind.
    pub fn totals(&self, block: &[Stmt]) -> Counts {
        let mut c = [0; MAX_KINDS];
        for s in block {
            self.read_counts(s, &mut c);
        }
        c
    }
}
