//! W0115: what a subroutine that a global rule runs uses of the event
//! player itself, and the tests for a player that guard a use.

use super::{
    Body, GlobalRules, Uses, at_rules, bodies, holders, is_event_player, listed, run_by,
    run_by_global, writes,
};
use crate::Options;
use crate::goal::Goal;
use crate::lower::{self, Lowered, SubFn};
use crate::passes::Passes;
use overrust_catalog::{Ty, ValueId, catalog};
use overrust_syntax::ast::Ast;
use overrust_syntax::{Diagnostic, Diagnostics, Interner, SourceMap, Span};
use overrust_workshop::Special;
use overrust_workshop::check::{is_event_value, stmt_exprs};
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Rule, Src, Stmt, SubIdx, VarIdx, VarScope};
use std::collections::{HashMap, HashSet};

/// The code, which `#[allow]` on the subroutine takes.
pub const CODE: &str = "W0115";

/// What a compilation is made from.
pub struct Source<'a> {
    pub ast: &'a Ast,
    pub sm: &'a SourceMap,
    pub opts: &'a Options,
    /// How it is lowered, with no function made a subroutine by the
    /// compiler.
    pub with: lower::With,
}

/// W0115 for each subroutine a global rule runs, directly or not, that
/// itself uses the event player or another value of a player event with no
/// test for a player around it. One that has E0504 is left out: the rules
/// named there are these and perhaps more (a call under a test counts).
///
/// It is judged on the program as the default build has it. `--goal size`
/// makes subroutines of functions the program calls, and `--no-opt` keeps
/// variables that stand between a use and its test: neither is to change
/// what is said, which functions are named or what `#[allow]` is for. Only a
/// build in which no use is left in what a global rule runs says nothing
/// without a look at the default one: its output has nothing to warn of.
///
/// Apart from [`super::global_rules`] because `--goal size` weighs what a
/// choice of subroutines makes the checks say, and this must not change
/// the code.
pub fn event_reads(
    l: &Lowered,
    int: &mut Interner,
    from: &Source,
    found: &GlobalRules,
    diags: &mut Diagnostics,
) {
    let named = |i: usize| -> &[()] {
        let sub = matches!(l.rules[i].event, EventHeader::Subroutine(_));
        if sub && found.bodies[i].names {
            &[()]
        } else {
            &[]
        }
    };
    if run_by_global(l, &found.bodies, named, |_| true).is_empty() {
        return;
    }
    if is_default(from.opts) {
        return report(l, int, &found.bodies, &found.refused, diags);
    }
    match default_build(int, from, diags) {
        Some((l, bodies)) => report(&l, int, &bodies, &found.refused, diags),
        None => report(l, int, &found.bodies, &found.refused, diags),
    }
}

/// Whether the program is, up to here, as the default build makes it.
fn is_default(opts: &Options) -> bool {
    opts.optimize && opts.passes.off().is_empty() && opts.goal != Goal::Size
}

/// The program as the default build has it here; `None` if it has an error
/// this build does not have.
fn default_build(
    int: &mut Interner,
    from: &Source,
    said: &Diagnostics,
) -> Option<(Lowered, Vec<Body>)> {
    let opts = Options {
        optimize: true,
        passes: Passes::default(),
        goal: Goal::default(),
        ..*from.opts
    };
    let mut said = said.clone();
    let before = said.error_count();
    let mut l = lower::lower_with_test(from.ast, int, from.sm, &mut said, from.with);
    if said.error_count() > before {
        return None;
    }
    crate::folded(&mut l, &opts);
    let bodies = bodies(&l);
    Some((l, bodies))
}

/// Says W0115 of the program `l`.
fn report(
    l: &Lowered,
    int: &Interner,
    bodies: &[Body],
    refused: &HashSet<Span>,
    diags: &mut Diagnostics,
) {
    let of: HashMap<SubIdx, &SubFn> = l.sub_fns.iter().map(|f| (f.sub, f)).collect();
    let function = |r: &Rule| match r.event {
        EventHeader::Subroutine(s) => of.get(&s).copied(),
        _ => None,
    };
    // A copy the compiler made is told of as the subroutine it is of: each
    // of them stands for the first that has a use.
    let mut first: HashMap<SubIdx, usize> = HashMap::new();
    let own: Vec<Option<usize>> = (l.rules.iter().enumerate())
        .map(|(i, r)| {
            let f = function(r)?;
            let at = r.origin?;
            let allowed =
                (l.allows.iter()).any(|&(sp, c)| c == CODE && sp.lo <= at.lo && at.lo < sp.hi);
            let quiet = allowed || refused.contains(&at) || bodies[i].lost.is_empty();
            (!quiet).then(|| *first.entry(f.of).or_insert(i))
        })
        .collect();
    for (i, by) in run_by_global(l, bodies, |i| own[i].as_slice(), |open| open) {
        if let Some(f) = function(&l.rules[i]) {
            diags.push(reads_no_player(
                l,
                int,
                f,
                &l.rules[i],
                &bodies[i].lost,
                &by,
            ));
        }
    }
}

