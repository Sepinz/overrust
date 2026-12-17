//! `overrust cost`: a profiler for Workshop programs.
//!
//! It keeps the three measures apart: elements (counted statically),
//! simulated work (per second, in each scenario, by class: see
//! `sim/work.rs`) and server load (estimated only from prices measured in
//! game, `--prices`). Rule conditions are counted under two models: every
//! tick, as the simulator runs them, and on change (`--conditions` picks
//! the one the rankings use). Then it ranks what costs the most (rules,
//! rule conditions, actions) and suggests changes, each with the saving
//! the simulator predicts.
//!
//! Every figure comes from simulated scenarios, not a real game: per rule
//! and per condition the report shows the heaviest scenario, so that a
//! cost which only shows up in a full lobby is not hidden by a quiet one.

use crate::cost_load::{self, check_share, of_rule, rule_conditions};
use overrust_catalog::catalog;
use overrust_compiler::condorder;
use overrust_compiler::srcmap::{LineIndex, SourceLines};
use overrust_syntax::Diagnostics;
use overrust_workshop::EmitOptions;
use overrust_workshop::emit::emit_expr;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Src, Stmt};
use overrust_workshop::sim::fidelity::Reliance;
use overrust_workshop::sim::prices::Prices;
use overrust_workshop::sim::prices::table::Table;
use overrust_workshop::sim::scenario::{Scenario, ScenarioSet};
use overrust_workshop::sim::{ConditionModel, Outcome, Profile, TICK, profile_on_change};
use std::fmt::Write;

/// Weight of a value against an action when ranking (the goals' first
/// estimate, pending the runtime calibration).
const VALUE_WEIGHT: f64 = 0.25;

/// Rows of each ranking.
const TOP: usize = 10;

/// Where each rule came from in the source (`file:line`), by rule index;
/// empty when unknown.
/// Where rules and actions of the report came from in the source.
struct Places<'a> {
    /// Each rule's `file:line`, by index.
    rules: Vec<String>,
    /// The source of each line of the compiled text, when it is the text
    /// these rules were read from.
    lines: Option<&'a SourceLines>,
    index: LineIndex,
}

impl Places<'_> {
    fn of(&self, i: usize) -> &str {
        self.rules.get(i).map_or("", String::as_str)
    }

    /// An entry's own source (`main.ovr:4 via main.ovr:13`), or its rule's.
    fn entry(&self, p: &Program, i: usize, src: Src) -> String {
        let line = p.origin_of(src).map(|o| self.index.line(o.span.lo));
        match line.and_then(|l| self.lines.map(|ls| ls.describe(l))) {
            Some(d) if !d.is_empty() => format!(", {d}"),
            _ => self.note(i),
        }
    }

    /// The place as a suffix for a bracketed note: `, file:line`.
    fn note(&self, i: usize) -> String {
        match self.of(i) {
            "" => String::new(),
            p => format!(", {p}"),
        }
    }
}

pub(crate) struct Run {
    pub(crate) scenario: &'static Scenario,
    pub(crate) outcome: Outcome,
    pub(crate) profile: Profile,
    pub(crate) seconds: f64,
    /// Ticks the run was asked for (a clipped run covers fewer).
    pub(crate) requested: u32,
}

impl Run {
    /// The seconds the figures are rates over; `None` for a clipped run,
    /// which has no rate: its ticks are the cap's, not the program's.
    pub(crate) fn rate_seconds(&self) -> Option<f64> {
        self.outcome.clip.is_none().then_some(self.seconds)
    }
}

/// How to run and show the report.
#[derive(Clone, Copy)]
pub struct Settings<'a> {
    /// Simulated seconds per scenario.
    pub seconds: f64,
    pub goal: &'a str,
    pub set: ScenarioSet,
    /// The condition model the rankings and suggestions use.
    pub conditions: ConditionModel,
    pub prices: Option<&'a Prices>,
    /// `--prices fitted-2026-12-13`: that fitted table's load estimate too.
    pub fitted: Option<Table>,
    /// The report as JSON.
    pub json: bool,
    /// What the figures measure: Workshop text `as written` or `after
    /// optimisation`, or source as `compiled` (see `written.rs`).
    pub mode: &'a str,
}

