//! The array verification mode (`verify/arrays.ovr`): the array
//! behaviours re-entrant calls (A3) and the simulator rely on but the game
//! has not shown. Every row must pass in the simulator; the game's
//! answers, once recorded in `verify/arrays-observed.txt`, must match it;
//! and `verify/arrays.ow` must be the compiled mode, so the paste is what
//! the tests check.

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::compile_str;
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};

mod observed;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn compiled() -> String {
    let src = std::fs::read_to_string(root().join("arrays.ovr")).unwrap();
    let (c, _) = compile_str("arrays.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    c.output.expect("arrays.ovr compiles")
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
    assert_eq!(labels, ["R1 ", "R2 ", "R3 ", "R4 ", "R5 ", "R6 ", "R7 "]);
    let failed: Vec<_> = rows.iter().filter(|r| r.0 != "PASS").collect();
    assert!(failed.is_empty(), "{failed:?}");
}

/// Where the game (2026-12-09, 2026-12-12) disagreed with the paste of
/// those days: R4 compiled `index_of` to the bare Index Of Array Value,
/// which searches the flattened rows (index 2). The compiler now searches
/// row by row; the row stays pinned until the new paste is run (it is on
/// the re-paste list), when it should pass and move to agreeing.
const CONTRADICTIONS: &[observed::Contradiction] = &[("R4", "index 1 (1)   contains True (True)")];

#[test]
fn the_game_agrees_once_observed() {
    observed::check("arrays-observed.txt", &rows(), CONTRADICTIONS);
}

#[test]
fn the_paste_is_the_compiled_mode() {
    let on_disk = std::fs::read_to_string(root().join("arrays.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        compiled().replace("\r\n", "\n"),
        "regenerate with `overrust compile --no-opt=short-numbers verify/arrays.ovr -o verify/arrays.ow`"
    );
}
