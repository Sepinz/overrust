//! What simulated games show (W0650-W0654): the program runs in the
//! simulator's scenarios, and its outcome is read for the hazards the
//! static checks can only suspect. Entity counts come from the actions the
//! run recorded, so the interpreter itself does no extra work.
//!
//! A simulated finding happened in a simulated game. The simulator models
//! the Workshop's control flow and values (checked in game), not the
//! game's world: players, events and damage follow the scenario, so a
//! finding depends on the scenario that showed it, which it names.

use super::facts::{self, Var};
use super::{ARRAY_LIMIT, Confidence, Ctx, Finding, TEXT_LIMIT};
use crate::ir::{Src, VarScope};
use crate::sim::debug::{Control, Observer, Paused, observe};
use crate::sim::entities::{Counts, KINDS, Live};
use crate::sim::scenario::Scenario;
use crate::sim::{Outcome, Stop, TICK, Value};
use overrust_catalog::catalog;
use std::collections::HashMap;

/// How long, and in which scenarios, the program runs.
#[derive(Clone, Copy, Debug)]
pub struct Simulate {
    pub ticks: u32,
    pub scenarios: crate::sim::scenario::ScenarioSet,
}

/// Entities of other kinds alive at the end, at least, before W0651 says
/// they keep growing.
const GROWTH_FLOOR: usize = 64;

pub(super) fn check(cx: &Ctx<'_>, s: Simulate, out: &mut Vec<Finding>) {
    let mut found: Vec<Finding> = Vec::new();
    let names = heavy_names();
    for sc in s.scenarios.list() {
        let mut heavy = Heavy::new(&names);
        let (o, _) = observe(cx.p, &sc.config_for_decisions(s.ticks), None, &mut heavy);
        let mut here = Vec::new();
        stops(cx, sc, &o, &mut here);
        // A tick that hit the action limit is W0650's: its count of heavy
        // actions only says how long the loop ran.
        let spun = match o.stop {
            Some(Stop::ActionLimit { tick } | Stop::WorkLimit { tick }) => Some(tick),
            _ => None,
        };
        heavy_ticks(sc, &heavy, spun, &mut here);
        entities(cx, sc, &o, s.ticks, &mut here);
        arrays(cx, sc, &o, s.ticks, &mut here);
        // One finding per code and place (per rule for W0654): the first
        // scenario that shows it.
        for f in here {
            // (`Src` equality ignores the position: compare indices.)
            let same = |g: &Finding| {
                g.code == f.code
                    && g.rule == f.rule
                    && (f.code == "W0654" || g.at.index() == f.at.index())
            };
            if !found.iter().any(same) {
                found.push(f);
            }
        }
    }
    out.extend(found);
}

fn seconds(tick: u32) -> f64 {
    f64::from(tick) * TICK
}

/// The rule an instruction came from: the first whose flattened code has
/// it (inlined code may appear in several; the first is as good a place).
fn rule_of(cx: &Ctx<'_>, at: Src) -> usize {
    let Some(i) = at.index() else { return 0 };
    cx.bodies
        .iter()
        .position(|b| {
            b.as_ref()
                .is_some_and(|b| b.srcs.iter().any(|s| s.index() == Some(i)))
        })
        .unwrap_or(0)
}

