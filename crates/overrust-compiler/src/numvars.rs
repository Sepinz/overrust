//! Which global variables hold only numbers, for the one rewrite that needs
//! it: the step 1 of a `For Global Variable` as `True`
//! (`constforms::run_steps`). `boolvars` is its counterpart for Bools, and
//! as there a declared type is no proof (`x as Number` may hold a Bool): it
//! is read from what every write stores.
//!
//! A variable holds only numbers when every action of the program that
//! names it to write it stores a proven number: a whole set, a `Modify` that
//! computes with one, or a `For` over it whose start and step are proven.
//! Any other action that names it leaves it out: an element set, an append,
//! a chase (what a chased variable holds was not read), or whatever is added
//! to the catalog later. Every rule counts, disabled ones too, since another
//! rule may write during a wait. Before its first write a variable holds the
//! number 0.
//!
//! A proven number is a literal, a value of [`COUNTS`], arithmetic of proven
//! numbers or a value of [`COMPUTED`] of them, an `If-Then-Else` between two,
//! or a read of such a variable. `Null`, a Bool, a vector, an array
//! element and a player variable are not, nor is arithmetic on one.
//!
//! The variables are taken as numbers until a write says otherwise, and a
//! variable that is left out takes with it those written from it. That is
//! sound: the first Bool stored in one of the rest would have to come from a
//! write whose operands were all numbers. One walk over the program.

use overrust_catalog::{BaseTy, catalog};
use overrust_workshop::Special;
use overrust_workshop::graph::Memo;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt, VarScope};
use std::sync::OnceLock;

/// Values that are a number whatever they are given.
const COUNTS: &[&str] = &[
    "count_of",
    "index_of_array_value",
    "index_of_string_char",
    "string_length",
    "number_of_players",
    "number_of_living_players",
    "number_of_dead_players",
    "number_of_players_on_objective",
    "number_of_slots",
    "number_of_heroes",
    "entity_count",
    "text_count",
    "total_time_elapsed",
    "server_load",
    "server_load_average",
    "server_load_peak",
    "workshop_setting_integer",
    "workshop_setting_real",
    "workshop_setting_combo",
];

/// Values that compute a number from numbers. A literal 0 or 1 in one is no
/// proof: `const-forms` may write it as a Bool, and what comes out then was
/// not read for each. (It leaves the operands of [`ARITHMETIC`] alone.)
const COMPUTED: &[&str] = &[
    "abs",
    "modulo",
    "raise_to_power",
    "sqrt",
    "round_to_integer",
    "random_integer",
    "random_real",
];

/// `Min` and `Max` hand an operand on, a number if both are.
const ARITHMETIC: &[&str] = &["add", "subtract", "multiply", "divide", "min", "max"];

/// The operations of a `Modify` that leave a number in a variable that held
/// one, given a number.
const MODIFIES: &[&str] = &[
    "Add",
    "Subtract",
    "Multiply",
    "Divide",
    "Modulo",
    "RaiseToPower",
    "Min",
    "Max",
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Other,
    Count,
    Computed,
    Arithmetic,
    Choice,
}

/// The kind of each value of the catalog, by its id.
fn kinds() -> &'static [Kind] {
    static KINDS: OnceLock<Vec<Kind>> = OnceLock::new();
    KINDS.get_or_init(|| {
        let kind = |ident: &str| {
            if COUNTS.contains(&ident) {
                Kind::Count
            } else if COMPUTED.contains(&ident) {
                Kind::Computed
            } else if ARITHMETIC.contains(&ident) {
                Kind::Arithmetic
            } else if ident == "if_then_else" {
                Kind::Choice
            } else {
                Kind::Other
            }
        };
        catalog().values.iter().map(|f| kind(f.ident)).collect()
    })
}

/// The global variables that hold only numbers.
pub(crate) struct NumVars {
    /// By slot: whether a write may store something else.
    other: Vec<bool>,
}

impl NumVars {
    /// Those of `p`, whose variables have their final slots.
    pub(crate) fn of(p: &Program) -> NumVars {
        let mut w = Writes {
            p,
            sp: Special::get(),
            other: Vec::new(),
            into: Vec::new(),
        };
        for r in &p.rules {
            w.block(&r.actions);
        }
        w.solve()
    }

    fn holds_number(&self, v: u16) -> bool {
        !self.other.get(usize::from(v)).copied().unwrap_or(false)
    }

    /// Whether global variable `v` and each of `also` are numbers whenever
    /// they are read.
    pub(crate) fn all(&self, p: &Program, v: u16, also: [ExprId; 2]) -> bool {
        self.holds_number(v)
            && also
                .iter()
                .all(|&e| number(p, e, &mut |g| self.holds_number(g)))
    }
}

