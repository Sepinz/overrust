//! An unknown function that is spelled as the Workshop or OverPy spells a
//! built-in is answered with the built-in's name here (E0443).

use overrust_compiler::{Options, compile_str};

/// The "did you mean" suggestion of the one E0443 in `body`, a rule's body.
fn suggestion(body: &str) -> Option<String> {
    let src = format!("rule \"R\" {{\n{body}\n}}\n");
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    let d = c
        .diags
        .list
        .iter()
        .find(|d| d.code == "E0443")
        .unwrap_or_else(|| panic!("no E0443 for `{body}`: {:?}", c.diags.list));
    let h = d.help.iter().find(|h| h.starts_with("did you mean `"))?;
    Some(
        h.trim_start_matches("did you mean `")
            .trim_end_matches("`?")
            .to_string(),
    )
}

#[test]
fn an_overpy_name_suggests_the_builtin() {
    assert_eq!(
        suggestion("for p in getAllPlayers() { }").as_deref(),
        Some("all_players")
    );
}

#[test]
fn a_misspelt_overpy_name_suggests_the_builtin() {
    assert_eq!(
        suggestion("for p in getAllPlayrs() { }").as_deref(),
        Some("all_players")
    );
}

#[test]
fn a_workshop_name_suggests_the_builtin() {
    assert_eq!(
        suggestion("for p in AllPlayers() { }").as_deref(),
        Some("all_players")
    );
    assert_eq!(suggestion("Teleport(x, y);").as_deref(), Some("teleport"));
}

#[test]
fn the_old_suggestions_stay() {
    // A near miss of the name here, by edit distance, as before.
    assert_eq!(
        suggestion("for p in all_playrs() { }").as_deref(),
        Some("all_players")
    );
}

#[test]
fn an_unrelated_name_suggests_nothing() {
    assert_eq!(suggestion("zzzzqqqq();"), None);
}
