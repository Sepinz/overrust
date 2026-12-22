//! Loops that never wait (W0601), recursion that never waits (W0603) and
//! `For` loops over a chased variable (W0614).

use super::facts::{self, RANDOM, Var, WORLD};
use super::flow::Time;
use super::{Body, Confidence, Ctx, Finding};
use crate::ir::{Expr, ExprId, VarScope};
use crate::sim::exec::Ins;
use std::collections::HashMap;

pub(super) fn check(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    for r in 0..cx.bodies.len() {
        if cx.bodies[r].is_some() {
            waitless_loops(cx, r, out);
        }
    }
    recursion(cx, out);
    chased_for(cx, out);
}

/// The reads, writes and world actions of a set of nodes.
pub(super) struct Region {
    pub writes: Vec<Var>,
    pub world: bool,
}

pub(super) fn region(cx: &Ctx<'_>, r: usize, nodes: impl Iterator<Item = usize>) -> Region {
    let mut writes = Vec::new();
    let mut world = false;
    for pc in nodes {
        let (_, w, wo) = cx.effect(r, pc);
        writes.extend(w);
        world |= wo;
    }
    writes.sort_unstable();
    writes.dedup();
    Region { writes, world }
}

/// `e` has the same value every time it is evaluated inside a stretch of
/// actions that does `reg`: within a tick nothing else runs (D8), so only
/// the stretch itself can change what `e` reads.
pub(super) fn invariant(cx: &Ctx<'_>, e: ExprId, reg: &Region) -> bool {
    let fl = cx.f.flags(e);
    if fl & RANDOM != 0 || (fl & WORLD != 0 && reg.world) {
        return false;
    }
    let mut rd = Vec::new();
    facts::reads(cx.p, e, &mut rd);
    !rd.iter().any(|v| reg.writes.binary_search(v).is_ok())
}

/// `For` loops whose trip count is fixed when they start: a constant
/// non-zero step, a stop the body cannot change, a variable only the loop
/// writes. Returns their `End` positions.
pub(super) fn bounded_fors(cx: &Ctx<'_>, r: usize, b: &Body<'_>) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut reentry = Reentry::default();
    for &(end, h) in &b.g.for_backs {
        let Ins::For {
            player,
            var,
            stop,
            step,
            ..
        } = b.ins[h]
        else {
            continue;
        };
        let constant_step = matches!(cx.p.expr(step), Expr::Num(s) if *s != 0.0);
        if !constant_step {
            continue;
        }
        let body = region(cx, r, h + 1..end);
        let scope = if player.is_some() {
            VarScope::Player
        } else {
            VarScope::Global
        };
        if body.writes.binary_search(&(scope, var.0)).is_ok()
            || reentry.resets(cx, r, b, (h, end), (scope, var.0))
        {
            continue;
        }
        if invariant(cx, stop, &body) {
            out.push((end, h));
        }
    }
    out
}

/// What it takes to tell whether a `For` entered past its head (a `Skip`
/// into it) has its variable written again between its turns: the head
/// then does not run first, and the count of turns has no bound. A write
/// counts if it can run between two passes of the `End` with no wait and
/// without the head, which sets the variable anew. Each part
/// is found once, on first need.
#[derive(Default)]
struct Reentry {
    /// The first and last node with an edge to each node.
    from: Option<Vec<(usize, usize)>>,
    /// The cycle each node is on, waits apart (`usize::MAX`: none).
    cycle: Option<Vec<usize>>,
    /// The nodes that write each variable.
    writers: HashMap<Var, Vec<usize>>,
}

