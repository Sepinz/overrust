//! `overrust cost --prices fitted-2026-12-13` (or the superseded
//! `fitted-2026-12`): the load a fitted price table (`sim/prices/table.rs`)
//! estimates, in the text report and as the optional `load_estimate`
//! object of the JSON report.
//!
//! Work the table cannot price is counted and shown apart, never priced 0:
//! `not priced` (Nearest Walkable Position, player state re-issues, array
//! copies, bots present) and `assumed 0` (actions, condition checks, calls,
//! `Start Rule`, reevaluation).

use crate::cost::Run;
use crate::cost_load::{MODELS, of_rule};
use overrust_json::write_str as string;
use overrust_workshop::ir::Program;
use overrust_workshop::sim::entity_work::EntityWork;
use overrust_workshop::sim::prices::fitted::{self, Extras, LoadEstimate};
use overrust_workshop::sim::prices::fitted_1213;
use overrust_workshop::sim::prices::table::Table;
use overrust_workshop::sim::{Class, CondWork, ConditionModel, RuleWork, Work};
use std::fmt::Write;

fn num(x: f64) -> String {
    if x.is_finite() {
        format!("{}", (x * 1e6).round() / 1e6)
    } else {
        "null".into()
    }
}

fn interval(e: &LoadEstimate) -> String {
    format!("{:.2} ({:.2} .. {:.2})", e.load, e.low, e.high)
}

/// A run's entity creates and destroys by kind, over its rules.
fn entities(r: &Run) -> EntityWork {
    EntityWork::sum(r.outcome.rules.iter().map(|w| w.entities))
}

/// A fitted table for one program: which rules it counts otherwise than
/// the registered units do.
pub(crate) struct Fitted {
    pub(crate) table: Table,
    /// By rule: every check counts under the on-change models too. All
    /// false for `fitted-2026-12`, whose figures stay as they were.
    every: Vec<bool>,
    /// Rules the table is known to charge too little for.
    distances: usize,
}

impl Fitted {
    pub(crate) fn new(table: Table, p: &Program) -> Fitted {
        use overrust_workshop::sim::{checked_every_tick, unchanged_distances};
        let (every, distances) = match table {
            Table::Dec2026 => (vec![false; p.rules.len()], 0),
            Table::Dec2026Refit => (checked_every_tick(p), unchanged_distances(p)),
        };
        Fitted {
            table,
            every,
            distances,
        }
    }

    fn corrected(&self) -> usize {
        self.every.iter().filter(|&&e| e).count()
    }

    /// The work of rule `i` the table prices under a condition model.
    pub(crate) fn rule(&self, i: usize, w: &RuleWork, m: ConditionModel) -> Work {
        if self.every.get(i).copied().unwrap_or(false) {
            w.work
        } else {
            of_rule(w, m)
        }
    }

    /// A run's work the table prices: the registered count, and the checks
    /// it leaves out of the corrected rules.
    fn work(&self, r: &Run, m: ConditionModel) -> Option<Work> {
        let registered = r.outcome.cost.classes(m)?;
        let mut c = CondWork {
            checks: registered.get(Class::ConditionCheck),
            values: registered.get(Class::ConditionValue),
        };
        for (i, w) in r.outcome.rules.iter().enumerate() {
            let (priced, counted) = (self.rule(i, w, m), of_rule(w, m));
            let more = |k| priced.get(k) - counted.get(k);
            c.checks += more(Class::ConditionCheck);
            c.values += more(Class::ConditionValue);
        }
        Some(registered.with_conditions(c))
    }

    /// A run's estimate under a condition model; `None` for a clipped run.
    fn estimate(&self, r: &Run, m: ConditionModel) -> Option<(LoadEstimate, f64)> {
        let (w, sec) = (self.work(r, m)?, r.rate_seconds()?);
        Some((self.table.estimate(&w, &entities(r), sec), sec))
    }
}

/// Where the table stands: superseded and why, or not validated.
fn status(s: &mut String, t: Table) {
    if let Some(by) = t.superseded_by() {
        let _ = writeln!(
            s,
            "  SUPERSEDED by {}: kept only to reproduce old figures, do not quote it. An independent in-game validation (2026-12-13) falsified:",
            by.name()
        );
        for (class, how) in t.falsified() {
            let _ = writeln!(s, "    {class}: {how}");
        }
    } else {
        let _ = writeln!(
            s,
            "  {}; a secondary metric, the registered work units stay the default",
            fitted_1213::STATUS
        );
    }
}

