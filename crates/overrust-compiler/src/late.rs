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
pub(crate) const LONGEST: u32 = 3750;
const LATEST: f64 = 55.0;

/// Profiles `p` over a number of ticks.
pub type Run<'a> = &'a dyn Fn(&Program, u32) -> Vec<Profile>;

/// The work of two programs over a number of ticks, in every scenario
/// (actions and a quarter of the values they evaluate, as hoisting prices
/// them); none if a run stopped.
pub type Work<'a> = &'a dyn Fn((&Program, &Program), u32) -> Option<(f64, f64)>;

/// The most rules that run over the longer time, times its ticks, in one
/// scenario: a profile or a measurement of more is not taken, and the first
/// decision stands. The first profile is a twelfth of it; this is 266
/// rules' worth, about 0.3 s of simulation at the cap for each of the three
/// runs (measured; `runtime.ow`, with its 150, is under it).
///
/// Over the cap the decision of the first profile stands whole, and the
/// moves in late code are not priced: a quality cliff, not a slope. On a
/// probe of 270 rules sharing one variable the late rule reads, the
/// extension made 10 hoists under the cap and 4 (the first profile's) over
/// it. A program with a widely shared state variable (a phase, a round)
/// that every rule writes will be over it however few of them are late.
const MAX_RULE_TICKS: usize = 1_000_000;

/// Rule-ticks the longer profile and the measurements have simulated, for
/// tests of what a compile costs (a count, where time is noisy).
static SIMULATED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// See [`SIMULATED`].
pub fn simulated() -> u64 {
    SIMULATED.load(std::sync::atomic::Ordering::Relaxed)
}

