//! Event feedback loops (W0604), waits that drop events (W0611), the
//! `Start Rule` restart crash (W0612), the start-of-game condition
//! burst (W0613) and event values read after a wait (W0610).

use super::flow::Time;
use super::resources::{Places, Runs};
use super::{Confidence, Ctx, Finding};
use crate::graph::Memo;
use crate::ir::{EventHeader, Expr};
use crate::sim::exec::Ins;
use overrust_catalog::{ActionId, catalog};

/// Actions and the player events they fire in the game.
const FIRES: &[(&str, &[&str])] = &[
    ("damage", &["player_took_damage", "player_dealt_damage"]),
    (
        "start_damage_over_time",
        &["player_took_damage", "player_dealt_damage"],
    ),
    (
        "kill",
        &[
            "player_died",
            "player_earned_elimination",
            "player_dealt_final_blow",
        ],
    ),
    ("heal", &["player_received_healing", "player_dealt_healing"]),
    (
        "start_heal_over_time",
        &["player_received_healing", "player_dealt_healing"],
    ),
    (
        "create_dummy_bot",
        &["player_joined_match", "ongoing_each_player"],
    ),
];

/// Events that come many times a second in a fight, where one instance
/// per player means a wait drops the ones arriving meanwhile.
const FREQUENT: &[&str] = &[
    "player_took_damage",
    "player_dealt_damage",
    "player_received_healing",
    "player_dealt_healing",
];

/// Player events and the event value naming the other player in them.
const OTHER_PLAYER: &[(&str, &str)] = &[
    ("player_took_damage", "attacker"),
    ("player_dealt_damage", "victim"),
    ("player_died", "attacker"),
    ("player_earned_elimination", "victim"),
    ("player_dealt_final_blow", "victim"),
    ("player_received_healing", "healer"),
    ("player_dealt_healing", "healee"),
];

/// Rules that evaluate their conditions from the first tick: more than
/// this at once is a community-reported cause of crashes at start.
const START_CONDITIONS: f64 = 400.0;

pub(super) fn check(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let places = cx.places();
    feedback(cx, places, out);
    dropped(cx, out);
    restart_crash(cx, places, out);
    if cx.o.heuristics {
        start_burst(cx, out);
        other_player_after_wait(cx, out);
    }
}

fn event_ident(cx: &Ctx<'_>, r: usize) -> Option<&'static str> {
    match cx.p.rules[r].event {
        EventHeader::Player { event, .. } | EventHeader::Global(event) => {
            Some(catalog().event(event).ident)
        }
        EventHeader::Subroutine(_) => None,
    }
}

/// The firing actions in rule `r` and the subroutines it calls. `seen`
/// marks the rules visited (and `touched` lists them, to clear after).
fn firing(
    cx: &Ctx<'_>,
    table: &[(ActionId, &'static [&'static str])],
    r: usize,
    seen: &mut [bool],
    touched: &mut Vec<usize>,
    out: &mut Vec<(usize, usize, &'static [&'static str])>,
) {
    if seen[r] {
        return;
    }
    seen[r] = true;
    touched.push(r);
    let Some(b) = &cx.bodies[r] else { return };
    for (pc, ins) in b.ins.iter().enumerate() {
        let Ins::Act { id, args } = *ins else {
            continue;
        };
        if let Some(&(_, evs)) = table.iter().find(|(a, _)| *a == id) {
            out.push((r, pc, evs));
        }
        if (id == cx.a.call || id == cx.a.start_rule)
            && let Some(t) = cx.sub_of(args)
        {
            firing(cx, table, t, seen, touched, out);
        }
    }
}

