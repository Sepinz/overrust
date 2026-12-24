//! Programs that use no closure parameter compile byte for byte as they
//! did before closure parameters (phase II B4).
//!
//! `tests/data/closure_params_pins.tsv` holds, for every OverRust program in
//! the repository when the feature was added, a hash of what it compiled
//! to (its Workshop text, or its diagnostics when it is refused), in the
//! default form and the portable form. Run with `PIN_WRITE=1` to write the
//! file; it was written with the compiler of `phase2/main` `d3f8383`, so a
//! mismatch here is a program whose output changed.

use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::diag::{RenderOptions, render};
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

fn fnv(s: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// A hash of what `src` compiles to, or of its diagnostics.
fn digest(name: &str, src: &str, portable: bool) -> String {
    // The pins were written with numbers: the 0s and 1s every goal has written
    // short since are left out, so that any other change still shows.
    let mut opts = Options {
        passes: Passes::default().without("short-numbers"),
        ..Options::default()
    };
    if portable {
        opts.portable = true;
        opts.emit.portable = true;
    }
    let (c, sm) = compile_str(name, src, opts);
    let mut text = String::new();
    for d in &c.diags.list {
        text.push_str(&render(d, &sm, RenderOptions::default()));
        text.push('\n');
    }
    text.push_str(c.output.as_deref().unwrap_or("<no output>"));
    format!("{:016x}:{}", fnv(&text), text.len())
}

fn relative(p: &Path) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().unwrap();
    p.canonicalize()
        .unwrap()
        .strip_prefix(&root)
        .unwrap()
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

#[test]
fn programs_without_closure_parameters_are_unchanged() {
    let pins = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/closure_params_pins.tsv");
    let mut current = String::new();
    for p in programs() {
        let src = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        current.push_str(&format!(
            "{}\t{}\t{}\n",
            relative(&p),
            digest(&name, &src, false),
            digest(&name, &src, true)
        ));
    }
    if std::env::var_os("PIN_WRITE").is_some() {
        std::fs::write(&pins, &current).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&pins)
        .unwrap()
        .replace("\r\n", "\n");
    let now: std::collections::HashMap<&str, &str> =
        current.lines().filter_map(|l| l.split_once('\t')).collect();
    let mut checked = 0;
    let mut changed = Vec::new();
    for line in want.lines() {
        let (path, digests) = line.split_once('\t').unwrap();
        checked += 1;
        if now.get(path) != Some(&digests) {
            changed.push(path.to_string());
        }
    }
    assert!(checked > 100, "only {checked} programs pinned");
    assert!(changed.is_empty(), "output changed for: {changed:?}");
}
