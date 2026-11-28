//! Optimisations that rest on Workshop behaviour we have not yet verified
//! in game. Each is off by default and enabled with
//! `--experimental <name>`. Each flag corresponds to a check in the
//! in-game verification mode (`verify/`); once that check passes on a
//! current game build, the optimisation can be enabled by default.

/// Switches for optimisations that depend on unverified assumptions.
///
/// Every optimisation added so far has passed its check in game
/// (2026-11-28) and is on by default: shared temporaries (A1), zero
/// initialisers (A2), named vectors (A3), `First Of` (A4), division by
/// zero (A5), out-of-range indexing (A6), omitted `End`s (A7), numbers in
/// format strings (A8). New unverified optimisations get a field here, an
/// entry in [`FLAGS`] and a check in `verify/`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Experimental {}

/// `(flag name, verification check id, description)`.
pub const FLAGS: &[(&str, &str, &str)] = &[];

impl Experimental {
    pub fn all() -> Self {
        Experimental {}
    }

    /// Enables a flag by name (`all` enables every flag). Returns false for
    /// an unknown name.
    pub fn enable(&mut self, name: &str) -> bool {
        match name {
            "all" => *self = Self::all(),
            _ => return false,
        }
        true
    }

    /// Names of the enabled flags.
    pub fn enabled(&self) -> Vec<&'static str> {
        Vec::new()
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
