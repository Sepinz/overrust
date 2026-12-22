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
            let (head, tail) = m.split_once("about ").expect("its message");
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
