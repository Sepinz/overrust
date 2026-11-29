//! Real Workshop exports that OverRust must import: the shapes in
//! `tests/workshop/` come from live modes that failed to import before
//! (stray `End`s the game writes, constants without their value, sprays,
//! comments and disabled actions).

use overrust_compiler::decompile::decompile_workshop;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Severity;
use std::path::Path;

fn fixture(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/workshop")
        .join(name);
    std::fs::read_to_string(p).expect("fixture")
}

#[test]
fn legacy_export_imports_and_keeps_comments_and_disabled_actions() {
    let text = fixture("legacy-export.ow");
    let d = decompile_workshop(&text);
    let errors: Vec<_> = d
        .diags
        .list
        .iter()
        .filter(|x| x.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "decompile errors: {errors:?}");
    let codes: Vec<_> = d.diags.list.iter().map(|x| x.code).collect();
    assert!(codes.contains(&"W0706"), "stray End warned: {codes:?}");
    assert!(codes.contains(&"W0707"), "bare constants warned: {codes:?}");
    let src = d.source;
    assert!(src.contains("/// Start counting"), "{src}");
    assert!(src.contains("#[disabled]"), "{src}");

    let (c, _) = compile_str("legacy.ovr", &src, Options::default());
    let errors: Vec<_> = c
        .diags
        .list
        .iter()
        .filter(|x| x.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "recompile errors: {errors:?}\n{src}");
    let out = c.output.expect("workshop text");
    assert!(out.contains("\"Start counting\""), "{out}");
    assert!(out.contains("disabled Global.count = 5;"), "{out}");
    assert!(out.contains("Spray Up"), "{out}");
    assert!(out.contains("Color(White)"), "{out}");
    assert!(out.contains("Button(Interact)"), "{out}");
}
