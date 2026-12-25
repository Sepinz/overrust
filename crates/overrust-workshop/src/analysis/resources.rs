//! Things the game has a limited number of: entities never destroyed
//! (W0605), more texts than the game shows at once (W0606), arrays that
//! only grow (W0607).

use super::facts::{self, Var};
use super::flow::Graph;
use super::loops::{bounded_fors, decisions, region};
use super::{ARRAY_LIMIT, Confidence, Ctx, Finding, TEXT_LIMIT};
use crate::ir::{EventHeader, Expr, ExprId};
use crate::sim::entities::{Counts, KINDS};
use crate::sim::exec::Ins;
use overrust_catalog::{ActionId, catalog};

/// How often a rule (or a statement) runs.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Runs {
    Never,
    /// Once per game: an `Ongoing - Global` rule without conditions.
    Once,
    /// Once per player who joins: `Ongoing - Each Player` or `Player Joined
    /// Match` without conditions.
    PerPlayer,
    /// Any number of times: conditions, events, loops.
    Repeats,
    /// In a loop that never ends.
    Forever,
}

/// Where a statement runs in its list: in a loop (that never ends?) and
/// how many times bounded loops around it run it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Site {
    pub in_loop: bool,
    pub forever: bool,
    /// The product of the trip counts of the bounded `For` loops around
    /// it; `None` if one is not a constant.
    pub mult: Option<f64>,
    /// Whether no loop around it can be left early (`break`, `abort`,
    /// `loop`), so that it runs `mult` times whenever it runs once.
    pub exact: bool,
    /// In a loop that never ends but not on every pass, behind a condition
    /// that reads what the loop changes (`if !made { ...; made = true; }`).
    pub guarded: bool,
}

impl Site {
    /// A site outside every loop.
    const DEFAULT: Site = Site {
        in_loop: false,
        forever: false,
        mult: Some(1.0),
        exact: true,
        guarded: false,
    };
}

pub(crate) struct Places {
    /// By rule: how often it runs.
    pub runs: Vec<Runs>,
    /// By rule and node.
    pub sites: Vec<Vec<Site>>,
}

