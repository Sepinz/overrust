//! `#[subroutine(player)]` keeps its parameters, result and locals on the
//! event player. A global rule has none: the values would read 0, so a
//! program where one runs such a subroutine is refused (E0504), however it
//! gets there. One that keeps nothing there runs as before.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::{Diagnostic, Diagnostics};
use overrust_workshop::parse::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

const HEAD: &str = "global seen: Number = -1; global feed: Number = 5;\n";
const SHOW: &str = "#[subroutine(player)] fn show() { let k = feed; feed = 9; seen = k; }\n";

fn compile(src: &str) -> (Vec<Diagnostic>, Option<String>) {
    let (c, _) = compile_str("t.ovr", &format!("{HEAD}{src}"), Options::default());
    (c.diags.list, c.output)
}

#[track_caller]
fn refused(src: &str, names: &[&str]) -> Diagnostic {
    let (diags, out) = compile(src);
    assert!(out.is_none(), "compiled: {src}");
    let errors: Vec<_> = diags.iter().filter(|d| d.code == "E0504").collect();
    assert_eq!(errors.len(), 1, "{diags:?}\n{src}");
    for n in names {
        assert!(errors[0].message.contains(n), "{}", errors[0].message);
    }
    errors[0].clone()
}

/// Compiles without a word, and `seen` ends as `want`.
#[track_caller]
fn gives(src: &str, want: &str) {
    let (diags, out) = compile(src);
    assert!(!diags.iter().any(|d| d.code == "E0504"), "{diags:?}\n{src}");
    let mut d = Diagnostics::new();
    let p = parse_workshop(&out.expect(src), 0, &mut d);
    let cfg = Config {
        ticks: 900,
        scripted: true,
        event_period: 0,
        ..Config::default()
    };
    let o = simulate(&p, &cfg);
    let seen = o.globals.iter().find(|(n, _)| n == "seen").unwrap();
    assert_eq!(seen.1.to_string(), want, "{src}");
}

#[test]
fn a_local_in_a_global_rule() {
    let d = refused(
        &format!("{SHOW}rule \"g\" {{ wait(1); show(); }}"),
        &["`show`", "\"g\""],
    );
    assert!(
        d.help.iter().any(|h| h.contains("`#[subroutine]`")),
        "{d:?}"
    );
}

#[test]
fn a_parameter_and_a_result() {
    refused(
        "#[subroutine(player)] fn show(n: Number) { feed = 9; seen = n; }
         rule \"g\" { wait(1); show(feed); }",
        &["`show`", "\"g\""],
    );
    refused(
        "#[subroutine(player)] fn five() -> Number { return feed; }
         rule \"g\" { wait(1); let r = five(); feed = 9; seen = r; }",
        &["`five`", "\"g\""],
    );
}

#[test]
fn through_another_subroutine() {
    for (sub, call) in [
        (SHOW, "show();"),
        (
            "#[subroutine(player)] fn show(n: Number) { feed = 9; seen = n; }",
            "show(feed);",
        ),
        (
            "#[subroutine(player)] fn show() -> Number { return feed; }",
            "let r = show(); feed = 9; seen = r;",
        ),
    ] {
        refused(
            &format!(
                "{sub} #[subroutine] fn mid() {{ {call} feed = 1; }}
                 #[subroutine] fn top() {{ mid(); feed = 2; }}
                 rule \"g\" {{ wait(1); top(); }}"
            ),
            &["`show`", "\"g\""],
        );
    }
}

#[test]
fn started_and_with_a_player_rule_beside() {
    refused(
        &format!(
            "{SHOW}rule \"g\" {{ wait(1); start_rule(show, StartRuleBehavior::RestartRule); }}"
        ),
        &["`show`", "\"g\""],
    );
    refused(
        &format!(
            "{SHOW}rule \"p\" on each_player {{ wait(5); show(); }}
             rule \"g\" {{ wait(1); show(); }}"
        ),
        &["`show`", "\"g\""],
    );
}

