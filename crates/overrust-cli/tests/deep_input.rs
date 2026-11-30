//! Pathological input gets a diagnostic, never a crash (v1.0 audit).

use std::io::{Read, Write};
use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-deep-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A rule condition of 20,000 `||` operands in Workshop text overflowed the
/// stack of the main thread: now the compiler reports the element limit.
#[test]
fn a_very_long_or_chain_is_a_diagnostic() {
    let d = scratch("or");
    let ops: Vec<String> = (0..20_000).map(|i| format!("Global.a == {i}")).collect();
    let text = format!(
        "variables\n{{\n\tglobal:\n\t\t0: a\n}}\n\nrule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\tconditions\n\t{{\n\t\t({}) == True;\n\t}}\n\tactions\n\t{{\n\t\tGlobal.a = 1;\n\t}}\n}}\n",
        ops.join(" || ")
    );
    let f = d.join("or.ow");
    std::fs::write(&f, text).unwrap();
    let out = Command::new(EXE).arg("compile").arg(&f).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("E0501"), "{err}");
}

/// `overrust fmt - | head -c 10` closes the pipe early: `print!` panicked
/// and the process aborted. Now it stops quietly with the output error code.
#[test]
fn a_closed_output_pipe_is_not_a_crash() {
    let src: String = (0..20_000)
        .map(|i| format!("global g{i}: Number = {i};\n"))
        .collect();
    let mut child = Command::new(EXE)
        .args(["fmt", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(src.as_bytes());
    });
    let mut first = [0u8; 10];
    child.stdout.take().unwrap().read_exact(&mut first).unwrap();
    // stdout is dropped here: the pipe is closed.
    writer.join().unwrap();
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    let status = child.wait().unwrap();
    assert!(!err.contains("panicked"), "{err}");
    assert!(
        status.code().is_some_and(|c| c == 0 || c == 2),
        "{status:?} {err}"
    );
}
