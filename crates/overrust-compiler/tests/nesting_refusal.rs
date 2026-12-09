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
