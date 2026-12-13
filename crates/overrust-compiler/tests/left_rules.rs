//! `left` rules keep nothing on the player who left.
//!
//! In game (2026-12-13, facts pastes P8 and P9): in a `Player Left Match`
//! rule the leaver's player variables read 0 and every write to them is
//! lost, so a `For Player Variable` there runs 0 turns and a `While` on
//! one never ends. The same steps work in a joined rule. The compiler
//! therefore keeps such a rule's locals, loop counters and temporaries in
//! global variables. A subroutine it runs that other rules run too is
//! compiled twice: the others keep their player's own variables.

use overrust_compiler::{Options, compile_str};

fn compile(src: &str) -> (String, Vec<(&'static str, String)>) {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let diags = (c.diags.list.iter())
        .map(|d| (d.code, d.message.clone()))
        .collect();
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags));
    (out, diags)
}

fn codes(src: &str) -> Vec<&'static str> {
    compile(src).1.into_iter().map(|d| d.0).collect()
}

/// A loop with a counter and locals, in a rule on `event`.
fn sweep(event: &str) -> String {
    format!(
        "global total: Number;
        global scores: [Number];
        rule \"r\" on {event}(team: All, player: All) {{
            for i in 0..scores.len() {{
                let a = scores[i] + total;
                total = a * a + i;
            }}
        }}"
    )
}

#[test]
fn a_left_rule_keeps_its_locals_in_global_variables() {
    let (out, diags) = compile(&sweep("left"));
    assert!(out.contains("For Global Variable("), "{out}");
    assert!(!out.contains("For Player Variable("), "{out}");
    assert!(!out.contains("Event Player"), "{out}");
    assert!(diags.is_empty(), "{diags:?}");
}

#[test]
fn other_player_rules_keep_theirs_on_the_player() {
    let (out, _) = compile(&sweep("joined"));
    assert!(out.contains("For Player Variable(Event Player"), "{out}");
}

/// A subroutine with a parameter, a local and a result, run by rules on
/// `events`.
fn shared(attr: &str, body: &str, events: &[&str]) -> String {
    let rules: String = (events.iter().enumerate())
        .map(|(i, e)| {
            format!(
                "rule \"r{i}\" on {e}(team: All, player: All) {{ total = add(total + {i}); }}\n"
            )
        })
        .collect();
    format!(
        "global total: Number;
        #[subroutine{attr}] fn add(n: Number) -> Number {{ {body} }}
        {rules}"
    )
}

const PURE: &str = "let twice = n * total; return twice * twice + n;";
const WAITS: &str = "let twice = n * total; wait(1); return twice + total;";

/// The rules of compiled text, by name.
fn rules(out: &str) -> Vec<(&str, &str)> {
    (out.split("\nrule(\"").skip(1))
        .filter_map(|r| r.split_once("\")"))
        .collect()
}

/// The names of the subroutines rule `name` runs, directly or not.
fn runs(out: &str, name: &str) -> Vec<String> {
    let rules = rules(out);
    let mut seen: Vec<String> = Vec::new();
    let mut todo = vec![name.to_string()];
    while let Some(n) = todo.pop() {
        let body = rules.iter().find(|r| r.0 == n).expect(&n).1;
        for call in ["Call Subroutine(", "Start Rule("] {
            for part in body.split(call).skip(1) {
                let callee: String = (part.chars())
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !seen.contains(&callee) {
                    seen.push(callee.clone());
                    todo.push(callee);
                }
            }
        }
    }
    seen
}

/// A `left` rule "l" with `body`, beside `others`: nothing it runs is on
/// the leaver, and the other rules, with all they run, are what they are
/// without it. Returns the diagnostics.
fn apart(others: &str, body: &str) -> Vec<(&'static str, String)> {
    let with = format!("{others}\nrule \"l\" on left(team: All, player: All) {{ {body} }}");
    let (out, diags) = compile(&with);
    let all = rules(&out);
    for name in std::iter::once("l".to_string()).chain(runs(&out, "l")) {
        let text = all.iter().find(|r| r.0 == name).expect(&name).1;
        assert!(!text.contains("Event Player."), "{body}: {name}: {text}");
        assert!(!text.contains("Player Variable("), "{body}: {name}: {text}");
    }
    let (alone, _) = compile(others);
    for (name, text) in rules(&alone) {
        let now = all.iter().find(|r| r.0 == name).map(|r| r.1.trim_end());
        assert_eq!(now, Some(text.trim_end()), "{body}: {name} changed");
    }
    diags
}