/// W0115 for the subroutine `sub` of the function `f`, which uses `lost` and
/// which the global rules `by` run.
fn reads_no_player(
    l: &Lowered,
    int: &Interner,
    f: &SubFn,
    sub: &Rule,
    lost: &[(Lost, Option<Span>)],
    by: &[&Rule],
) -> Diagnostic {
    let var = |v: VarIdx| match l.players.iter().find(|p| p.idx == v) {
        Some(p) => format!("the event player's `{}`", int.resolve(p.name)),
        None => "a variable of the event player".into(),
    };
    let (mut reads, mut writes) = (Vec::new(), Vec::new());
    for (what, _) in lost {
        match *what {
            Lost::Value(v) => reads.push(format!("`{}()`", catalog().value(v).ident)),
            Lost::Read(v) => reads.push(var(v)),
            Lost::Write(v) => writes.push(var(v)),
        }
    }
    let does: Vec<String> = [("reads", reads), ("writes", writes)]
        .iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(verb, names)| format!("{verb} {}", listed(names)))
        .collect();
    // A parameter of a `#[subroutine(player)]` is kept on the event player:
    // with one, this would be E0504.
    let pass = if f.on_player {
        "pass the player in and write `#[subroutine]` for `#[subroutine(player)]`"
    } else {
        "pass the player in"
    };
    let at = lost.first().and_then(|u| u.1).or(sub.origin);
    let mut d = Diagnostic::warning(
        CODE,
        format!("`{}` {}, and {}", f.name, does.join(" and "), run_by(by)),
        at.unwrap_or(Span::DUMMY),
    )
    .with_note("run by a global rule, what it reads there is 0 and what it writes is lost: the simulator does this, it was not measured in game")
    .with_help(format!("test for a player first, as `if entity_exists(event_player()) {{ .. }}`, {pass}, or run it from player rules only; where that is meant, `#[allow(W0115)]` on the subroutine silences this"));
    if let Some(r) = by.iter().find(|r| r.origin.is_none()) {
        d = d.with_note(format!(
            "\"{}\" is the compiler's: it gives globals their initial values",
            r.name
        ));
    }
    at_rules(d, by)
}

/// Whether `list` can go on past an action that leaves it: it counts
/// actions to jump over, or writes a block action by action (`r#if(..)`).
pub(super) fn jumps(list: &[Stmt]) -> bool {
    fn flat(list: &[Stmt]) -> bool {
        let sp = Special::get();
        let block = [
            sp.r#if,
            sp.else_if,
            sp.end,
            sp.r#while,
            sp.for_global_var,
            sp.for_player_var,
        ];
        list.iter().any(|s| match s {
            Stmt::Action { id, .. } => block.contains(id),
            Stmt::If {
                then, elifs, els, ..
            } => {
                flat(then) || elifs.iter().any(|(_, b)| flat(b)) || els.as_deref().is_some_and(flat)
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => flat(body),
        })
    }
    Special::get().counted_jumps(list) || flat(list)
}

/// The statement `src` is from, or the call that the functions inlined
/// around it start from.
pub(super) fn outermost(l: &Lowered, src: Src) -> Option<Span> {
    let mut o = l.b.prog.origin_of(src)?;
    while let Some(up) = l.b.prog.origin_of(o.parent) {
        o = up;
    }
    Some(o.span)
}

/// What a rule uses of a player event, which a global rule does not have.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Lost {
    /// `Event Player`, `Victim`, ...
    Value(ValueId),
    /// A declared variable of `Event Player`.
    Read(VarIdx),
    Write(VarIdx),
}

