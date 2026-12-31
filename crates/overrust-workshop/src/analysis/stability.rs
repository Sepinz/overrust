//! Server-stability lints (v0.9): ray casts in conditions the game keeps
//! re-evaluating (W0615), and texts or effects destroyed and created again
//! every few ticks (W0616). The `Start Rule` restart crash is W0612
//! (`events.rs`); heavy ticks seen in simulated games are W0654
//! (`simulated.rs`). This module also measures time around a loop, which
//! W0612 uses for the restart rate.

use super::facts::{Var, WORLD};
use super::flow::Time;
use super::loops::{bounded_fors, decisions, region};
use super::resources::{Places, Runs};
use super::{Body, Confidence, Ctx, Finding};
use crate::graph::Memo;
use crate::ir::{EventHeader, Expr, ExprId, Src};
use crate::sim::TICK;
use crate::sim::entities::{Counts, KINDS};
use crate::sim::exec::Ins;
use overrust_catalog::{ActionId, ValueId, catalog};

/// The values that cast a ray or search the navigation mesh: Dan Reed
/// (Blizzard) calls ray casts "very expensive"; the v0.9 plan adds
/// `Nearest Walkable Position`.
const COSTLY_IN_CONDITIONS: &[&str] = &[
    "ray_cast_hit_position",
    "ray_cast_hit_normal",
    "ray_cast_hit_player",
    "nearest_walkable_position",
];

/// "A few ticks": an entity created again at most this long after it was
/// destroyed is remade, not replaced after a pause (6 ticks).
pub(crate) const CHURN_GAP: f64 = 0.1;

/// A remake at least this often (once a second) is reported as a fact;
/// a slower one only as a heuristic.
pub(crate) const CHURN_PERIOD: f64 = 1.0;

pub(super) fn check(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    costly_conditions(cx, out);
    churn(cx, cx.places(), out);
}

// ---------------------------------------------------------------- W0615

fn costly_conditions(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let c = catalog();
    let costly: Vec<ValueId> = COSTLY_IN_CONDITIONS
        .iter()
        .filter_map(|v| c.value_by_ident(v))
        .collect();
    for (r, rule) in cx.p.rules.iter().enumerate() {
        if cx.bodies[r].is_none() || rule.conditions.is_empty() {
            continue;
        }
        // Only ongoing rules have their conditions re-checked as the game
        // runs; an event rule checks them when its event comes.
        let (per_player, event) = match rule.event {
            EventHeader::Global(e) | EventHeader::Player { event: e, .. } => {
                match c.event(e).ident {
                    "ongoing_global" => (false, c.event(e).wname),
                    "ongoing_each_player" => (true, c.event(e).wname),
                    _ => continue,
                }
            }
            EventHeader::Subroutine(_) => continue,
        };
        let Some((i, (v, moving))) = rule
            .conditions
            .iter()
            .enumerate()
            .find_map(|(i, &e)| find_value(cx, e, &costly).map(|f| (i, f)))
        else {
            continue;
        };
        let conf = if moving {
            Confidence::Possible
        } else {
            Confidence::Heuristic
        };
        if conf == Confidence::Heuristic && !cx.o.heuristics {
            continue;
        }
        let name = c.value(v).wname;
        let why = if moving {
            "whenever the positions it reads change, every few ticks while players move"
        } else {
            "whenever the variables it reads change"
        };
        // Conditions have no place of their own: the rule's (OverRust
        // source), else its first action, just below them (Workshop text).
        let first = (0..cx.bodies[r].as_ref().map_or(0, |b| b.ins.len()))
            .map(|pc| cx.src(r, pc))
            .find(|s| !s.is_none());
        let at = match (rule.origin, first) {
            (None, Some(s)) => s,
            _ => Src::NONE,
        };
        let mut f = Finding::new(
            "W0615",
            conf,
            r,
            at,
            format!("`{name}` in a condition of an `{event}` rule: the game evaluates it again {why}"),
        )
        .note("ray casts are among the most expensive values (Dan Reed, Blizzard); in a condition the game decides how often they run");
        if !at.is_none() {
            f = f.note(format!(
                "in the conditions of rule `{}`, above this action",
                rule.name
            ));
        }
        if per_player {
            let all = matches!(&rule.event, EventHeader::Player { team, player, .. }
                if &**team == "All" && &**player == "All");
            f = f.note(if all {
                format!(
                    "the rule runs for each player: up to {} at a time",
                    cx.o.players
                )
            } else {
                "the rule runs for each player it matches".to_string()
            });
        }
        if i > 0 {
            f = f.note(
                "an earlier condition may keep it from being evaluated, if the game stops at the first false condition (not verified in game, check S12)",
            );
        }
        out.push(f.help(
            "test it in the rule's actions, in a loop that waits 0.1 to 0.25 s, \
             or put a cheap condition that is usually false before it",
        ));
    }
}