/// Whether `e` is a number, if the global variables `var` accepts are.
fn number(p: &Program, e: ExprId, var: &mut dyn FnMut(u16) -> bool) -> bool {
    number_in(p, e, var, &mut Memo::default())
}

fn number_in(
    p: &Program,
    e: ExprId,
    var: &mut dyn FnMut(u16) -> bool,
    been: &mut Memo<ExprId>,
) -> bool {
    // One that is not ended the walk.
    if !been.enter(e) {
        return true;
    }
    match p.expr(e) {
        Expr::Num(_) => true,
        Expr::Global(v) => var(v.0),
        Expr::Value(v, args) => match kinds()[usize::from(v.0)] {
            Kind::Other => false,
            Kind::Count => true,
            Kind::Arithmetic => args.iter().all(|&x| number_in(p, x, var, been)),
            Kind::Choice => {
                args.len() == 3 && args[1..].iter().all(|&x| number_in(p, x, var, been))
            }
            Kind::Computed => {
                let params = &catalog().value(*v).params;
                args.iter().zip(params).all(|(&x, param)| {
                    let literal_01 = matches!(p.expr(x), Expr::Num(n) if *n == 0.0 || *n == 1.0);
                    param.ty.base != BaseTy::Number || (!literal_01 && number_in(p, x, var, been))
                })
            }
        },
        _ => false,
    }
}

/// What the actions of a program store in its global variables.
struct Writes<'p> {
    p: &'p Program,
    sp: &'static Special,
    other: Vec<bool>,
    /// By slot: the variables written with a value computed from it.
    into: Vec<Vec<u16>>,
}

