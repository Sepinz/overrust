//! Performance regression test: the elements and simulated work of
//! reference programs under each goal must not get worse.
//!
//! `tests/perf/baseline.txt` records, per program and goal, the element
//! count and the simulated work per second in two scenarios: actions,
//! values in actions, condition checks and values in conditions (every
//! tick, and under the on-change model as `on_change.*`), and each
//! surcharge class of `sim/work.rs` (custom_string, raycast, ...). A change
//! that makes any figure worse fails here; one that makes figures better
//! asks for the baseline to be updated (`BLESS=1`), so every gain is
//! recorded in the history. The figures are deterministic: the simulator
//! has no hidden randomness.

use overrust_compiler::goal::Goal;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::count::count;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::by_name;
use overrust_workshop::sim::simulate_on_change;
use overrust_workshop::sim::work::CLASSES;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

/// Programs, relative to the repository root, and whether to simulate them.
const PROGRAMS: &[(&str, bool)] = &[
    ("bench/modes/koth/koth.ovr", true),
    ("verify/verify.ovr", true),
    ("crates/overrust-compiler/tests/cases/tour.ovr", true),
    ("crates/overrust-compiler/tests/cases/features.ovr", true),
    ("crates/overrust-compiler/tests/behaviour/checks.ovr", true),
    (BIG, false),
];

/// A 1,500-rule program, built here so a fresh checkout needs no generated
/// files. The name keeps the baseline's `big` rows.
const BIG: &str = "bench/gen/big.ovr";

fn big_program() -> String {
    let mut s = String::from(
        "global score: Number = 0;\nplayer kills: Number = 0;\nglobal arr: Array<Number> = [];\n",
    );
    for k in 0..1500 {
        if k > 0 {
            s.push('\n');
        }
        let _ = write!(
            s,
            "rule \"R{k}\" on each_player(team: All, player: All) when kills > {c} && score < {k} {{\n    \
             let a = kills * {m} + score;\n    \
             if a > {k} {{\n        \
             score += a;\n        \
             small_message(event_player(), format!(\"R{k}: {{}}\", a));\n    \
             }} else {{\n        \
             kills = max(kills - 1, 0);\n    \
             }}\n    \
             for j in 0..3 {{ arr.push(j + a); }}\n    \
             wait(0.1);\n}}",
            c = k % 7,
            m = k % 5 + 1,
        );
    }
    s
}

const GOALS: &[(&str, Goal)] = &[
    ("size", Goal::Size),
    ("balanced", Goal::Balanced),
    ("speed", Goal::Speed),
];

const SCENARIOS: &[&str] = &["skirmish", "full"];

/// Simulated seconds per scenario.
const TICKS: u32 = 313;

/// Allowed relative growth of a work figure (rounding of the printout).
const TOLERANCE: f64 = 1e-3;

fn measure() -> BTreeMap<String, f64> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = BTreeMap::new();
    for &(file, sim) in PROGRAMS {
        let src = if file == BIG {
            big_program()
        } else {
            std::fs::read_to_string(root.join(file)).expect(file)
        };
        let short = Path::new(file)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for &(gname, goal) in GOALS {
            // Const-tables is a default under `size` on branch
            // p2/ct-size-default, pending in-game load results: it saves
            // elements and costs a little setup work. This baseline keeps
            // the figures without it (the d2dd90d figures); with it, bless.
            let opts = Options {
                goal,
                passes: Passes::default().without("const-tables"),
                ..Options::default()
            };
            let (c, _) = compile_str(file, &src, opts);
            let Some(text) = c.output else {
                // Over the element limit: still measured, from the program.
                continue;
            };
            let mut d = Diagnostics::new();
            let p = parse_workshop(&text, 0, &mut d);
            assert!(!d.has_errors(), "{file}: {:?}", d.list);
            let key = |m: &str| format!("{short} {gname} {m}");
            out.insert(key("elements"), count(&p).elements as f64);
            if !sim {
                continue;
            }
            for sc in SCENARIOS {
                let cfg = by_name(sc).expect("scenario").config(TICKS);
                let o = simulate_on_change(&p, &cfg);
                let secs = f64::from(TICKS) * overrust_workshop::sim::TICK;
                let c = o.cost;
                let r = |n: u64| (n as f64 / secs * 10.0).round() / 10.0;
                out.insert(key(&format!("{sc}.actions")), r(c.actions));
                out.insert(
                    key(&format!("{sc}.values")),
                    r(c.values - c.condition_values),
                );
                out.insert(
                    key(&format!("{sc}.condition_values")),
                    r(c.condition_values),
                );
                out.insert(
                    key(&format!("{sc}.condition_checks")),
                    r(c.condition_checks),
                );
                let oc = c.on_change.expect("counted");
                out.insert(
                    key(&format!("{sc}.on_change.condition_checks")),
                    r(oc.checks),
                );
                out.insert(
                    key(&format!("{sc}.on_change.condition_values")),
                    r(oc.values),
                );
                for class in CLASSES.into_iter().filter(|k| !k.is_generic()) {
                    out.insert(key(&format!("{sc}.{}", class.name())), r(c.work.get(class)));
                }
            }
        }
    }
    out
}

fn render(m: &BTreeMap<String, f64>) -> String {
    let mut s = String::from(
        "# Elements and simulated work per second of reference programs, per goal.\n\
         # Written by `BLESS=1 cargo test --release -p overrust-compiler --test perf_baseline`.\n",
    );
    for (k, v) in m {
        let _ = writeln!(s, "{k} = {v}");
    }
    s
}

fn parse(text: &str) -> BTreeMap<String, f64> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let (k, v) = l.split_once(" = ")?;
            Some((k.to_string(), v.trim().parse().ok()?))
        })
        .collect()
}

#[test]
fn elements_and_work_do_not_regress() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/perf/baseline.txt");
    let now = measure();
    if std::env::var_os("BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, render(&now)).unwrap();
        return;
    }
    let base = parse(&std::fs::read_to_string(&path).expect("baseline (run with BLESS=1)"));
    let mut worse = Vec::new();
    let mut better = Vec::new();
    for (k, &v) in &now {
        let Some(&b) = base.get(k) else {
            worse.push(format!("{k}: new figure {v}; bless to record it"));
            continue;
        };
        if v > b * (1.0 + TOLERANCE) + 1e-9 {
            worse.push(format!("{k}: {b} -> {v}"));
        } else if v < b * (1.0 - TOLERANCE) - 1e-9 {
            better.push(format!("{k}: {b} -> {v}"));
        }
    }
    for k in base.keys().filter(|k| !now.contains_key(*k)) {
        worse.push(format!("{k}: no longer measured"));
    }
    assert!(
        worse.is_empty(),
        "worse than the baseline:\n  {}",
        worse.join("\n  ")
    );
    assert!(
        better.is_empty(),
        "better than the baseline; record it with BLESS=1:\n  {}",
        better.join("\n  ")
    );
}