/// The first of `ids` in expression `e`, and whether its arguments read
/// something that moves (positions, facing, the world).
fn find_value(cx: &Ctx<'_>, e: ExprId, ids: &[ValueId]) -> Option<(ValueId, bool)> {
    let mut stack = vec![e];
    let mut been = Memo::default();
    while let Some(e) = stack.pop() {
        if !been.enter(e) {
            continue;
        }
        match cx.p.expr(e) {
            Expr::Value(id, args) => {
                if ids.contains(id) {
                    let moving = args.iter().any(|&a| cx.f.flags(a) & WORLD != 0);
                    return Some((*id, moving));
                }
                stack.extend(args.iter().copied());
            }
            Expr::Player(pl, _) => stack.push(*pl),
            _ => {}
        }
    }
    None
}

fn contains_value(cx: &Ctx<'_>, e: ExprId, ids: &[ValueId]) -> bool {
    find_value(cx, e, ids).is_some()
}

// ---------------------------------------------------------------- loops and time

/// The loops of rule `r` (bounded `For` loops end, so their back edges do
/// not count), each a sorted list of nodes.
pub(super) fn loops_of(cx: &Ctx<'_>, r: usize, b: &Body<'_>) -> Vec<Vec<usize>> {
    let bounded = bounded_fors(cx, r, b);
    let keep = |v: usize, w: usize| !bounded.iter().any(|&(e, h)| e == v && w == h + 1);
    b.g.cycles(&keep)
}

/// Whether loop `cyc` of rule `r` can end, and what decides that it does
/// reads a variable the loop itself writes: a retry such as `x = 1;
/// Loop If Condition Is True` with `x == 0` among the rule's conditions,
/// which goes round until its own work makes it stop.
pub(super) fn self_ending(cx: &Ctx<'_>, r: usize, b: &Body<'_>, cyc: &[usize]) -> bool {
    let inside = |x: usize| cyc.binary_search(&x).is_ok();
    let bounded = bounded_fors(cx, r, b);
    let mut decided = Vec::new();
    for &x in cyc {
        if b.g.succ[x].iter().any(|&y| !inside(y as usize)) {
            decisions(cx, r, b, &bounded, x, &mut decided);
        }
    }
    if decided.is_empty() {
        return false;
    }
    let reg = region(cx, r, cyc.iter().copied());
    let mut rd = Vec::new();
    for &e in &decided {
        super::facts::reads(cx.p, e, &mut rd);
    }
    rd.iter().any(|v| reg.writes.binary_search(v).is_ok())
}

/// How long node `pc` waits when it runs: `None` when that is not a known
/// constant (a wait on a value, `Wait Until`, a call that waits).
fn waits(cx: &Ctx<'_>, b: &Body<'_>, pc: usize) -> Option<f64> {
    match b.ins.get(pc) {
        Some(Ins::Act { id, args }) if *id == cx.a.wait => {
            // The game waits at least a tick.
            args.first()
                .and_then(|&e| super::facts::number(cx.p, e))
                .map(|t| t.max(TICK))
        }
        _ if b.time.get(pc) == Some(&Time::Plain) => Some(0.0),
        _ => None,
    }
}

/// The least time a run takes from node `from` to node `to` (back to
/// `from` itself when they are equal) inside the sorted node set `inside`,
/// counting only waits of known length: a path through an unknown wait is
/// not taken, so the result is the shortest path known to be that short.
pub(super) fn least_time(
    cx: &Ctx<'_>,
    b: &Body<'_>,
    inside: &[usize],
    from: usize,
    to: usize,
) -> Option<f64> {
    let j = inside.binary_search(&to).ok()?;
    let d = times_from(cx, b, inside, from)[j];
    d.is_finite().then_some(d)
}

