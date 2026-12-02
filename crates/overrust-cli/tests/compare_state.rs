//! `overrust compare` on OverRust source compares the end values of the
//! variables the source declares, not the slots the compiler fills: a
//! subroutine's parameter slot ends as whatever the last call passed.

use std::path::Path;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

/// A program that passes `first` and then `last` to a subroutine whose
/// parameter changes nothing, and ends with `total = end`.
fn program(first: u32, last: u32, end: u32) -> String {
    format!(
        "global total: Number = 0;\n\
         #[subroutine(global)]\n\
         fn note(x: Number) {{\n    total += x - x;\n}}\n\
         rule \"Calls\" {{\n    note({first});\n    note({last});\n    total = {end};\n}}\n"
    )
}

fn compare(dir: &Path, a: &str, b: &str) -> (bool, String) {
    let (pa, pb) = (dir.join("a.ovr"), dir.join("b.ovr"));
    std::fs::write(&pa, a).unwrap();
    std::fs::write(&pb, b).unwrap();
    let out = Command::new(EXE)
        .args(["compare", "--no-opt"])
        .arg(&pa)
        .arg(&pb)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn parameter_slots_are_not_state_but_declared_variables_are() {
    let dir = std::env::temp_dir().join(format!("overrust-compare-state-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The parameter slot ends as 2 and as 1: not behaviour.
    let (same, text) = compare(&dir, &program(1, 2, 7), &program(2, 1, 7));
    assert!(same, "{text}");
    assert!(text.contains("same behaviour"), "{text}");
    // A declared variable that ends differently still is.
    let (same, text) = compare(&dir, &program(1, 2, 7), &program(1, 2, 8));
    assert!(!same, "{text}");
    assert!(text.contains("global `total` ends as 7 and 8"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
