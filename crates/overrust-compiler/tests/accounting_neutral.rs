//! Counting work changes nothing: the work classes and the on-change
//! condition model (v0.9, `sim/work.rs`, `sim/onchange.rs`) are accounting
//! only. On the corpus and on random programs, in several worlds, a run
//! with every count on is the run with them off: the same effects, final
//! variables, stop and generic work (actions, values, condition checks).
//! Profiling with the on-change model is profiling without it, and the
//! condition profile condition ordering takes (no accounting, only some
//! rules read) is the full profile's for the rules it reads.

use overrust_compiler::condorder::reorderable;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{
    ConditionModel, Config, Outcome, profile, profile_conditions, profile_model, profile_on_change,
    simulate, simulate_on_change, simulate_unaccounted,
};
use std::path::{Path, PathBuf};

mod common;
#[allow(dead_code)]
mod v03;

fn parse(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// What the program did, and the work every run counts.
fn behaviour(o: &Outcome) -> String {
    let c = &o.cost;
    format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
        o.effects
            .iter()
            .map(|e| (e.tick, e.describe()))
            .collect::<Vec<_>>(),
        o.globals,
        o.players,
        o.stop,
        (
            c.actions,
            c.values,
            c.condition_checks,
            c.condition_values,
            c.peak_actions,
            c.peak_values
        )
    )
}

fn first_difference(a: &str, b: &str) -> Option<String> {
    if a == b {
        return None;
    }
    let (i, (x, y)) = a
        .lines()
        .zip(b.lines())
        .enumerate()
        .find(|(_, (x, y))| x != y)
        .unwrap_or((0, ("", "")));
    let cut = |s: &str| s.chars().take(300).collect::<String>();
    Some(format!("part {i}: {} vs {}", cut(x), cut(y)))
}

fn compare(prog: &Program, cfg: &Config) -> Option<String> {
    let off = behaviour(&simulate_unaccounted(prog, cfg));
    let on = simulate_on_change(prog, cfg);
    if on.cost.on_change.is_none() {
        return Some("the on-change model was not counted".into());
    }
    first_difference(&off, &behaviour(&on))
        .or_else(|| first_difference(&off, &behaviour(&simulate(prog, cfg))))
        .or_else(|| {
            let (a, pa) = profile(prog, cfg);
            let (b, pb) = profile_on_change(prog, cfg);
            first_difference(&behaviour(&a), &behaviour(&b)).or_else(|| {
                (format!("{:?}", (pa.counts, pa.values, pa.conditions))
                    != format!("{:?}", (pb.counts, pb.values, pb.conditions)))
                .then(|| "the profiles differ".to_string())
            })
        })
        .or_else(|| conditions_only(prog, cfg))
}

/// `profile_conditions` against `profile_model`, under both on-change
/// models: the same run, and for the rules read the same condition
/// statistics and patterns. The rules read are those condition ordering
/// reads (`condorder::reorderable`: the others have one condition, or more
/// than 32, a random one, or are disabled), every rule, and every other
/// one.
fn conditions_only(prog: &Program, cfg: &Config) -> Option<String> {
    let n = prog.rules.len();
    let production: Vec<bool> = (0..n).map(|r| reorderable(prog, r)).collect();
    let reads = [
        production,
        vec![true; n],
        (0..n).map(|r| r % 2 == 0).collect(),
    ];
    for m in [ConditionModel::OnChange, ConditionModel::OnChangeStrict] {
        let (a, pa) = profile_model(prog, cfg, m);
        for (k, read) in reads.iter().enumerate() {
            let (b, pb) = profile_conditions(prog, cfg, m, read);
            if let Some(d) = first_difference(&behaviour(&a), &behaviour(&b)) {
                return Some(format!("condition profile ({m:?}, mask {k}): {d}"));
            }
            if pa.seconds != pb.seconds {
                return Some(format!(
                    "condition profile ({m:?}, mask {k}): the seconds differ"
                ));
            }
            for r in (0..n).filter(|&r| read[r]) {
                if pa.conditions.get(r) != pb.conditions.get(r)
                    || pa.patterns.get(r) != pb.patterns.get(r)
                {
                    return Some(format!(
                        "condition profile ({m:?}, mask {k}): rule {r} differs"
                    ));
                }
            }
        }
    }
    None
}

/// Checks the strict on-change model did not make: the condition
/// statistics' checks with every check made, less those under the model.
fn strict_skips(prog: &Program, cfg: &Config) -> u64 {
    let checks = |m| -> u64 {
        let (_, p) = profile_model(prog, cfg, m);
        p.conditions.iter().flatten().map(|c| c.checks).sum()
    };
    checks(ConditionModel::EveryTick) - checks(ConditionModel::OnChangeStrict)
}

