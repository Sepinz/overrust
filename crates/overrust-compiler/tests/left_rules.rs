//! `left` rules keep nothing on the player who left.
//!
//! In game (2026-12-13, facts pastes P8 and P9): in a `Player Left Match`
//! rule the leaver's player variables read 0 and every write to them is
//! lost, so a `For Player Variable` there runs 0 turns and a `While` on
//! one never ends. The same steps work in a joined rule. The compiler
//! therefore keeps such a rule's locals, loop counters and temporaries in
//! global variables, and those of every subroutine it runs.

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

#[test]
fn a_subroutine_of_a_left_rule_keeps_its_locals_in_global_variables() {
    for events in [&["left"][..], &["left", "died"], &["died", "left"]] {
        let (out, diags) = compile(&shared("", PURE, events));
        assert!(!out.contains("Event Player."), "{out}");
        assert!(!out.contains("Player Variable("), "{out}");
        assert!(diags.is_empty(), "{diags:?}");
    }
    // Not run on `left`: per player, as before.
    let (out, _) = compile(&shared("", PURE, &["died"]));
    assert!(out.contains("Event Player."), "{out}");
}

#[test]
fn a_subroutine_called_through_another_one_too() {
    let src = "global total: Number;
        #[subroutine] fn inner() { for i in 0..5 { let a = total + i; total = a * a; } }
        #[subroutine] fn outer() { inner(); total += 1; }
        rule \"l\" on left(team: All, player: All) { outer(); }
        rule \"d\" on died(team: All, player: All) { outer(); inner(); }";
    let (out, _) = compile(src);
    assert!(out.contains("For Global Variable("), "{out}");
    assert!(!out.contains("Event Player"), "{out}");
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
        fn each(x: Number) -> Number { work(); return x; }
        #[subroutine] fn work() { let a = total + 1; total = a * a; }
        rule \"d\" on died(team: All, player: All) {
            work(); S::path(); total = S { v: 2 }.method();
        }";
    let ways = [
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
        let (out, _) = compile(&src);
        // What the `left` rule runs, by the names of the subroutines.
        let mut todo = vec!["l".to_string()];
        let mut seen = Vec::new();
        while let Some(name) = todo.pop() {
            let at = out.find(&format!("rule(\"{name}\")")).expect(&name);
            let body = &out[at..][..out[at..].find("\n}").unwrap()];
            assert!(!body.contains("Event Player."), "{way}: {name}: {body}");
            for call in ["Call Subroutine(", "Start Rule("] {
                for part in body.split(call).skip(1) {
                    let callee: String = part
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    if !seen.contains(&callee) {
                        seen.push(callee.clone());
                        todo.push(callee);
                    }
                }
            }
        }
        assert!(!seen.is_empty(), "{way} runs no subroutine: {out}");
    }
}

#[test]
fn a_recursive_one_keeps_its_stack_in_a_global_variable() {
    let src = "global total: Number;
        #[subroutine] fn fact(n: Number) -> Number {
            if n <= 1 { return 1; }
            return n * fact(n - 1);
        }
        rule \"l\" on left(team: All, player: All) { total = fact(5); }
        rule \"d\" on died(team: All, player: All) { total = fact(4); }";
    let (out, _) = compile(src);
    assert!(out.contains("Global._stack"), "{out}");
    assert!(!out.contains("Event Player"), "{out}");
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

#[test]
fn a_subroutine_told_to_use_the_player_warns_on_left() {
    assert!(codes(&shared("(player)", PURE, &["left"])).contains(&"W0112"));
    assert!(codes(&shared("(player)", PURE, &["died"])).is_empty());
    // No locals, nothing to lose.
    let bare = "global total: Number;
        #[subroutine(player)] fn note() { total += 1; }
        rule \"l\" on left(team: All, player: All) { note(); }";
    assert!(codes(bare).is_empty());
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
