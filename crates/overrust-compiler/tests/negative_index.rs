//! `arr[i] = arr[i] op y` at an index that may be negative.
//!
//! In game a read at -1 gives 0 (`array.negative-index`), a Set at -1
//! writes element 0 (`array.negative-write`), and a Modify at -1 reads and
//! writes element 0 (sitting 2026-12-21, E06 row A1: [10, 20, 30] with
//! `q[-1] += 5` gave [15, 20, 30]). So the assignment as written makes
//! element 0 `0 op y`, and one Modify makes it `element 0 op y`: the two
//! are the same only at an index that is not negative, and the rewrite is
//! made only where that is proved.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::by_name;
use overrust_workshop::sim::{Outcome, simulate};

fn every_mode() -> Vec<(&'static str, Options)> {
    let goal = |goal| Options {
        goal,
        ..Options::default()
    };
    vec![
        ("default", Options::default()),
        ("size", goal(Goal::Size)),
        ("speed", goal(Goal::Speed)),
        (
            "no-opt",
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
    ]
}

fn output(src: &str, opts: Options) -> String {
    let (c, _) = compile_str("t.ovr", src, opts);
    assert!(!c.diags.has_errors(), "{:?}\n{src}", c.diags.list);
    c.output.expect("compiles")
}

fn run(text: &str) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{text}", d.list);
    // Player rules start a second in.
    simulate(&p, &by_name("skirmish").expect("scenario").config(200))
}

/// Global `name` at the end of `src`, in every mode.
fn ends_as(src: &str, name: &str, expected: &str) {
    for (mode, opts) in every_mode() {
        let text = output(src, opts);
        let o = run(&text);
        let (_, v) = o
            .globals
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no global `{name}`:\n{text}"));
        assert_eq!(v.to_string(), expected, "{mode}:\n{text}");
    }
}

/// The body of a rule over a global array and an index the compiler
/// cannot see.
fn global_rule(body: &str) -> String {
    format!(
        "global arr: Array<Number> = [10, 20, 30];\nglobal i: Number = 0;\nglobal n: Number = 3;\n\
         rule \"set\" {{ i = -1; wait(0.1); {body} }}\n"
    )
}

/// Whether `body` compiles to a Modify, the same in every mode.
fn modifies(body: &str) -> bool {
    let answers: Vec<bool> = every_mode()
        .into_iter()
        .map(|(_, o)| {
            let out = output(&global_rule(body), o);
            let modify = out.contains("] += 5");
            let set = out.contains("] = ");
            assert_ne!(modify, set, "{out}");
            modify
        })
        .collect();
    assert!(answers.iter().all(|&m| m == answers[0]), "{answers:?}");
    answers[0]
}

/// The simulator does with a Modify at -1 what the game did (E06 A1), so
/// the tests below can tell the two actions apart.
#[test]
fn a_modify_at_minus_one_reads_and_writes_element_0() {
    ends_as(&global_rule("arr[i] += 5;"), "arr", "{15, 20, 30}");
}

#[test]
fn an_assignment_at_minus_one_reads_0_and_writes_element_0() {
    for (body, expected) in [
        ("arr[i] = arr[i] + 5;", "{5, 20, 30}"),
        ("arr[i] = 5 + arr[i];", "{5, 20, 30}"),
        ("arr[i] = arr[i] * 5;", "{0, 20, 30}"),
        ("arr[i] = max(arr[i], 5);", "{5, 20, 30}"),
        ("arr[-1] = arr[-1] + 5;", "{5, 20, 30}"),
    ] {
        ends_as(&global_rule(body), "arr", expected);
    }
}

#[test]
fn a_player_array_is_treated_the_same() {
    let src = "global seen: Array<Number> = [];\n\
         player arr: Array<Number> = [];\nplayer i: Number = 0;\n\
         rule \"set\" on each_player(team: All, player: All) {\n    \
         arr = [10, 20, 30]; i = -1; wait(0.1);\n    \
         arr[i] = arr[i] + 5;\n    \
         event_player().arr[i - 1 + 1] = event_player().arr[i - 1 + 1] + 6;\n    \
         seen = arr;\n}\n";
    // The first gives [5, 20, 30]; the second reads 0 at -1 again.
    ends_as(src, "seen", "{6, 20, 30}");
}

#[test]
fn an_array_of_vectors_is_treated_the_same() {
    let src = "global arr: Array<Vector> = [vector(1, 2, 3), vector(4, 5, 6)];\n\
         global i: Number = 0;\nglobal x: Number = 0;\n\
         rule \"set\" { i = -1; wait(0.1); arr[i] = arr[i] + vector(10, 10, 10); \
         x = arr[0].x; }\n";
    for (mode, opts) in every_mode() {
        let out = output(src, opts);
        assert!(!out.contains("+="), "{mode}: {out}");
    }
    let literal = src.replace("arr[i]", "arr[1]").replace("arr[0]", "arr[1]");
    assert!(output(&literal, Options::default()).contains("[1] += "));
    ends_as(&literal, "x", "14");
}

