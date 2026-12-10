//! The nesting probes (`verify/nesting/*.ow`, written by `gen.py`): one
//! paste per case, to learn in game which nestings of array functions the
//! game imports. Here each one is read back and run in the simulator, which
//! must give the value the probe says it expects, and each is classified:
//! the controls (`c*`) have no array function inside another's per-element
//! argument, every other case has one, so the compiler refuses to write it.

use overrust_compiler::{Options, compile_program};
use overrust_syntax::Diagnostics;
use overrust_workshop::check::nested_lambda_count;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};
use std::process::Command;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify/nesting")
}

fn probes() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir())
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".ow")?.to_string();
            Some((id, std::fs::read_to_string(e.path()).unwrap()))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn each_probe_reads_what_it_expects() {
    let all = probes();
    assert!(all.len() >= 25, "{} probes", all.len());
    for (id, text) in &all {
        let mut d = Diagnostics::new();
        let p = parse_workshop(text, 0, &mut d);
        assert!(!d.has_errors(), "{id}: {:?}", d.list);
        let cfg = Config {
            ticks: 600,
            ..Config::default()
        };
        let lines: Vec<String> = simulate(&p, &cfg)
            .effects
            .iter()
            .filter_map(|e| match e.args.get(1) {
                Some(Value::Str(s)) if s.starts_with("probe ") => Some(s.to_string()),
                _ => None,
            })
            .collect();
        let [line] = &lines[..] else {
            panic!("{id}: expected one line of text, got {lines:?}");
        };
        let (reads, expected) = line
            .split_once("reads ")
            .and_then(|(_, r)| r.split_once("expected "))
            .map(|(r, e)| (r.trim(), e.trim()))
            .unwrap_or_else(|| panic!("{id}: {line}"));
        // The `t` probes are about the type of a value, not nesting, and
        // the simulator's reading of a mismatched value is not the game's.
        if id.starts_with('t') {
            continue;
        }
        assert_eq!(reads, expected, "{id}: {line}");
        let nested = nested_lambda_count(&p);
        if id.starts_with('c') {
            assert_eq!(nested, 0, "{id} is a control");
        } else {
            assert!(nested > 0, "{id} has no nesting");
        }
    }
}

/// The compiler writes none of the nested probes: it moves the inner
/// function out, or refuses where it cannot.
#[test]
fn the_compiler_does_not_write_a_nested_probe() {
    for (id, text) in probes() {
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        let c = compile_program(p, Options::default());
        let refused = c.diags.list.iter().any(|d| d.code == "E0535");
        match c.output {
            Some(out) => {
                let mut d = Diagnostics::new();
                let q = parse_workshop(&out, 0, &mut d);
                assert!(!d.has_errors(), "{id}: {:?}", d.list);
                assert_eq!(nested_lambda_count(&q), 0, "{id}");
            }
            None => assert!(refused, "{id}: {:?}", c.diags.list),
        }
    }
}

/// The committed pastes are what `gen.py` writes. Skipped (with a note)
/// when no Python is installed.
#[test]
fn pastes_match_the_generator() {
    let script = dir().join("gen.py");
    for py in ["python3", "python"] {
        let Ok(o) = Command::new(py).arg(&script).arg("--check").output() else {
            continue;
        };
        if String::from_utf8_lossy(&o.stderr).contains("Microsoft Store") {
            continue;
        }
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        return;
    }
    eprintln!("note: no Python found; verify/nesting/gen.py --check skipped");
}
