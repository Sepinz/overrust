//! The simulated work of every load paste, tick by tick: what the S7
//! refit (`verify/load/refit.py`) sets against the game's readings.
//! Ignored: it is a measurement, run by hand.
//!
//! ```text
//! OVERRUST_SERIES_OUT=bench/out/load-series \
//!   cargo test --release -p overrust-cli --test load_series -- --ignored --nocapture
//! ```
//!
//! Each committed paste of `verify/load/calibration`,
//! `verify/load/optimisations` and `verify/load/load2` runs as `load_harness.rs` runs it (one host
//! in the test world, 240 s). For each it writes `<paste>.tsv`: one row per
//! tick of an A or B block (`kind` 1 or 2), with the tick, the kind, the
//! harness's experiment code `gk`, the block's index in the experiment
//! (`block`: two blocks of one kind in a row are two blocks) and the work
//! of every class. Conditions
//! count under the every-tick model, as `Cost::work`; `strict_check` and
//! `strict_value` count them under on-change-strict, the default model.
//! The last columns (`state_issue`, `array_length`, `bots_present`) are the
//! proposed counts (`sim::proposed`): hypotheses `refit.py --proposed`
//! tests, read by no other fit.

use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::proposed;
use overrust_workshop::sim::work::CLASSES;
use overrust_workshop::sim::{Config, SimPlayer, Value, simulate_on_change};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const TICKS_PER_SECOND: f64 = 62.5;
const SECONDS: f64 = 240.0;

fn verify() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn num(v: &Value) -> f64 {
    match v {
        Value::Num(n) => *n,
        _ => f64::NAN,
    }
}

#[test]
#[ignore = "a measurement: run by hand with OVERRUST_SERIES_OUT"]
fn write_the_work_series_of_every_load_paste() {
    let out = PathBuf::from(std::env::var_os("OVERRUST_SERIES_OUT").expect("OVERRUST_SERIES_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    let mut pastes: Vec<PathBuf> = ["calibration", "optimisations", "load2"]
        .iter()
        .flat_map(|s| std::fs::read_dir(verify().join("load").join(s)).unwrap())
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "ow"))
        .collect();
    pastes.sort();
    let header: Vec<&str> = CLASSES.iter().map(|c| c.name()).collect();
    for p in &pastes {
        let text = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
        let mut d = Diagnostics::new();
        let prog = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{}: {d:?}", p.display());
        let cfg = Config {
            ticks: (SECONDS * TICKS_PER_SECOND) as u32,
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
            series: Some(vec!["kind".into(), "gk".into(), "hb".into()]),
            ..Config::default()
        };
        let o = simulate_on_change(&prog, &cfg);
        assert!(o.stop.is_none(), "{}: {:?}", p.display(), o.stop);
        let mut s = format!(
            "tick\tkind\tgk\tblock\t{}\tstrict_check\tstrict_value\t{}\n",
            header.join("\t"),
            proposed::COLUMNS.join("\t")
        );
        let mut rows = 0;
        for (t, row) in o.series.iter().enumerate() {
            let kind = num(&row.globals[0]);
            if kind != 1.0 && kind != 2.0 {
                continue;
            }
            rows += 1;
            let _ = write!(
                s,
                "{t}\t{kind}\t{}\t{}",
                num(&row.globals[1]),
                num(&row.globals[2])
            );
            for c in CLASSES {
                let _ = write!(s, "\t{}", row.work.get(c));
            }
            let _ = write!(s, "\t{}\t{}", row.strict.checks, row.strict.values);
            for n in row.proposed.columns() {
                let _ = write!(s, "\t{n}");
            }
            s.push('\n');
        }
        let section = p.parent().unwrap().file_name().unwrap().to_string_lossy();
        let stem = p.file_stem().unwrap().to_string_lossy();
        let file = out.join(format!("{section}-{stem}.tsv"));
        std::fs::write(&file, s).unwrap();
        println!("{}: {rows} block ticks", file.display());
    }
}
