//! A subroutine that a global rule runs has no event player: what its own
//! body reads of one is 0 there, and what it writes is lost. The simulator
//! says so (it was not read in game), and W0115 warns of it, unless a test
//! for a player guards the use.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::{Diagnostic, Diagnostics};
use overrust_workshop::parse::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

const HEAD: &str = "global seen: Number = -1; global feed: Number = 5; player kills: Number = 3;\n";
/// A global rule that runs `show`.
const RUN: &str = "rule \"g\" { wait(1); show(); }\n";

fn compile(src: &str) -> (Vec<Diagnostic>, Option<String>) {
    let (c, _) = compile_str("t.ovr", &format!("{HEAD}{src}"), Options::default());
    (c.diags.list, c.output)
}

/// The W0115 of `src`, which compiles.
#[track_caller]
fn warnings(src: &str) -> Vec<Diagnostic> {
    let (diags, out) = compile(src);
    assert!(out.is_some(), "{diags:?}\n{src}");
    diags.into_iter().filter(|d| d.code == "W0115").collect()
}

/// One W0115, whose message has each of `parts`.
#[track_caller]
fn warned(src: &str, parts: &[&str]) -> Diagnostic {
    let mut w = warnings(src);
    assert_eq!(w.len(), 1, "{w:?}\n{src}");
    for p in parts {
        assert!(w[0].message.contains(p), "{p}: {}", w[0].message);
    }
    w.remove(0)
}

#[track_caller]
fn silent(src: &str) {
    let w = warnings(src);
    assert!(w.is_empty(), "{w:?}\n{src}");
}

/// The text of `src` the diagnostic points at.
fn at(src: &str, d: &Diagnostic) -> String {
    let all = format!("{HEAD}{src}");
    all[d.span.lo as usize..d.span.hi as usize].to_string()
}

/// What `seen` holds after a run of `src`.
#[track_caller]
fn seen(src: &str) -> String {
    let (diags, out) = compile(src);
    let mut d = Diagnostics::new();
    let p = parse_workshop(&out.unwrap_or_else(|| panic!("{diags:?}")), 0, &mut d);
    let cfg = Config {
        ticks: 900,
        scripted: true,
        event_period: 0,
        ..Config::default()
    };
    let o = simulate(&p, &cfg);
    let v = o.globals.iter().find(|(n, _)| n == "seen").unwrap();
    v.1.to_string()
}

#[test]
fn an_event_value_is_warned_of_and_reads_zero() {
    let src = format!("#[subroutine] fn show() {{ seen = event_player().kills; }}\n{RUN}");
    let d = warned(
        &src,
        &["`show` reads", "`kills`", "\"g\"", "no event player"],
    );
    assert_eq!(at(&src, &d), "seen = event_player().kills;");
    assert_eq!(d.secondary.len(), 1);
    assert_eq!(seen(&src), "0");

    let src = format!("#[subroutine] fn show() {{ seen = event_damage() + 0; }}\n{RUN}");
    warned(&src, &["`event_damage()`", "\"g\""]);
    assert_eq!(seen(&src), "0");

    let src = format!(
        "#[subroutine] fn show() {{ kill(victim(), attacker()); heal(event_player(), null, 5); }}\n{RUN}"
    );
    warned(&src, &["`victim()`", "`attacker()`", "`event_player()`"]);
}

#[test]
fn a_bare_player_variable_reads_zero_and_loses_writes() {
    let src = format!("#[subroutine(player)] fn show() {{ kills = 9; seen = kills; }}\n{RUN}");
    let d = warned(
        &src,
        &[
            "writes the event player's `kills`",
            "reads the event player's `kills`",
        ],
    );
    assert_eq!(at(&src, &d), "kills = 9;");
    assert_eq!(seen(&src), "0");
    // A write alone, by an action that changes the variable too.
    let src = format!("#[subroutine(player)] fn show() {{ kills += 1; }}\n{RUN}");
    let d = warned(&src, &["writes the event player's `kills`"]);
    assert!(!d.message.contains("reads"), "{}", d.message);
}

/// The words do not claim that the game was seen to do it.
#[test]
fn the_note_says_where_it_is_known_from() {
    let d = warned(
        &format!("#[subroutine] fn show() {{ kill(event_player(), null); }}\n{RUN}"),
        &[],
    );
    assert!(
        d.notes
            .iter()
            .any(|n| n.contains("simulator") && n.contains("not")),
        "{d:?}"
    );
    assert!(
        d.help
            .iter()
            .any(|h| h.contains("entity_exists(event_player())")),
        "{d:?}"
    );
}

