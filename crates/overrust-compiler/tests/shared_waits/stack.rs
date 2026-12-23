//! W0110: recursion that waits while values are on the stack, and runs of
//! it that overlap. Only the stack can mix here: no parameter or local is
//! read after the wait but what the stack gives back, so W0109 is silent.
//! Each way out the help names is followed, and must end right and silent.

use super::*;

/// Adds 1 to `n` to the event player's `mine`, with `n` calls waiting.
pub(super) fn add(attr: &str) -> String {
    format!(
        "#[subroutine{attr}] fn add(n: Number) {{
            if n == 0 {{ wait(0.5); return; }}
            add(n - 1);
            event_player().mine += n;
        }}"
    )
}

/// Adds 1 to `n` to the element `w` of `sums`, and `w` to the digits of
/// `order`.
pub(super) const TALLY: &str = "global sums: [Number] = [0, 0, 0];
    global order: Number = 0;
    #[subroutine] fn tally(n: Number, w: Number) {
        if n == 0 { wait(0.5); return; }
        tally(n - 1, w);
        sums[w] += n;
        order = order * 10 + w;
    }";

/// Every player runs `call`, each to a depth `k` of their own.
fn each(call: &str) -> String {
    format!(
        "rule \"each\" {EACH} {{
            let k = slot_of(event_player()) + 2;
            wait(1 + k * 0.1);
            {call}
            check(event_player().mine, k * (k + 1) / 2);
        }}"
    )
}

/// Two global rules that run `one` and `two` a fifth of a second apart.
fn two(one: &str, two: &str) -> String {
    format!(
        "rule \"one\" {{ wait(1); {one} check(sums[1], 6); }}
        rule \"two\" {{ wait(1.2); {two} check(sums[2], 3); }}"
    )
}

/// `src` warns of `names`, one warning each, and goes wrong when run.
#[track_caller]
pub(super) fn mixes(src: &str, names: &[&str]) -> Diagnostic {
    let s = run(src);
    assert!(s.bad > 0.0, "no run of {} went wrong: {src}", s.ran);
    assert!(s.w0109.is_empty(), "{:?}\n{src}", s.w0109);
    let said: Vec<&str> = (s.w0110.iter())
        .map(|d| d.message.split('`').nth(1).unwrap())
        .collect();
    assert_eq!(said, names, "{:?}\n{src}", s.w0110);
    s.w0110[0].clone()
}

/// `src` says nothing of runs that share, and every run ends right.
#[track_caller]
pub(super) fn apart(src: &str) {
    let s = run(src);
    assert!(s.w0110.is_empty(), "{:?}\n{src}", s.w0110);
    assert!(!s.codes.contains(&"W0106"), "{:?}\n{src}", s.codes);
    goes_right(s, src);
}

pub(super) fn notes(d: &Diagnostic) -> String {
    d.notes.join("\n")
}

// ------------------------------------------- it was silent, and values mix

#[test]
fn one_rule_for_several_players_on_the_games_stack() {
    let program = |attr: &str| add(attr) + &each("add(k);");
    let d = mixes(&program("(global)"), &["add"]);
    assert_eq!(
        d.message,
        "`add` saves values on the stack across a recursive call that waits, and rule \"each\" runs it for several players at once: their saved values mix"
    );
    assert!(notes(&d).contains("one stack for the whole game"), "{d:?}");
    assert!(helps(&d, "#[subroutine(player)]"), "{:?}", d.help);
    apart(&program("(player)"));
}

/// The other way out, which every such warning gives.
#[test]
fn waiting_outside_the_recursion() {
    let src = "#[subroutine(global)] fn add(n: Number) {
            if n == 0 { return; }
            add(n - 1);
            event_player().mine += n;
        }";
    apart(&(src.to_string() + &each("wait(0.5); add(k);")));
    let d = mixes(&(add("(global)") + &each("add(k);")), &["add"]);
    assert!(helps(&d, "before or after the recursion"), "{:?}", d.help);
}

#[test]
fn the_same_through_start_rule() {
    let program = |attr: &str| {
        format!(
            "{} #[subroutine{attr}] fn go() {{ add(slot_of(event_player()) + 2); }} {}",
            add(attr),
            each("start_rule(go, StartRuleBehavior::DoNothing); wait(2);")
        )
    };
    let d = mixes(&program("(global)"), &["add"]);
    assert!(
        d.message
            .contains("`start_rule(go, ..)` in rule \"each\" runs it for several players at once"),
        "{}",
        d.message
    );
    apart(&program("(player)"));
}

