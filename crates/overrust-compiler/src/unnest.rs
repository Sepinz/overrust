//! No array function with a per-element argument inside another's.
//!
//! The game refuses a paste in which `Filtered Array`, `Mapped Array`,
//! `Sorted Array`, `Is True For All` or `Is True For Any` stands inside the
//! per-element argument (the condition, mapping or rank) of another, at any
//! depth: "Cannot nest more than 1 level for some of the values in this
//! script" (sitting of 2026-12-09, `verify/struct-arrays.ow`). One in the
//! array argument (`Filtered Array(Mapped Array(a, ..), ..)`) is believed
//! fine and is left alone. The exact rule is not known; see
//! `docs/qualification/phase2-nesting.md`.
//!
//! This pass runs last, on the final IR, whatever put the nesting there
//! (user code such as `a.any(|x| b.max_by(..) == x)`, struct-array
//! lowering, the optimiser). A per-element argument is evaluated once per
//! element, but a part of it that does not read the element (or its index)
//! has the same value every time, and no value has a side effect or an
//! error (check A5). So that part is evaluated into a temporary global
//! before the statement and read there:
//!
//! ```text
//! Is True For Any(a, b[Last Of(Sorted(..))] == Current Array Element)
//!   =>  _nest0 = b[Last Of(Sorted(..))];
//!       Is True For Any(a, _nest0 == Current Array Element)
//! ```
//!
//! The largest such part is taken, so the temporary replaces the whole
//! subexpression. Temporaries are free global slots, shared by all rules:
//! the assignment is the action just before its reader, so no other rule
//! runs between them.
//!
//! What cannot be moved is an error (E0535), never refused output:
//!
//! * an inner function that reads the outer element (or index) in its
//!   array argument: the Workshop's `Current Array Element` is always the
//!   innermost, and such a function cannot be moved out of the outer;
//! * an inner function that draws a random value: each element would draw
//!   its own, a temporary one for all;
//! * a place no action can come before, or that is evaluated again and
//!   again: a rule condition, a `while` condition, `Wait Until`, a `for`
//!   header, and the arguments of HUDs, effects and other actions that keep
//!   re-evaluating them (a temporary would be read after other rules have
//!   reused it);
//! * a rule whose `Skip` counts actions: inserting one would move where it
//!   lands;
//! * no free global slot.

use crate::hoist::random_values;
use overrust_catalog::{ActionId, ValueId, catalog};
use overrust_syntax::{Diagnostic, Diagnostics, FxHashMap, Span};
use overrust_workshop::check::{lambda_context, lambda_functions, nested_lambdas_in_rule};
use overrust_workshop::ir::{Expr, ExprId, Program, Rule, Stmt, VarIdx, VarScope};

/// The diagnostic code of a nesting that cannot be moved out.
pub const CODE: &str = "E0535";

/// What an expression holds, for the pass.
#[derive(Clone, Copy, Default)]
struct Info {
    /// Holds an array function with a per-element argument.
    has_lambda: bool,
    /// Reads `Current Array Element` or `Index` of an array function
    /// outside it.
    free_ctx: bool,
    random: bool,
    /// Has an array function inside the per-element argument of another.
    nested: bool,
}

/// Why a nesting cannot be moved out.
enum Refusal {
    ReadsElement,
    Random,
    Place(&'static str),
    CountedJumps,
    NoSlot,
}

struct Unnest<'a> {
    p: &'a mut Program,
    info: FxHashMap<ExprId, Info>,
    random: &'static [ValueId],
    set_global: ActionId,
    wait_until: ActionId,
    /// Free global slots.
    free: Vec<u16>,
    /// Slots used by the statement being rewritten, and most of any.
    used: usize,
    peak: usize,
    /// Assignments to place before the statement: slot and value.
    pre: Vec<(u16, ExprId)>,
    /// Slot of each value assigned for the statement.
    lifted: FxHashMap<ExprId, u16>,
    refused: Option<Refusal>,
    moved: usize,
}

