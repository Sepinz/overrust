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
//!   *tail*) is late: its tail first runs when the wait ends;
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
//! again over [`LONGEST`] ticks and the pass decides again with that
//! profile, which [`fill_unreached`] merges with the first: it adds the code
//! the first never reached and changes nothing it did. A program decides what
//! it decided before except for its late code, and one without a move in
//! late code never simulates more.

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

/// `ps`, profiles of `p` over its first seconds, with the code they never
/// reached filled in from a profile over [`LONGEST`] ticks, if the rules
/// `blind` (indices into `p.rules`) hold late code (see the module). Not if
/// the longer run lost a scenario (the simulator stops a run on the tick
/// budget, say): it would decide from fewer scenarios than the first.
fn extended(p: &Program, ps: &[Profile], blind: &[usize], run: Run<'_>) -> Option<Vec<Profile>> {
    let since = starts(p, ps, blind)?;
    let long = run(p, LONGEST);
    (long.len() == ps.len()).then(|| fill_unreached(ps, &long, since))
}

/// `short` with the counts of `long`, profiles of the same program over a
/// longer time, where `short` counted no entry of an action: that code was
/// not reached in time, which says nothing of how often it runs. The long
/// counts are taken to the first profile's duration, as if the code ran
/// only in the seconds after `since`, when the earliest late code starts. A
/// statement that runs less often than once in that many seconds rounds to
/// cold.
fn fill_unreached(short: &[Profile], long: &[Profile], since: f64) -> Vec<Profile> {
    short
        .iter()
        .zip(long)
        .map(|(s, l)| {
            let k = s.seconds / (l.seconds - since).max(s.seconds);
            let fill = |a: &[Vec<u64>], b: &[Vec<u64>]| -> Vec<Vec<u64>> {
                a.iter()
                    .zip(b)
                    .map(|(ra, rb)| {
                        ra.iter()
                            .zip(rb)
                            .map(|(&x, &y)| {
                                if x > 0 {
                                    x
                                } else {
                                    (y as f64 * k).round() as u64
                                }
                            })
                            .collect()
                    })
                    .collect()
            };
            Profile {
                counts: fill(&s.counts, &l.counts),
                low: fill(&s.low, &l.low),
                ..s.clone()
            }
        })
        .collect()
}

/// Hoists `prog` from `ps`, its profile over the first seconds. When a move
/// is priced by the work in late code, `prog` is hoisted again from the
/// profile [`extended`] to reach it. Returns what the hoisting did, the
/// profile its moves were decided from, and whether that is the extended
/// one.
pub fn hoist(
    prog: &mut Program,
    ps: Vec<Profile>,
    goal: crate::goal::Goal,
    run: Run<'_>,
) -> (crate::hoist::Hoisted, Vec<Profile>, bool) {
    let start = (prog.rules.clone(), prog.global_names.clone());
    let done = crate::hoist::hoist(prog, envelope_of(&ps).as_ref(), goal);
    if done.blind.is_empty() {
        return (done, ps, false);
    }
    // The profile's positions are those of the program before it moved.
    let first = (
        std::mem::replace(&mut prog.rules, start.0),
        std::mem::replace(&mut prog.global_names, start.1),
    );
    if let Some(more) = extended(prog, &ps, &done.blind, run) {
        let done = crate::hoist::hoist(prog, envelope_of(&more).as_ref(), goal);
        return (done, more, true);
    }
    (prog.rules, prog.global_names) = first;
    (done, ps, false)
}

/// Outlines `prog` at `rate` from `ps`, its profile over the first seconds
/// (`longer`: it is already the extended one). When a sequence it outlines
/// has an occurrence in late code, whose calls were priced as free, the
/// program is outlined again from the profile [`extended`] to reach it.
pub fn outline(prog: &mut Program, ps: Vec<Profile>, longer: bool, rate: f64, run: Run<'_>) {
    let start = (!longer).then(|| prog.clone());
    let (_, blind) = crate::outline::outline_seen(prog, envelope_of(&ps).as_ref(), rate);
    let Some(mut start) = start.filter(|_| !blind.is_empty()) else {
        return;
    };
    if let Some(more) = extended(&start, &ps, &blind, run) {
        crate::outline::outline(&mut start, envelope_of(&more).as_ref(), rate);
        *prog = start;
    }
}

