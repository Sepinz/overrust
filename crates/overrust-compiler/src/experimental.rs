//! Optimisations that rest on Workshop behaviour we have not yet verified
//! in game. Each is off by default and enabled with
//! `--experimental <name>`. Each flag corresponds to a check in the
//! in-game verification mode (`verify/`); once that check passes on a
//! current game build, the optimisation can be enabled by default.

/// Switches for optimisations that depend on unverified assumptions.
///
/// Promoted to defaults after passing in game (2026-11-28): zero
/// initialisers (A2), named vectors (A3), `First Of` (A4), division by
/// zero (A5), out-of-range indexing (A6), numbers in format strings (A8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Experimental {
    /// Locals not live across a wait share variables across rules.
    /// Assumes no action runs another rule's actions synchronously.
    pub shared_temps: bool,
}

/// `(flag name, verification check id, description)`.
pub const FLAGS: &[(&str, &str, &str)] = &[(
    "shared-temps",
    "A1",
    "share temporaries across rules (atomicity between waits)",
)];

impl Experimental {
    pub fn all() -> Self {
        Experimental { shared_temps: true }
    }

    /// Enables a flag by name (`all` enables every flag). Returns false for
    /// an unknown name.
    pub fn enable(&mut self, name: &str) -> bool {
        match name {
            "all" => *self = Self::all(),
            "shared-temps" => self.shared_temps = true,
            _ => return false,
        }
        true
    }

    /// Names of the enabled flags.
    pub fn enabled(&self) -> Vec<&'static str> {
        let on = [self.shared_temps];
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
