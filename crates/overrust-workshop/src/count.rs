//! Element counting.
//!
//! The Workshop caps a mode at 32,768 *elements*. The cost model below follows
//! the community research summarised in `docs/research/workshop.md` §2.1
//! (workshop.codes "element count calculation", cross-checked against the
//! models used by other tools), corrected where the in-game counter disagreed
//! (`verify/observed.txt`, 2026-11-29: every golden output matches).
//!
//! * rule, condition, action, value node, enum literal, variable reference: 1
//! * number literal: 2; custom-string text: 1
//! * `Array(..)`, `Evaluate Once`, game `String(..)`: +1;
//!   `Workshop Setting Integer/Real`: -3; Combo: -2
//! * `Global.x`: 2 (value + variable reference); `p.x`: 2 + cost(p)
//! * each *top-level* argument of an action or condition operand costs 1 less
//! * disabled rules, conditions and actions count in full (measured in game;
//!   the community model calls them free)

use crate::ir::*;
use crate::special::Special;

pub const ELEMENT_LIMIT: u32 = 32_768;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Counts {
    pub elements: u32,
    pub rules: u32,
    pub actions: u32,
    pub conditions: u32,
}

pub struct Counter<'a> {
    p: &'a Program,
    sp: &'static Special,
}

impl<'a> Counter<'a> {
    pub fn new(p: &'a Program) -> Self {
        Counter {
            p,
            sp: Special::get(),
        }
    }

    /// Cost of an expression in a nested (non-top-level) position.
    pub fn expr(&self, id: ExprId) -> u32 {
        match self.p.expr(id) {
            Expr::Num(_) => 2,
            Expr::Text(_) | Expr::Literal(..) | Expr::VarRef(..) | Expr::SubRef(_) => 1,
            Expr::Global(_) => 2,
            Expr::Player(pl, _) => 2 + self.expr(*pl),
            Expr::Value(v, args) => {
                let base: i32 =
                    if *v == self.sp.array || *v == self.sp.evaluate_once || *v == self.sp.string {
                        2
                    } else if *v == self.sp.workshop_setting_integer
                        || *v == self.sp.workshop_setting_real
                    {
                        -2
                    } else if *v == self.sp.workshop_setting_combo {
                        -1
                    } else {
                        1
                    };
                let sum: u32 = args.iter().map(|&a| self.expr(a)).sum();
                (base + sum as i32).max(1) as u32
            }
        }
    }

    /// Cost of a top-level argument (one less than nested).
    pub fn top(&self, id: ExprId) -> u32 {
        self.expr(id).saturating_sub(1)
    }

    /// The elements of one action with `args`.
    pub fn action(&self, args: &[ExprId]) -> u32 {
        let heroes: u32 = args.iter().map(|&a| self.heroes(a)).sum();
        1 + args.iter().map(|&a| self.top(a)).sum::<u32>() + heroes / 2
    }

    /// `Hero(..)` values in `id`. The game counts one more element for
    /// every second hero constant in an action: twenty `Hero(Ana)` in one
    /// `Array` are 53 elements, not 43 (check E1, 2026-12-01).
    fn heroes(&self, id: ExprId) -> u32 {
        match self.p.expr(id) {
            Expr::Value(v, args) => {
                u32::from(*v == self.sp.hero) + args.iter().map(|&a| self.heroes(a)).sum::<u32>()
            }
            Expr::Player(p, _) => self.heroes(*p),
            _ => 0,
        }
    }

    pub fn condition(&self, id: ExprId) -> u32 {
        // A condition is `lhs op rhs`; a non-comparison is emitted `x == True`.
        match self.p.expr(id) {
            Expr::Value(v, args) if *v == self.sp.compare => {
                1 + self.top(args[0]) + self.top(args[2])
            }
            _ => 1 + self.top(id), // `== True`: the `True` literal top-level costs 0
        }
    }

    /// `tail`: the block ends the rule and its trailing `End` is omitted.
    /// `own` is told the elements of each statement's own actions (its
    /// `If`, `Else` and `End`, not its body's), with its origin.
    fn block(&self, b: &[Stmt], c: &mut Counts, tail: bool, own: &mut impl FnMut(Src, u32)) {
        for (k, s) in b.iter().enumerate() {
            let tail = tail && k + 1 == b.len();
            self.stmt(s, c, tail, own);
        }
    }