/// The text report's section for a fitted table.
pub(crate) fn lines(s: &mut String, f: &Fitted, runs: &[Run], model: ConditionModel, kinds: &str) {
    let (t, distances) = (f.table, f.distances);
    let interval_is = match t {
        Table::Dec2026 => format!(
            "95% for the PRICED classes only (the fit's covariance and a {:.1}% session term)",
            fitted::SESSION_SD * 100.0
        ),
        Table::Dec2026Refit => fitted_1213::INTERVAL.to_string(),
    };
    let _ = writeln!(
        s,
        "\nfitted load estimate, Server Load Average added ({}): the interval is {interval_is}; it leaves out the uncertainty of the classes assumed 0, which the second block adds",
        t.version()
    );
    status(s, t);
    let n = f.corrected();
    if n > 0 {
        let _ = writeln!(
            s,
            "  counted otherwise than the registered units: {n} {} {}",
            if n == 1 { "rule has" } else { "rules have" },
            fitted_1213::CORRECTED
        );
    }
    if distances > 0 {
        let _ = writeln!(
            s,
            "  KNOWN UNDERESTIMATE: {distances} {} a condition with {}",
            if distances == 1 {
                "rule has"
            } else {
                "rules have"
            },
            fitted_1213::UNDERESTIMATE
        );
    }
    let _ = write!(s, "  {:<25}", "conditions");
    for r in runs {
        let _ = write!(s, "{:>24}", r.scenario.name);
    }
    let _ = writeln!(s);
    for (m, label) in MODELS {
        let _ = write!(s, "  {label:<25}");
        for r in runs {
            let cell = f.estimate(r, m).map_or("-".into(), |(e, _)| interval(&e));
            let _ = write!(s, "{cell:>24}");
        }
        let _ = writeln!(s);
    }
    let _ = writeln!(
        s,
        "  with the assumed-0 classes at the bounds of their own fit (not {}: the bounds are added, not combined)",
        match t {
            Table::Dec2026 => "a 95% interval",
            Table::Dec2026Refit => "an interval of known coverage",
        }
    );
    for (m, label) in MODELS {
        let _ = write!(s, "  {label:<25}");
        for r in runs {
            let cell = f.estimate(r, m).map_or("-".into(), |(e, _)| {
                format!("{:.2} .. {:.2}", e.bound_low, e.bound_high)
            });
            let _ = write!(s, "{cell:>24}");
        }
        let _ = writeln!(s);
    }
    match t {
        Table::Dec2026 => entity_notes(s, runs, model, kinds),
        Table::Dec2026Refit => pair_notes(s, runs),
    }
    basis_notes(s, t);
    let _ = writeln!(
        s,
        "  not priced: counted, left out of the estimate (the estimate is low by their load), per second, conditions {}:",
        model.name()
    );
    for r in runs {
        let Some((e, sec)) = f.estimate(r, model) else {
            continue;
        };
        let x = Extras::of_series(&r.outcome.series);
        let _ = writeln!(
            s,
            "    {:<10} {} ; player state re-issues {:.1} ; array copy elements {:.1} ; bots present {:.1} on average",
            r.scenario.name,
            list(&e.not_priced, sec),
            x.state_issue as f64 / sec,
            x.array_length as f64 / sec,
            x.bots()
        );
    }
    let _ = writeln!(
        s,
        "  assumed 0 ({}), per second, conditions {}:",
        match t {
            Table::Dec2026 => "the fit cannot tell them from 0",
            Table::Dec2026Refit =>
                "the fit's intervals hold 0; Start Rule's is mostly negative, which is a misfit",
        },
        model.name()
    );
    for r in runs {
        let Some((e, sec)) = f.estimate(r, model) else {
            continue;
        };
        let _ = writeln!(
            s,
            "    {:<10} {}",
            r.scenario.name,
            list(&e.assumed_zero, sec)
        );
    }
    let _ = writeln!(
        s,
        "  (the tick budget stays in the registered units: it has no fit; see `overrust help cost`)"
    );
}

