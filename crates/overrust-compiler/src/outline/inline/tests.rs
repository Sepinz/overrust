use super::*;
use overrust_syntax::Diagnostics;
use overrust_workshop::{EmitOptions, emit, parse_workshop};

fn run(src: &str) -> (String, usize) {
    let mut d = Diagnostics::new();
    let mut p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let n = inline_single_calls(&mut p);
    (emit(&p, EmitOptions::default()), n)
}

const HEAD: &str = "variables { global: 0: a 1: b } subroutines { 0: s 1: t }\n";

#[test]
fn a_single_call_is_written_in_place() {
    let src = format!(
        "{HEAD}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Global.a = 1; Call Subroutine(s); Global.b = 2; }} }}\n\
             rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ Global.a += 5; }} }}\n"
    );
    let (out, n) = run(&src);
    assert_eq!(n, 1, "{out}");
    assert!(!out.contains("Call Subroutine"), "{out}");
    assert!(out.contains("Global.a += 5;"), "{out}");
}

#[test]
fn aborts_under_branches_and_negations_are_proved_and_written_in_place() {
    for body in [
        // `Abort If(Not c)`: the rest is under `If(Not(Not c))`.
        "Abort If(!(Global.a == 1)); Global.b = 2;",
        "If(Global.a == 1); Global.b += 1; Abort If(Global.b == 0); Else; Abort; End; Global.b += 10;",
        "If(!(Global.a == 1)); Abort; Else If(Global.b == 2); Global.b = 3; Else; Abort; End; Global.a = 4;",
    ] {
        let src = format!(
            "{HEAD}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Call Subroutine(s); Global.a = 9; }} }}\n\
                 rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ {body} }} }}\n"
        );
        let (out, n) = run(&src);
        assert_eq!(n, 1, "{body}: {out}");
        assert!(!out.contains("Abort"), "{body}: {out}");
    }
}

#[test]
fn a_rewrite_that_does_not_match_the_body_is_not_proved() {
    let mut d = Diagnostics::new();
    let mut p = parse_workshop(
        &format!(
            "{HEAD}rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ Abort If(Global.a == 1); Global.b = 2; }} }}\n"
        ),
        0,
        &mut d,
    );
    let body = p.rules[0].actions.clone();
    let good = returns_out(&mut p, &body).expect("proved");
    assert!(same_paths(&p, &body, &good));
    // The rest under the condition itself, not its negation: it runs
    // on the path that returned.
    let Stmt::If { then, .. } = &good[0] else {
        panic!("{good:?}")
    };
    let Stmt::Action { args, .. } = &body[0] else {
        panic!()
    };
    let bad = vec![Stmt::If {
        cond: args[0],
        then: then.clone(),
        elifs: Vec::new(),
        els: None,
        src: overrust_workshop::ir::Src::NONE,
    }];
    assert!(!same_paths(&p, &body, &bad));
    // Dropping the rest is not proved either.
    assert!(!same_paths(&p, &body, &[]));
}

#[test]
fn two_calls_or_a_start_rule_keep_the_subroutine() {
    for extra in ["Call Subroutine(s);", "Start Rule(s, Restart Rule);"] {
        let src = format!(
            "{HEAD}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Call Subroutine(s); {extra} }} }}\n\
                 rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ Global.a += 5; }} }}\n"
        );
        let (_, n) = run(&src);
        assert_eq!(n, 0, "{extra}");
    }
}

#[test]
fn recursion_loops_and_condition_actions_keep_the_subroutine() {
    for body in [
        "Global.a += 1; Call Subroutine(s);",
        "Global.a += 1; Loop;",
        "Global.a += 1; Loop If(Global.a < 3);",
        "Global.a += 1; Abort If Condition Is False;",
        "Global.a += 1; Loop If Condition Is False;",
        "Wait(1, Abort When False);",
        "Wait(1, Restart When True);",
        // `Break` and `Continue` outside a loop of the body: in place
        // they would act on a loop of the caller.
        "Global.a += 1; Break;",
        "If(Global.a == 1); Continue; End; Global.b = 1;",
        "While(Global.a < 3); Global.a += 1; Abort; End;",
    ] {
        let src = format!(
            "{HEAD}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Call Subroutine(s); }} }}\n\
                 rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ {body} }} }}\n"
        );
        let (out, n) = run(&src);
        assert_eq!(n, 0, "{body}: {out}");
    }
}

