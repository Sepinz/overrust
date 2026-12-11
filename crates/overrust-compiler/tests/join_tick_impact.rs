//! Which programs' outcomes depend on the tick the players join in
//! (`sched.join-tick`): the game runs the global rules' first pass with no
//! player present (`s1-init-order`), and the players join 49 to 84 ticks
//! later, a different tick each run (`evidence/join-tick-2026-12-07`).
//! Ignored: it is a measurement, run by hand.
//!
//! ```text
//! OVERRUST_CORPUS=C:/Projects/OverRust/bench/out/opy_diff \
//! OVERRUST_JOIN_OUT=bench/out/join-tick.tsv \
//!   cargo test --release -p overrust-compiler --test join_tick_impact -- --ignored --nocapture
//! ```
//!
//! Programs: as `onchange_impact.rs`. Each runs in the four worlds of
//! `sim::scenario::SCENARIOS` for `TICKS` ticks, once with the players
//! joining at the simulator's delay (`Join::After(JOIN_DELAY_TICKS)`) and
//! once a tick later. Per program and world, a TSV row:
//!
//! * `same`: nothing differs;
//! * `shifted`: the same actions with the same arguments, in the same
//!   order, and the same end state, but some at other ticks;
//! * `differs`: the actions, their order or the end state differ;
//!
//! and whether the first run recorded `sched.join-tick`, so the reliance's
//! reach can be read against what actually depends on the choice.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::SCENARIOS;
use overrust_workshop::sim::{Config, JOIN_DELAY_TICKS, Join, Outcome, Schedule, simulate};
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

/// What a run did, with or without the ticks of its actions.
fn trace(o: &Outcome, ticks: bool) -> String {
    let mut s = String::new();
    for e in &o.effects {
        if ticks {
            write!(s, "{} ", e.tick).unwrap();
        }
        writeln!(s, "{}", e.describe()).unwrap();
    }
    writeln!(s, "{:?} {:?} {:?}", o.globals, o.players, o.stop).unwrap();
    s
}

#[test]
#[ignore = "a measurement, run by hand"]
fn which_outcomes_depend_on_the_join_tick() {
    let mut tsv = String::from("program\tworld\tverdict\trelies_join_tick\n");
    let (mut runs, mut same, mut shifted, mut differs) = (0, 0, 0, 0);
    let (mut flagged, mut differs_unflagged, mut flagged_same) = (0, 0, 0);
    let mut progs_differ: Vec<String> = Vec::new();
    let mut progs_unflagged: Vec<String> = Vec::new();
    for (name, prog) in programs() {
        for sc in SCENARIOS {
            let cfg = sc.config(TICKS);
            let next = Config {
                schedule: Schedule {
                    join: Join::After(JOIN_DELAY_TICKS + 1),
                    ..cfg.schedule
                },
                ..cfg.clone()
            };
            let (a, b) = (simulate(&prog, &cfg), simulate(&prog, &next));
            let relies = a.reliance.items.iter().any(|r| r.id() == "sched.join-tick");
            let verdict = if trace(&a, true) == trace(&b, true) {
                same += 1;
                "same"
            } else if trace(&a, false) == trace(&b, false) {
                shifted += 1;
                "shifted"
            } else {
                differs += 1;
                if !progs_differ.contains(&name) {
                    progs_differ.push(name.clone());
                }
                if !relies {
                    differs_unflagged += 1;
                    if !progs_unflagged.contains(&name) {
                        progs_unflagged.push(name.clone());
                    }
                }
                "differs"
            };
            runs += 1;
            if relies {
                flagged += 1;
                if verdict == "same" {
                    flagged_same += 1;
                }
            }
            writeln!(tsv, "{name}\t{}\t{verdict}\t{relies}", sc.name).unwrap();
        }
    }
    let summary = format!(
        "runs {runs} ({} worlds, {TICKS} ticks): same {same}, shifted in time only {shifted}, differs {differs}\n\
         sched.join-tick recorded in {flagged} runs ({flagged_same} of them the same either way); \
         runs that differ without it: {differs_unflagged}\n\
         programs whose outcome differs ({}): {}\n\
         of them, with a differing run that did not record it ({}): {}\n",
        SCENARIOS.len(),
        progs_differ.len(),
        progs_differ.join(" "),
        progs_unflagged.len(),
        progs_unflagged.join(" "),
    );
    println!("{summary}");
    if let Some(out) = std::env::var_os("OVERRUST_JOIN_OUT").map(PathBuf::from) {
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(&out, &tsv).unwrap();
        std::fs::write(out.with_extension("summary.txt"), &summary).unwrap();
    }
}
