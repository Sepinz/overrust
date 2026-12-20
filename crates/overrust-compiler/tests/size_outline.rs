//! `--goal size` outlines repeated action sequences into subroutines
//! (P1b step 1), and the default goal does not. What may move is judged
//! here on fresh programs: sequences that wait, call a subroutine that
//! waits, recurse or read event values, a name the program already uses,
//! and the Workshop's 128 subroutines. Each case is also run in the
//! simulator and must do what the unoptimised program does.
//!
//! The simulator cannot see the hazards of G1 (`Last ...` values across a
//! call), G2 (event values across a wait in a callee), G3 (event values
//! across rules of other events), M2 (condition actions in a called
//! subroutine) and the depth of calls: it keeps such values global and
//! gives every caller what it needs. Those cases are guarded by what the
//! output looks like (what an outlined rule holds and where a call stays),
//! and the shape assertions below are what holds them.
//!
//! In-game evidence of 2026-12-12 (game 2.26.0.0; size study section 9)
//! lifted: three call levels (G9), `Last Created Entity` and `Last Text ID`
//! across a call (G1, G6), a call to a subroutine that waits itself, from a
//! rule (G2), and `Victim`, `Attacker` and `Event Damage` shared between
//! damage taken, death and elimination rules (G3, G7). What the evidence
//! did not cover keeps its guard, and its test here.

mod called_twice;
use called_twice::called_twice;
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

/// Two each-player rules repeating `messages; call; n += 1; tail`.
fn each_player_around(defs: &str, tail: &str) -> String {
    let rule = |n: &str| {
        format!(
            "rule \"{n}\" on each_player(team: All, player: All) {{ {MSGS} slow(); n += 1; {tail} }}
"
        )
    };
    format!(
        "global n: Number = 0;
{defs}
{}{}",
        rule("a"),
        rule("b")
    )
}

fn moved_slow(out: &str) -> bool {
    outlined_rules(out)
        .iter()
        .any(|r| r.contains("Call Subroutine(slow)"))
}

const SLOW: &str = "#[subroutine(global)]
fn slow() { wait(0.5); n += 5; }";

#[test]
fn a_call_to_a_subroutine_that_waits_itself_moves_out_of_an_each_player_rule() {
    // G2: each-player rule, outlined subroutine, callee that waits with
    // `Ignore Condition`.
    let src = each_player_around(SLOW, "");
    let out = output(&src, options(Goal::Size));
    assert!(moved_slow(&out), "{out}");
    same_behaviour(&src, Goal::Size);
}

#[test]
fn a_waiting_call_stays_in_the_rules_g2_did_not_run() {
    // Global rules and damage rules: G2 ran an each-player rule.
    let global = around_a_call(SLOW, "slow");
    assert!(!moved_slow(&output(&global, options(Goal::Size))));
    let died = format!(
        "global n: Number = 0;
{SLOW}
         rule \"a\" on died(team: All, player: All) {{ {MSGS} slow(); n += 1; }}
         rule \"b\" on died(team: All, player: All) {{ {MSGS} slow(); n += 1; }}
"
    );
    assert!(!moved_slow(&output(&died, options(Goal::Size))));
    same_behaviour(&global, Goal::Size);
    same_behaviour(&died, Goal::Size);
}

#[test]
fn a_waiting_call_stays_where_the_rule_reads_after_it() {
    // The rule reads an event value or a `Last ...` value after the call:
    // G2 logged no read in the rule after the outer call returned.
    for tail in [
        "small_message(event_player(), \"after\");",
        "create_hud_text(all_players(), \"h\"); destroy_hud_text(last_text_id());",
    ] {
        let src = each_player_around(SLOW, tail);
        let out = output(&src, options(Goal::Size));
        assert!(!moved_slow(&out), "{tail}: {out}");
        same_behaviour(&src, Goal::Size);
    }
}