#[test]
fn started_through_others_and_in_a_recursion() {
    warned(
        "#[subroutine] fn show() { kill(event_player(), null); }
         rule \"g\" { wait(1); start_rule(show, StartRuleBehavior::RestartRule); }",
        &["`show`", "\"g\""],
    );
    warned(
        "#[subroutine] fn show() { kill(event_player(), null); feed = 1; }
         #[subroutine] fn mid() { show(); feed = 2; }
         #[subroutine] fn top() { mid(); feed = 3; }
         rule \"g\" { wait(1); top(); }",
        &["`show`", "\"g\""],
    );
    warned(
        "#[subroutine] fn show(n: Number) { if n > 0 { show(n - 1); kill(event_player(), null); seen += n; } }
         rule \"g\" { wait(1); show(feed); }",
        &["`show`", "\"g\""],
    );
}

#[test]
fn each_subroutine_once_with_the_rules_named() {
    let rules: String = (1..=6)
        .map(|i| format!("rule \"g{i}\" {{ wait({i}); show(); }}\n"))
        .collect();
    let d = warned(
        &format!(
            "#[subroutine] fn show() {{ kill(event_player(), null); wait(1); kill(victim(), null); }}\n{rules}"
        ),
        &["\"g1\", \"g2\", \"g3\", \"g4\" and 2 more run it"],
    );
    assert_eq!(d.secondary.len(), 4);
    let two = warnings(
        "#[subroutine] fn one() { kill(event_player(), null); wait(1); }
         #[subroutine] fn two() { kill(victim(), null); wait(1); }
         rule \"g\" { wait(1); one(); two(); }",
    );
    assert_eq!(two.len(), 2, "{two:?}");
    // Each copy `#[each]` makes is a subroutine of its own.
    let each = warnings(
        "#[each(n: 1 | 2)] #[subroutine] fn show_{n}() { kill(event_player(), null); wait(n); }
         rule \"g\" { wait(1); show_1(); show_2(); }",
    );
    assert_eq!(each.len(), 2, "{each:?}");
}

#[test]
fn not_where_no_enabled_global_rule_runs_it() {
    let show = "#[subroutine] fn show() { kill(event_player(), null); wait(1); }";
    silent(&format!(
        "{show} rule \"p\" on each_player {{ wait(1); show(); }}"
    ));
    silent(&format!("{show} rule \"g\" {{ wait(1); }}"));
    silent(&format!(
        "{show} #[disabled] rule \"g\" {{ wait(1); show(); }}"
    ));
    silent(&format!(
        "{show} rule \"g\" {{ wait(1); #[disabled] show(); }}"
    ));
    silent(&format!(
        "#[disabled] {show} rule \"g\" {{ wait(1); show(); }}"
    ));
    silent(&format!(
        "{show} #[disabled] #[subroutine] fn mid() {{ show(); wait(1); }} rule \"g\" {{ wait(1); mid(); }}"
    ));
    silent(&format!(
        "#[subroutine] fn show() {{ #[disabled] kill(event_player(), null); feed = 1; }} {RUN}"
    ));
}

/// An initial value runs in a rule of the compiler's, and a copy of a
/// subroutine that keeps values: both are told of as the one written.
#[test]
fn an_initial_value_is_a_global_rule() {
    let show = "#[subroutine(player)] fn show(n: Number) -> Number {
        let k = feed; feed = n; kill(event_player(), null); return k * n + k; }";
    let d = warned(
        &format!("{show} global first: Number = show(3); rule \"p\" on each_player {{ show(2); }}"),
        &["`show` reads", "initialize globals"],
    );
    assert!(
        d.notes.iter().any(|n| n.contains("initial values")),
        "{d:?}"
    );
}

/// The current element of a closure is a player of its own, and so is one
/// passed in or kept in a global.
#[test]
fn other_players_are_not_the_event_player() {
    silent(&format!(
        "#[subroutine] fn show() {{ seen = all_players().filter(|p| p.kills > 2).len(); }} {RUN}"
    ));
    silent(
        "#[subroutine] fn show(p: Player) { seen = p.kills; p.kills = 0; }
         rule \"g\" { wait(1); show(host_player()); }",
    );
    warned(
        &format!(
            "#[subroutine] fn show() {{ seen = all_players().filter(|p| p.kills > event_player().kills).len(); }} {RUN}"
        ),
        &["`kills`"],
    );
}

