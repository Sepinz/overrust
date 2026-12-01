//! Golden tests: every `tests/cases/*.ovr` compiles to the adjacent `.ow`
//! file (or, for `*.err.ovr`, produces the diagnostics in `.err`).
//! Run with `BLESS=1` to update expectations.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::diag::{RenderOptions, render};
use std::path::Path;

fn check(path: &Path, actual: &str) {
    let bless = std::env::var_os("BLESS").is_some();
    if bless {
        std::fs::write(path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if expected != actual {
        panic!(
            "mismatch for {}\n--- expected\n{expected}\n--- actual\n{actual}\n(run with BLESS=1 to update)",
            path.display()
        );
    }
}

#[test]
fn golden_cases() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases");
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    let mut n = 0;
    for p in entries
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "ovr"))
    {
        n += 1;
        let src = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        // `//@ experimental: a,b` enables experimental optimisations.
        let mut opts = Options::default();
        for line in src.lines() {
            if line == "//@ portable" {
                opts.portable = true;
                opts.emit.portable = true;
            }
            if let Some(list) = line.strip_prefix("//@ experimental:") {
                for f in list.split(',') {
                    assert!(opts.experimental.enable(f.trim()), "{name}: bad flag {f}");
                }
            }
        }
        let (c, sm) = compile_str(&name, &src, opts);
        let mut diag_text = String::new();
        for d in &c.diags.list {
            diag_text.push_str(&render(d, &sm, RenderOptions::default()));
            diag_text.push('\n');
        }
        if name.ends_with(".err.ovr") {
            assert!(c.output.is_none(), "{name} should fail to compile");
            check(&p.with_extension("txt"), &diag_text);
        } else {
            let out = c
                .output
                .unwrap_or_else(|| panic!("{name} failed:\n{diag_text}"));
            check(&p.with_extension("ow"), &out);
        }
    }
    assert!(n > 0);
}

/// The in-game verification mode (`verify/`) compiles without warnings, and
/// the checked-in `.ow` files are up to date (with and without settings).
#[test]
fn verification_mode_is_up_to_date() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let src = std::fs::read_to_string(dir.join("verify.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("verify.ovr", &src, Options::default());
    assert!(c.diags.list.is_empty(), "verify.ovr has diagnostics");
    let full = c.output.expect("verify.ovr compiles");
    let rules_only = full
        .find("variables\n")
        .map_or(full.as_str(), |i| &full[i..])
        .to_string();
    check(&dir.join("verify.ow"), &full);
    check(&dir.join("verify-rules-only.ow"), &rules_only);

    let src = std::fs::read_to_string(dir.join("omit-end.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("omit-end.ovr", &src, Options::default());
    assert!(c.diags.list.is_empty(), "omit-end.ovr has diagnostics");
    let out = c.output.expect("omit-end.ovr compiles");
    assert!(
        out.matches("End;").count() == 0,
        "omit-end.ow should contain no End"
    );
    check(&dir.join("omit-end.ow"), &out);

    let src = std::fs::read_to_string(dir.join("events.ovr"))
        .unwrap()
        .replace("\r\n", "\n");
    let (c, _) = compile_str("events.ovr", &src, Options::default());
    assert!(c.diags.list.is_empty(), "events.ovr has diagnostics");
    check(
        &dir.join("events.ow"),
        &c.output.expect("events.ovr compiles"),
    );

    // Check A14 is hand-written (OverRust never writes a lone `Else`): it
    // must read with one W0705 per lone `Else` and nothing else.
    let src = std::fs::read_to_string(dir.join("lone-else.ow"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut d = overrust_syntax::Diagnostics::new();
    let _ = overrust_workshop::parse::parse_workshop(&src, 0, &mut d);
    let codes: Vec<_> = d.list.iter().map(|x| x.code).collect();
    assert_eq!(codes, ["W0705", "W0705"], "lone-else.ow");
}
