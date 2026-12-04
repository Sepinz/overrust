//! Simulator benchmark (S8): every Workshop program of a corpus, in every
//! standard scenario, timed, with a fingerprint of each outcome. Ignored:
//! it is a measurement, run by hand.
//!
//! ```text
//! OVERRUST_SIMBENCH_DIR=<dir of N.ow files> OVERRUST_SIMBENCH_OUT=bench/out/simbench.tsv \
//!   cargo test --release -p overrust-cli --test sim_bench -- --ignored --nocapture
//! ```
//!
//! Optional: `OVERRUST_SIMBENCH_TICKS` (default 625, 10 s of game),
//! `OVERRUST_SIMBENCH_REPS` (default 3; the fastest run is kept),
//! `OVERRUST_SIMBENCH_CHECK` (a previous output: the test fails if any
//! run's fingerprint or ticks differ, if a run is missing from it, or if
//! one of its runs is missing here, for the programs and modes run; so a
//! speedup is shown to change no outcome),
//! `OVERRUST_SIMBENCH_ONLY` (program names, comma-separated: a subset for
//! quick comparisons), `OVERRUST_SIMBENCH_MODES` (comma-separated, default
//! `every-tick,on-change`; see [`MODES`]).
//!
//! Each row: program, scenario, counting mode, ticks, how the run ended,
//! actions, values, condition checks, condition values, re-evaluations
//! (living entities' and chases' values, work of their own) and array
//! elements visited, the fastest wall time in microseconds, nanoseconds
//! per value (actions and values together; values include condition
//! values, which `Cost::values` already counts: a program that mostly
//! re-evaluates entities shows a high figure), and the fingerprint:
//! FNV-1a 64 of the outcome's `Debug` text (effects, globals, players,
//! stop and where, cost, rules, reliance), followed by the per-tick series
//! and the profile for the modes that make them (so outputs of the default
//! modes compare with files written before those were added). The corpus
//! is read only, never committed.

use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::debug::{Observer, observe};
use overrust_workshop::sim::scenario::SCENARIOS;
use overrust_workshop::sim::{
    Class, Config, Outcome, profile, simulate, simulate_on_change, simulate_unaccounted,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

/// A run: the outcome, and the text of anything else it makes (a profile).
type Run = fn(&Program, &Config) -> (Outcome, String);

struct Quiet;
impl Observer for Quiet {}

/// The counting modes, by name: `every-tick` ([`simulate`]), `on-change`
/// ([`simulate_on_change`]), `unaccounted` ([`simulate_unaccounted`]),
/// `profile` ([`profile`], its profile fingerprinted too), `series`
/// ([`simulate`] recording each tick's work) and `observed` (the
/// debugger's simulator, [`observe`], with an observer that never stops).
const MODES: [(&str, Run); 6] = [
    ("every-tick", |p, c| (simulate(p, c), String::new())),
    ("on-change", |p, c| {
        (simulate_on_change(p, c), String::new())
    }),
    ("unaccounted", |p, c| {
        (simulate_unaccounted(p, c), String::new())
    }),
    ("profile", |p, c| {
        let (o, pr) = profile(p, c);
        (o, format!("{pr:?}"))
    }),
    ("series", |p, c| {
        let mut c = c.clone();
        c.series = Some(Vec::new());
        (simulate(p, &c), String::new())
    }),
    ("observed", |p, c| {
        (observe(p, c, None, &mut Quiet).0, String::new())
    }),
];

fn env_num(name: &str, default: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Corpus programs in numeric order (`N.ow`; OverPy's second builds,
/// `N.w2.ow`, are left out).
fn programs(dir: &PathBuf) -> Vec<PathBuf> {
    let mut out: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter_map(|p| {
            let n = p.file_name()?.to_str()?.strip_suffix(".ow")?.parse().ok()?;
            Some((n, p))
        })
        .collect();
    out.sort();
    out.into_iter().map(|(_, p)| p).collect()
}

/// A previous output: (program, scenario, counting) to (ticks,
/// fingerprint), for runs that were simulated.
fn checked(path: &str) -> BTreeMap<String, (String, String)> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.get(4) == Some(&"parse error") {
                return None;
            }
            Some((f[..3].join("\t"), (f[3].to_string(), f.last()?.to_string())))
        })
        .collect()
}

/// The fingerprint of a run: FNV-1a 64 of its outcome's text.
fn fingerprint(o: &Outcome, extra: &str) -> String {
    let mut text = format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        o.effects, o.globals, o.players, o.stop, o.stopped_at, o.cost, o.rules, o.reliance
    );
    if !o.series.is_empty() {
        let _ = write!(text, "|{:?}", o.series);
    }
    if !extra.is_empty() {
        let _ = write!(text, "|{extra}");
    }
    format!("{:016x}", fnv(&text))
}

