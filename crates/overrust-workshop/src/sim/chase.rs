//! Chasing variables: `Chase Global/Player Variable At Rate/Over Time`
//! move a variable towards a destination on every tick, until stopped or
//! chased again.
//!
//! The model: at a rate, the value moves `rate × TICK` per tick towards
//! the destination (along the straight line, for vectors); over time, it
//! moves linearly from its value when the chase began to reach the
//! destination when the duration ends. With the `Destination and ...`
//! reevaluation the destination and rate (or duration) are evaluated
//! again each tick; with `None`, once. When the chase updates within a
//! tick, relative to the rules, is not measured: here, before them.

use super::value::Value;
use super::{Sim, TICK};
use crate::ir::ExprId;

/// The part of a tick by which a chase over time may fall short of its
/// duration and still have arrived: far more than the rounding of any
/// duration under half an hour, far less than what a tick shows.
const ARRIVAL_SLACK: f64 = 0.01;

#[derive(Clone, Debug)]
pub(crate) struct Chase {
    /// The player whose variable is chased, or None for a global.
    pub player: Option<Value>,
    pub var: u16,
    pub dest: ExprId,
    /// The rate (per second) or duration (seconds) argument.
    pub speed: ExprId,
    pub over_time: bool,
    /// Re-evaluate the destination and speed every tick.
    pub reevaluate: bool,
    /// Event player of the rule that started the chase.
    pub ev: Option<u8>,
    /// Evaluated destination and speed, when not re-evaluated.
    pub fixed: Option<(Value, f64)>,
    /// Over time: the value and tick the chase began with.
    pub from: Value,
    pub start: u32,
    /// The rule that started it, whose re-evaluations these are.
    pub rule: usize,
}

impl Chase {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        player: Option<Value>,
        var: u16,
        dest: ExprId,
        speed: ExprId,
        over_time: bool,
        reevaluate: bool,
        ev: Option<u8>,
    ) -> Chase {
        Chase {
            player,
            var,
            dest,
            speed,
            over_time,
            reevaluate,
            ev,
            fixed: None,
            from: Value::ZERO,
            start: 0,
            rule: 0,
        }
    }

    fn same_target(&self, o: &Chase) -> bool {
        self.var == o.var
            && match (&self.player, &o.player) {
                (None, None) => true,
                (Some(a), Some(b)) => a.same(b),
                _ => false,
            }
    }
}

impl<'p, const OBS: bool> Sim<'p, OBS>
where
    Self: super::debug::Hooks,
{
    fn chased(&self, c: &Chase) -> Value {
        match &c.player {
            Some(p) => self.player_var(p, c.var),
            None => self.global(c.var),
        }
    }

    fn set_chased(&mut self, c: &Chase, v: Value) {
        match &c.player {
            Some(p) => self.set_player_var(p, c.var, v),
            None => self.set_global(c.var, v),
        }
    }

    /// Starts a chase, replacing any chase of the same variable.
    pub(crate) fn start_chase(&mut self, mut c: Chase) {
        self.chases.retain(|o| !o.same_target(&c));
        c.from = self.chased(&c);
        c.start = self.tick;
        c.rule = self.current;
        if !c.reevaluate {
            // The action evaluates its arguments once, after this, as its
            // values: this copy is quiet and leaves the random state as it
            // found it, so it neither counts twice nor draws twice.
            let saved = (self.rng, self.quiet, self.evaluated);
            self.quiet = true;
            let d = self.eval(c.dest, c.ev);
            let s = self.eval(c.speed, c.ev).to_num();
            (self.rng, self.quiet, self.evaluated) = saved;
            c.fixed = Some((d, s));
        }
        self.chases.push(c);
    }

    /// Stops the chases of a variable (of every player in `player`).
    pub(crate) fn stop_chase(&mut self, player: Option<&Value>, var: u16) {
        let players: Vec<Value> = match player {
            Some(Value::Array(ps)) => ps.as_ref().clone(),
            Some(p) => vec![p.clone()],
            None => Vec::new(),
        };
        self.chases.retain(|c| {
            c.var != var
                || match (&c.player, player) {
                    (None, None) => false,
                    (Some(p), Some(_)) => !players.iter().any(|q| q.same(p)),
                    _ => true,
                }
        });
    }

    /// Moves every chased variable one tick on.
    pub(crate) fn step_chases(&mut self) {
        let chases = std::mem::take(&mut self.chases);
        let mut keep = Vec::with_capacity(chases.len());
        for c in chases {
            self.rely(super::fidelity::CHASE_STEP.dep());
            let (dest, speed) = match &c.fixed {
                Some((d, s)) => (d.clone(), *s),
                None => {
                    // Evaluated for what the chase does, counted apart as
                    // the starting rule's re-evaluation (`work.rs`).
                    // Surcharges inside count in their own classes.
                    let before = self.evaluated;
                    let saved = self.current;
                    self.current = c.rule;
                    self.rely(super::fidelity::CHASE_REEVAL.dep());
                    self.apart = true;
                    let d = self.eval(c.dest, c.ev);
                    let s = self.eval(c.speed, c.ev).to_num();
                    self.apart = false;
                    self.count_class(super::work::Class::Reevaluation, self.evaluated - before);
                    self.current = saved;
                    (d, s)
                }
            };
            let cur = self.chased(&c);
            let next = if c.over_time {
                // Stepped from the tick after the start, so one tick has
                // passed at the first step, as for a chase at a rate.
                let elapsed = f64::from(self.tick.saturating_sub(c.start)) * TICK;
                // A duration is a 32-bit number, so one of whole ticks can
                // be a hair longer than the ticks are: that is the end too.
                let t = if elapsed + TICK * ARRIVAL_SLACK >= speed {
                    1.0
                } else {
                    elapsed / speed
                };
                self.lerp(&c.from, &dest, t)
            } else {
                self.towards(&cur, &dest, speed.max(0.0) * TICK)
            };
            self.set_chased(&c, next);
            keep.push(c);
        }
        // Chases started while stepping (none: rules do not run here).
        keep.append(&mut self.chases);
        self.chases = keep;
    }

    fn lerp(&mut self, a: &Value, b: &Value, t: f64) -> Value {
        if matches!(a, Value::Vector(_)) || matches!(b, Value::Vector(_)) {
            let (x, y) = (self.as_vec(a), self.as_vec(b));
            return Value::vector([0, 1, 2].map(|k| x[k] + (y[k] - x[k]) * t));
        }
        let (x, y) = (a.to_num(), b.to_num());
        Value::num(x + (y - x) * t)
    }

    fn towards(&mut self, a: &Value, b: &Value, step: f64) -> Value {
        if matches!(a, Value::Vector(_)) || matches!(b, Value::Vector(_)) {
            let (x, y) = (self.as_vec(a), self.as_vec(b));
            let d = [y[0] - x[0], y[1] - x[1], y[2] - x[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if len <= step || len == 0.0 {
                return Value::vector(y);
            }
            let f = step / len;
            return Value::vector([0, 1, 2].map(|k| x[k] + d[k] * f));
        }
        let (x, y) = (a.to_num(), b.to_num());
        Value::num(if (y - x).abs() <= step {
            y
        } else {
            x + step * (y - x).signum()
        })
    }
}