#[test]
fn a_subroutine_of_a_left_rule_keeps_its_locals_in_global_variables() {
    let (out, diags) = compile(&shared("", PURE, &["left"]));
    assert!(!out.contains("Event Player."), "{out}");
    assert!(!out.contains("add_left"), "one copy is enough: {out}");
    assert!(diags.is_empty(), "{diags:?}");
    let diags = apart(&shared("", PURE, &["died"]), "total = add(total);");
    assert!(diags.is_empty(), "{diags:?}");
    // Not run on `left`: per player, as before.
    let (out, _) = compile(&shared("", PURE, &["died"]));
    assert!(out.contains("Event Player."), "{out}");
}

#[test]
fn a_subroutine_kept_global_is_not_copied() {
    for (attr, events) in [("(global)", &["died"][..]), ("", &[])] {
        let others = shared(attr, PURE, events);
        let global = if events.is_empty() {
            "rule \"g\" { total = add(2); }"
        } else {
            ""
        };
        let src = format!(
            "{others}{global}\nrule \"l\" on left(team: All, player: All) {{ total = add(1); }}"
        );
        let (out, _) = compile(&src);
        assert!(!out.contains("add_left"), "{out}");
        assert!(!out.contains("Event Player."), "{out}");
    }
    // One told to be global, running one that is not, is.
    let others = "global total: Number;
        #[subroutine] fn inner() -> Number { let a = total + 1; total = a * a; return a; }
        #[subroutine(global)] fn outer() { total += inner(); }
        rule \"d\" on died(team: All, player: All) { outer(); total = inner(); }";
    apart(others, "outer();");
}

#[test]
fn a_subroutine_called_through_another_one_too() {
    let others = "global total: Number;
        #[subroutine] fn inner() { for i in 0..5 { let a = total + i; total = a * a; } }
        #[subroutine] fn outer() { inner(); total += 1; }
        rule \"d\" on died(team: All, player: All) { outer(); inner(); }";
    apart(others, "outer();");
    apart(others, "inner(); outer(); inner();");
}

/// However a `left` rule reaches a subroutine that another player rule
/// runs too, its locals are not the player's.
#[test]
fn every_way_to_reach_a_subroutine_counts() {
    let head = "global total: Number;
        global points: [Number];
        struct S { v: Number }
        impl S {
            #[subroutine] fn method(self) -> Number { let a = self.v * total; return a * a; }
            #[subroutine] fn path() { let a = total + 1; total = a * a; }
            fn inlined(self) { work(); }
            fn through() { Self::path(); }
        }
        trait Runs { fn run(self); }
        impl Runs for S { fn run(self) { work(); } }
        fn dflt(x: Number = given()) -> Number { return x; }
        fn nested(x: Number = dflt()) -> Number { return x; }
        #[subroutine] fn own(x: Number = given()) -> Number { return x * x + total; }
        #[subroutine] fn given() -> Number { let a = total + 1; total = a * a; return a; }
        fn each(x: Number) -> Number { work(); return x; }
        #[subroutine] fn work() { let a = total + 1; total = a * a; }
        rule \"d\" on died(team: All, player: All) {
            work(); total = given(); total = own(3); total = own(4); S::path(); total = S { v: 2 }.method();
        }";
    let ways = [
        "total = dflt();",
        "total = nested();",
        "total = own();",
        "S::path();",
        "S::through();",
        "total = S { v: 1 }.method();",
        "S { v: 1 }.inlined();",
        "S { v: 1 }.run();",
        "start_rule(work, RestartRule);",
        "for i in 0..3 { if i > 1 { total = each(i); } }",
    ];
    for way in ways {
        let src = format!("{head}\nrule \"l\" on left(team: All, player: All) {{ {way} }}");
        assert!(!runs(&compile(&src).0, "l").is_empty(), "{way}");
        apart(head, way);
    }
}

