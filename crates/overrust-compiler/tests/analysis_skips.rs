//! The static analysis on `Skip` and `Skip If`: what `--goal size` writes
//! for an `If` of one action, and hand-written Workshop text, against the
//! same program written with `If`.

use overrust_compiler::analysis::Level;
use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;

/// A finding: its code, confidence, message and place (byte offsets).
type Found = (&'static str, &'static str, String, (u32, u32));

fn found(diags: &Diagnostics) -> Vec<Found> {
    diags
        .list
        .iter()
        .filter_map(|d| {
            let k = d.confidence?;
            Some((d.code, k, d.message.clone(), (d.span.lo, d.span.hi)))
        })
        .collect()
}

fn options(goal: Goal) -> Options {
    Options {
        analysis: Level::All,
        stretches: true,
        goal,
        ..Options::default()
    }
}

const GOALS: [Goal; 3] = [Goal::Balanced, Goal::Speed, Goal::Size];

fn source(src: &str, goal: Goal) -> (String, Vec<Found>) {
    let (c, _) = compile_str("t.ovr", src, options(goal));
    let out = c.output.clone().unwrap_or_default();
    assert!(!out.is_empty(), "{:?}", c.diags);
    (out, found(&c.diags))
}

/// The findings of Workshop text as it stands: one rule on `event` with
/// `actions`, then `rest`.
fn text(event: &str, actions: &str, rest: &str) -> Vec<Found> {
    let src = format!(
        "variables {{ global: 0: x 1: b 2: c 3: i 4: log }}\nsubroutines {{ 0: sub }}\nrule(\"r\") {{ event {{ {event} }} actions {{\n{actions}\n}} }}\n{rest}"
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{src}", d.list);
    let c = compile_program(
        p,
        Options {
            optimize: false,
            ..options(Goal::Balanced)
        },
    );
    assert!(c.output.is_some(), "{:?}", c.diags);
    found(&c.diags)
}

fn global(actions: &str) -> Vec<Found> {
    text("Ongoing - Global;", actions, "")
}

fn has(f: &[Found], code: &str) -> bool {
    f.iter().any(|f| f.0 == code)
}

/// W0602's message says how much: the number apart from the rest.
fn split(f: &[Found]) -> (Vec<Found>, Vec<f64>) {
    let mut units = Vec::new();
    let mut rest = f.to_vec();
    for (code, _, m, _) in &mut rest {
        if *code == "W0602" {
            let (head, tail) = m
                .split_once("about ")
                .or_else(|| m.split_once("at least "))
                .expect("its message");
            let (n, tail) = tail.split_once(' ').expect("its message");
            units.push(n.parse().expect("a number"));
            *m = format!("{head}about N {tail}");
        }
    }
    (rest, units)
}

/// Same codes, messages and places.
fn same(one: &[Found], two: &[Found]) {
    assert_eq!(split(one).0, split(two).0);
}

fn units(f: &[Found]) -> f64 {
    split(f).1[0]
}

// ------------------------------------------------------------ every goal

const HEAVY: &str = "global n: Number = 0;
global arr: Array<Number> = [];
rule \"set\" on player_dealt_damage(team: All, player: All) { n = random_integer(0, 9); arr = []; }
rule \"heavy\" when n > 5 {
    for global i in 0..1100 { arr.push(i); if i % 100 == 99 { wait(0.016); } }
}
global i: Number = 0;
";

/// The size goal's `Skip If` is an action less a turn than `If` and `End`.
#[test]
fn a_heavy_loop_is_reported_at_every_goal() {
    let (_, default) = source(HEAVY, Goal::Balanced);
    assert!(has(&default, "W0602"), "{default:?}");
    for goal in GOALS {
        let (out, f) = source(HEAVY, goal);
        let size = goal == Goal::Size;
        assert_eq!(out.contains("Skip If("), size, "{out}");
        same(&default, &f);
        assert_eq!(units(&f), if size { 5227.0 } else { 6052.0 });
    }
}

