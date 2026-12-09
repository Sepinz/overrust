//! The constant table verification mode (`verify/const-tables.ovr`,
//! Phase II B6), compiled with `--experimental const-tables`: tables read
//! in a global's initialiser, a global rule's first pass, a player's
//! `joined` rule, an Each Player rule's condition, actions, a lambda and a table of strings. Every row must
//! pass in the simulator; the paste must read the tables from their
//! variables; the game's answers, once recorded in
//! `verify/const-tables-observed.txt`, must match the simulator; and
//! `verify/const-tables.ow` must be the compiled mode.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn compiled() -> String {
    let src = std::fs::read_to_string(root().join("const-tables.ovr")).unwrap();
    let opts = Options {
        experimental: Experimental::only("const-tables"),
        ..Options::default()
    };
    let (c, _) = compile_str("const-tables.ovr", &src, opts);
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    c.output.expect("const-tables.ovr compiles")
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
    assert_eq!(labels, ["T1 ", "T2 ", "T3 ", "T4 ", "T5 ", "T6 ", "T7 "]);
    let failed: Vec<_> = rows.iter().filter(|r| r.0 != "PASS").collect();
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn the_game_agrees_once_observed() {
    let observed = std::fs::read_to_string(root().join("const-tables-observed.txt")).unwrap();
    let rows = rows();
    for line in observed.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.splitn(3, '|').map(str::trim).collect();
        let [status, label, _] = parts[..] else {
            panic!("malformed line in const-tables-observed.txt: {line}");
        };
        let sim = rows.iter().find(|r| r.1 == label);
        assert_eq!(sim.map(|r| r.0.as_str()), Some(status), "{label}");
    }
}

#[test]
fn the_paste_is_the_compiled_mode() {
    let on_disk = std::fs::read_to_string(root().join("const-tables.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        compiled().replace("\r\n", "\n"),
        "regenerate with `overrust compile verify/const-tables.ovr --experimental const-tables -o verify/const-tables.ow`"
    );
}

/// Each table is written once, in the initialisation rule, and read from
/// its variable in every place a row checks.
#[test]
fn the_paste_reads_the_tables() {
    let out = compiled();
    assert_eq!(out.matches("Array(10, 25, 40, 60, 85, 120)").count(), 1);
    assert_eq!(out.matches("Array(Custom String(\"bronze\")").count(), 1);
    let init = out.find("rule(\"OverRust: initialize globals\")").unwrap();
    let rest = &out[init..];
    let actions = rest.find("actions").unwrap();
    let first: Vec<&str> = rest[actions..]
        .lines()
        .skip(2)
        .take(2)
        .map(str::trim)
        .collect();
    assert!(
        first.iter().all(|l| l.starts_with("Global._table")),
        "{first:?}"
    );
    for needle in [
        "Global.copy = Global._table",
        "Filtered Array(Global._table",
        "Mapped Array(Global._table",
    ] {
        assert!(out.contains(needle), "{needle}");
    }
}