/// What the rankings need from the settings.
struct Ctx<'a> {
    model: ConditionModel,
    prices: Option<&'a Prices>,
    fitted: Option<Table>,
    /// Entity kinds the text uses that `fitted-2026-12` never measured.
    kinds: String,
    /// Rules the refit is known to charge too little for.
    distances: usize,
}

/// Profiles Workshop text in each scenario and renders the report.
///
/// `sources` names, for each rule of the text in order, the rule and where
/// it is in the source (as the compiler reports them); rules are matched by
/// name, so a list that does not fit the text is ignored.
pub fn report(
    text: &str,
    sources: &[(String, String)],
    lines: &SourceLines,
    settings: &Settings,
) -> Result<String, String> {
    let Settings {
        seconds,
        goal,
        set,
        conditions: model,
        prices,
        fitted,
        json,
        mode,
    } = *settings;
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return Err(crate::unreadable(&d));
    }
    let fits = sources.len() == p.rules.len()
        && sources.iter().zip(&p.rules).all(|((n, _), r)| *n == r.name);
    let places = Places {
        rules: if fits {
            sources.iter().map(|(_, at)| at.clone()).collect()
        } else {
            Vec::new()
        },
        lines: fits.then_some(lines),
        index: LineIndex::new(text),
    };
    let ticks = (seconds / TICK).round().clamp(1.0, 1e7) as u32;
    let runs: Vec<Run> = set
        .list()
        .into_iter()
        .map(|scenario| {
            let mut cfg = scenario.config_for_decisions(ticks);
            if fitted.is_some() {
                // Per-tick records carry the counts of the work the fitted
                // table leaves unpriced; they change no count of work.
                cfg.series = Some(Vec::new());
            }
            let (outcome, profile) = profile_on_change(&p, &cfg);
            let seconds = profile.seconds;
            Run {
                scenario,
                outcome,
                profile,
                seconds,
                requested: ticks,
            }
        })
        .collect();
    if json {
        let elements = elements(&p);
        let place = |i: usize| places.of(i).to_string();
        let j = cost_load::Json {
            mode,
            goal,
            elements,
            conditions: model,
            prices,
            fitted,
            places: &place,
        };
        return Ok(cost_load::json(&p, &runs, &j));
    }
    let cx = Ctx {
        model,
        prices,
        fitted,
        kinds: if fitted == Some(Table::Dec2026) {
            unmeasured_entities(text)
        } else {
            String::new()
        },
        distances: overrust_workshop::sim::unchanged_distances(&p),
    };
    let mut s = String::new();
    summary(&mut s, &p, &runs, (goal, mode), &cx);
    let all = Reliance::merge(runs.iter().map(|r| &r.outcome.reliance));
    // A clipped scenario has no rate, so it is out of the rankings.
    let (clipped, runs): (Vec<Run>, Vec<Run>) =
        runs.into_iter().partition(|r| r.outcome.clip.is_some());
    if runs.is_empty() {
        let _ = writeln!(
            s,
            "\nno rankings or suggestions: every scenario was clipped, so none has a rate"
        );
    } else if !clipped.is_empty() {
        let _ = writeln!(
            s,
            "\n(the rankings and suggestions leave out the clipped scenarios: they have no rate)"
        );
    }
    if runs.is_empty() {
        return Ok(finish(s, &all));
    }
    rules(&mut s, &p, &runs, &places, &cx);
    conditions(&mut s, &p, &runs, &places, &cx);
    actions(&mut s, &p, &runs, &places);
    advice(&mut s, &p, &runs, &cx);
    Ok(finish(s, &all))
}

/// The entity kinds in Workshop text that `fitted-2026-12` never measured
/// (it has one row: HUD text), by their action names.
fn unmeasured_entities(text: &str) -> String {
    let kinds: Vec<&str> = [
        ("Create Effect", "effects"),
        ("Create Beam Effect", "beams"),
        ("Create Icon", "icons"),
        ("Create In-World Text", "in-world texts"),
        ("Create Progress Bar", "progress bars"),
    ]
    .into_iter()
    .filter(|(a, _)| text.contains(a))
    .map(|(_, k)| k)
    .collect();
    kinds.join(", ")
}

/// The report's closing note on what its figures rest on.
fn finish(mut s: String, all: &Reliance) -> String {
    if let Some(line) = all.line(4) {
        let _ = writeln!(
            s,
            "\nsimulated figures: {line}\n(not measured in game: `overrust simulate` lists where; see docs/fidelity.md)"
        );
    }
    s
}

