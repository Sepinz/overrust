//! F1a, the variable pool (`--experimental var-pool`): one slot for global
//! or player variables that are only ever temporaries, where their values
//! provably never overlap.
//!
//! It runs last on the final IR (after hoisting, outlining and unnesting,
//! before `Skip If`), so it sees every variable as the output names it:
//! hoist and nesting temporaries, the shared locals' slots, struct fields,
//! and the author's own variables alike. It works on slots, not on source
//! variables, and decides in two steps.
//!
//! **Which slots are temporaries** (the candidates). A slot is one when all
//! of these hold, for every rule and subroutine of the program:
//!
//! 1. *Written before read in one stretch.* Nothing of it is live where a
//!    rule or subroutine starts: every read follows, on every path, a write
//!    with no yield in between. A yield is `Wait`, `Wait Until`,
//!    `Call Subroutine`, `Start Rule`, `Loop` and `Loop If`, and every
//!    action that is not on the allow-lists [`CONTROL`] and [`NO_YIELD`]
//!    (each entry with its in-game reading), a new catalog action included:
//!    the slot may not be live after one (live-out of the action).
//! 2. *Not across a loop back-edge.* A slot that a loop reads (in its
//!    condition, bounds or body) may not be live at the loop's head: no
//!    value read in a loop comes from before the loop or from the previous
//!    pass. A `For` counter is never a candidate. And while
//!    [`TRUST_WAIT_FREE_LOOPS`] is false, nothing named in a loop that does
//!    not wait in every pass (an unconditional `Wait` or `Wait Until` in
//!    its body) is a candidate: whether the game runs such a loop without
//!    letting another rule in is not read.
//! 3. *Never read by re-evaluation or out of order.* Not named in a rule
//!    condition, in an action that re-evaluates (`Create ...`, `Chase ...`,
//!    `Start ...`, a `reevaluation` parameter), in `Wait Until`, nor bare
//!    (a variable *name* passed to anything but the set and modify
//!    actions), nor in a disabled rule or action, nor in what reading
//!    Workshop text could not place.
//! 4. *Player variables on the event player only*, in rules with a player
//!    event and the subroutines only such rules call or start. Any other
//!    player (`Victim`, a loop's element, a global rule's null) refuses
//!    the variable for every rule.
//! 5. *Not in a `left` rule* or anything it calls or starts (the leaver's
//!    variables are gone), not pinned (`#[index(n)]`, OverPy's
//!    `globalvar x N`), and in a body with no `Skip`, `Skip If` or raw
//!    control action whose jumps the analysis cannot follow.
//!
//! A slot left out keeps everything it had.
//!
//! **Which candidates share.** Liveness (backward, per rule and
//! subroutine; loops to a fixpoint, `Break` to the loop's exit and
//! `Continue` to its head) gives, at each write of a candidate, the
//! candidates live after it: those may not share its slot. Candidates that
//! never meet like that share, greedily, lowest slot first; each group
//! takes its lowest slot, named `_poolN` (the members' names go: the
//! Inspector shows the slot as shared, `stats --variables` lists them).
//!
//! Why that is enough: a candidate holds nothing where a rule may yield, so
//! another rule (which runs only while this one yields: A1,
//! `sched.no-interleaving`, measured) never sees a value of it, and never
//! overwrites one. A subroutine call is a yield for this purpose, so no
//! candidate's value lives through a call either, whatever the callee does.

use overrust_catalog::catalog;
use overrust_workshop::Special;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Stmt, SubIdx, VarScope};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// Slots the analysis tracks; anything at or above is left alone.
const ROOM: usize = 256;
const WORDS: usize = ROOM / 64;

/// A set of slots of one scope.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Bits([u64; WORDS]);

impl Bits {
    fn insert(&mut self, v: u16) -> bool {
        let v = usize::from(v);
        if v >= ROOM {
            return false;
        }
        self.0[v / 64] |= 1 << (v % 64);
        true
    }
    fn remove(&mut self, v: u16) {
        let v = usize::from(v);
        if v < ROOM {
            self.0[v / 64] &= !(1 << (v % 64));
        }
    }
    fn contains(&self, v: u16) -> bool {
        let v = usize::from(v);
        v < ROOM && self.0[v / 64] & (1 << (v % 64)) != 0
    }
    fn union(&mut self, o: &Bits) {
        for (a, b) in self.0.iter_mut().zip(o.0) {
            *a |= b;
        }
    }
    fn minus(&mut self, o: &Bits) {
        for (a, b) in self.0.iter_mut().zip(o.0) {
            *a &= !b;
        }
    }
    fn and(&self, o: &Bits) -> Bits {
        let mut r = *self;
        for (a, b) in r.0.iter_mut().zip(o.0) {
            *a &= b;
        }
        r
    }
    fn iter(&self) -> impl Iterator<Item = u16> + '_ {
        (0..ROOM as u16).filter(|&v| self.contains(v))
    }
}