impl Reentry {
    fn resets(
        &mut self,
        cx: &Ctx<'_>,
        r: usize,
        b: &Body<'_>,
        (h, end): (usize, usize),
        var: Var,
    ) -> bool {
        let body = |x: usize| x > h && x <= end;
        let from = self.from.get_or_insert_with(|| {
            let mut from = vec![(usize::MAX, 0); b.g.succ.len()];
            for (x, to) in b.g.succ.iter().enumerate() {
                for &t in to {
                    let f = &mut from[t as usize];
                    *f = (f.0.min(x), f.1.max(x));
                }
            }
            from
        });
        // From before the head (the head's own edge past it is not in the
        // body) or from after the end.
        if !(h + 1..=end).any(|t| from[t].0 < h || from[t].1 > end) {
            return false;
        }
        let cycle = self.cycle.get_or_insert_with(|| {
            let mut cycle = vec![usize::MAX; b.g.succ.len()];
            let cycles = b.g.cycles(&|v, _| b.time[v] != Time::Yield);
            for (i, c) in cycles.iter().enumerate() {
                c.iter().for_each(|&x| cycle[x] = i);
            }
            for x in 0..b.ins.len() {
                for v in cx.effect(r, x).1 {
                    self.writers.entry(v).or_default().push(x);
                }
            }
            cycle
        });
        if cycle[end] == usize::MAX {
            return false;
        }
        let writers = self.writers.get(&var).into_iter().flatten().copied();
        let near: Vec<usize> = writers
            .filter(|&x| cycle[x] == cycle[end] && x != h && !body(x))
            .collect();
        if near.is_empty() {
            return false;
        }
        // Being on one cycle is not enough: an outer loop's cycle holds a
        // later `For` on the same variable, which runs after this one ends.
        let stop = |x: usize| x == h || b.time[x] == Time::Yield;
        let after = b.g.reach(end, &stop);
        let between: Vec<usize> = near.into_iter().filter(|&x| after[x]).collect();
        !between.is_empty() && b.g.reach_from(&between, &stop)[end]
    }
}

/// The expressions that decide where a branching node goes; `false` when
/// something other than an expression decides (a loop variable the node
/// itself changes). A bounded `For` (see [`bounded_fors`]) runs the same
/// number of times whenever its start, stop and step are the same, so its
/// head and `End` are decided by those.
pub(super) fn decisions(
    cx: &Ctx<'_>,
    r: usize,
    b: &Body<'_>,
    bounded: &[(usize, usize)],
    pc: usize,
    out: &mut Vec<ExprId>,
) -> bool {
    let a = cx.a;
    let for_head = |h: usize| bounded.iter().any(|&(_, bh)| bh == h);
    match b.ins[pc] {
        Ins::If { cond, next } => {
            out.push(cond);
            let mut at = next;
            while let Some(Ins::ElseIf { cond, next, .. }) = b.ins.get(at) {
                out.push(*cond);
                at = *next;
            }
        }
        Ins::While { cond, .. } => out.push(cond),
        Ins::For {
            player,
            stop,
            step,
            start,
            ..
        } => {
            out.extend([start, stop, step]);
            out.extend(player);
            return for_head(pc);
        }
        Ins::End { back: Some(h) } => {
            if let Ins::For {
                player,
                stop,
                step,
                start,
                ..
            } = b.ins[h]
            {
                out.extend([start, stop, step]);
                out.extend(player);
                return for_head(h);
            }
        }
        Ins::Act { id, args } => {
            if id == a.loop_if || id == a.abort_if || id == a.skip_if {
                out.extend(args.iter().take(2).copied());
            } else if id == a.skip {
                out.extend(args.first().copied());
            } else if id == a.loop_if_false
                || id == a.loop_if_true
                || id == a.abort_if_false
                || id == a.abort_if_true
            {
                // The rule's conditions; a subroutine's are its caller's.
                let rule = &cx.p.rules[r];
                if matches!(rule.event, crate::ir::EventHeader::Subroutine(_)) {
                    return false;
                }
                out.extend(rule.conditions.iter().copied());
            }
        }
        _ => {}
    }
    true
}

/// Whether an edge of a rule can be on a path that goes round without
/// waiting: not out of a wait, not the next turn of a bounded `For`, and
/// not one the rule's conditions rule out (`held`).
fn wait_free<'a>(
    cx: &'a Ctx<'_>,
    body: &'a Body<'_>,
    bounded: &'a [(usize, usize)],
    held: bool,
) -> impl Fn(usize, usize) -> bool + 'a {
    move |v, w| {
        body.time[v] != Time::Yield
            && !bounded.iter().any(|&(e, h)| e == v && w == h + 1)
            && !(held && condition_edge_never_taken(cx, body, v, w))
    }
}

/// How often a rule can go back through a `Loop` without waiting.
pub(super) enum Restarts {
    Never,
    /// Only by way of further turns of bounded `For`s (a `Skip` into one,
    /// say), whose heads these are: as often as they turn.
    ByTurns(Vec<usize>),
    /// Without end: a cycle [`waitless_loops`] reports.
    WithoutEnd,
}