/// The basis of every class: measured, inferred or unmeasured, and why.
fn basis_notes(s: &mut String, t: Table) {
    // The old table's column stays as it was.
    let width = if t == Table::Dec2026 { 18 } else { 22 };
    let _ = writeln!(
        s,
        "  basis of each class (measured: a direct P:* probe of it; inferred: fitted from rows that mix it with other operations, or derived; unmeasured: assumed 0 or not priced):"
    );
    for p in t.priced() {
        let _ = writeln!(
            s,
            "    {:<width$} {:<10} {}",
            p.name,
            p.basis.name(),
            p.reason
        );
    }
    for a in t.assumed_zero() {
        let _ = writeln!(
            s,
            "    {:<width$} {:<10} assumed 0: {}",
            a.name,
            a.basis.name(),
            a.reason
        );
    }
    for (n, r) in t.not_priced() {
        let _ = writeln!(s, "    {n:<width$} {:<10} not priced: {r}", "unmeasured");
    }
}

/// Each scenario's entity rates against the doses the refit measured.
fn pair_notes(s: &mut String, runs: &[Run]) {
    let mut any = false;
    for r in runs {
        let Some(note) = r
            .rate_seconds()
            .and_then(|sec| fitted_1213::dose_note(&entities(r), sec))
        else {
            continue;
        };
        if !any {
            let _ = writeln!(
                s,
                "  entities: each create is priced as a create and destroy pair of its kind (create and removal are not separated: without a destroy the estimate is too high), each destroy action beyond or short of one a create at the extra_destroy price; creates per second:"
            );
            any = true;
        }
        let _ = writeln!(s, "    {:<10} {note}", r.scenario.name);
    }
}

/// Flags on `fitted-2026-12`'s entity price, which rests on one row: a HUD text created
/// and destroyed, at n=9 a tick.
fn entity_notes(s: &mut String, runs: &[Run], model: ConditionModel, kinds: &str) {
    let mut any = false;
    for r in runs {
        let (Some(w), Some(sec)) = (r.outcome.cost.classes(model), r.rate_seconds()) else {
            continue;
        };
        let (c, d) = (w.get(Class::EntityCreate), w.get(Class::EntityDestroy));
        if c.max(d) == 0 {
            continue;
        }
        if !any {
            let _ = writeln!(
                s,
                "  entities: priced as HUD-text create plus destroy pairs (one row, n=9; half a pair each; `Destroy All` counts as one destroy):"
            );
            any = true;
        }
        let gap = c.abs_diff(d) as f64 / c.max(d) as f64;
        let _ = writeln!(
            s,
            "    {:<10} creates {:.1}/s, destroys {:.1}/s{}",
            r.scenario.name,
            c as f64 / sec,
            d as f64 / sec,
            if gap > 0.2 {
                ": UNBALANCED (more than 20% apart): the price assumes pairs, so this estimate is unreliable"
            } else {
                ""
            }
        );
    }
    if !kinds.is_empty() {
        let _ = writeln!(
            s,
            "  entities: the program also uses {kinds}, priced as HUD text but never measured (the entity estimate may be far off)"
        );
    }
}

fn list(v: &[(&str, u64)], sec: f64) -> String {
    v.iter()
        .map(|(c, n)| format!("{c} {:.1}", *n as f64 / sec))
        .collect::<Vec<_>>()
        .join(", ")
}

fn counts_json(s: &mut String, v: &[(&str, u64)], sec: f64) {
    s.push('{');
    for (i, (c, n)) in v.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let _ = write!(s, "\"{c}\":{}", num(*n as f64 / sec));
    }
    s.push('}');
}

/// An estimate as a JSON object; `rates` adds the work it leaves out.
pub(crate) fn estimate_json(s: &mut String, e: &LoadEstimate, sec: f64, rates: bool) {
    let _ = write!(
        s,
        "{{\"load\":{},\"low\":{},\"high\":{},\"bound_low\":{},\"bound_high\":{},\"fit_low\":{},\"fit_high\":{}",
        num(e.load),
        num(e.low),
        num(e.high),
        num(e.bound_low),
        num(e.bound_high),
        num(e.fit_low),
        num(e.fit_high)
    );
    if rates {
        s.push_str(",\"not_priced_per_second\":");
        counts_json(s, &e.not_priced, sec);
        s.push_str(",\"assumed_zero_per_second\":");
        counts_json(s, &e.assumed_zero, sec);
    }
    s.push('}');
}

