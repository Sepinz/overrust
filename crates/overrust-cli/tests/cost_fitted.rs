//! `overrust cost --prices fitted-2026-12`: opt-in, and the default output
//! does not move with it.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cost(file: &str, extra: &[&str]) -> String {
    cost_for(file, "2", extra)
}

fn cost_for(file: &str, seconds: &str, extra: &[&str]) -> String {
    let o = Command::new(EXE)
        .args(["cost", "--seconds", seconds])
        .args(extra)
        .arg(root().join(file))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

const FIXTURES: [&str; 3] = [
    "examples/hello.ovr",
    "examples/streaks.ovr",
    "verify/promo-o7.ovr",
];

#[test]
fn the_registered_name_is_the_default_and_prints_no_fitted_estimate() {
    for f in FIXTURES {
        for json in [&[][..], &["--json"][..]] {
            let plain = cost(f, json);
            let mut with = vec!["--prices", "registered"];
            with.extend_from_slice(json);
            assert_eq!(plain, cost(f, &with), "{f}");
            assert!(!plain.contains("fitted"), "{f}");
            assert!(!plain.contains("load_estimate"), "{f}");
            assert!(
                plain.contains("not estimated") || plain.starts_with('{'),
                "{f}"
            );
        }
    }
}

#[test]
fn fitted_only_adds_to_the_report() {
    for f in FIXTURES {
        let plain = cost(f, &[]);
        let fit = cost(f, &["--prices", "fitted-2026-12"]);
        // Every line of the default report is still there, in order.
        let mut rest = fit.as_str();
        for line in plain.lines() {
            let at = rest
                .find(line)
                .unwrap_or_else(|| panic!("{f}: lost `{line}`"));
            rest = &rest[at + line.len()..];
        }
        assert!(fit.contains("fitted load estimate"), "{f}");
        let j = cost(f, &["--json", "--prices", "fitted-2026-12"]);
        assert!(
            j.contains("\"load_estimate\":{\"table\":\"fitted-2026-12\""),
            "{f}"
        );
    }
}

#[test]
fn unpriced_work_is_counted_and_reported() {
    let out = cost_for("verify/promo-o7.ovr", "6", &["--prices", "fitted-2026-12"]);
    assert!(out.contains("not priced"), "{out}");
    assert!(out.contains("nearest_walkable "), "{out}");
    assert!(!out.contains("nearest_walkable 0.0"), "{out}");
    assert!(out.contains("player state re-issues "), "{out}");
    assert!(!out.contains("player state re-issues 0.0"), "{out}");
    assert!(out.contains("assumed 0"), "{out}");
    let j = cost(
        "verify/promo-o7.ovr",
        &["--json", "--prices", "fitted-2026-12"],
    );
    assert!(
        j.contains("\"not_priced_per_second\":{\"nearest_walkable\":"),
        "{j}"
    );
    assert!(j.contains("\"player_state_issue\":"), "{j}");
    assert!(
        j.contains("\"assumed_zero_per_second\":{\"action\":"),
        "{j}"
    );
}

#[test]
fn an_unknown_table_name_is_refused() {
    let o = Command::new(EXE)
        .args(["cost", "--prices", "fitted-2027-01"])
        .arg(root().join("examples/hello.ovr"))
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("no price table"));
}
