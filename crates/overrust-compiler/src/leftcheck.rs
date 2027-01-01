//! What a `left` rule runs, checked on the finished program: whatever way
//! a subroutine is reached, nothing it runs may rest on the variables of
//! the player who left, which read 0 and lose every write (in game,
//! 2026-12-13, facts pastes P8 and P9).
//!
//! * A variable the compiler made there is its own mistake: E0505, so a
//!   wrong program is never emitted.
//! * A variable the program declared is W0113. The lowerer warns where the
//!   source names it on the event player; this finds the rest, such as
//!   those of a local or parameter that only ever holds the event player
//!   (`let p = event_player(); p.kills`), and those in subroutines.
//!
//! A global rule has no event player either. The one way a compiler-made
//! variable gets there is `#[subroutine(player)]`, which is the program's
//! to change: E0504 ([`global_rules`]). What a subroutine reads or writes
//! of the event player itself is W0115 there: a warning, since one
//! subroutine may serve both kinds of rule and test for a player first.

mod fresh;
mod reads;

pub use reads::{CODE as EVENT_READS, Source, event_reads};

use crate::lower::{LEFT_EVENT, Lowered, VIRTUAL_BASE};
use crate::opt::contains_wait;
use fresh::Fresh;
use overrust_catalog::catalog;
use overrust_syntax::{Diagnostic, Diagnostics, Interner, Severity, Span};
use overrust_workshop::Special;
use overrust_workshop::check::is_event_value;
use overrust_workshop::graph::Memo;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Rule, Stmt, SubIdx, VarIdx, VarScope};
use reads::{Lost, jumps, outermost, player_locals};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

pub const LEAVER_NOTE: &str = "the game clears a leaver's player variables before the rule runs (measured in game, 2026-12-13)";
pub const LEAVER_HELP: &str = "keep what the rule needs in a global variable, such as an array of players and one of their values";

/// The message of W0113 for variable `n`.
pub fn message(n: &str) -> String {
    format!(
        "`{n}` of the player who left is gone in a `left` rule: it reads 0, and a write to it is lost"
    )
}

/// Runs both checks, before variables are allocated (a compiler-made one
/// is still told from a declared one by its index).
pub fn run(l: &Lowered, int: &Interner, diags: &mut Diagnostics) {
    let left = catalog().event_by_ident(LEFT_EVENT);
    let mut todo: Vec<&Rule> = (l.rules.iter())
        .filter(|r| matches!(&r.event, EventHeader::Player { event, .. } if Some(*event) == left))
        .collect();
    let mut reached: HashSet<SubIdx> = HashSet::new();
    let held = if todo.is_empty() {
        HashSet::new()
    } else {
        holders(l)
    };
    let none = HashSet::new();
    while let Some(rule) = todo.pop() {
        let mut uses = Uses::new(&held, &none);
        for &c in &rule.conditions {
            uses.expr(l, c, rule.origin);
        }
        uses.stmts(l, &rule.actions, rule.origin);
        for (s, _) in uses.subs {
            if reached.insert(s) {
                todo.extend((l.rules.iter()).filter(|r| r.event == EventHeader::Subroutine(s)));
            }
        }
        if !uses.made.is_empty() {
            diags.push(
                Diagnostic::error(
                    "E0505",
                    format!("internal error: `{}` runs in a `left` rule and keeps a value on the player who left", rule.name),
                    rule.origin.unwrap_or(Span::DUMMY),
                )
                .with_note("a player who has left has no player variables: the value would read 0 in game")
                .with_help("please report this; until it is fixed, call the subroutine directly by its name in the `left` rule"),
            );
        }
        for (v, at) in uses.declared {
            let Some(info) = l.players.iter().find(|p| p.idx == v) else {
                continue;
            };
            warn(int.resolve(info.name), at, rule.origin, diags);
        }
    }
}

/// Most global rules, or values, a message names.
const NAMED: usize = 4;

/// E0504 for each subroutine a global rule runs, directly or not, that
/// keeps a parameter, its result or a local on the event player. What the
/// optimiser took away is not kept, so a build that is only looked at
/// (`unshipped`: `explain`'s baselines, `simulate --no-opt`) may keep what
/// the real one does not: there it is a warning.
///
/// Gives what [`event_reads`] needs to say the rest.
pub fn global_rules(l: &Lowered, opts: &crate::Options, diags: &mut Diagnostics) -> GlobalRules {
    let bodies = bodies(l);
    let kept = run_by_global(l, &bodies, |i| &bodies[i].owners, |_| true);
    let mut refused = HashSet::new();
    for (owner, by) in kept {
        refused.insert(l.owners[&owner].1);
        let mut d = no_event_player(l, owner, &by);
        if opts.unshipped {
            d.severity = Severity::Warning;
        }
        if opts.unshipped || !opts.optimize || !opts.passes.off().is_empty() {
            d = d.with_note("this build leaves optimisations out, so more locals have a variable: `overrust check` without `--no-opt` says whether the normal build keeps them too");
        }
        diags.push(d);
    }
    GlobalRules { bodies, refused }
}

