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
            Stop::ResourceLimit { tick } => (
                "the simulator's memory bound was reached (an array of more than 65536                  elements, or over a million actions on the game)"
                    .to_string(),
                tick,
            ),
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