/// Global (`0`) and player (`1`) slots.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Live([Bits; 2]);

impl Live {
    fn union(&mut self, o: &Live) {
        self.0[0].union(&o.0[0]);
        self.0[1].union(&o.0[1]);
    }
    fn and(&self, o: &Live) -> Live {
        Live([self.0[0].and(&o.0[0]), self.0[1].and(&o.0[1])])
    }
}

const G: usize = 0;
const P: usize = 1;

/// Switches that turn off one of the hazards, for the mutation tests: a
/// pass with any of them on is unsound, and a test must say so.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Knobs {
    /// `Wait` and `Wait Until` end no stretch.
    pub ignore_waits: bool,
    /// Liveness does not go round a loop, and a value read in a loop may
    /// come from before it or the last pass.
    pub ignore_back_edges: bool,
    /// Conditions, re-evaluating actions and `Wait Until` read like any
    /// action.
    pub ignore_reevaluation: bool,
    /// Calls, `Start Rule` and the start of a rule end no stretch, and a
    /// read before any write is let through: as if no other rule or
    /// subroutine ran.
    pub ignore_other_rules: bool,
    /// Any player's variable counts as the event player's, in every rule:
    /// player variables as if there were one copy, like a global.
    pub event_player_global: bool,
    /// Only `Wait`, `Wait Until`, calls, `Start Rule` and `Loop` end a
    /// stretch: every other action trusted, read in game or not.
    pub trust_unread: bool,
    /// Loops with no wait in every pass trusted to run whole
    /// ([`TRUST_WAIT_FREE_LOOPS`]).
    pub trust_loops: bool,
    /// The actions of one of [`STUDY_GROUPS`] trusted as no yield.
    pub trust_group: Option<usize>,
    /// Not a hazard but a policy: only the compiler's own slots are
    /// candidates, never a variable the source declares
    /// ([`Program::declared`]).
    pub temps_only: bool,
}

/// Actions that read or write variables or steer the rule, and set off
/// nothing: never a yield (`Wait`, `Loop`, calls and `Start Rule` are not
/// here: they yield).
pub const CONTROL: &[&str] = &[
    "abort",
    "abort_if",
    "abort_if_condition_is_false",
    "abort_if_condition_is_true",
    "skip",
    "skip_if",
    "if",
    "else_if",
    "else",
    "end",
    "while",
    "for_global_var",
    "for_player_var",
    "break",
    "continue",
    "set_global_var",
    "set_global_var_at_index",
    "modify_global_var",
    "modify_global_var_at_index",
    "set_player_var",
    "set_player_var_at_index",
    "modify_player_var",
    "modify_player_var_at_index",
];

/// The E04 reading (Session 2's e04-interleave.ow, 2026-12-21, game build
/// 2.26.0.1 - 156318.1; sitting-2026-12-21 NOTES.md and shot
/// 8-e04-stage99.png): three rounds, one host, one bot, one build.
pub const E04: &str =
    "e04-interleave.ow (2026-12-21, build 2.26.0.1 - 156318.1; three rounds, one host, one bot)";

/// The p7-entity-facts reading behind the entries that cite it.
const P7: &str = "p7-entity-facts.ow E (2026-12-13; the bot's join and leave, a Text Count trigger): one trial, a rule waiting on e_armed throughout, the next action only";

