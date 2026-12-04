//! OverPy's JavaScript (`__script__`, `#!postCompileHook`) run with
//! Node.js under `--allow-scripts` and `--allow-hooks`. Skipped where no
//! Node.js 22 or later is installed (the runner needs `--permission`).

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-scripts-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Whether a Node.js with `--permission` (22 or later) is on the path.
fn have_node() -> bool {
    let Ok(out) = Command::new("node").arg("--version").output() else {
        eprintln!("skipped: no node");
        return false;
    };
    let v = String::from_utf8_lossy(&out.stdout);
    let major: u32 = v
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()
        .and_then(|m| m.parse().ok())
        .unwrap_or(0);
    if major < 22 {
        eprintln!("skipped: node {v} is older than 22");
    }
    major >= 22
}

fn compile(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> (bool, String, String) {
    let out = Command::new(EXE)
        .arg("compile")
        .args(args)
        .arg(dir.join("main.opy"))
        .envs(env.iter().copied())
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

const BOTH: &[&str] = &["--allow-scripts", "--allow-hooks"];

#[test]
fn macros_and_hooks_run_with_the_helpers_overpy_gives_them() {
    if !have_node() {
        return;
    }
    let d = scratch("run");
    std::fs::write(
        d.join("main.opy"),
        "#!define f(a, b) __script__(\"s.js\")\n#!postCompileHook \"h.js\"\nrule \"r\":\n    bigMessage(getAllPlayers(), f(1+2, [\"p\", 'q']))\n    bigMessage(getAllPlayers(), \"abc\")\n",
    )
    .unwrap();
    // Each value OverPy 9.7 gives for these was observed.
    std::fs::write(
        d.join("s.js"),
        "JSON.stringify([a, b.join(\"\"), String(vect(1, 2, 3)), Hero.ANA, Team.A_L_L, typeof Color.RED, Object.keys(Hero).length])",
    )
    .unwrap();
    std::fs::write(
        d.join("h.js"),
        "content = content.replace(/abc/g, \"HOOKED\");\ncontent;",
    )
    .unwrap();
    let (ok, out, err) = compile(&d, BOTH, &[]);
    assert!(ok, "{err}");
    assert!(
        out.contains("Array(3, Custom String(\"pq\"), Custom String(\"vect(1,2,3)\"), Custom String(\"Hero.ANA\"), Custom String(\"Team.A_L_L\"), Custom String(\"undefined\"), 54)"),
        "{out}"
    );
    assert!(out.contains("Custom String(\"HOOKED\")"), "{out}");
    // Without consent, neither runs.
    let (ok, _, err) = compile(&d, &[], &[]);
    assert!(
        !ok && err.contains("E0970") && err.contains("E0973"),
        "{err}"
    );
}

#[test]
fn a_script_cannot_read_files_or_end_without_a_string() {
    if !have_node() {
        return;
    }
    let d = scratch("deny");
    let secret = d.join("secret.txt");
    std::fs::write(&secret, "SECRET-CONTENT").unwrap();
    std::fs::write(
        d.join("main.opy"),
        "#!define f() __script__(\"s.js\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f())\n",
    )
    .unwrap();
    // Out of the context to Node's own `process`: the permission model
    // still refuses the file.
    let path = secret.to_string_lossy().replace('\\', "/");
    std::fs::write(
        d.join("s.js"),
        format!(
            "const p = this.constructor.constructor(\"return process\")();\nJSON.stringify(p.getBuiltinModule(\"fs\").readFileSync(\"{path}\", \"utf8\"))"
        ),
    )
    .unwrap();
    let (ok, out, err) = compile(&d, BOTH, &[]);
    assert!(!ok, "{out}");
    assert!(err.contains("E0981"), "{err}");
    assert!(!out.contains("SECRET-CONTENT") && !err.contains("SECRET-CONTENT"));
    // Observed: OverPy wants a string.
    std::fs::write(d.join("s.js"), "3").unwrap();
    let (ok, _, err) = compile(&d, BOTH, &[]);
    assert!(!ok && err.contains("not a string"), "{err}");
}

#[test]
fn a_script_that_does_not_end_is_stopped() {
    if !have_node() {
        return;
    }
    let d = scratch("loop");
    std::fs::write(
        d.join("main.opy"),
        "#!define f() __script__(\"s.js\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f())\n",
    )
    .unwrap();
    std::fs::write(d.join("s.js"), "while (true) {}").unwrap();
    let start = std::time::Instant::now();
    let (ok, _, err) = compile(&d, BOTH, &[("OVERRUST_SCRIPT_TIMEOUT_MS", "300")]);
    assert!(
        !ok && err.contains("E0981") && err.contains("timed out"),
        "{err}"
    );
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[test]
fn a_missing_node_is_an_error_not_a_hang() {
    let d = scratch("nonode");
    std::fs::write(
        d.join("main.opy"),
        "#!define f() __script__(\"s.js\")\nrule \"r\":\n    bigMessage(getAllPlayers(), f())\n",
    )
    .unwrap();
    std::fs::write(d.join("s.js"), "\"1\"").unwrap();
    let (ok, _, err) = compile(
        &d,
        BOTH,
        &[("OVERRUST_NODE", "overrust-no-such-node-program")],
    );
    assert!(!ok && err.contains("cannot run"), "{err}");
}