/// A scenario's `load_estimate`: per condition model, and the proposed
/// counts the table leaves unpriced (`null` for a clipped run).
pub(crate) fn scenario_json(s: &mut String, f: &Fitted, r: &Run) {
    s.push_str(",\"load_estimate\":");
    let Some(sec) = r.rate_seconds() else {
        s.push_str("null");
        return;
    };
    s.push_str("{\"models\":{");
    let mut first = true;
    for (m, _) in MODELS {
        let Some((e, _)) = f.estimate(r, m) else {
            continue;
        };
        if !first {
            s.push(',');
        }
        first = false;
        let _ = write!(s, "\"{}\":", m.name());
        estimate_json(s, &e, sec, true);
    }
    let x = Extras::of_series(&r.outcome.series);
    let _ = write!(
        s,
        "}},\"not_priced_per_second\":{{\"player_state_issue\":{},\"array_length\":{},\"bots_present_mean\":{}}}}}",
        num(x.state_issue as f64 / sec),
        num(x.array_length as f64 / sec),
        num(x.bots())
    );
}

/// The table itself, with its provenance: the report's `load_estimate`.
pub(crate) fn table_json(s: &mut String, f: &Fitted) {
    let (t, distances) = (f.table, f.distances);
    s.push_str(",\"load_estimate\":{\"table\":");
    string(s, t.name());
    s.push_str(",\"version\":");
    string(s, t.version());
    s.push_str(",\"validated\":false,\"superseded_by\":");
    match t.superseded_by() {
        Some(by) => string(s, by.name()),
        None => s.push_str("null"),
    }
    s.push_str(",\"falsified\":[");
    for (i, (class, how)) in t.falsified().iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"class\":");
        string(s, class);
        s.push_str(",\"how\":");
        string(s, how);
        s.push('}');
    }
    s.push(']');
    if t == Table::Dec2026Refit {
        let _ = write!(
            s,
            ",\"known_underestimate\":{{\"rules\":{distances},\"what\":"
        );
        string(s, fitted_1213::UNDERESTIMATE);
        let _ = write!(
            s,
            "}},\"corrected_conditions\":{{\"rules\":{},\"what\":",
            f.corrected()
        );
        string(s, fitted_1213::CORRECTED);
        s.push('}');
    }
    let interval_is = match t {
        Table::Dec2026 => "95% for the priced classes only",
        Table::Dec2026Refit => fitted_1213::INTERVAL,
    };
    s.push_str(",\"unit\":\"Server Load Average per 1000 occurrences a second\",\"interval\":");
    string(
        s,
        &format!(
            "low/high: {interval_is}; bound_low/bound_high add the fit bounds of the assumed-0 classes"
        ),
    );
    let _ = write!(
        s,
        ",\"session_sd\":{},\"priced\":[",
        num(fitted::SESSION_SD)
    );
    for (i, p) in t.priced().iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"class\":");
        string(s, p.name);
        let _ = write!(
            s,
            ",\"price\":{},\"low\":{},\"high\":{},\"experiment\":",
            num(p.price),
            num(p.low),
            num(p.high)
        );
        string(s, p.experiment);
        let _ = write!(s, ",\"basis\":\"{}\",\"reason\":", p.basis.name());
        string(s, p.reason);
        s.push_str(",\"session\":");
        string(s, p.session);
        s.push('}');
    }
    s.push_str("],\"assumed_zero\":[");
    for (i, a) in t.assumed_zero().iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"class\":");
        string(s, a.name);
        s.push_str(",\"fit\":");
        string(s, a.fit);
        s.push_str(",\"experiment\":");
        string(s, a.experiment);
        let _ = write!(s, ",\"low\":{},\"high\":{}", num(a.low), num(a.high));
        let _ = write!(s, ",\"basis\":\"{}\",\"reason\":", a.basis.name());
        string(s, a.reason);
        let _ = write!(s, ",\"low\":{},\"high\":{}", num(a.low), num(a.high));
        s.push_str(",\"session\":");
        string(s, a.session);
        s.push('}');
    }
    s.push_str("],\"not_priced\":[");
    for (i, (n, r)) in t.not_priced().iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"class\":");
        string(s, n);
        s.push_str(",\"basis\":\"unmeasured\",\"reason\":");
        string(s, r);
        s.push('}');
    }
    s.push_str("],\"tick_budget\":\"registered units; not fitted\"}");
}
