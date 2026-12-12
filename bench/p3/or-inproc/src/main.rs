//! or-inproc <file.ovr|file.opy> <runs> [--emit OUT]
//!
//! Compiles FILE as `overrust compile FILE` does for a standalone `.ovr` file
//! (`Options::default()`, the file-system loader) or an OverPy file (the CLI's
//! `compile_overpy` without `--allow-scripts`/`--allow-hooks`), `runs` times in
//! one process.
//! Prints one JSON line: cold_ms (first compile), warm_ms (the rest), and the
//! output's length; `--emit` writes the first output so it can be checked
//! byte for byte against the published executable's.
use overrust_compiler::{compile, FsLoader, Options};
use overrust_syntax::SourceMap;
use std::time::Instant;

fn once(path: &str) -> (f64, Option<String>) {
    let t = Instant::now();
    let src = std::fs::read_to_string(path).expect("read");
    let mut sm = SourceMap::new();
    let root = sm.add(path.to_string(), src);
    let out = if path.ends_with(".opy") {
        let opts = Options::default();
        let mut diags = overrust_syntax::Diagnostics::new();
        let mut load = overrust_compiler::overpy::disk_loader();
        let scripting = overrust_compiler::overpy::Scripting { scripts: None, hooks: false };
        let r = overrust_compiler::overpy::compile_with(
            &mut sm,
            root,
            std::path::Path::new(path),
            &mut load,
            opts.translation.clone().into(),
            scripting,
            &mut diags,
        );
        if diags.has_errors() || r.post_compile_hook.is_some() {
            None
        } else {
            overrust_compiler::compile_program(r.program, opts).output
        }
    } else {
        compile(&mut sm, root, &FsLoader, Options::default()).output
    };
    (t.elapsed().as_secs_f64() * 1e3, out)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let path = &a[1];
    let runs: usize = a[2].parse().expect("runs");
    let (cold, first) = once(path);
    let first = first.expect("compiles");
    if a.len() > 4 && a[3] == "--emit" {
        std::fs::write(&a[4], &first).expect("write");
    }
    let mut warm = Vec::with_capacity(runs);
    for _ in 0..runs {
        let (ms, out) = once(path);
        assert_eq!(out.as_deref(), Some(first.as_str()), "non-deterministic output");
        warm.push(ms);
    }
    let w: Vec<String> = warm.iter().map(|x| format!("{x:.4}")).collect();
    println!("{{\"cold_ms\":{cold:.4},\"warm_ms\":[{}],\"bytes\":{}}}", w.join(","), first.len());
}
