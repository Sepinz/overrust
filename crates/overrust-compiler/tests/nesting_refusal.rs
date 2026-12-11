//! What the nesting pass does with a program it refuses, and with one near
//! the element limit; and the probes it can write, compiled and run.

use overrust_compiler::{Options, compile_program};
use overrust_syntax::Diagnostics;
use overrust_workshop::check::nested_lambda_count;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};

fn probe(id: &str) -> String {
    let p: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../verify/nesting")
        .join(format!("{id}.ow"));
    std::fs::read_to_string(p).unwrap()
}

/// A refused program gives E0535 and no output, in every build (the
/// final check must not assert on what the pass left on purpose).
#[test]
fn a_refused_program_is_an_error_not_a_panic() {
    for id in ["r1", "r2", "p1", "p4", "p5", "p6"] {
        let mut d = Diagnostics::new();
        let p = parse_workshop(&probe(id), 0, &mut d);
        let c = compile_program(p, Options::default());
        assert!(c.output.is_none(), "{id}");
        assert!(
            c.diags.list.iter().any(|d| d.code == "E0535"),
            "{id}: {:?}",
            c.diags.list
        );
    }
}

/// The compiler passes a raw Workshop paste through as written: a `t`
/// probe (a value of another type, which OverRust source would move) comes
/// out with no temporary.
#[test]
fn a_raw_paste_keeps_its_types() {
    for k in 1..=11 {
        let mut d = Diagnostics::new();
        let p = parse_workshop(&probe(&format!("t{k}")), 0, &mut d);
        let c = compile_program(p, Options::default());
        let out = c
            .output
            .unwrap_or_else(|| panic!("t{k}: {:?}", c.diags.list));
        assert!(!out.contains("_nest"), "t{k}");
    }
}

/// A probe the compiler can write, compiled and run, reads what it expects.
#[test]
fn a_compiled_probe_reads_what_it_expects() {
    for id in ["s1", "s7", "d1", "a1", "p2", "p3"] {
        let mut d = Diagnostics::new();
        let p = parse_workshop(&probe(id), 0, &mut d);
        let c = compile_program(p, Options::default());
        let out = c
            .output
            .unwrap_or_else(|| panic!("{id}: {:?}", c.diags.list));
        let q = parse_workshop(&out, 0, &mut d);
        assert_eq!(nested_lambda_count(&q), 0, "{id}");
        let cfg = Config {
            ticks: 600,
            ..Config::default()
        };
        let lines: Vec<String> = simulate(&q, &cfg)
            .effects
            .iter()
            .filter_map(|e| match e.args.get(1) {
                Some(Value::Str(s)) if s.starts_with("probe ") => Some(s.to_string()),
                _ => None,
            })
            .collect();
        let [line] = &lines[..] else {
            panic!("{id}: {lines:?}")
        };
        let (_, rest) = line.split_once("reads ").unwrap();
        let (reads, expected) = rest.split_once("expected ").unwrap();
        assert_eq!(reads.trim(), expected.trim(), "{id}: {line}");
    }
}

/// The temporaries are not user variables: neither the analysis nor the
/// debug information mentions them or trips on them.
#[test]
fn the_temporaries_are_invisible_to_analysis_and_debug_info() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/behaviour/struct_arrays.ovr");
    let src = std::fs::read_to_string(path).unwrap();
    let opts = Options {
        debug_info: true,
        ..Options::default()
    };
    let (c, _) = overrust_compiler::compile_str("struct_arrays.ovr", &src, opts);
    assert!(c.output.as_deref().unwrap().contains("_nest"));
    assert!(
        c.diags.list.iter().all(|d| !d.message.contains("_nest")),
        "{:?}",
        c.diags.list
    );
    let debug = c.debug.expect("debug info");
    let names = format!("{debug:?}");
    assert!(!names.contains("_nest"), "debug info names a temporary");
}

/// A nest inside the array argument of another array function (the game
/// refused probes a1 and a2 on 2026-12-10, "Cannot nest more than 1
/// level") written in OverRust compiles to a paste with none, in each
/// mode, and gives the same answer.
#[test]
fn a_nest_in_an_array_argument_is_moved_out_of_source() {
    let head = "global one: Number = 0;\nglobal a: Array<Number> = [];\nglobal b: Array<Number> = [];\nglobal r: Number = 0;\n\
                rule \"Run\" {\n    one = 1;\n    a = [one, 2, 3, 4, 5];\n    b = [2 * one, 4];\n";
    let a1 = "    r = a.filter(|x| b.filter(|y| y > 2).len() > 0).filter(|x| x > 1).len();\n}\n";
    let a2 = "    r = a.map(|x| b.filter(|y| y > 2).len()).filter(|x| x > 0).len();\n}\n";
    for (id, body, expected) in [("a1", a1, "4"), ("a2", a2, "5")] {
        let src = format!("{head}{body}");
        for optimize in [true, false] {
            let opts = Options {
                optimize,
                ..Options::default()
            };
            let (c, _) = overrust_compiler::compile_str("a.ovr", &src, opts);
            let out = c
                .output
                .unwrap_or_else(|| panic!("{id}: {:?}", c.diags.list));
            let mut d = Diagnostics::new();
            let p = parse_workshop(&out, 0, &mut d);
            assert_eq!(nested_lambda_count(&p), 0, "{id} optimize={optimize}");
            assert!(out.contains("_nest"), "{id}: {out}");
            let cfg = Config {
                ticks: 120,
                ..Config::default()
            };
            let r = simulate(&p, &cfg)
                .globals
                .into_iter()
                .find(|(n, _)| n == "r")
                .map(|(_, v)| v.to_string());
            assert_eq!(r.as_deref(), Some(expected), "{id} optimize={optimize}");
        }
    }
}
