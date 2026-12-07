//! Compiling a program for debugging: the build the debugger runs, its
//! map, and the world it runs in.
//!
//! The build is the one `compile` makes, with the same options, plus the
//! debug information (which changes nothing in the output: see the test
//! `debug_info_changes_no_output`). A test is built as `overrust test`
//! builds it, and runs in the same world.

use crate::engine::Launch;
use crate::map::DebugMap;
use overrust_compiler::lower::{TEST_RULE, TestInfo};
use overrust_compiler::{Compilation, FileLoader, Options, compile};
use overrust_syntax::diag::{RenderOptions, render};
use overrust_syntax::{Diagnostics, Severity, SourceMap};
use overrust_workshop::Program;
use overrust_workshop::sim::{Config, SimPlayer, TICK};
use std::sync::Arc;

/// Players in a test's match unless it says otherwise: two in each team.
pub const DEFAULT_PLAYERS: u8 = overrust_compiler::lower::DEFAULT_TEST_PLAYERS;
/// Seed of a test that names none.
pub const DEFAULT_SEED: u64 = 0x5eed;

/// What to debug.
#[derive(Clone, Debug, Default)]
pub struct Target {
    /// Run this `#[test]` (by name) in the test world, until it ends.
    pub test: Option<String>,
    /// Seconds of game to run (default 60; a test's own limit wins).
    pub seconds: Option<f64>,
    pub seed: Option<u64>,
    pub stop_on_entry: bool,
    /// Compiler options (as `compile` takes them).
    pub optimize: bool,
}

/// A program ready to debug.
pub struct Prepared {
    pub launch: Launch,
    /// The compiled Workshop text (as `compile` writes it).
    pub output: String,
    /// Warnings of the build, rendered.
    pub warnings: Vec<String>,
}

/// The world a test runs in: its players, seed and time limit, and no
/// events but those the program's actions cause (unless it asks for
/// random ones). `overrust test` runs tests in the same world.
pub fn test_world(t: &TestInfo, seconds: f64, seed: Option<u64>) -> Config {
    let n = t.players.unwrap_or(DEFAULT_PLAYERS);
    // Alternate teams: Team 1 slot 0, Team 2 slot 0, Team 1 slot 1, ...
    let players = (0..n)
        .map(|k| {
            let (team, slot) = (1 + k % 2, k / 2);
            SimPlayer {
                slot,
                team,
                hero: u16::from(k),
                alive: true,
                health: 200.0,
                max_health: 200.0,
                position: [
                    10.0 * f64::from(team) + 3.0 * f64::from(slot),
                    0.0,
                    5.0 * f64::from(slot) - 7.0,
                ],
            }
        })
        .collect();
    let seconds = t.seconds.unwrap_or(seconds);
    let events = t.events.unwrap_or(0);
    Config {
        ticks: ticks(seconds),
        players,
        seed: seed.or(t.seed).unwrap_or(DEFAULT_SEED),
        event_period: events,
        rare_event_period: events,
        death_period: 0,
        scripted: true,
        ..Config::default()
    }
}

fn ticks(seconds: f64) -> u32 {
    (seconds / TICK).round().clamp(1.0, 1e7) as u32
}

/// Is this Workshop text (rather than OverRust): by extension, else by
/// how it opens.
pub fn is_workshop(path: &str, text: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if ["ow", "txt", "workshop"].contains(&ext.as_str()) {
        return true;
    }
    if ext == "ovr" {
        return false;
    }
    let t = text.trim_start_matches('\u{feff}').trim_start();
    [
        "settings",
        "variables",
        "subroutines",
        "rule",
        "disabled rule",
    ]
    .iter()
    .any(|w| t.starts_with(w))
}

