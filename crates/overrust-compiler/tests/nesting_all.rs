//! No program the compiler writes has an array function inside the
//! per-element argument of another (the game refuses a paste with one:
//! "Cannot nest more than 1 level", 2026-12-09). Every OverRust program in
//! the repository is compiled in each mode and with every optimisation, and
//! each output is read back; so is every committed paste except the probes
//! of `verify/nesting/`, which are nested on purpose.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::check::nested_lambda_count;
use overrust_workshop::parse_workshop;
use std::path::{Path, PathBuf};

fn files(ext: &str) -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !matches!(
                    name.as_str(),
                    "target" | "competitors" | "out" | ".git" | "node_modules"
                ) {
                    stack.push(p);
                }
            } else if name.ends_with(ext) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn modes() -> Vec<(&'static str, Options)> {
    let base = Options::default();
    vec![
        ("default", base),
        (
            "unoptimised",
            Options {
                optimize: false,
                ..base
            },
        ),
        (
            "experimental all",
            Options {
                experimental: Experimental::all(),
                ..base
            },
        ),
        (
            "portable",
            Options {
                portable: true,
                ..base
            },
        ),
        (
            "speed",
            Options {
                goal: Goal::Speed,
                ..base
            },
        ),
        (
            "size",
            Options {
                goal: Goal::Size,
                ..base
            },
        ),
    ]
}

#[test]
fn no_compiled_program_nests_a_closure_in_another() {
    let mut compiled = 0;
    for path in files(".ovr") {
        let src = std::fs::read_to_string(&path).unwrap();
        let name = path.display().to_string();
        for (mode, opts) in modes() {
            let (c, _) = compile_str(&name, &src, opts);
            // A program that is meant not to compile has no output; one
            // the nesting refuses is not one of those.
            assert!(
                !c.diags.list.iter().any(|d| d.code == "E0535"),
                "{name} ({mode}): {:?}",
                c.diags.list
            );
            let Some(out) = c.output else { continue };
            let mut d = Diagnostics::new();
            let p = parse_workshop(&out, 0, &mut d);
            if d.has_errors() {
                continue;
            }
            assert_eq!(nested_lambda_count(&p), 0, "{name} ({mode})");
            compiled += 1;
        }
    }
    assert!(compiled > 100, "only {compiled} programs compiled");
}

#[test]
fn no_committed_paste_nests_a_closure_in_another() {
    let mut read = 0;
    for path in files(".ow") {
        let name = path.display().to_string().replace('\\', "/");
        if name.contains("verify/nesting/") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        if d.has_errors() {
            continue;
        }
        assert_eq!(nested_lambda_count(&p), 0, "{name}");
        read += 1;
    }
    assert!(read > 50, "only {read} pastes read");
}
