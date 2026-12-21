//! Workshop text counted as it is written.
//!
//! [`analyse`] reports what a program read from Workshop text consumes, with
//! nothing optimised, lowered again, renumbered or dropped: the text's
//! elements, rules, conditions and actions (disabled ones included, as the
//! game counts them), the variables and subroutines it declares and those
//! it uses, and its strings. The program must be the one
//! [`crate::parse_workshop`] read, unchanged: what the IR cannot keep is in
//! its [`Reading`].
//!
//! A variable or subroutine is *used* when enabled code (an enabled rule's
//! enabled conditions and actions) names it. A declaration the text makes
//! counts whether used or not: it takes a slot of the 128 either way.

use crate::count::{Counter, Counts};
use crate::ir::*;
use crate::special::Special;
use std::collections::BTreeSet;

/// How many of the heaviest rules are listed.
pub const HEAVIEST: usize = 5;

/// The slots of one kind of variable.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Slots {
    /// Declared by the text's `variables` block.
    pub declared: u32,
    /// Named by enabled code, declared or not.
    pub used: u32,
    /// Declared, and named by no enabled code.
    pub unused: u32,
    /// Named by enabled code, and declared nowhere.
    pub undeclared: u32,
}

/// What a program as written consumes.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Written {
    /// Rules, conditions and actions as the game counts them: disabled ones
    /// are in the totals.
    pub counts: Counts,
    pub disabled_rules: u32,
    /// In a disabled rule or disabled themselves.
    pub disabled_conditions: u32,
    pub disabled_actions: u32,
    pub globals: Slots,
    pub players: Slots,
    /// Declared by the `subroutines` block.
    pub subroutines_declared: u32,
    /// Rules that are subroutines (`Subroutine` events).
    pub subroutine_rules: u32,
    /// Subroutines enabled code names (calls and starts).
    pub subroutines_used: u32,
    /// `Custom String` and `String` values in enabled code.
    pub strings: u32,
    /// The costliest rules, by elements, costliest first.
    pub heaviest: Vec<(String, u32)>,
    /// Every rule's estimated size in the game's KB, largest first
    /// ([`crate::rule_size::by_rule`]; provisional).
    pub sizes: Vec<(String, f64)>,
}

/// Counts `p`, as read from Workshop text, as it was written.
#[must_use]
pub fn analyse(p: &Program) -> Written {
    let counter = Counter::new(p);
    let none = RuleReading::default();
    let mut w = Written::default();
    let mut rules: Vec<(String, u32)> = Vec::new();
    let mut seen = Seen::default();
    for (i, r) in p.rules.iter().enumerate() {
        let reading = p.reading.rules.get(i).unwrap_or(&none);
        let c = counter.rule_as_written(r, reading);
        w.counts.elements += c.elements;
        w.counts.rules += c.rules;
        w.counts.conditions += c.conditions;
        w.counts.actions += c.actions;
        rules.push((r.name.clone(), c.elements));
        if matches!(r.event, EventHeader::Subroutine(_)) {
            w.subroutine_rules += 1;
        }
        if r.disabled {
            w.disabled_rules += 1;
            w.disabled_conditions += c.conditions;
            w.disabled_actions += c.actions;
            continue;
        }
        w.disabled_conditions += reading.disabled_conditions.len() as u32;
        for &cond in &r.conditions {
            seen.expr(p, cond);
        }
        w.disabled_actions += seen.stmts(p, &r.actions) + seen.stmts(p, &reading.lost);
    }
    w.strings = seen.strings;
    // A program that was not read from text has no reading: its names say
    // what it declares.
    let unread = p.reading.rules.len() != p.rules.len();
    w.globals = slots(
        &p.reading.declared_globals,
        &p.global_names,
        unread,
        &seen.globals,
    );
    w.players = slots(
        &p.reading.declared_players,
        &p.player_names,
        unread,
        &seen.players,
    );
    w.subroutines_declared = if unread {
        p.subroutine_names.iter().flatten().count() as u32
    } else {
        distinct(&p.reading.declared_subroutines)
    };
    w.subroutines_used = seen.subroutines.len() as u32;
    rules.sort_by_key(|r| std::cmp::Reverse(r.1));
    rules.truncate(HEAVIEST);
    w.heaviest = rules;
    w.sizes = crate::rule_size::by_rule(p);
    w
}