fn stops(cx: &Ctx<'_>, sc: &Scenario, o: &Outcome, out: &mut Vec<Finding>) {
    let Some(stop) = o.stop else { return };
    let rule = rule_of(cx, o.stopped_at);
    let f = match stop {
        Stop::ActionLimit { tick } => Finding::new(
            "W0650",
            Confidence::Simulated,
            rule,
            o.stopped_at,
            format!(
                "in a simulated {} game, this ran without waiting until the simulator stopped it at {:.2} s",
                sc.name,
                seconds(tick)
            ),
        )
        .note("the simulator stops a tick after 50000 actions; the game stops the server well before")
        .help("wait inside the loop, or end it sooner"),
        Stop::WorkLimit { tick } => Finding::new(
            "W0650",
            Confidence::Simulated,
            rule,
            o.stopped_at,
            format!(
                "in a simulated {} game, one tick did more work than the simulator's budget at {:.2} s",
                sc.name,
                seconds(tick)
            ),
        )
        .note("the game can close a server whose ticks do too much work; the simulator's budget of 100,000 units (an action 1, a value 0.25) is provisional, not fitted")
        .help("wait inside the loop, or spread the work over ticks"),
        Stop::CallDepth { tick } => Finding::new(
            "W0653",
            Confidence::Simulated,
            rule,
            o.stopped_at,
            format!(
                "in a simulated {} game, subroutine calls nested {} deep here at {:.2} s",
                sc.name,
                crate::sim::MAX_CALL_DEPTH,
                seconds(tick)
            ),
        )
        .note("the game allows at most 1,024 nested calls (patch notes of 2020-02-25; check C6 ran 1,001), fewer than the simulator")
        .help("stop the recursion sooner, or wait before calling again"),
        Stop::ResourceLimit { tick } => Finding::new(
            "W0652",
            Confidence::Simulated,
            rule,
            o.stopped_at,
            format!(
                "in a simulated {} game, the program outgrew the simulator's memory bounds at {:.2} s",
                sc.name,
                seconds(tick)
            ),
        )
        .note("an array passed 65536 elements, or the program acted on the game more than a million times")
        .help("bound what grows: remove elements, or reset the array"),
        // Only an observer halts a run, and the analysis has none.
        Stop::Halted { .. } => return,
    };
    out.push(f);
}

fn entities(cx: &Ctx<'_>, sc: &Scenario, o: &Outcome, ticks: u32, out: &mut Vec<Finding>) {
    let mut live = Live::default();
    let alive = |live: &Live| {
        (0..KINDS.len())
            .map(|k| live.of(k).len())
            .collect::<Vec<_>>()
    };
    let mut over: Option<(u32, Src)> = None;
    let mut half: Option<Vec<usize>> = None;
    for e in &o.effects {
        if half.is_none() && e.tick >= ticks / 2 {
            half = Some(alive(&live));
        }
        let made = live.apply(e.action, &e.args, e.at);
        if over.is_none()
            && made.is_some_and(|k| KINDS[k].counts == Counts::Text)
            && live.count(Counts::Text) > TEXT_LIMIT as usize
        {
            over = Some((e.tick, e.at));
        }
    }
    let half = half.unwrap_or_else(|| alive(&live));
    if let Some((tick, at)) = over {
        out.push(
            Finding::new(
                "W0651",
                Confidence::Simulated,
                rule_of(cx, at),
                at,
                format!(
                    "in a simulated {} game, more than {TEXT_LIMIT} texts existed at once from {:.2} s; this created the one over",
                    sc.name,
                    seconds(tick)
                ),
            )
            .note("the game shows at most 128 HUD and in-world texts at once (check L1, 2026-12-01); new ones do not appear")
            .help("destroy texts that are no longer needed, or show one text to all players"),
        );
    }
    for (k, kind) in KINDS.iter().enumerate() {
        let now = live.of(k).len();
        if kind.counts == Counts::Text && over.is_some() {
            continue;
        }
        if now < GROWTH_FLOOR || now < half[k] * 3 / 2 + 1 {
            continue;
        }
        // The place that made most of the ones still alive (`Src`
        // equality ignores the position: group by index).
        let mut by: HashMap<Option<usize>, (Src, usize)> = HashMap::new();
        for &s in live.of(k).values() {
            by.entry(s.index()).or_insert((s, 0)).1 += 1;
        }
        let Some(&(at, n)) = by
            .values()
            .max_by_key(|(s, n)| (*n, std::cmp::Reverse(s.index())))
        else {
            continue;
        };
        out.push(
            Finding::new(
                "W0651",
                Confidence::Simulated,
                rule_of(cx, at),
                at,
                format!(
                    "in a simulated {} game, {} kept growing: {} at {:.0} s, {now} at {:.0} s ({n} of them made here)",
                    sc.name,
                    plural(kind.what),
                    half[k],
                    seconds(ticks / 2),
                    seconds(ticks)
                ),
            )
            .note("each one costs server work for as long as it exists")
            .help(format!("destroy each {} when it is done with", kind.what)),
        );
    }
}