#[test]
fn a_recursive_one_keeps_its_stack_in_a_global_variable() {
    let others = "global total: Number;
        #[subroutine] fn fact(n: Number) -> Number {
            if n <= 1 { return 1; }
            return n * fact(n - 1);
        }
        rule \"d\" on died(team: All, player: All) { total = fact(4); }";
    apart(others, "total = fact(5);");
}

/// Reported by the review of the first fix: sharing a subroutine with a
/// `left` rule moved it to global variables for everyone.
#[test]
fn other_rules_keep_their_players_own_whatever_a_left_rule_runs() {
    let hud = "#[subroutine] fn show(n: Number) {
            create_hud_text(visible_to: event_player(), header: n, location: HudLocation::Left,
                reevaluation: HudReevaluation::VisibleToAndString);
        }
        rule \"j\" on joined(team: All, player: All) { show(event_player().slot_of() * 2); }";
    apart(hud, "show(99);");
    let score = "global ok: Number;
        global wrong: Number;
        struct A { v: Number }
        struct B { v: Number }
        impl A {
            fn score(self) -> Number { return 1; }
            fn get(self) -> Number { return 2; }
        }
        impl B { fn get(self) -> Number { return score(self.v); } }
        #[subroutine] fn score(n: Number) -> Number { let k = n * 2; wait(1); return k + n; }
        rule \"d\" on each_player(team: All, player: All) {
            wait(2);
            let me = event_player().slot_of() + 1;
            let g = score(me);
            if g == me * 3 { ok += 1; } else { wrong += 1; }
        }";
    let w = apart(score, "ok += score(0);");
    assert!(w.iter().any(|d| d.0 == "W0112"), "{w:?}");
    // The same names, but no subroutine is run.
    for body in [
        "let score = random_integer(1, 9); ok += score * score;",
        "ok += A { v: 0 }.score();",
        "ok += A { v: 0 }.get();",
    ] {
        let w = apart(score, body);
        assert!(!w.iter().any(|d| d.0 == "W0112"), "{body}: {w:?}");
    }
}

#[test]
fn a_method_only_player_rules_run_keeps_its_locals_on_the_player() {
    let src = "global ok: Number;
        struct Track { id: Number }
        impl Track {
            #[subroutine] fn calc(self) -> Number { let k = self.id * 2; wait(1); return k + self.id; }
        }
        rule \"d\" on each_player(team: All, player: All) {
            ok += Track { id: event_player().slot_of() }.calc();
        }";
    let (out, diags) = compile(src);
    assert!(out.contains("Event Player.calc_self_id"), "{out}");
    assert!(diags.is_empty(), "{diags:?}");
    apart(src, "ok += Track { id: 3 }.calc();");
}

