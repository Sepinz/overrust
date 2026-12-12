//! Differential tests of v0.3's language: random programs with nested
//! structs, `&self`/`&mut self`/`self` methods, subroutines with
//! parameters and results (nested in arguments and operands, waiting,
//! calling each other, tail-recursive), inline functions that change
//! globals, and arrays of structs. Each program is run by an independent
//! model of Rust's semantics (`v03::model`), which writes the expected
//! value of every global and top-level local into the program as checks;
//! the simulator must pass every check in every compile mode
//! (`common::modes`) and with every local in a variable of its own. A mode
//! comparison alone would miss a bug every mode shares; the model does not.
//!
//! `STRUCTS_PROGRAMS` sets how many programs run (default 500),
//! `STRUCTS_SEED=n` runs one and prints it. The first failing program is
//! reduced (`STRUCTS_MINIMIZE=0` skips) and written to the test's temporary
//! directory; failures found this way are kept as regression tests in
//! `tests/behaviour/`.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

mod common;
mod v03;

use v03::Prog;

/// The program for `seed`, generated again (with the next seeds of the
/// same stream) until the model accepts it.
fn program(seed: u64) -> (Prog, String) {
    for attempt in 0..200u64 {
        let p = v03::generate::program(seed.wrapping_mul(1000).wrapping_add(attempt));
        let ok = std::panic::catch_unwind(|| v03::render::render(&p));
        if let Ok(Some(text)) = ok {
            return (p, text);
        }
    }
    panic!("seed {seed}: no valid program in 200 attempts");
}

fn messages(text: &str) -> Vec<String> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, &Config::default())
        .effects
        .iter()
        .filter(|e| overrust_catalog::catalog().action(e.action).ident == "small_message")
        .map(|e| e.args.get(1).map(|a| a.to_string()).unwrap_or_default())
        .collect()
}

fn all_modes() -> Vec<(String, Options)> {
    let mut m = common::modes();
    m.insert(
        0,
        (
            "unoptimised, isolated locals".into(),
            Options {
                optimize: false,
                isolate_locals: true,
                ..Options::default()
            },
        ),
    );
    m
}

/// What went wrong, one line per mode.
fn judge(seed: u64, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (label, opts) in all_modes() {
        let (c, _) = compile_str("structs.ovr", text, opts);
        let Some(ow) = c.output else {
            let errs: Vec<String> = c
                .diags
                .list
                .iter()
                .map(|d| format!("{} {}", d.code, d.message))
                .filter(|e| e.starts_with('E'))
                .collect();
            if errs
                .iter()
                .all(|e| e.starts_with("E0500 ") || e.starts_with("E0501 "))
            {
                continue;
            }
            out.push(format!(
                "seed {seed} ({label}): rejected: {}",
                errs.join("; ")
            ));
            continue;
        };
        let msgs = messages(&ow);
        let fails: Vec<&str> = msgs
            .iter()
            .filter_map(|m| m.strip_prefix("FAIL "))
            .collect();
        if !fails.is_empty() {
            out.push(format!("seed {seed} ({label}): wrong {}", fails.join(", ")));
        } else if !msgs.iter().any(|m| m == "DONE ok") {
            out.push(format!("seed {seed} ({label}): did not finish: {msgs:?}"));
        }
    }
    out
}

/// The kind of failure, kept while reducing: wrong values, not finishing,
/// or the error code of a rejection.
fn kind(lines: &[String]) -> Option<String> {
    let l = lines.first()?;
    let rest = l.split_once("): ")?.1;
    Some(if rest.starts_with("rejected: ") {
        rest.split(' ').take(2).collect::<Vec<_>>().join(" ")
    } else if rest.starts_with("wrong") {
        "wrong".into()
    } else {
        "unfinished".into()
    })
}

fn attempt(p: &Prog) -> Option<(String, Option<String>)> {
    let text = std::panic::catch_unwind(|| v03::render::render(p)).ok()??;
    let k = kind(&judge(0, &text));
    Some((text, k))
}