#[test]
fn a_recursion_is_reported_once() {
    refused(
        "#[subroutine(player)] fn show(n: Number) { if n > 0 { show(n - 1); seen += n; } }
         rule \"g\" { wait(1); show(feed); }",
        &["`show`", "\"g\""],
    );
}

/// `explain` and `simulate --no-opt` build what is never given out: a local
/// the real build has no variable for is one there.
#[test]
fn a_build_only_looked_at_is_warned() {
    let src = "#[subroutine(player)] fn show() { let k = feed; seen = k; }
               rule \"g\" { wait(1); show(); }";
    gives(src, "5");
    let build = |unshipped| {
        let opts = Options {
            optimize: false,
            unshipped,
            ..Options::default()
        };
        compile_str("t.ovr", &format!("{HEAD}{src}"), opts).0
    };
    let looked_at = build(true);
    assert!(looked_at.output.is_some(), "{:?}", looked_at.diags);
    let said = looked_at.diags.list.iter().find(|d| d.code == "E0504");
    let notes = &said.expect("a warning").notes;
    assert!(notes.iter().any(|n| n.contains("overrust check")));
    assert!(build(false).output.is_none(), "its output can be pasted");
}

#[test]
fn every_global_rule_that_runs_it_is_named() {
    let rules: String = (1..=6)
        .map(|i| format!("rule \"g{i}\" {{ wait({i}); show(); }}\n"))
        .collect();
    let d = refused(
        &format!("{SHOW}{rules}"),
        &["\"g1\", \"g2\", \"g3\", \"g4\" and 2 more run it"],
    );
    assert_eq!(d.secondary.len(), 4);
    refused(
        &format!(
            "{SHOW}#[subroutine] fn mid() {{ show(); feed = 1; }}
             rule \"one\" {{ wait(1); mid(); }}
             rule \"two\" {{ wait(1); mid(); }}"
        ),
        &["rules \"one\" and \"two\" run it"],
    );
}

#[test]
fn a_disabled_call_runs_nothing() {
    gives(
        &format!("{SHOW}rule \"g\" {{ wait(1); #[disabled] show(); seen = 2; }}"),
        "2",
    );
}

#[test]
fn what_keeps_nothing_on_the_player_runs() {
    gives(
        "#[subroutine(player)] fn show() { seen = feed; }
         rule \"g\" { wait(1); show(); }",
        "5",
    );
    // `(global)` and none given are the ways out.
    for attr in ["subroutine", "subroutine(global)"] {
        gives(
            &format!(
                "{}rule \"g\" {{ wait(1); show(); }}",
                SHOW.replace("subroutine(player)", attr)
            ),
            "5",
        );
    }
}

#[test]
fn callers_that_have_a_player_or_a_copy_run() {
    gives(
        &format!(
            "{SHOW}rule \"p\" on each_player(team: All, player: Slot0) {{ wait(1); if seen < 0 {{ show(); }} }}"
        ),
        "5",
    );
    // An initial value runs a copy that keeps them in globals.
    gives(
        "#[subroutine(player)] fn f() -> Number { let k = feed; feed = 9; return k; }
         global first: Number = f();
         rule \"g\" { wait(1); seen = first; }",
        "5",
    );
    // A disabled rule runs nothing.
    gives(
        &format!("{SHOW}#[disabled] rule \"g\" {{ wait(1); show(); }}"),
        "-1",
    );
}

/// What is kept is judged, not whether a 0 in it would be noticed: such a
/// program worked, and is refused (docs/qualification/v1.0.0-rc.7.md).
#[test]
fn a_result_nobody_uses_is_still_kept() {
    refused(
        "#[subroutine(player)] fn show() -> Number {
             if feed > 100 { return 1; }
             seen = feed;
             return 3;
         }
         rule \"g\" { wait(1); show(); }",
        &["`show`", "\"g\""],
    );
}
