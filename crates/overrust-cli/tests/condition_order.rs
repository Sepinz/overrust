//! `--experimental condition-order` (phase3-opt-next SPEC-condition-order,
//! 2026-12-20):
//!
//! - gap 1: the flag handed its profile to hoisting, which then took its
//!   profile-guided path even where no condition moved: `streaks` had an
//!   element more. The flag must change no element count.
//! - h11_arena's "Lobby" (`state == 0 && Number Of Players >= 2`): ordered
//!   by the first 5 s, where `state == 0` always holds, the count went
//!   first and the rule cost 68.17 to 78.34 units over 60 s (+14.9 %).
//!   Decided over the 60 s `cost` measures, the rule keeps its order.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn repo(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn scratch(test: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "overrust-condition-order-{}-{test}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(args: &[&str]) -> String {
    let o = Command::new(EXE).args(args).output().unwrap();
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// The number after `"key":` in `json` (the first one).
fn number_after(json: &str, key: &str) -> f64 {
    let at = json.find(&format!("\"{key}\":")).expect(key) + key.len() + 3;
    let s: String = json[at..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    s.parse().unwrap_or_else(|_| panic!("{key}: {s}"))
}

fn elements(file: &Path, goal: &str, flag: bool) -> f64 {
    let f = file.to_string_lossy();
    let mut args = vec!["stats", &*f, "--json", "--goal", goal];
    if flag {
        args.extend(["--experimental", "condition-order"]);
    }
    number_after(&run(&args), "total")
}

#[test]
fn the_flag_changes_no_element_count() {
    for rel in ["examples/streaks.ovr", "bench/size-examples/h11_arena.ovr"] {
        let file = repo(rel);
        for goal in ["balanced", "speed", "size"] {
            assert_eq!(
                elements(&file, goal, false),
                elements(&file, goal, true),
                "{rel} --goal {goal}"
            );
        }
    }
}

/// Registered units per second of each rule named `rule` in a `cost --json`
/// report, summed over its scenarios: actions and a quarter of the values
/// (in actions and in conditions, on-change-strict).
fn rule_units(json: &str, rule: &str) -> f64 {
    let at = json.find(&format!("{{\"name\":\"{rule}\"")).expect(rule);
    let end = json[at + 1..]
        .find("{\"name\":")
        .map_or(json.len(), |e| at + 1 + e);
    let part = &json[at..end];
    let mut total = 0.0;
    let mut rest = part;
    while let Some(i) = rest.find("\"per_second\":") {
        rest = &rest[i..];
        let units = number_after(rest, "action")
            + 0.25 * (number_after(rest, "value") + number_after(rest, "condition_value"));
        total += units;
        rest = &rest[1..];
    }
    total
}

#[test]
fn h11_lobby_is_no_more_expensive() {
    let d = scratch("h11");
    let src = repo("bench/size-examples/h11_arena.ovr");
    let src = src.to_string_lossy();
    let (a, b) = (d.join("a.ow"), d.join("b.ow"));
    let (a, b) = (a.to_string_lossy(), b.to_string_lossy());
    run(&["compile", &src, "-o", &a]);
    run(&[
        "compile",
        &src,
        "--experimental",
        "condition-order",
        "-o",
        &b,
    ]);
    let cost = |f: &str| run(&["cost", f, "--seconds", "60", "--json"]);
    let (ca, cb) = (cost(&a), cost(&b));
    let (la, lb) = (rule_units(&ca, "Lobby"), rule_units(&cb, "Lobby"));
    assert!(la > 0.0, "{ca}");
    assert!(
        lb <= la * 1.001,
        "Lobby: {la} without the flag, {lb} with it"
    );
    // And the program as a whole.
    let total = |c: &str| -> f64 {
        [
            "Lobby",
            "Fight clock",
            "Team 1 wiped",
            "Team 2 wiped",
            "Between rounds",
        ]
        .iter()
        .map(|r| rule_units(c, r))
        .sum()
    };
    assert!(
        total(&cb) <= total(&ca) * 1.001,
        "{} against {}",
        total(&cb),
        total(&ca)
    );
}
