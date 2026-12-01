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
    /// Order the operands of pure Bool `And`/`Or` chains cheapest first (v0.9).
    pub operand_order: bool,
    /// Move hero, team and slot conditions of `Each Player` rules into the event filter (v0.9).
    pub event_filter: bool,
    /// Turn `Each Player` rules that use no player value into one global rule, where proved (v0.9).
    pub global_rules: bool,
    /// Turn `For` loops that filter, map, count or search an array into the array values (v0.9).
    pub loop_builtins: bool,
    /// Drop repeated identical status, scaling and acceleration actions, where proved (v0.9).
    pub no_churn: bool,
    /// Drop re-evaluation of HUD, effect and text arguments that are constant (v0.9).
    pub reevaluation: bool,
    /// Write `Filtered Array(All Players(t), Is Alive(..))` as `All Living Players(t)` (v0.9).
    pub living_players: bool,
    /// Disable Inspector recording in modes that never enable it (v0.9).
    pub inspector_off: bool,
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
    (
        "operand-order",
        "A21, load O2",
        "order the operands of pure Bool `And`/`Or` chains cheapest first, by a static estimate",
    ),
    (
        "event-filter",
        "A22, load O3",
        "move hero, team and slot conditions of `Each Player` rules into the event filter",
    ),
    (
        "global-rules",
        "A23, load O4",
        "turn `Each Player` rules that use no player value into one global rule (no case proved yet: a no-op)",
    ),
    (
        "loop-builtins",
        "A27, load O6",
        "turn `For` loops that filter, map, count or search an array into the array values",
    ),
    (
        "no-churn",
        "A24, load O7",
        "drop repeated identical status, scaling and acceleration actions, where proved",
    ),
    (
        "reevaluation",
        "A25, load O8",
        "drop re-evaluation of HUD, effect and text arguments that are constant",
    ),
    (
        "living-players",
        "A26, load O9",
        "write `Filtered Array(All Players(t), Is Alive(..))` as `All Living Players(t)`, and the dead, on-objective and hero forms",
    ),
    (
        "inspector-off",
        "load O10",
        "disable Inspector recording in modes that never enable it",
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
    (
        "operand-order",
        "Behaviour is unchanged whatever the game does (only Bool operands that draw no random value move). The order comes from a static estimate, not a measured price, and the saving assumes the game stops evaluating `And` at a false operand and `Or` at a true one inside values as well as rule conditions (A21); not yet seen on the game's own load reading (load experiment O2).",
    ),
    (
        "event-filter",
        "Applied only to `Ongoing - Each Player` rules that cannot be running when a player changes hero, team or slot (no wait or loop) and never read their own conditions, so whether a filter stops a running rule does not matter. Assumes a player who comes to match the filter starts the rule as the condition turning true would (A22), and that the filter is cheaper than the condition (load experiment O3).",
    ),
    (
        "global-rules",
        "Does nothing yet: no case was found where the compiler can prove that one global run does what one run per player did at the same moments (players joining later rerun the rule; with no players it would not run at all; when the first player is present is part of A23). See docs/optimisation.md.",
    ),
    (
        "loop-builtins",
        "Same behaviour, proved by the compiler and checked by the simulator, for the simple filter, map, count and any/all loops over an array of known type only. Values that can be Null (players, ids) are not appended, so the one game behaviour assumed, that appending Null adds an element as `Mapped Array` keeps one (A27), matters only for a Null read out of an array. The saving assumes the game's array values cost less per element than a loop's actions, which is not yet measured (load experiment O6).",
    ),
    (
        "no-churn",
        "Drops only an immediate repeat (same tick, nothing but variable assignments in between) of `Start Scaling`, `Start Facing` or a `Start Forcing` state action with the same arguments; each was checked in game (A24, promotion audit). `Start Accelerating` (stacks in game) and `Set Status` (not reproducible) are left alone. Assumes skipping the repeat saves load (load experiment O7 measured re-issue on later ticks, not this). Destroy-then-create of HUDs and effects is not rewritten.",
    ),
    (
        "reevaluation",
        "Drops from a creation's re-evaluation option only the parts whose arguments are literal constants (never a player list such as `All Players`). Assumes a constant argument shows the same whether or not it is re-evaluated (A25), that each option part covers the parameters OverRust takes it to (sim/reeval.rs), and that re-evaluation costs load (load experiment O8).",
    ),
    (
        "living-players",
        "Assumes the built-in lists (living, dead, on objective, not on objective, on a hero) give the same players in the same order as the filter (A26), and that the built-in value is cheaper (load experiment O9).",
    ),
    (
        "inspector-off",
        "Changes nothing the players see; left out of programs that log to the Inspector or switch its recording, and of test builds. The in-game help says it reduces load, which is not yet seen on the game's own reading (load experiment O10).",
    ),
];

impl Experimental {
    pub fn all() -> Self {
        let mut x = Experimental::default();
        for (name, _, _) in FLAGS {
            x.set(name, true);
        }
        x
    }

    /// The switch for the flag `name`, in the order of [`FLAGS`].
    fn field(&mut self, name: &str) -> Option<&mut bool> {
        Some(match name {
            "outline" => &mut self.outline,
            "condition-order" => &mut self.condition_order,
            "long-strings" => &mut self.long_strings,
            "f32-fold" => &mut self.f32_fold,
            "operand-order" => &mut self.operand_order,
            "event-filter" => &mut self.event_filter,
            "global-rules" => &mut self.global_rules,
            "loop-builtins" => &mut self.loop_builtins,
            "no-churn" => &mut self.no_churn,
            "reevaluation" => &mut self.reevaluation,
            "living-players" => &mut self.living_players,
            "inspector-off" => &mut self.inspector_off,
            _ => return None,
        })
    }

    fn set(&mut self, name: &str, on: bool) -> bool {
        match self.field(name) {
            Some(f) => {
                *f = on;
                true
            }
            None => false,
        }
    }

    /// Enables a flag by name (`all` enables every flag). Returns false for
    /// an unknown name.
    pub fn enable(&mut self, name: &str) -> bool {
        if name == "all" {
            *self = Self::all();
            return true;
        }
        self.set(name, true)
    }

    /// Disables a flag by name. Returns false for an unknown name.
    pub fn disable(&mut self, name: &str) -> bool {
        self.set(name, false)
    }

    /// Exactly the flag `name` (which must be a name of [`FLAGS`]).
    pub fn only(name: &str) -> Self {
        let mut x = Experimental::default();
        assert!(x.enable(name), "unknown experimental flag {name}");
        x
    }

    /// Names of the enabled flags.
    pub fn enabled(&self) -> Vec<&'static str> {
        let on = [
            self.outline,
            self.condition_order,
            self.long_strings,
            self.f32_fold,
            self.operand_order,
            self.event_filter,
            self.global_rules,
            self.loop_builtins,
            self.no_churn,
            self.reevaluation,
            self.living_players,
            self.inspector_off,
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
        // `enabled` lists the fields in the order of FLAGS.
        let names: Vec<_> = FLAGS.iter().map(|f| f.0).collect();
        assert_eq!(Experimental::all().enabled(), names);
    }
}
