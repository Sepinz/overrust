//! What the game wants written once, checked before a program is given
//! out: each subroutine defined by one rule (E0506), and each Workshop
//! setting written at one place, under a name no other setting has
//! ignoring case and spacing (E0507). The game refuses a text that breaks
//! either at import (sitting 2026-12-17, game 2.26.0.1 - 156318.1; ledger
//! entries `import.subroutine-unique` and `import.setting-unique`).
//!
//! The check reads Workshop IR, so it is the same for every front end:
//! OverRust source is checked as compiled, Workshop text as read and as
//! compiled, OverPy as its front end lowered it and as compiled.

use overrust_syntax::{Diagnostic, Diagnostics, Span};
use overrust_workshop::check::{
    SettingRef, SettingRepeat, repeated_settings, setting_refs, subroutines_defined_twice,
};
use overrust_workshop::ir::{Program, Reading, Rule, Src, SubIdx};

/// The game's words when it refuses a subroutine defined twice.
const SUBROUTINE_REFUSAL: &str = "Multiple rules define the same subroutine";
/// The game's words when it refuses a setting written twice.
const SETTING_REFUSAL: &str = "Each Workshop Setting may only be referenced once and must have a unique Name (ignoring case and spacing)";

/// What is checked, which says what a repeat means.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Stage {
    /// OverRust source, as compiled.
    Source,
    /// Workshop text or OverPy, as read (before any pass).
    Read,
    /// Workshop text or OverPy, as compiled, when it was clean as read:
    /// a repeat is the compiler's own.
    Compiled,
}

/// Reports what `rules` of `prog` write more than once. `reading` is the
/// reading of a program read from text (its rule heads and what the IR
/// drops). Returns whether anything was reported.
pub(crate) fn check(
    prog: &Program,
    rules: &[Rule],
    reading: Option<&Reading>,
    stage: Stage,
    diags: &mut Diagnostics,
) -> bool {
    let before = diags.list.len();
    let rule_at = |i: usize| -> Span {
        rules[i]
            .origin
            .or_else(|| reading.and_then(|r| r.rules.get(i)).and_then(|r| r.at))
            .unwrap_or(Span::DUMMY)
    };
    let at = Places {
        prog,
        rules,
        rule_at: &rule_at,
        stage,
    };
    for (sub, first, again) in subroutines_defined_twice(rules) {
        diags.push(at.subroutine(sub, first, again));
    }
    for r in repeated_settings(&setting_refs(prog, rules, reading)) {
        diags.push(at.setting(&r));
    }
    diags.list.len() > before
}

/// What a report needs to say where things are.
struct Places<'a> {
    prog: &'a Program,
    rules: &'a [Rule],
    rule_at: &'a dyn Fn(usize) -> Span,
    stage: Stage,
}

impl Places<'_> {
    /// E0506 for the subroutine `sub` that rule `again` defines after rule
    /// `first`.
    fn subroutine(&self, sub: SubIdx, first: usize, again: usize) -> Diagnostic {
        let name = self
            .prog
            .subroutine_names
            .get(usize::from(sub.0))
            .and_then(Option::as_deref)
            .map_or_else(|| format!("#{}", sub.0), str::to_string);
        let mut d = Diagnostic::error(
            "E0506",
            format!(
                "subroutine `{name}` is defined by more than one rule: \"{}\" and \"{}\"",
                self.rules[first].name, self.rules[again].name
            ),
            (self.rule_at)(again),
        )
        .with_label("defined again here")
        .with_help(format!(
            "the game refuses the text at import (\"{SUBROUTINE_REFUSAL}\", seen 2026-12-17): keep one rule for the subroutine"
        ));
        let at = (self.rule_at)(first);
        if at != Span::DUMMY && at != (self.rule_at)(again) {
            d = d.with_secondary(at, "first defined here");
        }
        if self.stage == Stage::Compiled {
            d = d.with_note(BY_COMPILER);
        }
        d
    }

    /// E0507 for a setting written again.
    fn setting(&self, r: &SettingRepeat) -> Diagnostic {
        let message = if r.same {
            format!(
                "Workshop setting \"{}\" is written at more than one place",
                r.again.name
            )
        } else if r.first.name == r.again.name {
            format!(
                "two different Workshop settings are named \"{}\"",
                r.again.name
            )
        } else {
            format!(
                "Workshop settings \"{}\" and \"{}\" have the same name, ignoring case and spacing",
                r.first.name, r.again.name
            )
        };
        let again = self.place(&r.again);
        let mut d = Diagnostic::error("E0507", message, again)
            .with_label(format!("in rule \"{}\"", self.rules[r.again.rule].name));
        let first = self.place(&r.first);
        let said = if r.same { "written" } else { "named" };
        let rule = &self.rules[r.first.rule].name;
        d = if first != Span::DUMMY && first != again {
            d.with_secondary(first, format!("first {said} here, in rule \"{rule}\""))
        } else {
            d.with_note(format!("first {said} in rule \"{rule}\""))
        };
        d = d
            .with_help(format!(
                "the game refuses the text at import (\"{SETTING_REFUSAL}\", seen 2026-12-17)"
            ))
            .with_help(match (r.same, self.stage) {
                (false, _) => "give each setting a name of its own",
                (true, Stage::Source) => "read the setting at one place into a global variable, `global s: Number = workshop_setting_integer(..);`, and read the variable everywhere else",
                (true, _) => "read the setting at one place into a global variable, and read the variable everywhere else",
            });
        for (span, call) in inlined_at(self.prog, r.again.src) {
            d = d.with_secondary(span, call);
        }
        if self.stage == Stage::Compiled {
            d = d.with_note(BY_COMPILER);
        }
        d
    }

    /// Where a place is: its statement, or its rule for a condition.
    fn place(&self, r: &SettingRef) -> Span {
        self.prog
            .origin_of(r.src)
            .map(|o| o.span)
            .filter(|s| *s != Span::DUMMY)
            .unwrap_or_else(|| (self.rule_at)(r.rule))
    }
}

const BY_COMPILER: &str =
    "the program as read writes it once: an optimisation repeated it. Please report it";

/// The calls a statement was inlined through, innermost first.
fn inlined_at(prog: &Program, src: Src) -> Vec<(Span, String)> {
    let mut out = Vec::new();
    let mut at = prog.origin_of(src).map(|o| o.parent);
    while let Some(p) = at {
        let Some(o) = prog.origin_of(p) else { break };
        out.push((o.span, "inlined from here".to_string()));
        if out.len() >= 8 {
            break;
        }
        at = Some(o.parent);
    }
    out
}
