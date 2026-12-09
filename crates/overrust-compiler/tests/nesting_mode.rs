//! The nesting verification mode (`verify/nesting.ovr`, 2026-12-09): an
//! array operation written inside the closure of another, compiled to a
//! program with none inside another's closure. Every row must pass in the
//! simulator; and `verify/nesting.ow` must be the compiled mode, so the
//! paste is what the tests check. The probes that find the game's exact
//! rule are in `nesting_probes.rs`.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::check::nested_lambda_count;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn compiled() -> String {
    let src = std::fs::read_to_string(root().join("nesting.ovr")).unwrap();
    let (c, _) = compile_str("nesting.ovr", &src, Options::default());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    c.output.expect("nesting.ovr compiles")
}

#[test]
fn every_row_passes_in_the_simulator() {
    let mut d = Diagnostics::new();
    let p = parse_workshop(&compiled(), 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    // The mode writes the closures nested; the paste holds none.
    assert_eq!(nested_lambda_count(&p), 0);
    let cfg = Config {
        ticks: 600,
        ..Config::default()
    };
    let rows: Vec<(String, String)> = simulate(&p, &cfg)
        .effects
        .iter()
        .filter_map(|e| {
            let (Some(Value::Str(head)), Some(detail)) = (e.args.get(1), e.args.get(2)) else {
                return None;
            };
            let (status, label) = head.split_once(' ')?;
            matches!(status, "PASS" | "FAIL")
                .then(|| (format!("{status} {}", label.trim()), detail.to_string()))
        })
        .collect();
    let labels: Vec<&str> = rows.iter().map(|r| &r.0[5..8]).collect();
    assert_eq!(
        labels,
        ["N1 ", "N2 ", "N3 ", "N4 ", "N5 ", "N6 ", "N7 ", "N8 "]
    );
    let failed: Vec<_> = rows.iter().filter(|r| !r.0.starts_with("PASS")).collect();
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn the_paste_is_the_compiled_mode() {
    let on_disk = std::fs::read_to_string(root().join("nesting.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        compiled().replace("\r\n", "\n"),
        "regenerate with `overrust compile verify/nesting.ovr -o verify/nesting.ow`"
    );
}
