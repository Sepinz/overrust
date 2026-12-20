//! Where a statement may run, and what the program's subroutines do: which
//! wait, recurse, refer to the rule's conditions, read or create `Last ...`
//! values and event values, and how deep their calls go.

use super::touch::{EV_DAMAGE, EV_PLAYER, EV_VICTIM, TESTED_VALUES, Touch, Touches};
use super::weights::blocks_of;
use crate::control::{Control, Scope};
use overrust_catalog::{ActionId, catalog};
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Rule, Stmt, SubIdx};

/// The deepest chain of calls outlining makes or leaves room for, counting
/// the program's own subroutines (G9 verified three levels in game,
/// 2026-12-12, and G11 again on 2026-12-17; nothing deeper is known).
pub const MAX_DEPTH: u8 = 3;
/// `Touch::waits` of a callee that may wait in a way not known: far below.
pub const WAIT_CAP: u8 = MAX_DEPTH + 1;
/// The deepest wait below a call that outlining moves: the callee waits
/// itself (G2: rule, outlined subroutine, callee that waits).
const MAX_WAIT_BELOW: u8 = 1;
/// The player events G3 and G7 tested for the values `Victim`, `Attacker`
/// and `Event Damage`: the rules of these share a sequence that reads them.
/// What G9 read at the third level: `Event Player`, `Victim`, `Event Damage`
/// (with `Last Text ID`), in a rule for damage taken. A sequence at the
/// third level may read nothing else.
const DEEP_EVENT_VALUES: u32 = EV_PLAYER | EV_VICTIM | EV_DAMAGE;
/// The events of the rules a chain of calls starts at, as bits: what the
/// third level was read from. G11a to G11c read `Event Player` there from
/// `Ongoing - Each Player` callers, G9 from a `Player Took Damage` rule;
/// G11d read `Last Created Entity` there from an `Ongoing - Global` rule
/// (`pastes/g11-depth3.ow`, rules "G11 caller" and "row 4: G11").
const ROOT_EACH: u8 = 1;
const ROOT_DAMAGE: u8 = 2;
const ROOT_GLOBAL: u8 = 4;
const ROOT_OTHER: u8 = 8;
/// The roots a third-level `Event Player` read is known from.
const PLAYER_ROOTS: u8 = ROOT_EACH | ROOT_DAMAGE;
/// The roots a third-level `Last Created Entity` is known from.
const ENTITY_ROOTS: u8 = ROOT_GLOBAL;
const TESTED_EVENTS: &[&str] = &[
    "player_took_damage",
    "player_died",
    "player_earned_elimination",
];

/// Actions that decide where a sequence may run.
pub struct Kinds {
    pub call: ActionId,
    pub brk: ActionId,
    /// Per subroutine, how far below it a wait is: 0 for none, 1 if it waits
    /// itself, 2 if it calls one that does, and so on (capped at
    /// `WAIT_CAP`, which is also a call to an unknown target or a cycle
    /// that waits). A call to one with more than `MAX_WAIT_BELOW` is not
    /// moved (see the module docs).
    wait_depth: Vec<u8>,
    /// The subroutines that refer to the calling rule's conditions, as
    /// `waiting`: a call to one is not moved either.
    cond_ref: Vec<bool>,
    /// The subroutines on a call cycle (recursion): their rules are left
    /// as they are, so no cycle gains a level of calls. As `waiting`.
    cyclic: Vec<bool>,
    /// Per subroutine, the longest chain of calls that reaches it, from a
    /// rule (1: a rule calls it), capped above `MAX_DEPTH`.
    depth_in: Vec<u8>,
    /// Per subroutine, the events of the rules whose chains of calls reach
    /// it (`ROOT_*` bits; 0 if no rule reaches it).
    roots: Vec<u8>,
    /// What statements read and create of the `Last ...` and event values.
    pub touches: Touches,
}

