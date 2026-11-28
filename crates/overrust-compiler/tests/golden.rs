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
        let (c, sm) = compile_str(&name, &src, Options::default());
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