/// Moves every array function out of the per-element argument of another,
/// or reports E0535 where that cannot be done. Returns how many values it
/// moved into temporaries.
pub fn unnest(p: &mut Program, diags: &mut Diagnostics) -> usize {
    let c = catalog();
    let free: Vec<u16> = (0..128u16)
        .filter(|&i| {
            p.global_names
                .get(usize::from(i))
                .is_none_or(|x| x.is_none())
        })
        .collect();
    let mut u = Unnest {
        info: FxHashMap::default(),
        random: random_values(),
        set_global: c.action_by_ident("set_global_var").expect("set_global_var"),
        wait_until: c.action_by_ident("wait_until").expect("wait_until"),
        free,
        used: 0,
        peak: 0,
        pre: Vec::new(),
        lifted: FxHashMap::default(),
        refused: None,
        moved: 0,
        p,
    };
    let mut rules = std::mem::take(&mut u.p.rules);
    for r in &mut rules {
        u.rule(r, diags);
    }
    u.p.rules = rules;
    let peak = u.peak;
    let slots: Vec<u16> = u.free[..peak].to_vec();
    let moved = u.moved;
    for t in slots {
        let i = usize::from(t);
        if p.global_names.len() <= i {
            p.global_names.resize(i + 1, None);
        }
        // A user variable may already be called `_nestN`.
        let mut name = format!("_nest{t}");
        let mut k = 2;
        while p.global_names.iter().flatten().any(|n| *n == name) {
            name = format!("_nest{t}_{k}");
            k += 1;
        }
        p.global_names[i] = Some(name);
    }
    moved
}

/// The final check: nothing is left nested. A failure is a compiler bug
/// (a debug assertion), reported as E0535 so no refused output is written.
/// A program the pass has refused (or any program with an error) is not
/// checked: it leaves the nesting where it is and writes no output.
pub fn verify(p: &Program, diags: &mut Diagnostics) {
    if diags.has_errors() {
        return;
    }
    for r in &p.rules {
        let left = nested_lambdas_in_rule(p, r);
        debug_assert!(
            left.is_empty(),
            "rule `{}` still nests an array function in another's per-element argument",
            r.name
        );
        if !left.is_empty() {
            diags.push(
                Diagnostic::error(
                    CODE,
                    format!(
                        "internal error: rule `{}` still has an array function inside the closure of another",
                        r.name
                    ),
                    r.origin.unwrap_or(Span::DUMMY),
                )
                .with_note("the game refuses such a paste (\"Cannot nest more than 1 level\")"),
            );
        }
    }
}

