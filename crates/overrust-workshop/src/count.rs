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

    fn action(&self, args: &[ExprId]) -> u32 {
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
    fn block(&self, b: &[Stmt], c: &mut Counts, tail: bool) {
        for (k, s) in b.iter().enumerate() {
            let tail = tail && k + 1 == b.len();
            // `End`: one action, one element, unless omitted.
            let end = u32::from(!tail);
            match s {
                Stmt::Action { args, .. } => {
                    c.actions += 1;
                    c.elements += self.action(args);
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                } => {
                    let (n, has_else) = (elifs.len(), els.is_some());
                    c.actions += 1 + end;
                    c.elements += self.action(&[*cond]) + end;
                    self.block(then, c, tail && n == 0 && !has_else);
                    for (k, (e, b)) in elifs.iter().enumerate() {
                        c.actions += 1;
                        c.elements += self.action(&[*e]);
                        self.block(b, c, tail && k + 1 == n && !has_else);
                    }
                    if let Some(b) = els {
                        c.actions += 1;
                        c.elements += 1;
                        self.block(b, c, tail);
                    }
                }
                Stmt::While { cond, body } => {
                    // A loop's `End` is never omitted (it jumps back).
                    c.actions += 2;
                    c.elements += self.action(&[*cond]) + 1;
                    self.block(body, c, false);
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
                    c.elements += self.action(&args) + 1;
                    self.block(body, c, false);
                }
            }
        }
    }

    /// Elements of a statement list in the middle of a rule (every `End`
    /// written).
    pub fn stmts(&self, b: &[Stmt]) -> u32 {
        let mut c = Counts::default();
        self.block(b, &mut c, false);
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
        self.block(&r.actions, &mut c, self.p.omit_trailing_end);
        c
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