pub(super) fn restarts(cx: &Ctx<'_>, r: usize, body: &Body<'_>, held: bool) -> Restarts {
    if !body.ins.iter().any(|i| cx.a.restarts(i)) {
        return Restarts::Never;
    }
    // The cycle from the start through a `Loop` that stays on such edges.
    let cycle = |bounded: &[(usize, usize)]| {
        let keep = wait_free(cx, body, bounded, held);
        let loops_back = |x: usize| {
            cx.a.restarts(&body.ins.get(x).copied().unwrap_or(Ins::Disabled))
                && body.g.succ[x].contains(&0)
                && keep(x, 0)
        };
        // Cycles are sorted: one through the start begins with it.
        let through = |c: &Vec<usize>| c[0] == 0 && c.iter().any(|&x| loops_back(x));
        body.g.cycles(&keep).into_iter().find(through)
    };
    let Some(all) = cycle(&[]) else {
        return Restarts::Never;
    };
    let bounded = bounded_fors(cx, r, body);
    if cycle(&bounded).is_some() {
        return Restarts::WithoutEnd;
    }
    let on = |x: usize| all.binary_search(&x).is_ok();
    let turning = bounded.iter().filter(|&&(e, h)| on(e) && on(h + 1));
    Restarts::ByTurns(turning.map(|&(_, h)| h).collect())
}

fn waitless_loops(cx: &Ctx<'_>, r: usize, out: &mut Vec<Finding>) {
    let Some(b) = &cx.bodies[r] else { return };
    let bounded = bounded_fors(cx, r, b);
    let held = conditions_hold(cx, r, b);
    let keep = wait_free(cx, b, &bounded, held);
    let cycles = b.g.cycles(&keep);
    if cycles.is_empty() {
        return;
    }
    let reached = b.g.reach(0, &|_| false);
    for c in cycles {
        if !reached[c[0]] {
            continue;
        }
        let inside = |x: usize| c.binary_search(&x).is_ok();
        // An edge out of the loop that can be taken.
        let leaves =
            |x: usize, y: usize| !inside(y) && !(held && condition_edge_never_taken(cx, b, x, y));
        let maybe = c.iter().any(|&x| b.time[x] == Time::Maybe);
        let exits = c
            .iter()
            .any(|&x| b.g.succ[x].iter().any(|&y| leaves(x, y as usize)));
        let reg = region(cx, r, c.iter().copied());
        let mut decided = Vec::new();
        let mut fixed = true;
        for &x in &c {
            if b.g.succ[x].len() > 1 {
                fixed &= decisions(cx, r, b, &bounded, x, &mut decided);
            }
        }
        let invariant_exit = fixed && decided.iter().all(|&e| invariant(cx, e, &reg));
        // Whether a `Wait Until` or a call that may wait does so can depend
        // on what the loop changes: then the loop may well wait in time.
        let maybe_varies = c
            .iter()
            .any(|&x| b.time[x] == Time::Maybe && !wait_invariant(cx, b, x, &reg));
        // The loop's head: the target of its first back edge.
        let (from, head) = c
            .iter()
            .flat_map(|&x| b.g.succ[x].iter().map(move |&y| (x, y as usize)))
            .filter(|&(x, y)| y <= x && inside(y) && keep(x, y))
            .min_by_key(|&(_, y)| y)
            .unwrap_or((c[0], c[0]));
        let at = if head == 0 && matches!(b.ins.get(from), Some(Ins::Act { .. })) {
            cx.src(r, from)
        } else {
            cx.src(r, head)
        };
        // An exit decided at the head is decided before the body runs: if
        // the body runs once, it runs forever. One decided further in can
        // be taken on the first pass, so the loop may well end.
        let head_exits = c
            .iter()
            .all(|&x| x == head || !b.g.succ[x].iter().any(|&y| leaves(x, y as usize)));
        let conf = if (exits && !invariant_exit) || maybe_varies {
            Confidence::Heuristic
        } else if maybe || (exits && !head_exits) {
            Confidence::Possible
        } else {
            Confidence::Proven
        };
        let msg = if !exits {
            "this loop never waits and never ends".to_string()
        } else if invariant_exit {
            "this loop never waits, and nothing in it changes what decides whether it ends"
                .to_string()
        } else {
            "this loop never waits, and how often it runs depends on values it changes".to_string()
        };
        let mut f = Finding::new("W0601", conf, r, at, msg).note(
            "the game shuts the server down when a rule runs without end in one tick \
             (no other rule runs until it waits)",
        );
        if exits && invariant_exit {
            let mut vars = Vec::new();
            for &e in &decided {
                facts::reads(cx.p, e, &mut vars);
            }
            vars.sort_unstable();
            vars.dedup();
            let names: Vec<String> = vars
                .iter()
                .map(|&v| format!("`{}`", cx.var_name(v)))
                .collect();
            let once = if head_exits {
                "once it runs, it runs forever"
            } else {
                "unless it ends on its first pass, it runs forever"
            };
            f = f.note(if names.is_empty() {
                once.to_string()
            } else {
                format!(
                    "{once}: it ends on {}, which nothing in the loop changes",
                    names.join(", ")
                )
            });
        }
        if maybe {
            f = f.note("unless a `Wait Until` or a called subroutine in it waits");
        }
        f = f.help(
            "wait inside the loop (`wait(0.016)` is one tick), or change what ends it inside it",
        );
        out.push(f);
    }
}

