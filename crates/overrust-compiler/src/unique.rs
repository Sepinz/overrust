//! What the game wants written once, checked before a program is given
//! out: each subroutine defined by one rule (E0506), and each Workshop
//! setting (kind, category and name) written at one place (E0507). The
//! game refused a text that broke either at import (sitting 2026-12-17,
//! game 2.26.0.1 - 156318.1; ledger entries `import.subroutine-unique` and
//! `import.setting-unique`). Two different settings whose names are alike
//! ignoring case and spacing are a warning (W0512): the game's message
//! says such names are refused, but five settings of different kinds
//! named alike imported on 2026-12-05 (`import.setting-name-unique`).
//!
//! The check reads Workshop IR, so it is the same for every front end:
//! OverRust source is checked as compiled, Workshop text as read and as
//! compiled, OverPy as its front end lowered it and as compiled.

use crate::analysis::Allow;
use overrust_syntax::{Diagnostic, Diagnostics, Severity, Span};
use overrust_workshop::check::{
    NAME_CLASH, SettingRef, SettingRepeat, repeated_settings, setting_refs,
    subroutines_defined_twice,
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
/// drops). `allows` are the `#[allow]`s of OverRust source: W0512 is
/// silenced in a rule they cover. Returns whether an error was reported.
pub(crate) fn check(
    prog: &Program,
    rules: &[Rule],
    reading: Option<&Reading>,
    stage: Stage,
    allows: &[Allow],
    diags: &mut Diagnostics,
) -> bool {
    let errors = |d: &Diagnostics| {
        d.list
            .iter()
            .filter(|x| x.severity == Severity::Error)
            .count()
    };
    let before = errors(diags);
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
        if r.same {
            diags.push(at.setting(&r));
        } else if stage != Stage::Compiled && !at.allowed(allows, &r.again) {
            // Names do not change in compiling: said once, as read.
            diags.push(at.name_clash(&r));
        }
    }
    errors(diags) > before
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

    /// E0507 for a setting (its kind, category and name) written again.
    fn setting(&self, r: &SettingRepeat) -> Diagnostic {
        let message = format!(
            "Workshop setting \"{}\" is written at more than one place",
            r.again.name
        );
        let mut d = self
            .pair(Diagnostic::error("E0507", message, self.place(&r.again)), r, "written")
            .with_help(format!(
                "the game refuses the text at import (\"{SETTING_REFUSAL}\", seen 2026-12-17)"
            ))
            .with_help(match self.stage {
                Stage::Source => "read the setting at one place into a global variable, `global s: Number = workshop_setting_integer(..);`, and read the variable everywhere else",
                _ => "read the setting at one place into a global variable, and read the variable everywhere else",
            });
        for (span, call) in inlined_at(self.prog, r.again.src) {
            d = d.with_secondary(span, call);
        }
        if self.stage == Stage::Compiled {
            d = d.with_note(BY_COMPILER);
        }
        d
    }

    /// W0512 for another setting named like an earlier one.
    fn name_clash(&self, r: &SettingRepeat) -> Diagnostic {
        let message = if r.first.name == r.again.name {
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
        let mut d = self
            .pair(Diagnostic::warning(NAME_CLASH, message, self.place(&r.again)), r, "named")
            .with_note(format!(
                "the game's message on refusing a text (2026-12-17) suggests it may be refused: \"{SETTING_REFUSAL}\"; but five settings of different kinds all named \"p1\" imported on 2026-12-05, and settings of one kind named alike but for case or spacing were never tried"
            ))
            .with_help("give each setting a name of its own");
        if self.stage == Stage::Source {
            d = d.with_help("or `#[allow(W0512)]` on the rule, if the names are meant");
        }
        d
    }

    /// `d` at `r.again`, labelled with its rule, and the first place.
    fn pair(&self, d: Diagnostic, r: &SettingRepeat, said: &str) -> Diagnostic {
        let again = self.place(&r.again);
        let d = d.with_label(format!("in rule \"{}\"", self.rules[r.again.rule].name));
        let first = self.place(&r.first);
        let rule = &self.rules[r.first.rule].name;
        if first != Span::DUMMY && first != again {
            d.with_secondary(first, format!("first {said} here, in rule \"{rule}\""))
        } else {
            d.with_note(format!("first {said} in rule \"{rule}\""))
        }
    }

    /// Whether an `#[allow(W0512)]` covers the place (its rule or the
    /// statement).
    fn allowed(&self, allows: &[Allow], r: &SettingRef) -> bool {
        let at = [self.rules[r.rule].origin, Some(self.place(r))];
        allows.iter().any(|&(sp, code)| {
            code == NAME_CLASH
                && at
                    .iter()
                    .flatten()
                    .any(|o| *o != Span::DUMMY && sp.lo <= o.lo && o.lo < sp.hi)
        })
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
