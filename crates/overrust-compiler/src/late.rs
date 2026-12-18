//! Code the profile never ran, that a rule is waiting to reach.
//!
//! Hoisting and outlining price their moves from a profile of the first
//! 5 seconds ([`crate::PROFILE_TICKS`]). A statement it counted no entry of
//! says nothing of how often it runs: either it runs late, after a setup, a
//! countdown or a phase of the mode, or it is only not run: a rule for an
//! event the simulated players never cause, a branch never taken. Priced
//! from zero, a late loop looks free to call and not worth a temporary. A
//! longer profile tells the two apart, but in most programs the code stays
//! unreached and the time is lost: 60 seconds cost about 12 times the first
//! profile. So the passes look further only for code that can be shown to
//! wait for its start:
//!
//! * a rule with a thread parked in a timed `Wait` when the profile ends
//!   (`Profile::parked`) and actions after the last one that ran (its
//!   *tail*) is late, if the tail can be reached: the actions before it
//!   finish (no `while`, no `Loop`). Its tail first runs when the wait ends;
//! * a rule that never ran is late too when what a late rule's tail writes
//!   can make its conditions true: `wait(8); go = 1;` starts a rule
//!   `when go == 1`, and not a rule `when go == 2`. A condition on one
//!   variable is evaluated at the numbers the tails assign to it; any other
//!   write (`+=`, an array element, an expression) may be any value. The
//!   rule's own writes start the rules that read them in turn.
//!
//! A tail that calls a subroutine or starts a rule has the writes of that
//! subroutine's rule, which is late. Gates other than variables (the
//! match's time, an event, a player's state, a `Wait Until`) are not
//! followed: such code stays as unreached as the profile found it.
//!
//! When a move is priced by the work in late code, the program is profiled
//! again over [`LONGEST`] ticks, and the pass runs again from the start with
//! the two profiles merged ([`fill_unreached`]): the counts of the late
//! rules' actions that the first profile never counted come from the longer
//! one, and everything else keeps its count of the first, in the longer's
//! time base. The pass is a greedy search with a few temporaries, so a
//! decision about code the first profile saw can still change through what
//! the late code takes; the merge itself changes none of its counts or
//! rates. A program with no move in late code never simulates more.

use crate::envelope_of;
use crate::hoist::writes_of;
use overrust_catalog::{ActionId, ValueId, catalog};
use overrust_syntax::FxHashMap;
use overrust_syntax::intern::FxBuild;
use overrust_workshop::Special;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Rule, Stmt, SubIdx, VarScope};
use overrust_workshop::sim::{Profile, Value, eval_with, flat_size};

type Var = (VarScope, u16);
type VarSet = std::collections::HashSet<Var, FxBuild>;
type RuleSet = std::collections::HashSet<usize, FxBuild>;

/// Ticks of the longer profile: 60 seconds, as long as `overrust cost`
/// runs. Code that starts after [`LATEST`] seconds has too few of them to
/// count, and is left as unreached.
const LONGEST: u32 = 3750;
const LATEST: f64 = 55.0;

/// Profiles `p` over a number of ticks.
pub type Run<'a> = &'a dyn Fn(&Program, u32) -> Vec<Profile>;

/// The work of two programs over a number of ticks, in every scenario
/// (actions and a quarter of the values they evaluate, as hoisting prices
/// them); none if a run stopped.
/// Only the scenarios `mask` says (all, if it is not one flag for each).
pub type Work<'a> = &'a dyn Fn((&Program, &Program), u32, &[bool]) -> Option<(f64, f64)>;

/// `ps`, profiles of `p` over its first seconds, merged with a profile over
/// [`LONGEST`] ticks, if the rules `blind` (indices into `p.rules`) hold late
/// code (see the module). Not if the longer run lost a scenario (the
/// simulator stops a run on the tick budget, say; it stops a longer run
/// whenever it stops a shorter, so equal numbers are the same scenarios): it
/// would decide from fewer scenarios than the first.
fn extended(p: &Program, ps: &[Profile], blind: &[usize], run: Run<'_>) -> Option<Vec<Profile>> {
    let late = late_rules(p, ps);
    let since = blind
        .iter()
        .filter_map(|&i| late.get(i).copied().flatten())
        .filter(|&s| s < LATEST)
        .reduce(f64::min)?;
    let rules: Vec<bool> = late.iter().map(|s| s.is_some_and(|s| s < LATEST)).collect();
    let long = run(p, LONGEST);
    (long.len() == ps.len()).then(|| fill_unreached(ps, &long, &rules, since))
}

/// `short`, profiles of a program over its first seconds, merged with
/// `long`, profiles of it over a longer time. The merged profile is in the
/// time of the late code, from second `since` to the end of `long`, in whole
/// multiples `f` of the first profile's duration: every count of `short` is
/// multiplied by `f` (rates, and the ratios of a loop's body to its entries,
/// stay exactly as they were), and an action that no scenario of `short`
/// counted, in a rule of `rules` (the late ones), takes its count from
/// `long` as it is. Code that `short` saw in some scenario only keeps its
/// zeros in the others, so its fewest runs stay as they were.
fn fill_unreached(short: &[Profile], long: &[Profile], rules: &[bool], since: f64) -> Vec<Profile> {
    let Some((s0, l0)) = short.first().zip(long.first()) else {
        return Vec::new();
    };
    let f = ((l0.seconds - since) / s0.seconds).round().max(1.0);
    let seen = |i: usize, k: usize| {
        short.iter().any(|s| {
            s.counts
                .get(i)
                .and_then(|c| c.get(k))
                .is_some_and(|&n| n > 0)
        })
    };
    let fill = |a: &[Vec<u64>], b: &[Vec<u64>]| -> Vec<Vec<u64>> {
        a.iter()
            .enumerate()
            .map(|(i, ra)| {
                ra.iter()
                    .enumerate()
                    .map(|(k, &x)| {
                        if x > 0 || seen(i, k) || !rules.get(i).copied().unwrap_or(false) {
                            (x as f64 * f).round() as u64
                        } else {
                            b.get(i).and_then(|r| r.get(k)).copied().unwrap_or(0)
                        }
                    })
                    .collect()
            })
            .collect()
    };
    short
        .iter()
        .zip(long)
        .map(|(s, l)| Profile {
            counts: fill(&s.counts, &l.counts),
            low: fill(&s.low, &l.low),
            seconds: s.seconds * f,
            ..s.clone()
        })
        .collect()
}