#[test]
#[ignore = "a measurement: run by hand with OVERRUST_SIMBENCH_DIR and OVERRUST_SIMBENCH_OUT"]
fn time_the_simulator_on_a_corpus() {
    let dir =
        PathBuf::from(std::env::var_os("OVERRUST_SIMBENCH_DIR").expect("OVERRUST_SIMBENCH_DIR"));
    let out =
        PathBuf::from(std::env::var_os("OVERRUST_SIMBENCH_OUT").expect("OVERRUST_SIMBENCH_OUT"));
    let ticks = env_num("OVERRUST_SIMBENCH_TICKS", 625);
    let reps = env_num("OVERRUST_SIMBENCH_REPS", 3).max(1);
    let check = std::env::var("OVERRUST_SIMBENCH_CHECK")
        .ok()
        .map(|p| checked(&p));
    let only: Option<Vec<String>> = std::env::var("OVERRUST_SIMBENCH_ONLY")
        .ok()
        .map(|v| v.split(',').map(str::to_string).collect());
    let names = std::env::var("OVERRUST_SIMBENCH_MODES")
        .unwrap_or_else(|_| "every-tick,on-change".to_string());
    let modes: Vec<(&str, Run)> = names
        .split(',')
        .map(|n| {
            *MODES
                .iter()
                .find(|m| m.0 == n.trim())
                .unwrap_or_else(|| panic!("unknown mode {n:?}"))
        })
        .collect();
    let mut s = String::from(
        "program\tscenario\tcounting\tticks\tended\tactions\tvalues\tchecks\tcondition_values\treevaluations\tarray_elements\tmicros\tns_per_value\tfingerprint\n",
    );
    let (mut total_ns, mut total_work, mut differ) = (0u128, 0u64, Vec::new());
    let (mut seen_programs, mut done) = (BTreeSet::new(), BTreeSet::new());
    for path in programs(&dir) {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        if only.as_ref().is_some_and(|o| !o.contains(&name)) {
            continue;
        }
        seen_programs.insert(name.clone());
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        let mut d = Diagnostics::new();
        let prog = parse_workshop(&text, 0, &mut d);
        if d.has_errors() {
            let _ = writeln!(s, "{name}\t-\t-\t{ticks}\tparse error\t\t\t\t\t\t\t\t\t");
            continue;
        }
        for sc in SCENARIOS {
            let cfg = sc.config(ticks);
            for &(counting, run) in &modes {
                let mut best = u128::MAX;
                let mut outcome = None;
                for _ in 0..reps {
                    let t = Instant::now();
                    let o = run(&prog, &cfg);
                    best = best.min(t.elapsed().as_nanos());
                    outcome = Some(o);
                }
                let (o, extra) = outcome.unwrap();
                let c = o.cost;
                // `values` includes the condition values.
                let work = c.actions + c.values;
                let print = fingerprint(&o, &extra);
                let ended = o
                    .stop
                    .as_ref()
                    .map_or("ran".to_string(), |st| format!("{st:?}").replace('\t', " "));
                let key = format!("{name}\t{}\t{counting}", sc.name);
                if let Some(m) = check.as_ref() {
                    match m.get(&key) {
                        Some((t, prev)) if *t == ticks.to_string() && *prev == print => {}
                        Some(_) => differ.push(key.clone()),
                        None => differ.push(format!("{key} (not in the check file)")),
                    }
                }
                done.insert(key.clone());
                total_ns += best;
                total_work += work;
                let per = if work > 0 {
                    best as f64 / work as f64
                } else {
                    0.0
                };
                let _ = writeln!(
                    s,
                    "{key}\t{ticks}\t{ended}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{per:.2}\t{print}",
                    c.actions,
                    c.values,
                    c.condition_checks,
                    c.condition_values,
                    c.work.get(Class::Reevaluation),
                    c.work.get(Class::ArrayElement),
                    best / 1000
                );
            }
        }
    }
    // Runs of the check file, for the programs and modes run here, that
    // this run did not make (a program that no longer parses, say).
    if let Some(m) = check.as_ref() {
        for key in m.keys() {
            let f: Vec<&str> = key.split('\t').collect();
            if seen_programs.contains(f[0])
                && modes.iter().any(|m| m.0 == f[2])
                && !done.contains(key)
            {
                differ.push(format!("{key} (not run)"));
            }
        }
    }
    std::fs::write(&out, s).unwrap();
    println!(
        "{}: {:.3} s simulated work {} ({:.2} ns a value)",
        out.display(),
        total_ns as f64 / 1e9,
        total_work,
        total_ns as f64 / total_work.max(1) as f64
    );
    assert!(
        differ.is_empty(),
        "outcomes differ from the check file: {differ:?}"
    );
}
