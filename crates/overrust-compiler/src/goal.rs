//! Optimisation goals: what the optimiser may trade elements for.
//!
//! OverRust keeps three measures apart:
//!
//! * **elements**: the static count the Workshop editor limits (32,768).
//!   Computed by the cost model, `overrust_workshop::count`.
//! * **simulated work**: actions run and values evaluated per second in the
//!   simulator's model world (`overrust_workshop::sim`). Deterministic and
//!   repeatable, but a model: it ranks code by how often it runs, it does
//!   not predict the server's load.
//! * **server load**: what the game reports (`Server Load Average`), to be
//!   measured by the runtime calibration mode (`verify/runtime/`). No
//!   decision is based on it until it is measured.
//!
//! Most optimisations improve elements and work together and run under
//! every goal. Some trade one for the other: outlining saves elements and
//! adds a subroutine call each time the moved code runs. A goal sets the
//! exchange rate between the two, in elements per simulated action per
//! second: how many elements an optimisation may spend to save one action
//! a second, or must save to justify adding one.

/// What the optimiser balances. Parsed from `--goal`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Goal {
    /// Fewest elements: work is free.
    Size,
    /// Elements, but not at a large cost in work (the default).
    #[default]
    Balanced,
    /// Least work: only trades that cost no work per second.
    Speed,
    /// An explicit exchange rate, in elements per action per second.
    Rate(f64),
}

/// Rate of [`Goal::Balanced`]. Chosen before measurement: an outlined
/// sequence called four times a second must save at least one element.
/// To be replaced by the server-load calibration.
pub const BALANCED_RATE: f64 = 0.25;

/// Rate of [`Goal::Speed`]: large enough that no element saving pays for
/// an added action per second, finite so that zero work times it is zero.
pub const SPEED_RATE: f64 = 1e9;

impl Goal {
    /// Elements one simulated action per second is worth.
    pub fn rate(self) -> f64 {
        match self {
            Goal::Size => 0.0,
            Goal::Balanced => BALANCED_RATE,
            Goal::Speed => SPEED_RATE,
            Goal::Rate(r) => r,
        }
    }

    pub fn parse(s: &str) -> Option<Goal> {
        Some(match s {
            "size" => Goal::Size,
            "balanced" => Goal::Balanced,
            "speed" => Goal::Speed,
            _ => Goal::Rate(
                s.parse::<f64>()
                    .ok()
                    .filter(|r| *r >= 0.0 && r.is_finite())?,
            ),
        })
    }

    pub fn name(self) -> String {
        match self {
            Goal::Size => "size".into(),
            Goal::Balanced => "balanced".into(),
            Goal::Speed => "speed".into(),
            Goal::Rate(r) => format!("{r} elements per action per second"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goals_parse_and_order_by_rate() {
        assert_eq!(Goal::parse("size"), Some(Goal::Size));
        assert_eq!(Goal::parse("0.5"), Some(Goal::Rate(0.5)));
        assert_eq!(Goal::parse("-1"), None);
        assert_eq!(Goal::parse("fast"), None);
        assert!(Goal::Size.rate() < Goal::Balanced.rate());
        assert!(Goal::Balanced.rate() < Goal::Speed.rate());
        assert_eq!(0.0 * Goal::Speed.rate(), 0.0);
    }
}
