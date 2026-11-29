//! The formatter on every OverRust program in the repository: formatting
//! succeeds, is idempotent, and compiles to exactly the same Workshop text.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::format::{FormatError, format};
use std::path::{Path, PathBuf};

fn programs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !matches!(name.as_str(), "target" | "competitors" | "out" | ".git") {
                    stack.push(p);
                }
            } else if name.ends_with(".ovr") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Compiled output with the names generated for unnamed rules (`file:line`)
/// masked: formatting moves lines, and with them those names.
fn mask_rule_lines(out: Option<String>, file: &str) -> Option<String> {
    let out = out?;
    let pat = format!("rule(\"{file}:");
    let mut res = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(i) = rest.find(&pat) {
        res.push_str(&rest[..i + pat.len()]);
        rest = rest[i + pat.len()..].trim_start_matches(|c: char| c.is_ascii_digit());
        res.push('N');
    }
    res.push_str(rest);
    Some(res)
}

#[test]
fn formatting_the_corpus_changes_nothing_the_compiler_sees() {
    let files = programs();
    assert!(files.len() >= 20, "found only {} programs", files.len());
    let mut formatted = 0;
    for p in &files {
        let src = std::fs::read_to_string(p).unwrap();
        let name = p.display().to_string();
        let out = match format(&src) {
            Ok(s) => s,
            Err(FormatError::Syntax(_)) => continue,
            Err(FormatError::Unstable(e)) => panic!("{name}: {e}"),
        };
        formatted += 1;
        let again = format(&out).unwrap_or_else(|e| panic!("{name}: reformatting failed: {e:?}"));
        assert_eq!(again, out, "{name}: formatting is not idempotent");
        for opts in [
            Options::default(),
            Options {
                experimental: Experimental::all(),
                ..Options::default()
            },
        ] {
            let (a, _) = compile_str("a.ovr", &src, opts);
            let (b, _) = compile_str("a.ovr", &out, opts);
            assert_eq!(
                mask_rule_lines(a.output, "a.ovr"),
                mask_rule_lines(b.output, "a.ovr"),
                "{name}: formatting changed the compiled output"
            );
            assert_eq!(
                a.diags.list.len(),
                b.diags.list.len(),
                "{name}: formatting changed the diagnostics"
            );
        }
    }
    assert!(formatted >= 15, "formatted only {formatted} programs");
}
