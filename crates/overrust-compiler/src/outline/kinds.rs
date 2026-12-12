//! Where a statement may run, and what the program's subroutines do: which
//! wait, recurse, refer to the rule's conditions, read or create `Last ...`
//! values and event values, and how deep their calls go.

use super::touch::{Touch, Touches};
use super::weights::blocks_of;
use overrust_catalog::{ActionId, catalog};
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Rule, Stmt, SubIdx};

/// The deepest chain of calls outlining makes or leaves room for, counting
/// the program's own subroutines (A10 verified two levels).
pub const MAX_DEPTH: u8 = 2;

/// Actions that decide where a sequence may run.
pub struct Kinds {
    pub call: ActionId,
    pub brk: ActionId,
    /// Actions that must not move into a subroutine.
    pub pinned: Vec<ActionId>,
    /// The actions that refer to the conditions of the rule that runs
    /// them (`Abort If Condition Is False`, `Loop If ...`).
    cond_acts: Vec<ActionId>,
    /// The subroutines that may wait, directly or through what they call:
    /// a call to one is not moved (see the module docs). Indexed by the
    /// program's subroutines; the ones outlining adds (past the end) never
    /// wait.
    waiting: Vec<bool>,
    /// The subroutines that refer to the calling rule's conditions, as
    /// `waiting`: a call to one is not moved either.
    cond_ref: Vec<bool>,
    /// The subroutines on a call cycle (recursion): their rules are left
    /// as they are, so no cycle gains a level of calls. As `waiting`.
    cyclic: Vec<bool>,
    /// Per subroutine, the longest chain of calls that reaches it, from a
    /// rule (1: a rule calls it), capped above `MAX_DEPTH`.
    depth_in: Vec<u8>,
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
        let names = |l: &[&str]| -> Vec<ActionId> { l.iter().map(|n| c.must_action(n)).collect() };
        let cond = [
            "abort_if_condition_is_false",
            "abort_if_condition_is_true",
            "loop_if_condition_is_false",
            "loop_if_condition_is_true",
        ];
        let mut pinned = names(&[
            "wait",
            "wait_until",
            "abort",
            "abort_if",
            "loop",
            "loop_if",
            "skip",
            "skip_if",
            "continue",
        ]);
        pinned.extend(names(&cond));
        Kinds {
            call: c.must_action("call_subroutine"),
            brk: c.must_action("break"),
            pinned,
            cond_acts: names(&cond),
            waiting: Vec::new(),
            cond_ref: Vec::new(),
            cyclic: Vec::new(),
            depth_in: Vec::new(),
            touches: Touches::empty(),
        }
    }

    /// Works out, from the rules as they are now, what each subroutine
    /// does and how deep calls go. Run again after the program changes.
    pub fn graph(&mut self, p: &Program) {
        let n = p.subroutine_names.len();
        let wait = [self.pinned[0], self.pinned[1]];
        let mut edges: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut from_rules: Vec<usize> = Vec::new();
        let mut waiting = vec![false; n];
        let mut cond_ref = vec![false; n];
        let mut sum = vec![Touch::default(); n];
        for r in &p.rules {
            match r.event {
                EventHeader::Subroutine(SubIdx(i)) if usize::from(i) < n => {
                    let i = usize::from(i);
                    let (mut w, mut c) = (false, false);
                    scan_calls(p, &r.actions, self, &wait, &mut edges[i], &mut w, &mut c);
                    waiting[i] |= w;
                    cond_ref[i] |= c;
                    for s in &r.actions {
                        sum[i].union(&self.touches.touch_with(p, s, false));
                    }
                }
                EventHeader::Subroutine(_) => {}
                _ => {
                    let (mut w, mut c) = (false, false);
                    scan_calls(p, &r.actions, self, &wait, &mut from_rules, &mut w, &mut c);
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
                    if waiting[j] && !waiting[i] {
                        waiting[i] = true;
                        changed = true;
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
        }
        self.touches.set_calls(sum);
        self.waiting = waiting;
        self.cond_ref = cond_ref;
        self.cyclic = cyclic;
        self.depth_in = d;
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

    /// Whether the rule's body must stay as it is: the rule of a
    /// subroutine on a call cycle.
    pub fn cyclic_rule(&self, r: &Rule) -> bool {
        matches!(r.event, EventHeader::Subroutine(SubIdx(i))
            if self.cyclic.get(usize::from(i)).copied().unwrap_or(false))
    }

    /// What decides which rules may share a sequence that reads the event
    /// values `need`: nothing if it reads none; for `Event Player`, the
    /// rule's own event unless it is a player rule (a global rule has none,
    /// the game refuses it there); the rule's own event if it reads another
    /// (`Victim`, `Event Damage`, ...), so the callers' events agree on
    /// them. A subroutine's rule is its own kind for those: what its callers'
    /// events are is not known.
    pub fn class(&self, r: &Rule, need: u32) -> u64 {
        use super::touch::{EV_OTHER, EV_PLAYER};
        let exact = match &r.event {
            EventHeader::Global(e) | EventHeader::Player { event: e, .. } => 0x100 + u64::from(e.0),
            EventHeader::Subroutine(SubIdx(i)) => 0x1_0000 + u64::from(*i),
        };
        if need & EV_OTHER != 0 {
            exact
        } else if need & EV_PLAYER != 0 {
            match r.event {
                EventHeader::Global(_) => exact,
                _ => 1,
            }
        } else {
            0
        }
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
                // A call moves unless it may wait, refers to the calling
                // rule's conditions, or its target is not a plain
                // reference (then it stays where it is).
                callee(p, args).is_some_and(|i| {
                    !self.waiting.get(i).copied().unwrap_or(false)
                        && !self.cond_ref.get(i).copied().unwrap_or(false)
                })
            }
            Stmt::Action { id, .. } => !self.pinned.contains(id) && (*id != self.brk || in_loop),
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

/// Collects what the statements `block` call into `edges`, whether they
/// wait (an unnamed target counts as waiting: it could be anything) and
/// whether one refers to the rule's conditions.
fn scan_calls(
    p: &Program,
    block: &[Stmt],
    k: &Kinds,
    wait: &[ActionId; 2],
    edges: &mut Vec<usize>,
    waits: &mut bool,
    conds: &mut bool,
) {
    for s in block {
        if let Stmt::Action { id, args, .. } = s {
            if wait.contains(id) {
                *waits = true;
            } else if k.cond_acts.contains(id) {
                *conds = true;
            } else if *id == k.call {
                match callee(p, args) {
                    Some(i) => edges.push(i),
                    None => *waits = true,
                }
            }
        }
        for b in blocks_of(s) {
            scan_calls(p, b, k, wait, edges, waits, conds);
        }
    }
}
