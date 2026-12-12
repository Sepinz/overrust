//! How `cost` and `simulate` say that a run was clipped: stopped by one of
//! the simulator's caps before its last tick (`sim/clip.rs`). The figures
//! of such a run cover only the ticks that ran, so two builds that both
//! clip can report the same work whatever their difference.

use overrust_workshop::sim::clip::{Cap, Clip, Clipped};
use overrust_workshop::sim::{Config, TICK};

/// The warning line for a clipped run. `who` names the scenario, when
/// there are several.
pub(crate) fn warning(c: Clip, requested: u32, cfg: &Config, who: Option<&str>) -> String {
    let limit = match c.cap.limit(cfg) {
        Some(l) => format!("{l} {}", c.cap.unit()),
        None => c.cap.unit().to_string(),
    };
    format!(
        "WARNING: clipped{}: stopped at tick {} ({:.3} s) of {requested} by {} ({limit}); the work figures cover {} of {requested} ticks and must not be compared with another build's",
        who.map_or(String::new(), |w| format!(" in the {w} scenario")),
        c.tick,
        f64::from(c.tick) * TICK,
        c.cap.id(),
        c.ticks_run(),
    )
}

/// The `clipped` object of the JSON reports, as text: `ticks` clipped (0
/// or 1 for a run), `by_cap` (every cap, so that a consumer need not know
/// which exist), the `first_tick` clipped (null when none), and the ticks
/// that ran and were asked for.
pub(crate) fn json(clip: Option<Clip>, requested: u32, cfg: &Config) -> String {
    let c = Clipped::of(clip);
    let by = Cap::ALL
        .iter()
        .zip(c.by_cap)
        .map(|(cap, n)| format!("\"{}\":{n}", cap.id()))
        .collect::<Vec<_>>()
        .join(",");
    let run = clip.map_or(requested, |k| k.ticks_run());
    let first = c.first_tick.map_or("null".to_string(), |t| t.to_string());
    let cap = clip.map_or("null".to_string(), |k| format!("\"{}\"", k.cap.id()));
    let limit = clip
        .and_then(|k| k.cap.limit(cfg))
        .map_or("null".to_string(), |l| l.to_string());
    format!(
        "{{\"clipped\":{},\"ticks\":{},\"by_cap\":{{{by}}},\"cap\":{cap},\"limit\":{limit},\"first_tick\":{first},\"ticks_run\":{run},\"ticks_requested\":{requested}}}",
        c.is_clipped(),
        c.ticks()
    )
}

/// Why a clipped scenario has no rate (`per_second` and `load` are null).
pub(crate) fn no_rate(c: Clip, requested: u32) -> String {
    format!(
        "clipped by {} at tick {} of {requested}: the figures cover {} ticks, not a rate of the program",
        c.cap.id(),
        c.tick,
        c.ticks_run()
    )
}