/// The other actions that are no yield, and why. **Every action not here
/// nor in [`CONTROL`] is a yield**, a new catalog action included, until a
/// reading puts it here.
///
/// Two kinds of reason. A reading in game that a rule already waiting to
/// run did not run between the action and the next one, or an argument
/// that no rule condition or event can read anything the action changes
/// (no Workshop value reads a message, the objective description, the
/// Inspector's log or a played, not created, effect, and none of them is an
/// entity that `Last Created Entity`, `Last Text ID` or a count reads).
///
/// The readings and their limits:
/// * [`E04`]: three rounds, one host and one bot, one game build. Each row
///   read "0 0 1" for a rule on the action's own event or state and for a
///   rule already waiting to run. `Move Player To Team` (I11) was
///   inconclusive (the move probably did nothing) and stays a yield.
/// * [`P7`]: one trial, the next action only.
///
/// Both read only a short stretch after the action (E04 I4 reads 100
/// actions in a row): relying on them further along is an inference. A1
/// (verify/verify.ovr) is cited for nothing here: it watched only each
/// action's own event, which arrives a tick late anyway, with no rule
/// waiting. Effects other than `Create Effect`, beams, icons, in-world
/// texts, progress bars and every destroy were not read and are yields.
pub const NO_YIELD: &[(&str, &str)] = &[
    ("damage", "E04 I7: 0 0 1 | 0 0 1, the host as the source"),
    ("heal", "E04 I8: 0 0 1 | 0 0 1, the host as the source"),
    ("kill", "E04 I9: 0 0 1 | 0 0 1; also p7-entity-facts.ow E"),
    ("teleport", "E04 I6: 0 0 1 | 0 0 1"),
    ("respawn", "E04 I10: 0 0 1 | 0 0 1"),
    (
        "create_effect",
        "E04 I12 (Last Created Entity), I13 (Entity Count): 0 0 1 | 0 0 1",
    ),
    ("set_status", P7),
    ("create_dummy_bot", P7),
    ("destroy_dummy_bot", P7),
    ("create_hud_text", P7),
    (
        "big_message",
        "no value reads a message; it creates no entity",
    ),
    (
        "small_message",
        "no value reads a message; it creates no entity",
    ),
    (
        "play_effect",
        "no value reads a played effect; it creates no entity (Last Created Entity is unchanged)",
    ),
    (
        "set_objective_description",
        "no value reads the objective description",
    ),
    ("log_to_inspector", "no value reads the Inspector's log"),
];

/// Groups of yields that one planned reading could lift, for the study of
/// what each costs (`stats --json`): `(name, actions)`.
pub const STUDY_GROUPS: &[(&str, &[&str])] = &[
    ("e04_inconclusive", &["move_player_to_team"]),
    (
        "effects",
        &[
            "create_beam_effect",
            "create_icon",
            "destroy_effect",
            "destroy_all_effects",
            "destroy_icon",
            "destroy_all_icons",
        ],
    ),
    (
        "texts",
        &[
            "create_in_world_text",
            "create_progress_bar_hud_text",
            "create_progress_bar_in_world_text",
            "destroy_hud_text",
            "destroy_all_hud_text",
            "destroy_in_world_text",
            "destroy_all_in_world_text",
            "destroy_progress_bar_hud_text",
            "destroy_all_progress_bar_hud_text",
            "destroy_progress_bar_in_world_text",
            "destroy_all_progress_bar_in_world_text",
        ],
    ),
];

/// Whether a loop with no wait in every pass runs without another rule
/// between its passes or actions. E04 I3 read one wait-free loop of 300
/// turns ("0 0 1"; [`E04`]), which says nothing of longer loops, and no
/// loop's turns are bounded at compile time: so this stays false
/// (docs/qualification/plans/f1a-var-pool.md).
pub const TRUST_WAIT_FREE_LOOPS: bool = false;

/// Whether action `ident` may let another rule run before the next one.
#[must_use]
pub fn yields(ident: &str) -> bool {
    !CONTROL.contains(&ident) && !NO_YIELD.iter().any(|(n, _)| *n == ident)
}

/// One slot of the pool and the slots it took over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shared {
    /// The slot every member now uses (the lowest).
    pub slot: u16,
    /// Its name in the output: `_pool` and a number, so that the Inspector
    /// shows it as shared and no member's name stands for the others.
    pub name: String,
    /// Every slot that went into it, `slot` first, and their names before.
    pub members: Vec<(u16, Option<String>)>,
}

/// What the pool did to one program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Slots proved temporaries, global and player.
    pub candidates: [u32; 2],
    /// Slots that now hold more than one, global and player.
    pub shared: [Vec<Shared>; 2],
    /// For the study of what the pool's choices cost, with
    /// [`crate::Options::account`] (`stats --json`).
    pub study: Option<Study>,
}

/// Slots the pool would merge under other rules (global, player): what
/// each choice costs. Nothing here changes the output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Study {
    /// Only the compiler's own slots, never a declared variable.
    pub temps_only: [u32; 2],
    /// Every action but the waits, calls, `Start Rule` and `Loop` trusted
    /// as no yield, read in game or not.
    pub trusting_unread: [u32; 2],
    /// Loops with no wait in every pass trusted to run whole.
    pub trusting_loops: [u32; 2],
    /// Each of [`STUDY_GROUPS`] trusted as no yield, in their order.
    pub trusting_group: Vec<[u32; 2]>,
}

