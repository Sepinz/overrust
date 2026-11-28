//! Optimisations that rest on Workshop behaviour we have not yet verified
//! in game. Each is off by default and enabled with
//! `--experimental <name>`. Each flag corresponds to a check in the
//! in-game verification mode (`verify/`); once that check passes on a
//! current game build, the optimisation can be enabled by default.

/// Switches for optimisations that depend on unverified assumptions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Experimental {
    /// Locals not live across a wait share variables across rules.
    /// Assumes no action runs another rule's actions synchronously.
    pub shared_temps: bool,
    /// Omit `= 0` initialisers of globals. Assumes globals start at 0.
    pub zero_init: bool,
    /// Rewrite constant vectors to `Up`/`Down`/`Left`/`Right`/`Forward`/
    /// `Backward`, and fold arithmetic through those constants. Assumes
    /// their documented values.
    pub named_vectors: bool,
    /// Rewrite `x[0]` to `First Of(x)`. Assumes both give 0 on empty arrays.
    pub first_of: bool,
    /// Fold `x / 0` and `x % 0` to 0.
    pub div_zero: bool,
    /// Fold out-of-range indexing of array literals to 0.
    pub oob_index: bool,
    /// Omit `End` of blocks that close at the end of a rule. Assumes the
    /// game closes them implicitly (OverPy relies on this).
    pub omit_end: bool,
    /// Write integer constants into format strings (`"{0} / 100"` instead
    /// of `"{0} / {1}", 100`). Assumes integers display without decimals.
    pub inline_format_numbers: bool,
}

/// `(flag name, verification check id, description)`.
pub const FLAGS: &[(&str, &str, &str)] = &[
    (
        "shared-temps",
        "A1",
        "share temporaries across rules (atomicity between waits)",
    ),
    (
        "zero-init",
        "A2",
        "omit zero initialisers of globals (globals start at 0)",
    ),
    (
        "named-vectors",
        "A3",
        "use Up/Left/... for constant vectors",
    ),
    ("first-of", "A4", "rewrite x[0] as First Of(x)"),
    ("div-zero", "A5", "fold division and modulo by zero to 0"),
    ("oob-index", "A6", "fold out-of-range literal indexing to 0"),
    (
        "omit-end",
        "A7",
        "omit End of blocks that close at the end of a rule",
    ),
    (
        "inline-format-numbers",
        "A8",
        "write integer constants into format strings",
    ),
];

impl Experimental {
    pub fn all() -> Self {
        Experimental {
            shared_temps: true,
            zero_init: true,
            named_vectors: true,
            first_of: true,
            div_zero: true,
            oob_index: true,
            omit_end: true,
            inline_format_numbers: true,
        }
    }

    /// Enables a flag by name (`all` enables every flag). Returns false for
    /// an unknown name.
    pub fn enable(&mut self, name: &str) -> bool {
        match name {
            "all" => *self = Self::all(),
            "shared-temps" => self.shared_temps = true,
            "zero-init" => self.zero_init = true,
            "named-vectors" => self.named_vectors = true,
            "first-of" => self.first_of = true,
            "div-zero" => self.div_zero = true,
            "oob-index" => self.oob_index = true,
            "omit-end" => self.omit_end = true,
            "inline-format-numbers" => self.inline_format_numbers = true,
            _ => return false,
        }
        true
    }

    /// Names of the enabled flags.
    pub fn enabled(&self) -> Vec<&'static str> {
        let on = [
            self.shared_temps,
            self.zero_init,
            self.named_vectors,
            self.first_of,
            self.div_zero,
            self.oob_index,
            self.omit_end,
            self.inline_format_numbers,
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
