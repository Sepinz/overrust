//! `overrust check --fix`: the fixes diagnostics carry are written back.

use std::path::PathBuf;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-fix-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(args: &[&str], file: &PathBuf) -> (bool, String, String) {
    let o = Command::new(EXE)
        .args(args)
        .arg(file)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn missing_semicolons_are_added() {
    let d = scratch("semi");
    let f = d.join("m.ovr");
    std::fs::write(
        &f,
        "global a: Number = 0;\nrule \"R\" {\n    a = 1\n    a = 2\n}\n",
    )
    .unwrap();
    let (ok, _, err) = run(&["check"], &f);
    assert!(!ok && err.contains("E0100"), "{err}");
    let (ok, _, err) = run(&["check", "--fix"], &f);
    assert!(ok, "{err}");
    assert_eq!(err.matches("fixed 1 problem in").count(), 2, "{err}");
    let fixed = std::fs::read_to_string(&f).unwrap();
    assert_eq!(
        fixed,
        "global a: Number = 0;\nrule \"R\" {\n    a = 1;\n    a = 2;\n}\n"
    );
    // Nothing left to fix: the file is not touched again.
    let (ok, _, err) = run(&["check", "--fix"], &f);
    assert!(ok && !err.contains("fixed"), "{err}");
}

#[test]
fn an_assignment_in_a_condition_becomes_a_comparison() {
    let d = scratch("eq");
    let f = d.join("m.ovr");
    std::fs::write(
        &f,
        "global a: Number = 0;\nrule \"R\" {\n    if a = 1 {\n        a = 2;\n    }\n}\n",
    )
    .unwrap();
    let (ok, _, err) = run(&["check", "--fix"], &f);
    assert!(ok, "{err}");
    assert!(std::fs::read_to_string(&f).unwrap().contains("if a == 1 {"));
}

#[test]
fn a_guess_is_applied_only_when_asked() {
    let d = scratch("guess");
    let f = d.join("m.ovr");
    let src = "global score: Number = 0;\nrule \"R\" {\n    scor = 1;\n}\n";
    std::fs::write(&f, src).unwrap();
    let (ok, _, err) = run(&["check", "--fix"], &f);
    assert!(!ok && err.contains("did you mean `score`?"), "{err}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), src, "a guess waits");
    let (ok, _, err) = run(&["check", "--fix-guesses"], &f);
    assert!(ok, "{err}");
    assert!(std::fs::read_to_string(&f).unwrap().contains("score = 1;"));
}

#[test]
fn a_fix_is_data_the_rendered_diagnostic_does_not_change() {
    let d = scratch("same");
    let f = d.join("m.ovr");
    std::fs::write(&f, "rule \"R\" {\n    wait(1)\n    wait(2);\n}\n").unwrap();
    let (ok, _, err) = run(&["check"], &f);
    assert!(!ok);
    // Exactly what it was before diagnostics carried fixes.
    let want = format!(
        "error[E0100]: expected `;`, found identifier\n --> {}:2:12\n  |\n2 |     wait(1)\n  |            ^ expected `;`\n\nerror: compilation failed with 1 error\n",
        f.display()
    );
    assert_eq!(err, want);
}

#[test]
fn fix_is_a_check_and_compile_option_only() {
    let d = scratch("only");
    let f = d.join("m.ovr");
    std::fs::write(&f, "rule \"R\" {\n}\n").unwrap();
    let (ok, _, err) = run(&["stats", "--fix"], &f);
    assert!(!ok && err.contains("--fix"), "{err}");
}

#[test]
fn a_semicolon_that_could_be_a_missing_operator_is_not_added() {
    let d = scratch("ambiguous");
    let f = d.join("m.ovr");
    let src = "rule \"R\" {\n    let a = 1 2;\n}\n";
    std::fs::write(&f, src).unwrap();
    let (ok, _, err) = run(&["check", "--fix"], &f);
    assert!(!ok && err.contains("E0100"), "{err}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), src);
    // As a guess it is taken on request.
    let (_, _, err) = run(&["check", "--fix-guesses"], &f);
    assert!(err.contains("fixed 1 problem"), "{err}");
    assert!(
        std::fs::read_to_string(&f)
            .unwrap()
            .contains("let a = 1; 2;")
    );
}
