//! Calls nested in calls, where the function uses its argument more than
//! once: `f(f(f(x)))`. In memory each level is one expression that two
//! places share; written out, each level doubles the text. What compiling
//! does must follow the first and not the second. (One rule nested 24 deep
//! took 3.2 GB in v1.0.0-rc.9.)
//!
//! Nothing here is timed. A step that visits each use of a shared
//! expression has 2^30 visits to make at the depth these compile, or that
//! many copies to keep. (Much deeper, the hoisting pass still copies what is
//! shared: do not raise the depth without a cap on memory.)

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};

const DEEP: usize = 30;

const HEAD: &str = "global g: Number = 1;\nglobal o: Number;\nglobal b: Bool;\n\
                    global xs: [Number] = [1, 2, 3];\nglobal ys: [Number] = [];\n\
                    player k: Number = 0;\n\
                    fn f(x: Number) -> Number { x + x }\n\
                    fn t(x: Bool) -> Bool { (x && b) || !x }\n";

fn nest(f: &str, depth: usize, leaf: &str) -> String {
    format!(
        "{}{leaf}{}",
        format!("{f}(").repeat(depth),
        ")".repeat(depth)
    )
}

/// A program for each kind of place an expression goes.
fn programs(depth: usize) -> Vec<(&'static str, String)> {
    let e = nest("f", depth, "g");
    let rule = |body: String| format!("{HEAD}rule \"r\" {{ {body} }}\n");
    let players = "rule \"r\" on each_player(team: All, player: All)";
    vec![
        ("a set", rule(format!("o = {e};"))),
        ("its own variable", rule(format!("g = {e};"))),
        (
            "an if",
            rule(format!("if {e} > 3 {{ o = 1; }} else {{ o = 2; }}")),
        ),
        (
            "a while",
            rule(format!("while {e} < 100 {{ g += 1; wait(0.1); }}")),
        ),
        (
            "a loop's bound",
            rule(format!("for i in 0..{e} {{ o += i; }}")),
        ),
        (
            "a loop's body",
            rule(format!(
                "for i in 0..5 {{ o += {}; }}",
                nest("f", depth, "g + i")
            )),
        ),
        (
            "a live text",
            rule(format!(
                "create_hud_text(visible_to: all_players(), header: format!(\"a {{}}\", {e}));"
            )),
        ),
        (
            "a closure",
            rule(format!(
                "ys = xs.filter(|x| {} > 2);",
                nest("f", depth, "x")
            )),
        ),
        ("a let", rule(format!("let q = {e}; o = q; g = q + 1;"))),
        (
            "a random number",
            rule(format!("o = {};", nest("f", depth, "random_integer(1, 3)"))),
        ),
        ("a Bool", rule(format!("b = {};", nest("t", depth, "b")))),
        (
            "a condition",
            format!("{HEAD}rule \"r\" when {e} > 3 {{ o = 1; }}\n"),
        ),
        (
            "a player variable",
            format!(
                "{HEAD}{players} {{ event_player().k = {}; }}\n",
                nest("f", depth, "event_player().k")
            ),
        ),
    ]
}

fn options(goal: Goal) -> Options {
    Options {
        goal,
        ..Options::default()
    }
}

/// The same with a subroutine beside each, called twice, and with one that
/// has the nest itself and is called once: the passes that make, move in
/// and price subroutines look at every argument of the program.
fn with_subroutines(depth: usize) -> Vec<(&'static str, String)> {
    let sub = "#[subroutine]\nfn s() { g += 1; wait(0.5); small_message(all_players(), g); }\n";
    let calls = "rule \"calls\" { s(); wait(1); s(); }\n";
    let once = format!(
        "{HEAD}#[subroutine]\nfn s() {{ g = {}; }}\nrule \"r\" {{ o = {}; s(); }}\n",
        nest("f", depth, "o"),
        nest("f", depth, "g"),
    );
    let thrice: String = (0..3)
        .map(|i| {
            let e = nest("f", depth, "g");
            format!("rule \"r{i}\" {{ o = {e}; g = {e} + 1; o = {e}; }}\n")
        })
        .collect();
    programs(depth)
        .into_iter()
        .map(|(what, src)| (what, format!("{src}{sub}{calls}")))
        .chain([
            ("a body called once", once),
            ("a repeated block", format!("{HEAD}{thrice}")),
        ])
        .collect()
}

/// Each compiles, or is refused for its size, by every goal, and with the
/// accounting of `overrust stats` too.
#[test]
fn a_deep_nest_ends() {
    for (what, src) in programs(DEEP).into_iter().chain(with_subroutines(DEEP)) {
        for goal in [Goal::Balanced, Goal::Size, Goal::Speed] {
            for account in [false, true] {
                let opts = Options {
                    account,
                    ..options(goal)
                };
                let (c, _) = compile_str("t.ovr", &src, opts);
                let codes: Vec<&str> = c.diags.list.iter().map(|d| d.code).collect();
                let refused = codes.contains(&"E0501");
                assert_eq!(c.output.is_none(), refused, "{what}: {codes:?}");
            }
        }
    }
}

/// Without the optimiser too.
#[test]
fn a_deep_nest_is_refused_unoptimised() {
    for (what, src) in programs(DEEP).into_iter().chain(with_subroutines(DEEP)) {
        let opts = Options {
            optimize: false,
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", &src, opts);
        assert!(c.diags.list.iter().any(|d| d.code == "E0501"), "{what}");
    }
}

/// `o` after the rule has run.
fn result(text: &str) -> f64 {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let out = simulate(&p, &Config::default());
    assert!(out.stop.is_none(), "{:?}", out.stop);
    match out.globals.iter().find(|(name, _)| name == "o") {
        Some((_, Value::Num(n))) => *n,
        v => panic!("`o` is {v:?}"),
    }
}

/// The value is right at every depth.
#[test]
fn a_nest_that_fits_is_right() {
    for goal in [Goal::Balanced, Goal::Size, Goal::Speed] {
        for depth in [1, 5, 10, 20] {
            let src = format!("{HEAD}rule \"r\" {{ o = {}; }}\n", nest("f", depth, "g"));
            let (c, _) = compile_str("t.ovr", &src, options(goal));
            assert!(!c.diags.has_errors(), "{:?}", c.diags.list);
            let value = result(&c.output.expect("compiles"));
            assert_eq!(value, (1u64 << depth) as f64, "depth {depth}");
        }
    }
}
