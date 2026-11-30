//! Regressions found by the v1.0 editor audit (audit/editor/), run against
//! the built binary. Each fails on the code it was written against.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "overrust-editor-audit-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(dir: &Path, file: &str, text: &str) {
    let p = dir.join(file);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A chain of 500 inlined calls (f0 calls f1 ... calls f500) overflows the
/// main thread's stack (1 MiB on Windows): the process aborts with
/// STATUS_STACK_OVERFLOW. `overrust lsp` compiles on that same thread, and
/// `catch_unwind` cannot catch an overflow, so the editor loses its server.
/// The compiler must report an error (or compile it), never abort.
#[test]
fn a_long_chain_of_inlined_calls_does_not_abort() {
    let d = scratch("chain");
    let k = 500;
    let mut src = String::from("global a: Number = 0;\n");
    for i in 0..k {
        src.push_str(&format!("fn f{i}() {{ f{}(); }}\n", i + 1));
    }
    src.push_str(&format!(
        "fn f{k}() {{ a += 1; }}\nrule \"r\" {{ f0(); }}\n"
    ));
    write(&d, "chain.ovr", &src);
    let out = Command::new(EXE)
        .args(["check", "--color", "never"])
        .arg(d.join("chain.ovr"))
        .output()
        .unwrap();
    let code = out.status.code();
    assert!(
        matches!(code, Some(0 | 1)),
        "`check` ended with {code:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// One line that is not UTF-8 ends `overrust mcp` silently (exit 0): the
/// read loop stops at the first `lines()` error. It must answer with a
/// parse error and go on, like it does for any other malformed line.
#[test]
fn mcp_survives_a_line_that_is_not_utf8() {
    let mut child = Command::new(EXE)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"\xff\xfe\n").unwrap();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n")
        .unwrap();
    drop(stdin);
    let lines: Vec<String> = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .collect();
    let _ = child.wait();
    assert!(
        lines.iter().any(|l| l.contains("\"id\":7")),
        "no reply to the ping after a non-UTF-8 line: {lines:?}"
    );
}

/// `check` and `simulate` build a mode with a path dependency, but `trace`
/// and `debug` (and so `overrust dap` and the MCP debug tools, which load
/// programs the same way) compile it without its packages and fail with
/// E0510 "no package named `zones`".
#[test]
fn trace_and_debug_read_the_package_of_the_file() {
    let d = scratch("pkgdebug");
    write(
        &d,
        "zones/overrust.toml",
        "[package]\nname = \"zones\"\nversion = \"0.1.0\"\noverrust = \"0.7\"\n",
    );
    write(
        &d,
        "zones/lib.ovr",
        "pub global zone_count: Number = 0;\npub fn bump() { zone_count += 1; }\n",
    );
    write(
        &d,
        "koth/overrust.toml",
        "[package]\nname = \"koth\"\noverrust = \"0.7\"\n\n[dependencies]\nzones = { path = \"../zones\" }\n",
    );
    write(
        &d,
        "koth/main.ovr",
        "rule \"Use\" on ongoing_global {\n    zones::bump();\n}\n",
    );
    let main = d.join("koth").join("main.ovr");
    let check = Command::new(EXE)
        .args(["check", "--color", "never"])
        .arg(&main)
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let trace = Command::new(EXE)
        .args(["trace", "--seconds", "1", "--summary"])
        .arg(&main)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&trace.stderr);
    assert!(
        trace.status.success() && !err.contains("E0510"),
        "trace fails where check passes: {err}"
    );
}
