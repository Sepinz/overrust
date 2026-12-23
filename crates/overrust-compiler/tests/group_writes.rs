//! A value must not move into an assignment to several players when it
//! reads the variable written: the game works it out again for each player
//! and sees the earlier writes (E16, sitting of 2026-12-23). The simulator
//! does not show the difference at the time of writing, so these tests
//! read the written text.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};

const HEAD: &str = "player n: Number = 0;
player m: Number = 0;
player ps: [Number] = [];
global gs: [Player] = [];
global any: Any = 0;
global one: Player = host_player();
fn give(p: Any, v: Number) { p.n = v; }
fn claim(p: Any, v: Number) { (p as Player).n = v; }
fn set(p: Player, v: Number) { p.n = v; }
fn mark(p: Player) { p.m = 1; }
";

fn options() -> Vec<(&'static str, Options)> {
    let goal = |goal| Options {
        goal,
        ..Options::default()
    };
    vec![
        ("default", Options::default()),
        ("speed", goal(Goal::Speed)),
        ("size", goal(Goal::Size)),
        ("rate 0", goal(Goal::Rate(0.0))),
    ]
}

/// The lines of the rule `body` makes, without indentation.
fn lines(body: &str, opts: Options) -> Vec<String> {
    let src = format!("{HEAD}rule \"r\" {{\n    wait(1);\n    {body}\n}}\n");
    let c = compile_str("t.ovr", &src, opts).0;
    let out = c.output.unwrap_or_else(|| panic!("{body}: {:?}", c.diags));
    let at = out.find("rule(\"r\")").expect("the rule");
    out[at..].lines().map(|l| l.trim().to_string()).collect()
}

/// The value of the last assignment to `var` of a player.
fn written(lines: &[String], var: &str) -> String {
    let named = |l: &&String| l.contains(&format!(".{var} ")) || l.contains(&format!(".{var}["));
    let line = lines.iter().rfind(|l| named(l) && l.contains("= "));
    let line = line.unwrap_or_else(|| panic!("no write of {var}: {lines:#?}"));
    line.split_once("= ").expect("an assignment").1.to_string()
}

#[test]
fn a_read_of_the_variable_stays_before_a_write_to_a_group() {
    for body in [
        "let v = (gs as Any).n + 5; gs.n = v;",
        "let v = host_player().n * 2; gs.n = v;",
        "let v = first_of(gs).n; gs.n = v + 1;",
        "let a = host_player().n; let c = a * 2; gs.n = c + 1;",
        "let v = host_player().n; gs.n += v;",
        "let v = host_player().n; any.n = v;",
        "let v = host_player().n; all_players().n = v;",
        "let v = host_player().n; gs.filter(|p| p.m > 3).n = v;",
        "let who = all_players(); let v = host_player().n; who.n = v;",
        "give(gs, (gs as Any).n + 5);",
        // `as Player` claims one player; `any` may hold several.
        "claim(gs, host_player().n + 5);",
        "let v = host_player().n; (any as Player).n = v;",
        "set(any as Player, 1); let v = host_player().n; any.n = v;",
        "let v = host_player().n; any.n = v; set(any as Player, any.n);",
        // What a `Player` was set to is not one player under other names.
        "mark(any); give(any, host_player().n + 5);",
        "let p: Player = any; p.m = 1; let who = any; let v = host_player().n; who.n = v;",
        "let p: Player = gs as Any; p.m = 1; let who = gs as Any; let v = host_player().n; who.n = v;",
    ] {
        for (what, opts) in options() {
            let l = lines(body, opts);
            let v = written(&l, "n");
            assert!(!v.contains(".n"), "{what}: {body}\n{l:#?}");
        }
    }
}

#[test]
fn so_does_a_read_for_an_element_of_a_group_and_its_index() {
    for body in [
        "let v = host_player().ps[1] + 5; gs.ps[1] = v;",
        "let v = host_player().ps[1]; gs.ps[1] += v;",
        "let k = host_player().ps[0]; gs.ps[k] = 3;",
    ] {
        for (what, opts) in options() {
            let l = lines(body, opts);
            let reads = l.iter().filter(|x| x.contains("Host Player.ps"));
            for r in reads {
                assert!(!r.contains("gs.ps"), "{what}: {body}\n{l:#?}");
            }
        }
    }
}

/// What reads another variable is the same for every player, and one
/// player is written once: these stay as short as they were.
#[test]
fn other_values_and_one_player_still_take_the_value() {
    for (body, var, reads) in [
        ("let v = gs[0].n + 5; gs[0].n = v * 2;", "n", ".n + 5"),
        ("let v = gs[1].n + 5; gs[1 + 0].n = v * 2;", "n", ".n + 5"),
        (
            "let v = one.n + 5; gs.sorted(|p| p.m)[0].n = v;",
            "n",
            "Global.one.n + 5",
        ),
        (
            "let v = host_player().m * 2; gs.n = v;",
            "n",
            "Host Player.m",
        ),
        ("let v = one.n + 5; one.n = v * 2;", "n", "Global.one.n"),
        (
            "let v = host_player().n + 5; host_player().n = v * 2;",
            "n",
            "Host Player.n",
        ),
        (
            "let p = gs[1]; let v = p.n + 5; p.n = v * 2;",
            "n",
            ".n + 5",
        ),
        (
            "for p in gs { let v = p.n + 5; p.n = v * 2; }",
            "n",
            ".n + 5",
        ),
    ] {
        for (what, opts) in options() {
            let l = lines(body, opts);
            assert!(written(&l, var).contains(reads), "{what}: {body}\n{l:#?}");
        }
    }
}

/// Hoisting never moved such a value: a range that writes a variable the
/// value reads is not hoisted over, its last statement included.
#[test]
fn hoisting_leaves_a_direct_group_write_alone() {
    let body = "gs.m = (gs as Any).n * 3 + 7; gs.n = (gs as Any).n * 3 + 7;
    gs.n = (gs as Any).n * 3 + 7;";
    for (what, opts) in options() {
        let l = lines(body, opts);
        assert!(written(&l, "n").contains("gs.n * 3"), "{what}\n{l:#?}");
    }
}
