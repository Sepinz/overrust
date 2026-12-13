//! What a `left` rule runs, checked on the finished program: whatever way
//! a subroutine is reached, nothing it runs may rest on the variables of
//! the player who left, which read 0 and lose every write (in game,
//! 2026-12-13, facts pastes P8 and P9).
//!
//! * A variable the compiler made there is its own mistake: E0505, so a
//!   wrong program is never emitted.
//! * A variable the program declared is W0113. The lowerer warns where the
//!   source names it on the event player; this finds the rest, such as
//!   `let p = event_player(); p.kills`, once the optimiser has put the
//!   player back in its place, and those in subroutines.

use crate::lower::{LEFT_EVENT, Lowered, VIRTUAL_BASE};
use overrust_catalog::catalog;
use overrust_syntax::{Diagnostic, Diagnostics, Interner, Span};
use overrust_workshop::Special;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Rule, Stmt, SubIdx, VarIdx, VarScope};
use std::collections::HashSet;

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
    while let Some(rule) = todo.pop() {
        let mut uses = Uses::default();
        for &c in &rule.conditions {
            uses.expr(l, c, rule.origin);
        }
        uses.stmts(l, &rule.actions, rule.origin);
        for s in uses.subs {
            if reached.insert(s) {
                todo.extend((l.rules.iter()).filter(|r| r.event == EventHeader::Subroutine(s)));
            }
        }
        if uses.made {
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

/// What one rule does with player variables, and the subroutines it runs.
#[derive(Default)]
struct Uses {
    /// It keeps a compiler-made variable on a player.
    made: bool,
    /// Declared variables of `Event Player`, each with the first statement
    /// that uses it.
    declared: Vec<(VarIdx, Option<Span>)>,
    subs: Vec<SubIdx>,
}

impl Uses {
    fn var(&mut self, l: &Lowered, player: ExprId, v: VarIdx, at: Option<Span>) {
        let own = matches!(l.b.prog.expr(player), Expr::Value(f, a)
            if *f == Special::get().event_player && a.is_empty());
        if v.0 >= VIRTUAL_BASE {
            self.made = true;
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
