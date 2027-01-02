//! E0500 says where the variables went: what the declarations take, the
//! shared pool, and which bodies hold locals across a wait, by name.

use overrust_compiler::{Options, compile_str};

/// `declared` globals, and a rule plus a subroutine whose locals live
/// across a wait.
fn program(declared: usize) -> String {
    let mut s = String::new();
    for i in 0..declared {
        s.push_str(&format!("global g{i}: Number = 0;\n"));
    }
    s.push_str(
        r#"
#[subroutine(global)]
fn slow(x: Number) -> Number {
    let kept = x * 2;
    wait(0.1);
    kept + x
}

rule "busy" {
    let a = g0 + 1;
    let b = g1 + 2;
    let c = g2 + 3;
    let d = g3 + 4;
    wait(0.5);
    g0 = a + b + c + d + slow(a);
}
"#,
    );
    s
}

fn errors(src: &str) -> Vec<String> {
    let (c, _) = compile_str("vars.ovr", src, Options::default());
    c.diags
        .list
        .iter()
        .filter(|d| d.code == "E0500")
        .map(|d| format!("{d:?}"))
        .collect()
}

#[test]
fn fits_below_the_limit() {
    assert!(errors(&program(100)).is_empty());
}

#[test]
fn names_the_bodies_and_locals_that_hold_the_variables() {
    let e = errors(&program(125));
    assert_eq!(e.len(), 1, "{e:?}");
    let e = &e[0];
    assert!(e.contains("out of global variables"), "{e}");
    assert!(e.contains("declared global variables take 125"), "{e}");
    // The rule keeps four locals across its wait, and the argument it
    // copies for a call of a subroutine that waits: more than the
    // subroutine. Compiler temporaries are counted, not named.
    let rule =
        e.find("rule \\\"busy\\\" keeps 5 slots of its own: a, b, c, d, and 1 compiler temporary");
    let sub = e.find("fn slow keeps");
    assert!(rule.is_some() && sub.is_some(), "{e}");
    assert!(rule < sub, "the largest holder comes first: {e}");
    assert!(
        e.contains("fn slow keeps 3 slots of its own: slow_x, slow_ret, kept"),
        "{e}"
    );
    assert!(!e.contains("_arg") && !e.contains("slow_x (shown)"), "{e}");
}

/// A local read by HUD text keeps its slot for the whole rule, and E0500
/// says why.
#[test]
fn marks_locals_that_a_reevaluating_action_shows() {
    let mut src = String::new();
    for i in 0..127 {
        src.push_str(&format!("global g{i}: Number = 0;\n"));
    }
    src.push_str(
        r#"
rule "hud" {
    let score = g0 + 1;
    create_hud_text(visible_to: all_players(), header: score);
    let other = g1 + score;
    wait(1);
    g1 = other;
}
"#,
    );
    let e = errors(&src);
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(e[0].contains("score (shown)"), "{}", e[0]);
    assert!(!e[0].contains("other (shown)"), "{}", e[0]);
}

/// A body with no named local across its wait lists only the temporaries.
#[test]
fn a_body_with_only_temporaries_reads_as_a_sentence() {
    let mut s: String = (0..127)
        .map(|i| format!("global g{i}: Number = 0;\n"))
        .collect();
    s.push_str("rule \"r\" { for p in all_players() { wait(0.1); p.kill(null); } }\n");
    let e = errors(&s);
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(
        e[0].contains("keeps 2 slots of its own: 2 compiler temporaries"),
        "{e:?}"
    );
}
