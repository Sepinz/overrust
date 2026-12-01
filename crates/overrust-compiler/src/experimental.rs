//! Optimisations that rest on Workshop behaviour we have not yet verified
//! in game. Each is off by default and enabled with
//! `--experimental <name>`. Each flag corresponds to a check in the
//! in-game verification mode (`verify/`); once that check passes on a
//! current game build, the optimisation can be enabled by default.

/// Switches for optimisations that depend on unverified assumptions.
///
/// Promoted to defaults after passing in game: shared temporaries (A1),
/// zero initialisers (A2), named vectors (A3), `First Of` (A4), division by
/// zero (A5), out-of-range indexing (A6), omitted `End`s (A7), numbers in
/// format strings (A8), all on 2026-11-28; `Is Dead` for `!Is Alive` (A9)
/// and counting player lists with the `Number Of` values (A12) on
/// 2026-11-29. A new unverified optimisation gets a field here, an entry in
/// [`FLAGS`] and a check in `verify/`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Experimental {
    /// Move action sequences that repeat into generated subroutines.
    /// Its game assumption (a subroutine sees the calling rule's event
    /// values, A10) passed in game on 2026-11-29; it stays a choice because
    /// it trades server work (one `Call Subroutine` per run) for elements.
    pub outline: bool,
    /// Order rule conditions by their profiled cost and how often each is
    /// false. Behaviour is unchanged; the saving assumes the game stops at
    /// the first false condition.
    pub condition_order: bool,
    /// Write custom strings up to the documented 128 characters instead of
    /// 125, merging nested strings back into their parent (A15).
    pub long_strings: bool,
    /// Fold number arithmetic whose result is exact in 32-bit precision
    /// only (A16).
    pub f32_fold: bool,
}

/// `(flag name, verification check id, description)`.
pub const FLAGS: &[(&str, &str, &str)] = &[
    (
        "outline",
        "A10",
        "move repeated action sequences into subroutines",
    ),
    (
        "condition-order",
        "S12",
        "order rule conditions cheapest-and-most-often-false first",
    ),
    (
        "long-strings",
        "A15",
        "fill custom strings to 128 characters, as OverPy does",
    ),
    (
        "f32-fold",
        "A16",
        "fold number arithmetic that is exact in 32-bit precision",
    ),
];

/// `(flag name, what is not yet known)`, in the order of [`FLAGS`]: why
/// the flag is not a default. Shown by `--experimental help`.
pub const LIMITS: &[(&str, &str)] = &[
    (
        "outline",
        "Behaviour is verified (A10), but each run of an outlined sequence \
         adds a Call Subroutine, and the server cost of a call is not yet \
         measured: the price used (0.25 elements per call per second) is an \
         estimate. It may raise server load in rules that run often.",
    ),
    (
        "condition-order",
        "Behaviour is unchanged whatever the game does; only the saving is \
         uncertain. It assumes the game stops checking a rule's conditions \
         at the first false one, which the first server-load run (S12, \
         2026-11-29) could not distinguish from noise.",
    ),
    (
        "long-strings",
        "The Workshop is documented to take 128 characters in a custom \
         string, and OverPy writes 128, but OverRust has not yet seen the \
         game accept one (A15). Without it, strings stop at 125 characters.",
    ),
    (
        "f32-fold",
        "Check I2 shows the game computes in 32-bit precision, but from \
         displayed text. A16 compares a folded 0.5 / 0.7 with the game's own \
         result. Without it, OverRust folds only results that are the same \
         in 32- and 64-bit precision.",
    ),
];

impl Experimental {
    pub fn all() -> Self {
        Experimental {
            outline: true,
            condition_order: true,
            long_strings: true,
            f32_fold: true,
        }
    }

    /// Enables a flag by name (`all` enables every flag). Returns false for
    /// an unknown name.
    pub fn enable(&mut self, name: &str) -> bool {
        match name {
            "all" => *self = Self::all(),
            "outline" => self.outline = true,
            "condition-order" => self.condition_order = true,
            "long-strings" => self.long_strings = true,
            "f32-fold" => self.f32_fold = true,
            _ => return false,
        }
        true
    }

    /// Disables a flag by name. Returns false for an unknown name.
    pub fn disable(&mut self, name: &str) -> bool {
        match name {
            "outline" => self.outline = false,
            "condition-order" => self.condition_order = false,
            "long-strings" => self.long_strings = false,
            "f32-fold" => self.f32_fold = false,
            _ => return false,
        }
        true
    }

    /// Names of the enabled flags.
    pub fn enabled(&self) -> Vec<&'static str> {
        let on = [
            self.outline,
            self.condition_order,
            self.long_strings,
            self.f32_fold,
        ];
        FLAGS
            .iter()
            .zip(on)
            .filter(|(_, on)| *on)
            .map(|((n, _, _), _)| *n)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flag_has_its_limits_documented() {
        let names: Vec<_> = FLAGS.iter().map(|f| f.0).collect();
        let limits: Vec<_> = LIMITS.iter().map(|l| l.0).collect();
        assert_eq!(names, limits);
    }

    #[test]
    fn every_flag_name_round_trips() {
        for (name, _, _) in FLAGS {
            let mut x = Experimental::default();
            assert!(x.enable(name), "{name}");
            assert_eq!(x.enabled(), vec![*name]);
        }
        let mut x = Experimental::default();
        assert!(!x.enable("bogus"));
        assert!(x.enable("all"));
        assert_eq!(x.enabled().len(), FLAGS.len());
    }
}
