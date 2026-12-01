//! Debug info is a by-product: building it changes nothing the compiler
//! writes. Every program in the test corpus compiles to the same Workshop
//! text and diagnostics with and without it, optimised and not, and so do
//! its `#[test]` builds (the ones the debugger runs).

use overrust_compiler::{Options, compile_str};
use std::path::{Path, PathBuf};

fn corpus() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in [
        "tests/cases",
        "tests/behaviour",
        "../../examples",
        "../../verify",
    ] {
        let Ok(rd) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        files.extend(
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "ovr")),
        );
    }
    files.sort();
    files
}

/// Output, diagnostics and the number of tests, as text.
fn build(
    name: &str,
    src: &str,
    optimize: bool,
    test: Option<usize>,
    debug_info: bool,
) -> (String, usize) {
    let opts = Options {
        optimize,
        test,
        debug_info,
        ..Options::default()
    };
    let (c, _) = compile_str(name, src, opts);
    assert_eq!(
        c.debug.is_some(),
        debug_info && c.output.is_some(),
        "{name}"
    );
    let diags: Vec<String> = c.diags.list.iter().map(|d| format!("{d:?}")).collect();
    (
        format!("{:?}\n{}", c.output, diags.join("\n")),
        c.tests.len(),
    )
}

#[test]
fn debug_info_changes_no_output() {
    let files = corpus();
    assert!(files.len() > 20, "the corpus: {}", files.len());
    let mut builds = 0;
    for p in &files {
        let src = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        for optimize in [true, false] {
            let (plain, tests) = build(&name, &src, optimize, None, false);
            let (debug, _) = build(&name, &src, optimize, None, true);
            assert!(
                plain == debug,
                "{name} (optimize {optimize}): debug info changed the output"
            );
            builds += 1;
            for t in 0..tests {
                let (plain, _) = build(&name, &src, optimize, Some(t), false);
                let (debug, _) = build(&name, &src, optimize, Some(t), true);
                assert!(
                    plain == debug,
                    "{name} test {t} (optimize {optimize}): debug info changed the output"
                );
                builds += 1;
            }
        }
    }
    eprintln!("{} files, {builds} builds compared", files.len());
}
