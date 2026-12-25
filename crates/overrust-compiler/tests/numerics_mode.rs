//! The numerics verification mode (`verify/numerics.ovr`): the numeric
//! behaviours the simulator models but the game has not shown (entries of
//! the fidelity ledger still Unknown). Every row must pass in the
//! simulator; the game's answers, once recorded in
//! `verify/numerics-observed.txt`, must match it; and `verify/numerics.ow`
//! must be the compiled mode, so the paste is what the tests check.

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
    let src = std::fs::read_to_string(root().join("numerics.ovr")).unwrap();
    let (c, _) = compile_str("numerics.ovr", &src, keeping_numbers());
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
    // N3 and N4 predicted what the game did not do (asin(2) exactly 90, an
    // overflow of 0). The simulator now follows the game (n-ledger.ow N3,
    // N4, 2026-12-12), so it fails them as the game did, with the game's
    // values; the paste is unchanged (its predictions are stale, not wrong
    // to run).
    let failed: Vec<_> = rows.iter().filter(|r| r.0 != "PASS").collect();
    let ids: Vec<&str> = failed.iter().map(|r| &r.1[..2]).collect();
    assert_eq!(ids, ["N3", "N4"], "{failed:?}");
    assert_eq!(
        failed[0].2, "asin(2) = 90.00 (90)   acos(-2) = 180.00 (180)",
        "{failed:?}"
    );
    assert_eq!(failed[1].2, "3e38 * 10 = 100000000 (0)", "{failed:?}");
}

/// Where the game disagreed with a prediction, the simulator pinned: none
/// now. N3 and N4 (2026-12-09) are matched by the simulator since
/// 2026-12-12, and fail in both.
const CONTRADICTIONS: &[observed::Contradiction] = &[];

#[test]
fn the_game_agrees_once_observed() {
    observed::check("numerics-observed.txt", &rows(), CONTRADICTIONS);
}

#[test]
fn the_paste_is_the_compiled_mode() {
    let on_disk = std::fs::read_to_string(root().join("numerics.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        compiled().replace("\r\n", "\n"),
        "regenerate with `overrust compile --no-opt=short-numbers verify/numerics.ovr -o verify/numerics.ow`"
    );
}