/// When the late code that the rules `blind` hold first runs: the earliest
/// second among those of them that are late (see the module) and start
/// before [`LATEST`]. `None` if none does.
fn starts(p: &Program, ps: &[Profile], blind: &[usize]) -> Option<f64> {
    let late = late_rules(p, ps);
    blind
        .iter()
        .filter_map(|&i| late.get(i).copied().flatten())
        .filter(|&s| s < LATEST)
        .reduce(f64::min)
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
    let mut gates: FxHashMap<Var, Gate> = FxHashMap::default();
    let mut queue: Vec<(usize, Vec<&Stmt>)> = Vec::new();
    // Roots: rules parked in a timed wait, with a tail: it runs when the
    // wait ends (the soonest, of the scenarios).
    let mut parked: std::collections::BTreeMap<usize, f64> = Default::default();
    for &(i, wake) in ps.iter().flat_map(|pr| &pr.parked) {
        let w = parked.entry(i).or_insert(wake);
        *w = w.min(wake);
    }
    for (i, wake) in parked {
        let Some(r) = p.rules.get(i).filter(|r| !r.disabled) else {
            continue;
        };
        if let Some(tail) = tail_of(r, |at| ran(i, at)) {
            late[i] = Some(wake);
            queue.push((i, tail));
        }
    }
    let subs = subroutine_rules(p);
    loop {
        while let Some((i, stmts)) = queue.pop() {
            let at = late[i].unwrap_or(0.0);
            let (written, calls) = effects_of(p, &stmts);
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

/// The actions of `r` from the first that never ran after one that did, if
/// there is one; `ran` says whether the action at a flat position ran.
fn tail_of(r: &Rule, ran: impl Fn(usize) -> bool) -> Option<Vec<&Stmt>> {
    let mut at = 0;
    let mut entered = false;
    for (k, s) in r.actions.iter().enumerate() {
        let disabled = matches!(s, Stmt::Action { disabled: true, .. });
        if ran(at) {
            entered = true;
        } else if entered && !disabled {
            return Some(r.actions[k..].iter().collect());
        }
        at += flat_size(s);
    }
    None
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

/// What `stmts` do that starts other code: the variables they write, with
/// the numbers where all their writes are of numbers, and each subroutine
/// they call or start.
fn effects_of(p: &Program, stmts: &[&Stmt]) -> (Vec<(Var, Written)>, Vec<SubIdx>) {
    struct Ids {
        calls: [ActionId; 2],
        set: [Option<ActionId>; 2],
        bools: [Option<ValueId>; 2],
    }
    fn number(p: &Program, e: ExprId, ids: &Ids) -> Option<Value> {
        match p.expr(e) {
            Expr::Num(n) => Some(Value::Num(*n)),
            Expr::Value(x, a) if a.is_empty() && Some(*x) == ids.bools[0] => {
                Some(Value::Bool(true))
            }
            Expr::Value(x, a) if a.is_empty() && Some(*x) == ids.bools[1] => {
                Some(Value::Bool(false))
            }
            _ => None,
        }
    }
    /// `Set Global Variable(v, number)` and `Set Player Variable(player, v,
    /// number)`: the variable and the number.
    fn plain(p: &Program, id: ActionId, args: &[ExprId], ids: &Ids) -> Option<(Var, Value)> {
        let (k, v, e) = match (ids.set.iter().position(|a| *a == Some(id))?, args) {
            (0, [v, e]) => (0, *v, *e),
            (1, [_, v, e]) => (1, *v, *e),
            _ => return None,
        };
        match p.expr(v) {
            Expr::VarRef(sc, v) if (k == 0) == (*sc == VarScope::Global) => {
                Some(((*sc, v.0), number(p, e, ids)?))
            }
            _ => None,
        }
    }
    fn walk(p: &Program, s: &Stmt, ids: &Ids, out: &mut Effects) {
        match s {
            Stmt::Action {
                id,
                args,
                disabled: false,
                ..
            } => {
                if ids.calls.contains(id) {
                    out.calls.extend(args.iter().find_map(|&a| match p.expr(a) {
                        Expr::SubRef(s) => Some(*s),
                        _ => None,
                    }));
                }
                match plain(p, *id, args, ids) {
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
                    b.iter().for_each(|s| walk(p, s, ids, out));
                }
            }
            Stmt::While { body, .. } => body.iter().for_each(|s| walk(p, s, ids, out)),
            Stmt::For {
                body, var, player, ..
            } => {
                let scope = if player.is_some() {
                    VarScope::Player
                } else {
                    VarScope::Global
                };
                out.other.insert((scope, var.0));
                body.iter().for_each(|s| walk(p, s, ids, out));
            }
        }
    }
    let (sp, c) = (Special::get(), catalog());
    let ids = Ids {
        calls: [sp.call_subroutine, sp.start_rule],
        set: [
            c.action_by_ident("set_global_var"),
            c.action_by_ident("set_player_var"),
        ],
        bools: [c.value_by_wname("True"), c.value_by_wname("False")],
    };
    let mut out = Effects::default();
    stmts.iter().for_each(|s| walk(p, s, &ids, &mut out));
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

    /// Workshop text of a program with a setup rule that waits `wait`
    /// seconds and sets `go` to 1, and a rule that runs `body` in a loop
    /// of 60 when `go == gate`.
    fn late_loop(wait: &str, gate: u8, body: &str) -> Program {
        let src = format!(
            "variables {{ global: 0: a 1: b 2: x 3: y 4: z 5: go 6: k 7: m 8: _tmp0 }}
            rule(\"start\") {{ event {{ Ongoing - Global; }} actions {{ Wait({wait}, Ignore Condition); Global.go = 1; }} }}
            rule(\"hot\") {{ event {{ Ongoing - Global; }} conditions {{ Global.go == {gate}; }} actions {{ For Global Variable(_tmp0, 0, 60, 1); {body} End; Wait(0.016, Ignore Condition); Loop If Condition Is True; }} }}
"
        );
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(&src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        p
    }

    const INVARIANT: &str = "If(((Global.k * Global.m) + 3) > 4); Global.z += Global._tmp0; End;";
    const REPEATED: &str = "Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y; Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y; Global.x = Global.a + Global._tmp0; Global.y = Global.b * 2; Global.z = Global.x + Global.y;";

    /// Profiles of `p` over its first seconds, and a runner that counts the
    /// longer runs it is asked for and makes them.
    fn setup<'a>(
        p: &Program,
        longer: &'a Cell<u32>,
    ) -> (
        Vec<Profile>,
        impl Fn(&Program, u32) -> Vec<Profile> + use<'a>,
    ) {
        let worlds = ScenarioSet::default().list();
        let ps = crate::profile_scenarios(p, &worlds, false, None, true, crate::PROFILE_TICKS);
        let run = move |p: &Program, ticks: u32| {
            if ticks == LONGEST {
                longer.set(longer.get() + 1);
            }
            crate::profile_scenarios(p, &worlds, false, None, true, ticks)
        };
        (ps, run)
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
            let longer = Cell::new(0);
            let mut p = late_loop(wait, gate, INVARIANT);
            let (ps, run) = setup(&p, &longer);
            let (done, _, extended) = hoist(&mut p, ps, Goal::Speed, &run);
            let what = format!("wait {wait}, gate {gate}");
            assert_eq!(longer.get(), runs, "{what}");
            assert_eq!(extended, runs > 0, "{what}");
            assert_eq!(done.moved > 0, moved, "{what}");
        }
    }

    /// What the first profile saw is decided as it was: the longer profile
    /// adds counts only where the first has none.
    #[test]
    fn the_longer_profile_adds_to_the_first_and_changes_nothing() {
        let p = late_loop("8", 1, INVARIANT);
        let worlds = ScenarioSet::default().list();
        let short = crate::profile_scenarios(&p, &worlds, false, None, true, crate::PROFILE_TICKS);
        let long = crate::profile_scenarios(&p, &worlds, false, None, true, LONGEST);
        let filled = fill_unreached(&short, &long, 8.0);
        let (mut kept, mut added) = (0, 0);
        for (f, s) in filled.iter().zip(&short) {
            for (fr, sr) in f.counts.iter().zip(&s.counts) {
                for (&x, &y) in fr.iter().zip(sr) {
                    if y > 0 {
                        assert_eq!(x, y);
                        kept += 1;
                    } else if x > 0 {
                        added += 1;
                    }
                }
            }
            assert_eq!(f.seconds, s.seconds);
        }
        assert!(kept > 0 && added > 0, "{kept} kept, {added} added");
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
            let mut p = late_loop(wait, gate, REPEATED);
            let before = p.rules.len();
            let (ps, run) = setup(&p, &longer);
            outline(&mut p, ps, false, crate::goal::BALANCED_RATE, &run);
            let what = format!("wait {wait}, gate {gate}");
            assert_eq!(longer.get(), runs, "{what}");
            assert_eq!(p.rules.len() > before, outlined, "{what}");
            // Already profiled the longer time: no more.
            let ps = run(&p, LONGEST);
            let n = longer.get();
            outline(&mut p, ps, true, crate::goal::BALANCED_RATE, &run);
            assert_eq!(longer.get(), n, "{what}");
        }
    }

    /// A gate is open if one of the numbers written to a variable makes its
    /// condition true.
    #[test]
    fn a_gate_is_open_at_the_numbers_written() {
        let p = late_loop("8", 1, INVARIANT);
        let shut = late_loop("8", 2, INVARIANT);
        let worlds = ScenarioSet::default().list();
        let first = |p: &Program| {
            let ps = crate::profile_scenarios(p, &worlds, false, None, true, crate::PROFILE_TICKS);
            late_rules(p, &ps)
        };
        let (open, closed) = (first(&p), first(&shut));
        assert_eq!(open[0].map(|s| s.round()), Some(8.0), "the waiting rule");
        assert_eq!(open[1].map(|s| s.round()), Some(8.0), "go == 1 is started");
        assert_eq!(closed[1], None, "go == 2 is not");
    }
}
