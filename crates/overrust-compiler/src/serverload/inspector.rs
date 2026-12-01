//! O10: `Disable Inspector Recording` at the start of a mode that never
//! enables it (`--experimental inspector-off`).
//!
//! The Inspector is an editor tool: what it records is not part of the
//! game. The action goes first in the first rule when that rule is an
//! enabled `Ongoing - Global` rule with no conditions, no `Loop` (which
//! would run it again) and no counted jumps (a `Skip`, whose layout must
//! not move); otherwise a new first rule holds it.
//!
//! Left alone: a program that mentions `Enable Inspector Recording`
//! (it wants the recording), `Disable Inspector Recording` (it already
//! decides), or `Log To Inspector` (with recording off its logs may be
//! lost: not measured), and a program whose new rule would take it over
//! the element limit. Test builds never get it (see `lib.rs`); debug builds
//! do, since debug info must not change the output.
//!
//! The simulator does not count either recording action as an effect
//! (`sim/exec.rs`), as they change nothing in the game.

use overrust_catalog::{ActionId, catalog};
use overrust_workshop::count::{ELEMENT_LIMIT, count};
use overrust_workshop::ir::{EventHeader, Program, Rule, Src, Stmt};

/// Name of the rule the pass adds when no existing rule can take the action.
pub const RULE_NAME: &str = "OverRust: disable Inspector recording";

/// Rewrites `prog`; returns how many places changed (0 or 1).
pub fn run(prog: &mut Program) -> usize {
    let c = catalog();
    let a = |n: &str| c.must_action(n);
    let disable = a("disable_inspector_recording");
    let inspector = [
        a("enable_inspector_recording"),
        disable,
        a("log_to_inspector"),
    ];
    if prog
        .rules
        .iter()
        .any(|r| mentions(&r.actions, &|id| inspector.contains(&id)))
    {
        return 0;
    }
    let Some(global) = c.event_by_ident("ongoing_global") else {
        return 0;
    };
    let action = Stmt::Action {
        id: disable,
        args: Box::new([]),
        disabled: false,
        comment: None,
        src: Src::NONE,
    };
    let loops = [
        a("loop"),
        a("loop_if"),
        a("loop_if_condition_is_true"),
        a("loop_if_condition_is_false"),
    ];
    let first = prog
        .rules
        .iter()
        .position(|r| !matches!(r.event, EventHeader::Subroutine(_)));
    if let Some(i) = first {
        let r = &prog.rules[i];
        let takes_it = !r.disabled
            && r.event == EventHeader::Global(global)
            && r.conditions.is_empty()
            && !mentions(&r.actions, &|id| loops.contains(&id))
            && !overrust_workshop::Special::get().counted_jumps(&r.actions);
        if takes_it {
            prog.rules[i].actions.insert(0, action);
            if count(prog).elements > ELEMENT_LIMIT {
                prog.rules[i].actions.remove(0);
                return 0;
            }
            return 1;
        }
    }
    prog.rules.insert(
        0,
        Rule {
            name: RULE_NAME.to_string(),
            event: EventHeader::Global(global),
            conditions: Vec::new(),
            actions: vec![action],
            disabled: false,
            origin: None,
        },
    );
    if count(prog).elements > ELEMENT_LIMIT {
        prog.rules.remove(0);
        return 0;
    }
    1
}

/// Does any action in `stmts` (nested blocks included) satisfy `f`?
fn mentions(stmts: &[Stmt], f: &dyn Fn(ActionId) -> bool) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Action { id, .. } => f(*id),
        Stmt::If {
            then, elifs, els, ..
        } => {
            mentions(then, f)
                || elifs.iter().any(|(_, b)| mentions(b, f))
                || els.as_ref().is_some_and(|b| mentions(b, f))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => mentions(body, f),
    })
}

#[cfg(test)]
mod tests {
    use crate::experimental::Experimental;
    use crate::{Options, compile_str};

    fn build(src: &str, on: bool) -> String {
        let opts = Options {
            experimental: Experimental {
                inspector_off: on,
                ..Default::default()
            },
            ..Default::default()
        };
        compile_str("t.ovr", src, opts).0.output.expect("compiles")
    }

    #[test]
    fn the_first_global_rule_takes_the_action() {
        let src = "global g: Number = 1;\nrule \"r\" {\n    small_message(all_players(Team::AllTeams), \"hi\");\n}\n";
        let out = build(src, true);
        let init = out.find("OverRust: initialize globals").expect("init rule");
        let dis = out.find("Disable Inspector Recording;").expect("action");
        assert!(dis > init, "{out}");
        assert_eq!(out.matches("rule(").count(), 2, "{out}");
    }

    #[test]
    fn a_new_rule_when_the_first_cannot_take_it() {
        // The first rule has a condition.
        let src = "global g: Number = 0;\nrule \"r\" when g == 0 {\n    small_message(all_players(Team::AllTeams), \"hi\");\n}\n";
        let out = build(src, true);
        let rule = out.find(super::RULE_NAME).expect("new rule");
        assert!(rule < out.find("rule(\"r\")").expect("r"), "{out}");
    }

    #[test]
    fn programs_that_use_the_inspector_are_left_alone() {
        for body in [
            "log_to_inspector(\"x\");",
            "enable_inspector_recording();",
            "disable_inspector_recording();",
        ] {
            let src = format!("rule \"r\" {{\n    {body}\n}}\n");
            assert_eq!(build(&src, true), build(&src, false), "{body}");
        }
    }
}