/// The least time from `from` to each node of `inside` (by its index
/// there), going through `inside` only; infinite where it cannot be
/// reached or a wait of unknown length is in the way. `from` itself is
/// reached only by going round. Dijkstra with a heap: O(E log V).
pub(super) fn times_from(cx: &Ctx<'_>, b: &Body<'_>, inside: &[usize], from: usize) -> Vec<f64> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    /// A finite, non-negative time, ordered as its bits are.
    #[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
    struct T(u64);
    let idx = |x: usize| inside.binary_search(&x).ok();
    let n = inside.len();
    let mut dist = vec![f64::INFINITY; n];
    let mut done = vec![false; n];
    let mut heap = BinaryHeap::new();
    let relax =
        |u: usize, du: f64, dist: &mut Vec<f64>, heap: &mut BinaryHeap<Reverse<(T, usize)>>| {
            let Some(w) = waits(cx, b, u) else { return };
            for &s in &b.g.succ[u] {
                if let Some(j) = idx(s as usize)
                    && du + w < dist[j]
                {
                    dist[j] = du + w;
                    heap.push(Reverse((T(dist[j].to_bits()), j)));
                }
            }
        };
    relax(from, 0.0, &mut dist, &mut heap);
    while let Some(Reverse((_, next))) = heap.pop() {
        if done[next] {
            continue;
        }
        done[next] = true;
        relax(inside[next], dist[next], &mut dist, &mut heap);
    }
    dist
}

// ---------------------------------------------------------------- W0616

/// How a destroy is tied to the entity a create makes.
enum Link {
    /// `Destroy All ...`: every one of the kind.
    All,
    /// The destroy names `Last Text ID` or `Last Created Entity` itself.
    Last,
    /// The destroy reads these variables; a create's id kept in one of them
    /// in the same loop ties them.
    Vars(Vec<Var>),
}

struct Churnable {
    what: &'static str,
    creates: Vec<ActionId>,
    one: Option<ActionId>,
    all: Option<ActionId>,
}

fn churnable() -> Vec<Churnable> {
    let c = catalog();
    KINDS
        .iter()
        .filter(|k| matches!(k.counts, Counts::Text | Counts::Entity))
        .map(|k| Churnable {
            what: k.what,
            creates: k
                .creates
                .iter()
                .filter_map(|a| c.action_by_ident(a))
                .collect(),
            one: k.destroys.first().and_then(|a| c.action_by_ident(a)),
            all: k.destroys.get(1).and_then(|a| c.action_by_ident(a)),
        })
        .collect()
}