/// What [`global_rules`] found.
pub struct GlobalRules {
    bodies: Vec<Body>,
    /// Where the subroutines are that have E0504.
    refused: HashSet<Span>,
}

/// What a global rule must know of a rule it may run.
struct Body {
    /// The owners in the source of the compiler-made variables it keeps on
    /// a player.
    owners: Vec<u32>,
    /// What it uses of a player event, each with its first statement.
    lost: Vec<(Lost, Option<Span>)>,
    /// It names something of a player event, whether a test guards it or not.
    names: bool,
    /// The subroutines it runs, and whether it does with no event player.
    subs: Vec<(SubIdx, bool)>,
}

/// The [`Body`] of each rule of `l`.
fn bodies(l: &Lowered) -> Vec<Body> {
    let locals = player_locals(l);
    l.rules.iter().map(|r| body(l, r, &locals)).collect()
}

/// The [`Body`] of `r`. Disabled actions do nothing and are left out.
fn body(l: &Lowered, r: &Rule, locals: &HashSet<VarIdx>) -> Body {
    let held = HashSet::new();
    let mut uses = Uses::new(&held, locals);
    uses.skip_disabled = true;
    uses.jumps = jumps(&r.actions);
    for &c in &r.conditions {
        uses.expr(l, c, r.origin);
    }
    uses.stmts(l, &r.actions, r.origin);
    // The stack of a recursion has no owner in the source; its
    // subroutine is found by what it saves there.
    let mut owners: Vec<u32> = (uses.made.iter())
        .filter_map(|v| l.locals.get(usize::from(v.0 - VIRTUAL_BASE)))
        .map(|l| l.owner)
        .filter(|o| l.owners.contains_key(o))
        .collect();
    owners.sort_unstable();
    owners.dedup();
    Body {
        owners,
        lost: uses.lost,
        names: uses.names,
        subs: uses.subs,
    }
}

/// What `of` gives for each rule an enabled global rule runs, itself
/// included, in the order found, each with those global rules. A call is
/// followed if `follow` says so of its mark in [`Body::subs`].
fn run_by_global<'l, 'k, K: Copy + Eq + Hash + 'k>(
    l: &'l Lowered,
    bodies: &[Body],
    of: impl Fn(usize) -> &'k [K],
    follow: impl Fn(bool) -> bool,
) -> Vec<(K, Vec<&'l Rule>)> {
    let mut runs: HashMap<SubIdx, Vec<usize>> = HashMap::new();
    for (i, r) in l.rules.iter().enumerate() {
        if let (EventHeader::Subroutine(s), false) = (&r.event, r.disabled) {
            runs.entry(*s).or_default().push(i);
        }
    }
    let mut found: Vec<(K, Vec<&Rule>)> = Vec::new();
    let mut place: HashMap<K, usize> = HashMap::new();
    for (i, rule) in l.rules.iter().enumerate() {
        if rule.disabled || !matches!(rule.event, EventHeader::Global(_)) {
            continue;
        }
        let mut reached: HashSet<usize> = HashSet::from([i]);
        let mut todo = vec![i];
        while let Some(at) = todo.pop() {
            for &k in of(at) {
                let p = *place.entry(k).or_insert_with(|| {
                    found.push((k, Vec::new()));
                    found.len() - 1
                });
                let by = &mut found[p].1;
                if !by.last().is_some_and(|r| std::ptr::eq(*r, rule)) {
                    by.push(rule);
                }
            }
            let next = (bodies[at].subs.iter()).filter(|(_, open)| follow(*open));
            for next in next.filter_map(|(s, _)| runs.get(s)).flatten() {
                if reached.insert(*next) {
                    todo.push(*next);
                }
            }
        }
    }
    found
}

/// `names` as words, at most [`NAMED`] of them: "x", "x and y",
/// "x, y and 3 more".
fn listed(names: &[String]) -> String {
    let mut most: Vec<String> = names.iter().take(NAMED).cloned().collect();
    if names.len() > NAMED {
        most.push(format!("{} more", names.len() - NAMED));
    }
    match &most[..] {
        [most @ .., last] if !most.is_empty() => format!("{} and {last}", most.join(", ")),
        _ => most.concat(),
    }
}

