//! `--goal size` outlines repeated action sequences into subroutines
//! (P1b step 1), and the default goal does not. What may move is judged
//! here on fresh programs: sequences that wait, call a subroutine that
//! waits, recurse or read event values, a name the program already uses,
//! and the Workshop's 128 subroutines. Each case is also run in the
//! simulator and must do what the unoptimised program does.

use overrust_compiler::goal::Goal;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, simulate};

fn options(goal: Goal) -> Options {
    Options {
        goal,
        ..Options::default()
    }
}

fn output(src: &str, opts: Options) -> String {
    let (c, _) = compile_str("t.ovr", src, opts);
    assert!(
        c.diags.list.iter().all(|d| !d.code.starts_with('E')),
        "{:?}",
        c.diags.list
    );
    c.output.expect("compiles")
}

fn program(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// The rules the pass generated, as text: from `rule("_outline` to the
/// next rule.
fn outlined_rules(out: &str) -> Vec<&str> {
    out.split("rule(\"")
        .skip(1)
        .filter(|r| r.starts_with("_outline"))
        .collect()
}

/// Runs both builds in every scenario and in the scripted world; the
/// optimised one must do what the unoptimised one does.
fn same_behaviour(src: &str, goal: Goal) {
    let reference = program(&output(
        src,
        Options {
            optimize: false,
            ..Options::default()
        },
    ));
    let optimised = program(&output(src, options(goal)));
    let mut worlds: Vec<(String, Config)> = ScenarioSet::parse("all")
        .expect("scenarios")
        .list()
        .into_iter()
        .map(|s| (s.name.to_string(), s.config(500)))
        .collect();
    worlds.push((
        "scripted".into(),
        Config {
            ticks: 500,
            scripted: true,
            ..Config::default()
        },
    ));
    for (name, cfg) in &worlds {
        let (a, b) = (simulate(&reference, cfg), simulate(&optimised, cfg));
        assert!(
            !a.effects.is_empty(),
            "the reference does nothing in {name}"
        );
        assert_eq!(difference(&a, &b), None, "world {name}");
    }
}

const MSGS: &str = "small_message(all_players(), \"one\"); \
                    small_message(all_players(), \"two\"); \
                    small_message(all_players(), \"three\");";

#[test]
fn only_the_size_goal_outlines() {
    let src = format!("rule \"a\" {{ {MSGS} }}\nrule \"b\" {{ {MSGS} }}\n");
    for goal in [Goal::Balanced, Goal::Speed] {
        let out = output(&src, options(goal));
        assert!(outlined_rules(&out).is_empty(), "{goal:?}");
    }
    let out = output(&src, options(Goal::Size));
    assert_eq!(outlined_rules(&out).len(), 1);
    assert_eq!(out.matches("Call Subroutine(_outline0)").count(), 2);
    same_behaviour(&src, Goal::Size);
}

#[test]
fn it_adds_no_variable() {
    let src = format!(
        "global n: Number = 0;\nrule \"a\" {{ n += 1; {MSGS} }}\nrule \"b\" {{ {MSGS} n += 2; }}\n"
    );
    let plain = program(&output(&src, options(Goal::Balanced)));
    let outlined = program(&output(&src, options(Goal::Size)));
    assert_eq!(plain.global_names.len(), outlined.global_names.len());
    assert!(outlined.subroutine_names.len() > plain.subroutine_names.len());
}

/// Two rules that repeat `before; call; after`, `call` being a call to
/// `callee` (defined by `defs`).
fn around_a_call(defs: &str, callee: &str) -> String {
    format!(
        "global n: Number = 0;\n{defs}\n\
         rule \"a\" {{ {MSGS} {callee}(); small_message(all_players(), \"after\"); n += 1; }}\n\
         rule \"b\" {{ {MSGS} {callee}(); small_message(all_players(), \"after\"); n += 1; }}\n"
    )
}

#[test]
fn a_call_to_a_subroutine_that_does_not_wait_moves_with_the_sequence() {
    let src = around_a_call("#[subroutine(global)]\nfn quick() { n += 5; }", "quick");
    let out = output(&src, options(Goal::Size));
    let rules = outlined_rules(&out);
    assert!(
        rules.iter().any(|r| r.contains("Call Subroutine(quick)")),
        "{out}"
    );
    same_behaviour(&src, Goal::Size);
}

#[test]
fn a_call_to_a_subroutine_that_waits_stays_in_its_rule() {
    // Directly, and through a subroutine that does not wait itself.
    let defs = [
        "#[subroutine(global)]\nfn slow() { wait(0.5); n += 5; }",
        "#[subroutine(global)]\nfn slow() { wait(0.5); n += 5; }\n\
         #[subroutine(global)]\nfn via() { slow(); n += 1; }",
    ];
    for (defs, callee) in defs.iter().zip(["slow", "via"]) {
        let src = around_a_call(defs, callee);
        let out = output(&src, options(Goal::Size));
        // The messages before the call still repeat and move; the call
        // does not move, and neither does what follows it in a sequence
        // that it would join.
        assert!(
            outlined_rules(&out).iter().all(
                |r| !r.contains("Call Subroutine(slow)") && !r.contains("Call Subroutine(via)")
            ),
            "{callee}: {out}"
        );
        assert_eq!(
            out.matches(&format!("Call Subroutine({callee})")).count(),
            2,
            "{callee}"
        );
        same_behaviour(&src, Goal::Size);
    }
}

#[test]
fn waits_and_jumps_split_a_sequence() {
    let src = format!(
        "rule \"a\" {{ {MSGS} wait(1); {MSGS} }}\nrule \"b\" {{ {MSGS} wait(1); {MSGS} abort(); }}\n"
    );
    let out = output(&src, options(Goal::Size));
    let rules = outlined_rules(&out);
    assert!(!rules.is_empty(), "the messages repeat");
    for r in rules {
        for pinned in ["Wait(", "Abort", "Loop", "Skip"] {
            assert!(!r.contains(pinned), "{pinned} moved: {r}");
        }
    }
    same_behaviour(&src, Goal::Size);
}

#[test]
fn a_recursive_subroutine_keeps_its_body() {
    // The sequence is in two rules and in `descend`, which calls itself:
    // outlining it there would put a call between every two levels.
    let src = format!(
        "global depth: Number = 0;\n\
         #[subroutine(global)]\nfn descend(n: Number) {{\n    depth += 1;\n    {MSGS}\n    if n > 0 {{ descend(n - 1); }}\n}}\n\
         rule \"a\" {{ {MSGS} descend(3); }}\n\
         rule \"b\" {{ {MSGS} }}\n"
    );
    let out = output(&src, options(Goal::Size));
    assert_eq!(outlined_rules(&out).len(), 1, "{out}");
    // Two calls (rules a and b), not three: `descend` still has its own
    // messages, so "one" is written twice in all.
    assert_eq!(
        out.matches("Call Subroutine(_outline0)").count(),
        2,
        "{out}"
    );
    assert_eq!(out.matches("\"one\"").count(), 2, "{out}");
    same_behaviour(&src, Goal::Size);
}

#[test]
fn a_name_the_program_uses_is_not_taken() {
    let src = format!(
        "#[subroutine(global)]\nfn _outline0() {{ small_message(all_players(), \"mine\"); }}\n\
         rule \"a\" {{ _outline0(); {MSGS} }}\nrule \"b\" {{ {MSGS} }}\n"
    );
    let out = output(&src, options(Goal::Size));
    let p = program(&out);
    let names: Vec<&String> = p.subroutine_names.iter().flatten().collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(names.len(), unique.len(), "{names:?}");
    assert!(names.len() >= 2, "{names:?}");
    same_behaviour(&src, Goal::Size);
}

#[test]
fn event_values_are_the_callers() {
    // The same sequence in rules with different event players and events:
    // each outlined call must act on its own caller's event player.
    let seq = "small_message(event_player(), \"a\"); \
               small_message(event_player(), \"b\"); \
               small_message(event_player(), \"c\");";
    let src = format!(
        "rule \"each\" on each_player(team: All, player: All) {{ {seq} }}\n\
         rule \"died\" on died(team: All, player: All) {{ {seq} }}\n\
         rule \"hurt\" on took_damage(team: All, player: All) {{ {seq} }}\n"
    );
    let out = output(&src, options(Goal::Size));
    assert_eq!(outlined_rules(&out).len(), 1, "{out}");
    assert_eq!(out.matches("Call Subroutine(_outline0)").count(), 3);
    same_behaviour(&src, Goal::Size);
}

#[test]
fn it_stops_at_the_workshop_s_128_subroutines() {
    // 150 different sequences, each twice, and three subroutines of the
    // program's own.
    let mut src = String::from("global n: Number = 0;\n");
    for k in 0..3 {
        src.push_str(&format!(
            "#[subroutine(global)]\nfn own{k}() {{ n += {k}; }}\n"
        ));
    }
    for i in 0..150 {
        let seq = format!(
            "small_message(all_players(), \"s{i}a\"); small_message(all_players(), \"s{i}b\"); \
             small_message(all_players(), \"s{i}c\");"
        );
        src.push_str(&format!(
            "rule \"x{i}\" {{ {seq} }}\nrule \"y{i}\" {{ {seq} }}\n"
        ));
    }
    src.push_str("rule \"own\" { own0(); own1(); own2(); }\n");
    let out = output(
        &src,
        Options {
            goal: Goal::Size,
            passes: Passes::default(),
            ..Options::default()
        },
    );
    let p = program(&out);
    assert_eq!(p.subroutine_names.len(), 128, "the limit is reached");
    assert_eq!(outlined_rules(&out).len(), 125);
}

/// A text is created and, later, `Last Text ID` is read: the sequence is
/// `a` (a creation), the reads, and a tail of messages.
const TAIL: &str = "small_message(all_players(), \"b\");                     small_message(all_players(), \"c\");                     small_message(all_players(), \"d\");";

#[test]
fn a_creation_and_the_reads_of_what_it_made_move_together_or_not_at_all() {
    // Closed: the read is in the sequence, after the creation, and the rule
    // reads `Last Text ID` nowhere else. It may move.
    let closed = format!(
        "rule \"a\" {{ create_hud_text(all_players(), \"hud\"); destroy_hud_text(last_text_id()); {TAIL} }}
         rule \"b\" {{ create_hud_text(all_players(), \"hud\"); destroy_hud_text(last_text_id()); {TAIL} }}
"
    );
    let out = output(&closed, options(Goal::Size));
    assert!(
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Last Text ID")),
        "{out}"
    );
    same_behaviour(&closed, Goal::Size);

    // The read is after what repeats: the creation stays where it is.
    let after = format!(
        "rule \"a\" {{ create_hud_text(all_players(), \"hud\"); {TAIL} destroy_hud_text(last_text_id()); }}
         rule \"b\" {{ create_hud_text(all_players(), \"hud\"); {TAIL} wait(0.5); destroy_hud_text(last_text_id()); }}
"
    );
    let out = output(&after, options(Goal::Size));
    for r in outlined_rules(&out) {
        assert!(!r.contains("Create HUD Text"), "{r}");
    }
    assert!(
        !outlined_rules(&out).is_empty(),
        "the messages still repeat"
    );
    same_behaviour(&after, Goal::Size);

    // The read depends on a creation before the sequence.
    let before = format!(
        "rule \"a\" {{ create_hud_text(all_players(), \"hud\"); destroy_hud_text(last_text_id()); {TAIL} }}
         rule \"b\" {{ create_hud_text(all_players(), \"other\"); destroy_hud_text(last_text_id()); {TAIL} }}
"
    );
    let out = output(&before, options(Goal::Size));
    for r in outlined_rules(&out) {
        assert!(!r.contains("Last Text ID"), "{r}");
    }
    same_behaviour(&before, Goal::Size);

    // A read by a subroutine of the program, after the call.
    let sub = format!(
        "#[subroutine(global)]
fn reads() {{ destroy_hud_text(last_text_id()); }}
         rule \"a\" {{ create_hud_text(all_players(), \"hud\"); {TAIL} reads(); }}
         rule \"b\" {{ create_hud_text(all_players(), \"hud\"); {TAIL} reads(); }}
"
    );
    let out = output(&sub, options(Goal::Size));
    for r in outlined_rules(&out) {
        assert!(!r.contains("Create HUD Text"), "{r}");
    }
}

#[test]
fn event_values_are_shared_only_between_rules_of_the_same_event() {
    let seq = "small_message(all_players(), victim()); \
               small_message(all_players(), attacker()); \
               small_message(all_players(), event_damage());";
    // Two events: nothing is shared.
    let two = format!(
        "rule \"a\" on died(team: All, player: All) {{ {seq} }}\n\
         rule \"b\" on took_damage(team: All, player: All) {{ {seq} }}\n"
    );
    let out = output(&two, options(Goal::Size));
    assert!(outlined_rules(&out).is_empty(), "{out}");
    // The same event twice: shared.
    let same = format!(
        "rule \"a\" on died(team: All, player: All) {{ {seq} }}\n\
         rule \"b\" on died(team: All, player: All) {{ {seq} }}\n"
    );
    let out = output(&same, options(Goal::Size));
    assert_eq!(outlined_rules(&out).len(), 1, "{out}");
    same_behaviour(&same, Goal::Size);
}
