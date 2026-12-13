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
/// test too.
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
        // A global rule shares the subroutine; the others run a copy.
        let shared = other.contains("rule \"g\"");
        assert_eq!(shared, !out.contains("Event Player.sq"), "{other}: {out}");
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

/// The compiled text with and without the tests of a program.
fn without_tests(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(at) = rest.find("#[test") {
        out += &rest[..at];
        let body = at + rest[at..].find('{').expect("a body");
        let mut depth = 0;
        let end = (rest[body..].char_indices())
            .find(|(_, c)| {
                depth += i32::from(*c == '{') - i32::from(*c == '}');
                depth == 0
            })
            .expect("a closed body");
        rest = &rest[body + end.0 + 1..];
    }
    out + rest
}

/// A test is no part of the mode: each of these programs compiles to the
/// same text with and without its tests. The first never ended, the
/// second lost every player's own value, the third was refused.
#[test]
fn tests_do_not_change_the_mode() {
    for src in [
        "global total: Number; player scores: [Number];
        #[subroutine] fn tally() { let n = scores.len(); wait(1); total = n * n; }
        rule \"d\" on died(team: All, player: All) { tally(); }
        #[test] fn tallies() { tally(); assert_eq(total, 0); }",
        "#[subroutine] fn show(n: Number) { create_hud_text(all_players(), \"a\", n, null, Left, 0, Color::White, Color::White, Color::White, HudReevaluation::VisibleToAndString); wait(1); }
        rule \"j\" on joined(team: All, player: All) { show(event_player().slot_of()); }
        #[test] fn shows() { show(3); }",
        "global total: Number; player k: Number;
        #[subroutine] fn bump() { k += 1; total += k; }
        rule \"d\" on died(team: All, player: All) { bump(); }
        #[test] fn bumps() { total = 1; bump(); assert_eq(total, 1); }",
        "global total: Number;
        #[subroutine] fn z(n: Number) -> Number { let a = n * 2; total += a; return a + n; }
        rule \"d\" on died(team: All, player: All) { total = z(2); }
        #[test] fn passes_another() { assert_eq(z(7), 21); }",
        "global total: Number;
        rule \"d\" on died(team: All, player: All) { let i = 4; wait(1); total = i; }
        #[test] fn counts() { let mut i = 0; while i < 3 { wait(0.1); i += 1; } assert_eq(i, 3); }",
    ] {
        let plain = |src: &str| {
            let opts = Options {
                optimize: false,
                ..Options::default()
            };
            compile_str("t.ovr", src, opts).0.output
        };
        assert_eq!(plain(src), plain(&without_tests(src)), "{src}");
        let (with, codes, _) = run(src);
        assert!(!codes.iter().any(|c| c.starts_with('E')), "{src}: {codes:?}");
        assert_eq!(with, run(&without_tests(src)).0, "{src}");
        let (c, _) = compile_str("t.ovr", src, Options { test: Some(0), ..Options::default() });
        assert!(c.output.is_some(), "{src}: {:?}", c.diags);
    }
}

/// A global's initial value runs a copy; the player rules keep their own.
#[test]
fn an_initial_value_leaves_the_players_their_own() {
    let src = "global first: Number = twice(5); global ok: Number;
        #[subroutine] fn twice(n: Number) -> Number { let a = n + n; wait(1); return a; }
        fn plain() -> Number { return twice(4); }
        global second: Number = plain();
        rule \"c\" on each_player(team: All, player: All) {
            if twice(event_player().slot_of() + 1) == (event_player().slot_of() + 1) * 2 { ok += 1; }
        }";
    let (out, codes, _) = run(src);
    assert!(codes.is_empty(), "{codes:?}");
    assert!(out.contains("twice_global"), "{out}");
    assert_eq!(global(src, "first"), "10");
    assert_eq!(global(src, "second"), "8");
    assert_eq!(global(src, "ok"), "4");
}

/// The editor lowers the program the same way, with uncalled functions.
#[test]
fn the_editor_analysis_ends_and_agrees() {
    let src = "global total: Number; player scores: [Number]; global g: Number = via();
        #[subroutine] fn tally() -> Number { let n = scores.len(); wait(1); total = n * n; return n; }
        fn via() -> Number { return tally(); }
        fn unused() { total = tally(); }
        rule \"d\" on died(team: All, player: All) { total = tally(); }
        #[test] fn tallies() { total = tally(); assert_eq(total, 0); }";
    let mut sm = overrust_syntax::SourceMap::new();
    let root = sm.add("t.ovr", src);
    let a = overrust_compiler::analyze(&mut sm, root, &overrust_compiler::MemLoader::default());
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let codes = |d: &Diagnostics| {
        let mut v: Vec<&str> = (d.list.iter().map(|d| d.code))
            .filter(|c| c.starts_with('E'))
            .collect();
        v.sort_unstable();
        v
    };
    assert_eq!(
        codes(&a.diags),
        codes(&c.diags),
        "{:?} {:?}",
        a.diags,
        c.diags
    );
}

#[test]
fn a_lost_vector_is_explained() {
    for e in ["add(v, 1)", "subtract(v, 1)", "add(1, v)"] {
        let src = format!("global v: Vector; rule \"r\" {{ v = {e}; }}");
        let (c, _) = compile_str("t.ovr", &src, Options::default());
        let d = (c.diags.list.iter().find(|d| d.code == "E0313")).expect("E0313");
        assert!(
            d.notes.iter().any(|n| n.contains("counted as 0")),
            "{e}: {d:?}"
        );
    }
}
