//! `tmp-forward`'s guards, on Workshop text with `_tmp0` (global 0) and,
//! for the player cases, `_p` (player 0) taken as pooled temporaries. Each
//! refused case is one a rewrite would get wrong: `t`'s old value is read
//! on some path after the site.

use super::forward::{Pooled, run};
use overrust_syntax::Diagnostics;
use overrust_workshop::VarScope;
use overrust_workshop::emit::{EmitOptions, emit};
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;

const HEAD: &str = "variables { global: 0: _tmp0 1: x 2: y 3: c 4: arr player: 0: _p 1: q }\n\
                    subroutines { 0: s }\n";
const SUB: &str = "rule(\"s\") { event { Subroutine; s; } actions { Global.y = 1; } }\n";

fn parse(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{text}", d.list);
    p
}

/// The program with `actions` in a global rule (or the `event`'s rule),
/// after the pass; and how many sites it rewrote.
fn forward_in(event: &str, actions: &str) -> (String, u32) {
    let sub = if event.starts_with("Subroutine") {
        ""
    } else {
        SUB
    };
    let text =
        format!("{HEAD}rule(\"r\") {{ event {{ {event} }} actions {{ {actions} }} }}\n{sub}");
    let mut p = parse(&text);
    let n = run(
        &mut p,
        &Pooled::of(&[(VarScope::Global, 0), (VarScope::Player, 0)]),
    );
    (emit(&p, EmitOptions::default()), n)
}

fn global(actions: &str) -> (String, u32) {
    forward_in("Ongoing - Global;", actions)
}

#[test]
fn a_value_read_once_next_is_written_there() {
    let (out, n) = global("Global._tmp0 = Global.c + 1; Global.x = Global._tmp0 * 2;");
    assert_eq!(n, 1, "{out}");
    assert!(out.contains("Global.x = (Global.c + 1) * 2;"), "{out}");
    assert!(!out.contains("_tmp0 ="), "{out}");
    // Into an `If`'s condition, and past a later write that kills it.
    let (out, n) = global(
        "Global._tmp0 = Global.c; If(Global._tmp0 > 2); Global.y = 1; End; \
         Global._tmp0 = 5; Global.x = Global._tmp0;",
    );
    assert_eq!(n, 2, "{out}");
    assert!(out.contains("If(Global.c > 2)"), "{out}");
}

/// `Wait Until` checks its condition again and again, so a value worked out
/// once before it is not written there. (No source gives this shape today:
/// a local read by a wait is not pooled.)
#[test]
fn a_wait_until_keeps_the_value_read_before_it() {
    let (out, n) = global("Global._tmp0 = Global.c; Wait Until(Global.x > Global._tmp0, 5);");
    assert_eq!(n, 0, "{out}");
    // A `Wait` reads its time once.
    let (out, n) = global("Global._tmp0 = Global.c; Wait(Global._tmp0, Ignore Condition);");
    assert_eq!(n, 1, "{out}");
}

#[test]
fn a_player_temporary_of_the_event_player_is_forwarded() {
    let (out, n) = forward_in(
        "Ongoing - Each Player; All; All;",
        "Event Player._p = Attacker; Global.x = Event Player._p;",
    );
    assert_eq!(n, 1, "{out}");
    assert!(out.contains("Global.x = Attacker;"), "{out}");
}

#[test]
fn a_write_in_the_else_alone_does_not_kill() {
    let (out, n) = global(
        "Global._tmp0 = Global.c; Global.x = Global._tmp0; \
         If(Global.c > 1); Global.y = 2; Else; Global._tmp0 = 5; End; Global.y = Global._tmp0;",
    );
    assert_eq!(n, 0, "{out}");
    // Written in every block, with an `Else`: dead.
    let (out, n) = global(
        "Global._tmp0 = Global.c; Global.x = Global._tmp0; \
         If(Global.c > 1); Global._tmp0 = 2; Else; Global._tmp0 = 5; End; Global.y = Global._tmp0;",
    );
    assert_eq!(n, 1, "{out}");
    // Written in the `If` only, without `Else`: not dead.
    let (out, n) = global(
        "Global._tmp0 = Global.c; Global.x = Global._tmp0; \
         If(Global.c > 1); Global._tmp0 = 2; End; Global.y = Global._tmp0;",
    );
    assert_eq!(n, 0, "{out}");
}

