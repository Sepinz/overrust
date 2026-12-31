//! The readings of the sitting of 2026-12-31 (e25, e26 and e28, each equal
//! in all its runs): what the game does with values of unlike kinds. Every
//! value was held in a variable. Each row is the reading, in the game's
//! words. Not here: `100 + 0.000015 == 100`, True in game and False in the
//! simulator, for which no rule is known (`num.eq-tolerance`).

use super::*;
use crate::parse::parse_workshop;

const VALUES: &str = "Global.n5 = 5; Global.a56 = Array(5, 6); Global.a12 = Array(1, 2); \
    Global.a07 = Array(0, 7); Global.none = Empty Array; Global.vec = Vector(3, 4, 5); \
    Global.vz = Vector(0, 0, 0); Global.txt = Custom String(\"5\"); Global.te = Custom String(\"\"); \
    Global.who = Host Player; Global.hero = Hero(Ana); Global.team = Team 1; Global.nul = Null; \
    Global.yes = True; Global.no = False; Global.v5 = Vector(5, 0, 0); \
    Global.origin = Vector(0, 0, 0); Global.p34 = Vector(3, 4, 0); Global.zero = 0; \
    Global.up1 = Vector(0, 0, 1); Global.txt0 = Custom String(\"0\"); \
    Global.far = Array(Vector(3, 4, 0));";

/// Runs one Custom String of three values and compares its text.
fn reads(row: &str, [a, b, c]: [&str; 3], want: &str) {
    let names = [
        "res", "n5", "a56", "a12", "a07", "none", "vec", "vz", "txt", "te", "who", "hero", "team",
        "nul", "yes", "no", "v5", "origin", "p34", "zero", "up1", "txt0", "far", "g",
    ];
    let vars: String = (names.iter().enumerate())
        .map(|(i, n)| format!("{i}: {n}\n"))
        .collect();
    let text = format!(
        "variables {{ global:\n{vars} }}\nrule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Wait(1, Ignore Condition); \
         {VALUES} Global.g = Remove From Array(Array(5, 6, 7, 5), Global.a56); \
         Global.res = Custom String(\"{{0}} / {{1}} / {{2}}\", {a}, {b}, {c}); }} }}"
    );
    let mut d = overrust_syntax::Diagnostics::new();
    let p = parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{row}: {:?}", d.list);
    let o = simulate(&p, &Config::from_start());
    let got = (o.globals.iter())
        .find(|(n, _)| n == "res")
        .map(|(_, v)| v.to_string())
        .unwrap_or_default();
    assert_eq!(got.trim_matches('"'), want, "{row}");
}

#[test]
fn comparisons_of_unlike_values() {
    for (row, x, want) in [
        (
            "K1",
            [
                "Global.a56 == Global.n5",
                "Global.a56 == 6",
                "Global.a12 == Global.yes",
            ],
            "False / False / True",
        ),
        (
            "K2",
            [
                "Global.a07 == Global.nul",
                "Global.a56 == Global.nul",
                "Global.none == Global.no",
            ],
            "False / False / True",
        ),
        (
            "K3",
            [
                "Global.a56 == Array(5, 6)",
                "Global.a56 == Array(5, 7)",
                "Global.a56 == Array(5, 6, 7)",
            ],
            "True / False / False",
        ),
        (
            "K4",
            [
                "Count Of(Global.g)",
                "Value In Array(Global.g, 0)",
                "Value In Array(Global.g, 1)",
            ],
            "1 / 7 / 0",
        ),
        (
            "K5",
            [
                "Global.yes == Global.who",
                "Global.yes == Global.txt",
                "1 == Global.who",
            ],
            "True / True / False",
        ),
        (
            "K6",
            [
                "Global.txt == Global.n5",
                "Global.vec == 3",
                "Global.who == 0",
            ],
            "False / False / False",
        ),
        (
            "K7",
            [
                "Global.yes == Vector(1, 0, 0)",
                "Global.yes == Global.hero",
                "Global.yes == Global.team",
            ],
            "True / True / True",
        ),
    ] {
        reads(row, x, want);
    }
}

#[test]
fn what_unlike_values_count_as_in_a_condition() {
    for (row, x, want) in [
        ("T0", ["n5", "zero", "nul"], "1 / 0 / 0"),
        ("T1", ["who", "hero", "team"], "1 / 1 / 1"),
        ("T2", ["vz", "vec", "up1"], "0 / 1 / 1"),
        ("T3", ["te", "txt", "txt0"], "0 / 1 / 1"),
        ("T4", ["none", "a07", "a56"], "0 / 0 / 1"),
    ] {
        let x = x.map(|v| format!("If-Then-Else(Not(Not(Global.{v})), 1, 0)"));
        reads(row, [&x[0], &x[1], &x[2]], want);
    }
    let o1 = [
        "Or(Global.who, Global.no) == Global.who",
        "Count Of(And(Global.yes, Global.a56))",
        "Or(Global.nul, Global.txt)",
    ];
    reads("O1", o1, "True / 2 / 5");
}

#[test]
fn unlike_values_as_numbers() {
    for (row, x, want) in [
        (
            "N0",
            [
                "Max(Global.n5, -9)",
                "Max(Global.yes, -9)",
                "Add(Global.n5, 10)",
            ],
            "5 / 1 / 15",
        ),
        (
            "N1",
            [
                "Max(Global.vec, -9)",
                "Max(Global.a56, -9)",
                "Max(Global.none, -9)",
            ],
            "0 / 5 / 0",
        ),
        (
            "N2",
            [
                "Max(Global.who, -9)",
                "Add(Global.who, 10)",
                "Max(Global.hero, -9)",
            ],
            "0 / 10 / 0",
        ),
        (
            "N3",
            [
                "Max(Global.txt, -9)",
                "Add(Global.txt, 10)",
                "Max(Global.team, -9)",
            ],
            "0 / 10 / 0",
        ),
    ] {
        reads(row, x, want);
    }
}

#[test]
fn unlike_values_as_points() {
    let far = |v: &str, to: &str| format!("Distance Between({v}, Global.{to})");
    for (row, x, want) in [
        (
            "P1",
            [
                "X Component Of(Global.n5)".into(),
                "Y Component Of(Global.n5)".into(),
                far("Global.n5", "v5"),
            ],
            "0 / 0 / 5",
        ),
        (
            "P2",
            ["zero", "nul", "yes"].map(|v| far(&format!("Global.{v}"), "p34")),
            "0 / 0 / 1",
        ),
        (
            "P3",
            ["txt", "far", "hero"].map(|v| far(&format!("Global.{v}"), "origin")),
            "0 / 5 / 0",
        ),
        (
            "e28 V1, L",
            [
                far("Global.txt", "p34"),
                far("Null", "p34"),
                far("Global.origin", "p34"),
            ],
            "0 / 0 / 5",
        ),
    ] {
        reads(row, [&x[0], &x[1], &x[2]], want);
    }
}