#[test]
fn a_conditional_or_until_wait_stays_in_its_rule() {
    // `Abort When False` tests the calling rule's conditions (the question
    // of G5 one level deeper); `Wait Until` was not run.
    let abort = "#[subroutine(global)]
fn slow() { wait(0.5, abort_when_false); n += 5; }";
    let until = "#[subroutine(global)]
fn slow() { wait_until(n > 3, 5); n += 5; }";
    for defs in [abort, until] {
        let src = each_player_around(defs, "");
        let out = output(&src, options(Goal::Size));
        assert!(!moved_slow(&out), "{defs}: {out}");
        same_behaviour(&src, Goal::Size);
    }
}

#[test]
fn the_reviewers_probes_p1_to_p4_stay_as_they_are() {
    // p1: reads after a waiting call, in died rules.
    let out = ow_output(
        &called_twice(include_str!("data/size_outline_p1.ow")),
        Goal::Size,
    );
    assert!(!moved_slow(&out), "{out}");
    // p2: the third level only for what G9 and G11 read there; events not
    // shared. `Create Effect` with its `Last Created Entity` may take the
    // third level since G11d (2026-12-17) read that kind there, both ways,
    // made with `Create Effect`: then with no event value beside it.
    let out = ow_output(
        &called_twice(include_str!("data/size_outline_p2.ow")),
        Goal::Size,
    );
    for r in outlined_rules(&out) {
        for held in ["Attacker", "Event Was Critical Hit", "Event Damage"] {
            assert!(!r.contains(held), "{held}: {r}");
        }
        if r.contains("Create Effect") {
            assert!(!r.contains("Victim") && !r.contains("Event Player"), "{r}");
        }
    }
    // p3: `Restart When True` in the callee.
    let out = ow_output(
        &called_twice(include_str!("data/size_outline_p3.ow")),
        Goal::Size,
    );
    assert!(!moved_slow(&out), "{out}");
    // p4: `Wait Until` in the callee, in damage rules.
    let out = ow_output(
        &called_twice(include_str!("data/size_outline_p4.ow")),
        Goal::Size,
    );
    assert!(!moved_slow(&out), "{out}");
}

#[test]
fn a_call_to_a_subroutine_that_waits_further_down_stays_in_its_rule() {
    // The wait is two below the call (`via` calls `slow`): G2 tested one.
    let defs = "#[subroutine(global)]\nfn slow() { wait(0.5); n += 5; }\n\
                #[subroutine(global)]\nfn via() { slow(); n += 1; }";
    let src = around_a_call(defs, "via");
    let out = output(&src, options(Goal::Size));
    // The messages before the call still repeat and move; the call does not.
    assert!(
        outlined_rules(&out)
            .iter()
            .all(|r| !r.contains("Call Subroutine(via)")),
        "{out}"
    );
    assert_eq!(out.matches("Call Subroutine(via)").count(), 2);
    same_behaviour(&src, Goal::Size);
}

#[test]
fn a_waiting_call_stays_where_the_sequence_reads_what_g2_did_not_test() {
    let slow = "#[subroutine(global)]\nfn slow() { wait(0.5); n += 5; }\n";
    // An event value other than `Event Player`, read after the call.
    let victim = format!(
        "global n: Number = 0;\n{slow}\
         rule \"a\" on died(team: All, player: All) {{ slow(); small_message(all_players(), victim()); {MSGS} }}\n\
         rule \"b\" on died(team: All, player: All) {{ slow(); small_message(all_players(), victim()); {MSGS} }}\n"
    );
    // A `Last ...` value, even one G1 lifted.
    let text = format!(
        "global n: Number = 0;\n{slow}\
         rule \"a\" {{ create_hud_text(all_players(), \"h\"); slow(); destroy_hud_text(last_text_id()); {MSGS} }}\n\
         rule \"b\" {{ create_hud_text(all_players(), \"h\"); slow(); destroy_hud_text(last_text_id()); {MSGS} }}\n"
    );
    for src in [victim, text] {
        let out = output(&src, options(Goal::Size));
        for r in outlined_rules(&out) {
            assert!(!r.contains("Call Subroutine(slow)"), "{r}");
        }
        assert_eq!(out.matches("Call Subroutine(slow)").count(), 2, "{out}");
        same_behaviour(&src, Goal::Size);
    }
}

