//! What the help of W0109 and W0110 offers: only what the rules there are
//! can do, and followed to the letter it runs right and is silent.

use super::stack::{TALLY, add, apart, mixes, notes};
use super::*;

/// A `(global)` one has no copy: the `left` rule and the players' rule run
/// the same, and one of them has no player to keep a stack or a set on.
#[test]
fn a_left_rule_beside_a_players_rule() {
    let rules = "rule \"l\" on player_left_match(team: All, player: All) { f(3); }
        rule \"p\" on each_player(team: All, player: All) { f(2); }";
    let s = run(&format!(
        "#[subroutine(global)] fn f(n: Number) {{
            if n == 0 {{ wait(0.5); return; }} f(n - 1); feed += n;
        }} {rules}"
    ));
    let t = run(&format!(
        "#[subroutine(global)] fn f(n: Number) {{ wait(0.5); feed += n; }} {rules}"
    ));
    assert_eq!((s.w0110.len(), t.w0109.len()), (1, 1));
    for d in [&s.w0110[0], &t.w0109[0]] {
        assert!(d.notes.iter().any(|n| n.contains("rule \"l\"")), "{d:?}");
        assert!(!helps(d, "#[subroutine(player)]"), "{:?}", d.help);
        assert!(!helps(d, " from one "), "{:?}", d.help);
    }
}

/// What such a warning still offers, with a player who leaves: waiting
/// outside the recursion, and turns.
#[test]
fn the_ways_out_with_a_left_rule() {
    let program = |allow: &str, body: &str, before: &str, after: &str| {
        let call = |n: &str| format!("{before} add({n}); {after}");
        format!(
            "global busy: Bool = false; global order: Number = 0;
            {allow} #[subroutine(global)] fn add(n: Number) {{
                if n == 0 {{ {body} return; }} add(n - 1); order = order * 10 + n;
            }}
            rule \"l\" on player_left_match(team: Team2, player: Slot3) {{ {} }}
            rule \"p\" on each_player(team: Team2, player: Slot4) {{ wait(2.7); {} }}
            rule \"bot\" {{
                create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(0, 0, 0), vector(0, 0, 1));
                create_dummy_bot(Hero::Ana, Team::Team2, 4, vector(0, 0, 0), vector(0, 0, 1));
                wait(3); destroy_dummy_bot(Team::Team2, 3);
                wait(6); check(order, 12123);
            }}",
            call("3"),
            call("2")
        )
    };
    let flag = "wait_until(!busy, 99); busy = true;";
    let s = run_scripted(&program("", "wait(0.5);", "", ""));
    assert_eq!((s.w0110.len(), s.ran, s.bad), (1, 1.0, 1.0));
    goes_quiet(run_scripted(&program("", "", "wait(0.5);", "")));
    let allow = "#[allow(W0110)]";
    goes_quiet(run_scripted(&program(
        allow,
        "wait(0.5);",
        flag,
        "busy = false;",
    )));
}

#[track_caller]
fn goes_quiet(s: Seen) {
    assert!(s.w0110.is_empty() && s.w0109.is_empty(), "{:?}", s.codes);
    assert_eq!((s.ran, s.bad), (1.0, 0.0));
}

/// Recursions of players who never meet are no business of each other's,
/// though the warnings are of one stack.
#[test]
fn the_help_joins_only_what_clashes() {
    let sub = |name: &str| add("(player)").replace("add", name);
    let rule = |id: &str, team: &str, at: &str, body: &str| {
        format!("rule \"{id}\" on each_player(team: {team}, player: All) {{ wait({at}); {body} }}")
    };
    let three = "check(event_player().mine, 9);";
    let one = |t: &str, f: &str| rule(t, t, "1", &format!("{f}(3); {f}(2); {three}"));
    let two = |t: &str, f: &str, g: &str| {
        let first = format!("{f}(3); check(event_player().mine, 6);");
        rule(&format!("{t}a"), t, "1", &first)
            + &rule(&format!("{t}b"), t, "1.2", &format!("{g}(2);"))
    };
    let src = sub("a") + &sub("b") + &two("Team1", "a", "a") + &two("Team2", "b", "b");
    let s = run(&src);
    assert!(s.bad > 0.0);
    assert_eq!(s.w0110.len(), 2);
    for d in &s.w0110 {
        assert!(
            helps(d, "turns: call it from one rule only"),
            "{:?}",
            d.help
        );
        assert!(helps(d, "no other is running it;"), "{:?}", d.help);
    }
    apart(&(sub("a") + &sub("b") + &one("Team1", "a") + &one("Team2", "b")));
    // Linked through a third: `a` with `c`, and `c` with `b`.
    let src = sub("a") + &sub("b") + &sub("c") + &two("Team1", "a", "c") + &two("Team2", "b", "c");
    let s = run(&src);
    assert_eq!(s.w0110.len(), 3);
    for d in &s.w0110 {
        assert!(
            helps(d, "call `a`, `b` and `c` from one rule only"),
            "{:?}",
            d.help
        );
    }
}