/// The global and player slots enabled code names: the sets whose sizes
/// are [`analyse`]'s `used` counts. Research only (F1's variable study
/// tells compiler-made slots from the author's); `stats` reports counts.
#[must_use]
pub fn used_slots(p: &Program) -> (BTreeSet<u16>, BTreeSet<u16>) {
    let none = RuleReading::default();
    let mut seen = Seen::default();
    for (i, r) in p.rules.iter().enumerate() {
        if r.disabled {
            continue;
        }
        let reading = p.reading.rules.get(i).unwrap_or(&none);
        for &cond in &r.conditions {
            seen.expr(p, cond);
        }
        seen.stmts(p, &r.actions);
        seen.stmts(p, &reading.lost);
    }
    (seen.globals, seen.players)
}

fn distinct(slots: &[u16]) -> u32 {
    slots.iter().collect::<BTreeSet<_>>().len() as u32
}

/// The slots of one kind: declared by the text (or, for a program that was
/// not read from text, by its names), used by enabled code.
fn slots(declared: &[u16], names: &[Option<String>], unread: bool, used: &BTreeSet<u16>) -> Slots {
    let declared: BTreeSet<u16> = if unread {
        names
            .iter()
            .enumerate()
            .filter(|(_, n)| n.is_some())
            .map(|(i, _)| i as u16)
            .collect()
    } else {
        declared.iter().copied().collect()
    };
    Slots {
        declared: declared.len() as u32,
        used: used.len() as u32,
        unused: declared.difference(used).count() as u32,
        undeclared: used.difference(&declared).count() as u32,
    }
}

/// What enabled code names.
#[derive(Default)]
struct Seen {
    globals: BTreeSet<u16>,
    players: BTreeSet<u16>,
    subroutines: BTreeSet<u8>,
    strings: u32,
}

impl Seen {
    /// Notes what `stmts` name; returns how many of them are disabled
    /// actions (which name nothing).
    fn stmts(&mut self, p: &Program, stmts: &[Stmt]) -> u32 {
        let mut disabled = 0;
        for s in stmts {
            match s {
                Stmt::Action {
                    args, disabled: d, ..
                } => {
                    if *d {
                        disabled += 1;
                    } else {
                        args.iter().for_each(|&a| self.expr(p, a));
                    }
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    self.expr(p, *cond);
                    disabled += self.stmts(p, then);
                    for (c, b) in elifs {
                        self.expr(p, *c);
                        disabled += self.stmts(p, b);
                    }
                    if let Some(b) = els {
                        disabled += self.stmts(p, b);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    self.expr(p, *cond);
                    disabled += self.stmts(p, body);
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
                    match player {
                        Some(pl) => {
                            self.expr(p, *pl);
                            self.players.insert(var.0);
                        }
                        None => {
                            self.globals.insert(var.0);
                        }
                    }
                    for e in [start, stop, step] {
                        self.expr(p, *e);
                    }
                    disabled += self.stmts(p, body);
                }
            }
        }
        disabled
    }

    fn expr(&mut self, p: &Program, id: ExprId) {
        match p.expr(id) {
            Expr::Global(v) | Expr::VarRef(VarScope::Global, v) => {
                self.globals.insert(v.0);
            }
            Expr::Player(pl, v) => {
                self.players.insert(v.0);
                self.expr(p, *pl);
            }
            Expr::VarRef(VarScope::Player, v) => {
                self.players.insert(v.0);
            }
            Expr::SubRef(s) => {
                self.subroutines.insert(s.0);
            }
            Expr::Value(v, args) => {
                let sp = Special::get();
                if *v == sp.custom_string || *v == sp.string {
                    self.strings += 1;
                }
                args.iter().for_each(|&a| self.expr(p, a));
            }
            Expr::Num(_) | Expr::Literal(..) | Expr::Text(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn used_slots_are_the_used_counts() {
        let src = "variables { global: 0: a 1: b 2: c player: 0: p 1: q }\n\
            rule(\"r\") { event { Ongoing - Global; } conditions { Global.a == 1; } actions { Global.c = 2; Event Player.q = Global.a; } }\n\
            disabled rule(\"d\") { event { Ongoing - Global; } actions { Global.b = 1; Event Player.p = 1; } }\n";
        let mut d = overrust_syntax::Diagnostics::new();
        let p = crate::parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let (g, pl) = used_slots(&p);
        let w = analyse(&p);
        assert_eq!(g.into_iter().collect::<Vec<_>>(), vec![0, 2]);
        assert_eq!(pl.into_iter().collect::<Vec<_>>(), vec![1]);
        assert_eq!((w.globals.used, w.players.used), (2, 1));
    }
}
