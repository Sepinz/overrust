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

/// Runs `overrust check` on `src` saved as `name`: exit code, standard
/// error and seconds taken.
fn check(name: &str, src: &[u8]) -> (Option<i32>, String, f64) {
    let d = scratch(name.split('.').next().unwrap());
    let f = d.join(name);
    std::fs::write(&f, src).unwrap();
    let t = std::time::Instant::now();
    let out = Command::new(EXE).arg("check").arg(&f).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code(), err, t.elapsed().as_secs_f64())
}

/// Input far past what a mode can use gets E0118 at once. A 10 MB string
/// took minutes (or overflowed the stack) and a million-element array
/// never finished.
#[test]
fn oversized_literals_are_input_limit_errors() {
    let g = "global s: String = \"\";\nglobal a: Array<Number> = [];\n";
    let string = format!("{g}rule \"t\" {{ s = \"{}\"; }}\n", "x".repeat(10_000_000));
    let array = format!(
        "{g}rule \"t\" {{ a = [{}]; }}\n",
        vec!["1"; 1_000_000].join(", ")
    );
    let format = format!(
        "{g}rule \"t\" {{ s = format!(\"{}\"{}); }}\n",
        "{}".repeat(100_000),
        ", 1".repeat(100_000)
    );
    for (name, src) in [("string", string), ("array", array), ("format", format)] {
        let (code, err, secs) = check(&format!("{name}.ovr"), src.as_bytes());
        assert_eq!(code, Some(1), "{name}: {err}");
        assert!(err.contains("E0118"), "{name}: {err}");
        assert!(secs < 20.0, "{name} took {secs:.1} s");
        assert!(
            err.len() < 10_000,
            "{name}: {} bytes of diagnostics",
            err.len()
        );
    }
}

/// Five megabytes of garbage on one line printed 265 MB of diagnostics,
/// each with the whole line. Now each shows a window of the line, and
/// syntax errors stop after a limit.
#[test]
fn garbage_on_one_line_gives_a_short_report() {
    let src: String = (0..5_000_000u32)
        .map(|i| char::from(33 + ((i % 90) * 7919 % 90) as u8))
        .collect();
    let (code, err, _) = check("garbage.ovr", src.as_bytes());
    assert_eq!(code, Some(1), "{err}");
    assert!(err.len() < 100_000, "{} bytes of diagnostics", err.len());
}

/// 500,000 nested parentheses in OverPy overflowed even a 512 MiB stack.
#[test]
fn deep_overpy_nesting_is_a_diagnostic() {
    let src = format!(
        "rule \"t\":\n    x = {}1{}\n",
        "(".repeat(500_000),
        ")".repeat(500_000)
    );
    let (code, err, _) = check("deep.opy", src.as_bytes());
    assert_eq!(code, Some(1), "{err}");
    assert!(err.contains("E0104"), "{err}");
}

/// A file, or a module of it, that is not UTF-8: every command says "error",
/// names the file and the line (1.0 audit, A4).
#[test]
fn a_file_that_is_not_utf8_names_its_line() {
    let d = scratch("utf8");
    let bad = d.join("bad.ovr");
    std::fs::write(&bad, b"global n: Number;\n// caf\xe9\n").unwrap();
    let main = d.join("main.ovr");
    std::fs::write(&main, "mod bad;\nrule \"r\" { n = 1; }\n").unwrap();
    for (command, file) in [
        ("check", &bad),
        ("fmt", &bad),
        ("trace", &bad),
        ("debug", &bad),
        ("check", &main),
    ] {
        let out = Command::new(EXE)
            .arg(command)
            .arg(file)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{command}");
        assert!(err.starts_with("error"), "{command}: {err}");
        assert!(
            err.contains("bad") && err.contains("line 2 is not UTF-8 text"),
            "{command}: {err}"
        );
    }
    let po = d.join("bad.po");
    std::fs::write(&po, b"msgid \"a\"\nmsgstr \"caf\xe9\"\n").unwrap();
    let mut with_table = Command::new(EXE);
    with_table.arg("check").arg(&main).arg("--translation");
    let out = with_table.arg(&po).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("bad.po: line 2 is not UTF-8 text"), "{err}");
}

/// Each of these ran for more than half a minute, or without end (1.0
/// audit, A4).
#[test]
fn growing_types_and_blocks_are_refused_at_once() {
    let d = scratch("grow");
    let n = 20_000;
    let rule = "\nrule \"r\" { }\n";
    let generic = format!(
        "struct G<T> {{ v: T }}\nglobal a: {}Number{};{rule}",
        "G<".repeat(n),
        ">".repeat(n)
    );
    let doubling = |kind: &str, body: &dyn Fn(usize) -> String| {
        let all: String = (0..40)
            .map(|i| format!("{kind} S{i} {{ {} }}\n", body(i + 1)))
            .collect();
        format!("{all}struct S40 {{ v: Number }}\nglobal s: S0;{rule}")
    };
    let structs = doubling("struct", &|i| format!("a: S{i}, b: S{i}"));
    let enums = doubling("enum", &|i| format!("A(S{i}, S{i}), B"));
    let mut blocks = String::from("globalvar n\nrule \"r\":\n");
    for i in 1..=2000 {
        blocks += &format!("{}if n:\n", "    ".repeat(i));
    }
    blocks += &format!("{}n = 1\n", "    ".repeat(2001));
    for (name, text, code) in [
        ("generic.ovr", generic, "E0104"),
        ("structs.ovr", structs, "E0552"),
        ("enums.ovr", enums, "E0552"),
        ("blocks.opy", blocks, "E0104"),
    ] {
        let f = d.join(name);
        std::fs::write(&f, text).unwrap();
        let start = std::time::Instant::now();
        let out = Command::new(EXE).arg("check").arg(&f).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {err}");
        assert_eq!(err.matches(code).count(), 1, "{name}: {err}");
        assert!(start.elapsed().as_secs() < 20, "{name}");
    }
}