#[test]
fn a_test_for_a_player_guards() {
    for body in [
        "if entity_exists(event_player()) { kills = 1; kill(victim(), null); }",
        "if event_player() != null { kills = 1; }",
        "if null != event_player() { kills = 1; }",
        "if event_player() != null && kills > 2 { kills = 1; }",
        "if feed > 9 || (event_player() != null && kills > 2) { feed = 1; }",
        "if event_player() == null { feed = 1; } else { kills = 1; }",
        "if !entity_exists(event_player()) { feed = 1; } else if kills > 1 { kills = 1; } else { kills = 2; }",
        "if event_player() == null || feed > 9 { return; } kills = 1;",
        "if event_player() == null { feed = 1; return; } wait(1); kills = 1;",
        "if event_player() != null { feed = 1; } else { return; } kills = 1;",
        "while event_player() != null { kills += 1; wait(1); }",
        "seen = if entity_exists(event_player()) { kills } else { 7 };",
        "if feed > 1 { if event_player() == null { return; } kills = 1; }",
    ] {
        silent(&format!(
            "#[subroutine(player)] fn show() {{ {body} }}\n{RUN}"
        ));
    }
    // Through an inlined function that leaves early.
    silent(&format!(
        "fn hurt() {{ if event_player() == null {{ return; }} kill(event_player(), null); }}
         #[subroutine] fn show() {{ hurt(); feed = 1; }}\n{RUN}"
    ));
    // What only a guarded branch runs is not run either.
    silent(&format!(
        "#[subroutine] fn deep() {{ kill(event_player(), null); wait(1); }}
         #[subroutine] fn show() {{ if entity_exists(event_player()) {{ deep(); }} feed = 1; }}\n{RUN}"
    ));
    // It does guard, in the simulator.
    let src = format!(
        "#[subroutine(player)] fn show() {{ if event_player() == null {{ seen = 7; return; }} seen = kills; }}\n{RUN}"
    );
    silent(&src);
    assert_eq!(seen(&src), "7");
}

#[test]
fn what_does_not_guard_is_still_warned_of() {
    for body in [
        // Another test, the wrong branch, or after the branch.
        "if feed > 1 { kills = 1; }",
        "if event_player() == null { kills = 1; }",
        "if event_player() != null { feed = 1; } else { kills = 1; }",
        "if event_player() != null { feed = 1; } kills = 1;",
        "if event_player() != null || feed > 1 { kills = 1; }",
        "if event_player() == null && feed > 1 { return; } kills = 1;",
        "if feed > 9 { feed = 1; } else if event_player() == null { return; } kills = 1;",
        "if feed > 1 { if event_player() == null { return; } } kills = 1;",
        "if event_player() == null { #[disabled] return; } kills = 1;",
        "while feed > 1 { if event_player() == null { break; } feed -= 1; } kills = 1;",
        // Not recognised: a warning too many rather than one too few.
        "if is_alive(event_player()) { kills = 1; }",
        // Actions counted over, or a block written action by action, may
        // jump past the test.
        "skip_if(feed > 1, 1); abort_if(event_player() == null); kills = 1;",
        "r#if(feed > 9); abort_if(event_player() == null); r#end(); kills = 1;",
        "skip(1); if event_player() != null { kills = 1; }",
    ] {
        warned(
            &format!("#[subroutine(player)] fn show() {{ {body} }}\n{RUN}"),
            &["`show`"],
        );
    }
}

/// A local that only ever holds the event player stands for it.
#[test]
fn a_local_that_holds_the_player_guards() {
    let both = format!("{RUN}rule \"p\" on each_player {{ show(); }}");
    for body in [
        "if p == null { return; } kill(p, null); p.kills = 1;",
        "if p != null { kill(p, null); p.kills += 1; }",
        "if entity_exists(p) { kill(p, null); p.kills += 1; }",
        "if !entity_exists(p) || feed > 9 { return; } feed = p.kills; kill(p, null);",
        "if p == null { return; } wait(1); kill(p, null); kill(event_player(), null);",
        "if feed > 1 { if p == null { return; } kill(p, null); p.kills = 1; }",
        "for i in 0..3 { if p == null { break; } kill(p, null); p.kills = i; }",
        "feed = if p != null { p.kills } else { 7 }; if p != null { kill(p, null); }",
    ] {
        silent(&format!(
            "#[subroutine] fn show() {{ let p = event_player(); {body} }}\n{both}"
        ));
    }
    // It does guard, in the simulator.
    let src = format!(
        "#[subroutine] fn show() {{ let p = event_player();
            if p == null {{ seen = 7; return; }} seen = p.kills; kill(p, null); }}\n{RUN}"
    );
    silent(&src);
    assert_eq!(seen(&src), "7");
}

