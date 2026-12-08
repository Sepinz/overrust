//! The warning for a `match` statement that leaves cases out (W0111,
//! Phase II B3, second part).

use overrust_compiler::{Options, compile_str};

fn compile(src: &str) -> (Option<String>, Vec<(&'static str, String)>) {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let diags = c
        .diags
        .list
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    (c.output, diags)
}

fn codes(src: &str) -> Vec<&'static str> {
    compile(src).1.into_iter().map(|d| d.0).collect()
}

#[test]
fn a_match_statement_that_leaves_cases_out_warns() {
    let src = |arms: &str| {
        format!(
            "enum Phase {{ Lobby, Playing, Ended }}
            global phase: Phase;
            global flag: Bool;
            global n: Number;
            rule \"r\" {{ {arms} }}"
        )
    };
    let warn = |arms: &str| {
        let (out, diags) = compile(&src(arms));
        assert!(out.is_some(), "{diags:?}");
        diags
            .into_iter()
            .filter(|d| d.0 == "W0111")
            .map(|d| d.1)
            .collect::<Vec<_>>()
    };
    let w = warn("match phase { Phase::Lobby => n = 1, Phase::Playing => n = 2 }");
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].contains("Phase::Ended"), "{w:?}");
    let w = warn("match phase { Phase::Lobby => n = 1 }");
    assert!(
        w[0].contains("Phase::Playing") && w[0].contains("Phase::Ended"),
        "{w:?}"
    );
    assert_eq!(warn("match flag { true => n = 1 }").len(), 1);
    // Every case, a `_` arm, or no finite set of cases: nothing to say.
    assert!(
        warn("match phase { Phase::Lobby => n = 1, Phase::Playing | Phase::Ended => n = 2 }")
            .is_empty()
    );
    assert!(warn("match phase { Phase::Lobby => n = 1, _ => n = 2 }").is_empty());
    assert!(warn("match flag { true => n = 1, false => n = 2 }").is_empty());
    assert!(warn("match n { 1 => n = 2, 2 => n = 3 }").is_empty());
    // A `match` used as a value is E0489, not a warning.
    assert!(codes(&src("n = match phase { Phase::Lobby => 1 };")).contains(&"E0489"));
}

#[test]
fn the_warning_covers_options() {
    let w = codes(
        "global who: Option<Player>;
        rule \"r\" { match who { Some(p) => small_message(p, \"x\") } }",
    );
    assert_eq!(w, ["W0111"]);
    assert!(
        codes(
            "global who: Option<Player>;
        rule \"r\" { match who { Some(p) => small_message(p, \"x\"), None => {} } }"
        )
        .is_empty()
    );
}

#[test]
fn a_complete_match_statement_does_not_warn() {
    let src = "enum Phase { Lobby, Playing }
        global phase: Phase;
        global n: Number;
        rule \"r\" { match phase { Phase::Lobby => n = 1, Phase::Playing => n = 2 } }";
    assert!(codes(src).is_empty());
}

#[test]
fn a_variable_as_a_pattern_is_no_claim_about_cases() {
    // `other` may be true or false: nothing is known to be left out.
    assert!(
        codes(
            "global flag: Bool;\nglobal other: Bool;\nglobal n: Number;
        rule \"r\" { match flag { true => n = 1, other => n = 2 } }"
        )
        .is_empty()
    );
}