impl Report {
    /// Slots that no longer appear (their values moved into another).
    #[must_use]
    pub fn merged(&self, scope: usize) -> u32 {
        self.shared[scope]
            .iter()
            .map(|s| s.members.len() as u32 - 1)
            .sum()
    }
}

/// Runs the pool on `prog`: rewrites the slots and drops the names of the
/// slots no longer used.
pub fn run(prog: &mut Program) -> Report {
    run_with(prog, Knobs::default())
}

/// [`run`], and the [`Study`] of the other choices.
pub fn run_studied(prog: &mut Program) -> Report {
    let merged = |k: Knobs| {
        let r = plan(prog, k);
        [r.merged(G), r.merged(P)]
    };
    let study = Study {
        temps_only: merged(Knobs {
            temps_only: true,
            ..Knobs::default()
        }),
        trusting_unread: merged(Knobs {
            trust_unread: true,
            ..Knobs::default()
        }),
        trusting_loops: merged(Knobs {
            trust_loops: true,
            ..Knobs::default()
        }),
        trusting_group: (0..STUDY_GROUPS.len())
            .map(|g| {
                merged(Knobs {
                    trust_group: Some(g),
                    ..Knobs::default()
                })
            })
            .collect(),
    };
    let mut r = run(prog);
    r.study = Some(study);
    r
}

pub(crate) fn run_with(prog: &mut Program, k: Knobs) -> Report {
    let mut plan = plan(prog, k);
    apply(prog, &mut plan);
    plan
}

/// `_poolN`, the first `N` from `next` that no name in `names` has.
fn pool_name(names: &[Option<String>], next: &mut u32) -> String {
    loop {
        let n = format!("_pool{next}");
        *next += 1;
        if !names.iter().flatten().any(|x| *x == n) {
            return n;
        }
    }
}

/// The analysis of one program: which slots go where.
pub(crate) fn plan(prog: &Program, k: Knobs) -> Report {
    let mut a = Analysis::new(prog, k);
    a.prescan();
    a.liveness();
    a.colour()
}

/// Rewrites `prog` as `plan` says, and names the shared slots.
fn apply(prog: &mut Program, plan: &mut Report) {
    let mut to: [BTreeMap<u16, u16>; 2] = Default::default();
    for (s, list) in plan.shared.iter().enumerate() {
        for sh in list {
            for &(m, _) in &sh.members[1..] {
                to[s].insert(m, sh.slot);
            }
        }
    }
    if to[G].is_empty() && to[P].is_empty() {
        return;
    }
    let map = |s: usize, v: &mut overrust_workshop::ir::VarIdx| {
        if let Some(&n) = to[s].get(&v.0) {
            v.0 = n;
        }
    };
    for e in &mut prog.exprs {
        match e {
            Expr::Global(v) | Expr::VarRef(VarScope::Global, v) => map(G, v),
            Expr::Player(_, v) | Expr::VarRef(VarScope::Player, v) => map(P, v),
            _ => {}
        }
    }
    // `For` counters and pinned slots are never candidates: nothing else
    // names a slot.
    for (s, names) in [(G, &mut prog.global_names), (P, &mut prog.player_names)] {
        for &m in to[s].keys() {
            if let Some(n) = names.get_mut(usize::from(m)) {
                *n = None;
            }
        }
        let mut next = 0;
        for sh in &mut plan.shared[s] {
            sh.name = pool_name(names, &mut next);
            let i = usize::from(sh.slot);
            if names.len() <= i {
                names.resize(i + 1, None);
            }
            names[i] = Some(sh.name.clone());
        }
    }
}

struct Analysis<'p> {
    p: &'p Program,
    k: Knobs,
    /// Slots that are not candidates.
    bad: Live,
    /// Slots named anywhere.
    seen: Live,
    /// Pairs of candidates live at once, per scope.
    clash: [BTreeMap<u16, Bits>; 2],
    /// Per rule (by index): may run with no event player, is a `left`
    /// rule's, or a subroutine any such reaches.
    no_player: Vec<bool>,
    left: Vec<bool>,
    /// Loops being scanned: (live after the loop, live at its head).
    loops: Vec<(Live, Live)>,
    sp: &'static Special,
}

impl<'p> Analysis<'p> {
    fn new(p: &'p Program, k: Knobs) -> Self {
        Analysis {
            p,
            k,
            bad: Live::default(),
            seen: Live::default(),
            clash: Default::default(),
            no_player: vec![false; p.rules.len()],
            left: vec![false; p.rules.len()],
            loops: Vec::new(),
            sp: Special::get(),
        }
    }