/// Whether `later` does no more work over the longer time than `first`:
/// the decision from the longer profile is kept only if it is not worse than
/// the first profile's, as measured, which no model of the work can promise.
fn not_worse(first: &Program, later: &Program, ps: &[Profile], work: Work<'_>) -> bool {
    // A scenario in which no rule that differs ever ran does the same work
    // in both programs: only the others are run.
    let differing: Vec<usize> = if first.rules.len() == later.rules.len() {
        (0..first.rules.len())
            .filter(|&i| first.rules[i] != later.rules[i])
            .collect()
    } else {
        Vec::new()
    };
    let mask: Vec<bool> = ps
        .iter()
        .map(|pr| {
            differing.is_empty() && first.rules.len() != later.rules.len()
                || differing
                    .iter()
                    .any(|&i| pr.counts.get(i).is_some_and(|c| c.iter().any(|&n| n > 0)))
        })
        .collect();
    matches!(work((first, later), LONGEST, &mask), Some((a, b)) if b <= a)
}

/// Hoists `prog` from `ps`, its profile over the first seconds. When a move
/// is priced by the work in late code, `prog` is hoisted again from the
/// profile [`extended`] to reach it, and that is kept if it does no more
/// work than the first hoisting (measured over the longer time). Returns
/// what the hoisting did, the profile its moves were decided from, and
/// whether that is the extended one.
pub fn hoist(
    prog: &mut Program,
    ps: Vec<Profile>,
    goal: crate::goal::Goal,
    (run, work): (Run<'_>, Work<'_>),
) -> (crate::hoist::Hoisted, Vec<Profile>, bool) {
    let start = (prog.rules.clone(), prog.global_names.clone());
    let done = crate::hoist::hoist(prog, envelope_of(&ps).as_ref(), goal);
    if done.blind.is_empty() {
        return (done, ps, false);
    }
    // The profile's positions are those of the program before it moved.
    let first = restore(prog, start);
    if let Some(more) = extended(prog, &ps, &done.blind, run) {
        let later = crate::hoist::hoist(prog, envelope_of(&more).as_ref(), goal);
        let ext = restore(prog, first.clone());
        let first_prog = prog.clone();
        restore(prog, ext);
        // The same program is as good as itself, and costs no run.
        let same =
            (&first_prog.rules, &first_prog.global_names) == (&prog.rules, &prog.global_names);
        if same || not_worse(&first_prog, prog, &more, work) {
            return (later, more, true);
        }
    }
    restore(prog, first);
    (done, ps, false)
}

/// Outlines `prog` at `rate` from `ps`, its profile over the first seconds
/// (`longer`: it is already the extended one). When a sequence it outlines
/// has an occurrence in late code, whose calls were priced as free, the
/// program is outlined again from the profile [`extended`] to reach it, and
/// that is kept if it does no more work than the first outlining.
pub fn outline(
    prog: &mut Program,
    ps: Vec<Profile>,
    longer: bool,
    rate: f64,
    (run, work): (Run<'_>, Work<'_>),
) {
    let start = (!longer).then(|| prog.clone());
    let (_, blind) = crate::outline::outline_seen(prog, envelope_of(&ps).as_ref(), rate);
    let Some(mut start) = start.filter(|_| !blind.is_empty()) else {
        return;
    };
    if let Some(more) = extended(&start, &ps, &blind, run) {
        crate::outline::outline(&mut start, envelope_of(&more).as_ref(), rate);
        if start.rules == prog.rules || not_worse(prog, &start, &more, work) {
            *prog = start;
        }
    }
}

/// A program's rules and variable names, which hoisting changes.
type Snap = (Vec<Rule>, Vec<Option<String>>);

fn restore(p: &mut Program, s: Snap) -> Snap {
    (
        std::mem::replace(&mut p.rules, s.0),
        std::mem::replace(&mut p.global_names, s.1),
    )
}

/// What late code writes into a variable.
#[derive(Clone)]
enum Written {
    /// Some write is of something other than a number.
    Any,
    /// Only these.
    Set(Vec<Value>),
}

impl Written {
    fn merge(self, other: Written) -> Written {
        match (self, other) {
            (Written::Set(mut a), Written::Set(b)) if a.len() + b.len() <= 8 => {
                a.extend(b);
                Written::Set(a)
            }
            _ => Written::Any,
        }
    }
}

/// A variable late code writes: when it first does, and what.
struct Gate {
    at: f64,
    written: Written,
}