impl Places {
    pub fn new(cx: &Ctx<'_>) -> Places {
        let n = cx.bodies.len();
        let mut sites = vec![Vec::new(); n];
        for (r, b) in cx.bodies.iter().enumerate() {
            let Some(b) = b else { continue };
            let bounded = bounded_fors(cx, r, b);
            let keep = |v: usize, w: usize| !bounded.iter().any(|&(e, h)| e == v && w == h + 1);
            let cycles = b.g.cycles(&keep);
            // No loop: every site is the default (`sites[r]` stays empty).
            if cycles.is_empty() && bounded.is_empty() {
                continue;
            }
            let mut s = vec![Site::DEFAULT; b.ins.len() + 1];
            let reached = b.g.reach(0, &|_| false);
            for c in cycles {
                // Code that never runs is in no loop.
                if !reached[c[0]] {
                    continue;
                }
                let inside = |x: usize| c.binary_search(&x).is_ok();
                let exits = c
                    .iter()
                    .any(|&x| b.g.succ[x].iter().any(|&y| !inside(y as usize)));
                for &x in &c {
                    s[x].in_loop = true;
                }
                if !exits {
                    let every = every_pass(&b.g, &c);
                    let reg = region(cx, r, c.iter().copied());
                    let mut decided = Vec::new();
                    for &x in &c {
                        if b.g.succ[x].len() > 1 {
                            decisions(cx, r, b, &bounded, x, &mut decided);
                        }
                    }
                    let mut rd = Vec::new();
                    for &e in &decided {
                        facts::reads(cx.p, e, &mut rd);
                    }
                    let self_guarded = rd.iter().any(|v| reg.writes.binary_search(v).is_ok());
                    for (i, &x) in c.iter().enumerate() {
                        s[x].forever |= every[i];
                        s[x].guarded |= !every[i] && self_guarded;
                    }
                }
            }
            for &(end, h) in &bounded {
                let n = match b.ins[h] {
                    Ins::For {
                        start, stop, step, ..
                    } => const_trips(cx, start, stop, step),
                    _ => None,
                };
                let early = (h + 1..end).any(|x| {
                    b.g.succ[x]
                        .iter()
                        .any(|&y| (y as usize) <= h || (y as usize) > end)
                });
                for site in &mut s[h + 1..end] {
                    site.mult = match (site.mult, n) {
                        (Some(m), Some(k)) => Some(m * k),
                        _ => None,
                    };
                    site.exact &= !early;
                }
            }
            sites[r] = s;
        }
        let mut runs = vec![Runs::Never; n];
        for (r, rule) in cx.p.rules.iter().enumerate() {
            if cx.bodies[r].is_none() {
                continue;
            }
            let ident = match rule.event {
                EventHeader::Subroutine(_) => continue,
                EventHeader::Global(e) | EventHeader::Player { event: e, .. } => {
                    catalog().event(e).ident
                }
            };
            runs[r] = match (ident, rule.conditions.is_empty()) {
                ("ongoing_global", true) => Runs::Once,
                // Once for each player who joins (again after a rejoin; L6
                // checks whether what such a rule made for them goes).
                ("ongoing_each_player" | "player_joined_match", true) => Runs::PerPlayer,
                _ => Runs::Repeats,
            };
        }
        // Subroutines run as often as their callers' calls do.
        let mut calls = Vec::new();
        for (r, b) in cx.bodies.iter().enumerate() {
            let Some(b) = b else { continue };
            for (pc, ins) in b.ins.iter().enumerate() {
                if let Ins::Act { id, args } = *ins
                    && (id == cx.a.call || id == cx.a.start_rule)
                    && let Some(t) = cx.sub_of(args)
                {
                    calls.push((r, pc, t));
                }
            }
        }
        let site = |sites: &[Vec<Site>], r: usize, pc: usize| {
            sites[r].get(pc).copied().unwrap_or(Site::DEFAULT)
        };
        for _ in 0..n.min(256) {
            let mut changed = false;
            for &(r, pc, t) in &calls {
                if runs[r] == Runs::Never {
                    continue;
                }
                let here = site_runs(runs[r], site(&sites, r, pc));
                if here > runs[t] {
                    runs[t] = here;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        Places { runs, sites }
    }

    /// Where `pc` of rule `r` sits: in a loop, how many times.
    pub fn site(&self, r: usize, pc: usize) -> Site {
        self.sites[r].get(pc).copied().unwrap_or(Site::DEFAULT)
    }

    pub fn at(&self, r: usize, pc: usize) -> Runs {
        site_runs(self.runs[r], self.site(r, pc))
    }
}

/// Which nodes of `c` (sorted, a cycle with no exit, entered at `c[0]`)
/// run on every pass: those that dominate the return to `c[0]`
/// (Cooper, Harvey and Kennedy's iteration).
fn every_pass(g: &Graph, c: &[usize]) -> Vec<bool> {
    let n = c.len();
    let idx = |x: u32| c.binary_search(&(x as usize)).ok();
    // Depth-first from the head over edges inside the cycle; an edge back
    // to the head goes to `n`, the end of a pass.
    let mut post = Vec::with_capacity(n + 1);
    let mut seen = vec![false; n + 1];
    let mut stack = vec![(0usize, 0usize)];
    seen[0] = true;
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n + 1];
    while let Some(top) = stack.last_mut() {
        let (v, k) = *top;
        let succ = &g.succ[c[v]];
        if k < succ.len() {
            top.1 += 1;
            let Some(j) = idx(succ[k]) else { continue };
            let j = if j == 0 { n } else { j };
            preds[j].push(v);
            if !seen[j] {
                seen[j] = true;
                if j == n {
                    post.push(n);
                } else {
                    stack.push((j, 0));
                }
            }
        } else {
            post.push(v);
            stack.pop();
        }
    }
    let mut every = vec![false; n];
    if !seen[n] {
        return every;
    }
    let mut order = vec![usize::MAX; n + 1];
    for (i, &v) in post.iter().enumerate() {
        order[v] = i;
    }
    let mut idom = vec![usize::MAX; n + 1];
    idom[0] = 0;
    let mut changed = true;
    while changed {
        changed = false;
        for &v in post.iter().rev() {
            if v == 0 {
                continue;
            }
            let mut new = usize::MAX;
            for &p in &preds[v] {
                if idom[p] == usize::MAX {
                    continue;
                }
                new = if new == usize::MAX {
                    p
                } else {
                    let (mut a, mut b) = (p, new);
                    while a != b {
                        while order[a] < order[b] {
                            a = idom[a];
                        }
                        while order[b] < order[a] {
                            b = idom[b];
                        }
                    }
                    a
                };
            }
            if new != idom[v] {
                idom[v] = new;
                changed = true;
            }
        }
    }
    let mut v = idom[n];
    while v != usize::MAX {
        every[v] = true;
        if v == 0 {
            break;
        }
        v = idom[v];
    }
    every
}

/// Whether a condition in rule `r` reads `v` (a length check before an
/// append keeps the array bounded).
fn guarded_by(cx: &Ctx<'_>, r: usize, v: Var) -> bool {
    let Some(b) = &cx.bodies[r] else { return false };
    let bounded = bounded_fors(cx, r, b);
    let mut decided = Vec::new();
    for x in 0..b.ins.len() {
        if b.g.succ[x].len() > 1 {
            decisions(cx, r, b, &bounded, x, &mut decided);
        }
    }
    let mut rd = Vec::new();
    for &e in &decided {
        facts::reads(cx.p, e, &mut rd);
    }
    rd.contains(&v)
}

fn site_runs(rule: Runs, s: Site) -> Runs {
    if rule == Runs::Never {
        Runs::Never
    } else if s.forever {
        Runs::Forever
    } else if s.in_loop {
        rule.max(Runs::Repeats)
    } else {
        rule
    }
}

fn const_trips(cx: &Ctx<'_>, start: ExprId, stop: ExprId, step: ExprId) -> Option<f64> {
    let num = |e: ExprId| match cx.p.expr(e) {
        Expr::Num(n) => Some(*n),
        _ => None,
    };
    let step = super::facts::number(cx.p, step)?;
    let (a, b, s) = (num(start)?, num(stop)?, step);
    Some(if s > 0.0 {
        ((b - a) / s).ceil().max(0.0)
    } else if s < 0.0 {
        ((a - b) / -s).ceil().max(0.0)
    } else {
        0.0
    })
}

/// "a" or "an" before `word`.
pub(super) fn article(word: &str) -> &'static str {
    if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

fn ids(list: &[&str]) -> Vec<ActionId> {
    list.iter()
        .filter_map(|a| catalog().action_by_ident(a))
        .collect()
}

/// Durations up to this end by themselves; the game's own "forever" is
/// 9999 by convention.
const SELF_ENDING: f64 = 9000.0;

pub(super) fn check(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let places = cx.places();
    entities(cx, places, out);
    texts_at_start(cx, places, out);
    arrays(cx, places, out);
}

/// Every enabled action, with its rule and node.
fn actions<'a>(cx: &'a Ctx<'_>) -> impl Iterator<Item = (usize, usize, ActionId, &'a [ExprId])> {
    cx.bodies.iter().enumerate().flat_map(|(r, b)| {
        b.iter().flat_map(move |b| {
            b.ins
                .iter()
                .enumerate()
                .filter_map(move |(pc, i)| match *i {
                    Ins::Act { id, args } => Some((r, pc, id, args)),
                    _ => None,
                })
        })
    })
}

fn entities(cx: &Ctx<'_>, places: &Places, out: &mut Vec<Finding>) {
    for k in KINDS {
        let creates = ids(k.creates);
        let destroys = ids(k.destroys);
        let destroyed = actions(cx)
            .any(|(r, _, id, _)| destroys.contains(&id) && places.runs[r] != Runs::Never);
        if destroyed {
            continue;
        }
        let mut done = vec![false; cx.p.rules.len()];
        for (r, pc, id, args) in actions(cx) {
            if !creates.contains(&id) || done[r] {
                continue;
            }
            if let Some(d) = k.duration
                && matches!(args.get(d).map(|&e| cx.p.expr(e)), Some(Expr::Num(t)) if *t < SELF_ENDING)
            {
                continue;
            }
            let runs = places.at(r, pc);
            let timed = k
                .duration
                .is_some_and(|d| !matches!(args.get(d).map(|&e| cx.p.expr(e)), Some(Expr::Num(_))));
            let conf = match runs {
                Runs::Forever | Runs::Repeats if places.site(r, pc).guarded => {
                    Confidence::Heuristic
                }
                Runs::Forever if !timed => Confidence::Proven,
                Runs::Forever | Runs::Repeats => Confidence::Possible,
                _ => continue,
            };
            done[r] = true;
            let why = if runs == Runs::Forever {
                "it runs in a loop that never ends"
            } else if places.site(r, pc).in_loop {
                "it runs in a loop"
            } else {
                "the rule runs more than once"
            };
            let mut f = Finding::new(
                "W0605",
                conf,
                r,
                cx.src(r, pc),
                format!(
                    "this creates {} {} each time it runs, and nothing in the program removes one",
                    article(k.what),
                    k.what
                ),
            )
            .note(format!("{why}, so they pile up"));
            f = match (k.limit, k.counts) {
                (Some(l), Counts::Text) => f.note(format!(
                    "the game shows at most {l} HUD and in-world texts at once (check L1, 2026-12-01); \
                     after that, new ones do not appear"
                )),
                (Some(l), _) => f.note(format!(
                    "the game keeps at most {l} effects, beam effects and icons at once, taken to be shared (check {}); \
                     after that, new ones are not created",
                    k.limit_check.unwrap_or("not recorded")
                )),
                (None, _) => f.note(
                    "the game's limit on these is not known; each one also costs server work",
                ),
            };
            out.push(f.help(format!(
                "keep the id this creates and remove the {} when it is no longer needed, or create it once",
                k.what
            )));
        }
    }
}

/// Whether every run of rule `r` reaches node `pc`: no path avoiding it
/// ends the rule, and none loops (bounded `For` loops aside, which end).
pub(super) fn certain(cx: &Ctx<'_>, r: usize, pc: usize) -> bool {
    let Some(b) = &cx.bodies[r] else { return false };
    let avoid = b.g.reach(0, &|x| x == pc);
    if !avoid[pc] || avoid[b.g.end()] {
        return false;
    }
    let bounded = bounded_fors(cx, r, b);
    let keep = |v: usize, w: usize| {
        v != pc
            && w != pc
            && avoid[v]
            && avoid[w]
            && !bounded.iter().any(|&(e, h)| e == v && w == h + 1)
    };
    b.g.cycles(&keep).is_empty()
}

fn texts_at_start(cx: &Ctx<'_>, places: &Places, out: &mut Vec<Finding>) {
    let creates: Vec<ActionId> = KINDS
        .iter()
        .filter(|k| k.counts == Counts::Text)
        .flat_map(|k| ids(k.creates))
        .collect();
    let (mut sure, mut once, mut each) = (0.0, 0.0, 0.0);
    let mut heaviest: Option<(f64, usize, usize)> = None;
    for (r, pc, id, _) in actions(cx) {
        if !creates.contains(&id) {
            continue;
        }
        let s = places.site(r, pc);
        let (Some(m), false) = (s.mult, s.in_loop) else {
            continue;
        };
        match places.runs[r] {
            Runs::Once => {
                once += m;
                if certain(cx, r, pc) {
                    // A loop left early may run it only once.
                    sure += if s.exact { m } else { 1.0 };
                }
            }
            Runs::PerPlayer => each += m,
            _ => continue,
        }
        if heaviest.is_none_or(|h| m > h.0) {
            heaviest = Some((m, r, pc));
        }
    }
    let limit = f64::from(TEXT_LIMIT);
    let players = f64::from(cx.o.players);
    let total = once + each * players;
    let Some((_, r, pc)) = heaviest else { return };
    // Texts destroyed in between need not all exist at once.
    let destroys: Vec<ActionId> = KINDS
        .iter()
        .filter(|k| k.counts == Counts::Text)
        .flat_map(|k| ids(k.destroys))
        .collect();
    let destroyed =
        actions(cx).any(|(r, _, id, _)| destroys.contains(&id) && places.runs[r] != Runs::Never);
    let conf = if sure > limit && !destroyed {
        Confidence::Proven
    } else if total > limit {
        Confidence::Possible
    } else {
        return;
    };
    let shown = if conf == Confidence::Proven {
        sure
    } else {
        total
    };
    let mut f = Finding::new(
        "W0606",
        conf,
        r,
        cx.src(r, pc),
        format!(
            "the rules that run at the start create {shown:.0} texts; the game shows at most {TEXT_LIMIT} at once"
        ),
    )
    .note("HUD and in-world texts share the limit (check L1, 2026-12-01)");
    if destroyed {
        f = f.note("unless the program destroys enough of them before it creates the rest");
    }
    if each > 0.0 {
        f = f.note(format!(
            "{each:.0} of them per player, counted for {} players",
            cx.o.players
        ));
    }
    out.push(f.help(
        "show one text to all players with `local_player()` in it, instead of one per player",
    ));
}

/// How a statement changes an array variable.
enum Use {
    Append(Var),
    Shrink(Var),
}

fn array_use(cx: &Ctx<'_>, id: ActionId, args: &[ExprId], out: &mut Vec<Use>) {
    let sp = crate::Special::get();
    let c = catalog();
    let mut var = Vec::new();
    facts::writes(cx.p, args, &mut var);
    let Some(&v) = var.first() else { return };
    if id == cx.a.mod_gv || id == cx.a.mod_pv {
        let op = args.iter().find_map(|&a| match cx.p.expr(a) {
            Expr::Literal(e, k) if *e == sp.operation => Some(*k),
            _ => None,
        });
        let append = facts::operation(c, "AppendToArray");
        out.push(if op.is_some() && op == append {
            Use::Append(v)
        } else {
            Use::Shrink(v)
        });
    } else if id == cx.a.set_gv || id == cx.a.set_pv {
        let value = args.last().map(|&e| cx.p.expr(e));
        let self_append = match value {
            Some(Expr::Value(f, a)) if *f == sp.append_to_array => {
                let mut rd = Vec::new();
                if let Some(&first) = a.first() {
                    facts::reads(cx.p, first, &mut rd);
                }
                a.first().is_some_and(|&first| {
                    matches!(cx.p.expr(first), Expr::Global(_) | Expr::Player(..))
                }) && rd.contains(&v)
            }
            _ => false,
        };
        out.push(if self_append {
            Use::Append(v)
        } else {
            Use::Shrink(v)
        });
    } else if !cx.a.chases.contains(&id) {
        // At-index writes neither shrink nor surely grow; others (`For`
        // loops are not actions) are unknown.
        let at_index = [sp.set_global_var_at_index, sp.set_player_var_at_index];
        if !at_index.contains(&id) {
            out.push(Use::Shrink(v));
        }
    } else {
        out.push(Use::Shrink(v));
    }
}

fn arrays(cx: &Ctx<'_>, places: &Places, out: &mut Vec<Finding>) {
    let mut appends: Vec<(Var, usize, usize)> = Vec::new();
    let mut shrunk: Vec<Var> = Vec::new();
    for (r, pc, id, args) in actions(cx) {
        if places.runs[r] == Runs::Never {
            continue;
        }
        let mut uses = Vec::new();
        array_use(cx, id, args, &mut uses);
        // A write that runs once per game (the globals' initializer, a
        // setup rule) cannot keep a growing array short.
        let once = places.at(r, pc) == Runs::Once;
        for u in uses {
            match u {
                Use::Append(v) => appends.push((v, r, pc)),
                Use::Shrink(v) if !once => shrunk.push(v),
                Use::Shrink(_) => {}
            }
        }
    }
    // `For` loops write their variable too.
    for b in cx.bodies.iter().flatten() {
        for ins in &b.ins {
            if let Ins::For { player, var, .. } = ins {
                let scope = if player.is_some() {
                    crate::ir::VarScope::Player
                } else {
                    crate::ir::VarScope::Global
                };
                shrunk.push((scope, var.0));
            }
        }
    }
    shrunk.sort_unstable();
    shrunk.dedup();
    let mut seen: Vec<Var> = Vec::new();
    for (v, r, pc) in appends {
        if shrunk.binary_search(&v).is_ok() || seen.contains(&v) {
            continue;
        }
        let conf = match places.at(r, pc) {
            // `if recent.len() < 10 { recent.push(..) }`: bounded by a
            // condition on the array, or by what the loop changes.
            Runs::Forever | Runs::Repeats if places.site(r, pc).guarded || guarded_by(cx, r, v) => {
                Confidence::Heuristic
            }
            Runs::Forever => Confidence::Proven,
            Runs::Repeats => Confidence::Possible,
            _ => continue,
        };
        seen.push(v);
        let why = if conf == Confidence::Proven {
            "a loop that never ends appends to it"
        } else {
            "this appends to it each time it runs"
        };
        out.push(
            Finding::new(
                "W0607",
                conf,
                r,
                cx.src(r, pc),
                format!(
                    "`{}` only grows: {why}, and nothing removes from it or resets it",
                    cx.var_name(v)
                ),
            )
            .note(format!(
                "an array holds at most {ARRAY_LIMIT} elements (check L4, 2026-12-01); \
                 a long array also makes every condition that reads it costlier"
            ))
            .help("remove elements that are done with, or reset the array when a round ends"),
        );
    }
}
