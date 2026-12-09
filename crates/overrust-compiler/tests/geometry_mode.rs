//! The geometry verification mode (`verify/geometry.ovr`): what the
//! documentation leaves open about the geometry values the simulator
//! computes (entries of the fidelity ledger still Unknown). Every row must pass in the
//! simulator; the game's answers, once recorded in
//! `verify/geometry-observed.txt`, must match it; and `verify/geometry.ow`
//! must be the compiled mode, so the paste is what the tests check.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};

mod observed;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn compiled() -> String {
    let src = std::fs::read_to_string(root().join("geometry.ovr")).unwrap();
    let (c, _) = compile_str("geometry.ovr", &src, Options::default());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    c.output.expect("geometry.ovr compiles")
}

/// `(status, label, detail)` of each row the simulated mode shows.
fn rows() -> Vec<(String, String, String)> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(&compiled(), 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    // The host alone, as the paste is played.
    let mut cfg = Config {
        ticks: 600,
        ..Config::default()
    };
    cfg.players.truncate(1);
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
    assert_eq!(labels, ["G1 ", "G2 ", "G3 ", "G4 ", "G5 ", "G6 ", "G7 "]);
    let failed: Vec<_> = rows.iter().filter(|r| r.0 != "PASS").collect();
    assert!(failed.is_empty(), "{failed:?}");
}

/// Where the game (2026-12-09) disagreed: kept visible, with the
/// simulator's detail pinned, until the simulator is corrected.
const CONTRADICTIONS: &[observed::Contradiction] = &[(
    "G5",
    "at 3: True (True)   0.01 more: True (True)   0.01 less: False (False)",
)];

#[test]
fn the_game_agrees_once_observed() {
    observed::check("geometry-observed.txt", &rows(), CONTRADICTIONS);
}

#[test]
fn the_paste_is_the_compiled_mode() {
    let on_disk = std::fs::read_to_string(root().join("geometry.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        compiled().replace("\r\n", "\n"),
        "regenerate with `overrust compile verify/geometry.ovr -o verify/geometry.ow`"
    );
}
