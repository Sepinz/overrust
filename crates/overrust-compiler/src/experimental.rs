//! Optimisations that rest on Workshop behaviour we have not yet verified
//! in game. Each is off by default and enabled with
//! `--experimental <name>`. Each flag corresponds to a check in the
//! in-game verification mode (`verify/`); once that check passes on a
//! current game build, the optimisation can be enabled by default.

/// Switches for optimisations that depend on unverified assumptions.
///
/// Promoted to defaults after passing in game (2026-11-28): shared
/// temporaries (A1), zero initialisers (A2), named vectors (A3), `First Of`
/// (A4), division by zero (A5), out-of-range indexing (A6), omitted `End`s
/// (A7), numbers in format strings (A8). A new unverified optimisation gets
/// a field here, an entry in [`FLAGS`] and a check in `verify/`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Experimental {
    /// Rewrite `Not(Is Alive(p))` to `Is Dead(p)` and back. Assumes they
    /// agree for every player, null included.
    pub is_dead: bool,
    /// Move action sequences that repeat into generated subroutines.
    /// Assumes a subroutine sees the calling rule's event values.
    pub outline: bool,
    /// Order rule conditions by their profiled cost and how often each is
    /// false. Behaviour is unchanged; the saving assumes the game stops at
    /// the first false condition.
    pub condition_order: bool,
    /// Rewrite `Count Of(All Players(t))` as `Number Of Players(t)`, and
    /// the same for living and dead players and `Players On Hero`.
    /// Assumes the counts agree (OverPy's optimiser makes this rewrite).
    pub player_counts: bool,
}

/// `(flag name, verification check id, description)`.
pub const FLAGS: &[(&str, &str, &str)] = &[
    ("is-dead", "A9", "rewrite Not(Is Alive(p)) as Is Dead(p)"),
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
        "player-counts",
        "A12",
        "count player lists with the Number Of values",
    ),
];

impl Experimental {
    pub fn all() -> Self {
        Experimental {
            is_dead: true,
            outline: true,
            condition_order: true,
            player_counts: true,
        }
    }

    /// Enables a flag by name (`all` enables every flag). Returns false for
    /// an unknown name.
    pub fn enable(&mut self, name: &str) -> bool {
        match name {
            "all" => *self = Self::all(),
            "is-dead" => self.is_dead = true,
            "outline" => self.outline = true,
            "condition-order" => self.condition_order = true,
            "player-counts" => self.player_counts = true,
            _ => return false,
        }
        true
    }

    /// Names of the enabled flags.
    pub fn enabled(&self) -> Vec<&'static str> {
        let on = [
            self.is_dead,
            self.outline,
            self.condition_order,
            self.player_counts,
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
