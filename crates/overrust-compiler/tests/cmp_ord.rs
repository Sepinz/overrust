//! `--goal size` writes an ordered 0 as `Null` only beside a proved number
//! (`cmpord`, `numproof`), through the whole compiler. The simulator takes
//! `Null` for 0 beside anything, so a wrong rewrite looks the same to
//! `compare`: these read the emitted text. OverPy source matters most, its
//! variables have no types at all.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::{Diagnostics, SourceMap};
use std::path::Path;

fn options(goal: Goal) -> Options {
    Options {
        goal,
        ..Options::default()
    }
}

fn opy(src: &str, goal: Goal) -> String {
    let mut sm = SourceMap::new();
    let file = sm.add("main.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("nothing to include".into());
    let p =
        overrust_compiler::overpy::compile(&mut sm, file, Path::new("main.opy"), &mut load, &mut d);
    assert!(!d.has_errors(), "{src}: {:?}", d.list);
    let c = compile_program(p, options(goal));
    assert!(!c.diags.has_errors(), "{src}: {:?}", c.diags.list);
    c.output.expect("compiles")
}

fn ovr(src: &str, goal: Goal) -> String {
    let (c, _) = compile_str("t.ovr", src, options(goal));
    assert!(!c.diags.has_errors(), "{src}: {:?}", c.diags.list);
    c.output.expect("compiles")
}

/// The ordered comparisons with 0 and with `Null` in a text: (long, short).
fn ordered(text: &str) -> (usize, usize) {
    let count = |zero: &str| {
        ["<", "<=", ">", ">="]
            .iter()
            .map(|op| {
                [";", ")", ",", " "]
                    .iter()
                    .map(|end| text.matches(&format!(" {op} {zero}{end}")).count())
                    .sum::<usize>()
                    + text.matches(&format!("{zero} {op} ")).count()
            })
            .sum()
    };
    (count("0"), count("Null"))
}

/// An OverPy program that writes `value` to the global `x` in one rule and
/// orders it against 0 in another.
fn opy_with(value: &str) -> String {
    format!(
        "globalvar x\nglobalvar y\nglobalvar r\nplayervar p\n\
         rule \"w\":\n    @Event eachPlayer\n    @Condition eventPlayer.isAlive()\n    x = {value}\n\
         rule \"c\":\n    @Event eachPlayer\n    @Condition eventPlayer.isCrouching()\n    r = x < 0\n"
    )
}

#[test]
fn an_overpy_variable_that_holds_only_numbers_is_written_short() {
    for value in [
        "3",
        "x + 1",
        "getTotalTimeElapsed()",
        "len(getAllPlayers())",
    ] {
        let src = opy_with(value);
        let text = opy(&src, Goal::Size);
        assert_eq!(ordered(&text), (0, 1), "{value}: {text}");
        for goal in [Goal::Balanced, Goal::Speed] {
            let text = opy(&src, goal);
            assert_eq!(ordered(&text), (1, 0), "{value}: {text}");
        }
    }
}

#[test]
fn an_overpy_variable_that_may_hold_anything_else_keeps_its_0() {
    for value in [
        "true",
        "false",
        "null",
        "eventPlayer.isAlive()",
        "eventPlayer",
        "hostPlayer",
        "vect(1, 2, 3)",
        "eventPlayer.getPosition()",
        "[]",
        "[1, 2, 3]",
        "getAllPlayers()",
        "\"a\"",
        "y == 1",
        // Of a player who may be missing.
        "hostPlayer.p",
        "y[1]",
        "eventPlayer.getHealth()",
        "x + vect(1, 2, 3)",
        "not y",
    ] {
        let text = opy(&opy_with(value), Goal::Size);
        assert_eq!(ordered(&text), (1, 0), "{value}: {text}");
    }
}

#[test]
fn an_overpy_value_that_is_no_proved_number_keeps_its_0() {
    for operand in [
        "eventPlayer.isAlive()",
        "eventPlayer",
        "eventPlayer.getPosition()",
        "eventPlayer.getHealth()",
        "getAllPlayers()",
        "hostPlayer.p",
        "y[1]",
        "null",
    ] {
        let text = opy(
            &format!(
                "globalvar y\nglobalvar r\nplayervar p\n\
                 rule \"c\":\n    @Event eachPlayer\n    @Condition eventPlayer.isCrouching()\n    r = {operand} > 0\n"
            ),
            Goal::Size,
        );
        let line = text.lines().find(|l| l.contains("Global.r = "));
        assert!(
            line.is_some_and(|l| l.ends_with(" > 0;")),
            "{operand}: {text}"
        );
    }
}

/// A player variable is a number only if no rule stores anything else in it,
/// of whichever player.
#[test]
fn an_overpy_player_variable_counts_every_write() {
    for (write, zeros) in [
        ("eventPlayer.p = 3", (0, 1)),
        ("eventPlayer.p += 1", (0, 1)),
        ("eventPlayer.p = true", (1, 0)),
        ("hostPlayer.p = false", (1, 0)),
        ("getAllPlayers().p = null", (1, 0)),
        ("eventPlayer.p[1] = 3", (1, 0)),
        ("eventPlayer.p.append(3)", (1, 0)),
    ] {
        let src = format!(
            "globalvar r\nplayervar p\n\
             rule \"w\":\n    @Event eachPlayer\n    @Condition eventPlayer.isAlive()\n    {write}\n\
             rule \"c\":\n    @Event eachPlayer\n    @Condition eventPlayer.isCrouching()\n    r = eventPlayer.p < 0\n"
        );
        let text = opy(&src, Goal::Size);
        assert_eq!(ordered(&text), zeros, "{write}: {text}");
    }
}

/// An OverRust program whose `Number` is given `value`.
fn ovr_with(value: &str) -> String {
    format!(
        "global x: Number = 0;\nglobal b: Bool = false;\nglobal any: Array<Any> = [];\nglobal r: Bool = false;\n\
         rule \"w\" on ongoing_each_player when event_player().is_alive() {{ x = {value}; }}\n\
         rule \"c\" on ongoing_each_player when event_player().is_crouching() {{ r = x < 0; }}\n"
    )
}

#[test]
fn a_declared_number_is_no_proof() {
    let text = ovr(&ovr_with("x + 1"), Goal::Size);
    assert_eq!(ordered(&text), (0, 1), "{text}");
    for value in [
        "true as Number",
        "b as Number",
        "(x == 1) as Number",
        "event_player() as Any as Number",
        "vector(1, 2, 3) as Any as Number",
        "[] as Number",
        "any[0]",
        "any[0] as Number",
    ] {
        let text = ovr(&ovr_with(value), Goal::Size);
        assert_eq!(ordered(&text), (1, 0), "{value}: {text}");
    }
}
