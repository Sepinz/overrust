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
//! to change: E0504 ([`global_rules`]).

use crate::lower::{LEFT_EVENT, Lowered, VIRTUAL_BASE};
use overrust_catalog::catalog;
use overrust_syntax::{Diagnostic, Diagnostics, Interner, Severity, Span};
use overrust_workshop::Special;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Rule, Stmt, SubIdx, VarIdx, VarScope};
use std::collections::{HashMap, HashSet};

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
    while let Some(rule) = todo.pop() {
        let mut uses = Uses::new(&held);
        for &c in &rule.conditions {
            uses.expr(l, c, rule.origin);
        }
        uses.stmts(l, &rule.actions, rule.origin);
        for s in uses.subs {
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

/// Most global rules E0504 names for one subroutine.
const NAMED: usize = 4;

/// E0504 for each subroutine a global rule runs, directly or not, that
/// keeps a parameter, its result or a local on the event player. What the
/// optimiser took away is not kept, so a build that is only looked at
/// (`unshipped`: `explain`'s baselines, `simulate --no-opt`) may keep what
/// the real one does not: there it is a warning.
pub fn global_rules(l: &Lowered, opts: &crate::Options, diags: &mut Diagnostics) {
    let uses = kept_and_run(l);
    let mut runs: HashMap<SubIdx, Vec<usize>> = HashMap::new();
    for (i, r) in l.rules.iter().enumerate() {
        if let (EventHeader::Subroutine(s), false) = (&r.event, r.disabled) {
            runs.entry(*s).or_default().push(i);
        }
    }
    // The subroutines found, in order, each with the rules that run it.
    let mut found: Vec<(u32, Vec<&Rule>)> = Vec::new();
    for (i, rule) in l.rules.iter().enumerate() {
        if rule.disabled || !matches!(rule.event, EventHeader::Global(_)) {
            continue;
        }
        let mut reached: HashSet<usize> = HashSet::from([i]);
        let mut todo = vec![i];
        while let Some(at) = todo.pop() {
            let (owners, subs) = &uses[at];
            for &owner in owners {
                match found.iter_mut().find(|f| f.0 == owner) {
                    Some((_, by)) if by.last().is_some_and(|r| std::ptr::eq(*r, rule)) => {}
                    Some((_, by)) => by.push(rule),
                    None => found.push((owner, vec![rule])),
                }
            }
            for next in subs.iter().filter_map(|s| runs.get(s)).flatten() {
                if reached.insert(*next) {
                    todo.push(*next);
                }
            }
        }
    }
    for (owner, by) in found {
        let mut d = no_event_player(l, owner, &by);
        if opts.unshipped {
            d.severity = Severity::Warning;
        }
        if opts.unshipped || !opts.optimize || !opts.passes.off().is_empty() {
            d = d.with_note("this build leaves optimisations out, so more locals have a variable: `overrust check` without `--no-opt` says whether the normal build keeps them too");
        }
        diags.push(d);
    }
}

/// By rule: the owners in the source of the compiler-made variables it
/// keeps on a player, and the subroutines it runs. Of disabled actions,
/// which do nothing, neither.
fn kept_and_run(l: &Lowered) -> Vec<(Vec<u32>, Vec<SubIdx>)> {
    let held = HashSet::new();
    let of = |r: &Rule| {
        let mut uses = Uses::new(&held);
        uses.skip_disabled = true;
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
        (owners, uses.subs)
    };
    l.rules.iter().map(of).collect()
}

/// E0504 for the subroutine `owner`, which the global rules `by` run.
fn no_event_player(l: &Lowered, owner: u32, by: &[&Rule]) -> Diagnostic {
    let (name, span) = &l.owners[&owner];
    let name = name.strip_prefix("fn ").unwrap_or(name);
    let mut rules: Vec<String> = (by.iter().take(NAMED))
        .map(|r| format!("\"{}\"", r.name))
        .collect();
    if by.len() > NAMED {
        rules.push(format!("{} more", by.len() - NAMED));
    }
    let what = match &rules[..] {
        [one] => format!("the global rule {one} runs it: it has no event player"),
        [most @ .., last] => format!(
            "the global rules {} and {last} run it: they have no event player",
            most.join(", ")
        ),
        [] => unreachable!("a rule was found"),
    };
    let mut d = Diagnostic::error(
        "E0504",
        format!("`{name}` keeps its values on the event player, and {what}"),
        *span,
    )
    .with_note("`#[subroutine(player)]` keeps parameters, the result and locals in player variables: with no player they would read 0")
    .with_help("write `#[subroutine]`, which keeps them in global variables when a global rule runs it, or run it from player rules only");
    for at in by.iter().take(NAMED).filter_map(|r| r.origin) {
        d = d.with_secondary(
            at,
            "this rule runs it, directly or through another subroutine",
        );
    }
    d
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
    subs: Vec<SubIdx>,
    /// Disabled actions, which do nothing, are not looked at.
    skip_disabled: bool,
}

impl<'h> Uses<'h> {
    fn new(held: &'h HashSet<VarIdx>) -> Self {
        Uses {
            held,
            made: Vec::new(),
            declared: Vec::new(),
            subs: Vec::new(),
            skip_disabled: false,
        }
    }

    fn var(&mut self, l: &Lowered, player: ExprId, v: VarIdx, at: Option<Span>) {
        let own = is_event_player(l, player)
            || matches!(l.b.prog.expr(player), Expr::Global(g) if self.held.contains(g));
        if v.0 >= VIRTUAL_BASE {
            self.made.push(v);
        } else if own && !self.declared.iter().any(|d| d.0 == v) {
            self.declared.push((v, at));
        }
    }

    fn expr(&mut self, l: &Lowered, e: ExprId, at: Option<Span>) {
        let mut todo = vec![e];
        while let Some(e) = todo.pop() {
            match l.b.prog.expr(e) {
                Expr::Value(_, args) => todo.extend(args.iter().copied()),
                Expr::Player(p, v) => {
                    self.var(l, *p, *v, at);
                    todo.push(*p);
                }
                Expr::SubRef(s) => self.subs.push(*s),
                _ => {}
            }
        }
    }

    fn stmts(&mut self, l: &Lowered, list: &[Stmt], rule: Option<Span>) {
        for s in list {
            let at = l.b.prog.origin_of(s.src()).map(|o| o.span).or(rule);
            match s {
                Stmt::Action { disabled: true, .. } if self.skip_disabled => {}
                Stmt::Action { args, .. } => {
                    for (i, &a) in args.iter().enumerate() {
                        // `Set Player Variable(player, variable, ...)`.
                        if let Expr::VarRef(VarScope::Player, v) = l.b.prog.expr(a)
                            && i > 0
                        {
                            self.var(l, args[i - 1], *v, at);
                        }
                        self.expr(l, a, at);
                    }
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    self.expr(l, *cond, at);
                    self.stmts(l, then, rule);
                    for (c, b) in elifs {
                        self.expr(l, *c, at);
                        self.stmts(l, b, rule);
                    }
                    self.stmts(l, els.as_deref().unwrap_or_default(), rule);
                }
                Stmt::While { cond, body, .. } => {
                    self.expr(l, *cond, at);
                    self.stmts(l, body, rule);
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
                        self.var(l, *p, *var, at);
                        self.expr(l, *p, at);
                    }
                    for e in [start, stop, step] {
                        self.expr(l, *e, at);
                    }
                    self.stmts(l, body, rule);
                }
            }
        }
    }
}