/// For each rule of `p`, the second it first runs after the profile if it
/// is late.
fn late_rules(p: &Program, ps: &[Profile]) -> Vec<Option<f64>> {
    let counted = |i: usize| ps.iter().filter_map(move |pr| pr.counts.get(i));
    let ran = |i: usize, at: usize| counted(i).any(|c| c.get(at).is_some_and(|&n| n > 0));
    let entered = |i: usize| counted(i).any(|c| c.iter().any(|&n| n > 0));
    let mut late: Vec<Option<f64>> = vec![None; p.rules.len()];
    let mut queue: Vec<(usize, Vec<&Stmt>)> = Vec::new();
    for (i, wake, tail) in roots(p, ps, ran) {
        late[i] = Some(wake);
        queue.push((i, tail));
    }
    let subs = subroutine_rules(p);
    let mut gates: FxHashMap<Var, Gate> = FxHashMap::default();
    loop {
        while let Some((i, stmts)) = queue.pop() {
            let at = late[i].unwrap_or(0.0);
            let (written, calls) = effects_of(p, &stmts);
            note_writes(&mut gates, written, at);
            for sub in calls {
                if let Some(&j) = subs.get(&sub)
                    && late[j].is_none()
                {
                    late[j] = Some(at);
                    queue.push((j, p.rules[j].actions.iter().collect()));
                }
            }
        }
        // Rules that never ran, that what was written may start.
        let wanted = |j: usize| {
            late[j].is_none()
                && !p.rules[j].disabled
                && !entered(j)
                && matches!(
                    p.rules[j].event,
                    EventHeader::Global(_) | EventHeader::Player { .. }
                )
        };
        let open = open_rules(p, &gates, wanted);
        if open.is_empty() {
            break;
        }
        for (j, s) in open {
            late[j] = Some(s);
            queue.push((j, p.rules[j].actions.iter().collect()));
        }
    }
    late
}

/// Records what late code (starting at second `at`) writes.
fn note_writes(gates: &mut FxHashMap<Var, Gate>, written: Vec<(Var, Written)>, at: f64) {
    for (v, w) in written {
        match gates.get_mut(&v) {
            Some(g) => {
                g.at = g.at.min(at);
                g.written = std::mem::replace(&mut g.written, Written::Any).merge(w);
            }
            None => {
                gates.insert(v, Gate { at, written: w });
            }
        }
    }
}

/// The rules parked in a timed wait, with a tail that can be reached: the
/// rule, the second its wait ends (the soonest, of the scenarios), and the
/// tail.
fn roots<'a>(
    p: &'a Program,
    ps: &[Profile],
    ran: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, f64, Vec<&'a Stmt>)> {
    let mut parked: std::collections::BTreeMap<usize, f64> = Default::default();
    for &(i, wake) in ps.iter().flat_map(|pr| &pr.parked) {
        let w = parked.entry(i).or_insert(wake);
        *w = w.min(wake);
    }
    parked
        .into_iter()
        .filter_map(|(i, wake)| {
            let r = p.rules.get(i).filter(|r| !r.disabled)?;
            Some((i, wake, tail_of(r, |at| ran(i, at))?))
        })
        .collect()
}

/// The actions of `r` from the first that never ran after one that did, if
/// there is one and the actions before it finish; `ran` says whether the
/// action at a flat position ran.
fn tail_of(r: &Rule, ran: impl Fn(usize) -> bool) -> Option<Vec<&Stmt>> {
    let mut at = 0;
    let mut entered = false;
    for (k, s) in r.actions.iter().enumerate() {
        let disabled = matches!(s, Stmt::Action { disabled: true, .. });
        if ran(at) {
            entered = true;
        } else if entered && !disabled {
            let ends = r.actions[..k].iter().all(finishes);
            return ends.then(|| r.actions[k..].iter().collect());
        }
        at += flat_size(s);
    }
    None
}

/// Whether `s` is sure to end, so that what follows it runs: no `while`
/// (whether its condition ever turns false is not known), and no `Loop`.
fn finishes(s: &Stmt) -> bool {
    match s {
        Stmt::Action { id, disabled, .. } => *disabled || !loop_actions().contains(id),
        Stmt::If {
            then, elifs, els, ..
        } => std::iter::once(then)
            .chain(elifs.iter().map(|(_, b)| b))
            .chain(els.iter())
            .all(|b| b.iter().all(finishes)),
        Stmt::While { .. } => false,
        Stmt::For { body, .. } => body.iter().all(finishes),
    }
}

/// The actions that start a rule again from its first action.
fn loop_actions() -> &'static [ActionId] {
    static L: std::sync::OnceLock<Vec<ActionId>> = std::sync::OnceLock::new();
    L.get_or_init(|| {
        let c = catalog();
        [
            "loop",
            "loop_if",
            "loop_if_condition_is_true",
            "loop_if_condition_is_false",
        ]
        .iter()
        .map(|n| c.must_action(n))
        .collect()
    })
}

/// The rule of each subroutine.
fn subroutine_rules(p: &Program) -> FxHashMap<SubIdx, usize> {
    p.rules
        .iter()
        .enumerate()
        .filter_map(|(i, r)| match r.event {
            EventHeader::Subroutine(s) => Some((s, i)),
            _ => None,
        })
        .collect()
}

/// What a tail writes, as [`effects_of`] collects it.
#[derive(Default)]
struct Effects {
    calls: Vec<SubIdx>,
    numbers: FxHashMap<Var, Written>,
    /// Variables with a write of something else.
    other: VarSet,
}

/// The actions and values that tell what a tail does.
struct Ids {
    calls: [ActionId; 2],
    set: [Option<ActionId>; 2],
    bools: [Option<ValueId>; 2],
}

impl Ids {
    fn get() -> Ids {
        let (sp, c) = (Special::get(), catalog());
        Ids {
            calls: [sp.call_subroutine, sp.start_rule],
            set: [
                c.action_by_ident("set_global_var"),
                c.action_by_ident("set_player_var"),
            ],
            bools: [c.value_by_wname("True"), c.value_by_wname("False")],
        }
    }