#[test]
fn a_waiting_call_in_a_subroutine_s_rule_stays() {
    // G2 tested a call out of a rule; `outer` is itself called, so moving
    // the call would put the wait three levels down. (Called twice, so
    // that it is not inlined.)
    let seq = format!("{MSGS} slow(); n += 1;");
    let src = format!(
        "global n: Number = 0;\n\
         #[subroutine(global)]\nfn slow() {{ wait(0.5); n += 5; }}\n\
         #[subroutine(global)]\nfn outer() {{ {seq} }}\n\
         rule \"x\" {{ outer(); }}\n\
         rule \"x2\" {{ wait(1); outer(); }}\n\
         rule \"y\" on each_player(team: All, player: All) {{ {seq} }}\n\
         rule \"z\" on each_player(team: All, player: All) {{ {seq} }}\n"
    );
    let out = output(&src, options(Goal::Size));
    let outer = out
        .split("rule(\"")
        .find(|r| r.starts_with("outer\""))
        .expect("rule outer");
    assert!(outer.contains("Call Subroutine(slow)"), "{outer}");
    assert!(
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Call Subroutine(slow)")),
        "rules y and z share it: {out}"
    );
    same_behaviour(&src, Goal::Size);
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
         rule \"a\" {{ _outline0(); {MSGS} }}\nrule \"b\" {{ {MSGS} _outline0(); }}\n"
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
    // Each of the program's own is called once: written in place of its
    // call (`inline-subs`), which leaves outlining all 128.
    assert!(!out.contains("own0"), "{out}");
    assert_eq!(outlined_rules(&out).len(), 128);
}

/// A text is created and, later, `Last Text ID` is read: the sequence is
/// `a` (a creation), the reads, and a tail of messages.
const TAIL: &str = "small_message(all_players(), \"b\"); small_message(all_players(), \"c\"); small_message(all_players(), \"d\");";

#[test]
fn last_text_id_and_the_creation_may_be_apart() {
    // G1 and G6: the handle crosses a call both ways, so a creation and its
    // read no longer have to move together.
    // The read is after what repeats: the creation moves.
    let after = format!(
        "rule \"a\" {{ create_hud_text(all_players(), \"hud\"); {TAIL} destroy_hud_text(last_text_id()); }}\n\
         rule \"b\" {{ create_hud_text(all_players(), \"hud\"); {TAIL} wait(0.5); destroy_hud_text(last_text_id()); }}\n"
    );
    let out = output(&after, options(Goal::Size));
    assert!(
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Create HUD Text")),
        "{out}"
    );
    same_behaviour(&after, Goal::Size);

    // The read depends on a creation before the sequence: it moves alone.
    let before = format!(
        "rule \"a\" {{ create_hud_text(all_players(), \"hud\"); destroy_hud_text(last_text_id()); {TAIL} }}\n\
         rule \"b\" {{ create_hud_text(all_players(), \"other\"); destroy_hud_text(last_text_id()); {TAIL} }}\n"
    );
    let out = output(&before, options(Goal::Size));
    assert!(
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Last Text ID")),
        "{out}"
    );
    same_behaviour(&before, Goal::Size);

    // A read by a subroutine of the program, after the call.
    let sub = format!(
        "#[subroutine(global)]\nfn reads() {{ destroy_hud_text(last_text_id()); }}\n\
         rule \"a\" {{ create_hud_text(all_players(), \"hud\"); {TAIL} reads(); }}\n\
         rule \"b\" {{ create_hud_text(all_players(), \"hud\"); {TAIL} reads(); }}\n"
    );
    let out = output(&sub, options(Goal::Size));
    assert!(
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Create HUD Text")),
        "{out}"
    );
    same_behaviour(&sub, Goal::Size);
}