#[test]
fn a_jump_or_a_call_stops_the_scan() {
    for stop in [
        "Break;",
        "Continue;",
        "Abort;",
        "Loop;",
        "Call Subroutine(s);",
        "Start Rule(s, Restart Rule);",
    ] {
        let body = if stop.starts_with("Break") || stop.starts_with("Continue") {
            format!(
                "While(Global.c < 3); Global.c += 1; Global._tmp0 = Global.c; \
                 Global.x = Global._tmp0; If(Global.c == 2); {stop} End; Global._tmp0 = 0; End; \
                 Global.y = Global._tmp0;"
            )
        } else {
            format!("Global._tmp0 = Global.c; Global.x = Global._tmp0; {stop}")
        };
        let (out, n) = global(&body);
        assert_eq!(n, 0, "{stop}: {out}");
    }
}

#[test]
fn the_end_of_a_loop_body_is_not_the_end() {
    // The next pass reads `_tmp0` before it writes it.
    let (out, n) = global(
        "Global._tmp0 = 0; While(Global.c < 3); Global.y += Global._tmp0; Global.c += 1; \
         Global._tmp0 = Global.c; Global.x = Global._tmp0; End;",
    );
    assert_eq!(n, 0, "{out}");
    // A loop after the site that reads it.
    let (out, n) = global(
        "Global._tmp0 = Global.c; Global.x = Global._tmp0; \
         While(Global.c < 3); Global.c += Global._tmp0; End;",
    );
    assert_eq!(n, 0, "{out}");
    // The body writes it first at every pass, and after the loop nothing
    // reads it: forwarded (flagship's `For` over its auras).
    let (out, n) = global(
        "For Global Variable(c, 0, 3, 1); Global._tmp0 = Global.c * 2; \
         Global.x = Global._tmp0; End;",
    );
    assert_eq!(n, 1, "{out}");
    assert!(out.contains("Global.x = Global.c * 2;"), "{out}");
    // ... unless the loop's head reads it, or a statement after the loop.
    for body in [
        "While(Global._tmp0 < 3); Global._tmp0 = Global.c; Global.x = Global._tmp0; End;",
        "For Global Variable(c, 0, Global._tmp0, 1); Global._tmp0 = Global.c; \
         Global.x = Global._tmp0; End;",
        "For Global Variable(_tmp0, 0, 3, 1); Global._tmp0 = Global.c; \
         Global.x = Global._tmp0; End;",
        "While(Global.c < 3); Global._tmp0 = Global.c; Global.x = Global._tmp0; \
         Global.c += 1; End; Global.y = Global._tmp0;",
        "While(Global.c < 3); Global._tmp0 = Global.c; Global.x = Global._tmp0; \
         If(Global.c > 1); Break; End; Global.c += 1; End;",
    ] {
        let (out, n) = global(body);
        assert_eq!(n, 0, "{body}: {out}");
    }
    // Written in the body only after an `If` that may skip to the end:
    // the next pass sees the old value at its top only through the write.
    let (out, n) = global(
        "While(Global.c < 3); If(Global.c > 1); Global.y = Global._tmp0; End; \
         Global._tmp0 = Global.c; Global.x = Global._tmp0; Global.c += 1; End;",
    );
    assert_eq!(n, 0, "{out}");
}