fn count_simulated(p: &Program, keep: &[bool], runs: u64) {
    let n = (slice::size(p, keep) as u64) * u64::from(LONGEST) * runs;
    SIMULATED.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the whole of `p` may be simulated over [`LONGEST`] ticks.
pub(crate) fn whole_affordable(p: &Program) -> bool {
    affordable(p, &vec![true; p.rules.len()])
}

/// Whether the rules `keep` names, of `p`, may be simulated over [`LONGEST`]
/// ticks.
fn affordable(p: &Program, keep: &[bool]) -> bool {
    slice::size(p, keep) * LONGEST as usize <= MAX_RULE_TICKS
}

/// `ps`, profiles of `p` over its first seconds, merged with a profile over
/// [`LONGEST`] ticks, if the rules `blind` (indices into `p.rules`) hold late
/// code (see the module). Not if the longer run lost a scenario (the
/// simulator stops a run on the tick budget, say; it stops a longer run
/// whenever it stops a shorter, so equal numbers are the same scenarios): it
/// would decide from fewer scenarios than the first.
fn extended(p: &Program, ps: &[Profile], blind: &[usize], run: Run<'_>) -> Option<Vec<Profile>> {
    let starts: Vec<Option<f64>> = late_rules(p, ps)
        .into_iter()
        .map(|s| s.filter(|&s| s < LATEST))
        .collect();
    if !blind
        .iter()
        .any(|&i| starts.get(i).copied().flatten().is_some())
    {
        return None;
    }
    let since = starts.iter().flatten().copied().reduce(f64::min)?;
    // Only what the late rules depend on is simulated, if that is all that
    // is affordable.
    let roots: Vec<usize> = (0..starts.len()).filter(|&i| starts[i].is_some()).collect();
    let keep = slice::of(p, &roots);
    if !affordable(p, &keep) {
        return None;
    }
    count_simulated(p, &keep, 1);
    let long = run(&slice::without(p, &keep), LONGEST);
    (long.len() == ps.len()).then(|| fill_unreached(ps, &long, &starts, since))
}

/// `short`, profiles of a program over its first seconds, merged with
/// `long`, profiles of it over a longer time. The merged profile is in the
/// time of the late code, from second `since` (the earliest start) to the end
/// of `long`, in whole multiples `f` of the first profile's duration: every
/// count of `short` is multiplied by `f` (rates, and the ratios of a loop's
/// body to its entries, stay exactly as they were). An action that no
/// scenario of `short` counted, in a rule that `starts` says is late, takes
/// its count from `long`, multiplied by the whole number of times its own
/// seconds (from its rule's start to the end) go into the merged profile's:
/// a rule that starts later than the earliest is not rated as if it started
/// with it, and the whole multiple keeps the ratios of its loops. The rate
/// of such a rule is off by less than a third, against up to the ratio of the
/// two windows if each count were left as it is. Code that `short` saw in some
/// scenario only keeps its zeros in the others, so its fewest runs stay as
/// they were.
fn fill_unreached(
    short: &[Profile],
    long: &[Profile],
    starts: &[Option<f64>],
    since: f64,
) -> Vec<Profile> {
    let Some((s0, l0)) = short.first().zip(long.first()) else {
        return Vec::new();
    };
    let window = l0.seconds - since;
    let f = (window / s0.seconds).round().max(1.0);
    let seen = |i: usize, k: usize| {
        short.iter().any(|s| {
            s.counts
                .get(i)
                .and_then(|c| c.get(k))
                .is_some_and(|&n| n > 0)
        })
    };
    // How many times the seconds of a late rule go into the window.
    let times = |i: usize| match starts.get(i).copied().flatten() {
        Some(s) => (window / (l0.seconds - s).max(1e-9)).round().max(1.0) as u64,
        None => 0,
    };
    let fill = |a: &[Vec<u64>], b: &[Vec<u64>]| -> Vec<Vec<u64>> {
        a.iter()
            .enumerate()
            .map(|(i, ra)| {
                ra.iter()
                    .enumerate()
                    .map(|(k, &x)| {
                        let late = times(i);
                        if seen(i, k) || late == 0 {
                            (x as f64 * f).round() as u64
                        } else {
                            b.get(i)
                                .and_then(|r| r.get(k))
                                .map_or(0, |&n| n.saturating_mul(late))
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
fn not_worse(first: &Program, later: &Program, work: Work<'_>) -> bool {
    // Only the rules that differ, and what their counts depend on, are run:
    // the rest does the same work in both.
    let (a, b);
    let (x, y) = if first.rules.len() == later.rules.len() {
        let differing: Vec<usize> = (0..first.rules.len())
            .filter(|&i| first.rules[i] != later.rules[i])
            .collect();
        let keep: Vec<bool> = slice::of(first, &differing)
            .into_iter()
            .zip(slice::of(later, &differing))
            .map(|(p, q)| p || q)
            .collect();
        if !affordable(first, &keep) {
            return false;
        }
        a = slice::without(first, &keep);
        b = slice::without(later, &keep);
        (&a, &b)
    } else {
        let all = vec![true; first.rules.len().max(later.rules.len())];
        if !affordable(first, &all) || !affordable(later, &all) {
            return false;
        }
        (first, later)
    };
    count_simulated(x, &vec![true; x.rules.len()], 2);
    // Less work, or the same work in fewer elements: a tie is not worth the
    // elements it costs.
    match work((x, y), LONGEST) {
        Some((a, b)) => {
            let elements = |p: &Program| crate::program_elements(p, &p.rules);
            b < a || (b == a && elements(later) < elements(first))
        }
        None => false,
    }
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
        if same || not_worse(&first_prog, prog, work) {
            return (later, more, true);
        }
    }
    restore(prog, first);
    (done, ps, false)
}

/// Outlines `prog` at `rate` from `ps`, its profile over the first seconds.
/// When a sequence it outlines
/// has an occurrence in late code, whose calls were priced as free, the
/// program is outlined again from the profile [`extended`] to reach it, and
/// that is kept if it does no more work than the first outlining.
pub fn outline(prog: &mut Program, ps: Vec<Profile>, rate: f64, (run, work): (Run<'_>, Work<'_>)) {
    let mut start = prog.clone();
    let (_, blind) = crate::outline::outline_seen(prog, envelope_of(&ps).as_ref(), rate);
    if blind.is_empty() {
        return;
    }
    if let Some(more) = extended(&start, &ps, &blind, run) {
        crate::outline::outline(&mut start, envelope_of(&more).as_ref(), rate);
        if start.rules == prog.rules || not_worse(prog, &start, work) {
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

mod slice;

#[cfg(test)]
mod tests;