#[test]
fn victim_attacker_and_event_damage_are_shared_between_the_tested_events() {
    // G3 and G7: damage taken, death and elimination give each caller its
    // own values.
    let seq = "small_message(all_players(), victim()); \
               small_message(all_players(), attacker()); \
               small_message(all_players(), event_damage());";
    let three = format!(
        "rule \"a\" on died(team: All, player: All) {{ {seq} }}\n\
         rule \"b\" on took_damage(team: All, player: All) {{ {seq} }}\n\
         rule \"c\" on elimination(team: All, player: All) {{ {seq} }}\n"
    );
    let out = output(&three, options(Goal::Size));
    assert_eq!(outlined_rules(&out).len(), 1, "{out}");
    assert_eq!(
        out.matches("Call Subroutine(_outline0)").count(),
        3,
        "{out}"
    );
    same_behaviour(&three, Goal::Size);
}

#[test]
fn event_values_stay_within_one_event_where_g3_did_not_test_it() {
    let seq = "small_message(all_players(), victim()); \
               small_message(all_players(), attacker()); \
               small_message(all_players(), event_damage());";
    // `dealt_damage` was run (G3a) but its `Victim` and `Attacker` mean the
    // other way round: shared with its own kind only.
    let untested = format!(
        "rule \"a\" on died(team: All, player: All) {{ {seq} }}\n\
         rule \"b\" on dealt_damage(team: All, player: All) {{ {seq} }}\n"
    );
    let out = output(&untested, options(Goal::Size));
    assert!(outlined_rules(&out).is_empty(), "{out}");
    let same = format!(
        "rule \"a\" on dealt_damage(team: All, player: All) {{ {seq} }}\n\
         rule \"b\" on dealt_damage(team: All, player: All) {{ {seq} }}\n"
    );
    let out = output(&same, options(Goal::Size));
    assert_eq!(outlined_rules(&out).len(), 1, "{out}");
    same_behaviour(&same, Goal::Size);
    // A value G3 did not test (`Event Was Critical Hit`) is not shared
    // between events either, though both give it.
    let other = "small_message(all_players(), custom_string(\"{0}\", event_was_critical_hit())); \
                 small_message(all_players(), custom_string(\"{0}x\", event_was_critical_hit())); \
                 small_message(all_players(), custom_string(\"{0}y\", event_was_critical_hit()));";
    let crit = format!(
        "rule \"a\" on died(team: All, player: All) {{ {other} }}\n\
         rule \"b\" on took_damage(team: All, player: All) {{ {other} }}\n"
    );
    let out = output(&crit, options(Goal::Size));
    assert!(outlined_rules(&out).is_empty(), "{out}");
}

// ---- the reviewer's probes (Workshop text), as shapes

use overrust_compiler::compile_program;
use overrust_workshop::ir::{EventHeader, Expr, Stmt, SubIdx};

fn ow_output(src: &str, goal: Goal) -> String {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let c = compile_program(p, options(goal));
    c.output.expect("compiles")
}

const TAIL3: &str = " Small Message(All Players(All Teams), Custom String(\"b\"));\n \
    Small Message(All Players(All Teams), Custom String(\"c\"));\n \
    Small Message(All Players(All Teams), Custom String(\"d\"));\n";

/// A subroutine that creates something that sets `kind`, called by two
/// rules that then read it after the call.
fn creates_then_reads(create: &str, kind: &str) -> String {
    format!(
        "variables {{ global: 0: h 1: k }}
subroutines {{ 0: mk }}
         rule(\"mk\") {{ event {{ Subroutine; mk; }} actions {{
 {create}
}} }}
         rule(\"a\") {{ event {{ Player Died; All; All; }} actions {{
 Call Subroutine(mk);
{TAIL3} Global.h = {kind};
}} }}
         rule(\"b\") {{ event {{ Player Took Damage; All; All; }} actions {{
 Call Subroutine(mk);
{TAIL3} Global.k = {kind};
}} }}
"
    )
}

