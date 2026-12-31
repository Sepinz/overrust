//! Constants of a type the place does not take, which the game refused on
//! 2026-12-31 ("incompatible type after ..."): `Distance Between(0, ..)`,
//! `Not(Vector(0, 0, 1))` and `Vector(Null, False, 6)`. That a variable may hold
//! them is known from other pairs (2026-12-10), not from those pastes, which
//! were refused whole. A name typed `Any` brings one to such a place without a
//! word from the type checker, however the name is held.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};

/// (constant, type of the use, use of `x`, what the game refuses)
const REFUSED: [(&str, &str, &str, &str); 9] = [
    (
        "0",
        "Number",
        "distance_between(x, vector(1, 2, 3))",
        "Distance Between(0",
    ),
    (
        "7",
        "Number",
        "distance_between(vector(1, 2, 3), x)",
        ", 7)",
    ),
    // Read in the game later that day, a paste each; `false` is inferred.
    (
        "true",
        "Number",
        "distance_between(x, vector(1, 2, 3))",
        "Distance Between(True",
    ),
    (
        "false",
        "Number",
        "distance_between(x, vector(1, 2, 3))",
        "Distance Between(False",
    ),
    (
        "\"5\"",
        "Number",
        "distance_between(x, vector(1, 2, 3))",
        "Distance Between(Custom String",
    ),
    ("7", "Number", "x_component_of(x)", "X Component Of(7"),
    ("vector(0, 0, 1)", "Bool", "!x", "Not(Vector("),
    (
        "vector(4, 2, 3)",
        "Bool",
        "x && is_alive(host_player())",
        "(Vector(",
    ),
    ("null", "Vector", "vector(x, 5, 6)", "Vector(Null"),
];

/// Ways to hold the constant `V` for the use `U` of type `T`.
const HELD: [&str; 4] = [
    "global n: T;\nfn f(x: Any) -> T { U }\nrule \"r\" { n = f(V); }\n",
    "global n: T;\nrule \"r\" { let x: Any = V; n = U; }\n",
    "global n: T;\nconst x: Any = V;\nrule \"r\" { n = U; }\n",
    "global n: T;\nrule \"r\" { let x = V as Any; n = U; }\n",
];

fn options() -> Vec<Options> {
    let mut all: Vec<Options> = [Goal::Balanced, Goal::Size, Goal::Speed]
        .map(|goal| Options {
            goal,
            ..Options::default()
        })
        .into();
    all.push(Options {
        optimize: false,
        ..Options::default()
    });
    all
}

fn output(src: &str, o: Options) -> String {
    let c = compile_str("t.ovr", src, o).0;
    c.output
        .unwrap_or_else(|| panic!("{src}: {:?}", c.diags.list))
}

fn codes(src: &str) -> Vec<&'static str> {
    let c = compile_str("t.ovr", src, Options::default()).0;
    c.diags.list.iter().map(|d| d.code).collect()
}

fn number(out: &str, name: &str) -> f64 {
    let p = parse_workshop(out, 0, &mut Diagnostics::default());
    let o = simulate(&p, &Config::default());
    let g = o.globals.iter().find(|(n, _)| n == name);
    match g.map(|(_, v)| v) {
        Some(Value::Num(n)) => *n,
        v => panic!("{name}: {v:?} in {out}"),
    }
}

/// The line that uses the constant. `!Forward` and `Forward &&` are the short
/// forms of the vectors here.
fn use_line(out: &str) -> &str {
    out.lines()
        .find(|l| l.contains("Global.n = "))
        .unwrap_or_else(|| panic!("{out}"))
}

#[test]
fn a_constant_of_a_refused_type_goes_through_a_variable() {
    for (v, t, u, refused) in REFUSED {
        for held in HELD {
            let src = held.replace('U', u).replace('V', v).replace('T', t);
            for o in options() {
                let out = output(&src, o);
                let line = use_line(&out);
                assert!(line.contains("Global._"), "{src}{out}");
                assert!(!line.contains(refused), "{src}{out}");
                assert!(!line.contains("Forward"), "{src}{out}");
            }
        }
    }
}

#[test]
fn a_constant_of_the_right_type_stays_in_its_place() {
    for (v, t, u) in [
        (
            "vector(4, 2, 3)",
            "Number",
            "distance_between(x, vector(1, 2, 3))",
        ),
        ("true", "Bool", "!x && is_alive(host_player())"),
        // Taken by the game (2026-12-31).
        ("null", "Number", "distance_between(x, vector(1, 2, 3))"),
        ("true", "Vector", "vector(x, 5, 6)"),
        ("7", "Bool", "x && is_alive(host_player())"),
    ] {
        for held in HELD {
            let src = held.replace('U', u).replace('V', v).replace('T', t);
            for o in options() {
                let out = output(&src, o);
                assert!(!out.contains("_nest"), "{src}{out}");
            }
        }
    }
}

/// Two uses take one variable, in a player rule and in a subroutine too, and
/// the value is what it was.
#[test]
fn a_constant_used_twice_is_assigned_once() {
    let u = "distance_between(x, vector(3, 4, 0)) + distance_between(vector(0, 6, 8), x)";
    for src in [
        format!(
            "global n: Number;\nfn f(x: Any) -> Number {{ {u} }}\nrule \"r\" {{ n = f(0); }}\n"
        ),
        format!(
            "global n: Number;\nfn f(x: Any) -> Number {{ {u} }}\n\
             rule \"r\" on each_player(team: All, player: All) {{ n = f(0); }}\n"
        ),
        format!(
            "global n: Number;\nfn f(x: Any) -> Number {{ {u} }}\n\
             #[subroutine]\nfn s() {{ n = f(0); }}\nrule \"r\" {{ s(); }}\n\
             rule \"q\" {{ wait(1); s(); }}\n"
        ),
    ] {
        for o in options() {
            let out = output(&src, o);
            let first = out.split_once("Global._nest").expect("a temporary").1;
            let name = format!("Global._nest{}", &first[..1]);
            assert_eq!(
                out.matches("Global._nest").count(),
                out.matches(&name).count(),
                "{out}"
            );
            // The distance from a number is the number (e26.ow P2), so 0,
            // and (0, 6, 8) is 10 from the zero vector, as 0 is taken there.
            assert!((number(&out, "n") - 10.0).abs() < 1e-6, "{out}");
        }
    }
}

/// No action can come before these, or run again with them.
#[test]
fn where_no_variable_can_come_first_it_is_an_error() {
    for body in [
        "rule \"r\" when f(0) > 1 { n = 1; }\n",
        "rule \"r\" { wait_until(f(0) > 1, 5); }\n",
        "rule \"r\" { while f(0) > n { wait(1); } }\n",
        "rule \"r\" { create_hud_text(all_players(), f(0), \"\", \"\", Top, 0, Color::White, \
         Color::White, Color::White, VisibleToAndString, DefaultVisibility); }\n",
    ] {
        let src = format!(
            "global n: Number;\nfn f(x: Any) -> Number {{ distance_between(x, vector(1, 2, 3)) }}\n{body}"
        );
        assert!(codes(&src).contains(&"E0536"), "{src}{:?}", codes(&src));
    }
}

/// A random value of the wrong type is drawn at each of its uses.
#[test]
fn a_random_value_moved_for_its_type_is_drawn_at_each_use() {
    let v = "abs(vector(random_real(0, 1), 0, 0) as Any as Number)";
    let src = format!("global o: Any;\nrule \"r\" {{ o = {v} + {v}; }}\n");
    for o in options() {
        let out = output(&src, o);
        assert_eq!(out.matches("Random Real(").count(), 2, "{out}");
    }
}
