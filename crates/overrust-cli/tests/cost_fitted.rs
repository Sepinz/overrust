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

#[test]
fn the_interval_is_not_called_plain_and_the_bounds_are_shown() {
    let out = cost("verify/entities.ovr", &["--prices", "fitted-2026-12"]);
    assert!(out.contains("95% for the PRICED classes only"), "{out}");
    assert!(
        out.contains("with the assumed-0 classes at the bounds"),
        "{out}"
    );
    let j = cost(
        "verify/entities.ovr",
        &["--json", "--prices", "fitted-2026-12"],
    );
    assert!(
        j.contains("\"bound_low\":") && j.contains("\"bound_high\":"),
        "{j}"
    );
}

#[test]
fn unbalanced_entities_and_unmeasured_kinds_are_flagged_in_the_text() {
    let out = cost("examples/hello.ovr", &["--prices", "fitted-2026-12"]);
    assert!(out.contains("UNBALANCED"), "{out}");
    assert!(out.contains("`Destroy All` counts as one destroy"), "{out}");
    let out = cost("verify/entities.ovr", &["--prices", "fitted-2026-12"]);
    assert!(
        out.contains("priced as HUD text but never measured"),
        "{out}"
    );
}

#[test]
fn a_clipped_run_has_a_null_load_estimate() {
    let dir = std::env::temp_dir().join(format!("overrust-fitted-clip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ow = dir.join("spin.ow");
    std::fs::write(
        &ow,
        "variables { global: 0: n }
rule(\"spin\") { event { Ongoing - Global; } actions { While(True); Global.n += 1; End; } }
",
    )
    .unwrap();
    let o = Command::new(EXE)
        .args([
            "cost",
            "--seconds",
            "2",
            "--json",
            "--prices",
            "fitted-2026-12",
        ])
        .arg(&ow)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let j = String::from_utf8(o.stdout).unwrap();
    assert!(j.contains("\"clipped\":true"), "{j}");
    assert!(j.contains("\"load_estimate\":null"), "{j}");
    assert!(
        j.contains("\"load_estimate\":{\"table\":\"fitted-2026-12\""),
        "{j}"
    );
    let t = Command::new(EXE)
        .args(["cost", "--seconds", "2", "--prices", "fitted-2026-12"])
        .arg(&ow)
        .output()
        .unwrap();
    assert!(t.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_class_carries_its_basis_in_the_text_and_the_json() {
    let out = cost("examples/hello.ovr", &["--prices", "fitted-2026-12"]);
    for want in [
        "basis of each class",
        "value              measured",
        "raycast            inferred",
        "action             unmeasured",
        "nearest_walkable   unmeasured",
    ] {
        assert!(
            out.contains(want),
            "missing `{want}` in
{out}"
        );
    }
    let j = cost(
        "examples/hello.ovr",
        &["--json", "--prices", "fitted-2026-12"],
    );
    assert!(j.contains("\"basis\":\"measured\""), "{j}");
    assert!(j.contains("\"basis\":\"inferred\""), "{j}");
    assert!(j.contains("\"basis\":\"unmeasured\""), "{j}");
}