const HUD: &str = "Create HUD Text(All Players(All Teams), Custom String(\"x\"), Null, Null, Left, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility);";
const MODIFY: &str =
    "Start Damage Modification(All Players(All Teams), All Players(All Teams), 50, None);";

/// G1, G6: a call that creates a text, and the read after it, may be apart.
#[test]
fn a_call_that_creates_last_text_id_moves_away_from_its_reads() {
    let out = ow_output(&creates_then_reads(HUD, "Last Text ID"), Goal::Size);
    assert!(
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Call Subroutine(mk)")),
        "{out}"
    );
    assert_eq!(out.matches("Call Subroutine(mk)").count(), 1, "{out}");
}

/// G1 and G6 ran `Create Effect` and `Create HUD Text` only: a program
/// that makes `Last Text ID` with another action (`Create In-World Text`)
/// keeps the kind guarded.
#[test]
fn another_creating_action_keeps_the_kind_guarded() {
    const WORLD: &str = "Create In-World Text(All Players(All Teams), Custom String(\"x\"), Vector(0, 0, 0), 1, Clip Against Surfaces, Visible To Position and String, Color(White), Default Visibility);";
    let src = creates_then_reads(WORLD, "Last Text ID");
    let out = ow_output(&src, Goal::Size);
    for r in outlined_rules(&out) {
        assert!(!r.contains("Call Subroutine(mk)"), "{r}");
    }
    assert_eq!(out.matches("Call Subroutine(mk)").count(), 2, "{out}");
}

/// A kind G1 did not test keeps its guard: the call stays with the rules
/// that read what it made.
#[test]
fn a_call_that_creates_another_last_value_does_not_move_away_from_its_reads() {
    let src = creates_then_reads(MODIFY, "Last Damage Modification ID");
    let out = ow_output(&src, Goal::Size);
    for r in outlined_rules(&out) {
        assert!(!r.contains("Call Subroutine(mk)"), "{r}");
    }
    assert_eq!(out.matches("Call Subroutine(mk)").count(), 2, "{out}");
}

/// A subroutine that reads `Victim`, called in rules of two events.
#[test]
fn a_call_that_reads_an_event_value_is_shared_by_the_tested_events_only() {
    let rule = |name: &str, event: &str| {
        format!(
            "rule(\"{name}\") {{ event {{ {event}; All; All; }} actions {{
 Call Subroutine(mk);
{TAIL3}}} }}
"
        )
    };
    let head = "variables { global: 0: h }
subroutines { 0: mk }
         rule(\"mk\") { event { Subroutine; mk; } actions {
 Small Message(All Players(All Teams), Victim);
} }
";
    let moves = |a: &str, b: &str| {
        let src = format!("{head}{}{}", rule("a", a), rule("b", b));
        let out = ow_output(&src, Goal::Size);
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Call Subroutine(mk)"))
    };
    assert!(moves("Player Died", "Player Took Damage"));
    assert!(moves("Player Died", "Player Died"));
    assert!(moves("Player Dealt Damage", "Player Dealt Damage"));
    // An event G3 did not test is not shared with another.
    assert!(!moves("Player Died", "Player Dealt Damage"));
}