#[test]
fn a_global_rule_is_seen_through_a_method() {
    let src = "player k: Number;
        global total: Number;
        struct S { v: Number }
        impl S { #[subroutine] fn m(self) -> Number { let a = self.v * total; return a * a + k; } }
        rule \"g\" { total = S { v: 2 }.m(); }
        rule \"l\" on left(team: All, player: All) { total = S { v: 3 }.m(); }";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    assert!(
        c.diags.list.iter().any(|d| d.code == "E0407"),
        "{:?}",
        c.diags
    );
}

#[test]
fn a_subroutine_of_a_left_rule_may_still_use_the_event_player() {
    let src = "global last: Player;
        #[subroutine] fn note() { last = event_player(); }
        rule \"l\" on left(team: All, player: All) { note(); }";
    let (out, _) = compile(src);
    assert!(out.contains("Global.last = Event Player"), "{out}");
}

#[test]
fn a_local_across_a_wait_is_shared_by_the_players_who_leave() {
    let rule = |body: &str| {
        format!(
            "global total: Number;
            rule \"l\" on left(team: All, player: All) {{ {body} }}"
        )
    };
    let across = rule("let before = total; wait(1); total = before * before;");
    let (_, diags) = compile(&across);
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].0, "W0112");
    assert!(diags[0].1.contains("`before`"), "{}", diags[0].1);
    // Not read after the wait: nothing is shared.
    let before = rule("let before = total; total = before * before; wait(1); total += 1;");
    assert!(!codes(&before).contains(&"W0112"));
    // Read by the wait itself, before it waits.
    let within = rule("let delay = total * total; wait(delay); total += 1;");
    assert!(!codes(&within).contains(&"W0112"));
    // Read again and again while the game waits.
    let until = rule("let goal = total * total; wait_until(total > goal, 5); total += 1;");
    assert!(codes(&until).contains(&"W0112"));
    // Read again by the next turn of a loop that ends with a wait.
    let looped = rule("let before = total; for i in 0..3 { total += before * i; wait(1); }");
    assert!(codes(&looped).contains(&"W0112"));
    // A loop's own counter and array, wherever in the body the wait is.
    for body in [
        "for i in 0..3 { total += i; wait(1); }",
        "for i in 0..3 { wait(1); total += i; }",
        "for i in 0..3 { wait(1); }",
        "for p in all_players() { total += p.health(); wait(1); }",
        "for v in vs { total += v.n * v.k; wait(1); }",
    ] {
        let src = format!(
            "struct V {{ n: Number, k: Number }} global vs: [V]; {}",
            rule(body)
        );
        assert!(codes(&src).contains(&"W0112"), "{body}");
    }
    // A wait after the loop is not inside it.
    let after = rule("for i in 0..3 { total += i; } wait(1); total += 1;");
    assert!(!codes(&after).contains(&"W0112"));
    // The same in a subroutine it runs.
    assert!(codes(&shared("", WAITS, &["left"])).contains(&"W0112"));
    assert!(!codes(&shared("", WAITS, &["died"])).contains(&"W0112"));
}

/// `#[subroutine(player)]` says where a subroutine keeps its locals: a
/// player who has left has no such place, so a `left` rule's are global.
#[test]
fn a_subroutine_told_to_use_the_player_is_copied_too() {
    apart(&shared("(player)", PURE, &["died"]), "total = add(total);");
    let (out, _) = compile(&shared("(player)", PURE, &["left"]));
    assert!(!out.contains("Event Player."), "{out}");
}

#[test]
fn what_reads_a_local_later_warns_without_a_wait() {
    let rule = |body: &str| {
        format!(
            "global total: Number;
            #[subroutine] fn show(n: Number) {{
                create_hud_text(visible_to: all_players(), header: n, location: HudLocation::Left,
                    reevaluation: HudReevaluation::VisibleToAndString);
            }}
            rule \"l\" on left(team: All, player: All) {{ {body} }}"
        )
    };
    for body in [
        "show(total);",
        "let n = total * 2; create_hud_text(visible_to: all_players(), header: n,
            location: HudLocation::Left, reevaluation: HudReevaluation::VisibleToAndString);",
    ] {
        assert!(codes(&rule(body)).contains(&"W0112"), "{body}");
    }
    let once = "let n = total * 2; create_hud_text(visible_to: all_players(), header: n,
        location: HudLocation::Left, reevaluation: HudReevaluation::None);";
    assert!(!codes(&rule(once)).contains(&"W0112"));
}

/// Indirect uses of the leaver's own variables, found in the finished
/// program.
#[test]
fn the_leavers_variables_warn_through_an_alias_too() {
    let head = "player k: Number;
        global total: Number;
        struct W { p: Player }
        impl W { fn g(self) -> Number { return self.p.k; } }
        fn helper(p: Player) -> Number { return p.k; }
        #[subroutine] fn reads() { total = event_player().k; }";
    for body in [
        "let p = event_player(); total = p.k;",
        "total = helper(event_player());",
        "let p = event_player(); if total > 2 { total = p.k; } wait(1); total += p.k;",
        "let p = event_player(); let q = p; wait(1); total = q.k + p.k;",
        "total = W { p: event_player() }.g();",
        "reads();",
        "for event_player().k in 0..5 { total += 1; }",
        "set_player_var(event_player(), k, 3);",
        "chase_player_var_over_time(event_player(), k, 5, 1);",
    ] {
        let on = |e: &str| format!("{head} rule \"r\" on {e}(team: All, player: All) {{ {body} }}");
        let n = |e: &str| codes(&on(e)).iter().filter(|c| **c == "W0113").count();
        assert_eq!(n("left"), 1, "{body}");
        assert_eq!(n("died"), 0, "{body}");
    }
}