/// Whether the rule's conditions hold at every action: there are none; or
/// it runs only when they do, nothing in it can wait (so nothing else
/// runs), and nothing in it changes what they read.
pub(super) fn conditions_hold(cx: &Ctx<'_>, r: usize, b: &Body<'_>) -> bool {
    let rule = &cx.p.rules[r];
    // A subroutine's conditions are its caller's.
    if matches!(rule.event, crate::ir::EventHeader::Subroutine(_)) {
        return false;
    }
    // No conditions are true at any time.
    if rule.conditions.is_empty() {
        return true;
    }
    if b.time.iter().any(|&t| t != Time::Plain) {
        return false;
    }
    let reg = region(cx, r, 0..b.ins.len());
    rule.conditions.iter().all(|&c| invariant(cx, c, &reg))
}

/// With the conditions holding, `Loop If Condition Is False` never loops
/// and `Loop If Condition Is True` always does; `Abort If Condition Is
/// True` always aborts and `Abort If Condition Is False` never does.
pub(super) fn condition_edge_never_taken(cx: &Ctx<'_>, b: &Body<'_>, v: usize, w: usize) -> bool {
    let a = cx.a;
    match b.ins.get(v) {
        Some(Ins::Act { id, .. }) if *id == a.loop_if_false => w <= v,
        Some(Ins::Act { id, .. }) if *id == a.loop_if_true => w > v,
        // As the last action it gets to the end either way.
        Some(Ins::Act { id, .. }) if *id == a.abort_if_true => w == v + 1 && w < b.ins.len(),
        Some(Ins::Act { id, .. }) if *id == a.abort_if_false => w != v + 1,
        _ => false,
    }
}

/// Whether a node that may wait decides so the same way however often a
/// stretch doing `reg` runs.
fn wait_invariant(cx: &Ctx<'_>, b: &Body<'_>, pc: usize, reg: &Region) -> bool {
    let Some(Ins::Act { id, args }) = b.ins.get(pc).copied() else {
        return true;
    };
    if id == cx.a.wait_until {
        return args.first().is_none_or(|&e| invariant(cx, e, reg));
    }
    if id == cx.a.call
        && let Some(t) = cx.sub_of(args)
    {
        let s = &cx.sums[t];
        return !s.reads.iter().any(|v| reg.writes.binary_search(v).is_ok());
    }
    true
}