/// `Abort If Condition Is False` in a subroutine refers to the calling
/// rule's conditions: the call stays where it is, and the action is never
/// moved.
#[test]
fn a_call_to_a_subroutine_that_aborts_on_the_rule_s_condition_stays() {
    let rule = |name: &str| {
        format!(
            "rule(\"{name}\") {{ event {{ Ongoing - Global; }} conditions {{ Global.k == 0; }} actions {{\n \
             Global.k = 1;\n Call Subroutine(guard);\n{TAIL3}}} }}\n"
        )
    };
    for body in [
        "Abort If Condition Is False;",
        "Loop If Condition Is True;",
        // Two levels down.
        "Call Subroutine(inner);",
    ] {
        let inner = if body.starts_with("Call") {
            "rule(\"inner\") { event { Subroutine; inner; } actions {\n Abort If Condition Is False;\n} }\n"
        } else {
            ""
        };
        let subs = if inner.is_empty() {
            "subroutines { 0: guard }"
        } else {
            "subroutines { 0: guard 1: inner }"
        };
        let src = format!(
            "variables {{ global: 0: h 1: k }}\n{subs}\n\
             rule(\"guard\") {{ event {{ Subroutine; guard; }} actions {{\n {body}\n Global.h += 1;\n}} }}\n{inner}{}{}",
            rule("a"),
            rule("b")
        );
        let out = ow_output(&src, Goal::Size);
        for r in outlined_rules(&out) {
            assert!(!r.contains("Call Subroutine(guard)"), "{body}: {r}");
            assert!(!r.contains("Condition Is"), "{body}: {r}");
        }
    }
}

/// `Event Player` in a global rule (which has none) is not shared with
/// player rules.
#[test]
fn event_player_is_not_shared_with_a_global_rule() {
    let body = "Event Player.p = 5;\n Small Message(Event Player, Custom String(\"b\"));\n \
                Small Message(Event Player, Custom String(\"c\"));\n";
    let src = format!(
        "variables {{ global: 0: h  player: 0: p }}\n\
         rule(\"g\") {{ event {{ Ongoing - Global; }} actions {{\n Wait(1, Ignore Condition);\n {body}}} }}\n\
         rule(\"e\") {{ event {{ Ongoing - Each Player; All; All; }} actions {{\n {body}}} }}\n\
         rule(\"crit\") {{ event {{ Player Dealt Damage; All; All; }} conditions {{ Event Was Critical Hit == True; }} actions {{\n {body}}} }}\n"
    );
    let out = ow_output(&src, Goal::Size);
    let g = out
        .split("rule(\"")
        .find(|r| r.starts_with("g\""))
        .expect("rule g");
    assert!(!g.contains("_outline"), "{g}");
    assert_eq!(outlined_rules(&out).len(), 1, "{out}");
}