impl Writes<'_> {
    fn not_a_number(&mut self, v: u16) {
        let v = usize::from(v);
        if self.other.len() <= v {
            self.other.resize(v + 1, false);
        }
        self.other[v] = true;
    }

    /// `v` is given the value of `e`, or one computed from it.
    fn write(&mut self, v: u16, e: ExprId) {
        let into = &mut self.into;
        let ok = number(self.p, e, &mut |from| {
            let from = usize::from(from);
            if into.len() <= from {
                into.resize_with(from + 1, Vec::new);
            }
            // A variable written from another many times in a row, once.
            if into[from].last() != Some(&v) {
                into[from].push(v);
            }
            true
        });
        if !ok {
            self.not_a_number(v);
        }
    }

    /// The global variable `e` names, if it is a bare name.
    fn named(&self, e: ExprId) -> Option<u16> {
        match self.p.expr(e) {
            Expr::VarRef(VarScope::Global, v) => Some(v.0),
            _ => None,
        }
    }

    /// The value a set or a `Modify` that computes puts in its variable.
    fn stored(&self, id: overrust_catalog::ActionId, args: &[ExprId]) -> Option<ExprId> {
        if id == self.sp.set_global_var {
            return args.get(1).copied();
        }
        if id != self.sp.modify_global_var {
            return None;
        }
        let Expr::Literal(en, op) = self.p.expr(*args.get(1)?) else {
            return None;
        };
        let op = catalog().enum_(*en).variants[usize::from(*op)].ident;
        args.get(2).copied().filter(|_| MODIFIES.contains(&op))
    }

    fn action(&mut self, id: overrust_catalog::ActionId, args: &[ExprId]) {
        let stored = self.stored(id, args);
        for &e in args {
            match (self.named(e), stored) {
                (Some(v), Some(value)) => self.write(v, value),
                (Some(v), None) => self.not_a_number(v),
                (None, _) => {}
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
                    step,
                    body,
                    ..
                } => {
                    if player.is_none() {
                        self.write(var.0, *start);
                        self.write(var.0, *step);
                    }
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

    /// Leaves out what is written from a variable that is left out.
    fn solve(mut self) -> NumVars {
        let mut todo: Vec<usize> = (0..self.other.len()).filter(|&v| self.other[v]).collect();
        while let Some(v) = todo.pop() {
            let written = self.into.get_mut(v).map(std::mem::take).unwrap_or_default();
            for to in written {
                if !self.other.get(usize::from(to)).copied().unwrap_or(false) {
                    self.not_a_number(to);
                    todo.push(usize::from(to));
                }
            }
        }
        NumVars { other: self.other }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_syntax::Diagnostics;
    use overrust_workshop::parse_workshop;

    /// The globals among `v0` to `v5` that hold only numbers, by number.
    fn numbers(actions: &str) -> String {
        numbers_in("rule", actions)
    }

    /// The same, of a rule that starts with `rule`.
    fn numbers_in(rule: &str, actions: &str) -> String {
        let text = format!(
            "variables {{ global: 0: v0 1: v1 2: v2 3: v3 4: v4 5: v5 player: 0: pv }}\n\
             {rule}(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{actions}: {:?}", d.list);
        let vars = NumVars::of(&p);
        (0..6u16)
            .filter(|&v| vars.holds_number(v))
            .map(|v| v.to_string())
            .collect()
    }

    #[test]
    fn a_value_is_a_number_by_what_it_is() {
        for yes in [
            "2",
            "Count Of(All Players(All Teams)) - 1",
            "Global.v1 * 2 + 1",
            "If-Then-Else(Global.v1 == 2, 1, Global.v2)",
            "Min(Global.v1, 1)",
            "Global.v1 % 3",
            "Random Integer(2, 5)",
            "Round To Integer(Global.v1 / 2, Down)",
            "Server Load Average",
        ] {
            assert_eq!(numbers(&format!("Global.v0 = {yes};")), "012345", "{yes}");
        }
        for no in [
            "True",
            "Null",
            "Global.v1 == 2",
            "Global.v1 + True",
            "Null + 1",
            "Vector(1, 2, 3)",
            "Vector(1, 2, 3) * 2",
            "X Component Of(Vector(1, 2, 3))",
            "First Of(Array(1, 2))",
            "Global.v1[0]",
            "Event Player.pv",
            "And(1, 1)",
            "If-Then-Else(Global.v1 == 2, 1, False)",
            "Max(1, Global.v1 == 2)",
            "Absolute Value(True)",
            // As `Random Integer(False, True)`, not read as a number (F1c).
            "Random Integer(0, 1)",
            "Event Player",
            "Custom String(\"1\")",
            "Empty Array",
        ] {
            assert_eq!(numbers(&format!("Global.v0 = {no};")), "12345", "{no}");
        }
    }

    #[test]
    fn every_kind_of_write_counts() {
        for yes in [
            "Global.v0 += 2;",
            "Modify Global Variable(v0, Max, Global.v1);",
            // The stop is not stored.
            "For Global Variable(v0, 0, True, 1); End;",
            "For Player Variable(Host Player, pv, False, 4, True); End;",
            "Host Player.pv = True;",
        ] {
            assert_eq!(numbers(yes), "012345", "{yes}");
        }
        for no in [
            "Global.v0 += True;",
            "Global.v0 *= Vector(1, 2, 3);",
            "Modify Global Variable(v0, Append To Array, 1);",
            "Modify Global Variable(v0, Remove From Array By Index, 1);",
            "Global.v0[0] = 1;",
            "Global.v0[0] += 1;",
            "Chase Global Variable At Rate(v0, 5, 1, Destination And Rate);",
            "Chase Global Variable Over Time(v0, 5, 1, Destination And Duration);",
            "For Global Variable(v0, False, 4, 1); End;",
            "For Global Variable(v0, 0, 4, True); End;",
            "If(Global.v1 == 0); Else If(Global.v1 == 1); Else; Global.v0 = True; End;",
            "If(Global.v1 == 0); Else If(Global.v1 == 1); Global.v0 = True; End;",
            "While(Global.v1 == 0); Global.v0 = Null; End;",
            "For Global Variable(v1, 0, 4, 1); Global.v0 = Null; End;",
        ] {
            assert_eq!(numbers(no), "12345", "{no}");
        }
        // One in a disabled rule too.
        assert_eq!(numbers_in("disabled rule", "Global.v0 = True;"), "12345");
    }

    #[test]
    fn what_is_written_from_another_goes_with_it() {
        // Round a cycle of numbers.
        let cycle = "Global.v0 = Global.v1 + 1; Global.v1 = Global.v2; Global.v2 = Global.v0;";
        assert_eq!(numbers(cycle), "012345");
        // A Bool put in anywhere on it, first or last.
        assert_eq!(numbers(&format!("{cycle} Global.v2 = True;")), "345");
        assert_eq!(numbers(&format!("Global.v1 = True; {cycle}")), "345");
        // Copied into two others: both go.
        let two = "Global.v1 = True; Global.v0 = Global.v1; Global.v2 = Global.v1;";
        assert_eq!(numbers(two), "345");
        // Not the other way: what `v0` is written from stays.
        assert_eq!(numbers("Global.v0 = Global.v1; Global.v0 = True;"), "12345");
    }

    #[test]
    fn the_lists_name_what_the_catalog_has() {
        let c = catalog();
        for n in COUNTS.iter().chain(COMPUTED).chain(ARITHMETIC) {
            assert!(c.value_by_ident(n).is_some(), "{n}");
        }
        let id = Special::get().operation;
        for n in MODIFIES {
            assert!(c.enum_(id).variants.iter().any(|v| v.ident == *n), "{n}");
        }
    }
}
