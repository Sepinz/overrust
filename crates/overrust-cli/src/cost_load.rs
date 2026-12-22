//! `overrust cost`: work by class, the condition models, the server load
//! a prices file gives, and the report as JSON (`--json`).
//!
//! Everything here is simulated work, except the load: that comes only
//! from a prices file measured in game (`--prices`, written by
//! `verify/load/decode.py`); without one, no load is estimated.

use crate::cost::Run;
use overrust_json::write_str as string;
use overrust_workshop::ir::Program;
use overrust_workshop::sim::prices::table::Table;
use overrust_workshop::sim::prices::{Estimate, Prices};
use overrust_workshop::sim::work::CLASSES;
use overrust_workshop::sim::{Class, CondWork, ConditionModel, RuleWork, Work};
use std::fmt::Write;

/// The condition models, in report order, with their labels.
pub(crate) const MODELS: [(ConditionModel, &str); 3] = [
    (ConditionModel::EveryTick, "every tick"),
    (ConditionModel::OnChange, "on change"),
    (ConditionModel::OnChangeStrict, "on change, strict"),
];

/// What the models mean, for the report.
pub(crate) const MODELS_NOTE: &str = "every tick: what the simulator assumes; on change: what a Blizzard developer described, unverified until checks A18-A20 (a condition is checked again when a variable it reads was written, a volatile value it reads may have moved, or an event changed an input; strict: only when a written value changed)";

/// A rule's work by class under a model.
pub(crate) fn of_rule(w: &RuleWork, m: ConditionModel) -> Work {
    w.classes(m).unwrap_or(w.work)
}

/// A rule's condition checks and values under a model.
pub(crate) fn rule_conditions(w: &RuleWork, m: ConditionModel) -> CondWork {
    let k = of_rule(w, m);
    CondWork {
        checks: k.get(Class::ConditionCheck),
        values: k.get(Class::ConditionValue),
    }
}

/// The share of a rule's checks the model makes (1 every tick).
pub(crate) fn check_share(w: &RuleWork, m: ConditionModel) -> f64 {
    if w.condition_checks == 0 {
        return 1.0;
    }
    rule_conditions(w, m).checks as f64 / w.condition_checks as f64
}

fn row(s: &mut String, label: &str, runs: &[Run], f: &dyn Fn(&Run) -> String) {
    let _ = write!(s, "  {label:<25}");
    for r in runs {
        let _ = write!(s, "{:>12}", f(r));
    }
    let _ = writeln!(s);
}

/// One warning line for each scenario whose run was clipped
/// (`clipping.rs`); `clipping: none` when none was, so that a script can
/// tell a build that reports clipping from one that does not.
pub(crate) fn clip_warnings(s: &mut String, runs: &[Run]) {
    if runs.iter().all(|r| r.outcome.clip.is_none()) {
        let _ = writeln!(s, "clipping: none");
    }
    for r in runs {
        if let Some(c) = r.outcome.clip {
            let cfg = r.scenario.config(1);
            let w = crate::clipping::warning(c, r.requested, &cfg, Some(r.scenario.name));
            let _ = writeln!(s, "{w}");
        }
    }
}

/// The summary row naming the tick each run was clipped in; nothing when
/// no run was.
pub(crate) fn clip_row(s: &mut String, runs: &[Run]) {
    if runs.iter().all(|r| r.outcome.clip.is_none()) {
        return;
    }
    row(s, "clipped at tick", runs, &|r| match r.outcome.clip {
        Some(c) => c.tick.to_string(),
        None => "-".into(),
    });
}

/// The condition rows of the summary, under each model.
pub(crate) fn condition_rows(s: &mut String, runs: &[Run], model: ConditionModel) {
    for (class, title) in [
        (Class::ConditionCheck, "rule condition checks"),
        (Class::ConditionValue, "values in conditions"),
    ] {
        let _ = writeln!(s, "  {title}");
        for (m, label) in MODELS {
            let mark = if m == model { " *" } else { "" };
            row(
                s,
                &format!("  {label}{mark}"),
                runs,
                &|r| match r.outcome.cost.classes(m) {
                    Some(w) => r.rate_seconds().map_or("-".into(), |sec| {
                        format!("{:.1}", w.get(class) as f64 / sec)
                    }),
                    None => "-".into(),
                },
            );
        }
    }
}

