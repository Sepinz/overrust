//! Where the chains that reach each subroutine start: the events of the
//! rules they begin in, as `ROOT_*` bits. The third level of calls is
//! allowed only for what a sitting read there, from the events it read it
//! from (`Kinds::deep_ok`, `Kinds::player_rooted`).
//!
//! A subroutine is entered only by `Call Subroutine` or `Start Rule` (the
//! catalog's only actions that take one, `catalog/actions.def`), from a
//! rule or from another subroutine: std's glue, the `_left` copies of
//! functions that run when a player leaves and every other generated
//! caller enter it so too. A chain of calls takes the event of the rule it
//! begins in, and passes it down every call.
//!
//! A `Start Rule`, from any event, gives its target an unverified root
//! (`ROOT_OTHER`), which goes down every call from there: the sitting of
//! 2026-12-17 read the third level through `Call Subroutine` chains only.
//! It did not test how a start counts toward the depth, nor what `Event
//! Player` or `Last Created Entity` is in a subroutine reached through one
//! (the re-reviews of 9f7bde61 and 156345f0). So no G11 lift reaches
//! anything a start reaches. A call or start whose target is not a plain
//! name may enter any subroutine: every one then has an unverified root.
//! So has every subroutine of a test's build (`Program::mode_rules`): the
//! test's own rules are set aside while the mode is optimised and may call
//! any of its subroutines.

use overrust_catalog::catalog;
use overrust_workshop::ir::{EventHeader, Rule};

/// The events of the rules a chain of calls starts at, as bits: what the
/// third level was read from. G11a to G11c read `Event Player` there from
/// `Ongoing - Each Player` callers, G9 from a `Player Took Damage` rule;
/// G11d read `Last Created Entity` there from an `Ongoing - Global` rule
/// (`pastes/g11-depth3.ow`, rules "G11 caller" and "row 4: G11").
pub(super) const ROOT_EACH: u8 = 1;
pub(super) const ROOT_DAMAGE: u8 = 2;
pub(super) const ROOT_GLOBAL: u8 = 4;
pub(super) const ROOT_OTHER: u8 = 8;
/// The roots a third-level `Event Player` read is known from.
pub(super) const PLAYER_ROOTS: u8 = ROOT_EACH | ROOT_DAMAGE;
/// The roots a third-level `Last Created Entity` is known from.
pub(super) const ENTITY_ROOTS: u8 = ROOT_GLOBAL;

/// The roots of every subroutine: `direct`, the bits of the rules that
/// name each, spread along `entries` (the subroutines each subroutine
/// calls) to a fixed point. `open`: something may enter any
/// subroutine (see the module docs).
pub(super) fn finish(mut roots: Vec<u8>, entries: &[Vec<usize>], open: bool) -> Vec<u8> {
    if open {
        for x in &mut roots {
            *x |= ROOT_OTHER;
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for (i, next) in entries.iter().enumerate() {
            for &j in next {
                if roots[i] & !roots[j] != 0 {
                    roots[j] |= roots[i];
                    changed = true;
                }
            }
        }
    }
    roots
}

/// Marks the subroutines a `Start Rule` names as reached from an event no
/// sitting read through a start (see the module docs).
pub(super) fn started(roots: &mut [u8], starts: &[usize]) {
    for &j in starts {
        if let Some(x) = roots.get_mut(j) {
            *x |= ROOT_OTHER;
        }
    }
}

/// The `ROOT_*` bit of a rule that is not a subroutine's.
pub(super) fn root_of(r: &Rule) -> u8 {
    let ident = match &r.event {
        EventHeader::Global(e) | EventHeader::Player { event: e, .. } => catalog().event(*e).ident,
        EventHeader::Subroutine(_) => return ROOT_OTHER,
    };
    match ident {
        "ongoing_each_player" => ROOT_EACH,
        "player_took_damage" => ROOT_DAMAGE,
        "ongoing_global" => ROOT_GLOBAL,
        _ => ROOT_OTHER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::kinds::Kinds;
    use overrust_syntax::Diagnostics;
    use overrust_workshop::ir::Program;

    fn program(text: &str) -> Program {
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        p
    }

    const TEXT: &str = "subroutines { 0: s1 1: s2 2: s3 }\n\
        rule(\"g\") { event { Ongoing - Global; } actions { Call Subroutine(s1); } }\n\
        rule(\"s1\") { event { Subroutine; s1; } actions { Start Rule(s2, Do Nothing); } }\n\
        rule(\"s2\") { event { Subroutine; s2; } actions { Wait(1, Ignore Condition); } }\n\
        rule(\"e\") { event { Ongoing - Each Player; All; All; } actions { Start Rule(s3, Do Nothing); } }\n\
        rule(\"s3\") { event { Subroutine; s3; } actions { Wait(1, Ignore Condition); } }\n";

    #[test]
    fn a_start_gives_an_unverified_root_from_any_event() {
        assert_eq!(
            Kinds::of(&program(TEXT)).roots(),
            [ROOT_GLOBAL, ROOT_OTHER, ROOT_OTHER]
        );
    }

    #[test]
    fn a_tests_build_may_enter_any_subroutine() {
        let mut p = program(TEXT);
        p.mode_rules = Some(p.rules.len());
        assert!(Kinds::of(&p).roots().iter().all(|&r| r & ROOT_OTHER != 0));
    }
}
