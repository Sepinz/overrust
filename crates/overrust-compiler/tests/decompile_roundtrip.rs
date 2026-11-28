//! The decompiler against the compiler: every OverRust program in the
//! repository is compiled, the Workshop text decompiled, and the result
//! compiled again. The decompiled source must compile cleanly, be what
//! the formatter would write, and give back the same Workshop text.

use overrust_compiler::decompile::decompile_workshop;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::{Diagnostics, Severity};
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
                if !matches!(name.as_str(), "target" | "competitors" | ".git") {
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

/// Workshop text with every variable and subroutine named by its slot:
/// the decompiler renames a player variable that shares a global's name.
fn by_slot(text: &str) -> String {
    let mut d = Diagnostics::new();
    let mut p = parse_workshop(text, 0, &mut d);
    let slots = |n: &[Option<String>], k: &str| -> Vec<Option<String>> {
        (0..n.len())
            .map(|i| n[i].as_ref().map(|_| format!("{k}{i}")))
            .collect()
    };
    p.global_names = slots(&p.global_names, "g");
    p.player_names = slots(&p.player_names, "p");
    p.subroutine_names = slots(&p.subroutine_names, "s");
    p.omit_trailing_end = true;
    emit(&p, EmitOptions::default())
}

fn first_difference(a: &str, b: &str) -> String {
    let line = a
        .lines()
        .zip(b.lines())
        .position(|(x, y)| x != y)
        .unwrap_or_else(|| a.lines().count().min(b.lines().count()));
    format!(
        "line {}:\n  original:     {:?}\n  recompiled:   {:?}",
        line + 1,
        a.lines().nth(line),
        b.lines().nth(line)
    )
}

/// Unoptimised, the recompiled text must be the same; optimised, the
/// optimiser runs again over decompiled code and may only shrink it.
#[test]
fn decompiled_programs_compile_back_to_the_same_text() {
    round_trip(false);
}

#[test]
fn optimising_decompiled_programs_never_grows_them() {
    round_trip(true);
}

#[test]
fn decompiling_experimental_and_portable_output_never_grows_it() {
    let all = Options {
        experimental: overrust_compiler::experimental::Experimental::all(),
        ..Options::default()
    };
    let portable = Options {
        portable: true,
        emit: EmitOptions {
            portable: true,
            ..EmitOptions::default()
        },
        ..Options::default()
    };
    round_trip_with(all);
    round_trip_with(portable);
}

fn round_trip(optimize: bool) {
    round_trip_with(Options {
        optimize,
        ..Options::default()
    });
}

fn round_trip_with(opts: Options) {
    let optimize = opts.optimize;
    let mut checked = 0;
    let mut improved = 0;
    let mut failures = Vec::new();
    for p in programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        let name = p.display().to_string();
        let (c, _) = compile_str("a.ovr", &src, opts);
        let Some(text) = c.output else {
            continue;
        };
        let d = decompile_workshop(&text);
        if d.diags.has_errors() {
            failures.push(format!("{name}: decompiler errors {:?}", d.diags.list));
            continue;
        }
        let fmt = overrust_syntax::format::format(&d.source);
        if fmt.as_deref().ok() != Some(d.source.as_str()) {
            failures.push(format!("{name}: decompiled source is not formatted"));
        }
        let (c2, _) = compile_str("d.ovr", &d.source, opts);
        let errors: Vec<_> = c2
            .diags
            .list
            .iter()
            .filter(|x| x.severity == Severity::Error)
            .map(|x| x.message.clone())
            .collect();
        let Some(text2) = c2.output else {
            failures.push(format!("{name}: recompiling failed: {errors:?}"));
            continue;
        };
        if optimize {
            if c2.counts.elements > c.counts.elements {
                failures.push(format!(
                    "{name}: {} elements, {} after decompiling",
                    c.counts.elements, c2.counts.elements
                ));
            }
        } else if text2 != text {
            let (a, b) = (by_slot(&text), by_slot(&text2));
            // Recompiling may still improve a program: `format!` writes
            // integer constants into the text itself.
            if a != b && c2.counts.elements >= c.counts.elements {
                failures.push(format!("{name}: {}", first_difference(&a, &b)));
                continue;
            }
            if a != b {
                improved += 1;
            }
        }
        checked += 1;
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(checked >= 15, "round-tripped only {checked} programs");
    assert!(
        improved <= 2,
        "{improved} programs changed (smaller) on recompiling"
    );
}