/// `Skip If(.., True)` was read as a skip of an unknown count, so reads
/// after waits appeared on paths no run takes.
#[test]
fn a_size_build_adds_no_finding() {
    let src = "global x: Number = 0;
global y: Number = 0;
rule \"other\" { loop { x = 7; y = 7; wait(1); } }
rule \"r\" {
    x = 1;
    wait(0.25);
    if y == 3 { small_message(all_players(), \"three\"); }
    x = random_integer(1, 5);
    small_message(all_players(), x);
    small_message(all_players(), x);
}
";
    let (_, default) = source(src, Goal::Balanced);
    let (out, size) = source(src, Goal::Size);
    assert!(out.contains("Skip If("), "{out}");
    assert_eq!(default, size);
}

// ------------------------------------------------ Workshop text, W0602

/// `hand_if`, `hand_skip_if` and `hand_skip` of the report: the same loop
/// of 1,100 turns. Written on the same lines, so that the places compare.
#[test]
fn a_skip_if_over_a_wait_is_an_if_round_it() {
    let form = |open: &str, close: &str| {
        global(&format!(
            "For Global Variable(i, 0, 1100, 1);\nModify Global Variable(log, Append To Array, Global.i);\n{open}\nWait(0.016, Ignore Condition);\n{close}\nEnd;"
        ))
    };
    let with_if = form("If(Global.i % 100 == 99);", "End;");
    assert_eq!(units(&with_if), 6052.0);
    for count in ["1", "True"] {
        let skip = form(&format!("Skip If(Global.i % 100 != 99, {count});"), "");
        same(&with_if, &skip);
        assert_eq!(units(&skip), 5227.0);
    }
    // The wait never runs.
    let never = form("Skip(1);", "");
    same(&with_if, &never);
    assert_eq!(units(&never), 3852.0);
    // The wait always runs: no skip, or one that lands on it.
    assert!(!has(&form("", ""), "W0602"));
    assert!(!has(&form("Skip If(Global.b == 1, 0);", ""), "W0602"));
}

const LOOP: &str = "For Global Variable(i, 0, 800, 1);\nGlobal.x = Global.i;\nEnd;";
const WAIT: &str = "Wait(1, Ignore Condition);";

/// Whether two halves, each under the budget, with `between` them make a
/// stretch over it.
fn joined(between: &str) -> bool {
    has(&global(&format!("{LOOP}\n{between}\n{LOOP}")), "W0602")
}

#[test]
fn nested_skips() {
    assert!(!joined(WAIT));
    // Out of an `If`, past the wait after it (the skip counts its `End`).
    let out = |n: u32| format!("If(Global.b == 1);\nSkip({n});\nEnd;\n{WAIT}");
    assert!(!joined(&out(1)));
    assert!(joined(&out(2)));
    // Into an `If`, past the wait at its start, whatever its condition.
    assert!(joined(&format!(
        "Skip(2);\nIf(Global.b == 1);\n{WAIT}\nGlobal.b = 2;\nElse;\n{WAIT}\nEnd;"
    )));
    // To an `Else`, which goes on after the `End`; and past it.
    let to = |n: u32| format!("Skip({n});\nIf(Global.b == 1);\n{WAIT}\nElse;\n{WAIT}\nEnd;");
    assert!(joined(&to(2)));
    assert!(!joined(&to(3)));
    // A skip a skip goes past.
    assert!(joined(&format!(
        "Skip If(Global.b == 1, 1);\nSkip(1);\n{WAIT}"
    )));
    // Out of a loop.
    assert!(joined(&format!(
        "While(True);\nSkip If(Global.b == 1, 2);\n{WAIT}\nEnd;"
    )));
}

#[test]
fn computed_and_far_skips() {
    // A count known only when the rule runs: any landing.
    assert!(joined(&format!("Skip(Global.c);\n{WAIT}")));
    assert!(joined(&format!(
        "Skip If(Global.b == 1, Global.c);\n{WAIT}"
    )));
    assert!(!joined(&format!("Skip(3 - 3);\n{WAIT}")));
    assert!(joined(&format!("Skip(3 - 2);\n{WAIT}")));
    // Past the end of the rule: the second half does not run.
    assert!(!joined("Skip(100);"));
    assert!(joined("Skip If(Global.b == 1, 100);"));
    assert!(!joined(&format!("Skip If(Global.b == 1, 100);\n{WAIT}")));
}

/// The place is the heaviest statement; a `Skip If` and what it skips are
/// one, as the `If` is.
#[test]
fn the_place_is_the_skip_if_as_it_is_the_if() {
    let sub = "rule(\"s\") { event { Subroutine; sub; } actions { For Global Variable(i, 0, 1000, 1); Global.x = Global.i; End; } }";
    let form = |open: &str, close: &str| {
        let actions = format!("Global.b = 1;\n{open}\nCall Subroutine(sub);\n{close}");
        let f = text("Ongoing - Global;", &actions, sub);
        f.iter().find(|f| f.0 == "W0602").expect("W0602").3.0
    };
    let at = form("If(Global.b == 1);", "End;");
    assert_eq!(at, form("Skip If(Global.b != 1, 1);", ""));
    // Past the end it leaves the rule, and stands for no `If`.
    assert!(at < form("Skip If(Global.b != 1, 9);", ""));
}

// ------------------------------------------------- the other analyses

/// `action` behind a condition, written with `If`, with a count of 1 and
/// with `True`: the same findings, and `code` among them (`None`: there
/// are none).
fn alike(event: &str, parts: [&str; 3], rest: &str, code: Option<&str>) {
    let [before, action, after] = parts;
    let form = |open: &str, close: &str| {
        let f = text(
            event,
            &format!("{before}\n{open}\n{action}\n{close}\n{after}"),
            rest,
        );
        f.into_iter()
            .map(|(c, k, m, _)| (c, k, m))
            .collect::<Vec<_>>()
    };
    let with_if = form("If(Global.b == 1);", "End;");
    for count in ["1", "True"] {
        let skip = form(&format!("Skip If(Global.b != 1, {count});"), "");
        assert_eq!(with_if, skip, "{parts:?}");
    }
    match code {
        Some(c) => assert!(with_if.iter().any(|x| x.0 == c), "{c}: {with_if:?}"),
        None => assert!(with_if.is_empty(), "{with_if:?}"),
    }
}

const GLOBAL: &str = "Ongoing - Global;";

/// Another rule that changes the variables.
const OTHER: &str = "rule(\"o\") { event { Ongoing - Global; } actions { While(True); Global.x = 3; Global.b = 1; Wait(1, Ignore Condition); End; } }";

/// loops.rs (W0601): a wait after the skipped action is on every pass; a
/// skipped wait is not.
#[test]
fn waits_in_loops() {
    let parts = [
        "While(True);\nGlobal.c = 1;",
        "Global.x = 2;",
        "Wait(1, Ignore Condition);\nEnd;",
    ];
    alike(GLOBAL, parts, "", None);
    let parts = ["While(Global.c < 5);\nGlobal.c += 1;", WAIT, "End;"];
    alike(GLOBAL, parts, "", Some("W0601"));
}

/// vars.rs (W0608): a write after the skipped action is before every read.
#[test]
fn values_across_waits() {
    let read = "Small Message(All Players(All Teams), Global.x);";
    let written = format!("Global.x = 2;\n{read}");
    let parts = [
        "Global.x = 1;\nWait(1, Ignore Condition);",
        "Global.c = 2;",
        &written,
    ];
    alike(GLOBAL, parts, OTHER, None);
    alike(GLOBAL, ["Global.x = 1;", WAIT, read], OTHER, Some("W0608"));
}

/// events.rs (W0610, W0611): what is before a wait and what is after it.
#[test]
fn waits_in_event_rules() {
    let died = "Player Died; All; All;";
    let parts = ["Global.c = 1;", WAIT, "Global.x = Attacker;"];
    alike(died, parts, "", Some("W0610"));
    let parts = ["Global.x = Attacker;", "Global.c = 1;", WAIT];
    alike(died, parts, "", None);
    let dealt = "Player Dealt Damage; All; All;";
    alike(dealt, ["", WAIT, "Global.x = 1;"], "", Some("W0611"));
    // The abort is always run: the wait after it never is.
    let parts = ["", "Global.c = 1;", "Abort;\nWait(1, Ignore Condition);"];
    alike(dealt, parts, "", None);
}

/// resources.rs (W0605) and stability.rs (W0616): on every pass or not.
#[test]
fn creations_in_loops() {
    let hud = "Create HUD Text(All Players(All Teams), Global.c, Null, Null, Left, 0, White, White, White, Visible To and String, Default Visibility);";
    let after = format!("{hud}\n{WAIT}\nEnd;");
    alike(
        GLOBAL,
        ["While(True);", "Global.c = 1;", &after],
        "",
        Some("W0605"),
    );
    let after = format!("{WAIT}\nEnd;");
    alike(GLOBAL, ["While(True);", hud, &after], "", Some("W0605"));
    let before = "While(True);\nDestroy HUD Text(Last Text ID);";
    let after = format!("{hud}\n{WAIT}\nEnd;");
    alike(GLOBAL, [before, "Global.c = 1;", &after], "", Some("W0616"));
}

/// stability.rs: `Wait(True)` is a wait of 1 second, not of unknown length.
#[test]
fn a_text_remade_after_a_wait_of_true() {
    let remade = |wait: &str| {
        let f = global(&format!(
            "While(True);\nDestroy HUD Text(Last Text ID);\nCreate HUD Text(All Players(All Teams), Null, Null, Null, Left, 0, White, White, White, Visible To and String, Default Visibility);\nWait({wait}, Ignore Condition);\nEnd;"
        ));
        let f = f.into_iter().find(|f| f.0 == "W0616").expect("W0616");
        (f.1, f.2)
    };
    assert_eq!(remade("1").0, "proven");
    assert_eq!(remade("1"), remade("True"));
}

/// A `Loop` behind a condition runs the end into the start either way.
#[test]
fn a_loop_behind_a_condition_restarts_the_rule() {
    let form = |open: &str, close: &str| {
        global(&format!("{LOOP}\n{WAIT}\n{LOOP}\n{open}\nLoop;\n{close}"))
    };
    let with_if = form("If(Global.b == 1);", "End;");
    assert!(has(&with_if, "W0602"), "{with_if:?}");
    same(&with_if, &form("Skip If(Global.b != 1, 1);", ""));
}

// ------------------------------------------------------------- into loops

/// A skip into a loop: the rest of that turn and every turn after it run.
/// `Skip(1)` lands on the first action of the body, `Skip(2)` on the `End`.
#[test]
fn a_skip_into_a_loop_runs_its_turns() {
    for count in [1, 2] {
        let f = global(&format!(
            "Skip({count});\nFor Global Variable(i, 0, 1000, 1);\nGlobal.x = Global.i;\nEnd;"
        ));
        assert!(has(&f, "W0602"), "Skip({count}): {f:?}");
        assert!(units(&f) > 2000.0, "Skip({count}): {f:?}");
    }
}

// ------------------------------------------------------------------- Loop

/// The heavy loop of the report: two writes a turn, 1,100 turns.
const BUSY: &str =
    "For Global Variable(i, 0, 1100, 1);\nGlobal.x = Global.b + 1;\nGlobal.x = Global.b + 1;\nEnd;";

/// The one W0602 of a rule, and no W0601: its work has a bound.
fn bounded_and_heavy(f: &[Found]) -> f64 {
    assert!(has(f, "W0602"), "{f:?}");
    assert!(!has(f, "W0601"), "{f:?}");
    units(f)
}

/// Only a path that goes through a `Loop` without waiting runs the rule
/// without end. These loops are behind a wait, never taken or skipped.
#[test]
fn a_loop_nothing_reaches_without_waiting_keeps_the_warning() {
    let alone = bounded_and_heavy(&global(BUSY));
    for tail in [
        "If(Global.b == 1);\nWait(0.016, Ignore Condition);\nLoop;\nEnd;",
        "If(Global.b == 1);\nLoop If(False);\nEnd;",
        "If(Global.b == 1);\nSkip(1);\nLoop;\nEnd;",
    ] {
        let got = bounded_and_heavy(&global(&format!("{BUSY}\n{tail}")));
        assert!((alone..alone + 10.0).contains(&got), "{got}:\n{tail}");
    }
    // The same, a turn of an outer loop each: three of the heavy one.
    let got = bounded_and_heavy(&global(&format!(
        "For Global Variable(j, 0, 3, 1);\n{BUSY}\nIf(Global.b == 1);\nWait(0.016, Ignore Condition);\nLoop;\nEnd;\nEnd;"
    )));
    assert!((3.0 * alone..3.0 * alone + 30.0).contains(&got), "{got}");
}

/// A loop on the rule's conditions, where nothing can change them: they
/// hold, so `Loop If Condition Is False` never loops, inside an `If` or not.
#[test]
fn a_loop_the_conditions_rule_out_keeps_the_warning() {
    let form = |tail: &str| {
        let src = format!(
            "variables {{ global: 0: x 1: b 2: c 3: i }}\nrule(\"r\") {{ event {{ Ongoing - Global; }} conditions {{ Global.c == 0; }} actions {{\n{BUSY}\n{tail}\n}} }}"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}\n{src}", d.list);
        let o = Options {
            optimize: false,
            ..options(Goal::Balanced)
        };
        bounded_and_heavy(&found(&compile_program(p, o).diags))
    };
    form("If(Global.b == 1);\nLoop If Condition Is False;\nEnd;");
    form("Loop If Condition Is False;");
}

/// The report's program, as OverRust, at every goal.
#[test]
fn a_loop_behind_a_wait_keeps_the_warning_at_every_goal() {
    let src = "global x: Number = 0;
global b: Number = 0;
rule \"heavy\" {
    for global i in 0..1100 { x = b + 1; x = b + 1; }
    if b == 1 { wait(0.016); r#loop(); }
}
global i: Number = 0;
";
    for goal in GOALS {
        let (_, f) = source(src, goal);
        bounded_and_heavy(&f);
    }
}

/// A `Loop` that a wait-free path does reach runs the rule without end:
/// W0601 says so, in place of W0602.
#[test]
fn a_loop_reached_without_waiting_is_w0601() {
    for tail in [
        "Loop;",
        "If(Global.b == 1);\nLoop;\nEnd;",
        "Loop If(Global.b == 1);",
        "Skip If(Global.b == 1, 1);\nLoop;",
    ] {
        let f = global(&format!("{BUSY}\n{tail}"));
        assert!(has(&f, "W0601"), "{tail}: {f:?}");
        assert!(!has(&f, "W0602"), "{tail}: {f:?}");
    }
}

/// Following a skip can find a loop without a bound that W0601 does not
/// name (a `For` whose length is not known): the work of the paths that
/// take no jump is still reported.
#[test]
fn a_skip_loses_no_warning_to_a_for_of_unknown_length() {
    let f = global(&format!(
        "{BUSY}\nFor Global Variable(j, 0, Global.c, 1);\nSkip If(Global.b == 1, 1);\nWait(0.016, Ignore Condition);\nEnd;"
    ));
    assert!(has(&f, "W0602"), "{f:?}");
}

/// A `Loop` in a subroutine restarts the subroutine. One behind a wait
/// never returns to the caller: the stretches before its waits stand, also
/// when the caller has more to do after the call.
#[test]
fn a_loop_in_a_subroutine() {
    for body in [
        format!("{BUSY}\nWait(0.016, Ignore Condition);\nLoop;"),
        format!("Wait(0.016, Ignore Condition);\n{BUSY}\nWait(0.016, Ignore Condition);\nLoop;"),
    ] {
        let sub = format!("rule(\"s\") {{ event {{ Subroutine; sub; }} actions {{\n{body}\n}} }}");
        let f = text(
            "Ongoing - Global;",
            "Call Subroutine(sub);\nGlobal.x = 1;",
            &sub,
        );
        bounded_and_heavy(&f);
    }
}

// ------------------------------------------- Break, Continue, Abort, turns

/// What `Break` and `Continue` go to runs, whatever follows them in the
/// loop's body.
#[test]
fn break_and_continue_are_followed() {
    for (word, last) in [
        ("Break", "Loop;"),
        ("Continue", "Loop;"),
        ("Break", "Skip(2000);"),
        ("Continue", "Skip(2000);"),
        ("Break", "Abort;"),
    ] {
        let f = global(&format!(
            "Wait(0.016, Ignore Condition);\nFor Global Variable(j, 0, 10, 1);\nIf(Global.b == 1);\n{word};\nEnd;\nWait(0.016, Ignore Condition);\n{last}\nEnd;\n{BUSY}"
        ));
        bounded_and_heavy(&f);
    }
    // In a `While`, `Continue` goes back to its test: the work before it
    // runs on into the next turn.
    let f = global(&format!(
        "While(Global.b == 6);\nWait(0.016, Ignore Condition);\n{BUSY}\nIf(Global.b == 1);\nContinue;\nEnd;\nWait(0.016, Ignore Condition);\nEnd;"
    ));
    bounded_and_heavy(&f);
    let cycle = global(&format!(
        "While(Global.b == 6);\n{BUSY}\nContinue;\nWait(1, Ignore Condition);\nEnd;"
    ));
    assert!(has(&cycle, "W0601") && !has(&cycle, "W0602"), "{cycle:?}");
}

/// `Abort` in a subroutine returns to the caller: the work before it runs
/// on into the caller's, past a wait it goes round.
#[test]
fn an_abort_in_a_subroutine_returns() {
    let half = "For Global Variable(i, 0, 300, 1);\nGlobal.x = Global.b + 1;\nGlobal.x = Global.b + 1;\nEnd;";
    for abort in [
        "Abort;",
        "Abort If(Global.b == 1);",
        "Abort If Condition Is True;",
        "Abort If Condition Is False;",
    ] {
        let sub = format!(
            "rule(\"s\") {{ event {{ Subroutine; sub; }} actions {{\n{half}\n{abort}\nWait(1, Ignore Condition);\n}} }}"
        );
        let f = text(
            "Ongoing - Global;",
            &format!("Call Subroutine(sub);\n{half}"),
            &sub,
        );
        bounded_and_heavy(&f);
    }
}

/// A `Loop` reached only by further turns of a `For` restarts as often as
/// that `For` turns, in a subroutine too.
#[test]
fn restarts_by_turns_count_their_loop_only() {
    let turns = "Skip(3);\nFor Global Variable(j, 0, 300, 1);\nLoop;\nGlobal.x = Global.b;\nGlobal.c = Global.c + 1;\nEnd;";
    let sub = format!("rule(\"s\") {{ event {{ Subroutine; sub; }} actions {{\n{turns}\n}} }}");
    let half = "For Global Variable(i, 0, 420, 1);\nGlobal.x = Global.b + 1;\nGlobal.x = Global.b + 1;\nEnd;";
    let f = text(
        "Ongoing - Global;",
        &format!("{half}\nCall Subroutine(sub);"),
        &sub,
    );
    assert!(bounded_and_heavy(&f) > 2900.0, "{f:?}");
    // Loops behind waits are not part of it.
    let wait = "Wait(0.016, Ignore Condition);";
    let f = global(&format!(
        "Skip(3);\nFor Global Variable(j, 0, 3, 1);\nLoop;\nGlobal.x = 1;\nGlobal.c = Global.c + 1;\nEnd;\n{wait}\n{BUSY}\n{wait}\nFor Global Variable(k, 0, 400, 1);\nEnd;\n{wait}"
    ));
    assert!(bounded_and_heavy(&f) < 6000.0, "{f:?}");
}

/// A loop of unknown length that leaves the work without a bound, and
/// without a W0601, counts once; the other jumps are still followed.
#[test]
fn a_loop_of_unknown_length_counts_once() {
    let half = "For Global Variable(i, 0, 400, 1);\nGlobal.x = Global.b + 1;\nGlobal.x = Global.b + 1;\nEnd;";
    let wait = "Wait(0.016, Ignore Condition);";
    let unknown = format!(
        "For Global Variable(j, 0, Global.c, 1);\nSkip If(Global.b == 1, 1);\n{wait}\nEnd;\n{wait}"
    );
    // Joined round the `Loop`.
    let f = global(&format!(
        "{half}\n{wait}\n{unknown}\n{half}\nIf(Global.b == 2);\nLoop;\nEnd;\n{wait}"
    ));
    bounded_and_heavy(&f);
    // Joined past the skipped wait.
    let f = global(&format!(
        "{unknown}\n{half}\nSkip If(Global.b == 1, 1);\n{wait}\n{half}"
    ));
    bounded_and_heavy(&f);
    // The warning is at the heavy loop, not the one of unknown length.
    let at = |unknown: &str| {
        let f = global(&format!(
            "{unknown}\n{half}\nSkip If(Global.b == 1, 1);\n{wait}\n{half}"
        ));
        let at = f.iter().find(|f| f.0 == "W0602").expect("W0602").3.0;
        at - u32::try_from(unknown.len()).expect("short")
    };
    let known = "For Global Variable(j, 0, 3, 1);\nSkip If(Global.b == 1, 1);\n";
    assert_eq!(at(&unknown), at(&format!("{known}{wait}\nEnd;\n{wait}")));
}

/// With no conditions they always hold, waits or not.
#[test]
fn no_conditions_are_never_false() {
    let half = "For Global Variable(i, 0, 420, 1);\nGlobal.x = Global.b + 1;\nGlobal.x = Global.b + 1;\nEnd;";
    let f = global(&format!(
        "{half}\nWait(1, Ignore Condition);\n{half}\nLoop If Condition Is False;"
    ));
    assert!(!has(&f, "W0602"), "{f:?}");
}

/// A `Skip` into a `For` whose variable is set again before every return
/// to it never runs out of turns: no bound, and W0601 says so.
#[test]
fn a_for_entered_past_its_head_and_reset_has_no_bound() {
    let f = global(
        "Global.i = 0;\nSkip(3);\nFor Global Variable(i, 0, 3, 1);\nLoop;\nGlobal.x = 1;\nEnd;",
    );
    assert!(has(&f, "W0601"), "{f:?}");
    // Nothing sets it again: three turns.
    let f = global("Skip(3);\nFor Global Variable(i, 0, 3, 1);\nLoop;\nGlobal.x = 1;\nEnd;");
    assert!(!has(&f, "W0601"), "{f:?}");
}

/// Two `For`s on one variable, one after the other: the second runs only
/// once the first has ended, so it is not a writer between its turns.
#[test]
fn a_later_for_on_the_same_variable_does_not_reset_the_one_before() {
    let inner = "For Global Variable(log, 0, 10, 1);\nGlobal.x = 1;\nEnd;\nFor Global Variable(log, 0, 5, 1);\nGlobal.x = 1;\nEnd;";
    let f = global(&format!(
        "Skip(2);\nFor Global Variable(i, 0, 2, 1);\n{inner}\nEnd;"
    ));
    assert!(!has(&f, "W0601"), "{f:?}");
}

/// The stretches of a global rule and its W0602 message, under `budget`.
fn measured(actions: &str, budget: f64) -> (f64, Option<String>) {
    let src = format!(
        "variables {{ global: 0: x 1: b 2: c 3: i 4: log }}\nrule(\"r\") {{ event {{ Ongoing - Global; }} actions {{\n{actions}\n}} }}"
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{src}", d.list);
    let c = compile_program(
        p,
        Options {
            optimize: false,
            tick_budget: budget,
            ..options(Goal::Balanced)
        },
    );
    let message = found(&c.diags)
        .into_iter()
        .find(|f| f.0 == "W0602")
        .map(|f| f.2);
    (c.analysis.stretches[0].1, message)
}

/// The listing says unbounded under every budget; W0602 gives the floor.
#[test]
fn one_turn_of_an_unknown_loop_is_a_floor_not_the_figure() {
    let actions = "For Global Variable(log, 0, Global.c, 1);\nGlobal.x = 1;\nEnd;\nFor Global Variable(i, 0, 800, 1);\nGlobal.x = Global.b + 1;\nGlobal.x = Global.b + 1;\nEnd;";
    let (work, message) = measured(actions, 2000.0);
    assert!(work.is_infinite(), "{work}");
    let message = message.expect("W0602");
    assert!(message.contains("at least "), "{message}");
    assert!(message.contains("one turn of each loop"), "{message}");
    let (work, message) = measured(actions, 1e9);
    assert!(
        work.is_infinite() && message.is_none(),
        "{work} {message:?}"
    );
}

/// A step of 0 counts up and never arrives (check F1), a wait in the loop
/// or not; with the start at or past the stop there is no turn.
#[test]
fn a_for_with_a_step_of_0_has_no_known_end() {
    let around = |range: &str| {
        format!(
            "For Global Variable(log, {range}, 0);\n{BUSY}\nWait(0.016, Ignore Condition);\nEnd;"
        )
    };
    let f = global(&around("0, 3"));
    assert!(has(&f, "W0602") && !has(&f, "W0601"), "{f:?}");
    let f = global(&around("3, 3"));
    assert!(!has(&f, "W0602") && !has(&f, "W0601"), "{f:?}");
    let f = global("For Global Variable(log, 0, 3, 0);\nGlobal.x = 1;\nEnd;");
    assert!(has(&f, "W0601"), "{f:?}");
    let f = global("For Global Variable(log, 3, 3, 0);\nGlobal.x = 1;\nEnd;");
    assert!(!has(&f, "W0601"), "{f:?}");
}
