//! Debugging changes nothing: adversarial checks on many programs.
//!
//! * Debug info: random v0.3 programs compile to the same Workshop text
//!   and diagnostics with and without it, in every compile mode (the
//!   corpus test in `debug_info.rs` covers optimised and unoptimised).
//! * The observer: an observer that, before every action, evaluates the
//!   action's arguments (as the debugger's action view does), reads every
//!   variable and looks at the effects, must leave the run exactly as an
//!   unobserved run: every effect, variable, cost and stop. Run on the
//!   whole corpus, with player events and the scripted world, and on
//!   random programs.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::debug::{Control, Observer, Paused, observe};
use overrust_workshop::sim::{Config, simulate};
use std::path::{Path, PathBuf};

mod common;
#[allow(dead_code)]
mod v03;

/// Looks at everything it can before each action.
struct Nosy {
    actions: u64,
}

impl Observer for Nosy {
    fn action(&mut self, p: &mut Paused<'_, '_>) -> Control {
        self.actions += 1;
        let _ = p.current();
        let _ = p.action_name();
        let _ = p.event_values();
        let _ = p.effects().len();
        let prog = p.program();
        for i in 0..prog.global_names.len() {
            let _ = p.global(i as u16);
        }
        for pl in 0..p.players().len() {
            for i in 0..prog.player_names.len() {
                let _ = p.player_var(pl as u8, i as u16);
            }
        }
        Control::Go
    }
}

fn parse(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// The difference between an unobserved and an observed run, if any.
fn compare(prog: &Program, cfg: &Config) -> Option<String> {
    let plain = simulate(prog, cfg);
    let mut nosy = Nosy { actions: 0 };
    let (seen, _) = observe(prog, cfg, None, &mut nosy);
    let a = format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
        plain.effects, plain.globals, plain.players, plain.stop, plain.cost
    );
    let b = format!(
        "{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
        seen.effects, seen.globals, seen.players, seen.stop, seen.cost
    );
    if a == b {
        return None;
    }
    let first = a
        .lines()
        .zip(b.lines())
        .position(|(x, y)| x != y)
        .unwrap_or(0);
    Some(format!(
        "observed run differs (part {first}): {} vs {}",
        a.lines()
            .nth(first)
            .unwrap_or("")
            .chars()
            .take(300)
            .collect::<String>(),
        b.lines()
            .nth(first)
            .unwrap_or("")
            .chars()
            .take(300)
            .collect::<String>()
    ))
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
        (
            "seed 7",
            Config {
                seed: 7,
                event_period: 15,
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
fn observing_changes_no_run_of_the_corpus() {
    let mut bad = Vec::new();
    let mut runs = 0;
    for p in corpus() {
        let src = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let (c, _) = compile_str(&name, &src, Options::default());
        let Some(out) = c.output else { continue };
        let prog = parse(&out);
        for (label, cfg) in configs() {
            runs += 1;
            if let Some(d) = compare(&prog, &cfg) {
                bad.push(format!("{name} ({label}): {d}"));
            }
        }
    }
    eprintln!("{runs} runs compared");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn random_programs_debug_info_and_observer_change_nothing() {
    let programs: u64 = std::env::var("DEBUG_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(100);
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
            // The variable pool does not run in debug builds (its slots
            // would hide the names the debugger shows): there the output
            // differs by design, and tests/var_pool.rs checks that a debug
            // build is the build without the pool.
            if opts.experimental.var_pool {
                continue;
            }
            let plain = compile_str("p.ovr", text, opts).0;
            let debug = compile_str(
                "p.ovr",
                text,
                Options {
                    debug_info: true,
                    ..opts
                },
            )
            .0;
            let d1: Vec<String> = plain.diags.list.iter().map(|d| format!("{d:?}")).collect();
            let d2: Vec<String> = debug.diags.list.iter().map(|d| format!("{d:?}")).collect();
            if plain.output != debug.output || d1 != d2 {
                bad.push(format!(
                    "seed {seed} ({label}): debug info changed the output"
                ));
            }
            if label == "optimised"
                && let Some(out) = &plain.output
            {
                let prog = parse(out);
                for (cl, cfg) in configs() {
                    if let Some(d) = compare(&prog, &cfg) {
                        bad.push(format!("seed {seed} ({cl}): {d}"));
                    }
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