/// That the global rules `by` run it, for a message.
fn run_by(by: &[&Rule]) -> String {
    let rules: Vec<String> = by.iter().map(|r| format!("\"{}\"", r.name)).collect();
    match by {
        [_] => format!(
            "the global rule {} runs it: it has no event player",
            listed(&rules)
        ),
        _ => format!(
            "the global rules {} run it: they have no event player",
            listed(&rules)
        ),
    }
}

/// `d`, pointing at the first of the global rules `by` too.
fn at_rules(mut d: Diagnostic, by: &[&Rule]) -> Diagnostic {
    for at in by.iter().take(NAMED).filter_map(|r| r.origin) {
        d = d.with_secondary(
            at,
            "this rule runs it, directly or through another subroutine",
        );
    }
    d
}

/// E0504 for the subroutine `owner`, which the global rules `by` run.
fn no_event_player(l: &Lowered, owner: u32, by: &[&Rule]) -> Diagnostic {
    let (name, span) = &l.owners[&owner];
    let name = name.strip_prefix("fn ").unwrap_or(name);
    let d = Diagnostic::error(
        "E0504",
        format!("`{name}` keeps its values on the event player, and {}", run_by(by)),
        *span,
    )
    .with_note("`#[subroutine(player)]` keeps parameters, the result and locals in player variables: with no player they would read 0")
    .with_help("write `#[subroutine]`, which keeps them in global variables when a global rule runs it, or run it from player rules only");
    at_rules(d, by)
}

/// W0113 for `name`, unless the lowerer said it of this rule (a struct
/// variable by its own name, not its field's).
fn warn(name: &str, at: Option<Span>, rule: Option<Span>, diags: &mut Diagnostics) {
    let within = |d: &Diagnostic| rule.is_some_and(|r| r.lo <= d.span.lo && d.span.hi <= r.hi);
    let said = (diags.list.iter())
        .filter(|d| d.code == "W0113" && within(d))
        .filter_map(|d| d.message.split('`').nth(1))
        .any(|n| name == n || name.strip_prefix(n).is_some_and(|r| r.starts_with('_')));
    if !said {
        let span = at.or(rule).unwrap_or(Span::DUMMY);
        diags.push(
            Diagnostic::warning("W0113", message(name), span)
                .with_note(LEAVER_NOTE)
                .with_help(LEAVER_HELP),
        );
    }
}

/// Whether `e` is `Event Player`.
fn is_event_player(l: &Lowered, e: ExprId) -> bool {
    matches!(l.b.prog.expr(e), Expr::Value(f, a)
        if *f == Special::get().event_player && a.is_empty())
}

/// The compiler-made global variables (locals, parameters) that only ever
/// hold the event player: every write sets one to `Event Player` or to
/// another of them.
fn holders(l: &Lowered) -> HashSet<VarIdx> {
    let mut sets: Vec<(VarIdx, Option<ExprId>)> = Vec::new();
    for r in &l.rules {
        writes(l, &r.actions, &mut sets);
    }
    let mut held: HashSet<VarIdx> = (sets.iter().map(|s| s.0))
        .filter(|v| v.0 >= VIRTUAL_BASE)
        .collect();
    loop {
        let before = held.len();
        for &(v, value) in &sets {
            let player = value.is_some_and(|e| {
                is_event_player(l, e)
                    || matches!(l.b.prog.expr(e), Expr::Global(w) if held.contains(w))
            });
            if !player {
                held.remove(&v);
            }
        }
        if held.len() == before {
            return held;
        }
    }
}

/// The writes of global variables in `list`: the value of a plain `Set`,
/// `None` for any other.
fn writes(l: &Lowered, list: &[Stmt], out: &mut Vec<(VarIdx, Option<ExprId>)>) {
    for s in list {
        match s {
            Stmt::Action { id, args, .. } => {
                for (i, &a) in args.iter().enumerate() {
                    if let Expr::VarRef(VarScope::Global, v) = l.b.prog.expr(a) {
                        let set = *id == Special::get().set_global_var && i == 0;
                        out.push((*v, args.get(1).copied().filter(|_| set)));
                    }
                }
            }
            Stmt::If {
                then, elifs, els, ..
            } => {
                writes(l, then, out);
                for (_, b) in elifs {
                    writes(l, b, out);
                }
                writes(l, els.as_deref().unwrap_or_default(), out);
            }
            Stmt::While { body, .. } => writes(l, body, out),
            Stmt::For {
                player, var, body, ..
            } => {
                if player.is_none() {
                    out.push((*var, None));
                }
                writes(l, body, out);
            }
        }
    }
}

