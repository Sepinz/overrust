//! Behavioural comparison of two programs: run both in the same worlds and
//! report the first thing one does that the other does not.
//!
//! This is how a translation is checked against its original (OverPy's
//! output against ours, a decompiled program against its source, an
//! optimised program against the unoptimised one): what reaches the game
//! must be the same action with the same arguments at the same tick, and
//! the variables both programs name must end with the same values.
//! Variables only one side names are not compared: an optimiser may add
//! temporaries or drop a variable nothing reads. The compiler's own
//! temporaries (`_hoist3`, `_tmp0`, `_outline1`) are not compared either:
//! two builds can give the same name to different temporaries.

use super::fidelity::Reliance;
use super::scenario::Scenario;
use super::value::Value;
use super::{Outcome, Stop, simulate};
use crate::ir::Program;
use std::fmt::Write;

/// Two final values of a variable that nothing can tell apart: OverPy's
/// optimiser writes `x = 0` as `x = Null`, and the game's `==` and
/// arithmetic treat the two alike. Where they would look different (in a
/// text), the effect showing it differs.
fn same_end(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Num(n)) | (Value::Num(n), Value::Null) => *n == 0.0,
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| same_end(p, q))
        }
        _ => a.same(b),
    }
}

/// The first difference between two outcomes in a world, or `None`.
pub fn difference(a: &Outcome, b: &Outcome) -> Option<String> {
    // Both runs cut off in the same tick (the game would stop the server
    // there): what each did in that tick depends on how many actions it
    // spends, not on what it means, so only the ticks before count.
    let cut = match (a.stop, b.stop) {
        (Some(Stop::ActionLimit { tick: x }), Some(Stop::ActionLimit { tick: y }))
        | (Some(Stop::CallDepth { tick: x }), Some(Stop::CallDepth { tick: y }))
            if x == y =>
        {
            Some(x)
        }
        _ => None,
    };
    let before = |o: &'_ Outcome| -> usize {
        cut.map_or(o.effects.len(), |t| {
            o.effects.partition_point(|e| e.tick < t)
        })
    };
    let (ea, eb) = (&a.effects[..before(a)], &b.effects[..before(b)]);
    for (i, (x, y)) in ea.iter().zip(eb).enumerate() {
        if !x.same(y) {
            let mut s = format!(
                "effect {i} differs:\n    {} at tick {}\n    {} at tick {}",
                x.describe(),
                x.tick,
                y.describe(),
                y.tick
            );
            // Values can print alike and still differ (0 and False, a
            // number and a player, invisible characters): name the first
            // differing argument exactly.
            if x.action == y.action
                && let Some(k) = x.differing_argument(y)
            {
                let _ = write!(s, "\n    argument {k}: {:?} and {:?}", x.args[k], y.args[k]);
            }
            return Some(s);
        }
    }
    if ea.len() != eb.len() {
        let (more, n, extra) = if ea.len() > eb.len() {
            ("first", eb.len(), &ea[eb.len()])
        } else {
            ("second", ea.len(), &eb[ea.len()])
        };
        let mut s = format!(
            "the {more} program does more: after {n} equal effects it does {} at tick {}",
            extra.describe(),
            extra.tick
        );
        if a.stop != b.stop {
            let _ = write!(s, " (the runs end {:?} and {:?})", a.stop, b.stop);
        }
        return Some(s);
    }
    if a.stop != b.stop {
        return Some(format!(
            "they stop differently: {:?} and {:?}",
            a.stop, b.stop
        ));
    }
    // Cut off mid-tick, the variables hold whatever that tick left.
    if cut.is_some() {
        return None;
    }
    let mut s = String::new();
    for (name, va) in &a.globals {
        if let Some((_, vb)) = b.globals.iter().find(|(n, _)| n == name)
            && !temporary(name)
            && !same_end(va, vb)
        {
            let _ = write!(s, "global `{name}` ends as {va} and {vb}");
            return Some(s);
        }
    }
    for (p, (pa, pb)) in a.players.iter().zip(&b.players).enumerate() {
        for (name, va) in pa {
            if let Some((_, vb)) = pb.iter().find(|(n, _)| n == name)
                && !temporary(name)
                && !same_end(va, vb)
            {
                let _ = write!(s, "player {p}'s `{name}` ends as {va} and {vb}");
                return Some(s);
            }
        }
    }
    None
}

/// A name the compiler gives its own temporaries: a prefix and a number.
fn temporary(name: &str) -> bool {
    ["_hoist", "_tmp", "_outline"].iter().any(|p| {
        name.strip_prefix(p)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Runs both programs in each world for `ticks` ticks; the first world
/// they differ in and how, or `None` if they agree in all.
pub fn compare(
    a: &Program,
    b: &Program,
    worlds: &[&Scenario],
    ticks: u32,
) -> Option<(&'static str, String)> {
    compare_relying(a, b, worlds, ticks).difference
}

/// A comparison, and what each side's runs relied on that is not measured
/// in game (`fidelity.rs`): a verdict is only as sure as that.
pub struct Compared {
    /// The first world in which the two differ, and how.
    pub difference: Option<(&'static str, String)>,
    /// Over the worlds run (up to the first difference).
    pub reliance: [Reliance; 2],
}

/// [`compare`], with what each side relied on.
pub fn compare_relying(a: &Program, b: &Program, worlds: &[&Scenario], ticks: u32) -> Compared {
    let (mut ra, mut rb) = (Vec::new(), Vec::new());
    let mut first = None;
    for w in worlds {
        let cfg = w.config(ticks);
        let (x, y) = (simulate(a, &cfg), simulate(b, &cfg));
        let d = difference(&x, &y);
        ra.push(x.reliance);
        rb.push(y.reliance);
        if let Some(d) = d {
            first = Some((w.name, d));
            break;
        }
    }
    Compared {
        difference: first,
        reliance: [Reliance::merge(&ra), Reliance::merge(&rb)],
    }
}