#[test]
fn event_player_goes_into_a_player_rule_only() {
    let sub = "rule(\"s\") { event { Subroutine; s; } actions { Event Player.a = 1; } }\n";
    let head = "variables { global: 0: a player: 0: a } subroutines { 0: s }\n";
    let global = format!(
        "{head}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Call Subroutine(s); }} }}\n{sub}"
    );
    assert_eq!(run(&global).1, 0);
    let player = format!(
        "{head}rule(\"r\") {{ event {{ Ongoing - Each Player; All; All; }} actions {{ Call Subroutine(s); }} }}\n{sub}"
    );
    assert_eq!(run(&player).1, 1);
}

#[test]
fn aborts_return_from_the_inlined_body() {
    let src = format!(
        "{HEAD}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Call Subroutine(s); Global.b = 9; }} }}\n\
             rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ If(Global.a > 3); Global.a = 10; Abort; End; Global.a += 1; Abort; }} }}\n"
    );
    let (out, n) = run(&src);
    assert_eq!(n, 1, "{out}");
    assert!(!out.contains("Abort"), "{out}");
    assert!(out.contains("Else;"), "{out}");
    assert!(out.contains("Global.b = 9;"), "{out}");
}

#[test]
fn the_subroutines_after_it_are_renumbered() {
    let src = format!(
        "{HEAD}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Call Subroutine(s); Call Subroutine(t); Call Subroutine(t); }} }}\n\
             rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ Global.a += 5; }} }}\n\
             rule(\"t\") {{ event {{ Subroutine; t; }} actions {{ Global.b += 5; }} }}\n"
    );
    let mut d = Diagnostics::new();
    let mut p = parse_workshop(&src, 0, &mut d);
    assert_eq!(inline_single_calls(&mut p), 1);
    assert_eq!(p.subroutine_names, vec![Some("t".to_string())]);
    assert!(
        p.rules
            .iter()
            .any(|r| matches!(r.event, EventHeader::Subroutine(SubIdx(0))))
    );
}

const MAKE: &str =
    "Start Damage Modification(All Players(All Teams), All Players(All Teams), 50, None);";
const READ: &str = "Global.b = Last Damage Modification ID;";

fn one_call(caller: &str, body: &str) -> (String, usize) {
    run(&format!(
        "{HEAD}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {caller} }} }}\n\
             rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ {body} }} }}\n"
    ))
}

/// Callers and bodies with a counted jump: the call stays.
const JUMPS: &[(&str, &str)] = &[
    // The caller's jump over the call, under it, after it.
    (
        "Skip If(Global.a == 0, 2); Call Subroutine(s); Global.b = 1; Global.b += 1;",
        "Global.a += 1; Global.a += 2; Global.a += 3;",
    ),
    (
        "Skip If(Global.a == 0, 0); Call Subroutine(s); Global.b = 1;",
        "Global.a += 1;",
    ),
    (
        "Call Subroutine(s); Skip(1); Global.b = 1;",
        "Global.a += 1;",
    ),
    // A count worked out when it runs (OverPy's `switch`).
    (
        "Skip(Global.a); Call Subroutine(s); Global.b = 1;",
        "Global.a += 1;",
    ),
    // A disabled jump: the layout is kept all the same.
    (
        "disabled Skip(1); Call Subroutine(s); Global.b = 1;",
        "Global.a += 1;",
    ),
    // The body's jump, inside it or past its end.
    (
        "Call Subroutine(s); Global.b = 1;",
        "Skip If(Global.a == 0, 1); Global.a += 1;",
    ),
    (
        "Call Subroutine(s); Global.b = 1;",
        "Skip If(Global.a == 0, 2); Global.a += 1;",
    ),
    (
        "Call Subroutine(s);",
        "Skip If(Global.a == 0, 1); Global.a += 1; Abort If(Global.a > 2); Global.b = 1;",
    ),
    // A jump nested in a block.
    (
        "If(Global.a == 1); Skip(1); Global.b = 2; End; Call Subroutine(s);",
        "Global.a += 1;",
    ),
];

#[test]
fn a_counted_jump_in_the_caller_or_the_body_keeps_the_subroutine() {
    for (caller, body) in JUMPS {
        let (out, n) = one_call(caller, body);
        assert_eq!(n, 0, "{caller} / {body}: {out}");
    }
    // Without one, the same call is inlined.
    let (out, n) = one_call("Call Subroutine(s); Global.b = 1;", "Global.a += 1;");
    assert_eq!(n, 1, "{out}");
}