#[test]
fn a_local_that_may_hold_another_player_does_not() {
    let both = format!("{RUN}rule \"p\" on each_player {{ show(); }}");
    for body in [
        // No test, or the wrong branch.
        "let p = event_player(); kill(p, null); p.kills = 1;",
        "let p = event_player(); if p == null { kill(p, null); p.kills = 1; }",
        "let p = event_player(); if p != null { feed = 1; } kill(p, null); p.kills = 1;",
        // Another run may have set it during the wait or the call.
        "let p = event_player(); wait(1); if p == null { return; } kill(p, null);",
        "let p = event_player(); pause(); if p == null { return; } kill(p, null);",
        "let p = event_player(); if feed > 1 { wait(1); } if p == null { return; } kill(p, null);",
        "let p = event_player(); while feed > 1 { if p == null { return; } kill(p, null); wait(1); }",
        "let p = event_player(); while feed > 1 { wait(1); feed -= 1; } if p == null { return; } kill(p, null);",
        "let p = event_player(); wait(1); let q = p; if q == null { return; } kill(q, null); q.kills = 1;",
        // Set again in a loop that may run no turn.
        "let mut p = event_player(); wait(1); for i in 0..feed { p = event_player(); } if p == null { return; } kill(event_player(), null);",
        // Set to something else as well.
        "let mut p = event_player(); if feed > 1 { p = host_player(); } if p == null { return; } kill(p, null); kill(event_player(), null);",
        "let mut p = host_player(); if feed > 1 { p = event_player(); } if p != null { kill(p, null); p.kills = 1; }",
    ] {
        warned(
            &format!(
                "#[subroutine] fn pause() {{ wait(1); feed += 1; }}
                 #[subroutine] fn show() {{ {body} }}\n{both}"
            ),
            &["`show`", "event_player()"],
        );
    }
    // A parameter is set by the caller.
    warned(
        "#[subroutine] fn low(p: Player) { if p != null { kill(p, null); p.kills = 1; } wait(1); }
         #[subroutine] fn show() { low(event_player()); feed = 1; }
         rule \"g\" { wait(1); show(); }",
        &["`show` reads `event_player()`"],
    );
}

#[test]
fn allow_silences_the_subroutine_it_is_on_alone() {
    let low = "#[subroutine] fn low() { kill(event_player(), null); wait(1); }";
    let show = "#[subroutine] fn show() { kill(event_player(), null); low(); }";
    let d = warned(&format!("#[allow(W0115)] {show} {low}\n{RUN}"), &["`low`"]);
    let help = "`#[allow(W0115)]` on the subroutine silences this";
    assert!(d.help.iter().any(|h| h.contains(help)), "{d:?}");
    warned(&format!("{show} #[allow(W0115)] {low}\n{RUN}"), &["`show`"]);
    silent(&format!(
        "#[allow(W0115)] {show} #[allow(W0115)] {low}\n{RUN}"
    ));
    // On a rule that runs it, or for another code, it does nothing.
    let one = "#[subroutine] fn show() { kill(event_player(), null); }";
    warned(&format!("{one} #[allow(W0115)] {RUN}"), &["`show`"]);
    warned(&format!("#[allow(W0109)] {one} {RUN}"), &["`show`"]);
    // On a method.
    let method = |allow: &str| {
        format!(
            "struct Bell {{ n: Number }}
             impl Bell {{
                 {allow} #[subroutine] fn ring() {{ kill(event_player(), null); }}
                 #[subroutine] fn toll() {{ kill(victim(), null); }}
             }}
             rule \"g\" {{ wait(1); Bell::ring(); Bell::toll(); }}"
        )
    };
    assert_eq!(warnings(&method("")).len(), 2);
    warned(&method("#[allow(W0115)]"), &["toll"]);
}