fn churn(cx: &Ctx<'_>, places: &Places, out: &mut Vec<Finding>) {
    let kinds = churnable();
    let c = catalog();
    let last: Vec<ValueId> = ["last_text_id", "last_created_entity"]
        .iter()
        .filter_map(|v| c.value_by_ident(v))
        .collect();
    let kind_of = |id: ActionId| -> Option<(usize, bool)> {
        kinds.iter().enumerate().find_map(|(k, x)| {
            if x.creates.contains(&id) {
                Some((k, true))
            } else if x.one == Some(id) || x.all == Some(id) {
                Some((k, false))
            } else {
                None
            }
        })
    };
    for (r, b) in cx.bodies.iter().enumerate() {
        let Some(b) = b else { continue };
        if places.runs[r] == Runs::Never {
            continue;
        }
        // Cheap test first: a create and a destroy of one kind.
        let mut made = vec![(false, false); kinds.len()];
        for ins in &b.ins {
            if let Ins::Act { id, .. } = *ins
                && let Some((k, create)) = kind_of(id)
            {
                if create {
                    made[k].0 = true;
                } else {
                    made[k].1 = true;
                }
            }
        }
        if !made.iter().any(|&(c, d)| c && d) {
            continue;
        }
        let mut reported = vec![false; kinds.len()];
        for cyc in loops_of(cx, r, b) {
            let mut creates = Vec::new();
            let mut destroys = Vec::new();
            for &pc in &cyc {
                let Ins::Act { id, args } = b.ins[pc] else {
                    continue;
                };
                match kind_of(id) {
                    Some((k, true)) => creates.push((k, pc)),
                    Some((k, false)) => {
                        let link = if kinds[k].all == Some(id) {
                            Link::All
                        } else if args.first().is_some_and(|&e| contains_value(cx, e, &last)) {
                            Link::Last
                        } else {
                            let mut v = Vec::new();
                            if let Some(&e) = args.first() {
                                super::facts::reads(cx.p, e, &mut v);
                            }
                            Link::Vars(v)
                        };
                        destroys.push((k, pc, link));
                    }
                    None => {}
                }
            }
            for (k, dpc, link) in &destroys {
                let (k, dpc) = (*k, *dpc);
                if reported[k]
                    || !creates.iter().any(|c| c.0 == k)
                    || !tied(cx, b, &cyc, link, &last)
                {
                    continue;
                }
                // Once per destroy, not once per create: a loop of N
                // destroys and N creates stays O(N² log N) at worst, not
                // O(N³).
                let times = times_from(cx, b, &cyc, dpc);
                for &(ck, cpc) in &creates {
                    if ck != k {
                        continue;
                    }
                    let Ok(j) = cyc.binary_search(&cpc) else {
                        continue;
                    };
                    let gap = times[j];
                    if !gap.is_finite() || gap > CHURN_GAP + 1e-9 {
                        continue;
                    }
                    let back = least_time(cx, b, &cyc, cpc, dpc);
                    let period = back.map(|t| t + gap);
                    let (ds, cs) = (places.site(r, dpc), places.site(r, cpc));
                    let fast = period.is_some_and(|p| p <= CHURN_PERIOD + 1e-9);
                    // A loop that can end is most often a retry (`Loop If
                    // Condition Is True`) that goes round once or twice.
                    let endless = ds.forever || cs.forever || endless(b, &cyc);
                    let conf = if !fast || !endless || ds.guarded || cs.guarded {
                        Confidence::Heuristic
                    } else if ds.forever && cs.forever {
                        Confidence::Proven
                    } else {
                        Confidence::Possible
                    };
                    if conf == Confidence::Heuristic && !cx.o.heuristics {
                        continue;
                    }
                    reported[k] = true;
                    out.push(churn_finding(
                        cx,
                        r,
                        (dpc, cpc),
                        &kinds[k],
                        conf,
                        gap,
                        period,
                    ));
                    break;
                }
            }
        }
    }
}

/// Whether loop `cyc` has no way out.
fn endless(b: &Body<'_>, cyc: &[usize]) -> bool {
    !cyc.iter().any(|&x| {
        b.g.succ[x]
            .iter()
            .any(|&y| cyc.binary_search(&(y as usize)).is_err())
    })
}

/// Whether a destroy with `link` removes what a create in loop `cyc`
/// made: by name (`All`, `Last`), or through a variable the loop sets
/// from `Last Text ID` or `Last Created Entity`.
fn tied(cx: &Ctx<'_>, b: &Body<'_>, cyc: &[usize], link: &Link, last: &[ValueId]) -> bool {
    let vars = match link {
        Link::All | Link::Last => return true,
        Link::Vars(v) if v.is_empty() => return false,
        Link::Vars(v) => v,
    };
    cyc.iter().any(|&pc| {
        let Ins::Act { args, .. } = b.ins[pc] else {
            return false;
        };
        let mut w = Vec::new();
        super::facts::writes(cx.p, args, &mut w);
        w.iter().any(|x| vars.contains(x)) && args.iter().any(|&e| contains_value(cx, e, last))
    })
}

fn churn_finding(
    cx: &Ctx<'_>,
    r: usize,
    (dpc, cpc): (usize, usize),
    k: &Churnable,
    conf: Confidence,
    gap: f64,
    period: Option<f64>,
) -> Finding {
    let after = if gap < TICK {
        "in the same tick".to_string()
    } else {
        format!("{gap:.2} s later")
    };
    let every = match period {
        Some(p) => format!("every {p:.2} s"),
        None => "each time the loop goes round".to_string(),
    };
    let what = k.what;
    Finding::new(
        "W0616",
        conf,
        r,
        cx.src(r, cpc),
        format!("this creates again the {what} destroyed {after}: the loop remakes it {every}"),
    )
    .related(r, cx.src(r, dpc), format!("the {what} is destroyed here"))
    .note(format!(
        "each new {what} is sent to every player's game and costs server work; remaking it is how texts and effects flicker"
    ))
    .help(format!(
        "create the {what} once, with reevaluation of what changes (`Visible To and String`, `Position and Radius`, ...), and destroy it when it is no longer needed"
    ))
}
