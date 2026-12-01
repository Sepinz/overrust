//! The v0.9 passes walk expressions recursively: deep input must still get
//! an answer (valid output or a diagnostic) in bounded time, never a stack
//! overflow, a panic or a hang, with every experimental flag on.

use std::fs::File;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");
/// Far above the few seconds these take; a hang fails instead of passing.
const LIMIT: Duration = Duration::from_secs(120);

/// Runs the tool with stdout to `out`, killing it at `LIMIT`.
fn run(args: &[&str], file: &Path, out: &Path) -> (Option<i32>, String) {
    let err_path = out.with_extension("err");
    let mut child = Command::new(EXE)
        .args(args)
        .arg(file)
        .stdout(Stdio::from(File::create(out).unwrap()))
        .stderr(Stdio::from(File::create(&err_path).unwrap()))
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if start.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{args:?} did not finish within {LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let err = std::fs::read_to_string(&err_path).unwrap_or_default();
    (status.code(), err)
}

fn chain(n: usize) -> String {
    (0..n)
        .map(|i| format!("Global.a == {i}"))
        .collect::<Vec<_>>()
        .join(" || ")
}

/// A 20,000-operand `||` chain in a condition and in an action, through
/// operand-order (O2) and every other v0.9 pass.
#[test]
fn a_very_long_or_chain_through_every_pass_is_answered() {
    let d = std::env::temp_dir().join(format!("overrust-deep-v09-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let ops = chain(20_000);
    let src = d.join("or.ow");
    std::fs::write(
        &src,
        format!(
            "variables {{ global: 0: a 1: b }}\nrule(\"r\") {{ event {{ Ongoing - Global; }} conditions {{ ({ops}) == True; }} actions {{ Global.b = {ops}; }} }}\n"
        ),
    )
    .unwrap();
    for flags in ["operand-order", "all"] {
        let out = d.join(format!("{flags}.ow"));
        let (code, err) = run(&["compile", "--experimental", flags], &src, &out);
        assert!(
            !err.contains("overflow") && !err.contains("panicked"),
            "{flags}: {err}"
        );
        match code {
            // It fits: the output must be valid Workshop text.
            Some(0) => {
                let (c, e) = run(&["check"], &out, &d.join("check.txt"));
                assert_eq!(c, Some(0), "{flags}: output does not check: {e}");
            }
            // It exceeds a limit: a diagnostic says which.
            Some(1) => assert!(err.contains("error[E"), "{flags}: {err}"),
            other => panic!("{flags}: exit {other:?}: {err}"),
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}