/// The elements of Workshop text as written: what the game's editor counts
/// (every `End` the text has, disabled conditions included).
fn elements(p: &Program) -> u32 {
    overrust_workshop::written::analyse(p).counts.elements
}

fn summary(s: &mut String, p: &Program, runs: &[Run], (goal, mode): (&str, &str), cx: &Ctx) {
    let elements = elements(p);
    let _ = writeln!(s, "goal: {goal}");
    let _ = writeln!(s, "mode: {mode}");
    let _ = writeln!(
        s,
        "conditions: {} (the model the rankings use; * below)",
        cx.model.name()
    );
    let _ = writeln!(s, "elements {elements}   as the game's editor counts them");
    cost_load::clip_warnings(s, runs);
    waiting_note(s, p, runs);
    let _ = writeln!(s);
    let _ = write!(s, "simulated work per second  ");
    for r in runs {
        let _ = write!(s, "{:>12}", r.scenario.name);
    }
    let _ = writeln!(s);
    let row = |s: &mut String, label: &str, f: &dyn Fn(&Run) -> f64| {
        let _ = write!(s, "  {label:<25}");
        for r in runs {
            let _ = write!(s, "{:>12.1}", f(r));
        }
        let _ = writeln!(s);
    };
    let ps = |r: &Run, n: u64| n as f64 / r.seconds;
    row(s, "actions", &|r| ps(r, r.outcome.cost.actions));
    row(s, "values in actions", &|r| {
        let c = &r.outcome.cost;
        ps(r, c.values - c.condition_values)
    });
    cost_load::condition_rows(s, runs, cx.model);
    row(s, "busiest tick (actions)", &|r| {
        r.outcome.cost.peak_actions as f64
    });
    cost_load::clip_row(s, runs);
    let _ = writeln!(s, "  ({})", cost_load::MODELS_NOTE);
    cost_load::class_table(s, runs);
    cost_load::load_lines(s, runs, cx.prices);
    if let Some(t) = cx.fitted {
        crate::cost_fitted::lines(s, t, runs, cx.model, &cx.kinds, cx.distances);
    }
    for r in runs {
        let _ = writeln!(
            s,
            "  {}: {} players, {}",
            r.scenario.name,
            r.scenario.config(1).players.len(),
            r.scenario.about
        );
    }
}

/// The note that a run ended inside a long `Wait`: the latest one of any
/// scenario, which a warmup the run is shorter than would be. Nothing when
/// no run did.
fn waiting_note(s: &mut String, p: &Program, runs: &[Run]) {
    let Some((r, rule, until)) = runs
        .iter()
        .filter_map(|r| r.outcome.waiting.first().map(|&(i, t)| (r, i, t)))
        .max_by(|a, b| a.2.total_cmp(&b.2))
    else {
        return;
    };
    let name = p.rules.get(rule).map_or("?", |x| x.name.as_str());
    let _ = writeln!(
        s,
        "note: the run ended at {:.1} s with rule \"{name}\" in a wait begun at the start that \
         ends at {until:.1} s; if that is a warmup or setup, these figures are only its: \
         `--seconds {}` runs past it",
        r.seconds,
        (until / 10.0).ceil() * 10.0 + 30.0
    );
}

/// Work units: actions plus values at the goals' weight.
fn units(actions: f64, values: f64) -> f64 {
    actions + VALUE_WEIGHT * values
}