/// Work per second by class, and the most in one tick.
pub(crate) fn class_table(s: &mut String, runs: &[Run]) {
    let _ = writeln!(
        s,
        "\nwork by class, per second (most in one tick), conditions every tick"
    );
    let _ = write!(s, "  {:<25}", "class");
    for r in runs {
        let _ = write!(s, "{:>18}", r.scenario.name);
    }
    let _ = writeln!(s);
    for c in CLASSES {
        let _ = write!(s, "  {:<25}", c.name());
        for r in runs {
            let rate = r.rate_seconds().map_or("-".into(), |sec| {
                format!("{:.1}", r.outcome.cost.work.get(c) as f64 / sec)
            });
            let cell = format!("{rate} ({})", r.outcome.cost.peak.get(c));
            let _ = write!(s, "{cell:>18}");
        }
        let _ = writeln!(s);
    }
    let _ = writeln!(
        s,
        "  (custom_string to entity_destroy are counted again within action, value or reevaluation: see `overrust help cost`)"
    );
}

fn interval(e: &Estimate) -> String {
    format!("{:.2} ({:.2} .. {:.2})", e.load, e.low, e.high)
}

/// The server load lines: estimated with prices, else why not.
pub(crate) fn load_lines(s: &mut String, runs: &[Run], prices: Option<&Prices>) {
    let Some(p) = prices else {
        let _ = writeln!(
            s,
            "\nserver load                not estimated: no prices measured in game (`--prices FILE`, written by verify/load/decode.py); the class rates above are what they would price"
        );
        return;
    };
    let _ = writeln!(
        s,
        "\nestimated Server Load added, with its 95% interval (prices measured {}, {}; harness noise {:.2})",
        p.measured, p.source, p.noise
    );
    let _ = write!(s, "  {:<25}", "conditions");
    for r in runs {
        let _ = write!(s, "{:>24}", r.scenario.name);
    }
    let _ = writeln!(s);
    let mut unpriced: Vec<Class> = Vec::new();
    for (m, label) in MODELS {
        let _ = write!(s, "  {label:<25}");
        for r in runs {
            let Some(w) = r.outcome.cost.classes(m) else {
                let _ = write!(s, "{:>24}", "-");
                continue;
            };
            let Some(sec) = r.rate_seconds() else {
                let _ = write!(s, "{:>24}", "-");
                continue;
            };
            let e = p.estimate(&w, sec);
            unpriced.extend(e.unpriced.iter().copied());
            let _ = write!(s, "{:>24}", interval(&e));
        }
        let _ = writeln!(s);
    }
    unpriced.sort();
    unpriced.dedup();
    if unpriced.is_empty() {
        let _ = writeln!(s, "  every class with work has a price");
    } else {
        let names: Vec<&str> = unpriced.iter().map(|c| c.name()).collect();
        let _ = writeln!(
            s,
            "  left out, no price: {} (the estimate is low by their load)",
            names.join(", ")
        );
    }
}

fn work_object(s: &mut String, w: &Work, per: f64) {
    s.push('{');
    for (i, c) in CLASSES.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let _ = write!(s, "\"{}\":{}", c.name(), num(w.get(*c) as f64 / per));
    }
    s.push('}');
}

fn num(x: f64) -> String {
    if x.is_finite() {
        let r = (x * 1000.0).round() / 1000.0;
        format!("{r}")
    } else {
        "null".into()
    }
}

fn estimate_object(s: &mut String, e: &Estimate) {
    let _ = write!(
        s,
        "{{\"load\":{},\"low\":{},\"high\":{},\"unpriced\":[",
        num(e.load),
        num(e.low),
        num(e.high)
    );
    for (i, c) in e.unpriced.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        string(s, c.name());
    }
    s.push_str("]}");
}

/// The models' work (or load) of one run, as `{"every-tick": ..., ...}`.
fn by_model(s: &mut String, f: &mut dyn FnMut(&mut String, ConditionModel) -> bool) {
    s.push('{');
    let mut first = true;
    for (m, _) in MODELS {
        let mut part = String::new();
        if f(&mut part, m) {
            if !first {
                s.push(',');
            }
            first = false;
            let _ = write!(s, "\"{}\":{part}", m.name());
        }
    }
    s.push('}');
}

/// The settings of a report.
pub(crate) struct Json<'a> {
    /// `as written`, `after optimisation` or `compiled`.
    pub mode: &'a str,
    pub goal: &'a str,
    pub elements: u32,
    pub conditions: ConditionModel,
    pub prices: Option<&'a Prices>,
    /// A fitted table's `load_estimate` too.
    pub fitted: Option<Table>,
    /// Each rule's `file:line`, by index (empty when unknown).
    pub places: &'a dyn Fn(usize) -> String,
}

