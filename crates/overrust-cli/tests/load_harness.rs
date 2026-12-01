//! The server-load harness v2 (`verify/load/`) and the v0.9 behaviour
//! checks (`verify/v09.ow`): every committed paste reads back, fits the
//! element limit, matches what its generator writes, and runs its schedule
//! in the simulator. A paste the game rejects, or a session that stops
//! early, costs an hour in game.
//!
//! The simulator answers `Server Load Average` from its oracle, so these
//! tests check the schedule (which experiment and block run when), never a
//! load figure.

use overrust_syntax::Diagnostics;
use overrust_workshop::count::{ELEMENT_LIMIT, count};
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Outcome, SimPlayer, Value, simulate};
use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");
const TICKS_PER_SECOND: f64 = 62.5;

fn verify() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn pastes() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = ["calibration", "optimisations"]
        .iter()
        .flat_map(|s| std::fs::read_dir(verify().join("load").join(s)).unwrap())
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "ow"))
        .collect();
    v.sort();
    v.push(verify().join("v09.ow"));
    v
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("\r\n", "\n")
}

/// One host in the test world, out of the spawn room (as the sitting asks).
fn world(seconds: f64) -> Config {
    Config {
        ticks: (seconds * TICKS_PER_SECOND) as u32,
        players: vec![SimPlayer {
            slot: 0,
            team: 1,
            hero: 0,
            alive: true,
            health: 200.0,
            max_health: 200.0,
            position: [0.0; 3],
        }],
        event_period: 0,
        rare_event_period: 0,
        death_period: 0,
        scripted: true,
        ..Config::default()
    }
}

/// The host's Interact press that starts `v09.ow`: the test world presses
/// no buttons of its own, so the press is taken as made.
const INTERACT_GATE: &str = "Wait Until(Is Button Held(Host Player, Button(Interact)), 9999);";

fn run(p: &Path, seconds: f64) -> Outcome {
    let mut d = Diagnostics::new();
    let text = read(p).replace(INTERACT_GATE, "Wait Until(True, 9999);");
    let prog = parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{}: {d:?}", p.display());
    let o = simulate(&prog, &world(seconds));
    assert!(o.stop.is_none(), "{}: {:?}", p.display(), o.stop);
    o
}

fn global<'a>(o: &'a Outcome, name: &str) -> &'a Value {
    &o.globals
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no global {name}"))
        .1
}

fn numbers(v: &Value) -> Vec<f64> {
    match v {
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::Num(n) => *n,
                other => panic!("not a number: {other:?}"),
            })
            .collect(),
        other => panic!("not an array: {other:?}"),
    }
}

#[test]
fn pastes_read_back_and_fit() {
    let all = pastes();
    assert!(all.len() >= 20, "{all:?}");
    for p in &all {
        let mut d = Diagnostics::new();
        let prog = parse_workshop(&read(p), 0, &mut d);
        assert!(
            d.list.is_empty(),
            "{} does not read back cleanly: {d:?}",
            p.display()
        );
        let c = count(&prog);
        assert!(
            c.elements < ELEMENT_LIMIT * 9 / 10,
            "{}: {} elements",
            p.display(),
            c.elements
        );
        // The CLI reads it too, as a user would check it.
        let o = Command::new(EXE)
            .args(["check", "-q"])
            .arg(p)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "overrust check {}: {}",
            p.display(),
            String::from_utf8_lossy(&o.stderr)
        );
    }
}

/// The committed pastes are what `gen.py` writes. Skipped (with a note)
/// when no Python is installed; CI runs it on Linux.
#[test]
fn pastes_match_the_generator() {
    let script = verify().join("load/gen.py");
    for py in ["python3", "python"] {
        let Ok(o) = Command::new(py).arg(&script).arg("--check").output() else {
            continue;
        };
        if String::from_utf8_lossy(&o.stderr).contains("Microsoft Store") {
            continue;
        }
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        return;
    }
    eprintln!("note: no Python found; verify/load/gen.py --check skipped");
}

