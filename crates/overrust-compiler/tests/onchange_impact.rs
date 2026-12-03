//! What making the on-change condition model the default changes (S3):
//! the simulated work, and the decisions a profile drives. Ignored: it is
//! a measurement, run by hand.
//!
//! ```text
//! OVERRUST_CORPUS=C:/Projects/OverRust/bench/out/opy_diff \
//! OVERRUST_IMPACT_OUT=bench/out/onchange-impact.tsv \
//!   cargo test --release -p overrust-compiler --test onchange_impact -- --ignored --nocapture
//! ```
//!
//! Programs: the repository's `.ovr` files (as `accounting_neutral.rs`
//! finds them) and, when `OVERRUST_CORPUS` names a directory, its migrated
//! sources (`*.m.ovr`) and Workshop builds (`N.ow`). Each runs in the four
//! worlds of `sim::scenario::SCENARIOS` for `TICKS` ticks.
//!
//! Per program and world, a TSV row: condition checks and condition values
//! every tick, on change and on change (strict), and the actions and
//! values of the actions. Per program, whether `condition-order` would
//! reorder each rule under each model, and where the two disagree.
//!
//! Warnings: no W06xx check reads a condition model (W0602 and W0654 count
//! actions and values of actions; W0650 to W0653 are what a run did, and
//! the model never changes a run, `accounting_neutral.rs`). So the default
//! cannot change a warning; this measures the work and the decisions.

use overrust_compiler::condorder::suggestions;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::SCENARIOS;
use overrust_workshop::sim::{
    ConditionModel, Config, Profile, Stop, profile_model, simulate_on_change,
};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Ten simulated seconds.
const TICKS: u32 = 625;

fn parse(text: &str) -> Option<Program> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    (!d.has_errors()).then_some(p)
}

fn ovr_files(dir: &Path, pick: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(&pick))
        .collect();
    v.sort();
    v
}

/// `(source, program)` of every input that compiles or parses.
fn programs() -> Vec<(String, Program)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in [
        "tests/cases",
        "tests/behaviour",
        "../../examples",
        "../../verify",
        "../../bench/modes/koth",
    ] {
        files.extend(ovr_files(&root.join(dir), |n| n.ends_with(".ovr")));
    }
    let corpus = std::env::var_os("OVERRUST_CORPUS").map(PathBuf::from);
    if let Some(c) = &corpus {
        files.extend(ovr_files(c, |n| n.ends_with(".m.ovr")));
    }
    let mut out = Vec::new();
    for p in files {
        let src = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let (c, _) = compile_str(&name, &src, Options::default());
        if let Some(prog) = c.output.as_deref().and_then(parse) {
            out.push((name, prog));
        }
    }
    if let Some(c) = &corpus {
        let builds = ovr_files(c, |n| {
            n.strip_suffix(".ow")
                .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        });
        for p in builds {
            let text = std::fs::read_to_string(&p).unwrap();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if let Some(prog) = parse(&text) {
                out.push((name, prog));
            }
        }
    }
    out
}

/// Rules `condition-order` would reorder, as `rule:order`.
fn reorders(p: &Program, ps: &[Profile]) -> Vec<String> {
    suggestions(p, ps)
        .iter()
        .map(|r| format!("{}:{:?}", r.rule, r.order))
        .collect()
}

