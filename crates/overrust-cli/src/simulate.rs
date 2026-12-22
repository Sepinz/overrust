//! `overrust simulate`: run a compiled program in the simulator and print
//! what it does to the game, then the work it took. Each action names the
//! source line it came from, when `lines` knows it.

use overrust_compiler::srcmap::{LineIndex, SourceLines};
use overrust_syntax::Diagnostics;
use overrust_workshop::Program;
use overrust_workshop::ir::Src;
use overrust_workshop::sim::fidelity::Reliance;
use overrust_workshop::sim::scenario::Scenario;
use overrust_workshop::sim::{Config, Outcome, Stop, TICK, never_ran, simulate};
use std::fmt::Write;

/// What a `simulate` run is asked for.
#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub seconds: f64,
    /// The named world (`--scenario`); `None`: the default world of four
    /// players.
    pub scenario: Option<&'static Scenario>,
    /// Write the result as JSON (`--json`) instead of text.
    pub json: bool,
    /// With `json`: at most this many effects are written (`None`: all).
    pub limit: Option<usize>,
}

/// Simulates Workshop text in the default world and renders the text
/// report. `lines` is the source of each line of `text` (empty when it is
/// not known).
#[cfg(test)]
pub fn report(text: &str, lines: &SourceLines, seconds: f64) -> Result<String, String> {
    report_with(
        text,
        lines,
        &Opts {
            seconds,
            scenario: None,
            json: false,
            limit: None,
        },
    )
}

/// [`report`] with options: a named world, JSON output.
#[cfg(test)]
pub fn report_with(text: &str, lines: &SourceLines, opts: &Opts) -> Result<String, String> {
    run(text, lines, opts).map(|r| r.text)
}

/// A run's report, and what to say beside it.
pub struct Report {
    pub text: String,
    /// The rules whose event never happened, if any (`sim/never_ran.rs`):
    /// for standard error, so that the report is the same with or without.
    pub note: Option<String>,
}

/// At most this many rules are named in a note.
pub const NOTE_RULES: usize = 5;

/// Simulates Workshop text as `opts` asks.
pub fn run(text: &str, lines: &SourceLines, opts: &Opts) -> Result<Report, String> {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return Err(crate::unreadable(&d));
    }
    let ticks = (opts.seconds / TICK).round().clamp(1.0, 1e7) as u32;
    let cfg = match opts.scenario {
        Some(s) => s.config(ticks),
        None => Config {
            ticks,
            ..Config::default()
        },
    };
    let at = At {
        p: &p,
        lines,
        index: LineIndex::new(text),
    };
    let o = simulate(&p, &cfg);
    let text = if opts.json {
        crate::simulate_json::render(&o, &cfg, opts.scenario, opts.limit, &at)
    } else {
        render(&o, &cfg, opts.scenario, &at)
    };
    let note = never_ran::note(&never_ran::never_ran(&p, &[&o]), NOTE_RULES);
    Ok(Report { text, note })
}

/// Source lines of the program's actions.
pub(crate) struct At<'a> {
    pub(crate) p: &'a Program,
    pub(crate) lines: &'a SourceLines,
    pub(crate) index: LineIndex,
}

impl At<'_> {
    /// `main.ovr:4 via main.ovr:13`, or empty.
    pub(crate) fn of(&self, src: Src) -> String {
        self.p
            .origin_of(src)
            .map(|o| self.lines.describe(self.index.line(o.span.lo)))
            .unwrap_or_default()
    }
}

fn render(o: &Outcome, cfg: &Config, scenario: Option<&Scenario>, at: &At<'_>) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "Simulated {:.2} s ({} ticks) with {} players{}; player events fire about every {} ticks.\n",
        f64::from(cfg.ticks) * TICK,
        cfg.ticks,
        cfg.players.len(),
        scenario.map_or(String::new(), |s| format!(" in the {} world", s.name)),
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
        let (why, tick) = stop_text(stop, cfg);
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
    if let Some(c) = o.clip {
        let _ = writeln!(s, "{}", crate::clipping::warning(c, cfg.ticks, cfg, None));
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
    // A clipped run has no per-tick rate: its ticks are the cap's.
    let per_tick = match o.clip {
        Some(k) => format!(
            "no per-tick rate: clipped, {} of {} ticks ran",
            k.ticks_run(),
            cfg.ticks
        ),
        None => {
            let ticks = f64::from(cfg.ticks.max(1));
            format!(
                "{:.1} and {:.1} per tick",
                c.actions as f64 / ticks,
                c.values as f64 / ticks
            )
        }
    };
    let _ = writeln!(
        s,
        "\nwork: {} actions and {} values evaluated ({per_tick})\nbusiest tick: {} actions, {} values",
        c.actions, c.values, c.peak_actions, c.peak_values
    );
    reliance_section(&mut s, &o.reliance, &|src| at.of(src));
    s
}

/// Why a run stopped, in a sentence, and the tick.
pub(crate) fn stop_text(stop: Stop, cfg: &Config) -> (String, u32) {
    match stop {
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
    }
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
        "\nnot measured in game, or known to differ (the run rests on these; see docs/fidelity.md):"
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