#[test]
fn the_same_through_another_subroutine() {
    let program = |attr: &str| {
        format!(
            "{} #[subroutine] fn via(k: Number) {{ add(k); }} {}",
            add(attr),
            each("via(k);")
        )
    };
    mixes(&program("(global)"), &["add"]);
    apart(&program("(player)"));
}

#[test]
fn two_rules_through_one_subroutine() {
    let via = "#[subroutine] fn via(n: Number, w: Number) { tally(n, w); }";
    let d = mixes(
        &format!("{TALLY} {via} {}", two("via(3, 1);", "via(2, 2);")),
        &["tally"],
    );
    assert_eq!(
        d.message,
        "`tally` saves values on the stack across a recursive call that waits, and 2 rules that run it can overlap: their saved values mix"
    );
    assert!(
        notes(&d).contains("run by rule \"one\" and rule \"two\""),
        "{d:?}"
    );
    assert!(!helps(&d, "#[subroutine(player)]"), "{:?}", d.help);
    assert!(helps(&d, "from one global rule only"), "{:?}", d.help);
    apart(&format!(
        "{TALLY} {via} rule \"one\" {{
            wait(1); via(3, 1); check(sums[1], 6); via(2, 2); check(sums[2], 3);
        }}"
    ));
}

/// "From one rule only" is not enough: the rule starts it too.
#[test]
fn a_rule_that_starts_and_calls_it() {
    let program = |start: &str| {
        format!(
            "{TALLY} #[subroutine] fn go() {{ tally(feed, feed - 1); }}
            rule \"one\" {{
                wait(1); feed = 3; {start} wait(0.2); feed = 2; go();
                wait(2); check(order, 22211);
            }}"
        )
    };
    let d = mixes(
        &program("start_rule(go, StartRuleBehavior::DoNothing);"),
        &["tally"],
    );
    assert!(d.message.contains("2 runs of it can overlap"), "{d:?}");
    assert!(helps(&d, "without `start_rule`"), "{:?}", d.help);
    apart(&program("go();"));
}

/// Each has one rule, and they push on one stack: each is warned of.
#[test]
fn two_recursions_on_one_stack() {
    let other = TALLY
        .replace("tally", "count")
        .replace("global sums: [Number] = [0, 0, 0];", "")
        .replace("global order: Number = 0;", "");
    let d = mixes(
        &format!("{TALLY} {other} {}", two("tally(3, 1);", "count(2, 2);")),
        &["tally", "count"],
    );
    assert!(
        d.message
            .contains("2 rules that run it or other recursion on that stack can overlap"),
        "{}",
        d.message
    );
    assert!(
        notes(&d).contains("rule \"two\" runs `count`, on the same stack"),
        "{d:?}"
    );
    // One rule for each is what the program has: the help says one for both.
    assert!(helps(&d, "call `tally` and `count` from"), "{:?}", d.help);
    apart(&format!(
        "{TALLY} {other} rule \"one\" {{
            wait(1); tally(3, 1); check(sums[1], 6); count(2, 2); check(sums[2], 3);
        }}"
    ));
}

/// A stack for each player, and two rules of one player.
#[test]
fn a_players_stack_run_twice_for_one_player() {
    let sums = "player deep: Number = 0;
        #[subroutine(player)] fn sum(n: Number, w: Number) {
            if n == 0 { wait(0.5); return; }
            sum(n - 1, w);
            if w == 1 { event_player().mine += n; } else { event_player().deep += n; }
        }";
    let d = mixes(
        &format!(
            "{sums} rule \"p\" {EACH} {{ wait(1); sum(3, 1); check(event_player().mine, 6); }}
            rule \"q\" {EACH} {{ wait(1.2); sum(2, 2); check(event_player().deep, 3); }}"
        ),
        &["sum"],
    );
    assert!(
        d.message
            .contains("2 rules that run it for the same player can overlap"),
        "{}",
        d.message
    );
    assert!(notes(&d).contains("one stack for each player"), "{d:?}");
    // It has that already, and one rule of the player's is enough.
    assert!(!helps(&d, "#[subroutine(player)]"), "{:?}", d.help);
    assert!(helps(&d, "from one rule only"), "{:?}", d.help);
    apart(&format!(
        "{sums} rule \"p\" {EACH} {{
            wait(1); sum(3, 1); check(event_player().mine, 6);
            sum(2, 2); check(event_player().deep, 3);
        }}"
    ));
}

