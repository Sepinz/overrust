//! The standard library's own tests: every program in
//! `crates/overrust-compiler/std/tests` passes `overrust test`, and every
//! module has a test program.

use std::path::PathBuf;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../overrust-compiler/std")
}

#[test]
fn every_standard_module_passes_its_tests() {
    let mut ran = Vec::new();
    for e in std::fs::read_dir(dir().join("tests")).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "ovr") {
            continue;
        }
        let o = Command::new(EXE).arg("test").arg(&p).output().unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(
            o.status.success() && out.contains("test result: ok"),
            "{}:\n{out}\n{}",
            p.display(),
            String::from_utf8_lossy(&o.stderr)
        );
        ran.push(p.file_stem().unwrap().to_string_lossy().into_owned());
    }
    // `hud` only creates HUDs, which the simulator records but does not
    // show; its programs are checked to compile in `std_compiles` below.
    for e in std::fs::read_dir(dir()).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "ovr") {
            let m = p.file_stem().unwrap().to_string_lossy().into_owned();
            assert!(
                m == "hud" || ran.contains(&m),
                "std::{m} has no test program in std/tests"
            );
        }
    }
}

#[test]
fn std_hud_compiles_to_live_huds_without_variables() {
    let src = "use std::timer::Countdown;\n\
               global clock: Countdown = Countdown::done();\n\
               rule \"HUD\" {\n\
                   clock.show(\"Time\");\n\
                   std::hud::team_scores();\n\
                   std::hud::players_alive();\n\
                   std::hud::match_time();\n\
               }\n";
    let p = std::env::temp_dir().join(format!("overrust-std-hud-{}.ovr", std::process::id()));
    std::fs::write(&p, src).unwrap();
    let o = Command::new(EXE).arg("compile").arg(&p).output().unwrap();
    let _ = std::fs::remove_file(&p);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(out.matches("Create HUD Text(").count(), 4, "{out}");
    // The countdown HUD reads the variable, not a copy of it.
    assert!(
        out.contains("Global.clock_end - Total Time Elapsed"),
        "{out}"
    );
    // One variable: the countdown's end. No copies of arguments.
    let globals = out
        .split("player:")
        .next()
        .unwrap_or("")
        .matches(": ")
        .count();
    assert_eq!(globals, 1, "{out}");
}