/// What one rule does with player variables, and the subroutines it runs.
struct Uses<'h> {
    /// Variables that hold the event player ([`holders`]).
    held: &'h HashSet<VarIdx>,
    /// The compiler-made variables it keeps on a player, as often as it
    /// uses them.
    made: Vec<VarIdx>,
    /// Declared variables of `Event Player`, each with the first statement
    /// that uses it.
    declared: Vec<(VarIdx, Option<Span>)>,
    /// The subroutines it runs, and whether it does with no event player.
    subs: Vec<(SubIdx, bool)>,
    /// Disabled actions, which do nothing, are not looked at.
    skip_disabled: bool,
    /// What it uses of a player event where that may run with no event
    /// player, each with the first statement of the body that does (a call,
    /// where an inlined function does).
    lost: Vec<(Lost, Option<Span>)>,
    /// [`Body::names`].
    names: bool,
    /// The statement of the body looked at.
    here: Option<Span>,
    /// What is looked at never runs with no event player: a test for one
    /// is around it.
    guarded: bool,
    /// Tests are not followed ([`jumps`]).
    jumps: bool,
    /// The locals that stand for the event player ([`player_locals`]).
    locals: &'h HashSet<VarIdx>,
    /// Those of them this run has set since its last wait.
    fresh: Fresh,
    /// [`Uses::alone`] of each `And`, `Or` and `Not` asked for, with the
    /// [`Fresh::version`] it is for: a chain asks for its parts again.
    known: HashMap<ExprId, (u32, Option<bool>)>,
}

impl<'h> Uses<'h> {
    fn new(held: &'h HashSet<VarIdx>, locals: &'h HashSet<VarIdx>) -> Self {
        Uses {
            held,
            made: Vec::new(),
            declared: Vec::new(),
            subs: Vec::new(),
            skip_disabled: false,
            lost: Vec::new(),
            names: false,
            here: None,
            guarded: false,
            jumps: false,
            locals,
            fresh: Fresh::default(),
            known: HashMap::new(),
        }
    }

    /// The use of variable `v` of `player`: a write, or a read if
    /// `guarded` is given (whether a test for a player is around it).
    fn var(
        &mut self,
        l: &Lowered,
        player: ExprId,
        v: VarIdx,
        at: Option<Span>,
        read: Option<bool>,
    ) {
        let own = is_event_player(l, player)
            || matches!(l.b.prog.expr(player), Expr::Global(g) if self.held.contains(g));
        if v.0 >= VIRTUAL_BASE {
            self.made.push(v);
        } else if own && !self.declared.iter().any(|d| d.0 == v) {
            self.declared.push((v, at));
        }
        if v.0 >= VIRTUAL_BASE || !self.is_player(l, player) {
            return;
        }
        self.names = true;
        if !read.unwrap_or(self.guarded) {
            let what = if read.is_some() {
                Lost::Read
            } else {
                Lost::Write
            };
            self.lose(what(v));
        }
    }

    fn expr(&mut self, l: &Lowered, e: ExprId, at: Option<Span>) {
        let sp = Special::get();
        // Each with whether a test for a player is around it, or its value
        // is the same whatever it reads.
        let mut todo = vec![(e, self.guarded)];
        let mut been = Memo::default();
        while let Some((e, guarded)) = todo.pop() {
            if !been.enter((e, guarded)) {
                continue;
            }
            match l.b.prog.expr(e) {
                Expr::Value(f, args) => {
                    if is_event_value(*f) {
                        self.names = true;
                        if !guarded {
                            self.lose(Lost::Value(*f));
                        }
                    }
                    if *f == sp.if_then_else
                        && let [test, yes, no] = args[..]
                    {
                        let k = self.alone(l, test);
                        todo.push((test, guarded));
                        todo.push((yes, guarded || k == Some(false)));
                        todo.push((no, guarded || k == Some(true)));
                    } else {
                        let guarded = guarded || self.alone(l, e).is_some();
                        todo.extend(args.iter().map(|&x| (x, guarded)));
                    }
                }
                Expr::Player(p, v) => {
                    self.var(l, *p, *v, at, Some(guarded));
                    // The variable is what is said of `Event Player` here.
                    if !self.is_player(l, *p) {
                        todo.push((*p, guarded));
                    }
                }
                Expr::Global(v) if !guarded && self.locals.contains(v) => {
                    self.lose(Lost::Value(sp.event_player));
                }
                Expr::SubRef(s) => self.subs.push((*s, !guarded)),
                _ => {}
            }
        }
    }