#[test]
fn the_read_must_be_once_and_evaluated_once() {
    for (what, body) in [
        (
            "twice",
            "Global._tmp0 = Global.c; Global.x = Global._tmp0 + Global._tmp0;",
        ),
        (
            "per element",
            "Global._tmp0 = Global.c; \
             Global.x = Filtered Array(Global.arr, Current Array Element == Global._tmp0);",
        ),
        (
            "re-evaluated",
            "Global._tmp0 = Global.c; Create HUD Text(All Players(All Teams), Global._tmp0, Null, \
             Null, Left, 0, Color(White), Color(White), Color(White), Visible To and String, \
             Default Visibility);",
        ),
        (
            "not the next statement",
            "Global._tmp0 = Global.c; Global.y = 1; Global.x = Global._tmp0;",
        ),
        (
            "named as a target",
            "Global._tmp0 = Global.c; Modify Global Variable(_tmp0, Add, Global._tmp0);",
        ),
        (
            "random",
            "Global._tmp0 = Random Integer(1, 6); Global.x = Global._tmp0;",
        ),
        (
            "reads itself",
            "Global._tmp0 = Global._tmp0 + 1; Global.x = Global._tmp0;",
        ),
    ] {
        let (out, n) = global(body);
        assert_eq!(n, 0, "{what}: {out}");
    }
}

#[test]
fn only_pooled_temporaries_in_rules_that_keep_no_layout() {
    // `y` is not a temporary: a later rule may read it.
    let (out, n) = global("Global.y = Global.c; Global.x = Global.y;");
    assert_eq!(n, 0, "{out}");
    // Another player's variable of the same index.
    let (out, n) = forward_in(
        "Ongoing - Each Player; All; All;",
        "Set Player Variable(Host Player, _p, Attacker); Global.x = Host Player._p;",
    );
    assert_eq!(n, 0, "{out}");
    // A subroutine's rule: its caller may read the slot after it.
    let (out, n) = forward_in(
        "Subroutine; s;",
        "Global._tmp0 = Global.c; Global.x = Global._tmp0;",
    );
    assert_eq!(n, 0, "{out}");
    // A counted jump: the layout stays.
    let (out, n) =
        global("Skip If(Global.c > 4, 1); Global._tmp0 = Global.c; Global.x = Global._tmp0;");
    assert_eq!(n, 0, "{out}");
}

#[test]
fn another_players_write_or_a_later_read_keeps_it() {
    // Written for the host, read for the event player: not the same.
    let (out, n) = forward_in(
        "Ongoing - Each Player; All; All;",
        "Set Player Variable(Host Player, _p, Attacker); Global.x = Event Player._p;",
    );
    assert_eq!(n, 0, "{out}");
    // Read in a later `Else If`'s condition.
    let (out, n) = global(
        "Global._tmp0 = Global.c; Global.x = Global._tmp0; \
         If(Global.c > 1); Global.y = 1; Else If(Global._tmp0 > 2); Global.y = 2; End;",
    );
    assert_eq!(n, 0, "{out}");
    // A later write that reads the old value is no kill.
    let (out, n) = global(
        "Global._tmp0 = Global.c; Global.x = Global._tmp0; \
         Global._tmp0 = Global._tmp0 + 1; Global.y = Global._tmp0;",
    );
    assert_eq!(n, 0, "{out}");
}

/// The game works the value of a write to several players out again for
/// each (`crate::groups`), so one that reads the variable stays before it.
#[test]
fn a_read_of_the_variable_stays_before_a_write_to_a_group() {
    const ARR: &str = "Global.arr = All Players(All Teams);";
    for write in [
        "Global.arr.q = Global._tmp0 * 2;",
        "All Players(All Teams).q += Global._tmp0;",
        "Global.arr.q[1] = Global._tmp0;",
        "Global.arr.q[Global._tmp0] = 1;",
    ] {
        for value in [
            "Host Player.q + 5",
            "Global.arr.q",
            "First Of(Global.arr).q",
        ] {
            let (out, n) = global(&format!("{ARR} Global._tmp0 = {value}; {write}"));
            assert_eq!(n, 0, "{out}");
        }
        // Another variable, or the same name of the other scope.
        for value in ["Host Player._p + 5", "Global.x"] {
            let (out, n) = global(&format!("{ARR} Global._tmp0 = {value}; {write}"));
            assert_eq!(n, 1, "{out}");
        }
    }
    // One player is written once.
    let (out, n) = global("Global._tmp0 = Host Player.q + 5; Host Player.q = Global._tmp0;");
    assert_eq!(n, 1, "{out}");
}
