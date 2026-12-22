//! `analyze --deny LEVEL` fails on findings of that level or surer.

use std::path::PathBuf;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

/// From least to most sure.
const LEVELS: [&str; 4] = ["heuristic", "possible", "simulated", "proven"];

/// A loop that never waits: one proven finding (W0601).
const PROVEN: &str = "While(True);\n\t\t\tGlobal.x += 1;\n\t\tEnd;";
/// A rule that starts over for one value of `x`: a possible finding.
const POSSIBLE: &str = "Global.y = Global.x;\n\t\tLoop If(Global.x == 1);";
/// Nothing to find.
const CLEAN: &str = "Global.x = 1;";

/// Writes `text` as `file` in this run's own scratch folder.
fn write(file: &str, text: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-deny-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join(file);
    std::fs::write(&f, text).unwrap();
    f
}

fn program(name: &str, actions: &str) -> PathBuf {
    write(
        &format!("{name}.ow"),
        &format!(
            "variables\n{{\n\tglobal:\n\t\t0: x\n\t\t1: y\n}}\n\nrule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n\t\t{actions}\n\t}}\n}}\n"
        ),
    )
}

/// Whether `analyze` succeeds, and its output.
fn analyze(file: &PathBuf, flags: &[&str], deny: Option<&str>) -> (bool, String) {
    let mut c = Command::new(EXE);
    c.arg("analyze").arg(file).args(flags);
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
    // The levels that fail, by the finding the program has.
    let cases = [
        ("proven", PROVEN, "1 proven, 0 possible", 4),
        ("possible", POSSIBLE, "0 proven, 1 possible", 2),
        ("clean", CLEAN, "0 proven, 0 possible", 0),
    ];
    for (name, actions, summary, failing) in cases {
        let f = program(name, actions);
        let (ok, text) = analyze(&f, &[], None);
        assert!(ok && text.contains(summary), "{name}: {text}");
        for (i, level) in LEVELS.into_iter().enumerate() {
            let (ok, text) = analyze(&f, &[], Some(level));
            assert_eq!(ok, i >= failing, "{name}, --deny {level}: {text}");
        }
        std::fs::remove_file(&f).unwrap();
    }
}

#[test]
fn deny_counts_findings_only_a_flag_reports() {
    // A long stretch of work is a heuristic, reported with `--all`; heavy
    // actions in one tick are found by playing the program.
    let cases = [
        (
            "heuristic",
            "global n = 0;\nrule \"r\" { for i in 0..3000 { n += i; } }\n",
            "--all",
            1,
        ),
        (
            "simulated",
            "rule \"r\" { for i in 0..40 { create_hud_text(all_players(), header: \"x\"); } }\n",
            "--simulate",
            3,
        ),
    ];
    for (name, source, flag, failing) in cases {
        let f = write(&format!("{name}.ovr"), source);
        for (i, level) in LEVELS.into_iter().enumerate() {
            let (ok, text) = analyze(&f, &[flag], Some(level));
            assert!(text.contains(&format!("] {name}:")), "{name}: {text}");
            assert_eq!(ok, i >= failing, "{name}, --deny {level}: {text}");
        }
        std::fs::remove_file(&f).unwrap();
    }
}
