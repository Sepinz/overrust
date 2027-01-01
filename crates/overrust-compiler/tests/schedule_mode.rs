//! The scheduling verification mode (`verify/schedule.ovr`): the
//! scheduling behaviours the simulator relies on but the game
//! has not shown. Every row must pass in the simulator; the game's
//! answers, once recorded in `verify/schedule-observed.txt`, must match it;
//! and `verify/schedule.ow` must be the compiled mode, so the paste is what
//! the tests check.

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::compile_str;
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, JOIN_DELAY_MEASURED, Join, Schedule, Value, simulate};
use std::path::{Path, PathBuf};

mod observed;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn compiled() -> String {
    let src = std::fs::read_to_string(root().join("schedule.ovr")).unwrap();
    let (c, _) = compile_str("schedule.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    c.output.expect("schedule.ovr compiles")
}

/// `(status, label, detail)` of each row the simulated mode shows.
fn rows() -> Vec<(String, String, String)> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(&compiled(), 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    // The players join at the latest delay measured, as in the sitting of
    // 2027-01-01, whose history showed that the rows had all run before the
    // player was there.
    let cfg = Config {
        ticks: 600,
        schedule: Schedule {
            join: Join::After(JOIN_DELAY_MEASURED[1]),
            ..Schedule::default()
        },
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
fn the_rows_show_what_the_simulator_predicts() {
    let rows = rows();
    let labels: Vec<&str> = rows.iter().map(|r| &r.1[..3]).collect();
    assert_eq!(labels, ["Q1 ", "Q2 ", "Q3 "]);
    let status: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    // Q2 asks whether the rules run as listed. Its write comes before the
    // players do, so the global rules run first, and it says nothing of the
    // order in one tick (`sched.order-mixed`); nor does Q3, whose gate moves
    // before its rule begins, of Restart When True.
    assert_eq!(status, ["PASS", "FAIL", "PASS"], "{rows:?}");
    assert_eq!(
        rows[1].2,
        "order 1 (1, then 100 per player, then 2)   players 4"
    );
}

/// Where the game disagreed: nowhere.
const CONTRADICTIONS: &[observed::Contradiction] = &[];

#[test]
fn the_game_agrees_once_observed() {
    observed::check("schedule-observed.txt", &rows(), CONTRADICTIONS);
}

#[test]
fn the_paste_is_the_compiled_mode() {
    let on_disk = std::fs::read_to_string(root().join("schedule.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        compiled().replace("\r\n", "\n"),
        "regenerate with `overrust compile --no-opt=short-numbers verify/schedule.ovr -o verify/schedule.ow`"
    );
}
