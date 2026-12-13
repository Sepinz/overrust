//! `const-forms` never gives the game a Bool where it orders numbers
//! (n-ledger.ow F1q, F1r, 2026-12-12, game 2.26.0.0): with `f` False,
//! `f < 0` is True and `-1 < False` is False, though `False == 0` holds.
//! Null orders as 0 in every row, so the `cmp-ord` context may still write
//! a 0 as Null.
//!
//! Run through the binary with every context on (`OVERRUST_CONST_FORMS`,
//! the study's variable): the library reads it from the environment.

use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const SRC: &str = r#"
global x: Number = 0;
global y: Number = 0;
rule "S" when is_game_in_progress() {
    if x < 1 { y = 2; }
    if x >= 1 { y = 3; }
    if x <= 0 { y = 4; }
    if x == 1 { y = 5; }
    if x != 1 { y = 6; }
    for i in 0..1 step 1 { y += 1; }
    for j in 5..0 step -1 { y += 1; }
}
"#;

fn compiled(contexts: &str) -> String {
    let path = std::env::temp_dir().join(format!(
        "overrust-const-forms-ordering-{}-{}.ovr",
        std::process::id(),
        contexts.replace(',', "_")
    ));
    std::fs::write(&path, SRC).unwrap();
    let out = Command::new(EXE)
        .args(["compile"])
        .arg(&path)
        .args(["-q", "--experimental", "const-forms"])
        .env("OVERRUST_CONST_FORMS", contexts)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The lines of the two `For` loops.
fn loops(out: &str) -> Vec<&str> {
    let l: Vec<&str> = out
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("For Global Variable("))
        .collect();
    assert_eq!(l.len(), 2, "{out}");
    l
}

#[test]
fn no_context_gives_an_ordered_comparison_or_a_for_loop_a_bool() {
    let o = compiled("all");
    // Ordered comparisons keep their 1; a 0 is written Null (measured).
    assert!(o.contains("Global.x < 1"), "{o}");
    assert!(o.contains("Global.x >= 1"), "{o}");
    assert!(o.contains("Global.x <= Null"), "{o}");
    assert!(!o.contains("< True") && !o.contains(">= True"), "{o}");
    // An equality still takes the shorter forms.
    assert!(o.contains("Global.x == True"), "{o}");
    assert!(o.contains("Global.x != True"), "{o}");
    // The bounds of a For are ordered by the game: no False, no True.
    for l in loops(&o) {
        assert!(!l.contains("True") && !l.contains("False"), "{l}");
    }
}

#[test]
fn the_slot_context_the_flag_turns_on_leaves_the_bounds_alone_too() {
    let o = compiled("slot");
    for l in loops(&o) {
        assert!(!l.contains("True") && !l.contains("False"), "{l}");
    }
}
