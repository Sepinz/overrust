//! docs/tutorial.md against the programs in examples/tutorial: what the page
//! tells a newcomer to type is, step by step, a program that has no warnings
//! and passes its own tests.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");
const STEPS: [&str; 5] = ["step1", "step2", "step3", "step4", "main"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    text.replace("\r\n", "\n")
}

fn program(step: &str) -> String {
    format!("examples/tutorial/{step}.ovr")
}

/// The ```rust blocks of each "## Step" section of the page.
fn snippets() -> Vec<Vec<String>> {
    let page = read("docs/tutorial.md");
    page.split("\n## ")
        .filter(|s| s.starts_with("Step "))
        .map(|section| {
            section
                .split("```rust\n")
                .skip(1)
                .map(|b| b.split("```").next().unwrap().to_string())
                .collect()
        })
        .collect()
}

#[test]
fn every_snippet_of_the_tutorial_is_in_its_steps_program() {
    let sections = snippets();
    assert_eq!(sections.len(), STEPS.len());
    for (step, blocks) in STEPS.iter().zip(&sections) {
        let src = read(&program(step));
        assert!(!blocks.is_empty(), "{step} has no code");
        // A snippet may leave out what stands between two of its items.
        for part in blocks.iter().flat_map(|b| b.split("\n\n")) {
            let part = part.trim_end();
            assert!(src.contains(part), "not in {step}.ovr:\n{part}");
        }
    }
}

#[test]
fn a_reader_of_the_tutorial_is_shown_every_line_a_step_adds() {
    // The first step starts from the template's settings.
    let mut before = read(&program("step1"))
        .split("\nuse ")
        .next()
        .unwrap()
        .to_string();
    for (step, blocks) in STEPS.iter().zip(snippets()) {
        let src = read(&program(step));
        let shown = blocks.concat();
        for line in src.lines().filter(|l| !l.starts_with("//!")) {
            assert!(
                before.lines().any(|l| l == line) || shown.lines().any(|l| l == line),
                "{step}.ovr has a line the page does not show:\n{line}"
            );
        }
        before = src;
    }
}

#[test]
fn every_step_of_the_tutorial_is_clean_and_passes_its_tests() {
    for step in STEPS {
        let path = root().join(program(step));
        let run = |args: &[&str]| {
            let o = Command::new(EXE).args(args).arg(&path).output().unwrap();
            let out = String::from_utf8_lossy(&o.stdout).into_owned();
            let err = String::from_utf8_lossy(&o.stderr).into_owned();
            assert!(o.status.success(), "{step} {args:?}\n{out}{err}");
            assert!(!err.contains("warning"), "{step} {args:?}\n{err}");
            out
        };
        run(&["check"]);
        run(&["fmt", "--check"]);
        let tests = read(&program(step)).matches("#[test(").count();
        let want = format!("test result: ok. {tests} passed; 0 failed");
        let out = run(&["test"]);
        assert!(out.contains(&want), "{step}: no `{want}` in\n{out}");
    }
}