#[test]
fn a_field_of_an_array_of_structs_is_treated_the_same() {
    let src = "struct Unit { hp: Number, mp: Number }\n\
         global units: Array<Unit> = [Unit { hp: 10, mp: 1 }, Unit { hp: 20, mp: 2 }];\n\
         global i: Number = 0;\nglobal got: Number = 0;\n\
         rule \"set\" { i = -1; wait(0.1); let mut k = i; if got > 0 { k = 1; } \
         units[INDEX].hp = units[INDEX].hp + 5; got = units[0].hp; }\n";
    ends_as(&src.replace("INDEX", "i"), "got", "5");
    // A local is read in place, not through a copy.
    ends_as(&src.replace("INDEX", "k"), "got", "5");
    let literal = src.replace("INDEX", "1");
    assert!(output(&literal, Options::default()).contains("[1] += 5"));
}

#[test]
fn an_index_that_may_be_negative_keeps_the_set() {
    for index in [
        "i",
        "-1",
        "i + 1",
        "n - 1",
        "0 - 1",
        "arr.index_of(7)",
        "min(i, 3)",
        "abs(i) - 1",
        "abs(i) * i",
    ] {
        let body = format!("arr[{index}] = arr[{index}] + 5;");
        assert!(!modifies(&body), "{body}");
    }
}

#[test]
fn an_index_that_is_not_negative_keeps_the_modify() {
    for index in [
        "0",
        "2",
        "3 - 1",
        "abs(i)",
        "arr.len()",
        "max(i, 0)",
        "arr.len() * 2 + 1",
        "min(arr.len(), 2)",
    ] {
        let body = format!("arr[{index}] = arr[{index}] + 5;");
        assert!(modifies(&body), "{body}");
    }
    ends_as(&global_rule("arr[1] = arr[1] + 5;"), "arr", "{10, 25, 30}");
}

/// A local loop counter is no other rule's: it is not negative when it
/// starts and steps so and the body does not write it.
#[test]
fn a_loop_counter_that_only_counts_up_from_0_keeps_the_modify() {
    for head in [
        "for k in 0..n",
        "for k in 0..=n",
        "for k in 1..n step 2",
        "for k in abs(i)..n",
    ] {
        let body = format!("{head} {{ arr[k] = arr[k] + 5; }}");
        assert!(modifies(&body), "{body}");
        let body = format!("{head} {{ arr[k + 1] = arr[k + 1] + 5; }}");
        assert!(modifies(&body), "{body}");
    }
    let nested = "for k in 0..n { for j in k..n { arr[j] = arr[j] + 5; } }";
    assert!(modifies(nested));
    ends_as(
        &global_rule("for k in 0..n { arr[k] = arr[k] + 5; }"),
        "arr",
        "{15, 25, 35}",
    );
}

#[test]
fn any_other_loop_counter_keeps_the_set() {
    for body in [
        "for k in i..n { arr[k] = arr[k] + 5; }",
        "for k in -1..n { arr[k] = arr[k] + 5; }",
        "for k in 2..-2 step -1 { arr[k] = arr[k] + 5; }",
        "for k in 0..n step n { arr[k] = arr[k] + 5; }",
        "for k in 0..n { arr[k - 1] = arr[k - 1] + 5; }",
        // Written in the body, after or before.
        "for k in 0..n { arr[k] = arr[k] + 5; k -= 2; wait(1); }",
        "for k in 0..n { if n > 2 { k -= 2; } arr[k] = arr[k] + 5; wait(1); }",
        // Another rule may write a declared variable.
        "for global i in 0..n { arr[i] = arr[i] + 5; }",
    ] {
        let out = output(&global_rule(body), Options::default());
        assert!(!out.contains("] += 5"), "{body}: {out}");
        assert!(out.contains("] = "), "{body}: {out}");
    }
    // Down past 0: elements 2, 1 and 0, then -1, which sets element 0.
    ends_as(
        &global_rule("for k in 2..-2 step -1 { arr[k] = arr[k] + 5; }"),
        "arr",
        "{5, 25, 35}",
    );
}

/// Two rules may run one subroutine at once, and its locals share slots by
/// live range: here `x` and the counter do, so the second run's `x = -1`
/// is in the first run's counter while that waits. No counter of a
/// subroutine is taken as never negative.
#[test]
fn a_counter_of_a_subroutine_keeps_the_set() {
    let src = "global arr: Array<Number> = [10, 20, 30];\nglobal n: Number = 3;\n\
         global out: Number = 0;\nglobal seed: Number = 0;\n\
         #[subroutine]\nfn s() {\n    \
         if seed == 0 { let x = seed - 1; wait(0.5); out = x + x * 2; }\n    \
         for k in 0..n { wait(1); arr[k] = arr[k] + 5; }\n}\n\
         rule \"one\" { s(); }\nrule \"two\" { wait(1.2); s(); }\n";
    for (mode, opts) in every_mode() {
        let out = output(src, opts);
        assert!(!out.contains("] += 5"), "{mode}: {out}");
    }
}

#[test]
fn a_place_without_an_index_keeps_the_modify() {
    let out = output(&global_rule("n = n + 5;"), Options::default());
    assert!(out.contains("Global.n += 5"), "{out}");
}
