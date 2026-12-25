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
//! `dead-temp`, `copy-coalesce` and `tmp-forward` (Phase III, M3) run at
//! every goal since 2026-12-23, and `short-numbers` since 2026-12-24; they
//! were `--goal size`'s alone before.
//!
//! `filter-split` and `de-morgan` (Phase III, M3) run in one goal each,
//! named: like the other rewrites of one goal (`--goal size`'s `Skip If`,
//! inlining and outlining), they are not chosen by the exchange rate, so
//! `--goal 0` and `--goal 1e9` run neither. The one exception is the
//! fallback of a program over the element limit, optimised for size
//! (W0502), which runs `de-morgan` (see `optimize_within_limit`).

use crate::goal::Goal;

/// One default pass.
pub struct Pass {
    pub name: &'static str,
    /// What it does, for `explain` and `--no-opt=help`.
    pub what: &'static str,
    /// The goal it runs in, by name (a number given to `--goal` is none of
    /// them); `None`: every goal.
    pub goal: Option<Goal>,
}

/// The default passes, in the order they run.
pub const PASSES: &[Pass] = &[
    Pass {
        name: "fold",
        what: "folds constants, simplifies expressions, splits `&&` conditions and drops code that can never run",
        goal: None,
    },
    Pass {
        name: "long-strings",
        what: "fills custom strings to the documented 128 characters (not 125), moving a nested string back into its parent where the result keeps to 128 characters and 3 fields, as OverPy writes them (A15); it runs at the end of `fold`, so `--no-opt=fold` stops it too",
        goal: None,
    },
    Pass {
        name: "dead-temp",
        what: "drops the assignments of a local that is never read (the id `let _ = top(..)` keeps), and an `If` they leave empty",
        goal: None,
    },
    Pass {
        name: "copy-coalesce",
        what: "a local read once, to be copied to a declared variable (`line = top(..)`), is written as that variable, and the copy goes",
        goal: None,
    },
    Pass {
        name: "inline-locals",
        what: "writes a local that is set once and read once where it is read, and drops its variable",
        goal: None,
    },
    Pass {
        name: "living-players",
        what: "writes `Filtered Array(All Players(t), Is Alive / Is Dead / Is On Objective / Not Is On Objective / Hero Of == h)` as the built-in list, and `Count Of` such a list as the `Number Of` value (O9)",
        goal: None,
    },
    Pass {
        name: "loop-builtins",
        what: "turns `For` loops that filter, map, count or test an array of known type into `Filtered Array`, `Mapped Array`, `Count Of` or `Is True For Any/All` (O6); not loops over a global known to be an array only from the first rule",
        goal: None,
    },
    Pass {
        name: "filter-split",
        what: "under `--goal speed`: filters by the first operand of an `&&` predicate first, `Filtered Array(Filtered Array(X, A), B)` for `Filtered Array(X, A && B)` and `Is True For Any` alike, so `B` is evaluated only for the elements `A` keeps",
        goal: Some(Goal::Speed),
    },
    Pass {
        name: "de-morgan",
        what: "under `--goal size` (and in the size fallback of a program over the element limit, W0502): writes a rule condition `!(a || b)` as one condition per operand",
        goal: Some(Goal::Size),
    },
    Pass {
        name: "hoist",
        what: "evaluates loop-invariant and repeated values once, into a temporary, when the goal says it pays",
        goal: None,
    },
    Pass {
        name: "tmp-forward",
        what: "`t = E` followed by the one read of the temporary `t` (as hoisting leaves `_tmp0 = Attacker; _hoist3 = _tmp0`) writes `E` there, when `t` is dead after it",
        goal: None,
    },
    Pass {
        name: "short-numbers",
        what: "writes a 0 or 1 as `False` or `True`, one element less, where the game was seen to read it as the number: `Wait(True)`, `Vector(x, False, z)`, an array index, the step of a `For` over numbers; turn it off for text that is easier to read",
        goal: None,
    },
];

/// Which default passes run. All of them, unless turned off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Passes {
    /// Bit `i`: pass `PASSES[i]` is off.
    off: u16,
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

    pub fn filter_split(&self) -> bool {
        self.is_on("filter-split")
    }

    pub fn de_morgan(&self) -> bool {
        self.is_on("de-morgan")
    }

    pub fn short_numbers(&self) -> bool {
        self.is_on("short-numbers")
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
                "dead-temp",
                "copy-coalesce",
                "inline-locals",
                "living-players",
                "loop-builtins",
                "filter-split",
                "de-morgan",
                "hoist",
                "tmp-forward",
                "short-numbers"
            ]
        );
        assert!(p.disable("hoist"));
        assert!(!p.disable("nope"));
        assert!(p.fold() && p.inline_locals() && !p.hoist());
        assert!(p.living_players() && p.loop_builtins() && p.long_strings());
        assert!(!p.without("long-strings").long_strings());
        assert_eq!(p.without("fold").off(), ["fold", "hoist"]);
        assert_eq!(p.off(), ["hoist"]);
        assert!(p.disable("living-players") && p.disable("loop-builtins"));
        assert!(!p.living_players() && !p.loop_builtins());
        assert!(p.filter_split() && p.de_morgan());
        assert!(!p.without("filter-split").filter_split());
        assert!(!p.without("de-morgan").de_morgan());
        assert!(p.short_numbers() && !p.without("short-numbers").short_numbers());
    }
}