    /// The number or truth value an expression is, if it is one.
    fn number(&self, p: &Program, e: ExprId) -> Option<Value> {
        match p.expr(e) {
            Expr::Num(n) => Some(Value::Num(*n)),
            Expr::Value(x, a) if a.is_empty() && Some(*x) == self.bools[0] => {
                Some(Value::Bool(true))
            }
            Expr::Value(x, a) if a.is_empty() && Some(*x) == self.bools[1] => {
                Some(Value::Bool(false))
            }
            _ => None,
        }
    }

    /// `Set Global Variable(v, number)` and `Set Player Variable(player, v,
    /// number)`: the variable and the number.
    fn plain(&self, p: &Program, id: ActionId, args: &[ExprId]) -> Option<(Var, Value)> {
        let (k, v, e) = match (self.set.iter().position(|a| *a == Some(id))?, args) {
            (0, [v, e]) => (0, *v, *e),
            (1, [_, v, e]) => (1, *v, *e),
            _ => return None,
        };
        match p.expr(v) {
            Expr::VarRef(sc, v) if (k == 0) == (*sc == VarScope::Global) => {
                Some(((*sc, v.0), self.number(p, e)?))
            }
            _ => None,
        }
    }

    fn walk(&self, p: &Program, s: &Stmt, out: &mut Effects) {
        match s {
            Stmt::Action {
                id,
                args,
                disabled: false,
                ..
            } => {
                if self.calls.contains(id) {
                    out.calls.extend(args.iter().find_map(|&a| match p.expr(a) {
                        Expr::SubRef(s) => Some(*s),
                        _ => None,
                    }));
                }
                match self.plain(p, *id, args) {
                    Some((v, x)) => {
                        let w = out.numbers.entry(v).or_insert(Written::Set(Vec::new()));
                        *w = std::mem::replace(w, Written::Any).merge(Written::Set(vec![x]));
                    }
                    None => out.other.extend(writes_of(p, std::iter::once(s))),
                }
            }
            Stmt::Action { .. } => {}
            Stmt::If {
                then, elifs, els, ..
            } => {
                for b in std::iter::once(then)
                    .chain(elifs.iter().map(|(_, b)| b))
                    .chain(els.iter())
                {
                    b.iter().for_each(|s| self.walk(p, s, out));
                }
            }
            Stmt::While { body, .. } => body.iter().for_each(|s| self.walk(p, s, out)),
            Stmt::For {
                body, var, player, ..
            } => {
                let scope = if player.is_some() {
                    VarScope::Player
                } else {
                    VarScope::Global
                };
                out.other.insert((scope, var.0));
                body.iter().for_each(|s| self.walk(p, s, out));
            }
        }
    }
}

/// What `stmts` do that starts other code: the variables they write, with
/// the numbers where all their writes are of numbers, and each subroutine
/// they call or start.
fn effects_of(p: &Program, stmts: &[&Stmt]) -> (Vec<(Var, Written)>, Vec<SubIdx>) {
    let ids = Ids::get();
    let mut out = Effects::default();
    stmts.iter().for_each(|s| ids.walk(p, s, &mut out));
    for v in out.other {
        out.numbers.insert(v, Written::Any);
    }
    (out.numbers.into_iter().collect(), out.calls)
}

/// The rules that are `wanted` (they never ran) that what late code
/// writes (`gates`) can make start, with the second they do: the latest
/// among the gates they read. A condition that reads one variable is
/// evaluated at the numbers written to it, and one that reads none as it
/// stands: a rule with one that is false each time is shut.
fn open_rules(
    p: &Program,
    gates: &FxHashMap<Var, Gate>,
    wanted: impl Fn(usize) -> bool,
) -> Vec<(usize, f64)> {
    let mut start: Vec<(usize, f64)> = Vec::new();
    let mut one: FxHashMap<Var, Vec<(usize, ExprId)>> = FxHashMap::default();
    let mut none: Vec<(usize, ExprId)> = Vec::new();
    for j in (0..p.rules.len()).filter(|&j| wanted(j)) {
        let mut at: Option<f64> = None;
        for &c in &p.rules[j].conditions {
            let reads = reads_of(p, c);
            for g in reads.iter().filter_map(|v| gates.get(v)) {
                at = Some(at.map_or(g.at, |a: f64| a.max(g.at)));
            }
            match reads.as_slice() {
                [] => none.push((j, c)),
                [v] => one.entry(*v).or_default().push((j, c)),
                _ => {}
            }
        }
        start.extend(at.map(|a| (j, a)));
    }
    let is_false = |v: &Value| matches!(v, Value::Bool(false));
    let mut shut = RuleSet::default();
    let exprs: Vec<ExprId> = none.iter().map(|x| x.1).collect();
    shut.extend(
        none.iter()
            .zip(eval_with(p, &exprs, &[]))
            .filter(|(_, v)| is_false(v))
            .map(|(x, _)| x.0),
    );
    for (var, conds) in &one {
        let Some(Written::Set(values)) = gates.get(var).map(|g| &g.written) else {
            continue;
        };
        let exprs: Vec<ExprId> = conds.iter().map(|x| x.1).collect();
        let mut open = vec![false; conds.len()];
        for value in values {
            let at = eval_with(p, &exprs, &[(var.0, var.1, value.clone())]);
            for (o, v) in open.iter_mut().zip(&at) {
                *o |= !is_false(v);
            }
        }
        shut.extend(conds.iter().zip(open).filter(|x| !x.1).map(|x| x.0.0));
    }
    start.retain(|(j, _)| !shut.contains(j));
    start
}