/// A set for each player leaves two rules of one player: the help says so,
/// and following all of it ends right.
#[test]
fn two_rules_for_every_player_on_the_games_stack() {
    let program = |attr: &str, rules: &str| format!("{} {rules}", add(attr)).replace('@', EACH);
    let two = "rule \"p\" @ { wait(1); add(3); wait(3); check(event_player().mine, 9); }
        rule \"q\" @ { wait(1.2 + slot_of(event_player()) * 0.1); add(2); }";
    let d = mixes(&program("(global)", two), &["add"]);
    assert!(helps(&d, "two rules of the same player"), "{:?}", d.help);
    assert!(
        helps(&d, "with `#[subroutine(player)]`, call it from one rule"),
        "{:?}",
        d.help
    );
    let one = "rule \"p\" @ { wait(1); add(3); add(2); check(event_player().mine, 9); }";
    apart(&program("(player)", one));
}

/// Turns by a flag, the help's other way: it ends right, but the warning
/// does not follow it, so `#[allow(W0110)]` says that it was meant.
#[test]
fn turns_by_a_flag_and_the_allow() {
    let turn = |call: &str| format!("wait_until(!busy, 99); busy = true; {call} busy = false;");
    let program = |allow: &str| {
        format!(
            "global busy: Bool = false; {} {}",
            TALLY.replace("#[subroutine]", &format!("{allow}#[subroutine]")),
            two(&turn("tally(3, 1);"), &turn("tally(2, 2);"))
        )
    };
    let s = run(&program(""));
    assert_eq!((s.ran, s.bad, s.w0110.len()), (2.0, 0.0, 1));
    let d = &s.w0110[0];
    assert!(
        helps(
            d,
            "until a global variable says that no other is running it; then `#[allow(W0110)]` on the subroutine silences this"
        ),
        "{:?}",
        d.help
    );
    apart(&program("#[allow(W0110)] "));
    // On a rule that calls it, it does nothing, as for W0109.
    let on_rule = program("").replace("rule \"one\"", "#[allow(W0110)] rule \"one\"");
    assert_eq!(run(&on_rule).w0110.len(), 1);
}

/// Each player's callers take turns by a player variable.
#[test]
fn turns_of_one_player_by_a_flag() {
    let program = |allow: &str| {
        format!(
            "player busy: Bool = false; {allow} {}
            rule \"p\" {EACH} {{ wait(1); @add(3);# check(event_player().mine, 6); }}
            rule \"q\" {EACH} {{ wait(1.2); @add(2);# check(event_player().mine, 9); }}",
            add("(player)")
        )
        .replace(
            '@',
            "wait_until(!event_player().busy, 99); event_player().busy = true; ",
        )
        .replace(";#", "; event_player().busy = false;")
    };
    let s = run(&program(""));
    assert_eq!((s.bad, s.w0110.len()), (0.0, 1), "{:?}", s.codes);
    assert!(helps(&s.w0110[0], "until a player variable says"));
    apart(&program("#[allow(W0110)]"));
}

/// Silencing one recursion does not hide what is said of another on the
/// same stack, nor does the other forget it.
#[test]
fn an_allow_is_for_its_own_recursion() {
    let other = TALLY.split_once("#[subroutine] ").unwrap().1;
    let other = other.replace("tally", "count");
    let calls = two("tally(3, 1);", "count(2, 2);");
    let program = |one: &str, two: &str| {
        let tally = TALLY.replace("#[subroutine]", &format!("{one} #[subroutine]"));
        format!("{tally} {two} #[subroutine] {other} {calls}")
    };
    let allow = "#[allow(W0110)]";
    let d = mixes(&program(allow, ""), &["count"]);
    assert!(
        notes(&d).contains("runs `tally`, on the same stack"),
        "{d:?}"
    );
    assert!(
        helps(&d, "call `tally` and `count` from")
            && helps(&d, "is running any of `tally` and `count`"),
        "{:?}",
        d.help
    );
    mixes(&program("", allow), &["tally"]);
    assert!(run(&program(allow, allow)).w0110.is_empty());
}

