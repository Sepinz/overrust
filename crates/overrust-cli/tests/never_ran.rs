//! `simulate` and `compare` name the rules whose event never happened, on
//! standard error only: the reports on standard output do not change.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The default world has nobody leave: the two programs differ only there.
fn program(dir: &Path, name: &str, tag: u32) -> PathBuf {
    let path = dir.join(name);
    let text = format!(
        "variables {{ global: 0: a }}\n\
         rule(\"left\") {{ event {{ Player Left Match; All; All; }} \
         actions {{ Global.a = {tag}; }} }}\n\
         rule(\"each\") {{ event {{ Ongoing - Each Player; All; All; }} \
         actions {{ Global.a = 3; }} }}\n"
    );
    std::fs::write(&path, text).unwrap();
    path
}

fn run(args: &[&str], files: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_overrust"))
        .args(args)
        .args(files)
        .output()
        .unwrap()
}

#[test]
fn a_rule_whose_event_never_happened_is_named_on_standard_error() {
    let dir = std::env::temp_dir().join(format!("overrust-never-ran-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (program(&dir, "a.ow", 1), program(&dir, "b.ow", 2));
    let files: [&[&Path]; 2] = [&[&a], &[&a, &b]];
    for (args, files) in [["simulate"], ["compare"]].iter().zip(files) {
        let o = run(args, files);
        let (out, err) = (
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr),
        );
        assert!(o.status.success(), "{args:?}: {out}{err}");
        assert!(err.contains("event never happened"), "{args:?}: {err}");
        assert!(err.contains("\"left\" (Player Left Match)"), "{err}");
        assert!(!err.contains("\"each\""), "{err}");
        assert!(!out.contains("never happened"), "{out}");
    }
    // JSON on standard output stays JSON.
    let o = run(&["simulate", "--json"], &[&a]);
    assert!(String::from_utf8_lossy(&o.stdout).starts_with('{'));
    std::fs::remove_dir_all(&dir).unwrap();
}