fn feedback(cx: &Ctx<'_>, places: &Places, out: &mut Vec<Finding>) {
    let n = cx.p.rules.len();
    let table: Vec<(ActionId, &'static [&'static str])> = FIRES
        .iter()
        .filter_map(|(a, e)| catalog().action_by_ident(a).map(|id| (id, *e)))
        .collect();
    // fires[r]: (where, events) of what rule r's run fires.
    let mut fires = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    let mut touched = Vec::new();
    for (r, &runs) in places.runs.iter().enumerate() {
        let mut list = Vec::new();
        if runs != Runs::Never && event_ident(cx, r).is_some() {
            firing(cx, &table, r, &mut seen, &mut touched, &mut list);
            for t in touched.drain(..) {
                seen[t] = false;
            }
        }
        fires.push(list);
    }
    if fires.iter().all(Vec::is_empty) {
        return;
    }
    // The enabled rules on each event fired anywhere.
    let mut on: Vec<(&'static str, Vec<usize>)> = Vec::new();
    for &(_, evs) in &table {
        for &ev in evs {
            if !on.iter().any(|(e, _)| *e == ev) {
                let rules = (0..n)
                    .filter(|&t| event_ident(cx, t) == Some(ev) && cx.bodies[t].is_some())
                    .collect();
                on.push((ev, rules));
            }
        }
    }
    let listeners = |ev: &str| -> &[usize] {
        on.iter()
            .find(|(e, _)| *e == ev)
            .map_or(&[], |(_, v)| v.as_slice())
    };
    // Edges r -> t when r fires an event t runs on.
    let edges = |r: usize| -> Vec<(usize, usize, usize, &'static str)> {
        let mut e = Vec::new();
        for &(wr, pc, evs) in &fires[r] {
            for &ev in evs {
                for &t in listeners(ev) {
                    e.push((t, wr, pc, ev));
                }
            }
        }
        e
    };
    let mut reported = vec![false; n];
    for r in 0..n {
        if reported[r] || fires[r].is_empty() || event_ident(cx, r) == Some("ongoing_global") {
            continue;
        }
        // Is r reachable from itself?
        let mut prev: Vec<Option<(usize, usize, usize, &'static str)>> = vec![None; n];
        let mut work = vec![r];
        let mut seen = vec![false; n];
        let mut back = None;
        'search: while let Some(x) = work.pop() {
            for (t, wr, pc, ev) in edges(x) {
                if t == r {
                    back = Some((x, wr, pc, ev));
                    break 'search;
                }
                if !seen[t] {
                    seen[t] = true;
                    prev[t] = Some((x, wr, pc, ev));
                    work.push(t);
                }
            }
        }
        let Some((last, wr, pc, ev)) = back else {
            continue;
        };
        let mut chain = vec![(last, wr, pc, ev)];
        let mut x = last;
        while x != r {
            let Some(p) = prev[x] else { break };
            chain.push(p);
            x = p.0;
        }
        chain.reverse();
        for c in &chain {
            reported[c.0] = true;
        }
        let (_, wr0, pc0, ev0) = chain[0];
        let pretty = |e: &str| {
            catalog()
                .events
                .iter()
                .find(|x| x.ident == e)
                .map_or(e.to_string(), |x| x.wname.to_string())
        };
        let action = match cx.bodies[wr0].as_ref().map(|b| b.ins[pc0]) {
            Some(Ins::Act { id, .. }) => catalog().action(id).wname,
            _ => "this",
        };
        let msg = if chain.len() == 1 {
            format!(
                "`{action}` in a `{}` rule fires the rule's own event again",
                pretty(ev0)
            )
        } else {
            format!(
                "`{action}` fires `{}`, whose rules lead back to this rule's event",
                pretty(ev0)
            )
        };
        let mut f = Finding::new("W0604", Confidence::Possible, r, cx.src(wr0, pc0), msg)
            .note("each firing starts the rules again, so the events can feed each other every tick")
            .help("guard the action with a condition the action itself makes false, or mark the events your own actions cause");
        for &(t, wr, pc, ev) in &chain[1..] {
            f = f.related(
                wr,
                cx.src(wr, pc),
                format!("fires `{}` for rule `{}`", pretty(ev), cx.rule_name(t)),
            );
        }
        out.push(f);
    }
}

fn dropped(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    for (r, b) in cx.bodies.iter().enumerate() {
        let Some(b) = b else { continue };
        let Some(ev) = event_ident(cx, r) else {
            continue;
        };
        if !FREQUENT.contains(&ev) {
            continue;
        }
        let reached = b.g.reach(0, &|_| false);
        let Some(pc) = (0..b.ins.len()).find(|&pc| reached[pc] && b.time[pc] != Time::Plain) else {
            continue;
        };
        out.push(
            Finding::new(
                "W0611",
                Confidence::Possible,
                r,
                cx.src(r, pc),
                "a wait in a damage or healing rule: events for the same player that arrive while it waits are dropped".to_string(),
            )
            .note("each player runs one instance of an event rule at a time (community report)")
            .help("move the waiting part into a subroutine started with `start_rule`, or record the event in a variable for another rule"),
        );
    }
}