#[test]
fn a_last_value_the_body_makes_and_reads_itself_goes_with_it() {
    let (out, n) = one_call(
        "Call Subroutine(s); Global.a = 1;",
        &format!("{MAKE} {READ}"),
    );
    assert_eq!(n, 1, "{out}");
    // The caller reads it after the call, or the body reads it first:
    // the value would have crossed the call, which no row read.
    for (caller, body) in [
        (format!("Call Subroutine(s); {READ}"), MAKE.to_string()),
        (format!("{MAKE} Call Subroutine(s);"), READ.to_string()),
        ("Call Subroutine(s);".to_string(), format!("{READ} {MAKE}")),
    ] {
        let (out, n) = one_call(&caller, &body);
        assert_eq!(n, 0, "{caller} / {body}: {out}");
    }
}

#[test]
fn a_rule_near_the_size_limit_takes_nothing() {
    // About 100 KB of rule by the model: no room for the body.
    let big: String = (0..2500)
        .map(|i| format!("Global.a = Global.b + {i};"))
        .collect::<Vec<_>>()
        .join(" ");
    let (out, n) = one_call(&format!("{big} Call Subroutine(s);"), "Global.a += 1;");
    assert_eq!(n, 0, "{}", &out[..200]);
}

#[test]
fn a_body_that_would_cost_elements_in_place_stays() {
    // Each `Abort If(c)` becomes `If(Not c)` and its `End`: three of them
    // cost more than the call and the rule save.
    let three = "Abort If(Global.a == 1); Global.b = 1; Abort If(Global.a == 2); Global.b = 2; \
        Abort If(Global.a == 3); Global.b = 3;";
    let (out, n) = one_call("Call Subroutine(s);", three);
    assert_eq!(n, 0, "{out}");
    // One is paid for.
    let (out, n) = one_call(
        "Call Subroutine(s);",
        "Abort If(Global.a == 1); Global.b = 1;",
    );
    assert_eq!(n, 1, "{out}");
}

#[test]
fn code_after_two_branches_that_may_end_normally_is_never_copied() {
    // Copied into the `Else If` and the `Else`, `Global.a = 3` would cost
    // less than the call and the rule save; the subroutine stays all the
    // same (the module docs). With one such branch it goes there.
    let body = "If(Global.a == 1); Abort; Else If(Global.a == 2); Global.b = 1; Else; Global.b = 2; End; Global.a = 3;";
    let (out, n) = one_call("Call Subroutine(s);", body);
    assert_eq!(n, 0, "{out}");
    let one_open = "If(Global.a == 1); Abort; Else; Global.b = 2; End; Global.a = 3;";
    let (out, n) = one_call("Call Subroutine(s);", one_open);
    assert_eq!(n, 1, "{out}");
    assert!(out.contains("Global.a = 3;"), "{out}");
}

#[test]
fn a_loop_is_a_branch_that_may_end_normally() {
    // The `Else` holds a loop and no `Abort`: the code after the `If` goes
    // there, and the body is written in place.
    let (out, n) = one_call(
        "Call Subroutine(s); Global.b = 9;",
        "If(Global.a == 1); Abort; Else; While(Global.b < 3); Global.b += 1; End; End; Global.a = 4;",
    );
    assert_eq!(n, 1, "{out}");
    assert!(!out.contains("Abort"), "{out}");
    assert!(out.contains("Global.a = 4;"), "{out}");
}

#[test]
fn the_call_of_the_statements_in_place_is_noted() {
    let src = format!(
        "{HEAD}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Global.a = 1; Call Subroutine(s); }} }}\n\
             rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ Global.a += 5; Call Subroutine(t); }} }}\n\
             rule(\"t\") {{ event {{ Subroutine; t; }} actions {{ Global.b += 7; }} }}\n"
    );
    let mut d = Diagnostics::new();
    let mut p = parse_workshop(&src, 0, &mut d);
    let calls: Vec<Src> = p.rules[..2].iter().map(|r| r.actions[1].src()).collect();
    assert_eq!(inline_single_calls(&mut p), 2);
    let [_, five, seven] = &p.rules[0].actions[..] else {
        panic!("{:?}", p.rules[0].actions);
    };
    let call = |s: Src| {
        let found = p.in_place.iter().find(|x| x.0.index() == s.index());
        found.and_then(|x| x.1.index())
    };
    assert_eq!(call(five.src()), calls[0].index());
    assert_eq!(call(seven.src()), calls[1].index());
    assert_eq!(call(calls[1]), calls[0].index());
    assert_eq!(call(calls[0]), None);
    // What reports compare builds by stays.
    assert!(p.origins.iter().all(|o| o.parent.is_none()));
}