fn plural(what: &str) -> String {
    format!("{what}s")
}

fn arrays(cx: &Ctx<'_>, sc: &Scenario, o: &Outcome, ticks: u32, out: &mut Vec<Finding>) {
    // The simulator keeps at most ARRAY_LIMIT elements, as the game does
    // (check L4, 2026-12-01), so an array at the limit has been cut.
    let long = |v: &Value| matches!(v, Value::Array(a) if a.len() >= ARRAY_LIMIT as usize);
    let mut report = |var: Var, len: usize, whose: &str| {
        let (rule, at) = writer(cx, var);
        out.push(
            Finding::new(
                "W0652",
                Confidence::Simulated,
                rule,
                at,
                format!(
                    "in a simulated {} game, `{}`{whose} reached {len} elements after {:.0} s",
                    sc.name,
                    cx.var_name(var),
                    seconds(ticks)
                ),
            )
            .note(format!(
                "an array holds at most {ARRAY_LIMIT} elements in the game (check L4); what is added beyond them is lost"
            ))
            .help("remove elements that are done with, or reset the array"),
        );
    };
    let index = |names: &[Option<String>], name: &str| {
        names
            .iter()
            .position(|n| n.as_deref() == Some(name))
            .map(|i| i as u16)
    };
    for (name, v) in &o.globals {
        if let (Value::Array(a), true, Some(i)) = (v, long(v), index(&cx.p.global_names, name)) {
            report((VarScope::Global, i), a.len(), "");
        }
    }
    // Each player variable once: the longest over the players.
    let mut longest: Vec<(u16, usize, usize)> = Vec::new();
    for (p, vars) in o.players.iter().enumerate() {
        for (name, v) in vars {
            if let (Value::Array(a), true, Some(i)) = (v, long(v), index(&cx.p.player_names, name))
            {
                match longest.iter_mut().find(|x| x.0 == i) {
                    Some(x) if x.1 < a.len() => *x = (i, a.len(), p),
                    Some(_) => {}
                    None => longest.push((i, a.len(), p)),
                }
            }
        }
    }
    for (i, len, p) in longest {
        report((VarScope::Player, i), len, &format!(" of player {p}"));
    }
}

/// Where `var` grows: the first `Modify` of it (an append, most likely),
/// else the first action that writes it, else rule 0.
fn writer(cx: &Ctx<'_>, var: Var) -> (usize, Src) {
    let mut first = None;
    for (r, b) in cx.bodies.iter().enumerate() {
        let Some(b) = b else { continue };
        for (pc, ins) in b.ins.iter().enumerate() {
            if let crate::sim::exec::Ins::Act { id, args } = *ins {
                let mut w = Vec::new();
                facts::writes(cx.p, args, &mut w);
                if !w.contains(&var) {
                    continue;
                }
                if id == cx.a.mod_gv || id == cx.a.mod_pv {
                    return (r, b.srcs[pc]);
                }
                first.get_or_insert((r, b.srcs[pc]));
            }
        }
    }
    first.unwrap_or((0, Src::NONE))
}

// ---------------------------------------------------------------- W0654

/// Heavy actions one rule instance may run in one tick before W0654 (the
/// workshop.codes crash guide: "more than about 20 heavy actions in one
/// rule within one tick").
pub(crate) const HEAVY_LIMIT: u32 = 20;

