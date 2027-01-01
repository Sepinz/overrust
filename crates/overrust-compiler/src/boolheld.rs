//! What may give a Bool or a `Null`, for the one rule that must know: a
//! `Vector` was read in game with one Bool in it and with no `Null`, so
//! `constforms` writes its y short only where no other component is seen to
//! be either.
//!
//! By its form: a literal, a value the catalog types Bool, a value that
//! hands one of its operands on (`If-Then-Else`, `Min`, an array), a player,
//! who may not be there, and any element of an array, which may be past its
//! end. A variable counts when any write of the program, in any rule, may
//! store one, directly or through another variable: hoisting moves a Bool
//! into a variable before this is asked, and `tmp-forward` may put it back
//! afterwards. Its scope and slot tell a variable, not whose it is: one of a
//! player who is not there shows "0", as a `Null` does, and is not followed.
//!
//! Before its first write a variable holds the number 0.

use overrust_catalog::{ActionId, BaseTy, Ty, catalog};
use overrust_workshop::graph::Memo;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt, VarScope};

/// Values typed Number that hand an operand on as it is. `Random
/// Integer(False, True)` drew what equals 0 and 1 (F1c): whether numbers or
/// Bools was not read.
const HANDS_ON: &[&str] = &["min", "max", "number", "random_integer"];

/// An element of an array. One read past the end equals 0 and shows as "0"
/// (verify A6, render.ow V11), as a `Null` does too: which it is was not read.
const ELEMENTS: &[&str] = &[
    "value_in_array",
    "first_of",
    "last_of",
    "random_value_in_array",
    "current_array_element",
];

/// A number, or a vector, of whatever they are given.
const ARITHMETIC: &[&str] = &["add", "subtract", "multiply", "divide"];

/// A variable, by its scope and slot.
fn key(player: bool, slot: u16) -> usize {
    usize::from(slot) * 2 + usize::from(player)
}

/// Whether `e` may give a Bool or a `Null`, if the variables `var` accepts
/// hold one. `var` is asked about every variable whose value `e` may give,
/// up to the first it accepts.
fn gives(p: &Program, e: ExprId, var: &mut dyn FnMut(usize) -> bool) -> bool {
    gives_in(p, e, var, &mut Memo::default())
}

fn gives_in(
    p: &Program,
    e: ExprId,
    var: &mut dyn FnMut(usize) -> bool,
    been: &mut Memo<ExprId>,
) -> bool {
    // One that does ended the walk.
    if !been.enter(e) {
        return false;
    }
    match p.expr(e) {
        Expr::Global(v) => var(key(false, v.0)),
        Expr::Player(_, v) => var(key(true, v.0)),
        Expr::Value(v, args) => {
            let f = catalog().value(*v);
            if f.ident == "null" || f.ret.base == BaseTy::Bool || ELEMENTS.contains(&f.ident) {
                return true;
            }
            // `Attacker` and the like are a `Null` where there is none.
            if matches!(f.ret.base, BaseTy::Player | BaseTy::Players) {
                return true;
            }
            if ARITHMETIC.contains(&f.ident) {
                return false;
            }
            let all = HANDS_ON.contains(&f.ident);
            if !all && f.ret.base != BaseTy::Any {
                return false;
            }
            // Not a condition, a count or a player: those are not handed on.
            args.iter()
                .enumerate()
                .filter(|(i, _)| all || f.params.get(*i).is_none_or(|q| stores(q.ty)))
                .any(|(_, &a)| gives_in(p, a, var, been))
        }
        _ => false,
    }
}

/// Whether a parameter of type `ty` takes a value of any type.
fn stores(ty: Ty) -> bool {
    ty.base == BaseTy::Any
}

/// The variables that may hold a Bool or a `Null`, or an array with one.
#[derive(Default)]
pub(crate) struct BoolHeld {
    held: Vec<bool>,
}

impl BoolHeld {
    pub(crate) fn of(p: &Program) -> BoolHeld {
        let mut w = Writes {
            p,
            held: Vec::new(),
            into: Vec::new(),
        };
        for r in &p.rules {
            w.block(&r.actions);
        }
        w.solve()
    }

    /// Whether `e` may give a Bool or a `Null`.
    pub(crate) fn gives(&self, p: &Program, e: ExprId) -> bool {
        gives(p, e, &mut |v| self.held.get(v).copied().unwrap_or(false))
    }
}

struct Writes<'p> {
    p: &'p Program,
    held: Vec<bool>,
    /// By variable: those that are given its value.
    into: Vec<Vec<usize>>,
}

