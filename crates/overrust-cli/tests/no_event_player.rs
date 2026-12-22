//! `trace` and `compare` with `--no-opt` run a build that may keep a value
//! on an event player a global rule does not have: they say so (E0504).

use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

#[test]
fn unoptimised_runs_say_that_values_have_no_player() {
    let dir = std::env::temp_dir().join(format!("overrust-no-player-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("m.ovr");
    std::fs::write(
        &f,
        "global seen: Number = -1; global feed: Number = 5;
         #[subroutine(player)] fn show() { let k = feed; seen = k; }
         rule \"g\" { wait(1); show(); }",
    )
    .unwrap();
    let said = |args: &[&str], files: usize| {
        let mut c = Command::new(EXE);
        let out = c.args(args).args(vec![&f; files]).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{args:?}: {err}");
        err.contains("warning[E0504]")
    };
    assert!(said(&["trace", "--no-opt"], 1));
    assert!(said(&["compare", "--no-opt"], 2));
    // The program as compiled keeps nothing there.
    assert!(!said(&["trace"], 1));
    assert!(!said(&["compare"], 2));
    let _ = std::fs::remove_dir_all(&dir);
}
