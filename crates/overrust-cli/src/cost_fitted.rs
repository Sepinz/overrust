//! `overrust cost --prices fitted-2026-12`: the load the fitted price table
//! (`sim/prices/fitted.rs`) estimates, in the text report and as the
//! optional `load_estimate` object of the JSON report.
//!
//! Work the table cannot price is counted and shown apart, never priced 0:
//! `not priced` (Nearest Walkable Position, player state re-issues, array
//! copies, bots present) and `assumed 0` (actions, condition checks, calls,
//! `Start Rule`, reevaluation: the fit cannot tell them from 0).

use crate::cost::Run;
use crate::cost_load::MODELS;
use crate::json::string;
use overrust_workshop::sim::prices::fitted::{self, Extras, LoadEstimate};
use overrust_workshop::sim::{ConditionModel, Work};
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

/// The text report's section for the fitted table.
pub(crate) fn lines(s: &mut String, runs: &[Run], model: ConditionModel, kinds: &str) {
    let _ = writeln!(
        s,
        "\nfitted load estimate, Server Load Average added ({}): the interval is 95% for the PRICED classes only (the fit's covariance and a {:.1}% session term); it leaves out the uncertainty of the classes assumed 0, which the second block adds",
        fitted::VERSION,
        fitted::SESSION_SD * 100.0
    );
    let _ = write!(s, "  {:<25}", "conditions");
    for r in runs {
        let _ = write!(s, "{:>24}", r.scenario.name);
    }
    let _ = writeln!(s);
    for (m, label) in MODELS {
        let _ = write!(s, "  {label:<25}");
        for r in runs {
            let cell = match (r.outcome.cost.classes(m), r.rate_seconds()) {
                (Some(w), Some(sec)) => interval(&fitted::estimate(&w, sec)),
                _ => "-".into(),
            };
            let _ = write!(s, "{cell:>24}");
        }
        let _ = writeln!(s);
    }
    let _ = writeln!(
        s,
        "  with the assumed-0 classes at the bounds of their own fit (not a 95% interval: the bounds are added, not combined)"
    );
    for (m, label) in MODELS {
        let _ = write!(s, "  {label:<25}");
        for r in runs {
            let cell = match (r.outcome.cost.classes(m), r.rate_seconds()) {
                (Some(w), Some(sec)) => {
                    let e = fitted::estimate(&w, sec);
                    format!("{:.2} .. {:.2}", e.bound_low, e.bound_high)
                }
                _ => "-".into(),
            };
            let _ = write!(s, "{cell:>24}");
        }
        let _ = writeln!(s);
    }
    entity_notes(s, runs, model, kinds);
    basis_notes(s);
    let _ = writeln!(
        s,
        "  not priced: counted, left out of the estimate (the estimate is low by their load), per second, conditions {}:",
        model.name()
    );
    for r in runs {
        let (Some(w), Some(sec)) = (r.outcome.cost.classes(model), r.rate_seconds()) else {
            continue;
        };
        let x = Extras::of_series(&r.outcome.series);
        let e = fitted::estimate(&w, sec);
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
        "  assumed 0 (the fit cannot tell them from 0), per second, conditions {}:",
        model.name()
    );
    for r in runs {
        let (Some(w), Some(sec)) = (r.outcome.cost.classes(model), r.rate_seconds()) else {
            continue;
        };
        let e = fitted::estimate(&w, sec);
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
fn basis_notes(s: &mut String) {
    let _ = writeln!(
        s,
        "  basis of each class (measured: a direct P:* probe of it; inferred: fitted from rows that mix it with other operations, or derived; unmeasured: assumed 0 or not priced):"
    );
    for p in fitted::PRICED {
        let _ = writeln!(
            s,
            "    {:<18} {:<10} {}",
            p.class.name(),
            p.basis.name(),
            p.reason
        );
    }
    for a in fitted::ASSUMED_ZERO {
        let _ = writeln!(
            s,
            "    {:<18} {:<10} assumed 0: {}",
            a.class.name(),
            a.basis.name(),
            a.reason
        );
    }
    for (n, r) in fitted::NOT_PRICED_REASONS {
        let _ = writeln!(s, "    {:<18} {:<10} not priced: {r}", n, "unmeasured");
    }
}

/// Flags on the entity price, which rests on one row: a HUD text created
/// and destroyed, at n=9 a tick.
fn entity_notes(s: &mut String, runs: &[Run], model: ConditionModel, kinds: &str) {
    use overrust_workshop::sim::Class;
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

fn list(v: &[(overrust_workshop::sim::Class, u64)], sec: f64) -> String {
    v.iter()
        .map(|(c, n)| format!("{} {:.1}", c.name(), *n as f64 / sec))
        .collect::<Vec<_>>()
        .join(", ")
}

fn counts_json(s: &mut String, v: &[(overrust_workshop::sim::Class, u64)], sec: f64) {
    s.push('{');
    for (i, (c, n)) in v.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let _ = write!(s, "\"{}\":{}", c.name(), num(*n as f64 / sec));
    }
    s.push('}');
}

/// An estimate as a JSON object; `rates` adds the work it leaves out.
pub(crate) fn estimate_json(s: &mut String, w: &Work, sec: f64, rates: bool) {
    let e = fitted::estimate(w, sec);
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
pub(crate) fn scenario_json(s: &mut String, r: &Run) {
    s.push_str(",\"load_estimate\":");
    let Some(sec) = r.rate_seconds() else {
        s.push_str("null");
        return;
    };
    s.push_str("{\"models\":{");
    let mut first = true;
    for (m, _) in MODELS {
        let Some(w) = r.outcome.cost.classes(m) else {
            continue;
        };
        if !first {
            s.push(',');
        }
        first = false;
        let _ = write!(s, "\"{}\":", m.name());
        estimate_json(s, &w, sec, true);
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
pub(crate) fn table_json(s: &mut String) {
    s.push_str(",\"load_estimate\":{\"table\":");
    string(s, fitted::NAME);
    s.push_str(",\"version\":");
    string(s, fitted::VERSION);
    let _ = write!(
        s,
        ",\"unit\":\"Server Load Average per 1000 occurrences a second\",\"interval\":\"low/high: 95% for the priced classes only; bound_low/bound_high add the fit bounds of the assumed-0 classes\",\"session_sd\":{},\"priced\":[",
        num(fitted::SESSION_SD)
    );
    for (i, p) in fitted::PRICED.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"class\":");
        string(s, p.class.name());
        let _ = write!(
            s,
            ",\"price\":{},\"low\":{},\"high\":{},\"experiment\":",
            num(p.price),
            num(p.low),
            num(p.high)
        );
        string(s, p.from.experiment);
        let _ = write!(s, ",\"basis\":\"{}\",\"reason\":", p.basis.name());
        string(s, p.reason);
        s.push_str(",\"session\":");
        string(s, p.from.session);
        s.push('}');
    }
    s.push_str("],\"assumed_zero\":[");
    for (i, a) in fitted::ASSUMED_ZERO.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"class\":");
        string(s, a.class.name());
        s.push_str(",\"fit\":");
        string(s, a.fit);
        s.push_str(",\"experiment\":");
        string(s, a.from.experiment);
        let _ = write!(s, ",\"low\":{},\"high\":{}", num(a.low), num(a.high));
        let _ = write!(s, ",\"basis\":\"{}\",\"reason\":", a.basis.name());
        string(s, a.reason);
        let _ = write!(s, ",\"low\":{},\"high\":{}", num(a.low), num(a.high));
        s.push_str(",\"session\":");
        string(s, a.from.session);
        s.push('}');
    }
    s.push_str("],\"not_priced\":[");
    for (i, (n, r)) in fitted::NOT_PRICED_REASONS.iter().enumerate() {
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
