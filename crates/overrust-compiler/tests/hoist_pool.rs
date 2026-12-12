//! Hoisted temporaries are a pool of global variables: a temporary is
//! free again after its last read, the pass leaves a slot of the 128 free,
//! and what it hoists still behaves as the program does without it.

use overrust_compiler::passes::Passes;
use overrust_compiler::{Compilation, Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::simulate;

const TICKS: u32 = 120;

fn build(src: &str, hoist: bool) -> Compilation {
    let opts = Options {
        passes: if hoist {
            Passes::default()
        } else {
            Passes::default().without("hoist")
        },
        ..Options::default()
    };
    let (c, _) = compile_str("pool.ovr", src, opts);
    assert!(c.output.is_some(), "does not compile: {:?}", c.diags.list);
    c
}

fn text(c: &Compilation) -> &str {
    c.output.as_deref().unwrap()
}

fn parse(ow: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// What the program shows in every default scenario: its messages.
fn messages(ow: &str) -> Vec<Vec<String>> {
    let p = parse(ow);
    ScenarioSet::default()
        .list()
        .into_iter()
        .map(|s| {
            simulate(&p, &s.config(TICKS))
                .effects
                .iter()
                .map(|e| {
                    e.args
                        .iter()
                        .map(|a| a.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .collect()
        })
        .collect()
}

fn globals(n: usize) -> String {
    (0..n)
        .map(|i| format!("global g{i}: Number = 0;\n"))
        .collect()
}

/// Two different expressions, each read twice, one pair after the other:
/// the second takes the first's temporary.
const SEQUENTIAL: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "p" on each_player {
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 11 + b * 13 + 17);
    small_message(event_player(), a * 11 + b * 13 + 17);
}
"#;

/// Both expressions read at once: two temporaries are live together.
const OVERLAPPING: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "p" on each_player {
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 11 + b * 13 + 17);
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 11 + b * 13 + 17);
}
"#;

/// The first pair is read before `a` changes, the second after: the same
/// text is two moves, and each must see its own value.
const CHANGES_BETWEEN: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "p" on each_player {
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 3 + b * 5 + 7);
    a = a + 1;
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 11 + b * 13 + 17);
    small_message(event_player(), a * 11 + b * 13 + 17);
}
"#;

#[test]
fn temporaries_are_reused_when_lifetimes_do_not_overlap() {
    let c = build(SEQUENTIAL, true);
    assert_eq!(c.alloc.hoisted_global, 1, "{}", text(&c));
    // `a` and `b` are slots 0 and 1: the temporary is slot 2, set twice.
    assert_eq!(
        text(&c).matches("Global._hoist2 =").count(),
        2,
        "{}",
        text(&c)
    );
    assert!(!text(&c).contains("_hoist3"), "{}", text(&c));
    assert!(c.counts.elements < build(SEQUENTIAL, false).counts.elements);
}

#[test]
fn overlapping_lifetimes_keep_separate_temporaries() {
    let c = build(OVERLAPPING, true);
    assert_eq!(c.alloc.hoisted_global, 2, "{}", text(&c));
    assert!(text(&c).contains("_hoist2") && text(&c).contains("_hoist3"));
}

#[test]
fn a_reused_temporary_holds_the_value_of_its_own_range() {
    for src in [SEQUENTIAL, OVERLAPPING, CHANGES_BETWEEN] {
        let with = messages(text(&build(src, true)));
        let without = messages(text(&build(src, false)));
        assert!(with.iter().any(|m| !m.is_empty()));
        assert_eq!(with, without, "{src}");
    }
}

/// The pass leaves a slot free: with one free, nothing is hoisted, and with
/// two, one temporary.
#[test]
fn nothing_is_hoisted_near_the_variable_limit() {
    let src = |n: usize| format!("{}{}", globals(n), SEQUENTIAL_BODY);
    let c = build(&src(127), true);
    assert_eq!(c.alloc.hoisted_global, 0, "{}", text(&c));
    assert!(!text(&c).contains("_hoist"));
    for n in 100..=126 {
        let c = build(&src(n), true);
        assert_eq!(c.alloc.hoisted_global, 1, "{n}");
        assert!(
            c.alloc.declared_global <= 127,
            "{n}: {}",
            c.alloc.declared_global
        );
    }
}

const SEQUENTIAL_BODY: &str = r#"
rule "p" on each_player {
    small_message(event_player(), g0 * 3 + g1 * 5 + 7);
    small_message(event_player(), g0 * 3 + g1 * 5 + 7);
    small_message(event_player(), g0 * 11 + g1 * 13 + 17);
    small_message(event_player(), g0 * 11 + g1 * 13 + 17);
}
"#;

#[test]
fn the_pool_never_fills_the_last_free_slot() {
    // Many independent expressions at once want many temporaries.
    let mut body = String::from("rule \"p\" on each_player {\n");
    for k in 0..6 {
        body.push_str(&format!(
            "    small_message(event_player(), g0 * {a} + g1 * {b} + {c});\n",
            a = 3 + k,
            b = 20 + k,
            c = 40 + k
        ));
    }
    for k in 0..6 {
        body.push_str(&format!(
            "    small_message(event_player(), g0 * {a} + g1 * {b} + {c});\n",
            a = 3 + k,
            b = 20 + k,
            c = 40 + k
        ));
    }
    body.push_str("}\n");
    for n in 116..=127 {
        let c = build(&format!("{}{}", globals(n), body), true);
        assert!(
            c.alloc.declared_global <= 127,
            "{n}: {}",
            c.alloc.declared_global
        );
        assert_eq!(
            messages(text(&c)),
            messages(text(&build(&format!("{}{}", globals(n), body), false))),
            "{n}"
        );
    }
}
