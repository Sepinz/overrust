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
/// 2026-11-29; `living-players` (O9) and the conservative
/// `loop-builtins` (O6) after the v0.9 promotion audit on 2026-12-01
/// (now default passes in `crate::passes`; their flags stay accepted);
/// `long-strings` (A15, passed on 2026-12-01) in Phase II, likewise.
/// A new unverified optimisation gets a field here, an entry in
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
    /// 125, merging nested strings back into their parent (A15). A
    /// default pass since Phase II; the flag turns it back on after
    /// `--no-opt=long-strings`.
    pub long_strings: bool,
    /// Fold number arithmetic whose result is exact in 32-bit precision
    /// only (A16).
    pub f32_fold: bool,
    /// Order the operands of pure Bool `And`/`Or` chains cheapest first (v0.9).
    pub operand_order: bool,
    /// Move hero, team and slot conditions of `Each Player` rules into the event filter (v0.9).
    pub event_filter: bool,
    /// The full `loop-builtins` (O6): also loops over a global known to be
    /// an array only from the first rule. The conservative form is a
    /// default pass (`crate::passes`) since the v0.9 promotion audit.
    pub loop_builtins: bool,
    /// Drop repeated identical scaling, facing and forcing actions, where
    /// proved (v0.9). Never `Start Accelerating` or `Set Status`.
    pub no_churn: bool,
    /// Drop re-evaluation of HUD, effect and text arguments that are constant (v0.9).
    pub reevaluation: bool,
    /// `living-players` (O9), a default pass (`crate::passes`) since the
    /// v0.9 promotion audit; the flag turns it on after
    /// `--no-opt=living-players`.
    pub living_players: bool,
    /// Disable Inspector recording in modes that never enable it (v0.9).
    pub inspector_off: bool,
    /// Keep the fields of every struct-typed global and player variable in
    /// one array variable, as `#[packed]` does (Phase II A5); locals stay
    /// one variable per field.
    pub packed_structs: bool,
    /// Set each constant array written more than once in one global, at
    /// the start of the globals' initialisation, and read it there, where
    /// that saves elements (Phase II B6).
    pub const_tables: bool,
    /// Write the numbers 0 and 1 as `False`/`True` where a parameter is
    /// typed Number: one element less each (size study P1 prototype).
    pub const_forms: bool,
    /// Write a constant array of plain strings as one text split at run
    /// time (size study P1 prototype).
    pub pack_strings: bool,
    /// Write an `If` of one action as `Skip If` (size study P1 prototype).
    pub skip_if: bool,
    /// Write a subroutine called from one place in place of its call
    /// (M3-a, opportunity O6); `--goal size` runs it.
    pub inline_subs: bool,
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
        "default since Phase II (`--no-opt=long-strings` turns it off); the flag only turns it back on",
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
        "loop-builtins",
        "A27, load O6",
        "default since v0.9 in a conservative form (`--no-opt=loop-builtins` turns it off); the flag adds loops over a global known to be an array only from the first rule",
    ),
    (
        "no-churn",
        "A24, load O7",
        "drop same-tick repeats of identical scaling, facing and forcing actions, where proved (never `Start Accelerating` or `Set Status`)",
    ),
    (
        "reevaluation",
        "A25, load O8",
        "drop re-evaluation of HUD, effect and text arguments that are constant",
    ),
    (
        "living-players",
        "A26, load O9",
        "default since v0.9 (`--no-opt=living-players` turns it off); the flag only turns it back on",
    ),
    (
        "inspector-off",
        "load O10",
        "disable Inspector recording in modes that never enable it",
    ),
    (
        "packed-structs",
        "arrays R6, R7",
        "keep the fields of every struct-typed global and player variable in one array variable, as `#[packed]` does",
    ),
    (
        "const-tables",
        "T1 to T7",
        "set each constant array written more than once in one global at the start, where that saves elements",
    ),
    (
        "const-forms",
        "size study P1",
        "write 0 and 1 as False and True where a parameter is typed Number (one element less each); `--goal size` runs its slot context",
    ),
    (
        "pack-strings",
        "size study P1",
        "write a constant array of plain strings as one text split at run time (not run by `--goal size`: Q-P1)",
    ),
    (
        "skip-if",
        "size study P1",
        "write an `If` of one action as `Skip If` with the count `True` (one element less); `--goal size` runs it",
    ),
    (
        "inline-subs",
        "A10, Q3, G3, G5, G8",
        "write a subroutine that has one `Call Subroutine` (and no `Start Rule`) in place of the call; `--goal size` runs it",
    ),
];

/// Flags that were retired and are still accepted, so that scripts keep
/// working: `(flag name, what to tell the user)`. Enabling one does
/// nothing; the command line warns ([`deprecation`]).
pub const RETIRED: &[(&str, &str)] = &[(
    "global-rules",
    "it did nothing (no case could be proved safe, see docs/optimisation.md) and has been removed; drop it from the command line",
)];

