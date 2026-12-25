//! The hero health readings (`verify/heroes.ovr`, Phase II S4): a paste
//! that reads every hero's health pools in game, for the simulator's hero
//! data. It predicts nothing, so the tests check only that
//! `verify/heroes.ow` is the compiled source and that what has been
//! recorded in `verify/heroes-observed.txt` is well formed.

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::compile_str;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

#[test]
fn the_paste_is_the_compiled_source() {
    let src = std::fs::read_to_string(root().join("heroes.ovr")).unwrap();
    let (c, _) = compile_str("heroes.ovr", &src, keeping_numbers());
    // Only W0605 (HUD texts created in the loop, one per hero) is expected.
    let unexpected: Vec<_> = c.diags.list.iter().filter(|d| d.code != "W0605").collect();
    assert!(unexpected.is_empty(), "{unexpected:?}");
    let on_disk = std::fs::read_to_string(root().join("heroes.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        c.output.expect("heroes.ovr compiles").replace("\r\n", "\n"),
        "regenerate with `overrust compile --no-opt=short-numbers verify/heroes.ovr -o verify/heroes.ow`"
    );
}

#[test]
fn recorded_readings_are_well_formed() {
    let observed = std::fs::read_to_string(root().join("heroes-observed.txt")).unwrap();
    for line in observed.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        assert_eq!(
            parts.len(),
            5,
            "hero | max | health | armour | shields: {line}"
        );
        assert!(!parts[0].is_empty(), "no hero: {line}");
        for n in &parts[1..] {
            let v: f64 = n.parse().unwrap_or_else(|_| panic!("not a number: {line}"));
            assert!(v >= 0.0, "negative: {line}");
        }
    }
}