/// The variables an expression reads, each once.
fn reads_of(p: &Program, e: ExprId) -> Vec<Var> {
    fn go(p: &Program, e: ExprId, out: &mut Vec<Var>) {
        match p.expr(e) {
            Expr::Global(v) => out.push((VarScope::Global, v.0)),
            Expr::Player(pl, v) => {
                out.push((VarScope::Player, v.0));
                go(p, *pl, out);
            }
            Expr::Value(_, args) => args.iter().for_each(|&a| go(p, a, out)),
            _ => {}
        }
    }
    let mut v = Vec::new();
    go(p, e, &mut v);
    v.sort_unstable_by_key(|&(s, i)| (matches!(s, VarScope::Player), i));
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goal::Goal;
    use overrust_syntax::Diagnostics;
    use overrust_workshop::sim::scenario::ScenarioSet;
    use std::cell::Cell;

    fn parse(src: &str) -> Program {
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        p
    }

    const VARS: &str = "variables { global: 0: a 1: b 2: x 3: y 4: z 5: go 6: k 7: m 8: _tmp0 9: d 10: e 11: g 12: n }
        subroutines { 0: s }
        rule(\"s\") { event { Subroutine; s; } actions { Global.go = 1; } }
";

    /// A program: the shared variables and the rules `rules`.
    fn program(rules: &str) -> Program {
        parse(&format!("{VARS}{rules}"))
    }

    /// A setup rule that waits `wait` seconds and sets `go` to 1, and a rule
    /// that runs `body` in a loop of `n` when `go == gate`.
    fn late_loop(wait: &str, gate: u8, n: u32, body: &str) -> Program {
        program(&format!(
            "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{ Wait({wait}, Ignore Condition); Global.go = 1; }} }}
            rule(\"hot\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == {gate}; }} actions {{ For Global Variable(_tmp0, 0, {n}, 1); {body} End; Wait(0.016, Ignore Condition); Loop If Condition Is True; }} }}"
        ))
    }

    const INVARIANT: &str = "If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;";
    const REPEATED: &str = "Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y; Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y; Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y;";

    /// One rule that waits `wait` seconds, then loops three times over the
    /// product of two variables, and takes the product again after the loop
    /// (the reviewer's `late_worse`: the five-second decision hoists it).
    fn worse(wait: &str) -> Program {
        program(&format!(
            "rule(\"r0\") {{ event {{ Ongoing - Global; }} actions {{
                Wait({wait}, Ignore Condition);
                For Global Variable(_tmp0, 0, 3, 1);
                    Global.y += Global.g * Global.e;
                    Global.x = (((Global.d + Global.b) - 1) * ((Global.a * Global.k) - 1)) + Global._tmp0;
                    If((((Global.d + Global.b) - 1) * ((Global.a * Global.k) - 1)) > 13);
                        Global.y += Global.g * Global.e;
                    End;
                End;
                Global.x = Global.g * Global.e;
                Wait(0.25, Ignore Condition);
                Loop If Condition Is True; }} }}"
        ))
    }

    fn worlds() -> Vec<&'static overrust_workshop::sim::scenario::Scenario> {
        ScenarioSet::default().list()
    }

    fn short(p: &Program) -> Vec<Profile> {
        crate::profile_scenarios(p, &worlds(), false, None, true, crate::PROFILE_TICKS)
    }

    /// The runner of `Run`, counting the longer runs it is asked for.
    fn runner(longer: &Cell<u32>) -> impl Fn(&Program, u32) -> Vec<Profile> + use<'_> {
        move |p: &Program, ticks: u32| {
            if ticks == LONGEST {
                longer.set(longer.get() + 1);
            }
            crate::profile_scenarios(p, &worlds(), false, None, true, ticks)
        }
    }

    fn measured(ps: (&Program, &Program), ticks: u32, mask: &[bool]) -> Option<(f64, f64)> {
        crate::measure_work(ps, &worlds(), ticks, mask)
    }

    /// Hoists `p` as [`hoist`] does with the real measure; the number of
    /// longer profiles taken, and whether the result is the extended one.
    fn hoisted(p: &mut Program, goal: Goal) -> (u32, bool) {
        let longer = Cell::new(0);
        let run = runner(&longer);
        let ps = short(p);
        let (_, _, extended) = hoist(p, ps, goal, (&run, &measured));
        (longer.get(), extended)
    }

    /// What the first profile alone decides for `p`.
    fn first_decision(p: &Program, goal: Goal) -> Program {
        let mut q = p.clone();
        crate::hoist::hoist(&mut q, envelope_of(&short(p)).as_ref(), goal);
        q
    }

    /// A move in a loop that starts after the first profile makes the
    /// program profile 60 seconds; a loop that starts in time, a start that
    /// is out of reach, and one that nothing starts do not.
    #[test]
    fn hoisting_looks_further_only_for_code_that_waits_for_its_start() {
        // (wait, gate, runs of the longer profile, whether it is hoisted)
        for (wait, gate, runs, moved) in [
            ("1", 1, 0, true),
            ("8", 1, 1, true),
            ("90", 1, 0, false),
            // `go` is set to 1, never to 2: the rule is not started.
            ("8", 2, 0, false),
        ] {
            let mut p = late_loop(wait, gate, 60, INVARIANT);
            let start = p.rules.clone();
            let (n, extended) = hoisted(&mut p, Goal::Speed);
            let what = format!("wait {wait}, gate {gate}");
            assert_eq!(n, runs, "{what}");
            assert_eq!(extended, runs > 0, "{what}");
            assert_eq!(p.rules != start, moved, "{what}");
        }
    }

    /// A loop that cannot be hoisted for want of work to save (two trips),
    /// a hoist in an action that ran, one that saves elements outright:
    /// none of them is priced by late work, so none takes a longer profile.
    #[test]
    fn only_moves_that_late_work_could_decide_take_a_longer_profile() {
        // Two trips: not a loop that is likely to run often (M15).
        let mut p = late_loop("8", 1, 2, INVARIANT);
        assert_eq!(hoisted(&mut p, Goal::Speed).0, 0, "two trips");
        // A loop of unknown length in a loop that may run once: nested, but
        // not known to run often (what `hot` takes, and `counted` does not).
        let mut p = program(
            "rule(\"start\") { event { Ongoing - Global; } actions {
                Wait(8, Ignore Condition);
                While(True);
                    For Global Variable(_tmp0, 0, Global.n, 1);
                        Global.b += ((Global.k * Global.m) + 3);
                    End;
                    Wait(0.1, Ignore Condition);
                End; } }",
        );
        assert_eq!(hoisted(&mut p, Goal::Speed).0, 0, "unknown trips");
        // The loop is in an action of the rule that ran (an `if` never
        // taken), not in one after the wait (M16).
        let mut p = program(
            "rule(\"start\") { event { Ongoing - Global; } actions {
                If(Global.go == 2);
                    For Global Variable(_tmp0, 0, 60, 1);
                        If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;
                    End;
                End;
                Wait(8, Ignore Condition); Global.go = 1; } }",
        );
        assert_eq!(hoisted(&mut p, Goal::Speed).0, 0, "branch not taken");
        // Three copies in the loop: moving it saves elements, and costs
        // work only the profile could price, which a few elements do not
        // pay a longer profile for.
        let e = "((Global.k * Global.m) + 3)";
        let mut p = program(&format!(
            "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(8, Ignore Condition);
                For Global Variable(_tmp0, 0, 60, 1);
                    Global.b += {e}; Global.a += {e}; Global.x += {e};
                End; }} }}"
        ));
        assert_eq!(
            hoisted(&mut p, Goal::Speed).0,
            0,
            "saves elements, costs work"
        );
        // Five copies of the value, four of them outside the loop: moving
        // it saves elements and work, and needs no profile (M17).
        let e = "((Global.k * Global.m) + 3)";
        let mut p = program(&format!(
            "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(8, Ignore Condition);
                Global.x = {e}; Global.y = {e}; Global.z = {e}; Global.a = {e};
                For Global Variable(_tmp0, 0, 60, 1); Global.b += {e}; End; }} }}"
        ));
        assert_eq!(hoisted(&mut p, Goal::Speed).0, 0, "saves elements");
        // One copy in the loop: moving it costs elements,
        // so late work decides.
        let mut p = program(&format!(
            "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{
                Wait(8, Ignore Condition);
                For Global Variable(_tmp0, 0, 60, 1); Global.b += {e}; End; }} }}"
        ));
        assert_eq!(hoisted(&mut p, Goal::Speed).0, 1, "costs elements");
    }

    /// The guard runs only the scenarios in which a rule that differs ran.
    #[test]
    fn the_guard_runs_only_the_scenarios_where_the_programs_differ() {
        let p = late_loop("8", 1, 60, INVARIANT);
        let mut ps = short(&p);
        assert!(ps.len() >= 3);
        let mut later = p.clone();
        later.rules[2].disabled = true;
        let seen = std::cell::RefCell::new(Vec::new());
        let work = |_: (&Program, &Program), _: u32, mask: &[bool]| {
            *seen.borrow_mut() = mask.to_vec();
            Some((1.0, 1.0))
        };
        // The rule ran in the second scenario only.
        ps[1].counts[2][0] = 1;
        assert!(not_worse(&p, &later, &ps, &work));
        let mut want = vec![false; ps.len()];
        want[1] = true;
        assert_eq!(*seen.borrow(), want);
        // A subroutine more: every scenario.
        let mut more = later.clone();
        more.rules.push(more.rules[0].clone());
        assert!(not_worse(&p, &more, &ps, &work));
        assert_eq!(*seen.borrow(), vec![true; ps.len()]);
    }

    /// A tail behind a `while` is not sure to be reached: no longer profile.
    #[test]
    fn a_tail_behind_a_loop_that_may_not_end_is_not_late() {
        let mut p = program(
            "rule(\"poll\") { event { Ongoing - Global; } actions {
                While(Global.n >= 0); Global.n += 1; Wait(0.1, Ignore Condition); End;
                For Global Variable(_tmp0, 0, 60, 1);
                    If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;
                End; } }",
        );
        assert_eq!(hoisted(&mut p, Goal::Speed).0, 0);
        // The same behind a `for`, which ends.
        let mut p = program(
            "rule(\"poll\") { event { Ongoing - Global; } actions {
                For Global Variable(_tmp0, 0, 4, 1); Global.n += 1; Wait(2, Ignore Condition); End;
                For Global Variable(_tmp0, 0, 60, 1);
                    If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;
                End; } }",
        );
        assert_eq!(hoisted(&mut p, Goal::Speed).0, 1);
    }

    /// The merge changes no decision for the worse: the extended profile's
    /// hoisting does no more work than the first profile's, whatever the
    /// wait (the counts of the loop's body keep their ratio to its entries,
    /// which scaling each by 1/10 and rounding did not).
    #[test]
    fn the_merged_profile_decides_no_worse_than_the_first() {
        for wait in [
            "5.5", "6", "7", "8", "9", "10", "11", "12", "15", "20", "30",
        ] {
            let p = worse(wait);
            let reference = first_decision(&p, Goal::Speed);
            let ps = short(&p);
            let blind =
                crate::hoist::hoist(&mut p.clone(), envelope_of(&ps).as_ref(), Goal::Speed).blind;
            let longer = Cell::new(0);
            let run = runner(&longer);
            let more = extended(&p, &ps, &blind, &run).expect("late");
            let mut q = p.clone();
            crate::hoist::hoist(&mut q, envelope_of(&more).as_ref(), Goal::Speed);
            let (a, b) = measured((&reference, &q), 1500, &[]).unwrap();
            assert!(b <= a + 1e-9, "wait {wait}: {a:?} then {b:?}");
        }
    }

    /// The longer decision is kept only when it does no more work than the
    /// first, measured: one that does more is dropped (here by a measure
    /// that says so), and so is one that cannot be measured.
    #[test]
    fn the_extended_decision_is_kept_only_if_it_is_not_worse() {
        let p = worse("8");
        let reference = first_decision(&p, Goal::Speed);
        assert_ne!(reference.rules, p.rules, "the first profile hoists");
        for (first, later, extended) in [
            (Some(2.0), Some(1.0), true),
            (Some(1.0), Some(1.0), true),
            (Some(1.0), Some(2.0), false),
            (None, Some(1.0), false),
            (Some(2.0), None, false),
        ] {
            let work = |_: (&Program, &Program), _: u32, _: &[bool]| first.zip(later);
            let longer = Cell::new(0);
            let run = runner(&longer);
            let mut q = p.clone();
            let ps = short(&q);
            let (done, _, got) = hoist(&mut q, ps, Goal::Speed, (&run, &work));
            let what = format!("{first:?} {later:?}");
            assert_eq!(got, extended, "{what}");
            assert_eq!(longer.get(), 1, "{what}");
            if !extended {
                assert_eq!(q.rules, reference.rules, "{what}");
                assert!(done.moved > 0 && q.rules != p.rules, "{what}");
            }
        }
    }

    /// A longer run that lost a scenario, or that gave nothing, leaves the
    /// first decision whole: the moves the first profile made are still
    /// there, and not the extended one.
    #[test]
    fn a_longer_run_that_lost_a_scenario_leaves_the_first_decision() {
        let p = worse("8");
        let reference = first_decision(&p, Goal::Speed);
        let all = |_: (&Program, &Program), _: u32, _: &[bool]| Some((0.0, 0.0));
        for take in [0, 1, worlds().len() - 1] {
            let run = |q: &Program, t: u32| -> Vec<Profile> {
                let mut v = crate::profile_scenarios(q, &worlds(), false, None, true, t);
                v.truncate(take);
                v
            };
            let mut q = p.clone();
            let ps = short(&q);
            let (done, _, got) = hoist(&mut q, ps, Goal::Speed, (&run, &all));
            assert!(!got, "{take}");
            assert_eq!(q.rules, reference.rules, "{take}");
            assert!(done.moved > 0, "{take}");
        }
    }

    /// Outlining: the same. A loop that runs 62 times a second is not worth
    /// the calls, at once or late; one that nothing starts never runs, and
    /// is outlined at no cost.
    #[test]
    fn outlining_looks_further_only_for_code_that_waits_for_its_start() {
        for (wait, gate, runs, outlined) in
            [("1", 1, 0, false), ("8", 1, 1, false), ("8", 2, 0, true)]
        {
            let longer = Cell::new(0);
            let run = runner(&longer);
            let mut p = late_loop(wait, gate, 60, REPEATED);
            let before = p.rules.len();
            let ps = short(&p);
            outline(
                &mut p,
                ps,
                false,
                crate::goal::BALANCED_RATE,
                (&run, &measured),
            );
            let what = format!("wait {wait}, gate {gate}");
            assert_eq!(longer.get(), runs, "{what}");
            assert_eq!(p.rules.len() > before, outlined, "{what}");
        }
        // Already the longer profile (`longer`): none more, even from a
        // profile with unseen occurrences.
        let longer = Cell::new(0);
        let run = runner(&longer);
        let mut p = late_loop("8", 1, 60, REPEATED);
        let ps = short(&p);
        outline(
            &mut p,
            ps,
            true,
            crate::goal::BALANCED_RATE,
            (&run, &measured),
        );
        assert_eq!(longer.get(), 0);
    }

    /// An outlining that does more work than the first is dropped: here the
    /// first outlines a loop whose calls it prices as free, the longer
    /// profile does not.
    #[test]
    fn a_worse_outlining_is_dropped() {
        for (first, later, kept) in [(2.0, 1.0, false), (1.0, 2.0, true), (1.0, 1.0, false)] {
            let longer = Cell::new(0);
            let run = runner(&longer);
            let work = |_: (&Program, &Program), _: u32, _: &[bool]| Some((first, later));
            let mut p = late_loop("8", 1, 60, REPEATED);
            let before = p.rules.len();
            let ps = short(&p);
            outline(&mut p, ps, false, crate::goal::BALANCED_RATE, (&run, &work));
            assert_eq!(longer.get(), 1);
            // Kept: the first outlining, with its subroutine.
            assert_eq!(p.rules.len() > before, kept, "{first} {later}");
        }
    }

    /// `fill_unreached` on counts made by hand: every count of the first
    /// profile times the whole number of its durations that fit from the
    /// late code's start to the end of the longer; the late rules' actions
    /// that no scenario counted from the longer as they are; nothing else.
    #[test]
    fn the_merge_scales_the_first_counts_and_fills_only_late_actions() {
        let prof = |counts: Vec<Vec<u64>>, seconds: f64| Profile {
            low: counts.clone(),
            counts,
            seconds,
            ..Profile::default()
        };
        let short = [
            prof(vec![vec![3, 0, 0, 0], vec![0, 0]], 5.0),
            prof(vec![vec![3, 2, 0, 0], vec![0, 0]], 5.0),
        ];
        let long = [
            prof(vec![vec![30, 20, 7, 9], vec![5, 5]], 60.0),
            prof(vec![vec![31, 21, 8, 10], vec![6, 6]], 60.0),
        ];
        let merged = fill_unreached(&short, &long, &[true, false], 10.0);
        // (60 - 10) / 5 = 10 durations.
        assert_eq!(merged[0].counts, vec![vec![30, 0, 7, 9], vec![0, 0]]);
        assert_eq!(merged[1].counts, vec![vec![30, 20, 8, 10], vec![0, 0]]);
        assert_eq!(merged[0].low, merged[0].counts);
        assert_eq!(merged[0].seconds, 50.0);
        // From the start: 12.
        let merged = fill_unreached(&short, &long, &[true, false], 0.0);
        assert_eq!(merged[1].counts[0][0], 36);
        assert_eq!(merged[1].seconds, 60.0);
    }

    /// A gate is open if one of the numbers written to a variable makes its
    /// condition true.
    #[test]
    fn a_gate_is_open_at_the_numbers_written() {
        let late = |p: &Program| late_rules(p, &short(p));
        let open = late(&late_loop("8", 1, 60, INVARIANT));
        let shut = late(&late_loop("8", 2, 60, INVARIANT));
        assert_eq!(open[1].map(|s| s.round()), Some(8.0), "the waiting rule");
        assert_eq!(open[2].map(|s| s.round()), Some(8.0), "go == 1 is started");
        assert_eq!(shut[2], None, "go == 2 is not");
    }

    /// What starts a rule: a condition on no variable that is false shuts
    /// it; a call in the tail brings in what the subroutine writes; a rule
    /// that already ran is not late; a rule that never ran has no tail.
    #[test]
    fn what_starts_a_rule() {
        let late = |p: &Program| late_rules(p, &short(p));
        let rule = |cond: &str, wait_call: &str| {
            program(&format!(
                "rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); {wait_call} }} }}
                rule(\"hot\") {{ event {{ Ongoing - Global; }} conditions {{ {cond} }} actions {{ Global.x = 1; Wait(1, Ignore Condition); Loop If Condition Is True; }} }}"
            ))
        };
        // Index 0 is the subroutine's rule.
        let open = late(&rule("Global.go == 1;", "Global.go = 1;"));
        assert_eq!(open[2].map(|s| s.round()), Some(8.0));
        // A condition on no variable, false: shut (M07); true: open.
        let shut = late(&rule("Global.go == 1; 1 == 2;", "Global.go = 1;"));
        assert_eq!(shut[2], None);
        let still = late(&rule("Global.go == 1; 1 == 1;", "Global.go = 1;"));
        assert!(still[2].is_some());
        // The tail calls the subroutine that writes `go` (M08).
        let called = late(&rule("Global.go == 1;", "Call Subroutine(s);"));
        assert_eq!(called[0].map(|s| s.round()), Some(8.0), "the subroutine");
        assert_eq!(called[2].map(|s| s.round()), Some(8.0), "what it starts");
        // A rule that ran already (`go` is set at the start) is not late
        // (M09).
        let ran = late(&rule("Global.go == 1;", "Global.go = 1;"));
        assert!(ran[2].is_some());
        let ran = program(
            "rule(\"start\") { event { Ongoing - Global; } actions { Global.go = 1; Wait(8, Ignore Condition); Global.go = 1; } }
            rule(\"hot\") { event { Ongoing - Global; } conditions { Global.go == 1; } actions { Global.x = 1; Wait(1, Ignore Condition); Loop If Condition Is True; } }",
        );
        assert_eq!(late(&ran)[2], None);
        // A rule that never ran has no tail: it has no action after one
        // that ran (M13).
        let never = ran.rules[2].clone();
        assert!(tail_of(&never, |_| false).is_none());
    }

    /// Several scenarios park a rule at different seconds: it starts at the
    /// soonest (M14), and the longer profile covers the earliest start
    /// (M25).
    #[test]
    fn the_earliest_start_counts() {
        let p = late_loop("8", 1, 60, INVARIANT);
        let mut ps = short(&p);
        // Rule 0 is the subroutine's, rule 1 waits.
        ps[0].parked = vec![(1, 8.0)];
        ps[1].parked = vec![(1, 12.0)];
        assert_eq!(late_rules(&p, &ps)[1], Some(8.0));
        // Two late rules, starting at 8 and 20 s: the merged profile is in
        // 10 first-profile durations (60 - 8), not 8 (60 - 20).
        let two = program(&format!(
            "rule(\"a\") {{ event {{ Ongoing - Global; }} actions {{ Wait(8, Ignore Condition); For Global Variable(_tmp0, 0, 60, 1); {INVARIANT} End; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}
            rule(\"b\") {{ event {{ Ongoing - Global; }} actions {{ Wait(20, Ignore Condition); For Global Variable(_tmp0, 0, 60, 1); {INVARIANT} End; Wait(0.5, Ignore Condition); Loop If Condition Is True; }} }}"
        ));
        let ps = short(&two);
        let longer = Cell::new(0);
        let run = runner(&longer);
        let more = extended(&two, &ps, &[1, 2], &run).expect("late");
        let f = (more[0].seconds / ps[0].seconds).round();
        assert_eq!(f, 10.0);
    }

    /// A rule in a `Wait Until` is not parked (M20): an event may end it at
    /// any time, not a known one.
    #[test]
    fn a_wait_until_is_not_parked() {
        let p = program(
            "rule(\"w\") { event { Ongoing - Global; } actions { Wait Until(Global.go == 1, 99999); Global.x = 1; } }
            rule(\"t\") { event { Ongoing - Global; } actions { Wait(8, Ignore Condition); Global.x = 1; } }",
        );
        let ps = short(&p);
        for pr in &ps {
            assert_eq!(
                pr.parked.iter().map(|x| x.0).collect::<Vec<_>>(),
                [2],
                "{:?}",
                pr.parked
            );
        }
    }
}
