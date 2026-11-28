//! `overrust simulate`: run a compiled program in the simulator and print
//! what it does to the game, then the work it took.

use overrust_syntax::Diagnostics;
use overrust_workshop::sim::{Config, Outcome, Stop, TICK, simulate};
use std::fmt::Write;

/// Simulates Workshop text and renders the report.
pub fn report(text: &str, seconds: f64) -> Result<String, String> {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return Err("the compiled program could not be read back".into());
    }
    let cfg = Config {
        ticks: (seconds / TICK).round().clamp(1.0, 1e7) as u32,
        ..Config::default()
    };
    Ok(render(&simulate(&p, &cfg), &cfg))
}

fn render(o: &Outcome, cfg: &Config) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "Simulated {:.2} s ({} ticks) with {} players; player events fire about every {} ticks.\n",
        f64::from(cfg.ticks) * TICK,
        cfg.ticks,
        cfg.players.len(),
        cfg.event_period
    );
    const SHOWN: usize = 200;
    for e in o.effects.iter().take(SHOWN) {
        let _ = writeln!(s, "{:>8.3}s  {}", f64::from(e.tick) * TICK, e.describe());
    }
    if o.effects.len() > SHOWN {
        let _ = writeln!(s, "          ... and {} more", o.effects.len() - SHOWN);
    }
    if o.effects.is_empty() {
        let _ = writeln!(s, "(no actions on the game)");
    }
    if let Some(stop) = o.stop {
        let (why, tick) = match stop {
            Stop::ActionLimit { tick } => (
                format!(
                    "more than {} actions in one tick (a loop without a wait?)",
                    cfg.max_actions_per_tick
                ),
                tick,
            ),
            Stop::CallDepth { tick } => ("subroutine calls nested too deeply".to_string(), tick),
        };
        let _ = writeln!(s, "\nstopped at {:.3}s: {why}", f64::from(tick) * TICK);
    }
    // Names starting with `_` are the compiler's temporaries.
    let globals: Vec<_> = o
        .globals
        .iter()
        .filter(|(n, _)| !n.starts_with('_'))
        .collect();
    if !globals.is_empty() {
        let _ = writeln!(s, "\nglobal variables at the end:");
        for (n, v) in globals {
            let _ = writeln!(s, "    {n} = {v}");
        }
    }
    let c = o.cost;
    let ticks = f64::from(cfg.ticks.max(1));
    let _ = writeln!(
        s,
        "\nwork: {} actions and {} values evaluated ({:.1} and {:.1} per tick)\nbusiest tick: {} actions, {} values",
        c.actions,
        c.values,
        c.actions as f64 / ticks,
        c.values as f64 / ticks,
        c.peak_actions,
        c.peak_values
    );
    s
}

/// `overrust cost`: the three measures of a compiled program, kept apart.
/// Elements are counted statically; work is measured in the simulator's
/// model world; server load is not yet calibrated and so not estimated.
pub fn cost_report(text: &str, seconds: f64, goal: &str) -> Result<String, String> {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return Err("the compiled program could not be read back".into());
    }
    let cfg = Config {
        ticks: (seconds / TICK).round().clamp(1.0, 1e7) as u32,
        ..Config::default()
    };
    let o = simulate(&p, &cfg);
    let secs = f64::from(cfg.ticks) * TICK;
    let counter = overrust_workshop::count::Counter::new(&p);
    let elements = overrust_workshop::count::count(&p).elements;
    let c = o.cost;
    let per_s = |n: u64| n as f64 / secs;
    let mut s = String::new();
    let _ = writeln!(s, "goal: {goal}\n");
    let _ = writeln!(
        s,
        "elements        {elements:>10}   static count (OverRust's model; check I5 compares it with the editor)"
    );
    let _ = writeln!(
        s,
        "simulated work                over {secs:.1} s in the model world ({} players)",
        cfg.players.len()
    );
    let _ = writeln!(
        s,
        "  actions       {:>10.1}/s  busiest tick {}",
        per_s(c.actions),
        c.peak_actions
    );
    let _ = writeln!(
        s,
        "  values        {:>10.1}/s  busiest tick {}  (in actions)",
        per_s(c.values - c.condition_values),
        c.peak_values
    );
    let _ = writeln!(
        s,
        "  conditions    {:>10.1}/s  checks of a rule's conditions, {:.1} values/s",
        per_s(c.condition_checks),
        per_s(c.condition_values)
    );
    let _ = writeln!(
        s,
        "server load     not estimated: needs the runtime calibration (verify/runtime/)"
    );
    let mut rows: Vec<(usize, u64)> = o
        .rules
        .iter()
        .enumerate()
        .map(|(i, w)| (i, w.actions + w.values + w.condition_values))
        .filter(|(_, n)| *n > 0)
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1));
    if !rows.is_empty() {
        let _ = writeln!(
            s,
            "\nbusiest rules (per second)      actions     values  cond checks  cond values  elements"
        );
        for &(i, _) in rows.iter().take(12) {
            let w = &o.rules[i];
            let r = &p.rules[i];
            let name: String = r.name.chars().take(28).collect();
            let _ = writeln!(
                s,
                "  {name:<28} {:>10.1} {:>10.1} {:>12.1} {:>12.1} {:>9}",
                per_s(w.actions),
                per_s(w.values),
                per_s(w.condition_checks),
                per_s(w.condition_values),
                counter.rule(r).elements
            );
        }
    }
    Ok(s)
}