/// The actions W0654 counts as heavy: those that make the server create or
/// remove an entity it keeps and sends to every player (texts, effects,
/// beams, icons, progress bars) and dummy bots, whose creation and removal
/// Dan Reed (Blizzard) calls "very costly". Damage, healing, teleports,
/// statuses and variable writes are not counted: a round reset routinely
/// does dozens of them in one tick without a reported crash, and Dan Reed
/// calls variable writes "relatively inexpensive".
fn heavy_actions() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = KINDS
        .iter()
        .filter(|k| matches!(k.counts, Counts::Text | Counts::Entity))
        .flat_map(|k| k.creates.iter().chain(k.destroys.iter()).copied())
        .collect();
    out.extend([
        "create_dummy_bot",
        "destroy_dummy_bot",
        "destroy_all_dummy_bots",
    ]);
    out
}

/// The Workshop names of [`heavy_actions`] (what the observer sees).
fn heavy_names() -> Vec<&'static str> {
    let c = catalog();
    heavy_actions()
        .iter()
        .filter_map(|a| c.action_by_ident(a))
        .map(|id| c.action(id).wname)
        .collect()
}

/// A thread: (rule, action list it started in, event player).
type ThreadKey = (Option<usize>, usize, Option<u8>);

/// Counts heavy actions per thread and tick; keeps each rule's busiest.
struct Heavy<'n> {
    names: &'n [&'static str],
    /// This tick: heavy actions per thread, and where it passed the limit.
    now: HashMap<ThreadKey, (u32, Src)>,
    /// By rule: (most in one tick, tick, where it passed the limit).
    worst: HashMap<usize, (u32, u32, Src)>,
}

impl<'n> Heavy<'n> {
    fn new(names: &'n [&'static str]) -> Heavy<'n> {
        Heavy {
            names,
            now: HashMap::new(),
            worst: HashMap::new(),
        }
    }
}

impl Observer for Heavy<'_> {
    fn action(&mut self, p: &mut Paused<'_, '_>) -> Control {
        let name = p.action_name();
        if !self.names.contains(&name) {
            return Control::Go;
        }
        let t = p.thread();
        let key = (t.rule, t.root, t.player);
        let rule = p.rule_of(t.root);
        let e = self.now.entry(key).or_insert((0, Src::NONE));
        e.0 += 1;
        if e.0 == HEAVY_LIMIT + 1 {
            e.1 = p.src();
        }
        if e.0 > HEAVY_LIMIT {
            let w = self.worst.entry(rule).or_insert((0, 0, Src::NONE));
            if e.0 > w.0 {
                *w = (e.0, p.tick(), e.1);
            }
        }
        Control::Go
    }

    fn tick(&mut self, _: u32) {
        self.now.clear();
    }
}

fn heavy_ticks(sc: &Scenario, h: &Heavy<'_>, spun: Option<u32>, out: &mut Vec<Finding>) {
    let mut worst: Vec<(&usize, &(u32, u32, Src))> = h.worst.iter().collect();
    worst.sort_by_key(|(r, _)| **r);
    for (&rule, &(n, tick, at)) in worst {
        if spun == Some(tick) {
            continue;
        }
        out.push(
            Finding::new(
                "W0654",
                Confidence::Simulated,
                rule,
                at,
                format!(
                    "in a simulated {} game, one run of this rule did {n} heavy actions in one tick at {:.2} s; this is the {}st",
                    sc.name,
                    seconds(tick),
                    HEAVY_LIMIT + 1
                ),
            )
            .note(format!(
                "creating or destroying texts, effects, icons and dummy bots is heavy; more than about {HEAVY_LIMIT} in one rule in one tick is a reported cause of server crashes (workshop.codes crash guide)"
            ))
            .help(format!(
                "wait a tick (`wait(0.016)`) after every {HEAVY_LIMIT} or so, or create what lasts once at the start and keep it"
            )),
        );
    }
}