    /// The arguments of an action.
    fn args(&mut self, l: &Lowered, args: &[ExprId], at: Option<Span>) {
        for (i, &x) in args.iter().enumerate() {
            // `Set Player Variable(player, variable, ...)`.
            let var = match args.get(i + 1).map(|&v| l.b.prog.expr(v)) {
                Some(Expr::VarRef(VarScope::Player, v)) => Some(*v),
                _ => None,
            };
            if var.is_none() || !self.is_player(l, x) {
                self.expr(l, x, at);
            }
            if let Some(v) = var {
                self.var(l, x, v, at, None);
            }
        }
    }

    /// The branches of an `If`; gives what [`Uses::stmts`] does.
    fn branches<'s>(
        &mut self,
        l: &Lowered,
        tests: impl Iterator<Item = (ExprId, &'s [Stmt])>,
        els: &[Stmt],
        at: Option<Span>,
        rule: Option<Span>,
    ) -> bool {
        let (outer, here) = (self.guarded, self.here);
        let before = self.fresh.mark();
        let mut waited = before;
        // With no event player: whether every branch so far that may run
        // leaves, and whether one is known to run.
        let (mut leaves, mut taken) = (true, false);
        for (test, list) in tests {
            self.here = here;
            self.expr(l, test, at);
            let k = self.alone(l, test);
            let rest = self.guarded;
            self.guarded = rest || k == Some(false);
            let left = self.stmts(l, list, rule);
            waited = waited.later(self.fresh.back_to(before));
            leaves &= left || taken || k == Some(false);
            taken |= k == Some(true);
            // One that holds takes the branches after it away.
            self.guarded = rest || k == Some(true);
        }
        leaves &= self.stmts(l, els, rule) || taken;
        waited = waited.later(self.fresh.back_to(before));
        self.fresh.back_to(waited);
        self.guarded = outer;
        leaves
    }

    /// Looks at `list`. Gives whether, with no event player, it surely
    /// leaves the list around it (`return`, `break`), so that what follows
    /// there does not run.
    fn stmts(&mut self, l: &Lowered, list: &[Stmt], rule: Option<Span>) -> bool {
        let sp = Special::get();
        let outer = self.guarded;
        let mut leaves = false;
        for s in list {
            let at = l.b.prog.origin_of(s.src()).map(|o| o.span).or(rule);
            self.here = outermost(l, s.src()).or(rule);
            let mut left = false;
            // A loop comes back to its test and body after a wait in it.
            let turns = matches!(s, Stmt::While { .. } | Stmt::For { .. });
            let waits = !self.locals.is_empty()
                && !matches!(s, Stmt::If { .. })
                && contains_wait(sp, std::slice::from_ref(s));
            if waits {
                self.fresh.wait();
            }
            let before = turns.then(|| self.fresh.mark());
            match s {
                Stmt::Action { disabled: true, .. } if self.skip_disabled => {}
                Stmt::Action { .. } if self.names_player(l, s) => {}
                Stmt::Action {
                    id, args, disabled, ..
                } => {
                    self.args(l, args, at);
                    left = !disabled
                        && !self.jumps
                        && ([sp.abort, sp.r#break, sp.r#continue].contains(id)
                            || *id == sp.abort_if && self.alone(l, args[0]) == Some(true));
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    let tests = std::iter::once((*cond, &then[..]))
                        .chain(elifs.iter().map(|(c, b)| (*c, &b[..])));
                    left = self.branches(l, tests, els.as_deref().unwrap_or_default(), at, rule);
                }
                Stmt::While { cond, body, .. } => {
                    self.expr(l, *cond, at);
                    let before = self.guarded;
                    self.guarded |= self.alone(l, *cond) == Some(false);
                    self.stmts(l, body, rule);
                    self.guarded = before;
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
                    if let Some(p) = player {
                        self.var(l, *p, *var, at, None);
                        if !self.is_player(l, *p) {
                            self.expr(l, *p, at);
                        }
                    }
                    for e in [start, stop, step] {
                        self.expr(l, *e, at);
                    }
                    self.stmts(l, body, rule);
                }
            }
            // What its body sets may not be set: it may run no turn.
            if let Some(before) = before {
                self.fresh.back_to(before);
            }
            leaves |= left;
            self.guarded |= left;
        }
        self.guarded = outer;
        leaves
    }
}
