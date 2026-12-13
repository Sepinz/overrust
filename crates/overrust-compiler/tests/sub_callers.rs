//! Everything that calls a subroutine counts, wherever the call is
//! written: where its locals live, and which parameters are literals,
//! depend on all of them. Each program is compiled and run in the
//! simulator; each result is worked out by hand.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

/// The compiled text, the codes said, and the final global variables.
fn run(src: &str) -> (String, Vec<&'static str>, Vec<(String, String)>) {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let codes = c.diags.list.iter().map(|d| d.code).collect();
    let out = (c.output.as_ref()).unwrap_or_else(|| panic!("{src}: {:?}", c.diags));
    let mut d = Diagnostics::new();
    let prog = parse_workshop(out, 0, &mut d);
    assert!(!d.has_errors(), "{d:?}");
    let o = simulate(&prog, &Config::default());
    let globals = (o.globals.iter())
        .map(|(n, v)| (n.clone(), v.to_string()))
        .collect();
    (out.clone(), codes, globals)
}

fn global(src: &str, name: &str) -> String {
    let (out, _, g) = run(src);
    (g.into_iter().find(|v| v.0 == name))
        .unwrap_or_else(|| panic!("no {name}: {out}"))
        .1
}

const Z: &str = "global total: Number;
    #[subroutine] fn z(n: Number) -> Number { let a = n * 2; total += a; return a + n; }
    struct S { v: Number }
    impl S {
        #[subroutine] fn sq(n: Number) -> Number { let a = n * 2; total += a; return a * a; }
        fn go(self) -> Number { return S::sq(self.v); }
        fn seven() -> Number { return Self::sq(7); }
    }
    ";

/// In 1.0.0-rc.4 `gi` was 6: the rule's 2 was taken for what every call
/// passes.
#[test]
fn an_initialisers_argument_is_not_lost() {
    for (init, want) in [("z(7)", "21"), ("S::sq(7)", "196"), ("S::seven()", "196")] {
        let src = format!(
            "{Z} global gi: Number = {init};
            rule \"g\" {{ wait(1); total = z(2) + S::sq(2); }}"
        );
        assert_eq!(global(&src, "gi"), want, "{init}");
    }
    // A default, and a call in a method reached as `Self::`.
    let src = format!(
        "{Z} global gd: Number; global gs: Number;
        fn d(x: Number = z(7)) -> Number {{ return x; }}
        rule \"g\" {{ gd = d(); gs = S::seven(); total = z(2) + S::sq(2); }}"
    );
    assert_eq!(global(&src, "gd"), "21");
    assert_eq!(global(&src, "gs"), "196");
}

#[test]
fn a_player_variables_initialiser_is_a_player_rule() {
    let src = "global ok: Number; global total: Number;
        #[subroutine] fn z(n: Number) -> Number { let a = n * 2; wait(1); return a + n; }
        player pi: Number = z(event_player().slot_of() + 1);
        rule \"c\" on each_player(team: All, player: All) {
            wait(3);
            if pi == (event_player().slot_of() + 1) * 3 { ok += 1; }
        }";
    assert_eq!(global(src, "ok"), "4");
    let left = format!("{src} rule \"l\" on left(team: All, player: All) {{ total = z(total); }}");
    assert_eq!(global(&left, "ok"), "4");
    // The same literal in both: not lost, and not merged.
    let src = "global ok: Number; global total: Number;
        #[subroutine] fn z(n: Number) -> Number { let a = n * 2; total += a; return a + n; }
        player pi: Number = z(7);
        rule \"c\" on each_player(team: All, player: All) { wait(3); if pi == 21 { ok += 1; } }
        rule \"l\" on left(team: All, player: All) { total = z(2); }";
    assert_eq!(global(src, "ok"), "4");
}

/// A method a player rule runs, and a global rule, an initial value or a
/// test too: it cannot keep its locals on the event player.
#[test]
fn a_method_run_from_everywhere_compiles() {
    let player =
        "rule \"d\" on died(team: All, player: All) { total = S::sq(3) + S { v: total }.go(); }";
    for other in [
        "rule \"g\" { wait(1); total = S { v: 2 }.go(); }",
        "rule \"g\" { wait(1); total = S::sq(2); }",
        "global first: Number = S { v: 2 }.go();",
        "global first: Number = S::sq(2);",
        "fn given(x: Number = S::sq(2)) -> Number { return x; } rule \"g\" { total = given(); }",
        "#[test] fn t1() { assert_eq(S { v: 3 }.go(), 36); }",
        "#[test] fn t1() { assert_eq(z(3), 9); } rule \"e\" on died(team: All, player: All) { total = z(total); }",
    ] {
        let (out, codes, _) = run(&format!("{Z} {player} {other}"));
        assert!(
            !codes.iter().any(|c| c.starts_with('E')),
            "{other}: {codes:?}"
        );
        if other.contains("S") {
            assert!(!out.contains("Event Player.sq"), "{other}: {out}");
        }
    }
    let rule = "rule \"g\" { wait(1); total = S { v: 2 }.go(); }";
    assert_eq!(global(&format!("{Z} {player} {rule}"), "total"), "16");
}

/// What a test calls but keeps nothing stays what the player rules make
/// of it, the event player included.
#[test]
fn a_test_does_not_take_the_event_player_away() {
    let src = "global who: Player; global total: Number;
        #[subroutine] fn note() { who = event_player(); total += 1; }
        rule \"d\" on died(team: All, player: All) { note(); }
        #[test] fn t1() { note(); assert_eq(total, 1); }";
    let (out, codes, _) = run(src);
    assert!(out.contains("Global.who = Event Player"), "{out}");
    assert!(codes.is_empty(), "{codes:?}");
}

/// An unrelated method of the same name in a global rule is no caller.
#[test]
fn another_types_method_is_not_a_caller() {
    let src = "global total: Number;
        struct A { v: Number } struct B { v: Number }
        impl A { #[subroutine] fn m(self) -> Number { let k = self.v * 2; wait(1); return k + self.v; } }
        impl B { fn m(self) -> Number { return self.v; } }
        rule \"d\" on died(team: All, player: All) { total = A { v: event_player().slot_of() }.m(); }
        rule \"g\" { total = B { v: 2 }.m(); }";
    let (out, codes, _) = run(src);
    assert!(codes.is_empty(), "{codes:?}");
    assert!(out.contains("Event Player.m_self_v"), "{out}");
}