    fn is_event_player(&self, e: ExprId) -> bool {
        matches!(self.p.expr(e), Expr::Value(v, a) if *v == self.sp.event_player && a.is_empty())
    }

    /// Every slot `e` names, into `into`.
    fn names(&self, e: ExprId, into: &mut Live) {
        match self.p.expr(e) {
            Expr::Global(v) | Expr::VarRef(VarScope::Global, v) => {
                into.0[G].insert(v.0);
            }
            Expr::VarRef(VarScope::Player, v) => {
                into.0[P].insert(v.0);
            }
            Expr::Player(pl, v) => {
                into.0[P].insert(v.0);
                self.names(*pl, into);
            }
            Expr::Value(_, args) => args.iter().for_each(|&a| self.names(a, into)),
            Expr::Num(_) | Expr::Literal(..) | Expr::Text(_) | Expr::SubRef(_) => {}
        }
    }

    fn names_in(&self, body: &[Stmt], into: &mut Live) {
        for s in body {
            match s {
                Stmt::Action { args, .. } => args.iter().for_each(|&a| self.names(a, into)),
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    self.names(*cond, into);
                    self.names_in(then, into);
                    for (c, b) in elifs {
                        self.names(*c, into);
                        self.names_in(b, into);
                    }
                    if let Some(b) = els {
                        self.names_in(b, into);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    self.names(*cond, into);
                    self.names_in(body, into);
                }
                Stmt::For {
                    player,
                    var,
                    start,
                    stop,
                    step,
                    body,
                    ..
                } => {
                    into.0[usize::from(player.is_some())].insert(var.0);
                    for e in [player.as_ref(), Some(start), Some(stop), Some(step)]
                        .into_iter()
                        .flatten()
                    {
                        self.names(*e, into);
                    }
                    self.names_in(body, into);
                }
            }
        }
    }