impl Kinds {
    /// The kinds for a program.
    pub fn of(p: &Program) -> Self {
        let mut k = Self::new();
        k.touches = Touches::new(p);
        k.graph(p);
        k
    }

    pub fn new() -> Self {
        let c = catalog();
        Kinds {
            call: c.must_action("call_subroutine"),
            brk: c.must_action("break"),
            wait_depth: Vec::new(),
            cond_ref: Vec::new(),
            cyclic: Vec::new(),
            depth_in: Vec::new(),
            roots: Vec::new(),
            touches: Touches::empty(),
        }
    }

    /// Works out, from the rules as they are now, what each subroutine
    /// does and how deep calls go. Run again after the program changes.
    pub fn graph(&mut self, p: &Program) {
        let n = p.subroutine_names.len();
        let ctl = Control::get();
        let wait = [ctl.wait, ctl.wait_until];
        let mut edges: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut from_rules: Vec<usize> = Vec::new();
        let mut roots = vec![0u8; n];
        let mut wait_depth = vec![0u8; n];
        let mut cond_ref = vec![false; n];
        let mut sum = vec![Touch::default(); n];
        for r in &p.rules {
            match r.event {
                EventHeader::Subroutine(SubIdx(i)) if usize::from(i) < n => {
                    let i = usize::from(i);
                    let mut f = Flags::default();
                    scan_calls(p, &r.actions, self, &wait, &mut edges[i], &mut f);
                    if f.unknown || f.until {
                        wait_depth[i] = WAIT_CAP;
                    } else if f.waits {
                        wait_depth[i] = wait_depth[i].max(1);
                    }
                    cond_ref[i] |= f.conds;
                    for s in &r.actions {
                        sum[i].union(&self.touches.touch_with(p, s, false));
                    }
                }
                EventHeader::Subroutine(_) => {}
                _ => {
                    let mut f = Flags::default();
                    let mut called = Vec::new();
                    scan_calls(p, &r.actions, self, &wait, &mut called, &mut f);
                    for &j in called.iter().filter(|&&j| j < n) {
                        roots[j] |= root_of(r);
                    }
                    from_rules.extend(called);
                }
            }
        }
        for e in &mut edges {
            e.retain(|&j| j < n);
        }
        from_rules.retain(|&j| j < n);
        // What a subroutine does spreads to its callers, to a fixed point.
        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..n {
                for &j in &edges[i] {
                    if wait_depth[j] > 0 {
                        let below = wait_depth[j].saturating_add(1).min(WAIT_CAP);
                        if below > wait_depth[i] {
                            wait_depth[i] = below;
                            changed = true;
                        }
                    }
                    if cond_ref[j] && !cond_ref[i] {
                        cond_ref[i] = true;
                        changed = true;
                    }
                    let other = sum[j];
                    changed |= sum[i].union(&other);
                }
            }
        }
        // The roots of a caller are its callees' roots too, to a fixed point.
        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..n {
                for &j in &edges[i] {
                    if roots[i] & !roots[j] != 0 {
                        roots[j] |= roots[i];
                        changed = true;
                    }
                }
            }
        }
        // A subroutine is cyclic if it can reach itself.
        let cyclic: Vec<bool> = (0..n)
            .map(|i| {
                let mut seen = vec![false; n];
                let mut stack = edges[i].clone();
                while let Some(j) = stack.pop() {
                    if j == i {
                        return true;
                    }
                    if !std::mem::replace(&mut seen[j], true) {
                        stack.extend(&edges[j]);
                    }
                }
                false
            })
            .collect();
        // Depths, capped one above the limit: the chain below a subroutine
        // (`h`, 1 for one that calls nothing) and the chain above it.
        let cap = MAX_DEPTH + 1;
        let (mut h, mut d) = (vec![1u8; n], vec![1u8; n]);
        for _ in 0..=cap {
            for i in 0..n {
                for &j in &edges[i] {
                    h[i] = h[i].max(h[j].saturating_add(1).min(cap));
                    d[j] = d[j].max(d[i].saturating_add(1).min(cap));
                }
            }
        }
        for (i, s) in sum.iter_mut().enumerate() {
            s.depth = if cyclic[i] { cap } else { h[i] };
            s.waits = wait_depth[i];
        }
        self.touches.set_calls(sum);
        self.wait_depth = wait_depth;
        self.cond_ref = cond_ref;
        self.cyclic = cyclic;
        self.depth_in = d;
        self.roots = roots;
    }

    /// Whether every chain of calls that reaches rule `r` starts at a rule
    /// of the events `allowed` (`ROOT_*` bits): `r` itself if it is not a
    /// subroutine's rule. A subroutine no rule calls has no such chain.
    fn rooted_in(&self, r: &Rule, allowed: u8) -> bool {
        let got = match r.event {
            EventHeader::Subroutine(SubIdx(i)) => {
                self.roots.get(usize::from(i)).copied().unwrap_or(0)
            }
            _ => root_of(r),
        };
        got != 0 && got & !allowed == 0
    }

    /// Whether every chain of calls that reaches subroutine `i` starts at an
    /// `Ongoing - Each Player` or `Player Took Damage` rule: where a read of
    /// `Event Player` three calls down is known to work (G11a to G11c, G9).
    pub fn player_rooted(&self, i: usize) -> bool {
        self.roots
            .get(i)
            .is_some_and(|&got| got != 0 && got & !PLAYER_ROOTS == 0)
    }

    /// How deep calls reach `r`: 0 for a rule, 1 and more for the rule of a
    /// subroutine.
    pub fn depth_in(&self, r: &Rule) -> u8 {
        match r.event {
            EventHeader::Subroutine(SubIdx(i)) => self
                .depth_in
                .get(usize::from(i))
                .copied()
                .unwrap_or(MAX_DEPTH + 1),
            _ => 0,
        }
    }

    /// Whether subroutine `i`, or one it calls, may wait.
    pub fn waits_sub(&self, i: usize) -> bool {
        self.wait_depth.get(i).is_none_or(|&d| d > 0)
    }

    /// Whether subroutine `i` is on a call cycle (recursion).
    pub fn cyclic_sub(&self, i: usize) -> bool {
        self.cyclic.get(i).copied().unwrap_or(true)
    }

    /// Whether subroutine `i`, or one it calls, refers to the calling
    /// rule's conditions (`Abort If Condition Is ...`, a `Wait` that is not
    /// `Ignore Condition`).
    pub fn cond_ref_sub(&self, i: usize) -> bool {
        self.cond_ref.get(i).copied().unwrap_or(true)
    }

    /// Whether the rule's body must stay as it is: the rule of a
    /// subroutine on a call cycle.
    pub fn cyclic_rule(&self, r: &Rule) -> bool {
        matches!(r.event, EventHeader::Subroutine(SubIdx(i))
            if self.cyclic.get(usize::from(i)).copied().unwrap_or(false))
    }

    /// What decides which rules may share a sequence that reads the event
    /// values `need`: nothing if it reads none; for `Event Player`, the
    /// rule's own event unless it is a player rule (a global rule has none,
    /// the game refuses it there, G8a); for `Victim`, `Attacker` and `Event
    /// Damage` alone, all rules of the events G3 and G7 tested (damage
    /// taken, death, elimination) whose event gives each value read; the
    /// rule's own event if it reads any other value, or for an event not
    /// tested. A subroutine's rule is its own kind for those: what its
    /// callers' events are is not known.
    pub fn class(&self, r: &Rule, need: u32) -> u64 {
        use super::touch::{EV_OTHER, EV_PLAYER, EV_TESTED};
        let exact = match &r.event {
            EventHeader::Global(e) | EventHeader::Player { event: e, .. } => 0x100 + u64::from(e.0),
            EventHeader::Subroutine(SubIdx(i)) => 0x1_0000 + u64::from(*i),
        };
        if need & EV_OTHER != 0 {
            exact
        } else if need & EV_TESTED != 0 {
            if self.tested_event_gives(r, need) {
                2
            } else {
                exact
            }
        } else if need & EV_PLAYER != 0 {
            match r.event {
                EventHeader::Global(_) => exact,
                _ => 1,
            }
        } else {
            0
        }
    }

    /// Whether `r` is an `Ongoing - Each Player` rule: the only kind G2 ran
    /// a waiting callee from.
    pub fn each_player(&self, r: &Rule) -> bool {
        matches!(&r.event, EventHeader::Player { event, .. }
            if catalog().event(*event).ident == "ongoing_each_player")
    }

    /// Whether a sequence reading the event values `need` and touching the
    /// `Last ...` kinds `raw` may sit at the third level of calls, in rule
    /// `r`. A sequence reading nothing may. Otherwise only what a sitting
    /// read three levels down:
    ///
    /// * G9 (2026-12-12): a rule for damage taken reading `Event Player`,
    ///   `Victim`, `Event Damage` and `Last Text ID`;
    /// * G11a to G11c (2026-12-17, game 2.26.0.1, `g11-depth3.ow`, 4 PASS
    ///   0 FAIL): `Event Player` read at levels 1, 2 and 3, and written
    ///   through at level 3, by three `Ongoing - Each Player` callers in one
    ///   tick and after waits. Lifted for a sequence whose only event value
    ///   is `Event Player`, touching no `Last ...` value, when every chain of
    ///   calls reaching `r` starts at an `Ongoing - Each Player` rule or a
    ///   `Player Took Damage` rule (G9's event): not from a global rule (it
    ///   has no `Event Player`, G8a) nor from another player event, which
    ///   no sitting read three levels down;
    /// * G11d (same paste): `Last Created Entity` three levels down, both
    ///   ways, made with `Create Effect`, called from an `Ongoing - Global`
    ///   rule: a sequence that reads no event value and touches that kind
    ///   alone, in a program that makes it with `Create Effect` only, when
    ///   every chain reaching `r` starts at an `Ongoing - Global` rule.
    ///
    /// Nothing else was read at the third level, so nothing else may go
    /// there (evidence: `C:/OverRust-durable/evidence/sitting-2026-12-17/`,
    /// NOTES.md row 5, and `pastes/g11-depth3.ow`).
    pub fn deep_ok(&self, r: &Rule, need: u32, raw: u32) -> bool {
        if need == 0 && raw == 0 {
            return true;
        }
        let took_damage = matches!(&r.event, EventHeader::Player { event, .. }
            if catalog().event(*event).ident == "player_took_damage");
        let g9 =
            took_damage && need & !DEEP_EVENT_VALUES == 0 && raw & !self.touches.text_bit() == 0;
        let g11_player = need == EV_PLAYER && raw == 0 && self.rooted_in(r, PLAYER_ROOTS);
        let entity = self.touches.free_entity_bit();
        let g11_entity =
            need == 0 && entity != 0 && raw & !entity == 0 && self.rooted_in(r, ENTITY_ROOTS);
        g9 || g11_player || g11_entity
    }

    /// Whether `r` is a rule of a tested event that gives every tested
    /// value in `need`.
    fn tested_event_gives(&self, r: &Rule, need: u32) -> bool {
        let EventHeader::Player { event, .. } = &r.event else {
            return false;
        };
        let ident = catalog().event(*event).ident;
        TESTED_EVENTS.contains(&ident)
            && TESTED_VALUES
                .iter()
                .filter(|(bit, _)| need & bit != 0)
                .all(|(_, v)| {
                    overrust_workshop::check::events_of(v).is_some_and(|e| e.contains(&ident))
                })
    }

    /// The kinds of `Last ...` value that the rules of the program's
    /// subroutines read.
    pub fn sub_reads(&self, p: &Program) -> u32 {
        p.rules
            .iter()
            .filter(|r| matches!(r.event, EventHeader::Subroutine(_)))
            .flat_map(|r| &r.actions)
            .fold(0, |f, s| f | self.touches.touch(p, s).reads)
    }

    /// Whether `s` may run in a subroutine. `in_loop`: `s` is inside a loop
    /// that is itself part of the sequence.
    pub fn movable(&self, p: &Program, s: &Stmt, in_loop: bool) -> bool {
        match s {
            Stmt::Action { id, args, .. } if *id == self.call => {
                // A call moves unless it waits further down than G2 tested,
                // refers to the calling rule's conditions (G5 tested one
                // level only), or its target is not a plain reference
                // (then it stays where it is).
                callee(p, args).is_some_and(|i| {
                    self.wait_depth.get(i).copied().unwrap_or(0) <= MAX_WAIT_BELOW
                        && !self.cond_ref.get(i).copied().unwrap_or(false)
                })
            }
            // What `crate::control` says is scoped to the body stays: a
            // `Break` moves with a loop of the sequence. (A `Continue`
            // stays even then: not read in a subroutine.)
            Stmt::Action { id, .. } => match Control::get().scope(*id) {
                Scope::Free => true,
                Scope::LoopJump => *id == self.brk && in_loop,
                _ => false,
            },
            Stmt::If {
                then, elifs, els, ..
            } => {
                let ok = |b: &[Stmt]| b.iter().all(|s| self.movable(p, s, in_loop));
                ok(then) && elifs.iter().all(|(_, b)| ok(b)) && els.as_deref().is_none_or(ok)
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => {
                body.iter().all(|s| self.movable(p, s, true))
            }
        }
    }
}

