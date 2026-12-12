//! Clipping: the caps that end a run before its last tick.
//!
//! The simulator stops a run at the first tick that passes one of its
//! caps (an action cap, a work budget, a call depth, memory bounds). The
//! figures of such a run cover only the ticks that ran, up to and
//! including the clipped one, and a tick that hit a cap did less than the
//! program asked for. Two builds of one program that both clip at the
//! same tick can report identical work (the cap's own figure) whatever
//! their real difference. A [`Clip`] says so, so that reports flag the
//! run and comparisons can refuse it. It is reporting only: it changes no
//! behaviour and no value.

use super::{Config, MAX_ARRAY_LEN, MAX_CALL_DEPTH, MAX_EFFECTS, Stop};

/// A cap that can end a run early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    /// More than `Config::max_actions_per_tick` actions in one tick
    /// (`sched.action-cap`, Assumed).
    ActionCap,
    /// More work in one tick than `Config::tick_budget`
    /// (`sched.tick-budget`, provisional, not fitted).
    TickBudget,
    /// Subroutine calls nested more than `MAX_CALL_DEPTH` deep.
    CallDepth,
    /// A variable grew past `MAX_ARRAY_LEN` elements (the simulator's
    /// memory bound, not the game's).
    ArrayLen,
    /// More than `MAX_EFFECTS` things done to the game (the simulator's
    /// memory bound, not the game's).
    Effects,
}

impl Cap {
    /// Every cap, in the order reports list them.
    pub const ALL: [Cap; 5] = [
        Cap::ActionCap,
        Cap::TickBudget,
        Cap::CallDepth,
        Cap::ArrayLen,
        Cap::Effects,
    ];

    /// The cap's name in reports: the fidelity id for the two scheduling
    /// caps, `sim.*` for the simulator's own bounds.
    pub fn id(self) -> &'static str {
        match self {
            Cap::ActionCap => "sched.action-cap",
            Cap::TickBudget => "sched.tick-budget",
            Cap::CallDepth => "sim.call-depth",
            Cap::ArrayLen => "sim.array-len",
            Cap::Effects => "sim.effects",
        }
    }

    /// The cap's limit under `cfg`, in its own unit (`None`: no limit set).
    pub fn limit(self, cfg: &Config) -> Option<f64> {
        match self {
            Cap::ActionCap => Some(cfg.max_actions_per_tick as f64),
            Cap::TickBudget => cfg.tick_budget,
            Cap::CallDepth => Some(MAX_CALL_DEPTH as f64),
            Cap::ArrayLen => Some(MAX_ARRAY_LEN as f64),
            Cap::Effects => Some(MAX_EFFECTS as f64),
        }
    }

    /// What the limit counts.
    pub fn unit(self) -> &'static str {
        match self {
            Cap::ActionCap => "actions in a tick",
            Cap::TickBudget => "work units in a tick",
            Cap::CallDepth => "nested subroutine calls",
            Cap::ArrayLen => "array elements",
            Cap::Effects => "actions on the game",
        }
    }

    /// The `Stop` this cap ends a run with, in `tick`.
    pub(crate) fn stop(self, tick: u32) -> Stop {
        match self {
            Cap::ActionCap => Stop::ActionLimit { tick },
            Cap::TickBudget => Stop::WorkLimit { tick },
            Cap::CallDepth => Stop::CallDepth { tick },
            Cap::ArrayLen | Cap::Effects => Stop::ResourceLimit { tick },
        }
    }
}

/// A run cut short by a cap: which one, and in which tick. A run stops at
/// its first clipped tick, so it clips one tick at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    pub cap: Cap,
    /// The tick that passed the cap: the run's last.
    pub tick: u32,
}

impl Clip {
    /// Ticks the run covers, the clipped one included.
    pub fn ticks_run(&self) -> u32 {
        self.tick + 1
    }
}

/// What clipping did to a run, for reports: per cap, the ticks clipped
/// (0 or 1 for one run; sums over runs), and the first tick clipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clipped {
    /// Ticks clipped, by cap, in [`Cap::ALL`] order.
    pub by_cap: [u32; 5],
    /// The first tick that was clipped (`None`: none was).
    pub first_tick: Option<u32>,
}

impl Clipped {
    /// The clipping of one run.
    pub fn of(clip: Option<Clip>) -> Clipped {
        let mut c = Clipped::default();
        if let Some(k) = clip {
            c.by_cap[Cap::ALL.iter().position(|&x| x == k.cap).unwrap_or(0)] = 1;
            c.first_tick = Some(k.tick);
        }
        c
    }

    /// Ticks clipped, over all caps.
    pub fn ticks(&self) -> u32 {
        self.by_cap.iter().sum()
    }

    pub fn is_clipped(&self) -> bool {
        self.ticks() > 0
    }

    /// The caps that clipped, with their counts.
    pub fn caps(&self) -> impl Iterator<Item = (Cap, u32)> + '_ {
        Cap::ALL
            .iter()
            .zip(self.by_cap)
            .filter(|(_, n)| *n > 0)
            .map(|(&c, n)| (c, n))
    }
}