/// The warning for a retired flag, `None` for any other name.
pub fn deprecation(name: &str) -> Option<String> {
    RETIRED
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(n, why)| format!("`--experimental {n}` is deprecated: {why}"))
}

/// `(flag name, what is not yet known)`, in the order of [`FLAGS`]: why
/// the flag is not a default. Shown by `--experimental help`.
pub const LIMITS: &[(&str, &str)] = &[
    (
        "outline",
        "Behaviour is verified (A10), and `--goal size` runs it by default \
         (calls are free there). Each run of an outlined sequence adds a \
         Call Subroutine, and the server cost of a call is not yet \
         measured: the price used under other goals (0.25 elements per \
         call per second) is an estimate. It may raise server load in \
         rules that run often.",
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
        "A default since Phase II: the game pasted two custom strings of \
         exactly 128 characters, one plain and one ending in a `{0}` field, \
         and kept every character (A15, 2026-12-01). The flag only turns \
         the pass back on after `--no-opt=long-strings`; without the pass, \
         strings stop at 125 characters.",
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
        "loop-builtins",
        "The pass itself is a default since the v0.9 promotion audit (checked in game shape by shape; 2000 generated typed programs). What stays experimental is one case: a loop over a global that is known to hold an array only because the first rule sets it. That rests on the first rule running before any other rule in the first tick: global rules run in list order (E9), and the global rules' first pass runs before any player is present, so before any player rule (`s1-init-order`, 2026-12-07). Both are measured, but the case has not been promoted; without this flag such loops stay loops. The load saving was measured on a synthetic loop (load experiment O6), not on real modes.",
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
        "A default since the v0.9 promotion audit: the built-in lists and counts matched the filters in game in Skirmish, Control, Escort and Deathmatch (A26 and promo-o9). The flag only turns the pass back on after `--no-opt=living-players`. The load saving was measured on a synthetic loop (load experiment O9), not on real modes.",
    ),
    (
        "inspector-off",
        "Changes nothing the players see; left out of programs that log to the Inspector or switch its recording, and of test builds. The in-game help says it reduces load, which is not yet seen on the game's own reading (load experiment O10).",
    ),
    (
        "packed-structs",
        "A language choice more than an optimisation: one array variable per struct variable instead of one per field (fewer variables), with every field read a `Value In Array` and every field write a `Set Variable At Index` (more elements). Whole copies are one action; `==` stays field by field (comparing arrays is not measured). Every packed variable is written whole before use, so writes stay in range; reading one before its first write (a rule running before the initialisation) rests on arrays R6, which passed in game on 2026-12-10. The server cost of indexed reads and writes is not measured (load sitting 2, S7b). Locals are not packed by the flag (they share variables anyway, and a packed local live across a recursive call is an array, which A3 does not save: E0464); `#[packed]` packs them too.",
    ),
    (
        "const-tables",
        "Rests on the globals' initialisation rule running before every other rule in the first tick, which every `global x = ...` initialiser already assumes and which was measured (E9, `s1-init-order`, 2026-12-07). T1 to T7 passed in game on 2026-12-10 (verify/const-tables.ovr). The in-game load A/B of the same day did not show the tables neutral, so the flag stays off by default (docs/qualification/phase2-B6.md). Each read of a table is a `Global Variable` instead of the array written out; the server cost of that read against building the array is not measured.",
    ),
    (
        "const-forms",
        "A prototype of the size study (P1). Writes a 0 or 1 argument of a parameter the catalog types Number as `False` or `True` (OverPy writes `Vector(10, False, 20)` and `Wait(True)`), in every such slot but the ones listed below. Only some slots were read in game with a True or False in them (2026-12-12 and 2026-12-13, `num.bool-argument`; the list is `read_slots::READ`: `Wait(True)`, `Skip(True)`, `Skip If(c, True)`, the y of `Vector` as False, `Random Integer(False, True)`, the index of `Value In Array` and of `Set`/`Modify Global Variable At Index`, `Create HUD Text`'s sort order True, `String Slice` and `Array Slice` by three pairs, `Absolute Value`, `Round To Integer(True)`, `Set Match Time(True)`, `Set Move Speed`, `Players In Slot`), and `--goal size` rewrites only those, with only those values. The flag also writes the rest, which nobody read, so it stays off by default. Never an ordered comparison or a `For` bound (a False does not order as 0, F1q, F1r), nor a `[literal]` value (Workshop settings). Slots the flag leaves alone: `Set Player Score` (F4i not read), `Min`, `Max`, `Chase`, the effect actions, `Players Within Radius`, `Is In View Angle`, `Wait Until`, and the oracle-drawn `Ammo` family. The other contexts (`OVERRUST_CONST_FORMS`, study only) are not sound.",
    ),
    (
        "pack-strings",
        "An array of plain literal strings becomes one text split on `0` when the program runs (the encoding of `compressed`, whose characters passed in game, K1 to K16), in pieces of at most 128 characters, and only where that is smaller by the cost model. The strings must be non-empty and use only letters, the digits 1 to 9, spaces and the 26 measured marks. The pieces of `String Split` equalled the literals, letter case, double spaces and spaces at either end included (F2, 2026-12-12: `text.split-literal`). `--goal size` does not run it: whether the game's profanity masking changes the value of a split piece, or sees a word formed across the 0 that joins the pieces, is not read (Q-P1), and the load of splitting at every evaluation is not measured either. The flag packs everything that qualifies.",
    ),
    (
        "skip-if",
        "`If(c) A End` becomes `Skip If(!c, True)` when `A` is one plain action, in a rule with no counted jump of its own, and the condition negates without a `Not`: `!x`, `==`/`!=`, `Is Alive`/`Is Dead` (`Is Alive == !Is Dead` held in every row read: F5a, Q15) and `<`/`>=` between two numbers by what they are (a number literal or a value the catalog types Number; `>` and `<=` are not a read pair). One element less per `If` not at the end of its rule. `--goal size` runs it by default. The count `True` was read in game (F1e). `OVERRUST_SKIP_IF=ordered` (study only) flips every ordered comparison, which is not sound.",
    ),
    (
        "inline-subs",
        "A subroutine with one `Call Subroutine` and no other reference (no `Start Rule`) is written in place of the call, before outlining. A call runs the body in the caller's thread with its event values (A10, G3, G7, G9), so it runs the same in place but for what refers to the subroutine: `Abort` returns to the caller (Q3) and is rewritten (into the branches it ends; one in a loop keeps the subroutine); `Loop`, `Loop If`, a bare `Else`, condition actions and a `Wait` that is not `Ignore Condition` (G5 read one level), recursion, event values the caller's event does not give (G8 refuses them in global rules), a `Last ...` value that would cross the call (other than the kinds G1 and G6 lifted) keep it, and so does a `Skip`, a `Skip If` or a bare `Else` in the caller or the body: a counted jump keeps its actions exactly as written. A caller near the rule size limit (W0503) keeps the call. Off under the other goals. Under `--goal size` on the corpus it saves 1,015 elements (0.18%) and changes the output of 29 of 48 programs, and the subroutines it frees are what outlining uses; against the size goal without it, 15 programs do less work over 300 s and 7 more (at most 0.52%, `overrust cost`).",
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
            "loop-builtins" => &mut self.loop_builtins,
            "no-churn" => &mut self.no_churn,
            "reevaluation" => &mut self.reevaluation,
            "living-players" => &mut self.living_players,
            "inspector-off" => &mut self.inspector_off,
            "packed-structs" => &mut self.packed_structs,
            "const-tables" => &mut self.const_tables,
            "const-forms" => &mut self.const_forms,
            "pack-strings" => &mut self.pack_strings,
            "skip-if" => &mut self.skip_if,
            "inline-subs" => &mut self.inline_subs,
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
    /// an unknown name. A retired flag ([`RETIRED`]) is accepted and does
    /// nothing.
    pub fn enable(&mut self, name: &str) -> bool {
        // A retired flag is accepted and does nothing.
        if RETIRED.iter().any(|(n, _)| *n == name) {
            return true;
        }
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

    /// The flags with the default passes that were flags folded in:
    /// `long-strings` runs if its pass is on or its flag is given.
    pub fn with_passes(self, passes: crate::passes::Passes) -> Self {
        Experimental {
            long_strings: self.long_strings || passes.long_strings(),
            ..self
        }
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
            self.loop_builtins,
            self.no_churn,
            self.reevaluation,
            self.living_players,
            self.inspector_off,
            self.packed_structs,
            self.const_tables,
            self.const_forms,
            self.pack_strings,
            self.skip_if,
            self.inline_subs,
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
        // A retired flag is accepted, changes nothing and is not listed.
        assert!(x.enable("global-rules"));
        assert!(x.enabled().is_empty());
        assert!(deprecation("global-rules").unwrap().contains("deprecated"));
        assert!(deprecation("outline").is_none());
        assert!(!FLAGS.iter().any(|f| RETIRED.iter().any(|r| r.0 == f.0)));
        assert!(x.enable("all"));
        assert_eq!(x.enabled().len(), FLAGS.len());
        // `enabled` lists the fields in the order of FLAGS.
        let names: Vec<_> = FLAGS.iter().map(|f| f.0).collect();
        assert_eq!(Experimental::all().enabled(), names);
    }
}