/// The subroutine a `Call Subroutine`'s arguments name, if plainly.
pub fn callee(p: &Program, args: &[ExprId]) -> Option<usize> {
    match p.expr(*args.first()?) {
        Expr::SubRef(SubIdx(i)) => Some(usize::from(*i)),
        _ => None,
    }
}

/// What the statements of a block do themselves.
#[derive(Default)]
struct Flags {
    /// A `Wait Until`.
    until: bool,
    /// A `Wait` or `Wait Until`.
    waits: bool,
    /// A call whose target is not a plain reference: it could be anything.
    unknown: bool,
    /// An `Abort If Condition ...` or `Loop If Condition ...`.
    conds: bool,
}

/// Collects what the statements `block` call into `edges`, and what they do
/// themselves.
fn scan_calls(
    p: &Program,
    block: &[Stmt],
    k: &Kinds,
    wait: &[ActionId; 2],
    edges: &mut Vec<usize>,
    f: &mut Flags,
) {
    for s in block {
        if let Stmt::Action { id, args, .. } = s {
            // The condition actions, and a `Wait` that is `Abort When
            // False` or `Restart When True`: they test the calling rule's
            // conditions, as G5 did one level up (`crate::control`).
            if Control::get().scope_in(p, *id, args) == Scope::RuleConditions {
                f.conds = true;
            }
            if wait.contains(id) {
                f.waits = true;
                if *id == wait[1] {
                    f.until = true;
                }
            } else if *id == k.call {
                match callee(p, args) {
                    Some(i) => edges.push(i),
                    None => f.unknown = true,
                }
            }
        }
        for b in blocks_of(s) {
            scan_calls(p, b, k, wait, edges, f);
        }
    }
}

/// The `ROOT_*` bit of a rule that is not a subroutine's.
fn root_of(r: &Rule) -> u8 {
    let ident = match &r.event {
        EventHeader::Global(e) | EventHeader::Player { event: e, .. } => catalog().event(*e).ident,
        EventHeader::Subroutine(_) => return ROOT_OTHER,
    };
    match ident {
        "ongoing_each_player" => ROOT_EACH,
        "player_took_damage" => ROOT_DAMAGE,
        "ongoing_global" => ROOT_GLOBAL,
        _ => ROOT_OTHER,
    }
}
