//! Subroutine calls: defaults after the arguments given (qualification
//! N6), and copies with no player to read (N5).

use overrust_compiler::{Options, compile_str};

fn out(src: &str) -> String {
    let c = compile_str("t.ovr", src, Options::default()).0;
    c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list))
}

fn codes(src: &str) -> Vec<&'static str> {
    let c = compile_str("t.ovr", src, Options::default()).0;
    c.diags.list.iter().map(|d| d.code).collect()
}

const HEAD: &str = "global acc: Number = 1;\nglobal r1: Number;\n\
    fn bump() -> Number { acc += 10; return 0; }\n";

/// `f2(n: acc)` takes `acc` before the default `bump()` adds to it, as
/// `f2(acc, bump())` does: left to right (docs/language.md).
#[test]
fn a_default_runs_after_the_arguments_given() {
    let src = format!(
        "{HEAD}#[subroutine] fn f2(n: Number, m: Number = bump()) -> Number {{ return n + m; }}\n\
         rule \"go\" {{ wait(1); r1 = f2(n: acc); }}"
    );
    let o = out(&src);
    assert!(!o.contains("Global.f2_n = Global.acc;"), "{o}");
    let take = o.find("= Global.acc;").expect(&o);
    let bump = o.find("Global.acc += 10;").expect(&o);
    assert!(take < bump, "{o}");
}

/// The arguments given (`n`, `z`) are taken first, then the defaults in
/// parameter order (`a`, then `bump()`): three reads of `acc` before it
/// changes. Every call form does the same (behaviour/arg_order.ovr).
#[test]
fn defaults_and_later_arguments_keep_their_order() {
    let src = format!(
        "{HEAD}#[subroutine] fn f3(n: Number, a: Number = acc, m: Number = bump(), z: Number = 5) -> Number {{ return n * 1000 + a * 100 + m + z; }}\n\
         rule \"go\" {{ wait(1); r1 = f3(n: acc, z: acc); }}"
    );
    let o = out(&src);
    let bump = o.find("Global.acc += 10;").expect(&o);
    assert_eq!(o[..bump].matches("= Global.acc;").count(), 3, "{o}");
    assert!(!o[bump..].contains("= Global.acc;"), "{o}");
}

const KILLS: &str = "player kills: Number = 0;\nglobal o: Number;\n\
    #[subroutine] fn score() -> Number { return kills * 2; }\n\
    rule \"p\" on each_player(team: All, slot: All) { kills = score(); }\n";

/// The initial value of a global runs a copy with no player: a bare
/// player variable there is E0407, as without the player rule.
#[test]
fn a_copy_for_initial_values_has_no_player() {
    assert!(codes(&format!("{KILLS}global g: Number = score();")).contains(&"E0407"));
}

/// A copy run from inside the initial value's copy has no player either.
#[test]
fn a_copy_an_initial_value_reaches_has_no_player() {
    let src = "player kills: Number = 0;\n\
        #[subroutine] fn inner() -> Number { return kills; }\n\
        #[subroutine] fn score() -> Number { return inner() * 2; }\n\
        global g: Number = score();\n\
        rule \"p\" on each_player(team: All, slot: All) { kills = score(); }\n";
    assert!(codes(src).contains(&"E0407"));
}

/// A test that calls such a subroutine is not refused: it reads the
/// variables of no player (0), as before.
#[test]
fn a_test_is_not_refused_for_it() {
    assert!(!codes(&format!("{KILLS}#[test] fn t() {{ o = score(); }}")).contains(&"E0407"));
}

/// A `left` rule's copy reads the leaver's (W0113), not E0407.
#[test]
fn a_copy_for_left_rules_reads_the_leaver() {
    let got = codes(&format!(
        "{KILLS}rule \"l\" on left(team: All, slot: All) {{ o = score(); }}"
    ));
    assert!(!got.contains(&"E0407") && got.contains(&"W0113"), "{got:?}");
}

/// A `left` rule that runs the subroutine too shares the copy with the
/// initial value: there is still no player there (round 6; rc.4 refused
/// it as E0504).
#[test]
fn a_copy_shared_with_a_left_rule_has_no_player_for_initial_values() {
    let got = codes(&format!(
        "{KILLS}global g: Number = score();\nrule \"l\" on left(team: All, player: All) {{ o = score(); }}"
    ));
    assert!(got.contains(&"E0407"), "{got:?}");
}

/// Whichever caller makes a copy first: a `left` rule makes `inner`'s
/// before the initial value reaches it through `score`.
#[test]
fn a_copy_made_first_by_a_left_rule_is_still_checked() {
    let src = "player kills: Number = 0;\nglobal o: Number;\n\
        #[subroutine] fn inner() -> Number { return kills; }\n\
        #[subroutine] fn score() -> Number { return inner() * 2; }\n\
        rule \"l\" on left(team: All, player: All) { o = inner(); }\n\
        global g: Number = score();\n\
        rule \"p\" on each_player(team: All, slot: All) { kills = score(); }\n";
    assert!(codes(src).contains(&"E0407"));
}

/// No player rule runs it: the subroutine itself (not a copy) runs in the
/// `left` rule and, through an inlined helper, for the initial value
/// (qualification N5b).
#[test]
fn a_subroutine_only_run_apart_has_no_player_for_initial_values() {
    let src = "global total: Number; player kills: Number = 3;\n\
        #[subroutine] fn s2() { let a = kills * 2; wait(0.1); total += a; }\n\
        fn helper() -> Number { s2(); return 1; }\n\
        global cold: Number = helper();\n\
        rule \"l\" on left(team: All, player: All) { s2(); }\n";
    assert!(codes(src).contains(&"E0407"));
}

/// Qualification N3c: a function nobody calls that assigns a local `r`
/// does not make the `r` of a trait's provided method count as assigned
/// (the trait's bodies are bodies of their own).
#[test]
fn an_uncalled_function_does_not_change_a_trait_method() {
    let src = include_str!("n3c_mode.ovr");
    let with = format!("{src}\nfn only_tests() {{ let mut r = 0; r += 1; }}\n");
    assert_eq!(out(src), out(&with));
}

/// Qualification N1: a trait's provided method assigns its own local.
#[test]
fn a_provided_method_assigns_its_own_local() {
    let src = "trait V { fn f0(self) -> Number { let mut t = 0; t += 1; return t; } }\n\
        impl V for Number { }\nglobal r: Number;\nrule \"g\" { r = r.f0(); }\n";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
}
