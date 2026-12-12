//! The Workshop parser against the emitter: every OverRust program in the
//! repository is compiled, its Workshop text parsed back, and re-emitted.
//! The text must come back identical and count the same elements, in every
//! output mode.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::count::count;
use overrust_workshop::{EmitOptions, emit, parse_workshop};
use std::path::{Path, PathBuf};

fn programs() -> Vec<PathBuf> {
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

fn modes() -> Vec<(&'static str, Options)> {
    let d = Options::default();
    vec![
        ("default", d),
        (
            "portable",
            Options {
                portable: true,
                emit: EmitOptions {
                    portable: true,
                    ..d.emit
                },
                ..d
            },
        ),
        (
            "function form",
            Options {
                emit: EmitOptions {
                    infix: false,
                    ..d.emit
                },
                ..d
            },
        ),
        (
            "experimental",
            Options {
                experimental: Experimental::all(),
                ..d
            },
        ),
        (
            "unoptimised",
            Options {
                optimize: false,
                ..d
            },
        ),
        // `--goal size` outlines repeated sequences into subroutines.
        (
            "size",
            Options {
                goal: Goal::Size,
                ..d
            },
        ),
    ]
}

#[test]
fn parsing_emitted_workshop_text_gives_it_back() {
    let files = programs();
    assert!(files.len() >= 20, "found only {} programs", files.len());
    let mut checked = 0;
    for p in &files {
        let src = std::fs::read_to_string(p).unwrap();
        let name = p.display().to_string();
        for (mode, opts) in modes() {
            let c = compile_str("a.ovr", &src, opts);
            let Some(text) = c.0.output else {
                continue;
            };
            let mut d = Diagnostics::new();
            let mut prog = parse_workshop(&text, 0, &mut d);
            assert!(
                !d.has_errors(),
                "{name} ({mode}): {:?} at {:?}",
                &d.list[..d.list.len().min(5)],
                snippet(&text, d.list[0].span.lo as usize)
            );
            assert_eq!(d.list.len(), 0, "{name} ({mode}): warnings {:?}", d.list);
            // Whether `End` is left off is a choice of the emitter, not
            // something the text always shows.
            prog.omit_trailing_end = !opts.portable;
            let again = emit(&prog, opts.emit);
            if again != text {
                let line = text
                    .lines()
                    .zip(again.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or(0);
                panic!(
                    "{name} ({mode}): first difference at line {}:\n  emitted: {:?}\n  parsed:  {:?}",
                    line + 1,
                    text.lines().nth(line),
                    again.lines().nth(line)
                );
            }
            assert_eq!(
                count(&prog).elements,
                c.0.counts.elements,
                "{name} ({mode}): element counts differ"
            );
            checked += 1;
        }
    }
    assert!(checked >= 60, "round-tripped only {checked} outputs");
}

fn snippet(text: &str, at: usize) -> &str {
    let lo = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let hi = text[at..].find('\n').map_or(text.len(), |i| at + i);
    &text[lo..hi]
}
