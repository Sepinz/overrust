//! Warnings that misread code with effects (2026-12-20, logs in
//! `phase3-m4-spec/logs`):
//!
//! - D1: W0102 "unused value" said a `&mut self` method that returns a
//!   value has no effect when called as a statement, though it mutates.
//!   Its first fix went too far: a function whose body takes a `let` or a
//!   `return` to compute its result was taken to act.
//! - D3: W0609 "the rule never runs" left out what `#[test]` functions
//!   write, so a rule a test sets off was said never to run.

use overrust_compiler::{Options, compile_str};

fn codes(src: &str) -> Vec<&'static str> {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    assert!(c.output.is_some(), "{:#?}", c.diags);
    c.diags.list.iter().map(|d| d.code).collect()
}

fn count(src: &str, code: &str) -> usize {
    codes(src).iter().filter(|c| **c == code).count()
}

const STREAK: &str = "struct Streak { now: Number }\n\
impl Streak {\n\
    fn hit(&mut self) -> Number { self.now += 1; self.now }\n\
    fn peek(self) -> Number { self.now }\n\
}\n\
global s: Streak;\n\
global cnt: Number;\n\
fn bump() -> Number { cnt += 1; cnt }\n\
fn twice(x: Number) -> Number { x * 2 }\n";

#[test]
fn a_call_that_mutates_is_not_an_unused_value() {
    for stmt in ["s.hit();", "bump();", "(s.hit());"] {
        let src = format!("{STREAK}rule \"r\" {{ {stmt} }}\n");
        assert_eq!(count(&src, "W0102"), 0, "{stmt}: {:?}", codes(&src));
    }
}

#[test]
fn a_call_without_effects_is_still_an_unused_value() {
    for stmt in [
        "s.peek();",
        "twice(cnt);",
        "distance_between(vector(0, 0, 0), vector(1, 0, 0));",
    ] {
        let src = format!("{STREAK}rule \"r\" {{ {stmt} }}\n");
        assert_eq!(count(&src, "W0102"), 1, "{stmt}: {:?}", codes(&src));
    }
}

/// Functions that take statements to compute their result (D1 left them
/// out of W0102: their temporaries and the `Set` of a `return` lowered to
/// actions), and functions with an effect written alike.
const BODIES: &str = "struct Till { now: Number }\n\
impl Till {\n\
    fn take(&mut self) -> Number { let old = self.now; self.now = 0; return old; }\n\
    fn doubled(self) -> Number { let d = self.now * 2; return d; }\n\
}\n\
global t: Till;\n\
global cnt: Number;\n\
fn pure_ret(n: Number) -> Number { return n * 2; }\n\
fn pure_let(n: Number) -> Number { let m = n * 2; m + 1 }\n\
fn pure_if(n: Number) -> Number { if n > 1 { return 2; } 3 }\n\
fn pure_wrap(n: Number) -> Number { let k = pure_let(n); pure_ret(k) }\n\
fn bump() -> Number { cnt += 1; cnt }\n\
fn via(n: Number) -> Number { let m = bump(); return m + n; }\n\
fn shout(n: Number) -> Number { let m = n + 1; small_message(all_players(Team::AllTeams), \"x\"); m }\n\
fn gated(n: Number) -> Number { if n > 1 { cnt = n; } n }\n";

#[test]
fn a_function_that_only_computes_its_result_is_an_unused_value() {
    for stmt in [
        "pure_ret(1);",
        "pure_let(1);",
        "pure_if(cnt);",
        "pure_wrap(2);",
        "t.doubled();",
    ] {
        let src = format!("{BODIES}rule \"r\" {{ {stmt} }}\n");
        assert_eq!(count(&src, "W0102"), 1, "{stmt}: {:?}", codes(&src));
    }
}

#[test]
fn a_function_with_statements_that_act_is_not_an_unused_value() {
    for stmt in [
        "via(1);",
        "shout(1);",
        "gated(cnt);",
        "t.take();",
        "pure_ret(bump());",
    ] {
        let src = format!("{BODIES}rule \"r\" {{ {stmt} }}\n");
        assert_eq!(count(&src, "W0102"), 0, "{stmt}: {:?}", codes(&src));
    }
}

const WATCH: &str = "global flag: Number;\n\
global hits: Number;\n\
rule \"watch\" when flag == 2 { hits += 1; }\n";

#[test]
fn a_variable_a_test_writes_can_hold_what_the_test_gives_it() {
    let tested = format!(
        "{WATCH}#[test]\nfn sets_the_flag() {{ flag = 2; wait(0.2); assert_eq(hits, 1); }}\n"
    );
    assert_eq!(count(&tested, "W0609"), 0, "{:?}", codes(&tested));
    // Through a function the test calls, and a player variable.
    let called = "player pflag: Number;\nglobal hits: Number;\n\
        rule \"watch\" on each_player(team: All, player: All) when event_player().pflag == 3 { hits += 1; }\n\
        fn arm(p: Player) { p.pflag = 3; }\n\
        #[test]\nfn arms() { arm(all_players(Team::AllTeams)[0]); }\n";
    assert_eq!(count(called, "W0609"), 0, "{:?}", codes(called));
}

#[test]
fn a_variable_no_test_writes_is_still_checked() {
    let untested = format!(
        "{WATCH}global other: Number;\n#[test]\nfn sets_another() {{ other = 2; assert_eq(hits, 0); }}\n"
    );
    assert_eq!(count(&untested, "W0609"), 1, "{:?}", codes(&untested));
    assert_eq!(count(WATCH, "W0609"), 1, "{:?}", codes(WATCH));
}