/// Subroutines that call each other in a cycle without waiting, on every
/// path: the calls nest without end.
fn recursion(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    // calls[s]: (callee, call node) for calls a subroutine certainly makes
    // before it can wait.
    let n = cx.bodies.len();
    let mut calls: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (s, body) in cx.bodies.iter().enumerate() {
        let Some(b) = body else { continue };
        if !matches!(cx.p.rules[s].event, crate::ir::EventHeader::Subroutine(_)) {
            continue;
        }
        for (pc, ins) in b.ins.iter().enumerate() {
            let Ins::Act { id, args } = *ins else {
                continue;
            };
            if id != cx.a.call {
                continue;
            }
            let Some(t) = cx.sub_of(args) else { continue };
            // Every path from the start reaches this call, and none waits
            // first.
            let seen = b.g.reach(0, &|x| x == pc || b.time[x] != Time::Plain);
            let early = (0..seen.len()).any(|x| seen[x] && x != pc && b.time[x] != Time::Plain);
            if !seen[b.g.end()] && !early {
                calls[s].push((t, pc));
            }
        }
    }
    let mut reported = vec![false; n];
    for s in 0..n {
        if reported[s] || calls[s].is_empty() {
            continue;
        }
        // A path from s back to s along certain calls.
        let mut prev: Vec<Option<(usize, usize)>> = vec![None; n];
        let mut work = vec![s];
        let mut seen = vec![false; n];
        let mut found = None;
        'search: while let Some(x) = work.pop() {
            for &(t, pc) in &calls[x] {
                if t == s {
                    found = Some((x, pc));
                    break 'search;
                }
                if !seen[t] {
                    seen[t] = true;
                    prev[t] = Some((x, pc));
                    work.push(t);
                }
            }
        }
        let Some((last, pc)) = found else { continue };
        let mut chain = vec![(last, pc)];
        let mut x = last;
        while x != s {
            let Some((p, ppc)) = prev[x] else { break };
            chain.push((p, ppc));
            x = p;
        }
        chain.reverse();
        for &(m, _) in &chain {
            reported[m] = true;
        }
        let names: Vec<String> = chain
            .iter()
            .map(|&(m, _)| format!("`{}`", cx.rule_name(m)))
            .collect();
        let (first, at) = chain[0];
        let msg = if chain.len() == 1 {
            format!(
                "subroutine `{}` calls itself before it can wait",
                cx.rule_name(first)
            )
        } else {
            format!(
                "subroutines {} call each other in a cycle before any of them can wait",
                names.join(", ")
            )
        };
        let mut f = Finding::new("W0603", Confidence::Proven, first, cx.src(first, at), msg)
            .note("every call nests inside the last, without end, in one tick")
            .note("the simulator stops at 10,000 nested calls; the game's limit is 1,024 per the patch notes (not checked in game, check C6)")
            .help("stop the recursion with a condition, or wait before the call");
        for &(m, cpc) in &chain[1..] {
            f = f.related(m, cx.src(m, cpc), "calls on from here");
        }
        out.push(f);
    }
}

/// A `For` loop over a variable some chase action names does not run
/// (community report).
fn chased_for(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let mut chased: Vec<Var> = Vec::new();
    // Disabled rules count too: the report says the chase need only exist.
    for rule in &cx.p.rules {
        collect_chases(cx, &rule.actions, &mut chased);
    }
    if chased.is_empty() {
        return;
    }
    for (r, b) in cx.bodies.iter().enumerate() {
        let Some(b) = b else { continue };
        for (pc, ins) in b.ins.iter().enumerate() {
            if let Ins::For { player, var, .. } = *ins {
                let scope = if player.is_some() {
                    VarScope::Player
                } else {
                    VarScope::Global
                };
                if chased.contains(&(scope, var.0)) {
                    out.push(
                        Finding::new(
                            "W0614",
                            Confidence::Possible,
                            r,
                            cx.src(r, pc),
                            format!(
                                "this loop's variable `{}` is chased elsewhere: the game does not run such a loop",
                                cx.var_name((scope, var.0))
                            ),
                        )
                        .note("a community report (not yet checked in game): a `For` loop whose variable any chase action names, even in a disabled rule, does not run")
                        .help("give the loop a variable of its own"),
                    );
                }
            }
        }
    }
}

fn collect_chases(cx: &Ctx<'_>, stmts: &[crate::ir::Stmt], out: &mut Vec<Var>) {
    use crate::ir::Stmt;
    for s in stmts {
        match s {
            Stmt::Action { id, args, .. } => {
                if cx.a.chases.contains(id) {
                    facts::writes(cx.p, args, out);
                }
            }
            Stmt::If {
                then, elifs, els, ..
            } => {
                collect_chases(cx, then, out);
                for (_, b) in elifs {
                    collect_chases(cx, b, out);
                }
                if let Some(b) = els {
                    collect_chases(cx, b, out);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => collect_chases(cx, body, out),
        }
    }
}