/// In an inlined function the use is shown at the call in the subroutine.
#[test]
fn a_use_in_an_inlined_function_is_shown_at_its_call() {
    let src = format!(
        "fn low() {{ kill(event_player(), null); }}
         fn hurt() {{ low(); feed = 1; }}
         #[subroutine] fn show() {{ feed = 2; hurt(); }}\n{RUN}"
    );
    let d = warned(&src, &["`show` reads `event_player()`"]);
    assert_eq!(at(&src, &d), "hurt();");
}

/// What each way to build `src` says: every goal, and without the optimiser.
#[track_caller]
fn at_each_goal(src: &str) -> Vec<Vec<Diagnostic>> {
    let build = |goal, optimize, unshipped| {
        let opts = Options {
            goal,
            optimize,
            unshipped,
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", &format!("{HEAD}{src}"), opts);
        assert!(c.output.is_some(), "{goal:?}: {:?}\n{src}", c.diags.list);
        let said = c.diags.list.into_iter().filter(|d| d.code == "W0115");
        said.collect()
    };
    vec![
        build(Goal::default(), true, false),
        build(Goal::Size, true, false),
        build(Goal::Speed, true, false),
        build(Goal::default(), false, false),
        build(Goal::Size, false, true),
    ]
}

/// The W0115 of `src`, the same at each goal and without the optimiser.
#[track_caller]
fn same_at_each_goal(src: &str) -> Vec<Diagnostic> {
    let mut all = at_each_goal(src);
    let told = |w: &[Diagnostic]| -> Vec<_> {
        (w.iter())
            .map(|d| (d.message.clone(), d.span, d.notes.clone(), d.help.clone()))
            .collect()
    };
    for w in &all {
        assert_eq!(told(w), told(&all[0]), "{src}");
    }
    all.swap_remove(0)
}

/// `body`, long enough that `--goal size` makes `hurt` a subroutine, and
/// six subroutines whose bodies are `sub` with `N` for a number.
fn made_a_subroutine(who: &str, on_hurt: &str, on_sub: &str, sub: &str) -> String {
    let hurt = "fn hurt(n: Number) { kill(WHO, null); heal(WHO, null, n * 3 + feed); damage(WHO, null, n * 7 + feed); set_max_health(WHO, n + 100 + feed); big_message(WHO, \"hello there\"); small_message(WHO, \"hello again\"); }";
    let subs: String = (0..6)
        .map(|i| {
            let body = sub.replace('N', &i.to_string());
            format!("{on_sub} #[subroutine] fn s{i}() {{ {body} }}\n")
        })
        .collect();
    let calls: String = (0..6).map(|i| format!("s{i}(); ")).collect();
    let src = format!(
        "{on_hurt} {}\n{subs}rule \"g\" {{ wait(1); {calls} }}",
        hurt.replace("WHO", who)
    );
    let opts = Options {
        goal: Goal::Size,
        ..Options::default()
    };
    let c = compile_str("t.ovr", &format!("{HEAD}{src}"), opts).0;
    let out = c.output.expect("compiles");
    assert!(out.contains("Call Subroutine(hurt)"), "{out}");
    src
}

/// A function `--goal size` makes a subroutine is still part of those that
/// call it: they are named, at the call, and theirs are the `#[allow]` and
/// the tests.
#[test]
fn a_subroutine_the_compiler_makes_is_part_of_its_callers() {
    let player = "event_player()";
    let plain = "hurt(feed + N); wait(N + 1);";
    let src = made_a_subroutine(player, "", "", plain);
    let mut w = same_at_each_goal(&src);
    assert_eq!(w.len(), 6, "{w:?}");
    w.sort_by_key(|d| d.span.lo);
    assert!(w[0].message.contains("`s0` reads"), "{}", w[0].message);
    assert_eq!(at(&src, &w[0]), "hurt(feed + 0);");
    let allow = "#[allow(W0115)]";
    let src = made_a_subroutine(player, "", allow, plain);
    assert!(same_at_each_goal(&src).is_empty());
    // On the function, which is no subroutine in the source, it says nothing.
    let src = made_a_subroutine(player, allow, "", plain);
    assert_eq!(same_at_each_goal(&src).len(), 6);
    let guarded = "if event_player() == null { return; } hurt(feed + N); wait(N + 1);";
    let src = made_a_subroutine(player, "", "", guarded);
    assert!(same_at_each_goal(&src).is_empty());
}

/// The call the compiler makes does not wait: a local tested after it is
/// still the one set before it.
#[test]
fn a_call_the_compiler_makes_leaves_a_local_as_it_is() {
    let body = "let p = event_player(); hurt(feed + N); if p == null { return; } kill(p, null); wait(N + 1);";
    let src = made_a_subroutine("host_player()", "", "", body);
    assert!(same_at_each_goal(&src).is_empty());
}

/// Without the optimiser a program has more variables, not more warnings.
#[test]
fn a_build_that_leaves_passes_out_says_the_same() {
    for (body, said) in [
        ("kill(event_player(), null);", 1),
        ("if 1 > 2 { kill(event_player(), null); } feed = 1;", 0),
        (
            "let ok = event_player() != null; if ok { kill(event_player(), null); }",
            0,
        ),
        (
            "let p = event_player(); let q = p; if q == null { return; } seen = q.kills;",
            0,
        ),
    ] {
        let src = format!("#[subroutine] fn show() {{ {body} }}\n{RUN}");
        assert_eq!(same_at_each_goal(&src).len(), said, "{src}");
    }
}

/// A copy the compiler makes, for an initial value, has a name of its own
/// (`show_1_global`): the subroutine it is of is named, and each of two
/// from one `#[each]`, whose declarations are at one place.
#[test]
fn a_copy_has_the_name_of_its_subroutine() {
    let w = same_at_each_goal(
        "#[each(k: 1 | 2)] #[subroutine(player)] fn show_{k}(num: Number) -> Number {
             let x = feed; feed = num; kill(event_player(), null); return x * num + x; }
         global one: Number = show_1(3); global two: Number = show_2(3);
         rule \"p\" on each_player { show_1(2); show_2(1); }",
    );
    let mut names: Vec<&str> = (w.iter())
        .map(|d| d.message.split('`').nth(1).unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["show_1", "show_2"]);
}

