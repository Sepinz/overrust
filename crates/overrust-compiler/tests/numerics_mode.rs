//! The numerics verification mode (`verify/numerics.ovr`): the numeric
//! behaviours the simulator models but the game has not shown (entries of
//! the fidelity ledger still Unknown). Every row must pass in the
//! simulator; the game's answers, once recorded in
//! `verify/numerics-observed.txt`, must match it; and `verify/numerics.ow`
//! must be the compiled mode, so the paste is what the tests check.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn compiled() -> String {
    let src = std::fs::read_to_string(root().join("numerics.ovr")).unwrap();
    let (c, _) = compile_str("numerics.ovr", &src, Options::default());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    c.output.expect("numerics.ovr compiles")
}

/// `(status, label, detail)` of each row the simulated mode shows.
fn rows() -> Vec<(String, String, String)> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(&compiled(), 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 600,
        ..Config::default()
    };
    simulate(&p, &cfg)
        .effects
        .iter()
        .filter_map(|e| {
            let (Some(Value::Str(head)), Some(detail)) = (e.args.get(1), e.args.get(2)) else {
                return None;
            };
            let (status, label) = head.split_once(' ')?;
            matches!(status, "PASS" | "FAIL")
                .then(|| (status.into(), label.trim().into(), detail.to_string()))
        })
        .collect()
}

#[test]
fn every_row_passes_in_the_simulator() {
    let rows = rows();
    let labels: Vec<&str> = rows.iter().map(|r| &r.1[..3]).collect();
    assert_eq!(
        labels,
        [
            "N1 ", "N2 ", "N3 ", "N4 ", "N5 ", "N6 ", "N7 ", "N8 ", "N9 ", "N10", "N11", "N12",
            "N13"
        ]
    );
    let failed: Vec<_> = rows.iter().filter(|r| r.0 != "PASS").collect();
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn the_game_agrees_once_observed() {
    let observed = std::fs::read_to_string(root().join("numerics-observed.txt")).unwrap();
    let rows = rows();
    for line in observed.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.splitn(3, '|').map(str::trim).collect();
        let [status, label, _] = parts[..] else {
            panic!("malformed line in numerics-observed.txt: {line}");
        };
        let sim = rows.iter().find(|r| r.1 == label);
        assert_eq!(sim.map(|r| r.0.as_str()), Some(status), "{label}");
    }
}

#[test]
fn the_paste_is_the_compiled_mode() {
    let on_disk = std::fs::read_to_string(root().join("numerics.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        compiled().replace("\r\n", "\n"),
        "regenerate with `overrust compile verify/numerics.ovr -o verify/numerics.ow`"
    );
}