#[test]
#[ignore = "a measurement, run by hand"]
fn the_on_change_default_changes_work_and_decisions() {
    let mut tsv = String::from(
        "program\tworld\tchecks_every\tcvalues_every\tchecks_on\tcvalues_on\tchecks_strict\tcvalues_strict\tactions\tvalues\n",
    );
    let mut dec = String::from(
        "program\treorders_every\treorders_on\treorders_strict\tdiffer_on\tdiffer_strict\n",
    );
    let (mut every, mut on, mut strict, mut acts) = ([0u64; 2], [0u64; 2], [0u64; 2], [0u64; 2]);
    let (mut progs, mut with_conds, mut ordered_e, mut ordered_o, mut differ) = (0, 0, 0, 0, 0);
    let (mut rules_e, mut rules_o, mut rules_differ) = (0, 0, 0);
    let (mut ordered_s, mut rules_s, mut differ_s, mut rules_differ_s) = (0, 0, 0, 0);
    // Runs the tick budget stops, and the same runs with only the cap.
    let mut budget_stops = Vec::new();
    for (name, prog) in programs() {
        progs += 1;
        let mut pe = Vec::new();
        let mut po = Vec::new();
        let mut ps = Vec::new();
        for sc in SCENARIOS {
            let cfg = sc.config(TICKS);
            let o = simulate_on_change(&prog, &cfg);
            if let Some(Stop::WorkLimit { tick }) = o.stop {
                let cap = simulate_on_change(
                    &prog,
                    &Config {
                        tick_budget: None,
                        ..cfg.clone()
                    },
                );
                budget_stops.push(format!(
                    "{name} {}: budget at tick {tick}; cap only: {:?}",
                    sc.name, cap.stop
                ));
            }
            let c = &o.cost;
            let oc = c.on_change.unwrap_or_default();
            let os = c.on_change_strict.unwrap_or_default();
            writeln!(
                tsv,
                "{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                sc.name,
                c.condition_checks,
                c.condition_values,
                oc.checks,
                oc.values,
                os.checks,
                os.values,
                c.actions,
                c.values
            )
            .unwrap();
            every[0] += c.condition_checks;
            every[1] += c.condition_values;
            on[0] += oc.checks;
            on[1] += oc.values;
            strict[0] += os.checks;
            strict[1] += os.values;
            acts[0] += c.actions;
            acts[1] += c.values;
            pe.push(profile_model(&prog, &cfg, ConditionModel::EveryTick).1);
            po.push(profile_model(&prog, &cfg, ConditionModel::OnChange).1);
            ps.push(profile_model(&prog, &cfg, ConditionModel::OnChangeStrict).1);
        }
        if prog.rules.iter().any(|r| r.conditions.len() >= 2) {
            with_conds += 1;
        }
        let (re, ro) = (reorders(&prog, &pe), reorders(&prog, &po));
        ordered_e += usize::from(!re.is_empty());
        ordered_o += usize::from(!ro.is_empty());
        rules_e += re.len();
        rules_o += ro.len();
        let rs = reorders(&prog, &ps);
        ordered_s += usize::from(!rs.is_empty());
        rules_s += rs.len();
        let apart = |a: &[String], b: &[String]| {
            a.iter().filter(|r| !b.contains(r)).count()
                + b.iter().filter(|r| !a.contains(r)).count()
        };
        let (d_on, d_strict) = (apart(&re, &ro), apart(&re, &rs));
        rules_differ += d_on;
        differ += usize::from(d_on > 0);
        rules_differ_s += d_strict;
        differ_s += usize::from(d_strict > 0);
        writeln!(
            dec,
            "{name}\t{}\t{}\t{}\t{d_on}\t{d_strict}",
            re.join(" "),
            ro.join(" "),
            rs.join(" ")
        )
        .unwrap();
    }
    let pct = |a: u64, b: u64| 100.0 * a as f64 / b.max(1) as f64;
    // Work units as `overrust cost` ranks them: an action or a check 1, a
    // value 0.25.
    let units =
        |cond: [u64; 2]| acts[0] as f64 + cond[0] as f64 + 0.25 * (acts[1] + cond[1]) as f64;
    let summary = format!(
        "programs {progs} (with a rule of 2+ conditions: {with_conds}), worlds {}, {TICKS} ticks each\n\
         condition checks: every tick {}, on change {} ({:.1}%), strict {} ({:.1}%)\n\
         condition values: every tick {}, on change {} ({:.1}%), strict {} ({:.1}%)\n\
         actions {}, action values {}\n\
         work units: every tick {:.0}, on change {:.0} ({:.1}%), strict {:.0} ({:.1}%)\n\
         condition share of the work: every tick {:.1}%, on change {:.1}%\n\
         condition-order: programs reordered every tick {ordered_e}, on change {ordered_o}, strict {ordered_s}; \
         rules {rules_e}, {rules_o} and {rules_s}; programs whose decision differs from every tick: \
         on change {differ} ({rules_differ} rules), strict {differ_s} ({rules_differ_s} rules)\n",
        SCENARIOS.len(),
        every[0],
        on[0],
        pct(on[0], every[0]),
        strict[0],
        pct(strict[0], every[0]),
        every[1],
        on[1],
        pct(on[1], every[1]),
        strict[1],
        pct(strict[1], every[1]),
        acts[0],
        acts[1],
        units(every),
        units(on),
        100.0 * units(on) / units(every).max(1.0),
        units(strict),
        100.0 * units(strict) / units(every).max(1.0),
        100.0 * (every[0] as f64 + 0.25 * every[1] as f64) / units(every).max(1.0),
        100.0 * (on[0] as f64 + 0.25 * on[1] as f64) / units(on).max(1.0),
    );
    let summary = format!(
        "{summary}runs the provisional tick budget stopped: {}\n{}",
        budget_stops.len(),
        budget_stops.join("\n")
    );
    println!("{summary}");
    if let Some(out) = std::env::var_os("OVERRUST_IMPACT_OUT").map(PathBuf::from) {
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(&out, &tsv).unwrap();
        std::fs::write(out.with_extension("decisions.tsv"), &dec).unwrap();
        std::fs::write(out.with_extension("summary.txt"), &summary).unwrap();
    }
}
