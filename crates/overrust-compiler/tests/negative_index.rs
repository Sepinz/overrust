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
    run_in("skirmish", text, 200)
}

fn run_in(scenario: &str, text: &str, ticks: u32) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{text}", d.list);
    // Player rules start a second in.
    simulate(&p, &by_name(scenario).expect("scenario").config(ticks))
}

/// Global `name` at the end of `src`, in every mode.
fn ends_as(src: &str, name: &str, expected: &str) {
    for (mode, opts) in every_mode() {
        let text = output(src, opts);
        assert_eq!(global(&run(&text), name), expected, "{mode}:\n{text}");
    }
}

fn global(o: &Outcome, name: &str) -> String {
    let found = o.globals.iter().find(|(n, _)| n == name);
    found.expect("a global of that name").1.to_string()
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
    assert!(output(&literal, Options::default()).contains("[True] += "));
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
    assert!(output(&literal, Options::default()).contains("[True] += 5"));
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

/// No other rule runs while the body does not wait, so the counter is not
/// negative when it starts and steps so and the body does not write it.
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

/// Compiled in every mode, `src` keeps the Set (or uses the Modify).
fn assert_modifies(src: &str, expected: bool) {
    for (mode, opts) in every_mode() {
        let out = output(src, opts);
        assert_eq!(out.contains("] += 5"), expected, "{mode}: {src}\n{out}");
        assert_eq!(out.contains("] = "), !expected, "{mode}: {src}\n{out}");
    }
}

/// Every place a loop can be in, with `LOOP` for it. Their locals are
/// global variables of one instance, global variables of every leaver,
/// player variables, and variables of every run of a subroutine.
const PLACES: [(&str, &str); 7] = [
    ("global rule", "rule \"r\" { LOOP }"),
    (
        "each player",
        "rule \"r\" on each_player(team: All, player: All) { LOOP }",
    ),
    (
        "joined",
        "rule \"r\" on player_joined_match(team: All, player: All) { LOOP }",
    ),
    (
        "left",
        "rule \"r\" on player_left_match(team: All, player: All) { LOOP }",
    ),
    (
        "event",
        "rule \"r\" on player_dealt_damage(team: All, player: All) { LOOP }",
    ),
    (
        "inlined function",
        "fn f() { LOOP }\nrule \"r\" { f(); }\nrule \"s\" { wait(1); f(); }",
    ),
    (
        "subroutine",
        "#[subroutine]\nfn f() { LOOP }\nrule \"r\" { f(); }\nrule \"s\" { wait(1); f(); }",
    ),
];

fn in_place(place: &str, body: &str) -> String {
    format!(
        "global arr: Array<Number> = [10, 20, 30];\nglobal n: Number = 3;\n\
         global go: Bool = false;\n\
         fn pause() {{ wait(0.5); }}\nfn pause_more() {{ pause(); }}\n\
         fn nothing() {{ n += 1; }}\n\
         #[subroutine]\nfn sub() {{ n += 1; n += 2; }}\n\
         rule \"calls\" {{ pause_more(); nothing(); sub(); }}\n{}\n",
        place.replace("LOOP", &format!("for k in 0..n {{ {body} }}"))
    )
}

#[test]
fn a_counter_whose_body_cannot_wait_keeps_the_modify_everywhere() {
    for (name, place) in PLACES {
        for body in [
            "arr[k] = arr[k] + 5;",
            "nothing(); arr[k] = arr[k] + 5;",
            "for j in k..n { arr[j] = arr[j] + 5; }",
            // The outer loop waits, the inner one does not.
            "for j in 0..n { arr[j] = arr[j] + 5; } wait(1);",
        ] {
            eprintln!("{name}: {body}");
            assert_modifies(&in_place(place, body), true);
        }
    }
}

/// While a body waits, another run of the rule or subroutine may write
/// another of its locals where this one keeps the counter. So a body that
/// may wait, in whatever way, proves nothing.
#[test]
fn a_counter_whose_body_may_wait_keeps_the_set_everywhere() {
    for (name, place) in PLACES {
        for body in [
            "wait(1); arr[k] = arr[k] + 5;",
            "arr[k] = arr[k] + 5; wait(1);",
            "arr[k] = arr[k] + 5; (1).wait();",
            "arr[k] = arr[k] + 5; if n > 2 { wait_until(go, 5); }",
            "arr[k] = arr[k] + 5; go.wait_until(5);",
            "arr[k] = arr[k] + 5; pause_more();",
            "arr[k] = arr[k] + 5; sub();",
            "for j in k..n { arr[j] = arr[j] + 5; } wait(1);",
        ] {
            eprintln!("{name}: {body}");
            assert_modifies(&in_place(place, body), false);
        }
    }
}

/// Functions that wait, or call a subroutine that does not, in a place
/// other than a body: a parameter's default, or the player whose variable
/// a loop counts in.
const HIDDEN: &str = "player pl: Number = 0;\n\
     fn nap() -> Number { wait(1); 0 }\n\
     #[subroutine]\nfn quick() -> Number { n += 1; 0 }\n\
     fn who() -> Player { wait(1); host_player() }\n\
     fn pause_by(x: Number = nap()) { n += x; }\n\
     fn read(x: Number = nap()) -> Number { x }\n\
     fn two(x: Number = 1, y: Number = read()) { n += x + y; }\n\
     fn outer() { pause_by(); }\n\
     fn sub_by(x: Number = quick()) { n += x; }\n\
     #[subroutine]\nfn sub_default(x: Number = nap()) { n += x; n += 1; }\n\
     struct Unit { hp: Number }\n\
     impl Unit {\n    \
     fn heal(&self, x: Number = nap()) -> Number { self.hp + x }\n    \
     fn make(x: Number = nap()) -> Unit { Unit { hp: x } }\n}\n";

#[test]
fn a_wait_outside_a_body_is_a_wait() {
    for (name, place) in PLACES {
        for call in [
            "pause_by();",
            "n += read();",
            "two();",
            "two(2);",
            "outer();",
            "sub_by();",
            "sub_default();",
            "let u = Unit { hp: 1 }; n += u.heal();",
            "let u = Unit::make(); n += u.hp;",
            "for who().pl in 0..2 { n += 1; }",
            "for (who()).pl in 0..read() { n += 1; }",
        ] {
            for body in [
                format!("{call} arr[k] = arr[k] + 5;"),
                format!("arr[k] = arr[k] + 5; {call}"),
            ] {
                eprintln!("{name}: {body}");
                let src = format!("{HIDDEN}{}", in_place(place, &body));
                assert_modifies(&src, false);
            }
        }
        // A default that does nothing of the kind.
        let body = "plain(); arr[k] = arr[k] + 5;";
        let src = format!(
            "fn plain(x: Number = n + 1) {{ n = x; }}\n{}",
            in_place(place, body)
        );
        assert_modifies(&src, true);
    }
}

/// A subroutine that does not wait is refused too: safe, at the cost of
/// the elements of the read.
#[test]
fn a_counter_whose_body_calls_a_subroutine_keeps_the_set() {
    for (_, place) in PLACES {
        for body in [
            "quiet(); arr[k] = arr[k] + 5;",
            "arr[k] = arr[k] + 5; quiet();",
        ] {
            let sub = "#[subroutine]\nfn quiet() { n += 1; }\n";
            let src = format!("{sub}{}", in_place(place, body));
            assert_modifies(&src, false);
        }
    }
}

/// Every way to call a function whose parameter's default waits, with
/// `NAP` for what the default runs. `UP` is the update by 5.
const DEFAULTS: [(&str, &str); 14] = [
    ("called directly", "n += one(); UP"),
    ("called as a statement", "act(); UP"),
    ("a second parameter", "n += second(1); UP"),
    (
        "a second parameter, the first named",
        "n += second(x: 1); UP",
    ),
    ("in a sum", "n = 1 + one() + n; UP"),
    ("in an array literal", "list = [1, one(), 2]; UP"),
    ("in an if value", "n = if go { one() } else { 2 }; UP"),
    ("a Bool default", "go = truth(); UP"),
    ("one function further down", "n += deeper(); UP"),
    ("a default with such a default", "n += twice(); UP"),
    ("a method's", "let u = Unit { hp: 1 }; n += u.heal(); UP"),
    ("in the assigned value", "arr[k] = one() + arr[k];"),
    (
        "in the assigned value, statements",
        "arr[k] = more() + arr[k];",
    ),
    ("after the update", "UP n += one();"),
];

const DEFAULT_FNS: &str = "global arr: Array<Number> = [10, 20, 30];\n\
     global n: Number = 3;\nglobal go: Bool = false;\nglobal list: Array<Number> = [];\n\
     fn nap() -> Number { NAP 5 }\n\
     fn nap_bool() -> Bool { NAP true }\n\
     fn one(x: Number = nap()) -> Number { x }\n\
     fn act(x: Number = nap()) { n += x; }\n\
     fn second(x: Number, y: Number = nap()) -> Number { x + y }\n\
     fn truth(x: Bool = nap_bool()) -> Bool { x }\n\
     fn deeper() -> Number { one() }\n\
     fn twice(x: Number = one()) -> Number { x }\n\
     fn more(x: Number = nap()) -> Number { n += 1; x }\n\
     struct Unit { hp: Number }\n\
     impl Unit { fn heal(&self, x: Number = nap()) -> Number { self.hp + x } }\n";

#[test]
fn a_default_that_waits_keeps_the_set_and_one_that_does_not_the_modify() {
    for (rule, place) in PLACES {
        for (form, body) in DEFAULTS {
            let body = body.replace("UP", "arr[k] = arr[k] + 5;");
            let rule_text = place.replace("LOOP", &format!("for k in 0..3 {{ {body} }}"));
            for (nap, modify) in [("wait(1);", false), ("n += 1;", true)] {
                let src = format!("{}{rule_text}\n", DEFAULT_FNS.replace("NAP", nap));
                for (mode, opts) in every_mode() {
                    let out = output(&src, opts);
                    let what = format!("{rule}, {form}, {nap} {mode}: {src}\n{out}");
                    assert!(modify || out.contains("Wait("), "{what}");
                    assert_eq!(out.contains("] += "), modify, "{what}");
                    assert_eq!(out.contains("] = "), !modify, "{what}");
                }
            }
        }
    }
}

/// The counter of a player rule is a player variable.
#[test]
fn a_counter_in_a_player_rule_is_read_as_one() {
    let src = "global seen: Array<Number> = [];\nplayer arr: Array<Number> = [];\n\
         rule \"r\" on each_player(team: All, player: All) {\n    \
         arr = [10, 20, 30]; wait(0.1);\n    \
         for k in 0..3 { arr[k] = arr[k] + 5; }\n    seen = arr;\n}\n";
    for (mode, opts) in every_mode() {
        let out = output(src, opts);
        assert!(
            out.contains("Event Player.arr[Event Player._tmp0] += 5"),
            "{mode}: {out}"
        );
    }
    ends_as(src, "seen", "{15, 25, 35}");
}

/// The locals of a `left` rule are global variables (W0112), and `j` and
/// `k` share one: the second leaver writes -1 to it while the first waits.
/// The source reads 0 there and sets element 0 to 5.
#[test]
fn a_waiting_counter_of_a_left_rule_keeps_the_set() {
    // The wait written in the body, and in a default the call leaves out.
    for pause in ["wait(1);", "pause();"] {
        left_rule_keeps_the_set(&LEFT_RULE.replace("PAUSE", pause));
    }
}

const LEFT_RULE: &str = "global arr: Array<Number> = [10, 20, 30];\nglobal n: Number = 3;\n\
         global seed: Number = 0;\n\
         fn nap() -> Number { wait(1); 0 }\n\
         fn pause(x: Number = nap()) { seed += x; }\n\
         rule \"make\" {\n    \
         create_dummy_bot(Hero::Ana, Team::Team1, 4, vector(0, 0, 0), vector(0, 0, 1));\n    \
         create_dummy_bot(Hero::Ana, Team::Team1, 5, vector(0, 0, 0), vector(0, 0, 1));\n    \
         wait(1);\n    destroy_dummy_bot(Team::Team1, 4);\n    \
         wait(0.5);\n    destroy_dummy_bot(Team::Team1, 5);\n}\n\
         rule \"leave\" on player_left_match(team: All, player: All) {\n    \
         seed += 1;\n    \
         if seed == 2 { for j in -1..-3 step -1 { wait(1); seed += j * 0; } }\n    \
         for k in 0..n { PAUSE arr[k] = arr[k] + 5; }\n}\n";

fn left_rule_keeps_the_set(src: &str) {
    assert_modifies(src, false);
    for (mode, opts) in every_mode() {
        let set = output(src, opts);
        // What it compiled to: the simulator shows the difference.
        let read = "Global.arr[Global.j_k] = Global.arr[Global.j_k] + 5";
        assert!(set.contains(read), "{mode}: {set}");
        let modify = set.replace(read, "Global.arr[Global.j_k] += 5");
        let end = |text: &str| global(&run_in("bots", text, 1250), "arr");
        assert_eq!(end(&set), "{5, 20, 30}", "{mode}: {set}");
        assert_eq!(end(&modify), "{100, 20, 30}", "{mode}");
    }
}

/// Two rules may run one subroutine at once, and its locals share slots by
/// live range: here `x` and the counter do, so the second run's `x = -1`
/// is in the first run's counter while that waits.
#[test]
fn a_waiting_counter_of_a_subroutine_keeps_the_set() {
    let src = "global arr: Array<Number> = [10, 20, 30];\nglobal n: Number = 3;\n\
         global out: Number = 0;\nglobal seed: Number = 0;\n\
         #[subroutine]\nfn s() {\n    \
         if seed == 0 { let x = seed - 1; wait(0.5); out = x + x * 2; }\n    \
         for k in 0..n { wait(1); arr[k] = arr[k] + 5; }\n}\n\
         rule \"one\" { s(); }\nrule \"two\" { wait(1.2); s(); }\n";
    assert_modifies(src, false);
}

/// An action that names the counter may write it, at once or (a chase)
/// from then on.
#[test]
fn a_counter_an_action_writes_keeps_the_set() {
    for write in [
        "set_global_var(k, -1);",
        "k.set_global_var(-1);",
        "modify_global_var(k, Operation::Subtract, 2);",
        "chase_global_var_over_time(k, -5, 1, ChaseTimeReevaluation::None);",
        "chase_global_var_at_rate(k, -5, 1, ChaseRateReevaluation::None);",
    ] {
        for body in [
            format!("{write} arr[k] = arr[k] + 5;"),
            format!("arr[k] = arr[k] + 5; {write}"),
        ] {
            assert_modifies(&in_place(PLACES[0].1, &body), false);
        }
    }
    for write in [
        "set_player_var(event_player(), k, -1);",
        "chase_player_var_at_rate(event_player(), k, -5, 1, ChaseRateReevaluation::None);",
    ] {
        let body = format!("{write} arr[k] = arr[k] + 5;");
        assert_modifies(&in_place(PLACES[1].1, &body), false);
    }
    // The first turn sets the counter to -1 and element 0 to 0 + 5, then
    // the loop starts over at 0: stopped after three turns.
    ends_as(
        &global_rule(
            "let mut t = 0; for k in 0..n { if t == 3 { break; } t += 1; \
             set_global_var(k, -1); arr[k] = arr[k] + 5; }",
        ),
        "arr",
        "{5, 20, 30}",
    );
}

#[test]
fn a_place_without_an_index_keeps_the_modify() {
    let out = output(&global_rule("n = n + 5;"), Options::default());
    assert!(out.contains("Global.n += 5"), "{out}");
}

/// On a group, a Set works its value out again for each player in turn (read
/// in game), a Modify adds to each player's own: only a target known to be
/// one player is one Modify.
#[test]
fn an_assignment_to_a_group_keeps_the_set() {
    let program = |update: &str| {
        format!(
            "player n: Any;\nplayer ps: Any;\nglobal gs: Array<Player> = [];\nglobal who: Player = null;\n\
             rule \"r\" on ongoing_each_player {{ {update} }}\n"
        )
    };
    let modifies = |update: &str| {
        let answers: Vec<bool> = (every_mode().into_iter())
            .map(|(_, o)| {
                let out = output(&program(update), o);
                assert_ne!(out.contains(" += 5"), out.contains(" + 5"), "{out}");
                out.contains(" += 5")
            })
            .collect();
        assert!(answers.iter().all(|&m| m == answers[0]), "{update}");
        answers[0]
    };
    for group in [
        "all_players()",
        "gs",
        "all_living_players(Team::AllTeams)",
        "(gs as Any)",
    ] {
        for var in ["n", "ps[1]"] {
            let read = format!("({group} as Any).{var}");
            assert!(
                !modifies(&format!("{group}.{var} = {read} + 5;")),
                "{group}.{var}"
            );
            assert!(modifies(&format!("{group}.{var} += 5;")), "{group}.{var}");
        }
    }
    for one in [
        "event_player()",
        "victim()",
        "host_player()",
        "who",
        "gs[0]",
    ] {
        for var in ["n", "ps[1]"] {
            let update = format!("{one}.{var} = {one}.{var} + 5;");
            assert!(modifies(&update), "{update}");
        }
    }
}

/// The same of a struct's field, of a group a local holds, and of one held
/// while a later value runs.
#[test]
fn a_group_is_known_wherever_it_is_named() {
    let head =
        "struct Pos { up, down }\nplayer pos: Pos = Pos { up = 0, down = 0 };\nplayer n: Any;\n\
                global gs: Array<Player> = [];\nglobal g: Number = 0;\n\
                fn next() -> Number { g += 1; g }\n"
            .replace("up,", "up:Number,")
            .replace("down }\nplayer", "down:Number }\nplayer")
            .replace("up = 0, down = 0", "up:0, down:0");
    for update in [
        "(gs as Any).pos.up = (gs as Any).pos.up + 5;",
        "let who = all_players(); who.n = (who as Any).n + 5;",
        "gs.n = (gs as Any).n + (5 * next());",
    ] {
        for (mode, o) in every_mode() {
            let out = output(&format!("{head}rule \"r\" {{ {update} }}\n"), o);
            let sum = (out.lines()).filter(|l| l.contains(".n + ") || l.contains(" + 5;"));
            assert_eq!(sum.count(), 1, "{mode}: {update}\n{out}");
        }
    }
}