/// Compiles (or reads) a program for debugging.
pub fn prepare(
    path: &str,
    text: String,
    loader: &dyn FileLoader,
    target: &Target,
) -> Result<Prepared, String> {
    if is_workshop(path, &text) {
        return workshop(path, text, target);
    }
    let seconds = target.seconds.unwrap_or(60.0);
    let mut sm = SourceMap::new();
    let root = sm.add(path.to_string(), text);
    let opts = |test| Options {
        optimize: target.optimize,
        debug_info: true,
        test,
        ..Options::default()
    };
    let (c, cfg, until_name) = match &target.test {
        None => {
            let c = compile(&mut sm, root, loader, opts(None));
            let cfg = Config {
                ticks: ticks(seconds),
                seed: target.seed.unwrap_or(Config::default().seed),
                ..Config::default()
            };
            (c, cfg, None)
        }
        Some(name) => {
            // The tests are known after a first build.
            let first = compile(&mut sm, root, loader, opts(None));
            failed(&first, &sm)?;
            let Some(i) = first.tests.iter().position(|t| t.name == *name) else {
                let names: Vec<&str> = first.tests.iter().map(|t| t.name.as_str()).collect();
                return Err(if names.is_empty() {
                    "the program has no tests".to_string()
                } else {
                    format!("no test `{name}`: the tests are {}", names.join(", "))
                });
            };
            let info = first.tests[i].clone();
            let mut sm2 = SourceMap::new();
            let root2 = sm2.add(path.to_string(), sm.file(root).text.clone());
            sm = sm2;
            let c = compile(&mut sm, root2, loader, opts(Some(i)));
            let cfg = test_world(&info, seconds, target.seed);
            (c, cfg, Some(format!("{TEST_RULE}{name}")))
        }
    };
    failed(&c, &sm)?;
    let output = c.output.clone().unwrap_or_default();
    let prog = read_back(&output)?;
    let until = match until_name {
        Some(n) => Some(
            prog.rules
                .iter()
                .rposition(|r| r.name == n)
                .ok_or("the test's rule is missing from the output")?,
        ),
        None => None,
    };
    let map = DebugMap::new(&c, &sm, &prog);
    let warnings = c
        .diags
        .list
        .iter()
        .filter(|d| d.severity != Severity::Error)
        .map(|d| render(d, &sm, RenderOptions { color: false }))
        .collect();
    Ok(Prepared {
        launch: Launch {
            map: Arc::new(map),
            prog: Arc::new(prog),
            cfg,
            until,
            stop_on_entry: target.stop_on_entry,
        },
        output,
        warnings,
    })
}

fn workshop(path: &str, text: String, target: &Target) -> Result<Prepared, String> {
    if target.test.is_some() {
        return Err("tests are written in OverRust: Workshop text has none".into());
    }
    let prog = read_back(&text)?;
    let map = DebugMap::workshop(path, &text, &prog);
    let cfg = Config {
        ticks: ticks(target.seconds.unwrap_or(60.0)),
        seed: target.seed.unwrap_or(Config::default().seed),
        ..Config::default()
    };
    Ok(Prepared {
        launch: Launch {
            map: Arc::new(map),
            prog: Arc::new(prog),
            cfg,
            until: None,
            stop_on_entry: target.stop_on_entry,
        },
        output: text,
        warnings: Vec::new(),
    })
}

fn read_back(text: &str) -> Result<Program, String> {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        let first = d
            .list
            .iter()
            .find(|x| x.severity == Severity::Error)
            .map(|x| x.message.clone())
            .unwrap_or_default();
        return Err(format!("the Workshop text could not be read: {first}"));
    }
    Ok(p)
}

fn failed(c: &Compilation, sm: &SourceMap) -> Result<(), String> {
    if c.output.is_some() {
        return Ok(());
    }
    let errs: Vec<String> = c
        .diags
        .list
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| render(d, sm, RenderOptions { color: false }))
        .collect();
    Err(if errs.is_empty() {
        "the program does not compile".into()
    } else {
        errs.join("\n")
    })
}
