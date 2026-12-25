//! What statements read and create that is tied to a thread or an event:
//! the `Last ...` values (`Last Created Entity`, `Last Text ID`, ...) and
//! the event values (`Event Player`, `Victim`, ...).
//!
//! In game (2026-12-12, game 2.26.0.0; size study section 9) `Last Created
//! Entity` and `Last Text ID` flow both ways across a call (G1, G6), so
//! those two kinds are not tracked. The other `Last ...` kinds were not
//! tested: outlining keeps a creation of one and the reads of what it made
//! together (see `outline::closed`). The event values `Victim`, `Attacker`
//! and `Event Damage` are the caller's in damage, death and elimination
//! rules (G3, G7); any other value is shared only between rules of one
//! event.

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
/// An event value that G3 did not test (`Healer`, `Event Healing`, ...)
/// is read.
pub const EV_OTHER: u32 = 1 << 17;
/// `Victim`, `Attacker` and `Event Damage`: the values G3 and G7 tested.
pub const EV_VICTIM: u32 = 1 << 18;
pub const EV_ATTACKER: u32 = 1 << 19;
pub const EV_DAMAGE: u32 = 1 << 20;
pub const EV_TESTED: u32 = EV_VICTIM | EV_ATTACKER | EV_DAMAGE;
pub const EVENT_BITS: u32 = EV_PLAYER | EV_OTHER | EV_TESTED;
/// The `Last ...` kinds (by value identifier) that G1 and G6 showed to
/// survive a call, in both directions.
const FREE_KINDS: &[&str] = &["last_created_entity", "last_text_id"];
/// The actions G1 and G6 used to create them: only these two were run. A
/// program that creates one of the kinds with another action (`Create
/// In-World Text`, `Create Icon`, a projectile, ...) keeps that kind
/// guarded as a whole.
const TESTED_CREATORS: &[(&str, &str)] = &[
    ("last_created_entity", "create_effect"),
    ("last_text_id", "create_hud_text"),
];
/// The event values tested, with their bit and identifier.
pub const TESTED_VALUES: [(u32, &str); 3] = [
    (EV_VICTIM, "victim"),
    (EV_ATTACKER, "attacker"),
    (EV_DAMAGE, "event_damage"),
];

/// What a statement (and the statements in it) touches.
#[derive(Clone, Copy, Default)]
pub struct Touch {
    /// Kinds of `Last ...` value it reads.
    pub reads: u32,
    /// Kinds it creates (an action that sets one).
    pub creates: u32,
    /// `EV_PLAYER`, `EV_OTHER`, ...
    pub events: u32,
    /// The deepest chain of calls it makes: 0 for none, else the depth of
    /// the deepest subroutine it calls (1 for one that calls nothing).
    pub depth: u8,
    /// Every kind of `Last ...` value it reads or creates, those G1 lifted
    /// too (`reads` and `creates` leave them out).
    pub raw: u32,
    /// How far below it a wait can be: 0 for none, 1 for a callee that
    /// waits itself, 2 for one that calls one that waits, and so on.
    pub waits: u8,
}

impl Touch {
    /// Adds what `o` touches; whether anything was new.
    pub fn union(&mut self, o: &Touch) -> bool {
        let before = (
            self.reads,
            self.creates,
            self.events,
            self.depth,
            self.raw,
            self.waits,
        );
        self.reads |= o.reads;
        self.creates |= o.creates;
        self.events |= o.events;
        self.depth = self.depth.max(o.depth);
        self.raw |= o.raw;
        self.waits = self.waits.max(o.waits);
        before
            != (
                self.reads,
                self.creates,
                self.events,
                self.depth,
                self.raw,
                self.waits,
            )
    }
}

pub struct Touches {
    /// Per expression of the program: kinds read, and event bits.
    expr: Vec<u32>,
    /// The actions that set a `Last ...` value, and its kind.
    creation: Vec<(ActionId, usize)>,
    /// Per subroutine, what a call to it does (all it can touch, through
    /// what it calls too). One past the end is unknown: everything.
    calls: Vec<Touch>,
    call: Option<ActionId>,
    /// The kinds of `Last ...` value that survive a call (G1, G6).
    free: u32,
    /// The bit of `Last Text ID` (0 if the catalog has none).
    text: u32,
    /// The bit of `Last Created Entity` (0 if the catalog has none).
    entity: u32,
}

impl Touches {
    /// Knows nothing: every statement touches nothing.
    pub fn empty() -> Self {
        Touches {
            expr: Vec::new(),
            creation: Vec::new(),
            calls: Vec::new(),
            call: None,
            free: 0,
            text: 0,
            entity: 0,
        }
    }

    /// Sets what each subroutine's calls do.
    pub fn set_calls(&mut self, calls: Vec<Touch>) {
        self.calls = calls;
    }

    /// What a call statement does, if `s` is one.
    fn call_touch(&self, p: &Program, s: &Stmt) -> Option<Touch> {
        let Stmt::Action { id, args, .. } = s else {
            return None;
        };
        if Some(*id) != self.call {
            return None;
        }
        let mut t = super::kinds::callee(p, args)
            .and_then(|i| self.calls.get(i).copied())
            // A target not known: it may do anything.
            .unwrap_or(Touch {
                reads: KIND_BITS,
                creates: KIND_BITS,
                events: EVENT_BITS,
                depth: super::kinds::MAX_DEPTH + 1,
                raw: KIND_BITS,
                waits: super::kinds::WAIT_CAP,
            });
        t.reads &= !self.free;
        t.creates &= !self.free;
        Some(t)
    }

