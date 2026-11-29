//! Warnings that do not stop compilation.

use overrust_compiler::{Options, compile_str};

fn codes(src: &str) -> Vec<&'static str> {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    assert!(c.output.is_some(), "{:?}", c.diags);
    c.diags.list.iter().map(|d| d.code).collect()
}

#[test]
fn subroutine_locals_shared_by_players() {
    let sub = |attr: &str| {
        format!(
            "global count: Number;
            #[subroutine{attr}] fn pulse() {{
                let start = count;
                wait(1);
                count = start + 1;
            }}
            rule \"Global\" {{ pulse(); }}
            rule \"Player\" on each_player(Team::All, Slot::All) {{ pulse(); }}"
        )
    };
    assert!(codes(&sub("")).contains(&"W0106"));
    // Chosen explicitly: no warning.
    assert!(!codes(&sub("(global)")).contains(&"W0106"));
    assert!(!codes(&sub("(player)")).contains(&"W0106"));
}
