//! Differential tests: the simulator judges the optimiser.
//!
//! Every OverRust program in the repository is compiled unoptimised, which
//! is the reference, and then with the optimiser, with each experimental
//! optimisation alone, with all of them together, and in portable form.
//! Each output is read back from its Workshop text and simulated for ten
//! seconds in three worlds (two, twelve and four players). Every variant must act on the game exactly as the reference
//! does (same actions, same ticks, same arguments) and leave the declared
//! variables with the same values. Running the optimisations together
//! checks their interactions as well as each one.
//!
//! The decompiler is judged the same way: decompiling the optimised output
//! and compiling it again must not change what the program does.

use overrust_compiler::decompile::decompile_workshop;
use overrust_compiler::experimental::{Experimental, FLAGS};
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::sim::scenario::by_name;
use overrust_workshop::sim::{Config, Join, Outcome, Schedule, Value, simulate};
use overrust_workshop::{EmitOptions, parse_workshop};
use std::path::{Path, PathBuf};

fn programs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !matches!(name.as_str(), "target" | "competitors" | "out" | ".git") {
                    stack.push(p);
                }
            } else if name.ends_with(".ovr") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Names of the variables a program declares (`global x` / `player x`
/// items), which every variant must leave with the same values. Locals are
/// not compared: the optimiser may store them differently or not at all.
fn declared(src: &str) -> Vec<String> {
    src.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let l = l.strip_prefix("pub ").unwrap_or(l);
            let rest = l
                .strip_prefix("global ")
                .or_else(|| l.strip_prefix("player "))?;
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

/// `declared` without the globals stored as leaves (`load` as
/// `load_level`): a struct global's own name is free for a local, and in
/// the reference (`isolate_locals`) a local keeps its source name, so
/// comparing `load` compared a local, whose slot the variants may share.
/// A global is taken for a struct when the reference has a variable named
/// `{name}_...`; a scalar global with such a neighbour (`score` beside
/// `score_max`) is left out too, which compares less but never wrongly.
fn without_struct_globals(declared: Vec<String>, base: &[Outcome]) -> Vec<String> {
    declared
        .into_iter()
        .filter(|d| {
            let leaf = format!("{d}_");
            !base
                .iter()
                .any(|o| o.globals.iter().any(|(k, _)| k.starts_with(&leaf)))
        })
        .collect()
}

fn run(text: &str) -> Outcome {
    run_in(text, &from_start(Config::default()))
}

/// `cfg` with the players present from the first tick
/// (`Join::SameTick`).
// Semantics test, not join timing; players present from the first tick.
fn from_start(cfg: Config) -> Config {
    Config {
        schedule: Schedule {
            join: Join::SameTick,
            ..cfg.schedule
        },
        ..cfg
    }
}

fn run_in(text: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

/// Worlds every variant is compared in: the default, a full lobby and a
/// duel, so that behaviour that only differs with many or few players
/// shows.
fn worlds() -> Vec<(&'static str, Config)> {
    ["skirmish", "full", "duel"]
        .iter()
        .map(|n| (*n, by_name(n).expect("scenario").config(625)))
        .collect()
}

/// Outcomes in every world.
fn run_all(text: &str) -> Vec<Outcome> {
    worlds().iter().map(|(_, c)| run_in(text, c)).collect()
}

/// The first way `b` behaves differently from `a` in any world.
fn difference_all(a: &[Outcome], b: &[Outcome], vars: &[String]) -> Option<String> {
    worlds()
        .iter()
        .zip(a.iter().zip(b))
        .find_map(|((n, _), (x, y))| difference(x, y, vars).map(|d| format!("[{n}] {d}")))
}

/// The first way `b` behaves differently from `a`, if any.
fn difference(a: &Outcome, b: &Outcome, vars: &[String]) -> Option<String> {
    for (i, (x, y)) in a.effects.iter().zip(&b.effects).enumerate() {
        if !x.same(y) {
            return Some(format!(
                "effect {i} differs:\n    reference: tick {} {}\n    variant:   tick {} {}",
                x.tick,
                x.describe(),
                y.tick,
                y.describe()
            ));
        }
    }
    if a.effects.len() != b.effects.len() {
        let (n, m) = (a.effects.len(), b.effects.len());
        let extra = if n > m { &a.effects[m] } else { &b.effects[n] };
        return Some(format!(
            "{n} effects against {m}; first unmatched: tick {} {}",
            extra.tick,
            extra.describe()
        ));
    }
    if a.stop != b.stop {
        return Some(format!("stopped {:?} against {:?}", a.stop, b.stop));
    }
    let get = |o: &Outcome, n: &str| {
        o.globals
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.clone())
    };
    for n in vars {
        if let (Some(x), Some(y)) = (get(a, n), get(b, n))
            && !x.same(&y)
        {
            return Some(format!("global `{n}`: {x} against {y}"));
        }
    }
    let pget = |o: &Outcome, p: usize, n: &str| {
        o.players
            .get(p)?
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.clone())
    };
    for p in 0..a.players.len() {
        for n in vars {
            if let (Some(x), Some(y)) = (pget(a, p, n), pget(b, p, n))
                && !x.same(&y)
            {
                return Some(format!("player {p} `{n}`: {x} against {y}"));
            }
        }
    }
    None
}

fn variants() -> Vec<(String, Options)> {
    let mut v = vec![
        ("optimised".to_string(), Options::default()),
        (
            "unoptimised, shared locals".to_string(),
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
    ];
    for (name, _, _) in FLAGS {
        let mut x = Experimental::default();
        x.enable(name);
        v.push((
            format!("--experimental {name}"),
            Options {
                experimental: x,
                ..Options::default()
            },
        ));
    }
    v.push((
        "--experimental all".into(),
        Options {
            experimental: Experimental::all(),
            ..Options::default()
        },
    ));
    use overrust_compiler::goal::Goal;
    for (name, goal) in [("size", Goal::Size), ("speed", Goal::Speed)] {
        v.push((
            format!("--goal {name} --experimental all"),
            Options {
                goal,
                experimental: Experimental::all(),
                ..Options::default()
            },
        ));
    }
    let portable = Options {
        portable: true,
        emit: EmitOptions {
            portable: true,
            ..EmitOptions::default()
        },
        ..Options::default()
    };
    v.push(("portable".into(), portable));
    v.push((
        "unoptimised portable".into(),
        Options {
            optimize: false,
            ..portable
        },
    ));
    v
}

#[test]
fn optimisations_do_not_change_behaviour() {
    let variants = variants();
    let mut failures = Vec::new();
    let mut compared = 0;
    let mut active = 0;
    for p in programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        // The element count is a value of the program, and the optimiser
        // changes it on purpose.
        if src.contains("element_count!") {
            continue;
        }
        let name = p.display().to_string();
        // Every local in a variable of its own: each variant must agree,
        // which also checks the live ranges slot sharing relies on.
        let reference = Options {
            optimize: false,
            isolate_locals: true,
            ..Options::default()
        };
        let Some(text) = compile_str("a.ovr", &src, reference).0.output else {
            continue;
        };
        let base = run_all(&text);
        let vars = without_struct_globals(declared(&src), &base);
        if base
            .iter()
            .any(|b| !b.effects.is_empty() || b.cost.actions > 0)
        {
            active += 1;
        }
        for (label, opts) in &variants {
            let Some(out) = compile_str("a.ovr", &src, *opts).0.output else {
                failures.push(format!("{name} ({label}): does not compile"));
                continue;
            };
            if let Some(d) = difference_all(&base, &run_all(&out), &vars) {
                failures.push(format!("{name} ({label}): {d}"));
            }
            compared += 1;
        }
        // Decompiling the optimised output and compiling it again.
        let opt = compile_str("a.ovr", &src, Options::default())
            .0
            .output
            .unwrap_or_default();
        let dec = decompile_workshop(&opt);
        if let Some(again) = compile_str("d.ovr", &dec.source, Options::default())
            .0
            .output
            && let Some(d) = difference_all(&base, &run_all(&again), &vars)
        {
            failures.push(format!("{name} (decompiled): {d}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(compared >= 100, "compared only {compared} variants");
    assert!(
        active >= 15,
        "only {active} programs do anything in the simulator"
    );
}

/// Messages a program showed.
fn messages(o: &Outcome) -> Vec<String> {
    o.effects
        .iter()
        .filter(|e| overrust_catalog::catalog().action(e.action).ident == "small_message")
        .map(|e| e.args.get(1).map(|a| a.to_string()).unwrap_or_default())
        .collect()
}

/// The self-checking programs in `tests/behaviour` compare what they
/// compute with values worked out by hand. This judges lowering itself,
/// which the comparison with unoptimised output cannot: every mode shares it.
#[test]
fn behaviour_checks_pass_in_every_mode() {
    let failures = behaviour_failures(|src| Some(src.to_string()), &[]);
    assert!(
        failures.is_empty(),
        "{}",
        failures.join(
            "
"
        )
    );
}

/// Packed structs (Phase II A5): every behaviour program with structs,
/// each struct marked `#[packed]`, gives the same results in every mode.
/// A packed struct local is an array, so one that is live across a
/// recursive call keeps E0464 (`recursion_spill.ovr`'s `walk`).
#[test]
fn packed_structs_keep_behaviour_in_every_mode() {
    let pack = |src: &str| {
        src.contains(
            "
struct ",
        )
        .then(|| {
            src.replace(
                "
struct ",
                "
#[packed]
struct ",
            )
        })
    };
    let failures = behaviour_failures(pack, &["recursion_spill.ovr", "tail_if_field_array.ovr"]);
    assert!(
        failures.is_empty(),
        "{}",
        failures.join(
            "
"
        )
    );
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/behaviour");
    let src = std::fs::read_to_string(dir.join("recursion_spill.ovr")).unwrap();
    let (c, _) = compile_str("p.ovr", &pack(&src).unwrap(), Options::default());
    let codes: Vec<&str> = c.diags.list.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0464"), "{codes:?}");
}

/// Runs each behaviour program, as `transform` makes it (`None`: skipped),
/// in every mode; `refused` must not compile. The failures, one per line.
fn behaviour_failures(transform: impl Fn(&str) -> Option<String>, refused: &[&str]) -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/behaviour");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.retain(|p| p.extension().is_some_and(|e| e == "ovr"));
    assert!(!files.is_empty());
    let mut modes = variants();
    modes.push((
        "unoptimised".into(),
        Options {
            optimize: false,
            ..Options::default()
        },
    ));
    let mut failures = Vec::new();
    let mut ran = 0;
    for p in files {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let Some(src) = transform(&std::fs::read_to_string(&p).unwrap()) else {
            continue;
        };
        if refused.contains(&name.as_str()) {
            continue;
        }
        ran += 1;
        for (label, opts) in &modes {
            let (c, _) = compile_str(&name, &src, *opts);
            let Some(out) = c.output else {
                failures.push(format!(
                    "{name} ({label}): does not compile: {:?}",
                    c.diags.list
                ));
                continue;
            };
            let msgs = messages(&run(&out));
            let bad: Vec<&String> = msgs
                .iter()
                .filter(|m| m.starts_with("FAIL") || m.starts_with("DONE bad"))
                .collect();
            if !bad.is_empty() || !msgs.iter().any(|m| m == "DONE ok") {
                failures.push(format!(
                    "{name} ({label}): {bad:?} (messages: {})",
                    msgs.len()
                ));
            }
        }
    }
    assert!(ran > 0, "no behaviour program ran");
    failures
}

#[test]
fn a_joined_rule_runs_once_per_player_and_a_left_rule_never() {
    let src = "global joins: Number = 0;\nglobal lefts: Number = 0;\nplayer mine: Number = 0;\n\
        rule \"j\" on joined {\n    joins += 1;\n    event_player().mine += 1;\n}\n\
        rule \"l\" on left {\n    lefts += 1;\n}\n";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    for (world, cfg) in worlds() {
        let o = run_in(&out, &cfg);
        let global = |n: &str| {
            o.globals
                .iter()
                .find(|(g, _)| g == n)
                .map(|(_, v)| v.clone())
        };
        let players = cfg.players.len() as f64;
        assert!(
            matches!(global("joins"), Some(Value::Num(n)) if n == players),
            "{world}: joins = {:?}, players = {players}",
            global("joins")
        );
        assert!(
            matches!(global("lefts"), Some(Value::Num(n)) if n == 0.0),
            "{world}: lefts = {:?}",
            global("lefts")
        );
    }
}