impl Writes<'_> {
    fn hold(&mut self, v: usize) {
        if self.held.len() <= v {
            self.held.resize(v + 1, false);
        }
        self.held[v] = true;
    }

    fn write(&mut self, v: usize, e: ExprId) {
        let into = &mut self.into;
        let found = gives(self.p, e, &mut |from| {
            if into.len() <= from {
                into.resize_with(from + 1, Vec::new);
            }
            // A variable written from another many times in a row, once.
            if into[from].last() != Some(&v) {
                into[from].push(v);
            }
            false
        });
        if found {
            self.hold(v);
        }
    }

    /// Whatever the action, each value it takes may end in the variables it
    /// names: a set, an append, or one added to the catalog later.
    fn action(&mut self, id: ActionId, args: &[ExprId]) {
        let params = &catalog().action(id).params;
        for &named in args {
            let Expr::VarRef(scope, v) = self.p.expr(named) else {
                continue;
            };
            let v = key(matches!(scope, VarScope::Player), v.0);
            for (i, &e) in args.iter().enumerate() {
                if params.get(i).is_none_or(|q| stores(q.ty)) {
                    self.write(v, e);
                }
            }
        }
    }

    fn block(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            match s {
                Stmt::Action { id, args, .. } => self.action(*id, args),
                Stmt::For {
                    player,
                    var,
                    start,
                    body,
                    ..
                } => {
                    self.write(key(player.is_some(), var.0), *start);
                    self.block(body);
                }
                Stmt::While { body, .. } => self.block(body),
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    self.block(then);
                    for (_, x) in elifs {
                        self.block(x);
                    }
                    self.block(els.as_deref().unwrap_or(&[]));
                }
            }
        }
    }

    fn solve(mut self) -> BoolHeld {
        let mut todo: Vec<usize> = (0..self.held.len()).filter(|&v| self.held[v]).collect();
        while let Some(v) = todo.pop() {
            let given = self.into.get_mut(v).map(std::mem::take).unwrap_or_default();
            for to in given {
                if !self.held.get(to).copied().unwrap_or(false) {
                    self.hold(to);
                    todo.push(to);
                }
            }
        }
        BoolHeld { held: self.held }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_syntax::Diagnostics;
    use overrust_workshop::parse_workshop;

    /// Whether global `v0` may hold a Bool or a `Null` after `actions`.
    fn held(actions: &str) -> bool {
        let text = format!(
            "variables {{ global: 0: v0 1: v1 2: v2 player: 0: pv 1: pw }}\n\
             rule(\"r\") {{ event {{ Ongoing - Each Player; All; All; }} actions {{ {actions} }} }}"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{actions}: {:?}", d.list);
        let b = BoolHeld::of(&p);
        b.held.first().copied().unwrap_or(false)
    }

    #[test]
    fn a_value_gives_one_by_its_form() {
        for yes in [
            "True",
            "Null",
            "Global.v1 == 1",
            "Is Alive(Event Player)",
            "Attacker",
            "Host Player",
            "If-Then-Else(Global.v1 > 1, 7, False)",
            "Min(Global.v1, Global.v1 == 1)",
            "Max(Global.v1 == 1, 2)",
            "Random Integer(False, True)",
            "Random Integer(0, Global.v1 == 1)",
            "Array(1, True)",
            "Array(True, False)[Global.v1]",
            "First Of(Array(False))",
            "Global.v1[2]",
            "First Of(Global.v1)",
            "Random Value In Array(Array(1, 2))",
            "Append To Array(Global.v1, Null)",
            "Mapped Array(Global.v1, Current Array Element == 1)",
            "Mapped Array(Global.v1, Current Array Element)",
        ] {
            assert!(held(&format!("Global.v0 = {yes};")), "{yes}");
        }
        for no in [
            "2",
            "Global.v1",
            "Global.v1 + True",
            "If-Then-Else(Global.v1 == 1, 7, 8)",
            "Filtered Array(Global.v1, Is Alive(Current Array Element))",
            "Count Of(Array(True))",
            "Random Integer(0, 1)",
            "X Component Of(Vector(1, True, 2))",
            "Empty Array",
        ] {
            assert!(!held(&format!("Global.v0 = {no};")), "{no}");
        }
    }

    #[test]
    fn every_write_counts_and_copies_are_followed() {
        for yes in [
            "Modify Global Variable(v0, Append To Array, True);",
            "Global.v0[2] = Null;",
            "For Global Variable(v0, False, 4, 1); End;",
            "If(Global.v1 == 1); Else; Global.v0 = True; End;",
            "While(Global.v1 == 1); Global.v0 = True; End;",
            "Global.v0 = Global.v1; Global.v1 = Global.v2; Global.v2 = True;",
            "Global.v0 = Host Player.pv; Event Player.pv = Event Player.pw; Event Player.pw = True;",
        ] {
            assert!(held(yes), "{yes}");
        }
        for no in [
            "Global.v0[True] = 5;",
            "Global.v0 += 2;",
            "For Global Variable(v0, 0, True, True); End;",
            "Global.v1 = Global.v0; Global.v1 = True;",
            // The player variable of the same slot is another.
            "Event Player.pv = True;",
        ] {
            assert!(!held(no), "{no}");
        }
    }

    #[test]
    fn the_lists_name_what_the_catalog_has() {
        for n in HANDS_ON.iter().chain(ARITHMETIC).chain(ELEMENTS) {
            assert!(catalog().value_by_ident(n).is_some(), "{n}");
        }
    }
}