    fn stmt(&self, s: &Stmt, c: &mut Counts, tail: bool, own: &mut impl FnMut(Src, u32)) {
        // `End`: one action, one element, unless omitted.
        let end = u32::from(!tail);
        let mut mine = 0;
        {
            let mut add = |c: &mut Counts, n: u32| {
                c.elements += n;
                mine += n;
            };
            match s {
                Stmt::Action { args, .. } => {
                    c.actions += 1;
                    add(c, self.action(args));
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    let (n, has_else) = (elifs.len(), els.is_some());
                    c.actions += 1 + end;
                    add(c, self.action(&[*cond]) + end);
                    self.block(then, c, tail && n == 0 && !has_else, own);
                    for (k, (e, b)) in elifs.iter().enumerate() {
                        c.actions += 1;
                        add(c, self.action(&[*e]));
                        self.block(b, c, tail && k + 1 == n && !has_else, own);
                    }
                    if let Some(b) = els {
                        c.actions += 1;
                        add(c, 1);
                        self.block(b, c, tail, own);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    // A loop's `End` is never omitted (it jumps back).
                    c.actions += 2;
                    add(c, self.action(&[*cond]) + 1);
                    self.block(body, c, false, own);
                }
                Stmt::For {
                    player,
                    start,
                    stop,
                    step,
                    body,
                    ..
                } => {
                    c.actions += 2;
                    // control variable reference (1, top-level: 0)
                    let mut args = vec![*start, *stop, *step];
                    if let Some(p) = player {
                        args.push(*p);
                    }
                    add(c, self.action(&args) + 1);
                    self.block(body, c, false, own);
                }
            }
        }
        own(s.src(), mine);
    }

    /// Elements of a statement list in the middle of a rule (every `End`
    /// written).
    pub fn stmts(&self, b: &[Stmt]) -> u32 {
        let mut c = Counts::default();
        self.block(b, &mut c, false, &mut |_, _| {});
        c.elements
    }

    pub fn rule(&self, r: &Rule) -> Counts {
        let mut c = Counts {
            rules: 1,
            elements: 1,
            ..Counts::default()
        };
        for &cond in &r.conditions {
            c.conditions += 1;
            c.elements += self.condition(cond);
        }
        self.block(&r.actions, &mut c, self.p.omit_trailing_end, &mut |_, _| {});
        c
    }

    /// `r` as the text it was read from wrote it: every `End` the text has
    /// counted, none it left out (the program's `omit_trailing_end` is not
    /// asked), and the disabled conditions and stray `End`s the IR dropped
    /// ([`RuleReading`]). Only for a program as read from text.
    pub fn rule_as_written(&self, r: &Rule, seen: &RuleReading) -> Counts {
        let mut c = Counts {
            rules: 1,
            elements: 1,
            ..Counts::default()
        };
        for &cond in r.conditions.iter().chain(&seen.disabled_conditions) {
            c.conditions += 1;
            c.elements += self.condition(cond);
        }
        self.block(&r.actions, &mut c, false, &mut |_, _| {});
        self.block(&seen.lost, &mut c, false, &mut |_, _| {});
        // Each block the rule's end closed was counted with an `End`: one
        // action and one element the text does not have. Each stray `End`
        // it has was dropped by the reader.
        let (missing, extra) = (seen.implicit_ends, seen.stray_ends);
        c.actions = (c.actions + extra).saturating_sub(missing);
        c.elements = (c.elements + extra)
            .saturating_sub(missing)
            .saturating_sub(seen.bare_constants);
        c
    }

    /// The elements of each statement's own actions in `r` (see
    /// [`Counter::block`]), with its origin; a block statement comes after
    /// its body. A rule's header and conditions are not statements: they
    /// are not reported.
    pub fn by_statement(&self, r: &Rule, own: &mut impl FnMut(Src, u32)) {
        let mut c = Counts::default();
        self.block(&r.actions, &mut c, self.p.omit_trailing_end, own);
    }
}

pub fn count(p: &Program) -> Counts {
    let counter = Counter::new(p);
    let mut total = Counts::default();
    for r in &p.rules {
        let c = counter.rule(r);
        total.elements += c.elements;
        total.rules += c.rules;
        total.actions += c.actions;
        total.conditions += c.conditions;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_syntax::Diagnostics;

    #[test]
    fn statements_and_headers_add_up_to_the_rule() {
        let text = "rule(\"r\") { event { Ongoing - Global; }
            conditions { Global.a == 1; }
            actions {
                Global.b = 2;
                If(Global.a > 0);
                    Global.c = Global.a + 1;
                Else;
                    Wait(1, Ignore Condition);
                End;
                While(Global.b < 3);
                    Global.b += 1;
                End;
            } }";
        let mut d = Diagnostics::new();
        let p = crate::parse_workshop(text, 0, &mut d);
        assert!(!d.has_errors());
        let c = Counter::new(&p);
        let r = &p.rules[0];
        let mut each = Vec::new();
        c.by_statement(r, &mut |src, n| each.push((src.index().is_some(), n)));
        // Every statement has an origin; the If and While come after their
        // bodies.
        assert!(each.iter().all(|&(known, _)| known));
        let own: Vec<u32> = each.iter().map(|&(_, n)| n).collect();
        let sum: u32 = own.iter().sum();
        // The rule (1) and its condition are not statements.
        assert_eq!(sum + 1 + c.condition(r.conditions[0]), c.rule(r).elements);
        assert_eq!(own.len(), 6);
    }
}