/// The heaviest scenario's figure for each item: `f` gives per-second
/// figures and a sort key.
fn heaviest<T: Copy>(
    runs: &[Run],
    f: impl Fn(&Run) -> Option<(f64, T)>,
) -> Option<(f64, T, usize)> {
    runs.iter()
        .enumerate()
        .filter_map(|(k, r)| f(r).map(|(w, t)| (w, t, k)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

fn rules(s: &mut String, p: &Program, runs: &[Run], places: &Places, cx: &Ctx) {
    let counter = overrust_workshop::count::Counter::new(p);
    let mut rows = Vec::new();
    for (i, r) in p.rules.iter().enumerate() {
        let best = heaviest(runs, |run| {
            let w = run.outcome.rules.get(i)?;
            let sec = run.seconds;
            let cond = rule_conditions(w, cx.model);
            let a = w.actions as f64 / sec;
            let v = (w.values + cond.values) as f64 / sec;
            let c = cond.checks as f64 / sec;
            let load = cx
                .prices
                .map(|pr| pr.estimate(&of_rule(w, cx.model), sec).load);
            Some((
                load.unwrap_or_else(|| units(a, v)),
                (
                    units(a, v),
                    a,
                    w.values as f64 / sec,
                    c,
                    cond.values as f64 / sec,
                    load,
                ),
            ))
        });
        if let Some((u, t, k)) = best.filter(|b| b.0 != 0.0) {
            rows.push((u, t, k, i, counter.rule(r).elements));
        }
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    if rows.is_empty() {
        return;
    }
    let by = if cx.prices.is_some() {
        "by estimated load"
    } else {
        "by work"
    };
    let _ = writeln!(
        s,
        "\nbusiest rules {by}, per second in their heaviest scenario (conditions {})\n  {:<28} {:>9} {:>9} {:>9} {:>9} {:>11} {:>11} {:>8}  {:<9} source",
        cx.model.name(),
        "rule",
        "load",
        "work",
        "actions",
        "values",
        "cond checks",
        "cond values",
        "elements",
        "scenario"
    );
    for (_, (u, a, v, c, cv, load), k, i, el) in rows.into_iter().take(TOP) {
        let load = load.map_or("-".to_string(), |l| format!("{l:.2}"));
        let _ = writeln!(
            s,
            "  {:<28} {load:>9} {u:>9.1} {a:>9.1} {v:>9.1} {c:>11.1} {cv:>11.1} {el:>8}  {:<9} {}",
            short(&p.rules[i].name, 28),
            runs[k].scenario.name,
            places.of(i)
        );
    }
    let _ = writeln!(
        s,
        "  (work = actions + {VALUE_WEIGHT} x values; the weight is an estimate until server load is measured in game; load needs `--prices`)"
    );
}

fn conditions(s: &mut String, p: &Program, runs: &[Run], places: &Places, cx: &Ctx) {
    let mut rows = Vec::new();
    for (i, r) in p.rules.iter().enumerate() {
        for (j, &c) in r.conditions.iter().enumerate() {
            let best = heaviest(runs, |run| {
                let st = run.profile.conditions.get(i)?.get(j)?;
                let share = run
                    .outcome
                    .rules
                    .get(i)
                    .map_or(1.0, |w| check_share(w, cx.model));
                (st.checks > 0).then(|| {
                    let per_check = st.values as f64 / st.checks as f64;
                    let false_share = st.falses as f64 / st.checks as f64;
                    let checks = st.checks as f64 * share / run.seconds;
                    (checks * per_check, (checks, per_check, false_share))
                })
            });
            if let Some((v, t, k)) = best.filter(|b| b.0 > 0.0) {
                rows.push((v, t, k, i, c));
            }
        }
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(
        s,
        "\ncostliest rule conditions, evaluated at every check (values per second if never skipped; checks {})\n  {:<22} {:>9} {:>8} {:>9} {:>6}  condition",
        cx.model.name(),
        "rule",
        "values/s",
        "checks/s",
        "per check",
        "false"
    );
    for (v, (checks, per, f), k, i, c) in rows.into_iter().take(TOP) {
        let _ = writeln!(
            s,
            "  {:<22} {v:>9.1} {checks:>8.1} {per:>9.1} {:>5.0}%  {}   [{}{}]",
            short(&p.rules[i].name, 22),
            f * 100.0,
            short(&text(p, c), 60),
            runs[k].scenario.name,
            places.note(i)
        );
    }
}

fn actions(s: &mut String, p: &Program, runs: &[Run], places: &Places) {
    let mut rows = Vec::new();
    for (i, r) in p.rules.iter().enumerate() {
        if r.disabled {
            continue;
        }
        let labels = entry_labels(p, &r.actions);
        for (j, (label, src)) in labels.iter().enumerate() {
            let best = heaviest(runs, |run| {
                let n = *run.profile.counts.get(i)?.get(j)? as f64 / run.seconds;
                let v = *run.profile.values.get(i)?.get(j)? as f64 / run.seconds;
                (n > 0.0).then_some((units(n, v), (n, v)))
            });
            if let Some((u, t, k)) = best {
                rows.push((u, t, k, i, j, label.clone(), *src));
            }
        }
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(
        s,
        "\ncostliest actions, per second in their heaviest scenario\n  {:<22} {:>4} {:>9} {:>9} {:>9}  action",
        "rule", "#", "work", "runs", "values"
    );
    for (u, (n, v), k, i, j, label, src) in rows.into_iter().take(TOP) {
        let _ = writeln!(
            s,
            "  {:<22} {:>4} {u:>9.1} {n:>9.1} {v:>9.1}  {}   [{}{}]",
            short(&p.rules[i].name, 22),
            j + 1,
            short(&label, 60),
            runs[k].scenario.name,
            places.entry(p, i, src)
        );
    }
}

/// Changes the profile suggests, each with its predicted saving.
fn advice(s: &mut String, p: &Program, runs: &[Run], cx: &Ctx) {
    let mut out: Vec<(f64, String)> = Vec::new();
    let profiles: Vec<Profile> = runs.iter().map(|r| r.profile.clone()).collect();
    let secs = runs.iter().map(|r| r.seconds).sum::<f64>().max(1e-9);
    for sug in condorder::suggestions(p, &profiles) {
        let r = &p.rules[sug.rule];
        let first = text(p, r.conditions[sug.order[0]]);
        // Under the on-change model, only the checks it makes are saved.
        let (made, all) = runs.iter().fold((0, 0), |(m, a), run| {
            run.outcome.rules.get(sug.rule).map_or((m, a), |w| {
                (
                    m + rule_conditions(w, cx.model).checks,
                    a + w.condition_checks,
                )
            })
        });
        let share = if all == 0 {
            1.0
        } else {
            made as f64 / all as f64
        };
        let saved = (sug.before - sug.after) * share / secs;
        if saved <= 0.0 {
            continue;
        }
        out.push((
            saved * VALUE_WEIGHT,
            format!(
                "rule \"{}\": check `{}` first. Saves about {saved:.0} condition values/s on average over the scenarios, and costs none in any of them, if the game stops at the first false condition (runtime check S12). `--experimental condition-order` does this.",
                r.name,
                short(&first, 50)
            ),
        ));
    }
    for (i, r) in p.rules.iter().enumerate() {
        if let Some(a) = per_player_conditions(p, i, r, runs, cx.model) {
            out.push(a);
        }
        if let Some(a) = every_tick_loop(p, i, r, runs, cx.model) {
            out.push(a);
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    let _ = writeln!(s, "\nsuggestions");
    if out.is_empty() {
        let _ = writeln!(s, "  none: nothing stands out in these scenarios.");
    }
    for (k, (_, a)) in out.iter().take(TOP).enumerate() {
        let _ = writeln!(s, "  {}. {a}", k + 1);
    }
}

/// An each-player rule whose conditions do not read the event player: the
/// same conditions are evaluated once per player.
fn per_player_conditions(
    p: &Program,
    i: usize,
    r: &overrust_workshop::ir::Rule,
    runs: &[Run],
    model: ConditionModel,
) -> Option<(f64, String)> {
    let each = catalog().event_by_ident("ongoing_each_player");
    let EventHeader::Player { event, .. } = &r.event else {
        return None;
    };
    if Some(*event) != each || r.conditions.is_empty() {
        return None;
    }
    if r.conditions.iter().any(|&c| reads_event(p, c)) {
        return None;
    }
    let (values, _, k) = heaviest(runs, |run| {
        let w = run.outcome.rules.get(i)?;
        Some((rule_conditions(w, model).values as f64 / run.seconds, ()))
    })?;
    let players = runs[k].scenario.config(1).players.len().max(1) as f64;
    let saved = values * (1.0 - 1.0 / players);
    (saved >= 10.0).then(|| {
        (
            saved * VALUE_WEIGHT,
            format!(
                "rule \"{}\": its conditions do not depend on the event player but are checked for each of the {players} players ({values:.0} values/s in {}). Checking them once, in a global rule that sets a flag the player rule tests, would save up to {saved:.0} values/s.",
                r.name, runs[k].scenario.name
            ),
        )
    })
}

/// A rule whose loop runs every tick.
fn every_tick_loop(
    p: &Program,
    i: usize,
    r: &overrust_workshop::ir::Rule,
    runs: &[Run],
    model: ConditionModel,
) -> Option<(f64, String)> {
    let w = catalog().action_by_ident("wait")?;
    let labels = entry_positions(&r.actions, w);
    let (per_s, _, k) = heaviest(runs, |run| {
        let counts = run.profile.counts.get(i)?;
        let most = labels
            .iter()
            .filter_map(|&j| counts.get(j))
            .max()
            .copied()?;
        Some((most as f64 / run.seconds, ()))
    })?;
    let instances = match r.event {
        EventHeader::Global(_) | EventHeader::Subroutine(_) => 1.0,
        EventHeader::Player { .. } => runs[k].scenario.config(1).players.len().max(1) as f64,
    };
    let rule_work = runs[k].outcome.rules.get(i)?;
    let work = units(
        rule_work.actions as f64,
        (rule_work.values + rule_conditions(rule_work, model).values) as f64,
    ) / runs[k].seconds;
    (per_s / instances >= 0.9 / TICK && work >= 50.0).then(|| {
        (
            work * 0.5,
            format!(
                "rule \"{}\": waits every tick ({per_s:.0} waits/s in {}, {work:.0} work/s). If it polls for a change, a rule condition or a longer wait would run it less often.",
                p.rules[i].name, runs[k].scenario.name
            ),
        )
    })
}

/// Entries of an action list that are a given action.
fn entry_positions(stmts: &[Stmt], id: overrust_catalog::ActionId) -> Vec<usize> {
    fn go(stmts: &[Stmt], id: overrust_catalog::ActionId, at: &mut usize, out: &mut Vec<usize>) {
        for s in stmts {
            match s {
                // A disabled action has its place in the profile.
                Stmt::Action { disabled: true, .. } => *at += 1,
                Stmt::Action { id: a, .. } => {
                    if *a == id {
                        out.push(*at);
                    }
                    *at += 1;
                }
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    *at += 1;
                    go(then, id, at, out);
                    for (_, b) in elifs {
                        *at += 1;
                        go(b, id, at, out);
                    }
                    if let Some(b) = els {
                        *at += 1;
                        go(b, id, at, out);
                    }
                    *at += 1;
                }
                Stmt::While { body, .. } | Stmt::For { body, .. } => {
                    *at += 1;
                    go(body, id, at, out);
                    *at += 1;
                }
            }
        }
    }
    let mut out = Vec::new();
    go(stmts, id, &mut 0, &mut out);
    out
}

/// Whether an expression reads the event's values (event player,
/// attacker, ...).
fn reads_event(p: &Program, e: ExprId) -> bool {
    match p.expr(e) {
        Expr::Value(v, args) => {
            let ident = catalog().value(*v).ident;
            ident.starts_with("event_")
                || matches!(ident, "attacker" | "victim" | "healer" | "healee")
                || args.iter().any(|&a| reads_event(p, a))
        }
        Expr::Player(pl, _) => reads_event(p, *pl),
        _ => false,
    }
}

/// Workshop text of an expression.
fn text(p: &Program, e: ExprId) -> String {
    emit_expr(p, e, EmitOptions::default())
}

/// A label for each entry of an action list, in profile order.
fn entry_labels(p: &Program, stmts: &[Stmt]) -> Vec<(String, Src)> {
    fn go(p: &Program, stmts: &[Stmt], out: &mut Vec<(String, Src)>) {
        let c = catalog();
        for s in stmts {
            match s {
                Stmt::Action {
                    disabled: true,
                    id,
                    src,
                    ..
                } => out.push((format!("disabled {}", c.action(*id).wname), *src)),
                Stmt::Action { id, args, src, .. } => {
                    let a: Vec<String> = args.iter().map(|&x| text(p, x)).collect();
                    out.push((format!("{}({})", c.action(*id).wname, a.join(", ")), *src));
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    src,
                } => {
                    out.push((format!("If({})", text(p, *cond)), *src));
                    go(p, then, out);
                    for (e, b) in elifs {
                        out.push((format!("Else If({})", text(p, *e)), *src));
                        go(p, b, out);
                    }
                    if let Some(b) = els {
                        out.push(("Else".into(), *src));
                        go(p, b, out);
                    }
                    out.push(("End".into(), *src));
                }
                Stmt::While { cond, body, src } => {
                    out.push((format!("While({})", text(p, *cond)), *src));
                    go(p, body, out);
                    out.push(("End (While)".into(), *src));
                }
                Stmt::For {
                    start,
                    stop,
                    step,
                    body,
                    src,
                    ..
                } => {
                    out.push((
                        format!(
                            "For({}, {}, {})",
                            text(p, *start),
                            text(p, *stop),
                            text(p, *step)
                        ),
                        *src,
                    ));
                    go(p, body, out);
                    out.push(("End (For)".into(), *src));
                }
            }
        }
    }
    let mut out = Vec::new();
    go(p, stmts, &mut out);
    out
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut t: String = s.chars().take(n.saturating_sub(3)).collect();
    t.push_str("...");
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = r#"variables { global: 0: gate }
rule("Every player")
{
	event { Ongoing - Each Player; All; All; }
	conditions
	{
		Count Of(Filtered Array(All Players(All Teams), Is Alive(Current Array Element))) > 100;
		Global.gate == 1;
	}
	actions { Small Message(All Players(All Teams), Custom String("x")); }
}
rule("Poll")
{
	event { Ongoing - Global; }
	actions
	{
		Global.gate = Count Of(Filtered Array(All Players(All Teams), Is Alive(Current Array Element))) > 99;
		Wait(0.016, Ignore Condition);
		Loop;
	}
}
"#;

    #[test]
    fn the_report_ranks_costs_and_suggests_changes() {
        let sources = [
            ("Every player".to_string(), "poll.ovr:1".to_string()),
            ("Poll".to_string(), "poll.ovr:3".to_string()),
        ];
        let none = SourceLines::default();
        let r = report(SRC, &sources, &none, &settings()).expect("report");
        assert!(r.contains("poll.ovr:3"), "{r}");
        // A list that does not match the rules is ignored.
        let wrong = [("Other".to_string(), "x.ovr:1".to_string())];
        let r2 = report(SRC, &wrong, &none, &settings()).expect("report");
        assert!(!r2.contains("x.ovr:1"));
        for want in [
            "skirmish",
            "brawl",
            "busiest rules",
            "costliest rule conditions",
            "costliest actions",
            "check `Global.gate == 1` first",
            "do not depend on the event player",
            "waits every tick",
            "on change, strict",
            "unverified until checks A18-A20",
            "custom_string",
            "server load                not estimated",
        ] {
            assert!(r.contains(want), "missing `{want}` in\n{r}");
        }
    }

    fn settings() -> Settings<'static> {
        Settings {
            seconds: 5.0,
            goal: "balanced",
            set: ScenarioSet::default(),
            conditions: ConditionModel::EveryTick,
            prices: None,
            fitted: None,
            json: false,
            mode: "compiled",
        }
    }

    /// Invented numbers: a test fixture, not a measurement.
    const SYNTHETIC_PRICES: &str = "version = 1\nmeasured = \"2000-01-01\"\nsource = \"synthetic test fixture\"\nnoise = 1\n[prices]\naction = { price = 1, low = 0.5, high = 2 }\nvalue = { price = 0.1, low = 0, high = 0.2 }\n";

    #[test]
    fn prices_give_a_load_with_its_interval_and_its_gaps() {
        let prices = Prices::parse(SYNTHETIC_PRICES).unwrap();
        let none = SourceLines::default();
        let r = report(
            SRC,
            &[],
            &none,
            &Settings {
                prices: Some(&prices),
                ..settings()
            },
        )
        .unwrap();
        for want in [
            "estimated Server Load added",
            "synthetic test fixture",
            "left out, no price: condition_check, condition_value",
            "busiest rules by estimated load",
        ] {
            assert!(r.contains(want), "missing `{want}` in\n{r}");
        }
        assert!(!r.contains("not estimated"), "{r}");
    }

    const SPIN: &str = "variables { global: 0: n }
rule(\"spin\") { event { Ongoing - Global; } actions { While(True); Global.n += 1; End; } }
";

    #[test]
    fn a_clipped_run_is_warned_of_in_the_text_and_counted_in_the_json() {
        let none = SourceLines::default();
        let text = report(SPIN, &[], &none, &settings()).unwrap();
        for want in [
            "WARNING: clipped in the skirmish scenario",
            "by sched.action-cap (50000 actions in a tick)",
            "must not be compared with another build's",
            "clipped at tick",
        ] {
            assert!(
                text.contains(want),
                "missing `{want}` in
{text}"
            );
        }
        assert!(!text.contains("clipping: none"), "{text}");
        // No rate for a clipped scenario, and nothing to rank.
        assert!(
            text.contains("every scenario was clipped, so none has a rate"),
            "{text}"
        );
        assert!(!text.contains("busiest rules"), "{text}");
        let out = report(
            SPIN,
            &[],
            &none,
            &Settings {
                json: true,
                ..settings()
            },
        )
        .unwrap();
        let j = overrust_json::parse(&out).expect("valid JSON");
        assert_eq!(j.get("clipped").as_bool(), Some(true));
        let overrust_json::Json::Arr(scenarios) = j.get("scenarios") else {
            panic!("{out}")
        };
        for sc in scenarios {
            let k = sc.get("clipped");
            assert_eq!(k.get("clipped").as_bool(), Some(true));
            assert_eq!(k.get("ticks").as_u32(), Some(1));
            assert_eq!(k.get("cap").as_str(), Some("sched.action-cap"));
            assert_eq!(k.get("first_tick").as_u32(), Some(0));
            assert_eq!(k.at(&["by_cap", "sched.action-cap"]).as_u32(), Some(1));
            assert_eq!(k.at(&["by_cap", "sched.tick-budget"]).as_u32(), Some(0));
            assert_eq!(k.get("ticks_run").as_u32(), Some(1));
            assert_eq!(k.get("ticks_requested").as_u32(), Some(313));
            assert!(sc.get("per_second").is_null() && sc.get("load").is_null());
            assert!(
                sc.get("rate_unavailable")
                    .as_str()
                    .unwrap()
                    .contains("sched.action-cap")
            );
            assert!(sc.at(&["peak", "action"]).as_f64().is_some());
        }
    }

    #[test]
    fn a_run_no_cap_cut_reports_no_clipping() {
        let none = SourceLines::default();
        let text = report(SRC, &[], &none, &settings()).unwrap();
        assert!(
            text.contains(
                "
clipping: none
"
            ),
            "{text}"
        );
        assert!(!text.contains("WARNING"), "{text}");
        assert!(!text.contains("clipped at tick"), "{text}");
        let out = report(
            SRC,
            &[],
            &none,
            &Settings {
                json: true,
                ..settings()
            },
        )
        .unwrap();
        let j = overrust_json::parse(&out).expect("valid JSON");
        assert_eq!(j.get("clipped").as_bool(), Some(false));
        let overrust_json::Json::Arr(scenarios) = j.get("scenarios") else {
            panic!("{out}")
        };
        for sc in scenarios {
            let k = sc.get("clipped");
            assert_eq!(k.get("clipped").as_bool(), Some(false));
            assert_eq!(k.get("ticks").as_u32(), Some(0));
            assert!(k.get("cap").is_null() && k.get("first_tick").is_null());
            assert_eq!(k.get("ticks_run"), k.get("ticks_requested"));
            assert!(sc.get("rate_unavailable").is_null());
            assert!(
                sc.at(&["per_second", "every-tick", "action"])
                    .as_f64()
                    .is_some()
            );
        }
    }

    #[test]
    fn the_condition_model_drives_the_rankings() {
        let none = SourceLines::default();
        let r = report(
            SRC,
            &[],
            &none,
            &Settings {
                conditions: ConditionModel::OnChangeStrict,
                ..settings()
            },
        )
        .unwrap();
        assert!(r.contains("conditions: on-change-strict"), "{r}");
        assert!(r.contains("(conditions on-change-strict)"), "{r}");
    }

    #[test]
    fn json_reports_every_class_per_scenario_and_rule() {
        let prices = Prices::parse(SYNTHETIC_PRICES).unwrap();
        let none = SourceLines::default();
        let out = report(
            SRC,
            &[],
            &none,
            &Settings {
                json: true,
                prices: Some(&prices),
                ..settings()
            },
        )
        .unwrap();
        let j = overrust_json::parse(&out).expect("valid JSON");
        assert_eq!(j.get("conditions").as_str(), Some("every-tick"));
        let overrust_json::Json::Arr(scenarios) = j.get("scenarios") else {
            panic!("{out}")
        };
        assert!(!scenarios.is_empty());
        let sc = &scenarios[0];
        for m in ["every-tick", "on-change", "on-change-strict"] {
            for c in overrust_workshop::sim::work::CLASSES {
                assert!(
                    sc.at(&["per_second", m, c.name()]).as_f64().is_some(),
                    "{m} {}",
                    c.name()
                );
            }
            assert!(sc.at(&["load", m, "load"]).as_f64().is_some());
        }
        let overrust_json::Json::Arr(rules) = j.get("rules") else {
            panic!("{out}")
        };
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[1].get("name").as_str(), Some("Poll"));
    }
}