    pub fn new(p: &Program) -> Self {
        let c = catalog();
        let mut kind_of = Vec::new();
        let mut creation = Vec::new();
        let (mut free, mut text, mut entity) = (0, 0, 0);
        for (k, (value, actions)) in overrust_workshop::sim::CREATIONS.iter().enumerate() {
            assert!(k < MAX_KINDS);
            if FREE_KINDS.contains(value) {
                free |= 1 << k;
            }
            if *value == "last_text_id" {
                text = 1 << k;
            }
            if *value == "last_created_entity" {
                entity = 1 << k;
            }
            kind_of.push((c.value_by_ident(value), 1u32 << k));
            creation.extend(
                actions
                    .iter()
                    .filter_map(|a| c.action_by_ident(a))
                    .map(|a| (a, k)),
            );
        }
        let event_player = c.value_by_ident("event_player");
        let tested: Vec<_> = TESTED_VALUES
            .iter()
            .filter_map(|(bit, n)| c.value_by_ident(n).map(|v| (v, *bit)))
            .collect();
        let others: Vec<_> = overrust_workshop::check::EVENT_VALUES
            .iter()
            .filter(|n| **n != "event_player" && TESTED_VALUES.iter().all(|(_, t)| t != *n))
            .filter_map(|n| c.value_by_ident(n))
            .collect();
        let mut t = Touches {
            expr: Vec::new(),
            creation,
            calls: Vec::new(),
            call: Some(c.must_action("call_subroutine")),
            free,
            text,
            entity,
        };
        t.narrow_free(p);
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
                for (id, bit) in &tested {
                    if *id == v {
                        f |= bit;
                    }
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

    /// Takes out of `free` every kind that the program also creates with an
    /// action G1 and G6 did not run.
    fn narrow_free(&mut self, p: &Program) {
        let c = catalog();
        let tested: Vec<(usize, ActionId)> = TESTED_CREATORS
            .iter()
            .filter_map(|(v, a)| {
                let k = overrust_workshop::sim::CREATIONS
                    .iter()
                    .position(|(n, _)| n == v)?;
                Some((k, c.action_by_ident(a)?))
            })
            .collect();
        let mut untested = 0u32;
        for r in &p.rules {
            self.untested_creators(&r.actions, &tested, &mut untested);
        }
        self.free &= !untested;
    }

    fn untested_creators(&self, block: &[Stmt], tested: &[(usize, ActionId)], out: &mut u32) {
        for s in block {
            if let Stmt::Action { id, .. } = s
                && let Some(k) = self.creates_top(s)
                && !tested.contains(&(k, *id))
            {
                *out |= 1 << k;
            }
            for b in super::weights::blocks_of(s) {
                self.untested_creators(b, tested, out);
            }
        }
    }

    /// The bit of `Last Text ID`.
    pub fn text_bit(&self) -> u32 {
        self.text
    }

    /// The bit of `Last Created Entity` if the program creates it with
    /// `Create Effect` alone (G11d ran that action three levels down), else
    /// 0.
    pub fn free_entity_bit(&self) -> u32 {
        self.entity & self.free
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

    /// The bits of what `s` itself evaluates, not the statements in it, the
    /// `Last ...` kinds that survive a call left out.
    fn own(&self, p: &Program, s: &Stmt, calls: bool) -> u32 {
        self.own_raw(p, s, calls) & !self.free
    }

    /// [`own`](Self::own) with every kind.
    fn own_raw(&self, p: &Program, s: &Stmt, calls: bool) -> u32 {
        match s {
            Stmt::Action { args, .. } => {
                let c = self
                    .call_touch(p, s)
                    .filter(|_| calls)
                    .map_or(0, |t| t.reads | t.events);
                args.iter().fold(c, |f, a| f | self.bits(*a))
            }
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

    /// What `s` and the statements in it touch, a call included.
    pub fn touch(&self, p: &Program, s: &Stmt) -> Touch {
        self.touch_with(p, s, true)
    }

    /// [`touch`](Self::touch); with `calls` false a call counts for
    /// nothing (the subroutine's own summary is being made).
    pub fn touch_with(&self, p: &Program, s: &Stmt, calls: bool) -> Touch {
        let own = self.own_raw(p, s, calls);
        let made = self.creates_top(s).map_or(0, |k| 1 << k);
        let mut t = Touch {
            reads: own & KIND_BITS & !self.free,
            creates: made & !self.free,
            events: own & EVENT_BITS,
            depth: 0,
            raw: (own & KIND_BITS) | made,
            waits: 0,
        };
        if let Some(c) = self.call_touch(p, s).filter(|_| calls) {
            t.union(&c);
        }
        for b in super::weights::blocks_of(s) {
            for s in b {
                t.union(&self.touch_with(p, s, calls));
            }
        }
        t
    }

    /// Adds to `out`, per kind, the statements in `s` (itself included)
    /// that read it.
    pub fn read_counts(&self, p: &Program, s: &Stmt, out: &mut Counts) {
        let reads = self.own(p, s, true) & KIND_BITS;
        for (k, n) in out.iter_mut().enumerate() {
            *n += (reads >> k) & 1;
        }
        for b in super::weights::blocks_of(s) {
            for s in b {
                self.read_counts(p, s, out);
            }
        }
    }

    /// The statements of `block` (and of the blocks in them) that read each
    /// kind.
    pub fn totals(&self, p: &Program, block: &[Stmt]) -> Counts {
        let mut c = [0; MAX_KINDS];
        for s in block {
            self.read_counts(p, s, &mut c);
        }
        c
    }
}
