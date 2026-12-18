//! `check` and `compile` refuse Workshop text the game refuses at import:
//! a subroutine defined by two rules (E0506) and a Workshop setting
//! written twice (E0507), seen 2026-12-17. rc.5 `check` passed both.

use std::path::PathBuf;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

/// A folder of its own for each test: tests run on threads of one process.
fn scratch(test: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "overrust-import-unique-{}-{test}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(args: &[&str]) -> (bool, String) {
    let o = Command::new(EXE)
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

const TEXT: &str = "variables\n{\n\tglobal:\n\t\t0: a\n}\n\nsubroutines\n{\n\t0: f\n}\n\n\
rule(\"one\")\n{\n\tevent\n\t{\n\t\tSubroutine;\n\t\tf;\n\t}\n\n\tactions\n\t{\n\t\tGlobal.a = 1;\n\t}\n}\n\n\
rule(\"two\")\n{\n\tevent\n\t{\n\t\tSubroutine;\n\t\tf;\n\t}\n\n\tactions\n\t{\n\
\t\tGlobal.a = Workshop Setting Integer(Custom String(\"c\"), Custom String(\"S1\"), 5, 0, 100, 0);\n\
\t\tGlobal.a = Workshop Setting Integer(Custom String(\"c\"), Custom String(\"S1\"), 5, 0, 100, 0);\n\t}\n}\n";

#[test]
fn check_and_compile_refuse_workshop_text_the_game_refuses() {
    let d = scratch("refuse");
    let f = d.join("z.ow");
    std::fs::write(&f, TEXT).unwrap();
    let f = f.to_string_lossy().into_owned();
    for cmd in ["check", "compile"] {
        let (ok, err) = run(&[cmd, &f]);
        assert!(!ok, "{cmd}: {err}");
        assert!(err.contains("error[E0506]"), "{cmd}: {err}");
        assert!(err.contains("error[E0507]"), "{cmd}: {err}");
        assert!(
            err.contains("Multiple rules define the same subroutine"),
            "{cmd}: {err}"
        );
    }
    // With one rule for `f` and the setting written once, it is taken.
    let fixed = TEXT.replace(
            "\t\tGlobal.a = Workshop Setting Integer(Custom String(\"c\"), Custom String(\"S1\"), 5, 0, 100, 0);\n\t}",
            "\t}",
        );
    let one = fixed.find("rule(\"one\")").unwrap();
    let two = fixed.find("rule(\"two\")").unwrap();
    let fixed = format!("{}{}", &fixed[..one], &fixed[two..]);
    let g = d.join("ok.ow");
    std::fs::write(&g, fixed).unwrap();
    let (ok, err) = run(&["check", &g.to_string_lossy()]);
    assert!(ok, "{err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Review repro g2.ovr: a setting inlined twice into one rule. The
/// optimised build reads it once; the unoptimised one writes it twice.
const G2: &str = "global a: Number = 0;\nglobal b: Number = 0;\n\
fn s1() -> Number { workshop_setting_integer(\"c\", \"S1 value\", 5, 0, 100, 0) }\n\
rule \"one\" { a = s1(); b = s1(); }\n";

/// Builds only looked at, never given out, are not refused: `explain`'s
/// unoptimised and pass-off baselines and `simulate --no-opt`. `compile
/// --no-opt` is: its output can be pasted.
#[test]
fn baselines_that_are_never_given_out_are_not_refused() {
    let d = scratch("baselines");
    let f = d.join("g2.ovr");
    std::fs::write(&f, G2).unwrap();
    let f = f.to_string_lossy().into_owned();
    for args in [
        &["explain", &f][..],
        &["simulate", "--no-opt", "--seconds", "1", &f][..],
        &["compile", &f][..],
    ] {
        let (ok, err) = run(args);
        assert!(ok, "{args:?}: {err}");
        assert!(!err.contains("E0507"), "{args:?}: {err}");
    }
    let (ok, err) = run(&["compile", "--no-opt", &f]);
    assert!(!ok, "{err}");
    assert!(err.contains("error[E0507]"), "{err}");
}