fn minimize(seed: u64) -> Option<String> {
    let (mut cur, mut text) = program(seed);
    let want = kind(&judge(seed, &text))?;
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    loop {
        let before = text.len();
        for pass in 0..v03::reduce::PASSES {
            let mut k = 0;
            loop {
                let mut cand = cur.clone();
                if !v03::reduce::reduce(&mut cand, pass, k) {
                    break;
                }
                match attempt(&cand) {
                    Some((t, Some(f))) if f == want && t.len() < text.len() => {
                        cur = cand;
                        text = t;
                    }
                    _ => k += 1,
                }
            }
        }
        if text.len() == before {
            break;
        }
    }
    std::panic::set_hook(hook);
    Some(text)
}

fn write_minimized(seed: u64) -> String {
    let Some(text) = minimize(seed) else {
        return format!("seed {seed} no longer fails");
    };
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("structs-seed-{seed}.ovr"));
    std::fs::write(&path, &text).unwrap();
    format!(
        "reduced seed {seed} to {} lines: {}\n{}",
        text.lines().count(),
        path.display(),
        judge(seed, &text).join("\n")
    )
}

fn minimizing() -> bool {
    std::env::var("STRUCTS_MINIMIZE").map_or(true, |v| v != "0")
}

#[test]
fn struct_programs_run_as_rust_does() {
    if let Some(seed) = std::env::var("STRUCTS_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        let (_, text) = program(seed);
        println!("{text}");
        let bad = judge(seed, &text);
        if !bad.is_empty() && minimizing() {
            println!("{}", write_minimized(seed));
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        return;
    }
    let programs: u64 = std::env::var("STRUCTS_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(500);
    let seeds: Vec<u64> = (1..=programs).collect();
    let judged = common::par_map(&seeds, |&seed| judge(seed, &program(seed).1));
    let mut bad = Vec::new();
    let mut first = None;
    for (&seed, lines) in seeds.iter().zip(judged) {
        if !lines.is_empty() && first.is_none() {
            first = Some(seed);
        }
        bad.extend(lines);
    }
    let reduced = match first {
        Some(seed) if minimizing() => write_minimized(seed),
        _ => String::new(),
    };
    assert!(
        bad.is_empty(),
        "{} failures:\n{}\n{reduced}",
        bad.len(),
        bad.join("\n")
    );
}

/// Packed structs (Phase II A5): the same model-checked programs with every
/// struct `#[packed]`, locals included, pass every check in every mode. A
/// packed local live across a recursive call is an array, which A3 does
/// not save: such programs are refused (E0464) and skipped.
/// `PACKED_PROGRAMS` sets how many run (default 100).
#[test]
fn packed_struct_programs_run_as_rust_does() {
    let programs: u64 = std::env::var("PACKED_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(100);
    let (mut bad, mut ran, mut refused) = (Vec::new(), 0, 0);
    let seeds: Vec<u64> = (1..=programs).collect();
    let judged = common::par_map(&seeds, |&seed| {
        let text = program(seed).1;
        text.contains("\nstruct ").then(|| {
            let packed = text.replace("\nstruct ", "\n#[packed]\nstruct ");
            judge(seed, &packed)
        })
    });
    for lines in judged {
        let Some(lines) = lines else {
            continue;
        };
        // Refused in every mode for E0464 only: an array live across
        // recursion (E0500/E0501 are skipped by `judge` itself).
        if !lines.is_empty() && lines.iter().all(|l| l.contains("rejected: E0464 ")) {
            refused += 1;
            continue;
        }
        ran += 1;
        bad.extend(lines);
    }
    println!("packed: {ran} programs judged, {refused} refused (E0464)");
    assert!(ran > 0, "no program with structs");
    assert!(
        bad.is_empty(),
        "{} failures:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