#[test]
fn the_leavers_own_variables_warn() {
    let rule = |event: &str, body: &str| {
        format!(
            "struct Pos {{ x: Number, y: Number }}
            player kills: Number;
            player at: Pos;
            global total: Number;
            global saved: Player;
            rule \"l\" on {event}(team: All, player: All) {{ {body} }}"
        )
    };
    let uses = [
        "total = kills;",
        "total = event_player().kills;",
        "kills = 3;",
        "event_player().kills += 3;",
        "total = at.x;",
        "at.y = 2;",
        "at = Pos { x: 1, y: 2 };",
        "total = event_player().at.x;",
        "event_player().at = Pos { x: 1, y: 2 };",
    ];
    for body in uses {
        let w: Vec<_> = (codes(&rule("left", body)).into_iter())
            .filter(|c| *c == "W0113")
            .collect();
        assert_eq!(w, ["W0113"], "{body}");
        assert!(!codes(&rule("died", body)).contains(&"W0113"), "{body}");
    }
    // Once for each variable, however often it is used.
    let often = rule("left", "total = kills; total += kills; kills = 0;");
    assert_eq!(codes(&often), ["W0113"]);
    // Another player's variable is there.
    let other = rule(
        "left",
        "total = host_player().kills; saved = event_player();",
    );
    assert!(!codes(&other).contains(&"W0113"));
}

#[test]
fn a_condition_on_the_leavers_variable_warns() {
    let src = "player alive: Bool;
        global total: Number;
        rule \"l\" on left(team: All, player: All) when alive { total += 1; }";
    assert!(codes(src).contains(&"W0113"));
}

fn errors(src: &str) -> Vec<String> {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    (c.diags.list.iter())
        .filter(|d| d.code.starts_with('E'))
        .map(|d| format!("{} {} {:?}", d.code, d.message, d.notes))
        .collect()
}

/// What needs no storage needs no copy, so a program at the limit of
/// subroutines still compiles.
#[test]
fn a_subroutine_that_keeps_nothing_is_not_copied() {
    let mut src = String::from("global total: Number;\n");
    for i in 0..128 {
        src += &format!("#[subroutine] fn s{i}() {{ total += {i}; }}\n");
    }
    let calls: String = (0..128).map(|i| format!("s{i}(); ")).collect();
    src += &format!("rule \"d\" on died(team: All, player: All) {{ {calls} }}\n");
    src += "rule \"l\" on left(team: All, player: All) { s5(); }";
    assert_eq!(errors(&src), [""; 0]);
    assert!(!compile(&src).0.contains("_left"));
}

/// An error only the copy has says that it is the copy's.
#[test]
fn an_error_in_the_copy_names_it() {
    let src = "#[subroutine] fn run() {
            let x = event_player().slot_of() * 2;
            chase_player_var_at_rate(event_player(), x, 10, 1);
            wait(1);
            small_message(all_players(), x);
        }
        rule \"d\" on died(team: All, player: All) { run(); }
        rule \"l\" on left(team: All, player: All) { run(); }";
    let e = errors(src);
    assert!(
        e.iter()
            .any(|e| e.starts_with("E0455") && e.contains("copy of `run`")),
        "{e:?}"
    );
    let mut src = String::new();
    for i in 0..119 {
        src += &format!("global g{i}: Number;\n");
    }
    let lets: String = (0..12).map(|i| format!("let x{i} = g{i} * 3; ")).collect();
    let uses: String = (0..12).map(|i| format!("g{i} = x{i} * x{i}; ")).collect();
    src += &format!(
        "#[subroutine] fn run() {{ {lets} wait(1); {uses} }}
        rule \"d\" on died(team: All, player: All) {{ run(); }}
        rule \"l\" on left(team: All, player: All) {{ run(); }}"
    );
    let e = errors(&src);
    assert!(
        e.iter()
            .any(|e| e.starts_with("E0500") && e.contains("copies of `run`")),
        "{e:?}"
    );
}