/// The locals of [`holders`] that one rule alone uses and only ever sets to
/// `Event Player` as such: there one is another name for it. (A parameter
/// or a result is used by two, the caller and the subroutine.)
pub(super) fn player_locals(l: &Lowered) -> HashSet<VarIdx> {
    let mut held = holders(l);
    if held.is_empty() {
        return held;
    }
    let mut user: HashMap<VarIdx, usize> = HashMap::new();
    let mut dropped: Vec<VarIdx> = Vec::new();
    for (i, r) in l.rules.iter().enumerate() {
        let mut sets = Vec::new();
        writes(l, &r.actions, &mut sets);
        let plain = |e: Option<ExprId>| e.is_some_and(|e| is_event_player(l, e));
        dropped.extend(sets.iter().filter(|s| !plain(s.1)).map(|s| s.0));
        let mut todo = r.conditions.clone();
        stmt_exprs(&r.actions, &mut todo);
        while let Some(e) = todo.pop() {
            match l.b.prog.expr(e) {
                Expr::Value(_, args) => todo.extend(args.iter().copied()),
                Expr::Player(p, _) => todo.push(*p),
                Expr::Global(v) | Expr::VarRef(VarScope::Global, v)
                    if held.contains(v) && *user.entry(*v).or_insert(i) != i =>
                {
                    dropped.push(*v);
                }
                _ => {}
            }
        }
    }
    for v in dropped {
        held.remove(&v);
    }
    held
}

impl Uses<'_> {
    /// Whether `e` is `Event Player` or a local that stands for it.
    pub(super) fn is_player(&self, l: &Lowered, e: ExprId) -> bool {
        is_event_player(l, e)
            || matches!(l.b.prog.expr(e), Expr::Global(v) if self.locals.contains(v))
    }

    /// Whether `e` is surely null in a global rule: a player its event
    /// would give (`Event Player`, `Attacker`, ..), or a local that holds
    /// the event player. Such a local is a global variable that a run for a
    /// player sets too, so only one this run has set since its last wait is.
    fn no_player(&self, l: &Lowered, e: ExprId) -> bool {
        match l.b.prog.expr(e) {
            Expr::Value(f, _) => is_event_value(*f) && catalog().value(*f).ret == Ty::PLAYER,
            Expr::Global(v) => self.fresh.has(*v),
            _ => false,
        }
    }

    /// Whether the action `s` sets a local that stands for the event
    /// player, which uses nothing of it yet.
    pub(super) fn names_player(&mut self, l: &Lowered, s: &Stmt) -> bool {
        let Stmt::Action { id, args, .. } = s else {
            return false;
        };
        if *id != Special::get().set_global_var {
            return false;
        }
        let Expr::VarRef(_, v) = l.b.prog.expr(args[0]) else {
            return false;
        };
        let named = self.locals.contains(v);
        if named {
            self.names = true;
            self.fresh.add(*v);
        }
        named
    }

    /// What the comparison of `args` gives with no event player, if it is
    /// of a player of the event with null.
    fn compares_to_null(&self, l: &Lowered, args: &[ExprId]) -> Option<bool> {
        let sp = Special::get();
        let [x, op, y] = args[..] else { return None };
        let null = |e| matches!(l.b.prog.expr(e), Expr::Value(f, _) if *f == sp.null);
        if !(self.no_player(l, x) && null(y) || null(x) && self.no_player(l, y)) {
            return None;
        }
        let Expr::Literal(_, op) = l.b.prog.expr(op) else {
            return None;
        };
        match catalog().enum_(sp.operator).variants[usize::from(*op)].wname {
            "==" => Some(true),
            "!=" => Some(false),
            _ => None,
        }
    }

    /// What the test `e` gives where there is no event player (`Event
    /// Player` is null), if its form is one that says so whatever the rest
    /// of the game is like. A local in [`Uses::fresh`] is as good.
    pub(super) fn alone(&mut self, l: &Lowered, e: ExprId) -> Option<bool> {
        let sp = Special::get();
        let Expr::Value(f, a) = l.b.prog.expr(e) else {
            return None;
        };
        if self.jumps {
            return None;
        }
        if *f == sp.entity_exists {
            return self.no_player(l, *a.first()?).then_some(false);
        }
        if *f == sp.compare {
            return self.compares_to_null(l, a);
        }
        if ![sp.and, sp.or, sp.not].contains(f) {
            return None;
        }
        let version = self.fresh.version();
        if let Some(&(of, k)) = self.known.get(&e)
            && of == version
        {
            return k;
        }
        let mut of = |i: usize| a.get(i).and_then(|&x| self.alone(l, x));
        let (x, y) = (of(0), of(1));
        let k = if *f == sp.not {
            x.map(|b| !b)
        } else {
            // `false` settles an `And`, `true` an `Or`.
            let settles = *f == sp.or;
            match (x, y) {
                _ if x == Some(settles) || y == Some(settles) => Some(settles),
                (Some(_), Some(_)) => Some(!settles),
                _ => None,
            }
        };
        self.known.insert(e, (version, k));
        k
    }

    pub(super) fn lose(&mut self, what: Lost) {
        if !self.lost.iter().any(|u| u.0 == what) {
            self.lost.push((what, self.here));
        }
    }
}