fn configs() -> Vec<(&'static str, Config)> {
    vec![
        ("default", Config::default()),
        (
            "events",
            Config {
                event_period: 20,
                death_period: 120,
                ..Config::default()
            },
        ),
        (
            "scripted",
            Config {
                scripted: true,
                event_period: 30,
                ..Config::default()
            },
        ),
    ]
}

fn corpus() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in [
        "tests/cases",
        "tests/behaviour",
        "../../examples",
        "../../verify",
        "../../bench/modes/koth",
    ] {
        let Ok(rd) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        files.extend(
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "ovr")),
        );
    }
    files.sort();
    files
}

#[test]
fn counting_work_changes_no_run_of_the_corpus() {
    let mut bad = Vec::new();
    let mut runs = 0;
    let mut skips = 0;
    for p in corpus() {
        let src = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let (c, _) = compile_str(&name, &src, Options::default());
        let Some(out) = c.output else { continue };
        let prog = parse(&out);
        for (label, cfg) in configs() {
            runs += 1;
            skips += strict_skips(&prog, &cfg);
            if let Some(d) = compare(&prog, &cfg) {
                bad.push(format!("{name} ({label}): {d}"));
            }
        }
    }
    eprintln!("{runs} runs compared, {skips} checks the strict model did not make");
    assert!(runs > 20, "the corpus is missing");
    // Otherwise the condition profile's comparison would not reach the
    // checks it observes differently.
    assert!(skips > 0, "the strict model made every check");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn counting_work_changes_no_run_of_random_programs() {
    let programs: u64 = std::env::var("ACCOUNTING_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    // The first `programs` seeds that render, then each judged in parallel.
    let mut texts = Vec::new();
    let mut seed = 0;
    while (texts.len() as u64) < programs {
        seed += 1;
        let p = v03::generate::program(seed);
        if let Ok(Some(text)) = std::panic::catch_unwind(|| v03::render::render(&p)) {
            texts.push((seed, text));
        }
    }
    let judged = common::par_map(&texts, |(seed, text)| {
        let (seed, text) = (*seed, text.as_str());
        let mut bad = Vec::new();
        for (label, opts) in common::modes() {
            let Some(out) = compile_str("p.ovr", text, opts).0.output else {
                continue;
            };
            let prog = parse(&out);
            for (cl, cfg) in configs() {
                if let Some(d) = compare(&prog, &cfg) {
                    bad.push(format!("seed {seed} ({label}, {cl}): {d}"));
                }
            }
        }
        bad
    });
    let bad: Vec<String> = judged.into_iter().flatten().collect();
    assert!(
        bad.is_empty(),
        "{} differences:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// Within one tick, a rule's action changes the world's event state (a
/// player dies), a rule that is not read notes it at its check, another
/// action restores it (the player is resurrected), and then a rule that is
/// read is checked. Under the on-change models that rule is due: the state
/// changed since its previous check, though it is back as it was. The
/// condition profile must see the same as the full one, though it reads
/// only the last rule.
#[test]
fn an_event_state_changed_and_restored_between_checks_is_seen_by_a_rule_read() {
    let src = r#"variables { global: 0: phase 1: z 2: w }
rule("driver") { event { Ongoing - Global; } actions {
    Wait(0.016, Ignore Condition);
    Global.phase = 1 - Global.phase;
    Loop;
} }
rule("kill") { event { Ongoing - Global; } conditions { Global.phase == 1; } actions {
    Kill(Players In Slot(0, Team 1), Null);
} }
rule("unread") { event { Ongoing - Global; } conditions { Is Alive(Players In Slot(0, Team 1)) == True; } actions {
    Global.w += 1;
} }
rule("restore") { event { Ongoing - Global; } conditions { Global.phase == 1; } actions {
    Resurrect(Players In Slot(0, Team 1));
} }
rule("read") { event { Ongoing - Global; } conditions {
    Is Alive(Players In Slot(0, Team 1)) == True;
    Global.z == 1;
} actions {
    Global.w += 2;
} }
"#;
    let prog = parse(src);
    let read: Vec<bool> = (0..prog.rules.len())
        .map(|r| reorderable(&prog, r))
        .collect();
    assert_eq!(
        read,
        [false, false, false, false, true],
        "only the last rule is read"
    );
    let cfg = Config::default();
    for m in [ConditionModel::OnChange, ConditionModel::OnChangeStrict] {
        let (_, full) = profile_model(&prog, &cfg, m);
        let (_, cheap) = profile_conditions(&prog, &cfg, m, &read);
        let (_, every) = profile_model(&prog, &cfg, ConditionModel::EveryTick);
        // Not vacuous: the model skips some of the rule's checks, and makes
        // more than its first.
        let made = full.conditions[4][0].checks;
        assert!(
            made > 1 && made < every.conditions[4][0].checks,
            "{m:?}: {made}"
        );
        assert_eq!(full.conditions[4], cheap.conditions[4], "{m:?}");
        assert_eq!(full.patterns[4], cheap.patterns[4], "{m:?}");
    }
}
