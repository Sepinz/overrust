//! The examples pass their own tests. (The tutorial's are in tutorial.rs.)

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

/// The programs with tests, with every file that holds them.
const EXAMPLES: [(&str, &[&str]); 2] = [
    ("flagship/main.ovr", &["flagship/tests.ovr"]),
    ("streaks.ovr", &["streaks.ovr"]),
];
/// Tests run elsewhere: the scenarios are appended to a copy of the mode
/// by `verify/modequal`.
const ELSEWHERE: [&str; 2] = ["tutorial/", "flagship/scenarios/"];

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

fn tests_in(path: &Path) -> usize {
    let text = std::fs::read_to_string(path).unwrap();
    (text.lines())
        .filter(|l| l.trim_start().starts_with("#[test"))
        .count()
}

/// Every `.ovr` file below `dir`, as a path from `examples` with `/`.
fn sources(dir: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "ovr") {
            let name = path.strip_prefix(examples()).unwrap();
            found.push(name.to_string_lossy().replace('\\', "/"));
        }
    }
}

#[test]
fn the_examples_pass_their_own_tests() {
    for (program, files) in EXAMPLES {
        let tests: usize = files.iter().map(|f| tests_in(&examples().join(f))).sum();
        let o = Command::new(EXE)
            .arg("test")
            .arg(examples().join(program))
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        let want = format!("test result: ok. {tests} passed; 0 failed");
        assert!(
            tests > 0 && o.status.success() && out.contains(&want),
            "{program}: no `{want}` in\n{out}{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
}

#[test]
fn no_example_has_tests_that_nothing_runs() {
    let mut found = Vec::new();
    sources(&examples(), &mut found);
    found.retain(|f| {
        tests_in(&examples().join(f)) > 0 && !ELSEWHERE.iter().any(|e| f.starts_with(e))
    });
    found.sort();
    let mut run: Vec<&str> = EXAMPLES.iter().flat_map(|e| e.1).copied().collect();
    run.sort_unstable();
    assert_eq!(found, run);
}
