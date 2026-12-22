//! `analyze --deny LEVEL` fails on findings of that level or surer.

use std::path::PathBuf;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

/// A loop that never waits: one proven finding (W0601).
const PROVEN: &str = "While(True);\n\t\t\tGlobal.x += 1;\n\t\tEnd;";
/// A rule that starts over for one value of `x`: a possible finding.
const POSSIBLE: &str = "Global.y = Global.x;\n\t\tLoop If(Global.x == 1);";
/// Nothing to find.
const CLEAN: &str = "Global.x = 1;";

fn program(name: &str, actions: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-deny-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join(format!("{name}.ow"));
    std::fs::write(
        &f,
        format!(
            "variables\n{{\n\tglobal:\n\t\t0: x\n\t\t1: y\n}}\n\nrule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n\t\t{actions}\n\t}}\n}}\n"
        ),
    )
    .unwrap();
    f
}

/// Whether `analyze` succeeds, and its output.
fn analyze(file: &PathBuf, deny: Option<&str>) -> (bool, String) {
    let mut c = Command::new(EXE);
    c.arg("analyze").arg(file);
    if let Some(level) = deny {
        c.args(["--deny", level]);
    }
    let out = c.output().unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.success(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

#[test]
fn deny_fails_on_its_level_and_surer() {
    let levels = ["heuristic", "possible", "simulated", "proven"];
    // The levels that fail, by the finding the program has.
    let cases = [
        ("proven", PROVEN, "1 proven, 0 possible", 4),
        ("possible", POSSIBLE, "0 proven, 1 possible", 2),
        ("clean", CLEAN, "0 proven, 0 possible", 0),
    ];
    for (name, actions, summary, failing) in cases {
        let f = program(name, actions);
        let (ok, text) = analyze(&f, None);
        assert!(ok && text.contains(summary), "{name}: {text}");
        for (i, level) in levels.into_iter().enumerate() {
            let (ok, text) = analyze(&f, Some(level));
            assert_eq!(ok, i >= failing, "{name}, --deny {level}: {text}");
        }
        std::fs::remove_file(&f).unwrap();
    }
}
