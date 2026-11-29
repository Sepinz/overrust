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

use super::scenario::Scenario;
use super::{Outcome, simulate};
use crate::ir::Program;
use std::fmt::Write;

/// The first difference between two outcomes in a world, or `None`.
pub fn difference(a: &Outcome, b: &Outcome) -> Option<String> {
    for (i, (x, y)) in a.effects.iter().zip(&b.effects).enumerate() {
        if !x.same(y) {
            let mut s = format!(
                "effect {i} differs:\n    {} at tick {}\n    {} at tick {}",
                x.describe(),
                x.tick,
                y.describe(),
                y.tick
            );
            // Values can print alike and still differ (0 and False, a
            // number and a player): name the first such argument.
            if let Some(k) = x.args.iter().zip(&y.args).position(|(a, b)| !a.same(b))
                && x.args[k].to_string() == y.args[k].to_string()
            {
                let _ = write!(s, "\n    argument {k}: {:?} and {:?}", x.args[k], y.args[k]);
            }
            return Some(s);
        }
    }
    if a.effects.len() != b.effects.len() {
        let (more, n, extra) = if a.effects.len() > b.effects.len() {
            ("first", b.effects.len(), &a.effects[b.effects.len()])
        } else {
            ("second", a.effects.len(), &b.effects[a.effects.len()])
        };
        return Some(format!(
            "the {more} program does more: after {n} equal effects it does {} at tick {}",
            extra.describe(),
            extra.tick
        ));
    }
    if a.stop != b.stop {
        return Some(format!(
            "they stop differently: {:?} and {:?}",
            a.stop, b.stop
        ));
    }
    let mut s = String::new();
    for (name, va) in &a.globals {
        if let Some((_, vb)) = b.globals.iter().find(|(n, _)| n == name)
            && !temporary(name)
            && !va.same(vb)
        {
            let _ = write!(s, "global `{name}` ends as {va} and {vb}");
            return Some(s);
        }
    }
    for (p, (pa, pb)) in a.players.iter().zip(&b.players).enumerate() {
        for (name, va) in pa {
            if let Some((_, vb)) = pb.iter().find(|(n, _)| n == name)
                && !temporary(name)
                && !va.same(vb)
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
    for w in worlds {
        let cfg = w.config(ticks);
        if let Some(d) = difference(&simulate(a, &cfg), &simulate(b, &cfg)) {
            return Some((w.name, d));
        }
    }
    None
}