/// A cycle has one warning, which an allow on any of its subroutines
/// silences, also on one that saves nothing.
#[test]
fn an_allow_on_either_subroutine_of_a_cycle() {
    let program = |even: &str, odd: &str| {
        format!(
            "{even} #[subroutine(global)] fn even(n: Number) {{
                if n == 0 {{ wait(0.5); return; }}
                odd(n - 1); event_player().mine += n;
            }}
            {odd} #[subroutine(global)] fn odd(n: Number) {{
                if n == 0 {{ wait(0.5); return; }}
                even(n - 1); event_player().mine += n;
            }} {}",
            each("even(k);")
        )
    };
    let allow = "#[allow(W0110)]";
    assert_eq!(run(&program("", "")).w0110.len(), 1);
    assert!(run(&program(allow, "")).w0110.is_empty());
    assert!(run(&program("", allow)).w0110.is_empty());
    let saves_nothing = |attr: &str, allow: &str| {
        format!(
            "#[subroutine{attr}] fn f(n: Number) {{
                if n == 0 {{ wait(0.5); return; }} g(n - 1); event_player().mine += n;
            }}
            {allow} #[subroutine(global)] fn g(n: Number) {{ if n == 0 {{ return; }} f(n - 1); }}
            rule \"e\" {EACH} {{
                let k = slot_of(event_player()) * 2 + 2; wait(1 + k * 0.1);
                f(k); check(event_player().mine, k * (k + 2) / 4);
            }}"
        )
    };
    let d = mixes(&saves_nothing("(global)", ""), &["f"]);
    assert!(
        helps(&d, "`#[subroutine(player)]` on `f` gives"),
        "{:?}",
        d.help
    );
    apart(&saves_nothing("(player)", ""));
    assert!(run(&saves_nothing("(global)", allow)).w0110.is_empty());
}

/// The subroutines of a cycle that save values are marked together.
#[test]
fn the_help_names_every_subroutine_of_the_cycle() {
    let program = |attr: &str| {
        format!(
            "#[subroutine{attr}] fn even(n: Number) {{
                if n == 0 {{ wait(0.5); return; }}
                odd(n - 1); event_player().mine += n;
            }}
            #[subroutine{attr}] fn odd(n: Number) {{
                if n == 0 {{ wait(0.5); return; }}
                even(n - 1); event_player().mine += n;
            }} {}",
            each("even(k);")
        )
    };
    let d = mixes(&program("(global)"), &["even"]);
    assert!(
        helps(&d, "`#[subroutine(player)]` on `even` and `odd`"),
        "{:?}",
        d.help
    );
    apart(&program("(player)"));
}

/// Where a `left` rule runs it there is no player to keep a stack on.
#[test]
fn a_left_rule_runs_a_copy_of_its_own() {
    let src = add("").replace("event_player().mine += n;", "feed += n;")
        + "rule \"l\" on player_left_match(team: All, player: All) { add(3); }
        rule \"p\" on each_player(team: All, player: All) { add(2); }";
    let s = run(&src);
    assert_eq!(s.w0110.len(), 1, "{:?}", s.w0110);
    let d = &s.w0110[0];
    assert!(
        d.message.contains("rule \"l\" runs it for several"),
        "{d:?}"
    );
    assert!(notes(d).contains("in the copy of `add`"), "{d:?}");
    assert!(!helps(d, "#[subroutine(player)]"), "{:?}", d.help);
}

/// Two rules that both run both: one rule for one of them is not enough.
#[test]
fn two_rules_that_run_two_recursions() {
    let other = TALLY.split_once("#[subroutine] ").unwrap().1;
    let other = format!("#[subroutine] {}", other.replace("tally", "count"));
    let d = mixes(
        &format!(
            "{TALLY} {other} {}",
            two(
                "tally(3, 1); check(sums[1], 6); count(0, 1);",
                "count(2, 2); tally(0, 2);"
            )
        ),
        &["tally", "count"],
    );
    assert!(d.message.contains("2 rules that run it can"), "{d:?}");
    assert!(helps(&d, "call `tally` and `count` from"), "{:?}", d.help);
}