    /// The subroutines `body` calls or starts.
    fn callees(&self, body: &[Stmt], out: &mut Vec<SubIdx>) {
        for s in body {
            match s {
                Stmt::Action { id, args, .. } => {
                    if *id == self.sp.call_subroutine || *id == self.sp.start_rule {
                        for &a in args.iter() {
                            if let Expr::SubRef(x) = self.p.expr(a) {
                                out.push(*x);
                            }
                        }
                    }
                }
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    self.callees(then, out);
                    elifs.iter().for_each(|(_, b)| self.callees(b, out));
                    if let Some(b) = els {
                        self.callees(b, out);
                    }
                }
                Stmt::While { body, .. } | Stmt::For { body, .. } => self.callees(body, out),
            }
        }
    }

    /// Marks what the analysis cannot follow, before liveness: names in
    /// disabled code, in conditions, re-evaluated or bare; `For` counters;
    /// pinned slots; player variables where there may be no event player;
    /// everything a `left` rule reaches.
    fn prescan(&mut self) {
        let p = self.p;
        let cat = catalog();
        // Which subroutine is which rule.
        let mut sub_rule: BTreeMap<u8, usize> = BTreeMap::new();
        for (i, r) in p.rules.iter().enumerate() {
            if let EventHeader::Subroutine(s) = &r.event {
                sub_rule.insert(s.0, i);
            }
        }
        // Rules with no event player, `left` rules, and what they reach.
        let mut seeds_np = Vec::new();
        let mut seeds_left = Vec::new();
        for (i, r) in p.rules.iter().enumerate() {
            match &r.event {
                EventHeader::Global(_) => seeds_np.push(i),
                EventHeader::Player { event, .. } => {
                    if cat.event(*event).ident == crate::lower::LEFT_EVENT {
                        seeds_left.push(i);
                    }
                }
                EventHeader::Subroutine(_) => {}
            }
        }
        let reach = |seeds: Vec<usize>, mark: &mut Vec<bool>| {
            let mut stack = seeds;
            while let Some(i) = stack.pop() {
                if std::mem::replace(&mut mark[i], true) {
                    continue;
                }
                let mut cs = Vec::new();
                self.callees(&p.rules[i].actions, &mut cs);
                stack.extend(cs.iter().filter_map(|c| sub_rule.get(&c.0).copied()));
            }
        };
        let mut np = vec![false; p.rules.len()];
        reach(seeds_np, &mut np);
        let mut left = vec![false; p.rules.len()];
        reach(seeds_left, &mut left);
        self.no_player = np;
        self.left = left;

        let mut bad = Live::default();
        let mut seen = Live::default();
        for (i, r) in p.rules.iter().enumerate() {
            let mut all = Live::default();
            r.conditions.iter().for_each(|&c| self.names(c, &mut all));
            self.names_in(&r.actions, &mut all);
            seen.union(&all);
            if r.disabled || self.left[i] {
                bad.union(&all);
                continue;
            }
            if self.no_player[i] && !self.k.event_player_global {
                bad.0[P].union(&all.0[P]);
            }
            if !self.k.ignore_reevaluation {
                let mut c = Live::default();
                r.conditions.iter().for_each(|&e| self.names(e, &mut c));
                bad.union(&c);
            }
            self.prescan_body(&r.actions, &mut bad);
            if Self::uncontrolled(&r.actions, self.sp, false) {
                bad.union(&all);
            }
        }
        for rd in &p.reading.rules {
            let mut all = Live::default();
            rd.disabled_conditions
                .iter()
                .for_each(|&c| self.names(c, &mut all));
            self.names_in(&rd.lost, &mut all);
            seen.union(&all);
            bad.union(&all);
        }
        for (s, list) in p.pinned.iter().enumerate() {
            for &v in list {
                bad.0[s].insert(v);
            }
        }
        if self.k.temps_only {
            for (s, list) in p.declared.iter().enumerate() {
                for &v in list {
                    bad.0[s].insert(v);
                }
            }
        }
        self.bad = bad;
        self.seen = seen;
    }

    /// Whether `body` has a jump the structured analysis cannot follow:
    /// `Skip`, `Skip If`, a raw `If`/`While`/`For`/`End` action, or a
    /// `Break` or `Continue` outside a loop.
    fn uncontrolled(body: &[Stmt], sp: &Special, in_loop: bool) -> bool {
        body.iter().any(|s| match s {
            Stmt::Action { id, .. } if !in_loop && (*id == sp.r#break || *id == sp.r#continue) => {
                true
            }
            Stmt::Action { id, .. } => [
                sp.skip,
                sp.skip_if,
                sp.r#if,
                sp.else_if,
                sp.r#else,
                sp.end,
                sp.r#while,
                sp.for_global_var,
                sp.for_player_var,
            ]
            .contains(id),
            Stmt::If {
                then, elifs, els, ..
            } => {
                Self::uncontrolled(then, sp, in_loop)
                    || elifs
                        .iter()
                        .any(|(_, b)| Self::uncontrolled(b, sp, in_loop))
                    || els
                        .as_ref()
                        .is_some_and(|b| Self::uncontrolled(b, sp, in_loop))
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => Self::uncontrolled(body, sp, true),
        })
    }

    /// The per-action part of [`Self::prescan`].
    fn prescan_body(&self, body: &[Stmt], bad: &mut Live) {
        for s in body {
            match s {
                Stmt::Action {
                    disabled: true,
                    args,
                    ..
                } => {
                    args.iter().for_each(|&a| self.names(a, bad));
                }
                Stmt::Action { id, args, .. } => {
                    let f = catalog().action(*id);
                    let reeval = f.reevaluates() || f.ident == "wait_until";
                    if reeval && !self.k.ignore_reevaluation {
                        args.iter().for_each(|&a| self.names(a, bad));
                    }
                    // A variable name passed to anything but the set and
                    // modify actions' first slot.
                    let target = self.target_arg(*id);
                    for (i, &a) in args.iter().enumerate() {
                        if Some(i) == target {
                            continue;
                        }
                        self.bare(a, bad);
                    }
                }
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    self.prescan_body(then, bad);
                    elifs.iter().for_each(|(_, b)| self.prescan_body(b, bad));
                    if let Some(b) = els {
                        self.prescan_body(b, bad);
                    }
                }
                Stmt::While { body, .. } => {
                    self.wait_free(s, body, bad);
                    self.prescan_body(body, bad);
                }
                Stmt::For {
                    player, var, body, ..
                } => {
                    bad.0[usize::from(player.is_some())].insert(var.0);
                    self.wait_free(s, body, bad);
                    self.prescan_body(body, bad);
                }
            }
        }
    }

    /// Refuses everything loop `s` names unless it waits in every pass (an
    /// enabled `Wait` or `Wait Until` directly in `body`), while
    /// [`TRUST_WAIT_FREE_LOOPS`] is false.
    fn wait_free(&self, s: &Stmt, body: &[Stmt], bad: &mut Live) {
        if TRUST_WAIT_FREE_LOOPS || self.k.trust_loops {
            return;
        }
        let waits = body.iter().any(|b| {
            matches!(b, Stmt::Action { id, disabled: false, .. }
                if *id == self.sp.wait || catalog().action(*id).ident == "wait_until")
        });
        if !waits {
            self.names_in(std::slice::from_ref(s), bad);
        }
    }

    /// The argument of action `id` that names the variable it writes.
    fn target_arg(&self, id: overrust_catalog::ActionId) -> Option<usize> {
        let sp = self.sp;
        if [
            sp.set_global_var,
            sp.modify_global_var,
            sp.set_global_var_at_index,
            sp.modify_global_var_at_index,
        ]
        .contains(&id)
        {
            Some(0)
        } else if [
            sp.set_player_var,
            sp.modify_player_var,
            sp.set_player_var_at_index,
            sp.modify_player_var_at_index,
        ]
        .contains(&id)
        {
            Some(1)
        } else {
            None
        }
    }

    /// Bare variable names (`VarRef`) in `e`, and player variables read on
    /// another player than the event player.
    fn bare(&self, e: ExprId, bad: &mut Live) {
        match self.p.expr(e) {
            Expr::VarRef(s, v) => {
                bad.0[usize::from(*s == VarScope::Player)].insert(v.0);
            }
            Expr::Player(pl, v) => {
                if !self.is_event_player(*pl) && !self.k.event_player_global {
                    bad.0[P].insert(v.0);
                }
                self.bare(*pl, bad);
            }
            Expr::Value(_, args) => args.iter().for_each(|&a| self.bare(a, bad)),
            _ => {}
        }
    }

    /// The slots `e` reads (as liveness sees them).
    fn uses(&self, e: ExprId, into: &mut Live) {
        self.names(e, into);
    }

    /// Liveness of every unit; fills `bad` and `clash`.
    fn liveness(&mut self) {
        let p = self.p;
        for (i, r) in p.rules.iter().enumerate() {
            if r.disabled || self.left[i] {
                continue;
            }
            self.loops.clear();
            let entry = self.block(&r.actions, Live::default());
            if !self.k.ignore_other_rules {
                self.bad.union(&entry);
            }
        }
    }

    /// Marks the live slots `live` as refused.
    fn refuse(&mut self, live: &Live) {
        self.bad.union(live);
    }

    /// Notes that `v` (scope `s`) is written while `live` is live.
    fn write(&mut self, s: usize, v: u16, live: &Live) {
        let mut others = live.0[s];
        others.remove(v);
        let e = self.clash[s].entry(v).or_default();
        e.union(&others);
        for o in others.iter() {
            self.clash[s].entry(o).or_default().insert(v);
        }
    }

    /// Live-in of `body` given live-out `out`.
    fn block(&mut self, body: &[Stmt], out: Live) -> Live {
        let mut live = out;
        for s in body.iter().rev() {
            live = self.stmt(s, live);
        }
        live
    }

    fn stmt(&mut self, s: &Stmt, out: Live) -> Live {
        match s {
            Stmt::Action { disabled: true, .. } => out,
            Stmt::Action { id, args, .. } => self.action(*id, args, out),
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                let mut live = match els {
                    Some(b) => self.block(b, out),
                    None => out,
                };
                for (c, b) in elifs.iter().rev() {
                    let bl = self.block(b, out);
                    live.union(&bl);
                    self.uses(*c, &mut live);
                }
                let t = self.block(then, out);
                live.union(&t);
                self.uses(*cond, &mut live);
                live
            }
            Stmt::While { cond, body, .. } => {
                let mut head_reads = Live::default();
                self.uses(*cond, &mut head_reads);
                self.looped(body, out, head_reads, None)
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                let mut head_reads = Live::default();
                self.uses(*stop, &mut head_reads);
                self.uses(*step, &mut head_reads);
                if let Some(pl) = player {
                    self.uses(*pl, &mut head_reads);
                }
                let mut first = Live::default();
                self.uses(*start, &mut first);
                self.looped(body, out, head_reads, Some(first))
            }
        }
    }

    /// A loop whose head reads `head_reads` (each pass) and, for a `For`,
    /// `first` once before. Returns its live-in.
    fn looped(&mut self, body: &[Stmt], out: Live, head_reads: Live, first: Option<Live>) -> Live {
        let mut head = head_reads;
        head.union(&out);
        if self.k.ignore_back_edges {
            // The mutant: a pass ends where the loop does.
            self.loops.push((out, out));
            let b = self.block(body, out);
            self.loops.pop();
            head.union(&b);
            if let Some(f) = first {
                head.union(&f);
            }
            return head;
        }
        loop {
            self.loops.push((out, head));
            let b = self.block(body, head);
            self.loops.pop();
            let mut next = head_reads;
            next.union(&out);
            next.union(&b);
            if next == head {
                break;
            }
            head = next;
        }
        // What the loop reads may not be live at its head.
        let mut read = head_reads;
        self.names_in(body, &mut read);
        self.refuse(&head.and(&read));
        let mut live = head;
        if let Some(f) = first {
            live.union(&f);
        }
        live
    }

    fn action(&mut self, id: overrust_catalog::ActionId, args: &[ExprId], out: Live) -> Live {
        let sp = self.sp;
        let f = catalog().action(id);
        let wait = id == sp.wait || f.ident == "wait_until";
        let other = [sp.call_subroutine, sp.start_rule, sp.r#loop, sp.loop_if].contains(&id);
        // What follows the action.
        let mut after = out;
        if id == sp.r#loop || id == sp.abort {
            // Back to the start, where nothing may be live, or the end.
            after = Live::default();
        } else if (id == sp.r#break || id == sp.r#continue)
            && let Some(&(exit, head)) = self.loops.last()
        {
            // Outside a loop the body was refused whole (`uncontrolled`).
            after = if id == sp.r#break { exit } else { head };
        }
        let trusted = self.k.trust_unread
            || self
                .k
                .trust_group
                .is_some_and(|g| STUDY_GROUPS[g].1.contains(&f.ident));
        let unproven = !trusted && !wait && !other && yields(f.ident);
        if (wait && !self.k.ignore_waits) || (other && !self.k.ignore_other_rules) || unproven {
            self.refuse(&after);
        }
        let mut live = after;
        let set_g = id == sp.set_global_var;
        let set_p = id == sp.set_player_var;
        let part_g = [
            sp.modify_global_var,
            sp.set_global_var_at_index,
            sp.modify_global_var_at_index,
        ]
        .contains(&id);
        let part_p = [
            sp.modify_player_var,
            sp.set_player_var_at_index,
            sp.modify_player_var_at_index,
        ]
        .contains(&id);
        let var_of = |e: ExprId| match self.p.expr(e) {
            Expr::VarRef(_, v) => Some(v.0),
            _ => None,
        };
        let mut reads = Live::default();
        if set_g || part_g {
            if let Some(v) = var_of(args[0]) {
                self.write(G, v, &after);
                live.0[G].remove(v);
                if part_g {
                    reads.0[G].insert(v);
                }
            }
            args[1..].iter().for_each(|&a| self.uses(a, &mut reads));
        } else if set_p || part_p {
            if let Some(v) = var_of(args[1]) {
                if self.is_event_player(args[0]) || self.k.event_player_global {
                    self.write(P, v, &after);
                    live.0[P].remove(v);
                } else {
                    self.bad.0[P].insert(v);
                }
                if part_p {
                    reads.0[P].insert(v);
                }
            }
            self.uses(args[0], &mut reads);
            args[2..].iter().for_each(|&a| self.uses(a, &mut reads));
        } else {
            args.iter().for_each(|&a| self.uses(a, &mut reads));
        }
        live.union(&reads);
        live
    }

    /// Groups the candidates that never clash.
    fn colour(&self) -> Report {
        let mut r = Report::default();
        for (s, names) in [(G, &self.p.global_names), (P, &self.p.player_names)] {
            let mut cand = self.seen.0[s];
            cand.minus(&self.bad.0[s]);
            let list: Vec<u16> = cand.iter().collect();
            r.candidates[s] = list.len() as u32;
            // Greedy, lowest slot first.
            let mut groups: Vec<Vec<u16>> = Vec::new();
            for &v in &list {
                let clash = self.clash[s].get(&v).copied().unwrap_or_default();
                match groups
                    .iter_mut()
                    .find(|m| m.iter().all(|&x| !clash.contains(x)))
                {
                    Some(m) => m.push(v),
                    None => groups.push(vec![v]),
                }
            }
            for m in groups.into_iter().filter(|m| m.len() > 1) {
                let name = |v: u16| names.get(usize::from(v)).cloned().flatten();
                r.shared[s].push(Shared {
                    slot: m[0],
                    name: String::new(),
                    members: m.iter().map(|&v| (v, name(v))).collect(),
                });
            }
        }
        r
    }
}
