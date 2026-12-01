//! `overrust cost`: a profiler for Workshop programs.
//!
//! It keeps the three measures apart: elements (counted statically),
//! simulated work (actions and values per second, in each scenario) and
//! server load (not estimated until the runtime calibration has run). Then
//! it ranks what costs the most (rules, rule conditions, actions) and
//! suggests changes, each with the saving the simulator predicts.
//!
//! Every figure comes from simulated scenarios, not a real game: per rule
//! and per condition the report shows the heaviest scenario, so that a
//! cost which only shows up in a full lobby is not hidden by a quiet one.

use overrust_catalog::catalog;
use overrust_compiler::condorder;
use overrust_compiler::srcmap::{LineIndex, SourceLines};
use overrust_syntax::Diagnostics;
use overrust_workshop::EmitOptions;
use overrust_workshop::emit::emit_expr;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Src, Stmt};
use overrust_workshop::sim::scenario::{Scenario, ScenarioSet};
use overrust_workshop::sim::{Outcome, Profile, TICK, profile};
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

struct Run {
    scenario: &'static Scenario,
    outcome: Outcome,
    profile: Profile,
    seconds: f64,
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
    seconds: f64,
    goal: &str,
    set: ScenarioSet,
) -> Result<String, String> {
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
            let (outcome, profile) = profile(&p, &scenario.config(ticks));
            let seconds = profile.seconds;
            Run {
                scenario,
                outcome,
                profile,
                seconds,
            }
        })
        .collect();
    let mut s = String::new();
    summary(&mut s, &p, &runs, goal);
    rules(&mut s, &p, &runs, &places);
    conditions(&mut s, &p, &runs, &places);
    actions(&mut s, &p, &runs, &places);
    advice(&mut s, &p, &runs);
    Ok(s)
}

fn summary(s: &mut String, p: &Program, runs: &[Run], goal: &str) {
    let elements = overrust_workshop::count::count(p).elements;
    let _ = writeln!(s, "goal: {goal}");
    let _ = writeln!(
        s,
        "elements {elements}   as the game's editor counts them\n"
    );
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
    row(s, "rule condition checks", &|r| {
        ps(r, r.outcome.cost.condition_checks)
    });
    row(s, "values in conditions", &|r| {
        ps(r, r.outcome.cost.condition_values)
    });
    row(s, "busiest tick (actions)", &|r| {
        r.outcome.cost.peak_actions as f64
    });
    let _ = writeln!(
        s,
        "server load                not estimated yet: the game's Server Load is still to be measured (verify/runtime/)"
    );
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

fn rules(s: &mut String, p: &Program, runs: &[Run], places: &Places) {
    let counter = overrust_workshop::count::Counter::new(p);
    let mut rows = Vec::new();
    for (i, r) in p.rules.iter().enumerate() {
        let best = heaviest(runs, |run| {
            let w = run.outcome.rules.get(i)?;
            let sec = run.seconds;
            let a = w.actions as f64 / sec;
            let v = (w.values + w.condition_values) as f64 / sec;
            let c = w.condition_checks as f64 / sec;
            Some((
                units(a, v),
                (a, w.values as f64 / sec, c, w.condition_values as f64 / sec),
            ))
        });
        if let Some((u, t, k)) = best.filter(|b| b.0 > 0.0) {
            rows.push((u, t, k, i, counter.rule(r).elements));
        }
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(
        s,
        "\nbusiest rules, per second in their heaviest scenario\n  {:<28} {:>9} {:>9} {:>9} {:>11} {:>11} {:>8}  {:<9} source",
        "rule", "work", "actions", "values", "cond checks", "cond values", "elements", "scenario"
    );
    for (u, (a, v, c, cv), k, i, el) in rows.into_iter().take(TOP) {
        let _ = writeln!(
            s,
            "  {:<28} {u:>9.1} {a:>9.1} {v:>9.1} {c:>11.1} {cv:>11.1} {el:>8}  {:<9} {}",
            short(&p.rules[i].name, 28),
            runs[k].scenario.name,
            places.of(i)
        );
    }
    let _ = writeln!(
        s,
        "  (work = actions + {VALUE_WEIGHT} x values; the weight is an estimate until server load is measured in game)"
    );
}

fn conditions(s: &mut String, p: &Program, runs: &[Run], places: &Places) {
    let mut rows = Vec::new();
    for (i, r) in p.rules.iter().enumerate() {
        for (j, &c) in r.conditions.iter().enumerate() {
            let best = heaviest(runs, |run| {
                let st = run.profile.conditions.get(i)?.get(j)?;
                (st.checks > 0).then(|| {
                    let per_check = st.values as f64 / st.checks as f64;
                    let false_share = st.falses as f64 / st.checks as f64;
                    let checks = st.checks as f64 / run.seconds;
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
        "\ncostliest rule conditions, evaluated at every check (values per second if never skipped)\n  {:<22} {:>9} {:>8} {:>9} {:>6}  condition",
        "rule", "values/s", "checks/s", "per check", "false"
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
fn advice(s: &mut String, p: &Program, runs: &[Run]) {
    let mut out: Vec<(f64, String)> = Vec::new();
    let profiles: Vec<Profile> = runs.iter().map(|r| r.profile.clone()).collect();
    let secs = runs.iter().map(|r| r.seconds).sum::<f64>().max(1e-9);
    for sug in condorder::suggestions(p, &profiles) {
        let r = &p.rules[sug.rule];
        let first = text(p, r.conditions[sug.order[0]]);
        let saved = (sug.before - sug.after) / secs;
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
        if let Some(a) = per_player_conditions(p, i, r, runs) {
            out.push(a);
        }
        if let Some(a) = every_tick_loop(p, i, r, runs) {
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
        Some((w.condition_values as f64 / run.seconds, ()))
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
        (rule_work.values + rule_work.condition_values) as f64,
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
        let r = report(
            SRC,
            &sources,
            &none,
            5.0,
            "balanced",
            ScenarioSet::default(),
        )
        .expect("report");
        assert!(r.contains("poll.ovr:3"), "{r}");
        // A list that does not match the rules is ignored.
        let wrong = [("Other".to_string(), "x.ovr:1".to_string())];
        let r2 =
            report(SRC, &wrong, &none, 5.0, "balanced", ScenarioSet::default()).expect("report");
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
        ] {
            assert!(r.contains(want), "missing `{want}` in\n{r}");
        }
    }
}
