//! Things the game has a limited number of: entities never destroyed
//! (W0605), more texts than the game shows at once (W0606), arrays that
//! only grow (W0607).

use super::facts::{self, Var};
use super::loops::bounded_fors;
use super::{ARRAY_LIMIT, Confidence, Ctx, Finding, TEXT_LIMIT};
use crate::ir::{EventHeader, Expr, ExprId};
use crate::sim::exec::Ins;
use overrust_catalog::{ActionId, catalog};

/// How often a rule (or a statement) runs.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Runs {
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
pub(super) struct Site {
    pub in_loop: bool,
    pub forever: bool,
    /// The product of the trip counts of the bounded `For` loops around
    /// it; `None` if one is not a constant.
    pub mult: Option<f64>,
}

pub(super) struct Places {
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
            let mut s = vec![
                Site {
                    in_loop: false,
                    forever: false,
                    mult: Some(1.0),
                };
                b.ins.len() + 1
            ];
            for c in b.g.cycles(&keep) {
                let inside = |x: usize| c.binary_search(&x).is_ok();
                let exits = c
                    .iter()
                    .any(|&x| b.g.succ[x].iter().any(|&y| !inside(y as usize)));
                for &x in &c {
                    s[x].in_loop = true;
                    s[x].forever |= !exits;
                }
            }
            for &(end, h) in &bounded {
                let n = match b.ins[h] {
                    Ins::For {
                        start, stop, step, ..
                    } => const_trips(cx, start, stop, step),
                    _ => None,
                };
                for site in &mut s[h + 1..end] {
                    site.mult = match (site.mult, n) {
                        (Some(m), Some(k)) => Some(m * k),
                        _ => None,
                    };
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
        for _ in 0..n.min(256) {
            let mut changed = false;
            for r in 0..n {
                let Some(b) = &cx.bodies[r] else { continue };
                if runs[r] == Runs::Never {
                    continue;
                }
                for (pc, ins) in b.ins.iter().enumerate() {
                    let Ins::Act { id, args } = *ins else {
                        continue;
                    };
                    if id != cx.a.call && id != cx.a.start_rule {
                        continue;
                    }
                    let Some(t) = cx.sub_of(args) else { continue };
                    let here = site_runs(runs[r], sites[r][pc]);
                    if here > runs[t] {
                        runs[t] = here;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        Places { runs, sites }
    }

    pub fn at(&self, r: usize, pc: usize) -> Runs {
        site_runs(self.runs[r], self.sites[r][pc])
    }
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
    let (a, b, s) = (num(start)?, num(stop)?, num(step)?);
    Some(if s > 0.0 {
        ((b - a) / s).ceil().max(0.0)
    } else if s < 0.0 {
        ((a - b) / -s).ceil().max(0.0)
    } else {
        0.0
    })
}

/// A kind of entity: what creates it and what removes it.
struct Kind {
    what: &'static str,
    creates: &'static [&'static str],
    destroys: &'static [&'static str],
    /// The game's limit, when known to OverRust.
    limit: Option<u32>,
    /// The parameter holding a duration after which it ends by itself.
    duration: Option<usize>,
}

const KINDS: &[Kind] = &[
    Kind {
        what: "HUD text",
        creates: &["create_hud_text"],
        destroys: &["destroy_hud_text", "destroy_all_hud_text"],
        limit: Some(TEXT_LIMIT),
        duration: None,
    },
    Kind {
        what: "in-world text",
        creates: &["create_in_world_text"],
        destroys: &["destroy_in_world_text", "destroy_all_in_world_text"],
        limit: Some(TEXT_LIMIT),
        duration: None,
    },
    Kind {
        what: "progress bar HUD text",
        creates: &["create_progress_bar_hud_text"],
        destroys: &[
            "destroy_progress_bar_hud_text",
            "destroy_all_progress_bar_hud_text",
        ],
        limit: Some(TEXT_LIMIT),
        duration: None,
    },
    Kind {
        what: "progress bar in-world text",
        creates: &["create_progress_bar_in_world_text"],
        destroys: &[
            "destroy_progress_bar_in_world_text",
            "destroy_all_progress_bar_in_world_text",
        ],
        limit: Some(TEXT_LIMIT),
        duration: None,
    },
    Kind {
        what: "effect",
        creates: &["create_effect", "create_beam_effect"],
        destroys: &["destroy_effect", "destroy_all_effects"],
        limit: None,
        duration: None,
    },
    Kind {
        what: "icon",
        creates: &["create_icon"],
        destroys: &["destroy_icon", "destroy_all_icons"],
        limit: None,
        duration: None,
    },
    Kind {
        what: "damage modification",
        creates: &["start_damage_modification"],
        destroys: &["stop_damage_modification", "stop_all_damage_modifications"],
        limit: None,
        duration: None,
    },
    Kind {
        what: "healing modification",
        creates: &["start_healing_modification"],
        destroys: &[
            "stop_healing_modification",
            "stop_all_healing_modifications",
        ],
        limit: None,
        duration: None,
    },
    Kind {
        what: "damage over time",
        creates: &["start_damage_over_time"],
        destroys: &["stop_damage_over_time", "stop_all_damage_over_time"],
        limit: None,
        duration: Some(2),
    },
    Kind {
        what: "heal over time",
        creates: &["start_heal_over_time"],
        destroys: &["stop_heal_over_time", "stop_all_heal_over_time"],
        limit: None,
        duration: Some(2),
    },
    Kind {
        what: "health pool",
        creates: &["add_health_pool_to_player"],
        destroys: &[
            "remove_health_pool_from_player",
            "remove_all_health_pools_from_player",
        ],
        limit: None,
        duration: None,
    },
    Kind {
        what: "assist",
        creates: &["start_assist"],
        destroys: &["stop_assist", "stop_all_assists"],
        limit: None,
        duration: None,
    },
];

fn ids(list: &[&str]) -> Vec<ActionId> {
    list.iter()
        .filter_map(|a| catalog().action_by_ident(a))
        .collect()
}

/// Durations up to this end by themselves; the game's own "forever" is
/// 9999 by convention.
const SELF_ENDING: f64 = 9000.0;

pub(super) fn check(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let places = Places::new(cx);
    entities(cx, &places, out);
    texts_at_start(cx, &places, out);
    arrays(cx, &places, out);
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
        let mut done: Vec<usize> = Vec::new();
        for (r, pc, id, args) in actions(cx) {
            if !creates.contains(&id) || done.contains(&r) {
                continue;
            }
            if let Some(d) = k.duration
                && matches!(args.get(d).map(|&e| cx.p.expr(e)), Some(Expr::Num(t)) if *t < SELF_ENDING)
            {
                continue;
            }
            let runs = places.at(r, pc);
            let conf = match runs {
                Runs::Forever => Confidence::Proven,
                Runs::Repeats => Confidence::Possible,
                _ => continue,
            };
            done.push(r);
            let why = if runs == Runs::Forever {
                "it runs in a loop that never ends"
            } else if places.sites[r][pc].in_loop {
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
                    "this creates a {} each time it runs, and nothing in the program removes one",
                    k.what
                ),
            )
            .note(format!("{why}, so they pile up"));
            f = match k.limit {
                Some(l) => f.note(format!(
                    "the game shows at most {l} HUD and in-world texts at once (community figure, check L1); \
                     after that, new ones do not appear"
                )),
                None => f.note("the game's limit on these is not known; each one also costs server work"),
            };
            out.push(f.help(format!(
                "keep the id this creates and remove the {} when it is no longer needed, or create it once",
                k.what
            )));
        }
    }
}

/// Whether every path through rule `r` reaches node `pc`.
pub(super) fn certain(cx: &Ctx<'_>, r: usize, pc: usize) -> bool {
    let Some(b) = &cx.bodies[r] else { return false };
    !b.g.reach(0, &|x| x == pc)[b.g.end()]
}

fn texts_at_start(cx: &Ctx<'_>, places: &Places, out: &mut Vec<Finding>) {
    let creates: Vec<ActionId> = KINDS
        .iter()
        .filter(|k| k.limit == Some(TEXT_LIMIT))
        .flat_map(|k| ids(k.creates))
        .collect();
    let (mut sure, mut once, mut each) = (0.0, 0.0, 0.0);
    let mut heaviest: Option<(f64, usize, usize)> = None;
    for (r, pc, id, _) in actions(cx) {
        if !creates.contains(&id) {
            continue;
        }
        let s = places.sites[r][pc];
        let (Some(m), false) = (s.mult, s.in_loop) else {
            continue;
        };
        match places.runs[r] {
            Runs::Once => {
                once += m;
                if certain(cx, r, pc) {
                    sure += m;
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
    let conf = if sure > limit {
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
    .note("HUD and in-world texts share the limit (community figure, check L1)");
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
                matches!(cx.p.expr(a[0]), Expr::Global(_) | Expr::Player(..)) && rd.contains(&v)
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
    let mut seen: Vec<Var> = Vec::new();
    for (v, r, pc) in appends {
        if shrunk.contains(&v) || seen.contains(&v) {
            continue;
        }
        let conf = match places.at(r, pc) {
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
                "an array holds at most {ARRAY_LIMIT} elements (community figure, check L4); \
                 a long array also makes every condition that reads it costlier"
            ))
            .help("remove elements that are done with, or reset the array when a round ends"),
        );
    }
}