/// Player and global rules: the players' rules cannot have it to
/// themselves by a word on the subroutine.
#[test]
fn player_and_global_rules() {
    let src = add("").replace("event_player().mine += n;", "feed += n;")
        + &format!("rule \"g\" {{ wait(1); add(3); }} rule \"p\" {EACH} {{ wait(1); add(2); }}");
    let s = run(&src);
    assert_eq!(s.w0110.len(), 1, "{:?}", s.codes);
    assert!(!helps(&s.w0110[0], "#[subroutine(player)]"));
    // Nor can one rule do it all: a global rule has no player.
    assert!(!helps(&s.w0110[0], " from one "), "{:?}", s.w0110);
}

// --------------------------------------------- it warned, and nothing mixes

#[test]
fn a_disabled_rule_runs_nothing() {
    let rules =
        two("tally(3, 1);", "tally(2, 2);").replace("rule \"two\"", "#[disabled]\nrule \"two\"");
    apart(&format!("{TALLY} {rules}"));
}

#[test]
fn one_rule_through_two_subroutines_in_turn() {
    apart(&format!(
        "{TALLY} #[subroutine] fn first() {{ tally(3, 1); }}
        #[subroutine] fn second() {{ tally(2, 2); }}
        rule \"one\" {{
            wait(1); first(); second(); check(sums[1], 6); check(sums[2], 3);
        }}"
    ));
}

#[test]
fn rules_no_player_passes_both_of() {
    let program = |attr: &str| {
        let rule = |team: &str, at: &str, n: &str, sum: &str| {
            format!(
                "rule \"{team}\" on each_player(team: {team}, player: All) {{
                    wait({at}); add({n}); check(event_player().mine, {sum});
                }}"
            )
        };
        add(attr) + &rule("Team1", "1", "3", "6") + &rule("Team2", "1.2", "2", "3")
    };
    apart(&program("(player)"));
    // On the game's stack they do meet.
    mixes(&program("(global)"), &["add"]);
}

/// The game's stack and the players' are two.
#[test]
fn recursion_on_different_stacks() {
    apart(&format!(
        "{TALLY} {} {} rule \"one\" {{ wait(1); tally(3, 1); check(sums[1], 6); }}",
        add("(player)"),
        each("add(k);")
    ));
}

/// Recursion that never waits is over before another run starts.
#[test]
fn recursion_beside_it_that_never_waits() {
    apart(&format!(
        "{TALLY} #[subroutine] fn quick(n: Number) {{
            if n == 0 {{ return; }} quick(n - 1); sums[2] += n;
        }} {}",
        two("tally(3, 1);", "quick(2);")
    ));
}

/// W0109 is about other variables, with other ways out: both are said.
#[test]
fn both_warnings_of_one_subroutine() {
    let src = format!(
        "#[subroutine] fn slow(n: Number) -> Number {{
            if n == 0 {{ return 0; }}
            wait(0.3);
            let below = slow(n - 1);
            n + below
        }} {}",
        two_rules("check(slow(N + 2), (N + 2) * (N + 3) / 2);")
    );
    let s = run(&src);
    assert!(s.bad > 0.0);
    assert_eq!((s.w0109.len(), s.w0110.len()), (1, 1), "{:?}", s.codes);
}

// --------------------------------------------------------- the other texts

/// W0109's way out by one rule, followed to the letter.
#[test]
fn w0109_one_rule_without_start_rule() {
    let program = |start: &str| {
        format!(
            "#[subroutine] fn slow() {{ let kept = feed; wait(1); check(kept, ran + 1); }}
            rule \"one\" {{ wait(1); feed = 1; {start} wait(0.2); feed = 2; slow(); }}"
        )
    };
    let d = hazard(
        &program("start_rule(slow, StartRuleBehavior::DoNothing);"),
        &["kept"],
    );
    assert!(
        helps(
            &d,
            "call it from one global rule only, without `start_rule`"
        ),
        "{:?}",
        d.help
    );
    safe(&program("slow();"));
}