/// Restarts after which the server has been reported to crash (OverPy's
/// `w_start_rule_crash`, community report; check pending in game).
const RESTART_CRASH: f64 = 465.0;

/// W0612: `Start Rule(sub, Restart Rule)` on a subroutine that waits.
/// Proven when it runs on every pass of a loop that never ends (it
/// restarts without bound); possible in a loop that may end; heuristic
/// when only the rule's own triggers repeat it, or a condition the loop
/// changes guards it.
fn restart_crash(cx: &Ctx<'_>, places: &Places, out: &mut Vec<Finding>) {
    for (r, b) in cx.bodies.iter().enumerate() {
        let Some(b) = b else { continue };
        let mut loops: Option<Vec<Vec<usize>>> = None;
        for (pc, ins) in b.ins.iter().enumerate() {
            let Ins::Act { id, args } = *ins else {
                continue;
            };
            if id != cx.a.start_rule {
                continue;
            }
            // `Do Nothing` (1) never restarts; a value we cannot read may.
            let behaviour = args.get(1).map(|&e| cx.p.expr(e));
            if matches!(behaviour, Some(Expr::Literal(_, 1))) {
                continue;
            }
            let surely = matches!(behaviour, Some(Expr::Literal(_, 0)) | None);
            let Some(t) = cx.sub_of(args) else { continue };
            if !cx.sums[t].may_wait || places.at(r, pc) < Runs::Repeats {
                continue;
            }
            let site = places.site(r, pc);
            // The loop it is in, and how often that loop restarts it when
            // its waits are known.
            let cyc = if site.in_loop {
                let ls = loops.get_or_insert_with(|| super::stability::loops_of(cx, r, b));
                ls.iter().find(|c| c.binary_search(&pc).is_ok())
            } else {
                None
            };
            let period = cyc.and_then(|c| super::stability::least_time(cx, b, c, pc, pc));
            // A retry (`Loop If Condition Is True`) whose own pass changes
            // what decides whether it goes round again usually ends soon.
            let retry = cyc.is_some_and(|c| super::stability::self_ending(cx, r, b, c));
            let conf = if !site.in_loop || site.guarded || (!site.forever && retry) {
                Confidence::Heuristic
            } else if site.forever && surely {
                Confidence::Proven
            } else {
                Confidence::Possible
            };
            if conf == Confidence::Heuristic && !cx.o.heuristics {
                continue;
            }
            let (msg, why) = match conf {
                Confidence::Proven => (
                    "on every pass of a loop that never ends",
                    "it restarts it without end".to_string(),
                ),
                Confidence::Possible => (
                    "inside a loop",
                    "it restarts it on each pass while the loop runs".to_string(),
                ),
                _ => (
                    "from a place that runs repeatedly",
                    "each run of the rule restarts it".to_string(),
                ),
            };
            let mut f = Finding::new(
                "W0612",
                conf,
                r,
                cx.src(r, pc),
                format!(
                    "`Start Rule` restarts `{}`, which waits, {msg}",
                    sub_name(cx, t)
                ),
            )
            .note(format!(
                "{why}; the server has been reported to crash after about {RESTART_CRASH:.0} restarts of a subroutine that waits (community report)"
            ));
            if let Some(p) = period.filter(|p| *p > 0.0) {
                f = f.note(format!(
                    "the loop can restart it every {p:.2} s: {RESTART_CRASH:.0} restarts in {:.0} s",
                    p * RESTART_CRASH
                ));
            }
            out.push(f.help(
                "start it with `Do Nothing` (`StartRuleBehavior::DoNothing`) so a running instance is left alone, \
                 or keep it running and signal it through a variable",
            ));
        }
    }
}

