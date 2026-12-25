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
//! A repeat where a rule, action or condition involved is disabled is a
//! warning (W0513), but for the two forms the game was seen with (sitting
//! 2026-12-21, the same build; pastes e00a-w0513-sub and e00b-w0513-set):
//! a subroutine's disabled rule before its enabled one imports, so nothing
//! is said, and a setting repeated in a disabled action after an action of
//! the same rule is refused, so it is E0507.
//!
//! The check reads Workshop IR, so it is the same for every front end:
//! OverRust source is checked as compiled, Workshop text as read and as
//! compiled, OverPy as its front end lowered it and as compiled.

use crate::analysis::Allow;
use overrust_syntax::{Diagnostic, Diagnostics, Severity, Span};
use overrust_workshop::check::{
    DISABLED_REPEAT, NAME_CLASH, Seen, SettingRef, SettingRepeat, SubroutineRepeat,
    repeated_settings, setting_refs, subroutines_defined_twice,
};
use overrust_workshop::ir::{Program, Reading, Rule, Src};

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
/// silenced in a rule they cover, W0513 too. Returns whether an error was
/// reported.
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
    // Warnings are said once, as read: names do not change in compiling,
    // and what is disabled is not compiled.
    let warn = stage != Stage::Compiled;
    for r in subroutines_defined_twice(rules) {
        let places = [rules[r.again].origin, Some(rule_at(r.again))];
        let said = match r.seen {
            Seen::Refused => true,
            Seen::Imported => false,
            Seen::Untried => warn && !at.allowed(allows, DISABLED_REPEAT, &places),
        };
        if said {
            diags.push(at.subroutine(&r));
        }
    }
    for r in repeated_settings(&setting_refs(prog, rules, reading)) {
        if r.seen == Seen::Refused {
            diags.push(at.setting(&r));
            continue;
        }
        let code = if r.same { DISABLED_REPEAT } else { NAME_CLASH };
        let places = [rules[r.again.rule].origin, Some(at.place(&r.again))];
        if warn && !at.allowed(allows, code, &places) {
            diags.push(if r.same {
                at.setting(&r)
            } else {
                at.name_clash(&r)
            });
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
    /// E0506 for a subroutine that rule `again` defines after rule
    /// `first`; W0513 when `again` is disabled.
    fn subroutine(&self, r: &SubroutineRepeat) -> Diagnostic {
        let (first, again) = (r.first, r.again);
        let name = self
            .prog
            .subroutine_names
            .get(usize::from(r.sub.0))
            .and_then(Option::as_deref)
            .map_or_else(|| format!("#{}", r.sub.0), str::to_string);
        let message = format!(
            "subroutine `{name}` is defined by more than one rule: \"{}\" and \"{}\"",
            self.rules[first].name, self.rules[again].name
        );
        let at = (self.rule_at)(again);
        let mut d = if r.seen == Seen::Refused {
            Diagnostic::error("E0506", message, at).with_help(format!(
                "the game refuses the text at import (\"{SUBROUTINE_REFUSAL}\", seen 2026-12-17): keep one rule for the subroutine"
            ))
        } else {
            self.unmeasured(
                Diagnostic::warning(DISABLED_REPEAT, message, at),
                SUBROUTINE_REFUSAL,
                "imported a disabled rule followed by the enabled one (seen 2026-12-21)",
                "keep one rule for the subroutine, or delete the disabled one",
            )
        }
        .with_label("defined again here");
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
        let fix = match self.stage {
            Stage::Source => {
                "read the setting at one place into a global variable, `global s: Number = workshop_setting_integer(..);`, and read the variable everywhere else"
            }
            _ => {
                "read the setting at one place into a global variable, and read the variable everywhere else"
            }
        };
        let at = self.place(&r.again);
        let mut d = if r.seen == Seen::Refused {
            let seen = if r.again.kind.enabled() {
                "seen 2026-12-17"
            } else {
                "seen 2026-12-21 of a disabled action: disabling it is not enough"
            };
            self.pair(Diagnostic::error("E0507", message, at), r, "written")
                .with_help(format!(
                    "the game refuses the text at import (\"{SETTING_REFUSAL}\", {seen})"
                ))
                .with_help(fix)
        } else {
            let d = self.pair(
                Diagnostic::warning(DISABLED_REPEAT, message, at),
                r,
                "written",
            );
            self.unmeasured(
                d,
                SETTING_REFUSAL,
                "refused an action followed by a disabled action of the same rule (seen 2026-12-21)",
                fix,
            )
        };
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

    /// W0513's notes: what was seen (of enabled places, and `disabled` of
    /// one form with a disabled place), and that this was not; then `fix`.
    fn unmeasured(&self, d: Diagnostic, refusal: &str, disabled: &str, fix: &str) -> Diagnostic {
        let d = d
            .with_note(format!(
                "the game refused this at import when both places were enabled (\"{refusal}\", seen 2026-12-17), and {disabled}; this form, with a disabled place, was never tried: the game may refuse the text"
            ))
            .with_help(fix);
        if self.stage == Stage::Source {
            d.with_help("or `#[allow(W0513)]` on the rule, if it is meant")
        } else {
            d
        }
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

    /// Whether an `#[allow(code)]` covers one of `at` (a rule or a
    /// statement).
    fn allowed(&self, allows: &[Allow], code: &str, at: &[Option<Span>]) -> bool {
        allows.iter().any(|&(sp, c)| {
            c == code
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
