//! The forms E01 added to `--goal size` do in the simulator what the numbers
//! did: each program is run before and after `run_read` and `run_steps`,
//! and before and after a whole build with `--goal size`. The step is written
//! `True` only where the control variable is proven to hold a number.

use super::{run_read, run_steps};
use crate::experimental::Experimental;
use crate::goal::Goal;
use crate::passes::Passes;
use crate::{Options, compile_program, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse::parse_workshop;
use overrust_workshop::sim::{Config, simulate};
use overrust_workshop::{EmitOptions, emit};

/// `actions` in a player's rule (globals `A`, `B`, `arr`; player variables
/// `P`, `list`).
fn program(actions: &str) -> Program {
    let src = format!(
        "variables {{ global: 0: A 1: B 2: arr player: 0: P 1: list }}\n\
         rule(\"t\") {{ event {{ Ongoing - Each Player; All; All; }} actions {{ {actions} }} }}"
    );
    parse(&src)
}

fn parse(src: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{src}: {:?}", d.list);
    p
}

/// What the run left behind and did to the game.
fn behaviour(p: &Program) -> String {
    let o = simulate(
        p,
        &Config {
            ticks: 120,
            ..Config::default()
        },
    );
    let effects: Vec<_> = o
        .effects
        .iter()
        .map(|e| (e.tick, e.action.0, &e.args))
        .collect();
    format!("{effects:?} {:?} {:?} {:?}", o.globals, o.players, o.stop)
}

/// What `--goal size` does to `p`, forms only.
fn shorten(p: &mut Program) -> u32 {
    run_read(p) + run_steps(p)
}

/// Runs `actions` as written and with [`shorten`], which must shorten `short`
/// literals, and as `--goal size` builds them. Returns what they did.
fn same(actions: &str, short: u32) -> String {
    let before = behaviour(&program(actions));
    assert_ne!(before, behaviour(&program("")), "nothing ran: {actions}");
    let mut p = program(actions);
    assert_eq!(shorten(&mut p), short, "{actions}");
    assert_eq!(before, behaviour(&p), "{actions}");
    let c = compile_program(
        program(actions),
        Options {
            goal: Goal::Size,
            ..Options::default()
        },
    );
    let built = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    assert_eq!(before, behaviour(&parse(&built)), "{actions}\n{built}");
    before
}

const BODY: &str = "Modify Global Variable(arr, Append To Array, Global.A);";

#[test]
fn a_for_with_a_short_step_counts_as_with_a_1() {
    for (start, stop) in [
        ("0", "4"),
        ("0", "0"),
        ("0", "1"),
        ("1", "0"),
        ("-3", "2"),
        ("-5", "-2"),
        ("5", "-5"),
        ("0.5", "3"),
        ("0", "300"),
        ("99990", "100000"),
        ("-100000", "-99990"),
        ("Global.B", "Global.B + 3"),
        ("0", "Count Of(Global.arr) + 1 - Global.A * 2 + 6"),
    ] {
        same(
            &format!(
                "Global.arr = Empty Array; For Global Variable(A, {start}, {stop}, 1); {BODY} End;"
            ),
            1,
        );
    }
}

#[test]
fn a_for_with_a_short_step_leaves_as_with_a_1() {
    for body in [
        "If(Global.A == 3); Break; End;",
        "If(Global.A == 3); Continue; End;",
        "If(Global.A % 2 == 0); Continue; End; If(Global.A > 6); Break; End;",
        // The body moves the control variable.
        "If(Global.A == 2); Global.A = 6; End;",
        // A wait between turns.
        "Wait(0.1, Ignore Condition);",
        // A loop in the loop, left and gone on with.
        "For Global Variable(B, 0, 5, 2); If(Global.B == 2); Continue; End; \
         If(Global.B == 4); Break; End; End;",
    ] {
        let head = "Global.arr = Empty Array; For Global Variable(A, 0, 10, 1);";
        same(&format!("{head} {body} {BODY} End;"), 1);
        same(&format!("{head} {BODY} {body} End;"), 1);
    }
    // A range no run would finish, left early.
    let out = same(
        &format!(
            "Global.arr = Empty Array; For Global Variable(A, 0, 1000000, 1); {BODY} \
             If(Global.A >= 7); Break; End; End;"
        ),
        1,
    );
    assert!(out.ends_with("None"), "{out}");
}

#[test]
fn a_step_that_is_not_a_literal_1_is_left_alone() {
    for (stop, step) in [
        ("6", "2"),
        ("-4", "-1"),
        ("3", "0.5"),
        ("6", "Global.B"),
        ("6", "Global.B + 1"),
        ("6", "Count Of(Global.arr) + 1"),
        // Up for ever (check F1): left by the Break.
        ("6", "0"),
    ] {
        same(
            &format!(
                "Global.arr = Empty Array; Global.B = 2; \
                 For Global Variable(A, 0, {stop}, {step}); {BODY} \
                 If(Count Of(Global.arr) > 20); Break; End; End;"
            ),
            0,
        );
    }
}

#[test]
fn a_player_array_at_a_short_index_changes_the_same_element() {
    let start = "Event Player.list = Array(10, 20, 30);";
    for op in ["=", "+=", "-=", "*=", "/=", "^="] {
        for at in ["0", "1"] {
            same(&format!("{start} Event Player.list[{at}] {op} 7;"), 1);
        }
        // Not a literal 0 or 1.
        same(
            &format!("{start} Global.B = 1; Event Player.list[Global.B] {op} 7;"),
            0,
        );
        same(&format!("{start} Event Player.list[2] {op} 7;"), 0);
    }
    // An array not made yet, one player's from another's rule, a value that
    // reads the element, and an element that is an array itself.
    same("Event Player.list[1] = 5;", 1);
    same("Event Player.P[0] += 5; Event Player.P[1] += 6;", 2);
    same(
        &format!("{start} Host Player.list[1] = Slot Of(Event Player) + 40;"),
        1,
    );
    same(
        &format!(
            "{start} Event Player.list[0] = Event Player.list[1] + 5; \
             Event Player.list[1] += Event Player.list[0];"
        ),
        // The two indexes read are `Value In Array`'s, short before E01.
        4,
    );
    same(
        "Event Player.list = Array(Array(1, 2), 3); \
         Modify Player Variable At Index(Event Player, list, 0, Append To Array, 9);",
        1,
    );
}

/// The default and speed goals write the same forms as the size goal (since
/// 2026-12-24), and `--no-opt=short-numbers` keeps the numbers at each.
#[test]
fn every_goal_writes_the_forms_and_no_opt_keeps_the_numbers() {
    let actions = "Event Player.list[0] = Count Of(All Players(All Teams)); \
        Event Player.list[1] += 5; Global.arr = Vector(1, 0, 1); \
        For Global Variable(A, 0, Count Of(All Players(All Teams)), 1); Global.B += 2; \
        Wait(5, Ignore Condition); End;";
    for goal in [Goal::Balanced, Goal::Speed, Goal::Size] {
        let build = |passes: Passes| {
            let opts = Options {
                goal,
                passes,
                ..Options::default()
            };
            let c = compile_program(program(actions), opts);
            c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list))
        };
        let o = build(Passes::default());
        for want in [
            "Event Player.list[False] = ",
            "Event Player.list[True] += 5;",
            "(All Teams), True);",
            // One Bool to a vector, and only a False y.
            "Vector(1, False, 1)",
        ] {
            assert!(o.contains(want), "{goal:?} {want}: {o}");
        }
        let o = build(Passes::default().without("short-numbers"));
        assert!(!o.contains("True") && !o.contains("False"), "{o}");
        assert!(o.contains("(All Teams), 1);"), "{o}");
        assert!(o.contains("Vector(1, 0, 1)"), "{o}");
    }
}

