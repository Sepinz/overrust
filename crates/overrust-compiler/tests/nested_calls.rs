//! Calls nested in calls, where the function uses its argument more than
//! once: `f(f(f(x)))`. In memory each level is one expression that two
//! places share; written out, each level doubles the text. What compiling
//! does must follow the first and not the second. (One rule nested 24 deep
//! took 3.2 GB in v1.0.0-rc.9.)
//!
//! Nothing here is timed. A step that visits each use of a shared
//! expression has 2^60 visits to make at the depth these compile: the test
//! would not end.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::count::count;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};

const DEEP: usize = 60;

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

/// Far too large for the game: each is refused for its size, by every goal,
/// and with the accounting of `overrust stats` too.
#[test]
fn a_deep_nest_is_refused_for_its_size() {
    for (what, src) in programs(DEEP).into_iter().chain(with_subroutines(DEEP)) {
        for goal in [Goal::Balanced, Goal::Size, Goal::Speed] {
            for account in [false, true] {
                let opts = Options {
                    account,
                    ..options(goal)
                };
                let (c, _) = compile_str("t.ovr", &src, opts);
                let codes: Vec<&str> = c.diags.list.iter().map(|d| d.code).collect();
                assert!(codes.contains(&"E0501"), "{what}: {codes:?}");
                assert!(c.output.is_none(), "{what}");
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
fn result(text: &str) -> (f64, u32) {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let out = simulate(&p, &Config::default());
    assert!(out.stop.is_none(), "{:?}", out.stop);
    match out.globals.iter().find(|(name, _)| name == "o") {
        Some((_, Value::Num(n))) => (*n, count(&p).elements),
        v => panic!("`o` is {v:?}"),
    }
}

/// What repeats is computed once, at every depth: the value is right and
/// the program grows by a few elements a level. (Its text was 79,579 bytes
/// at depth 24 when a move made copies of what it changed, which the next
/// move no longer saw as one expression.)
#[test]
fn a_nest_that_fits_is_small_and_right() {
    for goal in [Goal::Balanced, Goal::Size, Goal::Speed] {
        for depth in [1, 5, 10, 20, 24] {
            let src = format!("{HEAD}rule \"r\" {{ o = {}; }}\n", nest("f", depth, "g"));
            let (c, _) = compile_str("t.ovr", &src, options(goal));
            assert!(!c.diags.has_errors(), "{:?}", c.diags.list);
            let (value, elements) = result(&c.output.expect("compiles"));
            assert_eq!(value, (1u64 << depth) as f64, "depth {depth}");
            assert!(elements < 600, "depth {depth}: {elements} elements");
        }
    }
}

/// An array function in the closure of another goes to a variable of its
/// own first, and one that is written twice goes to one variable. Each use
/// got a new one before: ten levels ran out of variables (E0500), and
/// twenty-five did not end.
#[test]
fn nested_array_functions_share_their_variables() {
    let head = "global xs: [Number] = [1, 2, 3];\nglobal ys: [Number] = [];\n\
                global o: Number;\n\
                fn a(x: [Number]) -> [Number] { x.map(|q| q + count_of(x)) }\n";
    for optimize in [true, false] {
        for depth in [1, 2, 6, 10, 16] {
            let e = nest("a", depth, "xs");
            let src = format!("{head}rule \"r\" {{ ys = {e}; o = ys[0] * 1000 + ys[2]; }}\n");
            let opts = Options {
                optimize,
                ..Options::default()
            };
            let (c, _) = compile_str("t.ovr", &src, opts);
            assert!(!c.diags.has_errors(), "{depth}: {:?}", c.diags.list);
            let (value, _) = result(&c.output.expect("compiles"));
            let added = (3 * depth) as f64;
            assert_eq!(value, (1.0 + added) * 1000.0 + 3.0 + added, "{depth}");
        }
    }
}