impl Unnest<'_> {
    fn info(&mut self, e: ExprId) -> Info {
        if let Some(i) = self.info.get(&e) {
            return *i;
        }
        let i = match self.p.expr(e).clone() {
            Expr::Value(v, args) => {
                let lambda = lambda_functions().contains(&v);
                let mut i = Info {
                    has_lambda: lambda,
                    free_ctx: lambda_context().contains(&v),
                    random: self.random.contains(&v),
                    nested: false,
                };
                for (k, &a) in args.iter().enumerate() {
                    let c = self.info(a);
                    let slot = lambda && k >= 1;
                    i.has_lambda |= c.has_lambda;
                    i.random |= c.random;
                    // A per-element argument binds the element.
                    i.free_ctx |= c.free_ctx && !slot;
                    i.nested |= c.nested || (slot && c.has_lambda);
                }
                i
            }
            Expr::Player(pl, _) => self.info(pl),
            _ => Info::default(),
        };
        self.info.insert(e, i);
        i
    }

    fn nested(&mut self, e: ExprId) -> bool {
        self.info(e).nested
    }

    fn refuse(&mut self, r: Refusal) {
        self.refused.get_or_insert(r);
    }

    /// `e`, in a place outside every per-element argument, with each
    /// nesting moved out into the temporaries in `pre`.
    fn top(&mut self, e: ExprId) -> ExprId {
        if !self.nested(e) {
            return e;
        }
        match self.p.expr(e).clone() {
            Expr::Value(v, args) => {
                let lambda = lambda_functions().contains(&v);
                let new: Vec<ExprId> = args
                    .iter()
                    .enumerate()
                    .map(|(k, &a)| {
                        if lambda && k >= 1 {
                            self.slot(a)
                        } else {
                            self.top(a)
                        }
                    })
                    .collect();
                if *args == *new {
                    e
                } else {
                    self.p.add(Expr::Value(v, new.into()))
                }
            }
            Expr::Player(pl, var) => {
                let n = self.top(pl);
                if n == pl {
                    e
                } else {
                    self.p.add(Expr::Player(n, var))
                }
            }
            _ => e,
        }
    }

    /// `e`, in a per-element argument, with each array function in it
    /// replaced by a read of a temporary, the largest part that does not
    /// read the element at a time.
    fn slot(&mut self, e: ExprId) -> ExprId {
        let i = self.info(e);
        if !i.has_lambda {
            return e;
        }
        if !i.free_ctx && !i.random {
            let v = self.top(e);
            return self.lift(v);
        }
        match self.p.expr(e).clone() {
            Expr::Value(v, args) => {
                if lambda_functions().contains(&v) {
                    // This function itself reads the element, or draws.
                    self.refuse(if i.free_ctx {
                        Refusal::ReadsElement
                    } else {
                        Refusal::Random
                    });
                    return e;
                }
                let new: Vec<ExprId> = args.iter().map(|&a| self.slot(a)).collect();
                if *args == *new {
                    e
                } else {
                    self.p.add(Expr::Value(v, new.into()))
                }
            }
            Expr::Player(pl, var) => {
                let n = self.slot(pl);
                if n == pl {
                    e
                } else {
                    self.p.add(Expr::Player(n, var))
                }
            }
            _ => e,
        }
    }

    /// A read of a temporary that holds `v`, assigned before the statement.
    fn lift(&mut self, v: ExprId) -> ExprId {
        let t = if let Some(&t) = self.lifted.get(&v) {
            t
        } else {
            let Some(&t) = self.free.get(self.used) else {
                self.refuse(Refusal::NoSlot);
                return v;
            };
            self.used += 1;
            self.peak = self.peak.max(self.used);
            self.pre.push((t, v));
            self.lifted.insert(v, t);
            self.moved += 1;
            t
        };
        self.p.add(Expr::Global(VarIdx(t)))
    }

    fn begin(&mut self) {
        self.used = 0;
        self.pre.clear();
        self.lifted.clear();
        self.refused = None;
    }

    /// The assignments gathered for the statement just rewritten.
    fn assignments(&mut self, src: overrust_workshop::Src, disabled: bool) -> Vec<Stmt> {
        let pre = std::mem::take(&mut self.pre);
        pre.into_iter()
            .map(|(t, v)| {
                let target = self.p.add(Expr::VarRef(VarScope::Global, VarIdx(t)));
                Stmt::Action {
                    id: self.set_global,
                    args: Box::new([target, v]),
                    disabled,
                    comment: None,
                    src,
                }
            })
            .collect()
    }

    fn rule(&mut self, r: &mut Rule, diags: &mut Diagnostics) {
        let rule_span = r.origin.unwrap_or(Span::DUMMY);
        self.begin();
        if r.conditions.iter().any(|&c| self.nested(c)) {
            self.refuse(Refusal::Place("a rule condition"));
            self.report(rule_span, &r.name, diags);
        }
        let jumps = overrust_workshop::Special::get().counted_jumps(&r.actions);
        let actions = std::mem::take(&mut r.actions);
        r.actions = self.block(actions, rule_span, &r.name, jumps, diags);
    }

    fn block(
        &mut self,
        stmts: Vec<Stmt>,
        span: Span,
        rule: &str,
        jumps: bool,
        diags: &mut Diagnostics,
    ) -> Vec<Stmt> {
        let mut out = Vec::with_capacity(stmts.len());
        for s in stmts {
            let at = self.span_of(s.src(), span);
            self.stmt(s, at, rule, jumps, diags, &mut out);
        }
        out
    }

    fn span_of(&self, src: overrust_workshop::Src, default: Span) -> Span {
        self.p.origin_of(src).map_or(default, |o| o.span)
    }

    fn stmt(
        &mut self,
        s: Stmt,
        at: Span,
        rule: &str,
        jumps: bool,
        diags: &mut Diagnostics,
        out: &mut Vec<Stmt>,
    ) {
        match s {
            Stmt::Action {
                id,
                args,
                disabled,
                comment,
                src,
            } => {
                if !args.iter().any(|&a| self.nested(a)) {
                    out.push(Stmt::Action {
                        id,
                        args,
                        disabled,
                        comment,
                        src,
                    });
                    return;
                }
                self.begin();
                if catalog().action(id).reevaluates() {
                    self.refuse(Refusal::Place(
                        "an action that keeps evaluating its arguments",
                    ));
                } else if id == self.wait_until {
                    self.refuse(Refusal::Place("a `wait_until` condition"));
                } else if jumps {
                    self.refuse(Refusal::CountedJumps);
                }
                let new: Vec<ExprId> = args.iter().map(|&a| self.top(a)).collect();
                if self.report(at, rule, diags) {
                    out.push(Stmt::Action {
                        id,
                        args,
                        disabled,
                        comment,
                        src,
                    });
                    return;
                }
                out.extend(self.assignments(src, disabled));
                out.push(Stmt::Action {
                    id,
                    args: new.into(),
                    disabled,
                    comment,
                    src,
                });
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                src,
            } => {
                let any = self.nested(cond) || elifs.iter().any(|(c, _)| self.nested(*c));
                let (mut cond, mut elifs) = (cond, elifs);
                if any {
                    self.begin();
                    if jumps {
                        self.refuse(Refusal::CountedJumps);
                    }
                    // Every condition is evaluated in turn with nothing
                    // run between them, so all can be assigned first.
                    let (nc, ne) = (
                        self.top(cond),
                        elifs
                            .iter()
                            .map(|(c, _)| self.top(*c))
                            .collect::<Vec<ExprId>>(),
                    );
                    if !self.report(at, rule, diags) {
                        out.extend(self.assignments(src, false));
                        cond = nc;
                        for ((c, _), n) in elifs.iter_mut().zip(ne) {
                            *c = n;
                        }
                    }
                }
                let then = self.block(then, at, rule, jumps, diags);
                let elifs = elifs
                    .into_iter()
                    .map(|(c, b)| (c, self.block(b, at, rule, jumps, diags)))
                    .collect();
                let els = els.map(|b| self.block(b, at, rule, jumps, diags));
                out.push(Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    src,
                });
            }
            Stmt::While { cond, body, src } => {
                if self.nested(cond) {
                    self.begin();
                    self.refuse(Refusal::Place("a `while` condition"));
                    self.report(at, rule, diags);
                }
                let body = self.block(body, at, rule, jumps, diags);
                out.push(Stmt::While { cond, body, src });
            }
            Stmt::For {
                player,
                var,
                start,
                stop,
                step,
                body,
                src,
            } => {
                let head = player
                    .iter()
                    .copied()
                    .chain([start, stop, step])
                    .any(|e| self.nested(e));
                if head {
                    self.begin();
                    self.refuse(Refusal::Place("the range of a `for` loop"));
                    self.report(at, rule, diags);
                }
                let body = self.block(body, at, rule, jumps, diags);
                out.push(Stmt::For {
                    player,
                    var,
                    start,
                    stop,
                    step,
                    body,
                    src,
                });
            }
        }
    }

    /// Reports the refusal, if there is one; true if there was.
    fn report(&mut self, at: Span, rule: &str, diags: &mut Diagnostics) -> bool {
        let Some(r) = self.refused.take() else {
            return false;
        };
        let code = if matches!(r, Refusal::NoSlot) {
            "E0500"
        } else {
            CODE
        };
        let (msg, note, help) = match r {
            Refusal::ReadsElement => (
                "an array operation inside the closure of another reads the outer element".to_string(),
                "the Workshop does not allow an array function with a condition, mapping or rank inside another's (\"Cannot nest more than 1 level\"), and its `Current Array Element` is always the innermost one",
                "compute the inner value first, in a `let` before the statement, or use a loop",
            ),
            Refusal::Random => (
                "an array operation that draws a random value inside the closure of another".to_string(),
                "the Workshop does not allow an array function with a condition, mapping or rank inside another's, so it would be drawn once instead of once per element",
                "draw it first, in a `let` before the statement",
            ),
            Refusal::Place(place) => (
                format!("an array operation inside the closure of another, in {place}"),
                "the Workshop does not allow an array function with a condition, mapping or rank inside another's (\"Cannot nest more than 1 level\"); the compiler computes it first into a temporary, which needs an action before this one, and none can come before or run again with it here",
                "compute the inner value first, in a `let` before the statement",
            ),
            Refusal::CountedJumps => (
                "an array operation inside the closure of another, in a rule that skips by counting actions".to_string(),
                "the compiler computes the inner one first into a temporary, which adds an action and moves where the `skip` lands",
                "compute the inner value first, in a variable set before the statement",
            ),
            Refusal::NoSlot => (
                "out of variables: no global slot is free for moving an array operation out of the closure of another".to_string(),
                "the compiler computes it first into a temporary global",
                "use fewer global variables",
            ),
        };
        diags.push(
            Diagnostic::error(code, format!("{msg} (rule `{rule}`)"), at)
                .with_note(note)
                .with_help(help),
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_workshop::check::nested_lambda_count;
    use overrust_workshop::sim::{Config, simulate};
    use overrust_workshop::{EmitOptions, parse_workshop};

    const A: &str = "Global.a";
    const B: &str = "Global.b";

    fn program(actions: &str, conditions: &str) -> Program {
        let text = format!(
            "variables\n{{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: result\n\t\t3: other\n}}\n\n\
             rule(\"setup\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n\
             \t\tGlobal.a = Array(1, 2, 3, 4, 5);\n\t\tGlobal.b = Array(2, 4);\n\t}}\n}}\n\n\
             rule(\"probe\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n{conditions}\
             \tactions\n\t{{\n\t\tWait(0.1, Ignore Condition);\n{actions}\t}}\n}}\n"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}\n{text}", d.list);
        p
    }

    fn actions(lines: &[&str]) -> String {
        lines.iter().map(|l| format!("\t\t{l}\n")).collect()
    }

    fn run(p: &mut Program) -> (Diagnostics, usize) {
        let mut d = Diagnostics::new();
        let n = unnest(p, &mut d);
        (d, n)
    }

    fn text(p: &Program) -> String {
        overrust_workshop::emit::emit_checked(p, EmitOptions::default()).0
    }

    fn globals(p: &Program) -> Vec<(String, String)> {
        let cfg = Config {
            ticks: 120,
            ..Config::default()
        };
        simulate(p, &cfg)
            .globals
            .into_iter()
            .filter(|(n, _)| !n.starts_with("_nest"))
            .map(|(n, v)| (n, v.to_string()))
            .collect()
    }

    /// The program after the pass, which must hold nothing nested and
    /// leave every variable the program has as it was.
    fn unnested(actions_text: &str, conditions: &str) -> (Program, usize) {
        let mut p = program(actions_text, conditions);
        let before = globals(&p);
        let (d, n) = run(&mut p);
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(nested_lambda_count(&p), 0, "{}", text(&p));
        assert_eq!(globals(&p), before);
        (p, n)
    }

    #[test]
    fn an_inner_function_that_ignores_the_outer_element_is_computed_first() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0));"
        );
        let p0 = program(&actions(&[&line]), "");
        assert_eq!(nested_lambda_count(&p0), 1);
        let (p, n) = unnested(&actions(&[&line]), "");
        assert_eq!(n, 1);
        let t = text(&p);
        // The largest part that ignores the element, the comparison too,
        // is assigned in the action just before the reader.
        assert!(
            t.contains("Global._nest4 = Count Of(Filtered Array(Global.b"),
            "{t}"
        );
        assert!(t.contains("Filtered Array(Global.a, Global._nest4)"), "{t}");
        let globals = globals(&p);
        assert!(
            globals.contains(&("result".into(), "5".into())),
            "{globals:?}"
        );
    }

    #[test]
    fn the_largest_part_that_ignores_the_element_is_moved() {
        // The index expression is moved whole, not just its function.
        let line = format!(
            "Global.result = Is True For Any({A}, {B}[Last Of(Sorted Array(Mapped Array({B}, Current Array Index), {B}[Current Array Element]))] == Current Array Element);"
        );
        let (p, n) = unnested(&actions(&[&line]), "");
        assert_eq!(n, 1);
        let t = text(&p);
        assert!(
            t.contains("Is True For Any(Global.a, Global._nest4 == Current Array Element)"),
            "{t}"
        );
    }

    #[test]
    fn one_inner_value_read_twice_is_computed_once() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Last Of(Sorted Array({B}, Current Array Element)) > Current Array Element && Last Of(Sorted Array({B}, Current Array Element)) < Current Array Element + 3));"
        );
        let (_, n) = unnested(&actions(&[&line]), "");
        assert_eq!(n, 1);
    }

    #[test]
    fn a_function_in_the_array_argument_is_not_moved() {
        let line = format!(
            "Global.result = Count Of(Filtered Array(Filtered Array(Mapped Array({A}, Current Array Index), Current Array Element > 1), Current Array Element < 4));"
        );
        let mut p = program(&actions(&[&line]), "");
        let before = text(&p);
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 0);
        assert_eq!(text(&p), before);
    }

    #[test]
    fn a_nest_inside_the_array_argument_of_another_is_moved() {
        let line = format!(
            "Global.result = Count Of(Filtered Array(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0), Current Array Element > 1));"
        );
        let (_, n) = unnested(&actions(&[&line]), "");
        assert_eq!(n, 1);
    }

    #[test]
    fn three_deep_moves_the_inner_ones_first() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Is True For Any({B}, Count Of(Filtered Array({A}, Current Array Element > 4)) > 0)));"
        );
        let (p, n) = unnested(&actions(&[&line]), "");
        // The whole `Is True For Any` is one part; it holds one function in
        // its own per-element argument, moved first.
        assert_eq!(n, 2);
        let t = text(&p);
        let first = t.find("Global._nest4 =").expect("inner");
        let second = t.find("Global._nest5 =").expect("outer");
        assert!(first < second, "{t}");
    }

    #[test]
    fn if_and_else_if_conditions_are_assigned_before_the_if() {
        let c1 = format!("Is True For Any({A}, Is True For Any({B}, Current Array Element > 9))");
        let c2 = format!("Is True For Any({A}, Is True For Any({B}, Current Array Element > 3))");
        let lines = [
            format!("If({c1});"),
            "\tGlobal.result = 1;".to_string(),
            format!("Else If({c2});"),
            "\tGlobal.result = 2;".to_string(),
            "End;".to_string(),
        ];
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (p, n) = unnested(&actions(&refs), "");
        assert_eq!(n, 2);
        let t = text(&p);
        assert!(
            t.find("Global._nest4 =").unwrap() < t.find("If(").unwrap(),
            "{t}"
        );
        assert!(
            t.find("Global._nest5 =").unwrap() < t.find("If(").unwrap(),
            "{t}"
        );
    }

    #[test]
    fn a_nest_in_a_body_is_assigned_in_the_body() {
        let c = format!("Is True For Any({A}, Is True For Any({B}, Current Array Element > 3))");
        let lines = [
            "If(Global.other == 0);".to_string(),
            format!("\tGlobal.result = {c};"),
            "End;".to_string(),
        ];
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (p, _) = unnested(&actions(&refs), "");
        let t = text(&p);
        assert!(
            t.find("If(").unwrap() < t.find("Global._nest4 =").unwrap(),
            "{t}"
        );
    }

    #[test]
    fn slots_are_shared_by_statements_and_named() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0))"
        );
        let l1 = format!("Global.result = {c};");
        let l2 = format!("Global.other = {c} + 1;");
        let (p, _) = unnested(&actions(&[&l1, &l2]), "");
        let t = text(&p);
        assert!(t.contains("4: _nest4"), "{t}");
        assert!(!t.contains("_nest5"), "{t}");
    }

    fn refused(actions_text: &str, conditions: &str) -> String {
        let mut p = program(actions_text, conditions);
        let (d, _) = run(&mut p);
        let e: Vec<_> = d.list.iter().filter(|d| d.code == CODE).collect();
        assert_eq!(e.len(), 1, "{:?}", d.list);
        e[0].message.clone()
    }

    #[test]
    fn an_inner_function_that_reads_the_outer_element_is_refused() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Is True For Any(Array(Current Array Element, 9), Current Array Element == 3)));"
        );
        let m = refused(&actions(&[&line]), "");
        assert!(m.contains("reads the outer element"), "{m}");
    }

    #[test]
    fn an_inner_function_that_draws_a_random_value_is_refused() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Count Of(Filtered Array(Randomized Array({B}), Current Array Element > 2)) > 0));"
        );
        let m = refused(&actions(&[&line]), "");
        assert!(m.contains("random"), "{m}");
    }

    #[test]
    fn a_draw_outside_the_inner_function_stays_per_element() {
        // The draw is made for each element still; only the function
        // inside it, which draws nothing, is moved.
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Random Value In Array(Filtered Array({B}, Current Array Element > 1)) > 2));"
        );
        let mut p = program(&actions(&[&line]), "");
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        assert_eq!(nested_lambda_count(&p), 0);
        let t = text(&p);
        assert!(t.contains("Random Value In Array(Global._nest4)"), "{t}");
    }

    #[test]
    fn places_without_an_action_before_them_are_refused() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0)) < 3"
        );
        let m = refused("", &format!("\tconditions\n\t{{\n\t\t{c};\n\t}}\n\n"));
        assert!(m.contains("a rule condition"), "{m}");
        let m = refused(
            &actions(&[
                &format!("While({c});"),
                "\tWait(0.25, Ignore Condition);",
                "End;",
            ]),
            "",
        );
        assert!(m.contains("`while` condition"), "{m}");
        let m = refused(&actions(&[&format!("Wait Until({c}, 3);")]), "");
        assert!(m.contains("wait_until"), "{m}");
        let hud = format!(
            "Create HUD Text(All Players(All Teams), Custom String(\"{{0}}\", {c}), Null, Null, Top, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility);"
        );
        let m = refused(&actions(&[&hud]), "");
        assert!(m.contains("keeps evaluating"), "{m}");
    }

    #[test]
    fn a_rule_that_skips_by_counting_is_refused() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0))"
        );
        let l = format!("Global.result = {c};");
        let m = refused(&actions(&["Skip(1);", &l]), "");
        assert!(m.contains("skips by counting"), "{m}");
    }

    #[test]
    fn a_user_variable_called_nest_keeps_its_name() {
        let text_in = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: result\n\t\t4: _nest4\n}\n\n\
             rule(\"probe\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\
             \t\tGlobal.result = Count Of(Filtered Array(Global.a, Count Of(Filtered Array(Global.b, Current Array Element > 2)) > 0));\n\t}\n}\n";
        let mut d = Diagnostics::new();
        let mut p = parse_workshop(text_in, 0, &mut d);
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        assert_eq!(p.global_names[4].as_deref(), Some("_nest4"));
        assert_eq!(p.global_names[3].as_deref(), Some("_nest3"));
    }

    #[test]
    fn the_final_check_reports_what_is_left() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0));"
        );
        let p = program(&actions(&[&line]), "");
        let mut d = Diagnostics::new();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| verify(&p, &mut d)));
        // A debug build asserts; a release build reports E0535.
        if cfg!(debug_assertions) {
            assert!(r.is_err());
        } else {
            assert!(d.list.iter().any(|d| d.code == CODE));
        }
    }

    #[test]
    fn an_else_if_condition_sees_what_was_set_before_the_if() {
        let c = format!("Is True For Any({A}, Is True For Any({B}, Current Array Element > 5))");
        let lines = [
            "Global.b = Array(7);".to_string(),
            "If(Global.other == 1);".to_string(),
            "\tGlobal.result = 1;".to_string(),
            format!("Else If({c});"),
            "\tGlobal.result = 2;".to_string(),
            "End;".to_string(),
        ];
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (p, _) = unnested(&actions(&refs), "");
        assert!(globals(&p).contains(&("result".into(), "2".into())));
        let t = text(&p);
        assert!(
            t.find("Global.b = Array(7)").unwrap() < t.find("Global._nest4 =").unwrap(),
            "{t}"
        );
    }

    #[test]
    fn a_statement_after_a_wait_reads_state_changed_across_the_wait() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0))"
        );
        let l = format!("Global.result = {c};");
        let (p, _) = unnested(
            &actions(&["Wait(0.5, Ignore Condition);", "Global.b = Array(1);", &l]),
            "",
        );
        assert!(globals(&p).contains(&("result".into(), "0".into())));
    }

    #[test]
    fn a_for_range_with_a_nest_is_refused() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0))"
        );
        let m = refused(
            &actions(&[&format!("For Global Variable(other, 0, {c}, 1);"), "End;"]),
            "",
        );
        assert!(m.contains("`for` loop"), "{m}");
    }

    #[test]
    fn no_free_global_slot_is_e0500() {
        let names: String = (0..128).map(|i| format!("\t\t{i}: v{i}\n")).collect();
        let text_in = format!(
            "variables\n{{\n\tglobal:\n{names}}}\n\nrule(\"probe\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n\
             \t\tGlobal.v2 = Count Of(Filtered Array(Global.v0, Count Of(Filtered Array(Global.v1, Current Array Element > 2)) > 0));\n\t}}\n}}\n"
        );
        let mut d = Diagnostics::new();
        let mut p = parse_workshop(&text_in, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let (d, _) = run(&mut p);
        assert!(d.list.iter().any(|d| d.code == "E0500"), "{:?}", d.list);
    }

    #[test]
    fn a_nest_through_a_player_variable_is_moved() {
        let text_in = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: result\n\n\tplayer:\n\t\t0: x\n}\n\n\
             rule(\"probe\")\n{\n\tevent\n\t{\n\t\tOngoing - Each Player;\n\t\tAll;\n\t\tAll;\n\t}\n\n\tactions\n\t{\n\
             \t\tGlobal.result = Count Of(Filtered Array(Global.a, Count Of(Filtered Array(Event Player.x, Current Array Element > 0)) > 0));\n\t}\n}\n";
        let mut d = Diagnostics::new();
        let mut p = parse_workshop(text_in, 0, &mut d);
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        assert_eq!(nested_lambda_count(&p), 0);
        assert!(text(&p).contains("Filtered Array(Event Player.x"));
    }
}