#[test]
fn a_copy_and_its_subroutine_are_told_of_once() {
    let src = "#[subroutine(player)] fn show(num: Number) -> Number {
            kill(event_player(), null); feed += num; return feed;
        }
        global first: Number = show(3);
        rule \"g\" { wait(1); show(3); }";
    let (_, out) = compile(src);
    assert_eq!(out.unwrap().matches("Subroutine;").count(), 2);
    warned(src, &["`show` reads", "initialize globals\" and \"g\""]);
}

/// A local nothing reads is not in the default build, which every build is
/// judged by: nothing to warn of, with `--no-opt` too.
#[test]
fn a_use_the_default_build_removes_is_not_warned_of() {
    let src = format!(
        "#[subroutine] fn show() {{
            let mut q = event_player();
            if feed % 2 == 0 {{ q = host_player(); }}
        }}\n{RUN}"
    );
    let told: Vec<usize> = at_each_goal(&src).iter().map(Vec::len).collect();
    assert_eq!(told, [0; 5]);
}

/// A method is named as E0504 names it.
#[test]
fn a_method_has_the_name_e0504_gives_it() {
    let method = |attr: &str, body: &str| {
        format!(
            "struct Bell {{ n: Number }}
             impl Bell {{ {attr} fn ring() {{ {body} }} }}
             rule \"g\" {{ wait(1); Bell::ring(); }}"
        )
    };
    let named = |d: &Diagnostic| d.message.split('`').nth(1).unwrap().to_string();
    let d = warned(&method("#[subroutine]", "kill(event_player(), null);"), &[]);
    let kept = "let k = feed; feed = 9; seen = k;";
    let (diags, _) = compile(&method("#[subroutine(player)]", kept));
    let e = diags.iter().find(|d| d.code == "E0504").expect("E0504");
    assert_eq!((named(&d), named(e)), ("ring".into(), "ring".into()));
}