/// The same for one set for each player, and for the game's set, where one
/// each-player rule is no way out.
#[test]
fn w0109_one_rule_of_a_player() {
    let program = |attr: &str, rules: &str| {
        format!(
            "player done: Number = 0;
            #[subroutine{attr}] fn slow() {{
                let turn = event_player().mine; wait(1);
                event_player().done += 1; check(turn, event_player().done);
            }} {rules}"
        )
        .replace('@', EACH)
    };
    let two = "rule \"p\" @ { event_player().mine = 1; slow(); }
        rule \"q\" @ { wait(0.5); event_player().mine = 2; slow(); }";
    let d = hazard(&program("(player)", two), &["turn"]);
    assert!(
        helps(&d, "take turns: call it from one rule only, without"),
        "{:?}",
        d.help
    );
    let d = hazard(&program("(global)", two), &["turn"]);
    assert!(
        helps(&d, "with `#[subroutine(player)]`, call it from one rule"),
        "{:?}",
        d.help
    );
    let one = "rule \"p\" @ {
            event_player().mine = 1; slow(); event_player().mine = 2; slow();
        }";
    safe(&program("(player)", one));
}

/// A `left` rule's subroutine keeps its values in global variables,
/// whatever the attribute says.
#[test]
fn w0109_of_a_left_rule() {
    let s = run(
        "#[subroutine] fn f(n: Number) { feed += n; wait(1); loop_if(feed < 10); }
        rule \"L\" on player_left_match(team: All, player: All) { f(slot_of(event_player())); }",
    );
    assert_eq!(s.w0109.len(), 1, "{:?}", s.codes);
    let d = &s.w0109[0];
    assert!(!helps(d, "#[subroutine(player)]"), "{:?}", d.help);
    assert!(!helps(d, " from one "), "{:?}", d.help);
}

/// The message of the only W0106 of `body`, run by player and global rules.
#[track_caller]
fn w0106(body: &str) -> String {
    let src = format!(
        "{HEAD} #[subroutine] fn later() -> Number {{ wait(1); return 0; }}
        #[subroutine] fn f() {{ {body} }}
        rule \"g\" {{ f(); }} rule \"p\" {EACH} {{ f(); }}"
    );
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    assert!(!c.diags.has_errors(), "{:?}\n{src}", c.diags);
    let said = with_code(&c.diags, "W0106");
    assert_eq!(said.len(), 1, "{:?}", c.diags);
    assert!(!said[0].message.contains("`_"), "{}", said[0].message);
    said[0].message.clone()
}

#[test]
fn w0106_names_what_the_source_names() {
    let m = w0106("for x in [feed, feed * 2, feed * 3] { wait(1); feed += x; }");
    assert!(
        m.contains("and `x` lives across a wait: players running it at once share it"),
        "{m}"
    );
}

#[test]
fn w0106_with_nothing_to_name() {
    let m = w0106("feed = feed * 10 + later();");
    assert!(
        m.contains(
            "and a value it works out lives across a wait: players running it at once share it"
        ),
        "{m}"
    );
}

/// The message of the only W0112 of `body`, in a `left` rule or in a
/// subroutine that one runs.
#[track_caller]
fn w0112(body: &str, in_rule: bool) -> String {
    let left = "rule \"l\" on player_left_match(team: All, player: All)";
    let code = if in_rule {
        format!("{left} {{ {body} }}")
    } else {
        format!("#[subroutine] fn f() {{ {body} }} {left} {{ f(); }}")
    };
    let src = format!("{HEAD} #[subroutine] fn later() -> Number {{ wait(1); return 0; }} {code}");
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    assert!(!c.diags.has_errors(), "{:?}\n{src}", c.diags);
    let said = with_code(&c.diags, "W0112");
    assert_eq!(said.len(), 1, "{:?}", c.diags);
    said[0].message.clone()
}

#[test]
fn w0112_names_what_the_source_names() {
    for in_rule in [false, true] {
        let m = w0112(
            "for x in [feed, feed * 2, feed * 3] { wait(1); feed += x; }",
            in_rule,
        );
        assert!(m.contains("and `x` is read again later"), "{m}");
        let m = w0112("let _kept = feed; wait(1); feed = _kept;", in_rule);
        assert!(m.contains("and `_kept` is read again later"), "{m}");
        let m = w0112("feed = feed * 10 + later();", in_rule);
        assert!(
            m.contains("and a value it works out is read again later"),
            "{m}"
        );
    }
}