/// The printer and the parser agree on the forms: what `shorten` makes
/// is what a paste of it says.
#[test]
fn the_forms_survive_a_paste() {
    let mut p = program(&format!(
        "For Global Variable(A, 0, 4, 1); {BODY} End; Event Player.list[1] = 5;"
    ));
    assert_eq!(shorten(&mut p), 2);
    let text = emit(&p, EmitOptions::default());
    assert!(
        text.contains("For Global Variable(A, 0, 4, True);"),
        "{text}"
    );
    assert_eq!(behaviour(&p), behaviour(&parse(&text)));
}

/// The head of each `For Global Variable` in `text`.
fn heads(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("For Global Variable("))
        .collect()
}

fn size(p: Program) -> String {
    let c = compile_program(
        p,
        Options {
            goal: Goal::Size,
            ..Options::default()
        },
    );
    c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list))
}

fn ends<'t>(heads: &[&'t str], with: &str) -> Vec<&'t str> {
    let with = format!(", {with});");
    let ends = heads.iter().copied();
    ends.filter(|h| h.ends_with(&with)).collect()
}

/// The review's programs: a control variable that holds a Bool or a Null
/// when the step is added, by its start or by a write in the loop. The game
/// adding `True` to that was not read.
#[test]
fn a_step_added_to_a_bool_keeps_its_1() {
    let min = "global flag: Bool = false;\nglobal out: [Number];\n\
        rule \"g\" { let n = flag as Number; for i in n..3 { out.push(i + 0); } }";
    let d = "global flag1: Bool = true;\nglobal flag2: Bool = false;\nglobal out: [Number];\n\
        rule \"g1\" { for i in (flag1 && flag2) as Number..4 { out.push(i); } }\n\
        rule \"g2\" { for i in (flag1 || flag2) as Number..4 { out.push(i); } }\n\
        rule \"g3\" { for i in (if flag1 { flag2 as Number } else { 0 })..4 { out.push(i); } }\n\
        rule \"g4\" { for i in [flag1, flag2][0] as Number..4 { out.push(i); } }";
    let h = "global flag: Bool = true;\nglobal out: [Number];\n\
        rule \"g\" { for i in 0..4 { i = flag as Number; out.push(i); wait(0.1); } }";
    for (src, loops) in [(min, 1), (d, 4), (h, 1)] {
        let opts = Options {
            goal: Goal::Size,
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", src, opts);
        let o = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
        let heads = heads(&o);
        assert_eq!(heads.len(), loops, "{o}");
        assert_eq!(ends(&heads, "1"), heads, "{o}");
    }
}

/// `a.ow` and `b.ow` of the review, each loop alone.
#[test]
fn a_loop_not_proven_to_count_with_numbers_keeps_its_1() {
    for (before, start, stop, body) in [
        ("Global.B = True;", "Global.B", "4", ""),
        ("Global.B = Null;", "Global.B", "4", ""),
        (
            "Global.B = True;",
            "If-Then-Else(Global.B, True, 0)",
            "4",
            "",
        ),
        ("", "And(Global.B, Global.B)", "4", ""),
        ("", "First Of(Array(True, False))", "4", ""),
        ("Global.arr = Array(True);", "Global.arr[0]", "4", ""),
        ("", "Global.B == 0", "4", ""),
        ("", "Not(Global.B)", "3", ""),
        ("", "Is Game In Progress", "3", ""),
        ("", "Null", "3", ""),
        ("", "Null + 0", "3", ""),
        ("", "Event Player.P", "3", ""),
        ("Global.B = True;", "0", "Global.B", ""),
        ("", "0", "Event Player.P", ""),
        ("", "0", "4", "Global.A = True;"),
        ("", "0", "4", "Global.A = Global.A > 1;"),
        ("", "0", "4", "Global.A = Null;"),
        ("Global.A[0] = 1;", "0", "4", ""),
    ] {
        let p = program(&format!(
            "{before} For Global Variable(A, {start}, {stop}, 1); {body} {BODY} \
             If(Count Of(Global.arr) > 9); Break; End; End;"
        ));
        assert_eq!(
            run_steps(&mut p.clone()),
            0,
            "{before} {start} {stop} {body}"
        );
        let o = size(p);
        assert!(ends(&heads(&o), "True").is_empty(), "{o}");
    }
}

#[test]
fn every_write_to_the_control_variable_is_asked() {
    let two = |first: &str, second: &str| {
        let mut p = program(&format!(
            "For Global Variable(A, 0, 4, 1); {BODY} End; \
             For Global Variable({first}, {second}, 4, 1); {BODY} End;"
        ));
        run_steps(&mut p)
    };
    assert_eq!(two("A", "2"), 2);
    // The other loop over it starts from a Bool: neither.
    assert_eq!(two("A", "Global.arr == 2"), 0);
    // Another variable's does not matter.
    assert_eq!(two("B", "Global.arr == 2"), 1);

    let rule = |event: &str, actions: &str| {
        format!("rule(\"r\") {{ event {{ {event} }} actions {{ {actions} }} }}\n")
    };
    let vars = "variables { global: 0: A 1: B 2: arr }\nsubroutines { 0: Sub }\n";
    let waits = "For Global Variable(A, 0, 4, 1); Wait(0.1, Ignore Condition); End;";
    let calls = "For Global Variable(A, 0, 4, 1); Call Subroutine(Sub); End;";
    for (value, want) in [("2", 1), ("Global.B == 2", 0), ("Null", 0)] {
        for (this, event) in [
            // Another rule writes it during the wait.
            (waits, "Ongoing - Each Player; All; All;"),
            (calls, "Subroutine; Sub;"),
        ] {
            let write = format!("Global.A = {value};");
            let text = format!(
                "{vars}{}{}",
                rule("Ongoing - Global;", this),
                rule(event, &write)
            );
            assert_eq!(run_steps(&mut parse(&text)), want, "{text}");
        }
    }
}

/// The flag writes the step under the same proof, so that with `--goal
/// size` it never gives more elements than the goal alone.
#[test]
fn the_flag_writes_the_step_too() {
    let text = format!(
        "For Global Variable(A, 0, 4, 1); {BODY} End; \
         For Global Variable(B, Global.arr == 0, 4, 1); {BODY} End;"
    );
    let build = |goal, flag| {
        let mut opts = Options {
            goal,
            ..Options::default()
        };
        if flag {
            opts.experimental = Experimental::only("const-forms");
        }
        let c = compile_program(program(&text), opts);
        let elements = c.counts.elements;
        let o = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
        (o, elements)
    };
    for (goal, flag) in [
        (Goal::Size, false),
        (Goal::Size, true),
        (Goal::Balanced, false),
        (Goal::Balanced, true),
    ] {
        let (o, _) = build(goal, flag);
        assert_eq!(ends(&heads(&o), "True").len(), 1, "{o}");
        assert_eq!(ends(&heads(&o), "1").len(), 1, "{o}");
    }
    assert!(build(Goal::Size, true).1 <= build(Goal::Size, false).1);
}