/// Every way out the help gives, done to the letter.
#[test]
fn each_way_out_works() {
    for attr in ["#[subroutine]", "#[subroutine(player)]"] {
        let show = |attr: &str, params: &str, body: &str| {
            format!("{attr} fn show({params}) {{ wait(1); {body} }}\n")
        };
        let use_it = "event_player().kills = 1; kill(event_player(), null);";
        let src = format!("{}{RUN}", show(attr, "", use_it));
        let d = warned(&src, &[]);
        let help = d.help.concat();

        let test = "if entity_exists(event_player()) {";
        assert!(help.contains(test), "{help}");
        silent(&format!(
            "{}{RUN}",
            show(attr, "", &format!("{test} {use_it} }}"))
        ));

        let pass = "rule \"g\" { wait(1); show(host_player()); }";
        let with = show(attr, "p: Player", "p.kills = 1; kill(p, null);");
        assert!(help.contains("pass the player in"), "{help}");
        if attr == "#[subroutine]" {
            assert!(!help.contains("subroutine(player)"), "{help}");
            silent(&format!("{with}{pass}"));
        } else {
            let more = "pass the player in and write `#[subroutine]` for `#[subroutine(player)]`";
            assert!(help.contains(more), "{help}");
            let (diags, _) = compile(&format!("{with}{pass}"));
            assert!(diags.iter().any(|d| d.code == "E0504"), "{diags:?}");
            silent(&format!("{}{pass}", with.replace("(player)]", "]")));
        }

        assert!(help.contains("run it from player rules only"), "{help}");
        silent(&format!(
            "{}rule \"p\" on each_player {{ show(); }}",
            show(attr, "", use_it)
        ));
        assert!(help.contains("`#[allow(W0115)]`"), "{help}");
        silent(&format!("#[allow(W0115)] {src}"));
    }
}

/// No player of an event is there in a global rule: a test of any guards.
#[test]
fn a_test_of_any_player_of_the_event_guards() {
    for who in ["attacker()", "victim()", "healer()", "healee()"] {
        for body in [
            format!("if {who} != null {{ kill({who}, null); }}"),
            format!("if entity_exists({who}) {{ kill({who}, event_player()); }}"),
            format!("if null == {who} {{ return; }} kill(event_player(), {who});"),
        ] {
            silent(&format!(
                "#[subroutine] fn show() {{ wait(1); {body} }}\n{RUN}rule \"d\" on died {{ show(); }}"
            ));
        }
    }
    // A number of the event is 0, which a player event can give too, and
    // these players may be there.
    for test in [
        "event_damage() != 0",
        "host_player() != null",
        "event_player() == host_player()",
    ] {
        warned(
            &format!(
                "#[subroutine] fn show() {{ if {test} {{ kill(attacker(), null); }} }}\n{RUN}"
            ),
            &["`attacker()`"],
        );
    }
}

/// Every way through an `if` leaves, one of them for want of a player.
#[test]
fn an_if_that_always_leaves_without_a_player_guards() {
    for body in [
        "if feed > 0 { return; } else { if event_player() == null { return; } } kills = 1;",
        "if feed > 0 { return; } else if event_player() == null { return; } kills = 1;",
        "match feed { 1 => { return; } _ => { if event_player() == null { return; } } } kills = 1;",
    ] {
        silent(&format!(
            "#[subroutine(player)] fn show() {{ {body} }}\n{RUN}"
        ));
    }
    for body in [
        "if feed > 0 { feed = 1; } else { if event_player() == null { return; } } kills = 1;",
        "if feed > 0 { return; } else { if event_player() != null { return; } } kills = 1;",
        "if feed > 0 { return; } else if feed > 9 { return; } kills = 1;",
    ] {
        warned(
            &format!("#[subroutine(player)] fn show() {{ {body} }}\n{RUN}"),
            &["`show`"],
        );
    }
}

/// A test in one branch, or a wait in one, says nothing of another branch.
#[test]
fn a_local_is_followed_through_branches() {
    let both = format!("{RUN}rule \"p\" on each_player {{ show(); }}");
    let sub = |body: &str| {
        format!("#[subroutine] fn show() {{ let p = event_player(); {body} }}\n{both}")
    };
    silent(&sub(
        "if feed > 1 { wait(1); } else if p != null { kill(p, null); p.kills = 1; }",
    ));
    silent(&sub(
        "if feed > 1 { feed = 1; } else { feed = 2; } if p == null { return; } kill(p, null); p.kills = 1;",
    ));
    warned(
        &sub(
            "if feed > 1 { feed = 2; } else { wait(1); } if p != null { kill(p, null); p.kills = 1; }",
        ),
        &["`show`"],
    );
}