/// A subroutine's name: its rule's, or (Workshop text, whose subroutine
/// rules are often unnamed) the name the subroutine is declared with.
fn sub_name<'a>(cx: &'a Ctx<'_>, r: usize) -> &'a str {
    let name = cx.rule_name(r);
    if !name.is_empty() {
        return name;
    }
    match cx.p.rules[r].event {
        EventHeader::Subroutine(s) => {
            cx.p.subroutine_names
                .get(usize::from(s.0))
                .and_then(|n| n.as_deref())
                .unwrap_or(name)
        }
        _ => name,
    }
}

fn start_burst(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let mut n = 0.0;
    let mut first = None;
    for (r, rule) in cx.p.rules.iter().enumerate() {
        if cx.bodies[r].is_none() || rule.conditions.is_empty() {
            continue;
        }
        let k = match event_ident(cx, r) {
            Some("ongoing_global") => 1.0,
            Some("ongoing_each_player") => f64::from(cx.o.players),
            _ => continue,
        };
        n += k * rule.conditions.len() as f64;
        first.get_or_insert(r);
    }
    if n > START_CONDITIONS
        && let Some(r) = first
    {
        out.push(
            Finding::new(
                "W0613",
                Confidence::Heuristic,
                r,
                crate::ir::Src::NONE,
                format!(
                    "{n:.0} rule conditions are checked from the first tick (with {} players)",
                    cx.o.players
                ),
            )
            .note("community reports put the risk of a crash at the start above 400 to 500")
            .help(
                "gate groups of rules behind one cheap condition that turns true after the start",
            ),
        );
    }
}

/// W0610: the rule's own actions read the other player of its event (the
/// attacker of a damage rule, say) after a wait. The event player's rule
/// ends when they leave (check L5); the other player's does not, so that
/// player may be gone by then.
fn other_player_after_wait(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let c = catalog();
    for (r, b) in cx.bodies.iter().enumerate() {
        let Some(b) = b else { continue };
        let Some(ev) = event_ident(cx, r) else {
            continue;
        };
        let Some(&(_, other)) = OTHER_PLAYER.iter().find(|(e, _)| *e == ev) else {
            continue;
        };
        let value = c.must_value(other);
        // The nodes a run reaches after a wait (or a call that may wait).
        let n = b.ins.len();
        let mut after = vec![false; n + 1];
        let mut stack: Vec<usize> = (0..n)
            .filter(|&pc| b.time[pc] != Time::Plain)
            .flat_map(|pc| b.g.succ[pc].iter().map(|&s| s as usize))
            .collect();
        while let Some(pc) = stack.pop() {
            if pc >= after.len() || after[pc] {
                continue;
            }
            after[pc] = true;
            stack.extend(b.g.succ.get(pc).into_iter().flatten().map(|&s| s as usize));
        }
        let Some(pc) = (0..n).find(|&pc| after[pc] && reads_value(cx, &b.ins[pc], value)) else {
            continue;
        };
        let name = c.value(value).wname;
        out.push(
            Finding::new(
                "W0610",
                Confidence::Heuristic,
                r,
                cx.src(r, pc),
                format!("`{name}` is read after a wait: that player may have left the match meanwhile"),
            )
            .note("the event player's rule stops when they leave; the other player of the event can leave while it waits")
            .help(format!("keep what the rule needs of `{name}` in a variable before the wait, or check that the player still exists after it")),
        );
    }
}

/// Whether instruction `ins` evaluates value `v` (its own arguments only).
fn reads_value(cx: &Ctx<'_>, ins: &Ins<'_>, v: overrust_catalog::ValueId) -> bool {
    let roots: Vec<crate::ir::ExprId> = match *ins {
        Ins::Act { args, .. } => args.to_vec(),
        Ins::If { cond, .. } | Ins::ElseIf { cond, .. } | Ins::While { cond, .. } => vec![cond],
        Ins::For {
            player,
            start,
            stop,
            step,
            ..
        } => [Some(start), Some(stop), Some(step), player]
            .into_iter()
            .flatten()
            .collect(),
        _ => Vec::new(),
    };
    let mut stack = roots;
    let mut been = Memo::default();
    while let Some(e) = stack.pop() {
        if !been.enter(e) {
            continue;
        }
        match cx.p.expr(e) {
            Expr::Value(id, args) => {
                if *id == v {
                    return true;
                }
                stack.extend(args.iter().copied());
            }
            Expr::Player(pl, _) => stack.push(*pl),
            _ => {}
        }
    }
    false
}