/// The longest chain of calls, counting the program's own subroutines.
fn call_depth(p: &Program) -> usize {
    fn calls(b: &[Stmt], p: &Program, out: &mut Vec<usize>) {
        for s in b {
            match s {
                Stmt::Action { args, .. } => {
                    if let Some(a) = args.first()
                        && let Expr::SubRef(SubIdx(i)) = p.expr(*a)
                    {
                        out.push(usize::from(*i));
                    }
                }
                Stmt::If {
                    then, elifs, els, ..
                } => {
                    calls(then, p, out);
                    for (_, b) in elifs {
                        calls(b, p, out);
                    }
                    if let Some(b) = els {
                        calls(b, p, out);
                    }
                }
                Stmt::While { body, .. } | Stmt::For { body, .. } => calls(body, p, out),
            }
        }
    }
    fn depth(i: usize, p: &Program, seen: &mut Vec<usize>) -> usize {
        if seen.contains(&i) {
            return 99;
        }
        seen.push(i);
        let mut out = Vec::new();
        for r in &p.rules {
            if r.event == EventHeader::Subroutine(SubIdx(i as u8)) {
                calls(&r.actions, p, &mut out);
            }
        }
        let d = 1 + out.iter().map(|&j| depth(j, p, seen)).max().unwrap_or(0);
        seen.pop();
        d
    }
    p.rules
        .iter()
        .filter(|r| !matches!(r.event, EventHeader::Subroutine(_)))
        .map(|r| {
            let mut out = Vec::new();
            calls(&r.actions, p, &mut out);
            out.iter()
                .map(|&i| depth(i, p, &mut Vec::new()))
                .max()
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn outlining_never_makes_a_chain_of_calls_deeper_than_three() {
    // G9 tested three levels. A rule calls `a`, which calls `b`: two levels;
    // moving `a(); messages` into a subroutine makes three, which is allowed.
    let rule = |n: &str| {
        format!(
            "rule \"{n}\" {{ a(); {MSGS} }}
"
        )
    };
    let src = format!(
        "global n: Number = 0;
#[subroutine(global)]
fn b() {{ n += 1; }}
         #[subroutine(global)]
fn a() {{ b(); n += 2; }}
{}{}",
        rule("x"),
        rule("y")
    );
    // `b` called twice, so that it is not inlined into `a`.
    let src = format!("{src}rule \"z\" {{ wait(1); b(); }}\n");
    let out = output(&src, options(Goal::Size));
    assert_eq!(call_depth(&program(&out)), 3, "{out}");
    assert!(
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Call Subroutine(a)")),
        "{out}"
    );
    same_behaviour(&src, Goal::Size);
    // `a` calls `b`, which calls `c`: three levels. A fourth stays out.
    let src = format!(
        "global n: Number = 0;
#[subroutine(global)]
fn c() {{ n += 1; }}
         #[subroutine(global)]
fn b() {{ c(); n += 3; }}
         #[subroutine(global)]
fn a() {{ b(); n += 2; }}
{}{}",
        rule("x"),
        rule("y")
    );
    // `b` and `c` called twice too, so that neither is inlined.
    let src = format!("{src}rule \"z\" {{ wait(1); b(); c(); }}\n");
    let out = output(&src, options(Goal::Size));
    assert_eq!(call_depth(&program(&out)), 3, "{out}");
    for r in outlined_rules(&out) {
        assert!(!r.contains("Call Subroutine(a)"), "{r}");
    }
    same_behaviour(&src, Goal::Size);
    // A user subroutine called by a rule holds a repeat: a call to its
    // outline is a second level.
    let inside = format!(
        "global n: Number = 0;
#[subroutine(global)]
fn a() {{ {MSGS} n += 1; {MSGS} n += 2; {MSGS} }}
         rule \"x\" {{ a(); }}
rule \"y\" {{ {MSGS} }}
"
    );
    let out = output(&inside, options(Goal::Size));
    assert!(call_depth(&program(&out)) <= 3, "{out}");
    // The reviewer's larger program.
    let big = include_str!("data/size_outline_big.ovr");
    let out = output(big, options(Goal::Size));
    assert!(call_depth(&program(&out)) <= 3, "{out}");
}

#[test]
fn the_third_level_takes_event_player_alone_since_g11() {
    // G11 (2026-12-17, game 2.26.0.1) read `Event Player` three calls down
    // from each-player rules. A rule calls `a`, which calls `b`; moving
    // `a()` and messages to the event player into a subroutine makes the
    // third level, now allowed for a sequence whose only event value is
    // `Event Player`.
    let msgs = "small_message(event_player(), \"one\"); \
                small_message(event_player(), \"two\"); \
                small_message(event_player(), \"three\");";
    let lib = "player n: Number = 0;\n\
               #[subroutine(player)]\nfn b() { n += 1; }\n\
               #[subroutine(player)]\nfn a() { b(); n += 2; }\n";
    let each = |name: &str| {
        format!(
            "rule \"{name}\" on each_player(team: All, player: All) {{ a(); {msgs} wait(1); }}\n"
        )
    };
    let src = format!(
        "{lib}{}{}rule \"z\" on each_player(team: All, player: All) {{ wait(1); b(); }}\n",
        each("x"),
        each("y")
    );
    let out = output(&src, options(Goal::Size));
    assert_eq!(call_depth(&program(&out)), 3, "{out}");
    assert!(
        outlined_rules(&out)
            .iter()
            .any(|r| r.contains("Call Subroutine(a)") && r.contains("Event Player")),
        "{out}"
    );
    same_behaviour(&src, Goal::Size);
    // `Victim` beside it, in rules for damage dealt: not what G9 or G11
    // read at the third level. The call stays in the rules.
    let victim = "small_message(event_player(), victim()); \
                  small_message(event_player(), \"two\"); \
                  small_message(event_player(), \"three\");";
    let dealt = |name: &str| format!("rule \"{name}\" on dealt_damage {{ a(); {victim} }}\n");
    let src = format!(
        "{lib}{}{}rule \"z\" on each_player(team: All, player: All) {{ wait(1); b(); }}\n",
        dealt("x"),
        dealt("y")
    );
    let out = output(&src, options(Goal::Size));
    for r in outlined_rules(&out) {
        assert!(!r.contains("Call Subroutine(a)"), "{r}");
    }
}

/// A Workshop probe of the third level: rules `x` and `y` of `event` call
/// `a`, which calls `b`, then run `seq`; moving `Call Subroutine(a)` and
/// `seq` into a subroutine puts what `seq` reads three calls down.
fn third_level(event: &str, seq: &str) -> String {
    let src = format!(
        "variables {{ global: 0: n 1: h player: 0: m }}\nsubroutines {{ 0: a 1: b }}\n\
         rule(\"a\") {{ event {{ Subroutine; a; }} actions {{\n Call Subroutine(b);\n Global.n += 2;\n}} }}\n\
         rule(\"b\") {{ event {{ Subroutine; b; }} actions {{\n Global.n += 1;\n}} }}\n\
         rule(\"x\") {{ event {{ {event} }} actions {{\n Call Subroutine(a);\n{seq}}} }}\n\
         rule(\"y\") {{ event {{ {event} }} actions {{\n Call Subroutine(a);\n{seq}}} }}\n"
    );
    ow_output(&called_twice(&src), Goal::Size)
}

/// Whether `seq` (whose last message is "d") went into a subroutine with
/// the calls of `a` before it.
fn moved_a(out: &str) -> bool {
    outlined_rules(out)
        .iter()
        .any(|r| r.contains("Call Subroutine(a)") && r.contains("Custom String(\"d\")"))
}

const EACH: &str = "Ongoing - Each Player; All; All;";
const TEXT: &str = " Create HUD Text(All Players(All Teams), Custom String(\"t\"), Null, Null, Left, 0, \
    Color(White), Color(White), Color(White), Visible To and String, Default Visibility);\n \
    Global.h = Last Text ID;\n";

#[test]
fn the_third_level_is_g11s_and_no_more() {
    let ep = format!(" Event Player.m += 1;\n{TAIL3}");
    // G11a-c: `Event Player` alone from an each-player rule.
    assert!(moved_a(&third_level(EACH, &ep)));
    // From a global rule: not what G11 read.
    assert!(!moved_a(&third_level("Ongoing - Global;", &ep)));
    // `Event Player` with a `Last ...` value beside it.
    assert!(!moved_a(&third_level(EACH, &format!("{ep}{TEXT}"))));
    // `Last Text ID` alone, outside a rule for damage taken (G9's).
    assert!(!moved_a(&third_level(
        "Ongoing - Global;",
        &format!("{TEXT}{TAIL3}")
    )));
    // G11d: `Last Created Entity` alone, made with `Create Effect`.
    let fx = " Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, Visible To);\n \
              Global.h = Last Created Entity;\n";
    assert!(moved_a(&third_level(
        "Ongoing - Global;",
        &format!("{fx}{TAIL3}")
    )));
    // ... not when the program also makes it with another action.
    let beam = " Create Beam Effect(All Players(All Teams), Good Beam, Vector(0, 0, 0), Vector(1, 1, 1), \
                Color(White), Visible To Position and Radius);\n";
    assert!(!moved_a(&third_level(
        "Ongoing - Global;",
        &format!("{fx}{beam}{TAIL3}")
    )));
}
