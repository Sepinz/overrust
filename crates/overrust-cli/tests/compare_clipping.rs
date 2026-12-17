//! `overrust compare` always prints a `clipping:` line, and says truthfully
//! how much a clipped run was compared: only before the cut tick when both
//! runs were cut alike, else through the tick the first run stopped in.

use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const CALM: &str = "variables { global: 0: a }\nrule(\"r\") { event { Ongoing - Global; } actions { Global.a += 1; Wait(0.016, Ignore Condition); Loop; } }\n";
const SPIN: &str = "variables { global: 0: a }\nrule(\"r\") { event { Ongoing - Global; } actions { While(True); Global.a += 1; End; } }\n";
const ARRAY: &str = "variables { global: 0: a }\nrule(\"r\") { event { Ongoing - Global; } actions { Wait(0.5, Ignore Condition); Modify Global Variable At Index(a, 70000, Add, 1); } }\n";

fn compare(name: &str, a: &str, b: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "overrust-compare-clip-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let (pa, pb) = (dir.join("a.ow"), dir.join("b.ow"));
    std::fs::write(&pa, a).unwrap();
    std::fs::write(&pb, b).unwrap();
    let out = Command::new(EXE)
        .args(["compare", "--seconds", "1", "--scenario", "duel"])
        .arg(&pa)
        .arg(&pb)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn an_unclipped_comparison_says_clipping_none() {
    let t = compare("calm", CALM, CALM);
    assert!(t.contains("same behaviour"), "{t}");
    assert!(t.lines().any(|l| l == "clipping: none"), "{t}");
    assert!(!t.contains("was clipped"), "{t}");
}

#[test]
fn a_cut_applied_is_said_to_compare_only_before_it() {
    let t = compare("spin", SPIN, SPIN);
    assert!(t.lines().any(|l| l == "clipping: clipped in duel"), "{t}");
    assert!(
        t.contains("by sched.action-cap at tick 0 of 63: compared only before tick 0"),
        "{t}"
    );
}

#[test]
fn a_clip_with_no_cut_is_compared_through_its_tick() {
    let t = compare("array", ARRAY, ARRAY);
    assert!(t.lines().any(|l| l == "clipping: clipped in duel"), "{t}");
    assert!(
        t.contains("by sim.array-len at tick 32 of 63: compared through tick 32"),
        "{t}"
    );
    assert!(!t.contains("only before"), "{t}");
}

#[test]
fn sides_stopping_in_different_ticks_are_not_cut() {
    let t = compare("mixed", ARRAY, SPIN);
    assert!(!t.contains("only before"), "{t}");
    assert!(t.contains("compared through tick 0"), "{t}");
}
