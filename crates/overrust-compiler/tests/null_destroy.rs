//! A text destroy of a literal `Null` never reaches the paste: the game
//! refuses the whole import for one (in game, 2026-12-13).

use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::{Diagnostics, SourceMap};
use std::path::Path;

const TEXTS: [(&str, &str); 4] = [
    ("destroy_hud_text", "Destroy HUD Text("),
    ("destroy_in_world_text", "Destroy In-World Text("),
    (
        "destroy_progress_bar_hud_text",
        "Destroy Progress Bar HUD Text(",
    ),
    (
        "destroy_progress_bar_in_world_text",
        "Destroy Progress Bar In-World Text(",
    ),
];

fn compile(src: &str, opts: Options) -> String {
    let (c, _) = compile_str("t.ovr", src, opts);
    c.output.unwrap_or_else(|| panic!("{:?}", c.diags))
}

#[test]
fn a_text_destroy_of_null_is_dropped() {
    for optimize in [true, false] {
        for (call, action) in TEXTS {
            let opts = Options {
                optimize,
                ..Options::default()
            };
            let out = compile(
                &format!(
                    "global n: Number;
                    rule \"r\" {{ n = 1; {call}(null); if n > 0 {{ {call}(null); n = 2; }} }}"
                ),
                opts,
            );
            assert!(!out.contains(action), "{out}");
            assert!(out.contains("Global.n = 2"), "{out}");
        }
    }
}

#[test]
fn one_that_names_a_text_stays() {
    for (call, action) in TEXTS {
        let out = compile(
            &format!("global t; rule \"r\" {{ {call}(t); {call}(last_text_id()); }}"),
            Options::default(),
        );
        assert_eq!(out.matches(action).count(), 2, "{out}");
    }
    // The game takes a literal null here.
    let out = compile("rule \"r\" { destroy_effect(null); }", Options::default());
    assert!(out.contains("Destroy Effect(Null)"), "{out}");
}

#[test]
fn a_counted_jump_still_lands_where_it_did() {
    let out = compile(
        "global n: Number;
        rule \"r\" { skip_if(n > 0, 2); destroy_hud_text(null); n = 1; n = 5; }",
        Options::default(),
    );
    assert!(!out.contains("Destroy HUD Text"), "{out}");
    assert!(out.contains("Abort If(False);\n"), "{out}");
}

#[test]
fn overpy_source_too() {
    let src = "rule \"a\":\n    @Event global\n    destroyHudText(null)\n";
    let mut sm = SourceMap::new();
    let file = sm.add("main.opy", src);
    let mut diags = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("nothing to include".into());
    let prog = overrust_compiler::overpy::compile(
        &mut sm,
        file,
        Path::new("main.opy"),
        &mut load,
        &mut diags,
    );
    let c = compile_program(prog, Options::default());
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags));
    assert!(!out.contains("Destroy HUD Text"), "{out}");
}