/// A prices file written by `decode.py` reads back in `overrust cost
/// --prices`, with a backslash and a quote in its source. Skipped (with a
/// note) when no Python is installed.
#[test]
fn decode_prices_file_reads_back() {
    let dir = std::env::temp_dir().join(format!("overrust-load-prices-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("results.txt");
    let mut text = String::from("baseline | 13.0 | 13.4\n");
    for (k, id) in ["P:value", "P:raycast", "S12"].iter().enumerate() {
        let b = 22 + 2 * k;
        text += &format!("{id} n=100 | 20 {b} {b}.2 20.1 | 19.9 {b}.1 {b} 20 | d 0\n");
    }
    std::fs::write(&input, text).unwrap();
    let prices = dir.join("prices.toml");
    let source = r#"build 1.2, C:\temp\run1 "quoted""#;
    let script = verify().join("load/decode.py");
    let mut ran = false;
    for py in ["python3", "python"] {
        let Ok(o) = Command::new(py)
            .arg(&script)
            .arg(&input)
            .arg("--prices")
            .arg(&prices)
            .args(["--date", "2026-11-30", "--source", source])
            .output()
        else {
            continue;
        };
        if String::from_utf8_lossy(&o.stderr).contains("Microsoft Store") {
            continue;
        }
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        ran = true;
        break;
    }
    if !ran {
        eprintln!("note: no Python found; the prices file round trip skipped");
        return;
    }
    let o = Command::new(EXE)
        .args(["cost", "--seconds", "1", "--prices"])
        .arg(&prices)
        .arg(verify().join("v09.ow"))
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(out.contains(source), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The schedule as the harness logged it: (gk, start second) per block.
fn schedule(o: &Outcome) -> Vec<(f64, f64)> {
    let codes = numbers(global(o, "lg"));
    let times = numbers(global(o, "lt"));
    codes.into_iter().zip(times).collect()
}

/// A paste runs a baseline block, its experiment's blocks as
/// A B B A A B B A, 20 s apart, then a second baseline block, and ends.
fn experiment_runs(file: &str) {
    let o = run(&verify().join("load").join(file), 240.0);
    let s = schedule(&o);
    let codes: Vec<f64> = s.iter().map(|b| b.0).collect();
    assert_eq!(
        codes,
        [-1.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 2.0, 1.0, -1.0],
        "{file}: {s:?}"
    );
    for w in s.windows(2) {
        let gap = w[1].1 - w[0].1;
        assert!((20.0..=21.0).contains(&gap), "{file}: blocks {s:?}");
    }
    // Both baselines and every block's mean are on record.
    assert_eq!(numbers(global(&o, "base")).len(), 4, "{file}");
    assert_eq!(numbers(global(&o, "bm")).len(), 8, "{file}");
    // The settle diagnostic: one number per block.
    assert_eq!(numbers(global(&o, "bf")).len(), 8, "{file}");
    assert_eq!(numbers(global(&o, "nv"))[0], 8.0, "{file}");
    assert!(
        matches!(global(&o, "phase"), Value::Num(n) if *n == 2.0),
        "{file}: not done"
    );
}

#[test]
fn calibration_paste_runs_its_schedule() {
    experiment_runs("calibration/P-raycast.ow");
}

#[test]
fn rule_heavy_paste_runs_its_schedule() {
    experiment_runs("calibration/P-condition_value.ow");
}

#[test]
fn optimisation_paste_runs_its_schedule() {
    experiment_runs("optimisations/O6.ow");
}

/// `(status, label, detail)` rows a simulated check mode put on screen.
fn rows(o: &Outcome) -> Vec<(String, String, String)> {
    o.effects
        .iter()
        .filter_map(|e| {
            let (Some(Value::Str(head)), Some(detail)) = (e.args.get(1), e.args.get(2)) else {
                return None;
            };
            let (status, label) = head.split_once(' ')?;
            matches!(status, "PASS" | "FAIL" | "INFO" | "??")
                .then(|| (status.into(), label.trim().into(), detail.to_string()))
        })
        .collect()
}

/// The v0.9 behaviour checks run to their end in the test world and show
/// every row: three for A22, three for A24, five for A26, one for A27.
#[test]
fn v09_checks_run_to_the_end() {
    assert!(read(&verify().join("v09.ow")).contains(INTERACT_GATE));
    let o = run(&verify().join("v09.ow"), 55.0);
    assert!(matches!(global(&o, "stage"), Value::Num(n) if *n == 99.0));
    let shown = rows(&o);
    for id in [
        "A22a", "A22b", "A22c", "A24a", "A24b", "A24c", "A26a", "A26b", "A26c", "A26d", "A26e",
        "A27",
    ] {
        assert!(
            shown.iter().any(|r| r.1.starts_with(id)),
            "{id} not shown: {shown:#?}"
        );
    }
}
