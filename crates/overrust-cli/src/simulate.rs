//! `overrust simulate`: run a compiled program in the simulator and print
//! what it does to the game, then the work it took. Each action names the
//! source line it came from, when `lines` knows it.

use overrust_compiler::srcmap::{LineIndex, SourceLines};
use overrust_syntax::Diagnostics;
use overrust_workshop::Program;
use overrust_workshop::ir::Src;
use overrust_workshop::sim::fidelity::Reliance;
use overrust_workshop::sim::{Config, Outcome, Stop, TICK, simulate};
use std::fmt::Write;

/// Simulates Workshop text and renders the report. `lines` is the source
/// of each line of `text` (empty when it is not known).
pub fn report(text: &str, lines: &SourceLines, seconds: f64) -> Result<String, String> {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return Err(crate::unreadable(&d));
    }
    let cfg = Config {
        ticks: (seconds / TICK).round().clamp(1.0, 1e7) as u32,
        ..Config::default()
    };
    let at = At {
        p: &p,
        lines,
        index: LineIndex::new(text),
    };
    Ok(render(&simulate(&p, &cfg), &cfg, &at))
}

/// Source lines of the program's actions.
struct At<'a> {
    p: &'a Program,
    lines: &'a SourceLines,
    index: LineIndex,
}

impl At<'_> {
    /// `main.ovr:4 via main.ovr:13`, or empty.
    fn of(&self, src: Src) -> String {
        self.p
            .origin_of(src)
            .map(|o| self.lines.describe(self.index.line(o.span.lo)))
            .unwrap_or_default()
    }
}

fn render(o: &Outcome, cfg: &Config, at: &At<'_>) -> String {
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
        let _ = write!(s, "{:>8.3}s  {}", f64::from(e.tick) * TICK, e.describe());
        match at.of(e.at) {
            w if w.is_empty() => s.push('\n'),
            w => {
                let _ = writeln!(s, "   [{w}]");
            }
        }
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
            Stop::WorkLimit { tick } => (
                format!(
                    "more work in one tick than the provisional budget of {} units (an action 1, a value 0.25)",
                    cfg.tick_budget.unwrap_or(f64::INFINITY)
                ),
                tick,
            ),
            Stop::CallDepth { tick } => ("subroutine calls nested too deeply".to_string(), tick),
            Stop::ResourceLimit { tick } => (
                "the simulator's memory bound was reached (an array of more than 65536 elements, or over a million actions on the game)"
                    .to_string(),
                tick,
            ),
            Stop::Halted { tick } => ("stopped by the debugger".to_string(), tick),
        };
        let place = match at.of(o.stopped_at) {
            w if w.is_empty() => String::new(),
            w => format!(", in {w}"),
        };
        let _ = writeln!(
            s,
            "\nstopped at {:.3}s{place}: {why}",
            f64::from(tick) * TICK
        );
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
    reliance_section(&mut s, &o.reliance, &|src| at.of(src));
    s
}

/// What a run relied on that is not measured in game, one line each, most
/// doubtful first (nothing when it relied on nothing).
pub(crate) fn reliance_section(s: &mut String, r: &Reliance, at: &dyn Fn(Src) -> String) {
    const SHOWN: usize = 20;
    if r.is_empty() {
        return;
    }
    let _ = writeln!(
        s,
        "\nnot measured in game (the run rests on these; see docs/fidelity.md):"
    );
    for item in r.items.iter().take(SHOWN) {
        let place = match at(item.first_at) {
            w if w.is_empty() => String::new(),
            w => format!(" [{w}]"),
        };
        let _ = writeln!(
            s,
            "    {:<12} {}: {} time{}, first at {:.3}s{place}\n                 {}",
            item.evidence().name(),
            item.id(),
            item.count,
            if item.count == 1 { "" } else { "s" },
            f64::from(item.first_tick) * TICK,
            item.summary()
        );
    }
    if r.items.len() > SHOWN {
        let _ = writeln!(s, "    ... and {} more", r.items.len() - SHOWN);
    }
}