/// The report as one JSON object: per scenario, the work by class (per
/// second, and the most in a tick) under each condition model and, with
/// prices, the load; per rule, its work by class per second in each
/// scenario under the selected model, and its load.
pub(crate) fn json(p: &Program, runs: &[Run], j: &Json) -> String {
    let mut s = String::from("{\"mode\":");
    string(&mut s, j.mode);
    s.push_str(",\"goal\":");
    string(&mut s, j.goal);
    let _ = write!(
        s,
        ",\"clipped\":{},\"elements\":{},\"conditions\":",
        runs.iter().any(|r| r.outcome.clip.is_some()),
        j.elements
    );
    string(&mut s, j.conditions.name());
    s.push_str(",\"prices\":");
    match j.prices {
        Some(pr) => {
            s.push_str("{\"measured\":");
            string(&mut s, &pr.measured);
            s.push_str(",\"source\":");
            string(&mut s, &pr.source);
            let _ = write!(s, ",\"noise\":{}}}", num(pr.noise));
        }
        None => s.push_str("null"),
    }
    let fitted = j.fitted.map(|t| crate::cost_fitted::Fitted::new(t, p));
    if let Some(f) = &fitted {
        crate::cost_fitted::table_json(&mut s, f);
    }
    s.push_str(",\"scenarios\":[");
    for (k, r) in runs.iter().enumerate() {
        if k > 0 {
            s.push(',');
        }
        let c = &r.outcome.cost;
        s.push_str("{\"name\":");
        string(&mut s, r.scenario.name);
        let _ = write!(
            s,
            ",\"players\":{},\"seconds\":{},\"per_second\":",
            r.scenario.config(1).players.len(),
            num(r.seconds)
        );
        match r.rate_seconds() {
            Some(sec) => by_model(&mut s, &mut |out, m| {
                c.classes(m).is_some_and(|w| {
                    work_object(out, &w, sec);
                    true
                })
            }),
            None => s.push_str("null"),
        }
        s.push_str(",\"rate_unavailable\":");
        match r.outcome.clip {
            Some(k) => string(&mut s, &crate::clipping::no_rate(k, r.requested)),
            None => s.push_str("null"),
        }
        s.push_str(",\"clipped\":");
        s.push_str(&crate::clipping::json(
            r.outcome.clip,
            r.requested,
            &r.scenario.config(1),
        ));
        s.push_str(",\"peak\":");
        work_object(&mut s, &c.peak, 1.0);
        s.push_str(",\"load\":");
        match (j.prices, r.rate_seconds()) {
            (Some(pr), Some(sec)) => by_model(&mut s, &mut |out, m| {
                c.classes(m).is_some_and(|w| {
                    estimate_object(out, &pr.estimate(&w, sec));
                    true
                })
            }),
            _ => s.push_str("null"),
        }
        if let Some(f) = &fitted {
            crate::cost_fitted::scenario_json(&mut s, f, r);
        }
        s.push_str(",\"waiting\":[");
        for (k, &(rule, until)) in r.outcome.waiting.iter().enumerate() {
            if k > 0 {
                s.push(',');
            }
            s.push_str("{\"rule\":");
            string(&mut s, p.rules.get(rule).map_or("", |x| x.name.as_str()));
            let _ = write!(s, ",\"until\":{}}}", num(until));
        }
        s.push(']');
        crate::testing::assumptions_json(&mut s, &r.outcome.reliance);
        s.push('}');
    }
    s.push_str("],\"rules\":[");
    for (i, rule) in p.rules.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"name\":");
        string(&mut s, &rule.name);
        s.push_str(",\"source\":");
        string(&mut s, &(j.places)(i));
        s.push_str(",\"scenarios\":[");
        for (k, r) in runs.iter().enumerate() {
            if k > 0 {
                s.push(',');
            }
            let rule = r.outcome.rules.get(i).copied().unwrap_or_default();
            let w = of_rule(&rule, j.conditions);
            s.push_str("{\"per_second\":");
            match r.rate_seconds() {
                Some(sec) => work_object(&mut s, &w, sec),
                None => s.push_str("null"),
            }
            s.push_str(",\"load\":");
            match (j.prices, r.rate_seconds()) {
                (Some(pr), Some(sec)) => estimate_object(&mut s, &pr.estimate(&w, sec)),
                _ => s.push_str("null"),
            }
            if let (Some(f), Some(sec)) = (&fitted, r.rate_seconds()) {
                s.push_str(",\"load_estimate\":");
                crate::cost_fitted::estimate_json(
                    &mut s,
                    &f.table
                        .estimate(&f.rule(i, &rule, j.conditions), &rule.entities, sec),
                    sec,
                    false,
                );
            }
            s.push('}');
        }
        s.push_str("]}");
    }
    s.push_str("]}\n");
    s
}
