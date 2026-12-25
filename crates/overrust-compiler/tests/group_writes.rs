//! A value must not move into an assignment to several players when it
//! reads the variable written: in game they then do not all get one value
//! (E16 and E17, sittings of 2026-12-23).

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, simulate};

const HEAD: &str = "player n: Number = 0;
player m: Number = 0;
player ps: [Number] = [];
global gs: [Player] = [];
global any: Any = 0;
global one: Player = host_player();
global two: Any = 0;
global at_start: Any = all_players();
fn give(p: Any, v: Number) { p.n = v; }
fn claim(p: Any, v: Number) { (p as Player).n = v; }
fn set(p: Player, v: Number) { p.n = v; }
fn mark(p: Player) { p.m = 1; }
fn more(p: Player) -> Number { p.n + 5 }
fn whose() -> Player { any = all_players(); any }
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
    let src = format!(
        "{HEAD}rule \"held\" {{ any = gs; }}\nrule \"r\" {{\n    wait(1);\n    {body}\n}}\n"
    );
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
        // `as Player` and `as Any` claim; `any` may hold several.
        "set(gs as Any, host_player().n + 5);",
        "let who: Player = gs as Any; let v = host_player().n; who.n = v;",
        "let v = host_player().n; whose().n = v;",
        "let v = host_player().n; at_start.n = v;",
        "two = [gs]; let v = host_player().n; (two as [Player])[0].n = v;",
        "let v = host_player().n; players_in_slot(0).n = v;",
        "gs[1] = gs as Any; let v = host_player().n; gs[1].n = v;",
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
        // An array appended gives its elements: still no group in `gs`.
        (
            "gs.push(gs as Any); let v = host_player().n; gs[0].n = v;",
            "n",
            "Host Player.n",
        ),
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

/// The program that runs `body` with a different `n` on each player, and
/// shows what they have after.
fn shown(body: &str, opts: Options) -> Program {
    let src = format!(
        "{HEAD}global seen: [Number] = [];\nrule \"r\" {{\n    wait(1);\n    gs = all_players();
    for i in 0..gs.len() {{ gs[i].n = (i + 1) * 100; gs[i].m = i; gs[i].ps = [i, i * 10 + 1]; }}
    any = gs; one = gs[0];\n    {body}\n    wait(1);
    seen = gs.map(|p| p.n * 1000 + p.ps[1]);
    small_message(all_players(), format!(\"{{}}\", seen[1]));\n}}\n"
    );
    let c = compile_str("t.ovr", &src, opts).0;
    let out = c.output.unwrap_or_else(|| panic!("{body}: {:?}", c.diags));
    let mut d = Diagnostics::new();
    let p = parse_workshop(&out, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{out}", d.list);
    p
}

/// The first world in which the two do not do the same.
fn differs(reference: &Program, other: &Program) -> Option<String> {
    let worlds = ScenarioSet::parse("all,bots").expect("scenarios").list();
    let worlds = worlds
        .into_iter()
        .map(|s| (s.name.to_string(), s.config(600)));
    let scripted = Config {
        ticks: 600,
        scripted: true,
        ..Config::default()
    };
    worlds
        .chain([("scripted".to_string(), scripted)])
        .find_map(|(name, cfg)| {
            let (x, y) = (simulate(reference, &cfg), simulate(other, &cfg));
            assert!(!x.effects.is_empty(), "nothing happens in {name}");
            difference(&x, &y).map(|d| format!("{name}, {d:?}"))
        })
}

fn unoptimised() -> Options {
    Options {
        optimize: false,
        ..Options::default()
    }
}

#[test]
fn every_goal_gives_the_players_what_the_source_says() {
    for body in [
        "let v = (gs as Any).n + 5; gs.n = v;",
        "let v = gs[1].n; gs.n = v + 1;",
        "let v = gs[0].n; any.n = v * 2;",
        "let k = gs[1].n; let c = k * 2; gs.n = c + 1;",
        "let v = gs[1].ps[1] + 5; gs.ps[1] = v;",
        "let k = gs[0].ps[0]; gs.ps[k] = 3;",
        "give(gs, (gs as Any).n + 5);",
        "claim(gs, gs[0].n + 5);",
        "set(gs as Any, gs[0].n + 5);",
        "mark(any); give(any, gs[0].n + 5);",
        "if gs[0].n > 3 { let v = gs[0].n + 1; gs.n = v; }",
        "for i in 0..3 { let v = gs[0].n + i; gs.n = v; wait(0.1); }",
        "gs.n = (gs as Any).n + 5;",
        "for p in gs { let v = p.n + 5; p.n = v * 2; }",
        "let v = one.n + 5; one.n = v * 2;",
    ] {
        let reference = shown(body, unoptimised());
        for (what, opts) in options() {
            assert_eq!(
                differs(&reference, &shown(body, opts)),
                None,
                "{what} {body}"
            );
        }
    }
}

/// A function's result is one value, as if a `let` had kept it.
#[test]
fn a_result_is_the_value_a_let_keeps() {
    let kept = shown("let v = more(gs[0]); gs.n = v;", unoptimised());
    let written = shown("gs.n = gs[0].n + 5;", unoptimised());
    assert!(differs(&kept, &written).is_some());
    for (what, opts) in options().into_iter().chain([("no-opt", unoptimised())]) {
        let result = shown("gs.n = more(gs[0]);", opts);
        assert_eq!(differs(&kept, &result), None, "{what}");
    }
}

/// The test above can fail: a value kept first and the same value written
/// in the assignment are two programs.
#[test]
fn a_value_kept_first_is_not_the_value_in_the_assignment() {
    let kept = shown("let v = gs[0].n + 5; gs.n = v;", unoptimised());
    let moved = shown("gs.n = gs[0].n + 5;", unoptimised());
    assert!(differs(&kept, &moved).is_some());
}