/// The time grows with the size of a subroutine, not with a power of the
/// number of its locals: 2,000 took over a second.
#[test]
fn many_locals_of_the_player_are_quick() {
    let time = |n: usize| {
        let body: String = (0..n)
            .map(|i| format!("let p{i} = event_player(); if feed > {i} {{ kill(p{i}, null); p{i}.kills = 1; }} "))
            .collect();
        let src = format!("#[subroutine] fn show() {{ {body} }}\n{RUN}");
        let start = std::time::Instant::now();
        let (diags, _) = compile(&src);
        assert!(diags.iter().any(|d| d.code == "W0115"), "{diags:?}");
        start.elapsed()
    };
    time(50);
    let few = (0..3).map(|_| time(200)).min().unwrap();
    let many = (0..3).map(|_| time(1600)).min().unwrap();
    // 8 times as many: 8 times the time, 512 if it grew with the cube.
    assert!(many < few * 40, "200: {few:?}, 1600: {many:?}");
}

/// E0504 refuses the program for the same rules: it is the one report.
#[test]
fn not_beside_e0504() {
    let (diags, out) = compile(&format!(
        "#[subroutine(player)] fn show() {{ let k = feed; feed = 9; seen = k; kills = 1; }}
         #[subroutine] fn other() {{ kill(event_player(), null); wait(1); }}
         rule \"h\" {{ wait(1); other(); }}\n{RUN}"
    ));
    assert!(out.is_none());
    let n = |c: &str| diags.iter().filter(|d| d.code == c).count();
    assert_eq!((n("E0504"), n("W0115")), (1, 1), "{diags:?}");
    let w = diags.iter().find(|d| d.code == "W0115").unwrap();
    assert!(w.message.contains("`other`"), "{}", w.message);
}

/// The test of an `else if` is part of the whole `if`.
#[test]
fn a_use_in_an_else_if_is_shown_at_the_if() {
    let src = format!(
        "#[subroutine] fn show() {{ if feed > 9 {{ feed = 1; }} else if event_player().kills > 1 {{ feed = 2; }} }}\n{RUN}"
    );
    let d = warned(&src, &["reads the event player's `kills`"]);
    assert!(at(&src, &d).starts_with("if feed > 9"), "{}", at(&src, &d));
}

/// The examples of docs/language.md and docs/diagnostics.md.
#[test]
fn the_examples_in_the_docs() {
    let of = |doc: &str, name: &str| -> String {
        let doc = doc.replace("\r\n", "\n");
        let at = doc.find(name).expect("the example");
        let from = doc[..at].rfind("```rust\n").unwrap() + "```rust\n".len();
        doc[from..].split("```").next().unwrap().to_string()
    };
    let round = "rule \"round\" { wait(60); cheer(); }";
    let guide = of(include_str!("../../../docs/language.md"), "fn cheer()");
    silent(&format!("global rounds: Number = 0;\n{guide}\n{round}"));
    let codes = of(include_str!("../../../docs/diagnostics.md"), "fn cheer()");
    warned(&codes, &["`cheer`", "\"round\""]);
}

/// Folded away, a use is not in the program.
#[test]
fn the_finished_program_is_judged() {
    let src =
        format!("#[subroutine(player)] fn show() {{ if 1 > 2 {{ kills = 1; }} feed = 1; }}\n{RUN}");
    silent(&src);
}

#[test]
fn a_build_of_workshop_text_is_not_judged() {
    let (_, out) = compile(&format!(
        "#[subroutine] fn show() {{ kill(event_player(), null); }}\n{RUN}"
    ));
    let mut d = Diagnostics::new();
    let p = parse_workshop(&out.unwrap(), 0, &mut d);
    let c = overrust_compiler::compile_program(p, Options::default());
    assert!(c.output.is_some());
    assert!(!c.diags.list.iter().any(|d| d.code == "W0115"));
}

/// An error elsewhere in the program does not send the check back to the
/// build without the optimiser, where a copy of a tested local still warns.
#[test]
fn an_error_elsewhere_adds_no_warning() {
    let src = "global w115_seen: Number = -1;\nglobal w115_feed: Number = 5;\n\
        player w115_kills: Number = 3;\n\
        #[subroutine] fn show() { let p = event_player(); let q = p; if q == null { return; } w115_seen = q.w115_kills; }\n\
        rule \"g\" { wait(1); show(); }\n\
        #[subroutine(player)] fn keep() { let k = w115_feed; w115_feed = 9; wait(1); w115_seen = k; }\n\
        rule \"h\" { wait(1); keep(); }\n";
    for optimize in [true, false] {
        let opts = Options {
            optimize,
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", src, opts);
        let codes: Vec<_> = c.diags.list.iter().map(|d| d.code).collect();
        assert_eq!(codes, ["E0504"], "optimize: {optimize}");
    }
}
