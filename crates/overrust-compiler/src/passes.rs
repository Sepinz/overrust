//! The optimiser's default passes, by name: `--no-opt=<name>` turns one
//! off, and `overrust explain` reports what each one is worth.
//!
//! The experimental optimisations (`crate::experimental`) are passes too,
//! but they are off unless `--experimental` turns them on.
//!
//! `living-players` (O9) and `loop-builtins` (O6) became default passes in
//! v0.9 after the promotion audit (`docs/qualification/v0.9.0.md`). The
//! default `loop-builtins` is the conservative form: it does not assume a
//! global set by the first rule holds its array from the first tick (that
//! ordering, measured since in E9 and `s1-init-order`, is not promoted);
//! `--experimental loop-builtins` adds those loops.
//!
//! `long-strings` (A15) became a default pass in Phase II, after the game
//! kept custom strings of 128 characters (check A15, 2026-12-01).
//!
//! `const-tables` (B6) is listed here as the opt-out of its default under
//! `--goal size` alone. That default is prepared and not yet enabled for
//! release: it waits for the in-game load results
//! (`docs/qualification/phase2-B6-promotion.md`). Under every other goal it
//! stays `--experimental const-tables`.

/// One default pass.
pub struct Pass {
    pub name: &'static str,
    /// What it does, for `explain` and `--no-opt=help`.
    pub what: &'static str,
}

/// The default passes, in the order they run.
pub const PASSES: &[Pass] = &[
    Pass {
        name: "fold",
        what: "folds constants, simplifies expressions, splits `&&` conditions and drops code that can never run",
    },
    Pass {
        name: "long-strings",
        what: "fills custom strings to the documented 128 characters (not 125), moving a nested string back into its parent where the result keeps to 128 characters and 3 fields, as OverPy writes them (A15); it runs at the end of `fold`, so `--no-opt=fold` stops it too",
    },
    Pass {
        name: "inline-locals",
        what: "writes a local that is set once and read once where it is read, and drops its variable",
    },
    Pass {
        name: "living-players",
        what: "writes `Filtered Array(All Players(t), Is Alive / Is Dead / Is On Objective / Not Is On Objective / Hero Of == h)` as the built-in list, and `Count Of` such a list as the `Number Of` value (O9)",
    },
    Pass {
        name: "loop-builtins",
        what: "turns `For` loops that filter, map, count or test an array of known type into `Filtered Array`, `Mapped Array`, `Count Of` or `Is True For Any/All` (O6); not loops over a global known to be an array only from the first rule",
    },
    Pass {
        name: "hoist",
        what: "evaluates loop-invariant and repeated values once, into a temporary, when the goal says it pays",
    },
    Pass {
        name: "const-tables",
        what: "under `--goal size` only: sets each constant array written more than once in one global at the start, where that saves elements and the program keeps 16 global variables free (B6); under the other goals it is on only with `--experimental const-tables`",
    },
];

/// Which default passes run. All of them, unless turned off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Passes {
    /// Bit `i`: pass `PASSES[i]` is off.
    off: u8,
}

impl Passes {
    fn index(name: &str) -> Option<usize> {
        PASSES.iter().position(|p| p.name == name)
    }

    /// Turns the pass `name` off; false for an unknown name.
    pub fn disable(&mut self, name: &str) -> bool {
        match Self::index(name) {
            Some(i) => {
                self.off |= 1 << i;
                true
            }
            None => false,
        }
    }

    /// The same passes with `name` off as well.
    pub fn without(self, name: &str) -> Self {
        let mut p = self;
        p.disable(name);
        p
    }

    pub fn is_on(&self, name: &str) -> bool {
        Self::index(name).is_some_and(|i| self.off & (1 << i) == 0)
    }

    pub fn fold(&self) -> bool {
        self.is_on("fold")
    }

    pub fn inline_locals(&self) -> bool {
        self.is_on("inline-locals")
    }

    pub fn hoist(&self) -> bool {
        self.is_on("hoist")
    }

    pub fn living_players(&self) -> bool {
        self.is_on("living-players")
    }

    pub fn loop_builtins(&self) -> bool {
        self.is_on("loop-builtins")
    }

    pub fn long_strings(&self) -> bool {
        self.is_on("long-strings")
    }

    /// Whether `--no-opt=const-tables` was not given. This is only the
    /// opt-out: the pass runs by default under `--goal size` alone (see
    /// `crate::tables_on`).
    pub fn const_tables(&self) -> bool {
        self.is_on("const-tables")
    }

    /// The names of the passes that run.
    pub fn on(&self) -> Vec<&'static str> {
        PASSES
            .iter()
            .map(|p| p.name)
            .filter(|n| self.is_on(n))
            .collect()
    }

    /// The names of the passes turned off.
    pub fn off(&self) -> Vec<&'static str> {
        PASSES
            .iter()
            .map(|p| p.name)
            .filter(|n| !self.is_on(n))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_turn_off_by_name() {
        let mut p = Passes::default();
        assert_eq!(
            p.on(),
            [
                "fold",
                "long-strings",
                "inline-locals",
                "living-players",
                "loop-builtins",
                "hoist",
                "const-tables"
            ]
        );
        assert!(p.disable("hoist"));
        assert!(!p.disable("nope"));
        assert!(p.fold() && p.inline_locals() && !p.hoist());
        assert!(p.living_players() && p.loop_builtins() && p.long_strings());
        assert!(!p.without("long-strings").long_strings());
        assert_eq!(p.without("fold").off(), ["fold", "hoist"]);
        assert!(p.const_tables() && !p.without("const-tables").const_tables());
        assert_eq!(p.off(), ["hoist"]);
        assert!(p.disable("living-players") && p.disable("loop-builtins"));
        assert!(!p.living_players() && !p.loop_builtins());
    }
}
