//! `check` and `compile` refuse Workshop text the game refuses at import:
//! a subroutine defined by two rules (E0506) and a Workshop setting
//! written twice (E0507), seen 2026-12-17. rc.5 `check` passed both.

use std::path::PathBuf;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn scratch() -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-import-unique-{}", std::process::id()));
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
    let d = scratch();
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
