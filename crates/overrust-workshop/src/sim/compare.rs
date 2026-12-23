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
//!
//! A side compiled from source can say which variables its source declares
//! ([`Declared`]). Only those are its state: a parameter slot, a pooled
//! slot or an inlined `let` keeps a readable name but holds whatever the
//! compiler left there, so its end value is not behaviour.

use super::clip::Clip;
use super::fidelity::Reliance;
use super::never_ran::{NeverRan, never_ran};
use super::scenario::Scenario;
use super::value::Value;
use super::{Outcome, Stop, simulate};
use crate::ir::{Program, VarScope};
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

/// The global and player variables a program's source declares, by name
/// (every struct leaf and field variable included). `None`: not known (a
/// Workshop text), and only the compiler's temporaries are left out.
pub type Declared<'a> = Option<&'a [(VarScope, String)]>;

/// Is the variable state whose end value both sides must agree on? When a
/// side knows its declarations, only what every such side declares is.
fn is_state(declared: [Declared; 2], scope: VarScope, name: &str) -> bool {
    let mut known = declared.iter().flatten().peekable();
    if known.peek().is_none() {
        return !temporary(name);
    }
    known.all(|d| d.iter().any(|(s, n)| *s == scope && n == name))
}

/// The tick both runs were cut off in alike (the action cap or the work
/// budget in both, or the call depth in both): what is compared stops
/// before it. `None`: no cut applies, whatever else stopped either run.
pub fn cut_tick(a: &Outcome, b: &Outcome) -> Option<u32> {
    match (a.stop, b.stop) {
        (
            Some(Stop::ActionLimit { tick: x } | Stop::WorkLimit { tick: x }),
            Some(Stop::ActionLimit { tick: y } | Stop::WorkLimit { tick: y }),
        )
        | (Some(Stop::CallDepth { tick: x }), Some(Stop::CallDepth { tick: y }))
            if x == y =>
        {
            Some(x)
        }
        _ => None,
    }
}

/// The first difference between two outcomes in a world, or `None`.
pub fn difference(a: &Outcome, b: &Outcome) -> Option<String> {
    difference_declared(a, b, [None, None])
}

/// [`difference`], comparing end values only of declared state.
pub fn difference_declared(a: &Outcome, b: &Outcome, declared: [Declared; 2]) -> Option<String> {
    // Both runs cut off in the same tick (the game would stop the server
    // there): what each did in that tick depends on how many actions it
    // spends, not on what it means, so only the ticks before count.
    let cut = cut_tick(a, b);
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
    // Cut in the same tick, by the action cap or the work budget alike:
    // which limit a tick reaches first depends on how its work splits.
    if cut.is_none() && a.stop != b.stop {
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
            && is_state(declared, VarScope::Global, name)
            && !same_end(va, vb)
        {
            let _ = write!(s, "global `{name}` ends as {va} and {vb}");
            return Some(s);
        }
    }
    for (p, (pa, pb)) in a.players.iter().zip(&b.players).enumerate() {
        for (name, va) in pa {
            if let Some((_, vb)) = pb.iter().find(|(n, _)| n == name)
                && is_state(declared, VarScope::Player, name)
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

/// How a world's comparison was clipped.
#[derive(Clone, Copy, Debug)]
pub struct WorldClips {
    pub world: &'static str,
    /// Each side's clip.
    pub clips: [Option<Clip>; 2],
    /// The tick the comparison stopped before (`cut_tick`): `None` when no
    /// cut applied, and everything both runs did was compared, through
    /// `through`.
    pub cut: Option<u32>,
    /// The last tick the comparison covered when no cut applied: the
    /// earliest tick a run stopped in (or the last tick asked for).
    pub through: u32,
}

/// A comparison, and what each side's runs relied on that is not measured
/// in game (`fidelity.rs`): a verdict is only as sure as that.
pub struct Compared {
    /// The first world in which the two differ, and how.
    pub difference: Option<(&'static str, String)>,
    /// Over the worlds run (up to the first difference).
    pub reliance: [Reliance; 2],
    /// The worlds in which a side was clipped by a cap (`clip.rs`), with
    /// each side's clip: past the clipped tick nothing was compared, so a
    /// verdict of "same" covers less than the ticks asked for.
    pub clips: Vec<WorldClips>,
    /// Each side's rules whose event happened in none of the worlds run:
    /// the comparison says nothing about them (`never_ran.rs`).
    pub never_ran: [Vec<NeverRan>; 2],
}

/// [`compare`], with what each side relied on.
pub fn compare_relying(a: &Program, b: &Program, worlds: &[&Scenario], ticks: u32) -> Compared {
    compare_declared(a, b, [None, None], worlds, ticks)
}

/// [`compare_relying`], comparing end values only of declared state.
pub fn compare_declared(
    a: &Program,
    b: &Program,
    declared: [Declared; 2],
    worlds: &[&Scenario],
    ticks: u32,
) -> Compared {
    let (mut ra, mut rb) = (Vec::new(), Vec::new());
    let mut first = None;
    let mut clips = Vec::new();
    let mut unseen: Option<[Vec<NeverRan>; 2]> = None;
    for w in worlds {
        // Same-tick join: see `Scenario::config_for_decisions`.
        let cfg = w.config_for_decisions(ticks);
        let (x, y) = (simulate(a, &cfg), simulate(b, &cfg));
        let d = difference_declared(&x, &y, declared);
        if x.clip.is_some() || y.clip.is_some() {
            let stop = |o: &Outcome| o.clip.map_or(ticks.saturating_sub(1), |c| c.tick);
            clips.push(WorldClips {
                world: w.name,
                clips: [x.clip, y.clip],
                cut: cut_tick(&x, &y),
                through: stop(&x).min(stop(&y)),
            });
        }
        let here = [never_ran(a, &[&x]), never_ran(b, &[&y])];
        unseen = Some(match unseen {
            None => here,
            Some(before) => {
                let [p, q] = before;
                [in_both(p, &here[0]), in_both(q, &here[1])]
            }
        });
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
        clips,
        never_ran: unseen.unwrap_or_default(),
    }
}

/// The rules of `a` that `b` lists too, in order. Both are sublists of one
/// program's rules, in which names may repeat.
fn in_both(a: Vec<NeverRan>, b: &[NeverRan]) -> Vec<NeverRan> {
    a.into_iter()
        .filter(|r| b.iter().any(|q| q.index == r.index))
        .collect()
}