/// An each-player rule and a global rule on the game's stack: no one rule
/// can do what both do, and the player's recursion can have its own stack.
/// The players are in the game a second after it starts.
#[test]
fn callers_that_no_one_rule_can_replace() {
    let program = |allow: &str, attr: &str, before: &str, after: &str| {
        format!(
            "global busy: Bool = false; {allow} {} {allow} {TALLY}
            rule \"p\" {EACH} {{ wait(1); {before} add(3); {after} check(event_player().mine, 6); }}
            rule \"g\" {{ wait(2.2); {before} tally(2, 2); {after} check(sums[2], 3); }}",
            add(attr)
        )
        // `allow` belongs on the subroutine, not on the globals before it.
        .replace(&format!("{allow} global sums"), "global sums")
        .replace(
            "#[subroutine] fn tally",
            &format!("{allow} #[subroutine] fn tally"),
        )
    };
    let s = run(&program("", "(global)", "", ""));
    assert!(s.bad > 0.0);
    let [of_add, of_tally] = &s.w0110[..] else {
        panic!("{:?}", s.w0110);
    };
    for d in [of_add, of_tally] {
        assert!(!helps(d, " from one "), "{:?}", d.help);
        assert!(helps(d, "running any of `add` and `tally`"), "{:?}", d.help);
    }
    assert!(helps(of_add, "`#[subroutine(player)]` on `add`"));
    assert!(!helps(of_tally, "#[subroutine(player)]"));
    apart(&program("", "(player)", "", ""));
    let flag = "wait_until(!busy, 99); busy = true;";
    apart(&program(
        "#[allow(W0110)]",
        "(global)",
        flag,
        "busy = false;",
    ));
}

/// Two types' methods of one name are told apart, in every warning that
/// names one.
#[test]
fn methods_are_named_with_their_type() {
    let of = |t: &str, by: &str| {
        format!(
            "struct {t} {{ x: Number }}
            impl {t} {{ #[subroutine] fn walk(self, n: Number) {{
                if n == 0 {{ wait(0.5); return; }}
                self.walk(n - 1); order = order * 10 + n * self.x * {by};
            }} }}"
        )
    };
    let types = format!(
        "global order: Number = 0; {} {}",
        of("A", "1"),
        of("B", "2")
    );
    let d = mixes(
        &format!(
            "{types} rule \"one\" {{ wait(1); A {{ x: 1 }}.walk(3); }}
            rule \"two\" {{ wait(1.2); B {{ x: 1 }}.walk(2); wait(2); check(order, 12324); }}"
        ),
        &["A::walk", "B::walk"],
    );
    assert!(notes(&d).contains("runs `B::walk`"), "{d:?}");
    assert!(
        helps(&d, "call `A::walk` and `B::walk` from one global rule"),
        "{d:?}"
    );
    apart(&format!(
        "{types} rule \"one\" {{
            wait(1); A {{ x: 1 }}.walk(3); B {{ x: 1 }}.walk(2); check(order, 12324);
        }}"
    ));
    let s = run(&format!(
        "struct A {{ x: Number }}
        impl A {{ #[subroutine] fn late(self) {{ wait(1); check(self.x, ran + 1); }} }}
        {}",
        two_rules("A { x: N }.late();")
    ));
    assert!(
        s.w0109[0].message.starts_with("`A::late` reads"),
        "{:?}",
        s.w0109
    );
}

/// The notes name a method that starts the subroutine with its type too.
#[test]
fn a_method_that_starts_it_is_named_with_its_type() {
    let d = mixes(
        "global order: Number = 0;
        struct A { x: Number }
        struct B { x: Number }
        #[subroutine] fn sum(k: Number) { if k == 0 { wait(0.5); return; } sum(k - 1); order = order * 10 + k; }
        #[subroutine] fn go() { sum(3); }
        impl A { #[subroutine] fn walk(self) { start_rule(go, StartRuleBehavior::DoNothing); wait(0.1); } }
        impl B { #[subroutine] fn walk(self) { wait(0.1); sum(2); } }
        rule \"one\" { wait(1); A { x: 1 }.walk(); }
        rule \"two\" { wait(1); B { x: 2 }.walk(); wait(2); check(order, 12312); }",
        &["sum"],
    );
    let n = notes(&d);
    assert!(n.contains("`start_rule(go, ..)` in `A::walk`"), "{n}");
    assert!(!n.contains("A_walk"), "{n}");
}
