//! The command line's day-to-day conveniences: repeated diagnostics are
//! grouped, `compile --copy` fills the clipboard, and `watch` compiles again
//! when a file changes.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const GOOD: &str = "global a: Number = 0;\nrule \"R\" {\n    a = 1;\n}\n";
/// Longer than `GOOD`, so that a change is seen by size alone.
const GOOD_TOO: &str = "global a: Number = 0;\nrule \"R\" {\n    a = 1;\n    a = 22;\n}\n";
const BAD: &str = "global a: Number = 0;\nrule \"R\" {\n    nope();\n}\n";

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-dx-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Saves `text` as `path` in one step, by renaming a finished file over it,
/// as editors that save safely do. A plain write empties the file first, and
/// a round that compiled the empty file in between is a different test.
fn save(path: &Path, text: &str) {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).unwrap();
    let start = Instant::now();
    // Windows refuses the rename while the watcher has the file open.
    while let Err(e) = std::fs::rename(&tmp, path) {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "cannot save {}: {e}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Out {
    ok: bool,
    stdout: String,
    stderr: String,
}

fn run(args: &[&str], file: &Path, env: &[(&str, &str)]) -> Out {
    let mut c = Command::new(EXE);
    c.args(args).arg(file).env("NO_COLOR", "1");
    for (k, v) in env {
        c.env(k, v);
    }
    let o = c.output().unwrap();
    Out {
        ok: o.status.success(),
        stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

/// A program with `n` calls of one unknown function.
fn many_errors(n: usize) -> String {
    let calls = "    nope();\n".repeat(n);
    format!("rule \"R\" {{\n{calls}}}\n")
}

#[test]
fn repeated_diagnostics_are_grouped_by_code() {
    let d = scratch("group");
    let f = d.join("m.ovr");
    std::fs::write(&f, many_errors(10)).unwrap();
    let o = run(&["check"], &f, &[]);
    assert!(!o.ok);
    assert_eq!(o.stderr.matches("cannot find function `nope`").count(), 3);
    assert!(
        o.stderr.contains("and 7 more errors like this (E0443)"),
        "{}",
        o.stderr
    );
    // The total still counts every error.
    assert!(o.stderr.contains("failed with 10 errors"), "{}", o.stderr);
}

#[test]
fn every_diagnostic_can_be_asked_for() {
    let d = scratch("all");
    let f = d.join("m.ovr");
    std::fs::write(&f, many_errors(10)).unwrap();
    let o = run(&["check", "--all-diagnostics"], &f, &[]);
    assert_eq!(o.stderr.matches("cannot find function `nope`").count(), 10);
    assert!(!o.stderr.contains("more errors like this"));
    // JSON output is complete without asking.
    let o = run(&["check", "--message-format", "json"], &f, &[]);
    assert_eq!(o.stderr.matches("\"E0443\"").count(), 10, "{}", o.stderr);
}

#[test]
fn copy_replaces_the_output_on_the_terminal() {
    let d = scratch("copy");
    let f = d.join("m.ovr");
    std::fs::write(&f, GOOD).unwrap();
    // `sort` reads standard input: it stands for the clipboard's tool.
    let o = run(
        &["compile", "--copy"],
        &f,
        &[("OVERRUST_CLIPBOARD", "sort")],
    );
    assert!(o.ok, "{}", o.stderr);
    assert_eq!(o.stdout, "", "nothing is printed");
    assert!(
        o.stderr.contains("to the clipboard with sort"),
        "{}",
        o.stderr
    );
    // `-o -` asks for both.
    let o = run(
        &["compile", "--copy", "-o", "-"],
        &f,
        &[("OVERRUST_CLIPBOARD", "sort")],
    );
    assert!(o.ok && o.stdout.contains("rule"), "{}", o.stdout);
}

#[test]
fn copy_fails_clearly_without_a_tool() {
    let d = scratch("copy-fail");
    let f = d.join("m.ovr");
    std::fs::write(&f, GOOD).unwrap();
    let o = run(
        &["compile", "--copy"],
        &f,
        &[("OVERRUST_CLIPBOARD", "overrust-no-such-clipboard")],
    );
    assert!(!o.ok);
    assert!(
        o.stderr.contains("error: --copy:") && o.stderr.contains("overrust-no-such-clipboard"),
        "{}",
        o.stderr
    );
}

#[test]
fn copy_is_for_compile_and_watch() {
    let d = scratch("copy-where");
    let f = d.join("m.ovr");
    std::fs::write(&f, GOOD).unwrap();
    let o = run(&["check", "--copy"], &f, &[]);
    assert!(
        !o.ok && o.stderr.contains("does not take `--copy`"),
        "{}",
        o.stderr
    );
}

/// A running `overrust watch`, with what it has written to standard error.
struct Watch {
    child: Child,
    err: Arc<Mutex<String>>,
}

impl Watch {
    fn start(file: &Path, out: &Path) -> Watch {
        let mut child = Command::new(EXE)
            .args(["watch", "--poll", "20", "-o"])
            .arg(out)
            .arg(file)
            .env("NO_COLOR", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let err = Arc::new(Mutex::new(String::new()));
        let sink = err.clone();
        let stderr = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut s = sink.lock().unwrap();
                s.push_str(&line);
                s.push('\n');
            }
        });
        Watch { child, err }
    }

    /// Waits until `done` holds of what has been written to standard error.
    fn wait_for(&self, what: &str, done: impl Fn(&str) -> bool) -> String {
        let start = Instant::now();
        loop {
            let s = self.err.lock().unwrap().clone();
            if done(&s) {
                return s;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "timed out waiting for {what}; stderr so far:\n{s}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn watch_compiles_again_when_the_file_changes() {
    let d = scratch("watch");
    let f = d.join("w.ovr");
    let out = d.join("out.txt");
    std::fs::write(&f, GOOD).unwrap();
    let w = Watch::start(&f, &out);
    w.wait_for("the first round", |s| s.matches("watch: ok").count() == 1);
    let first = std::fs::read_to_string(&out).unwrap();
    assert!(first.contains("rule"), "{first}");

    // A change that compiles writes the new output.
    save(&f, GOOD_TOO);
    w.wait_for("the second round", |s| s.matches("watch: ok").count() == 2);
    let second = std::fs::read_to_string(&out).unwrap();
    assert_ne!(first, second);

    // A change that does not compile reports it and leaves the output.
    save(&f, BAD);
    let err = w.wait_for("the failed round", |s| s.contains("watch: failed"));
    assert!(err.contains("cannot find function `nope`"), "{err}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), second);

    // And fixing it compiles again.
    save(&f, GOOD);
    w.wait_for("the fixed round", |s| s.matches("watch: ok").count() == 3);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), first);
}

#[test]
fn watch_needs_a_file_not_standard_input() {
    let o = Command::new(EXE).args(["watch", "-"]).output().unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("`watch` needs a file"));
}

#[test]
fn the_help_covers_the_new_commands_and_options() {
    let help = |a: &[&str]| {
        let o = Command::new(EXE).args(a).output().unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    let usage = help(&["--help"]);
    assert!(usage.contains("watch "), "{usage}");
    assert!(help(&["help", "watch"]).contains("--poll"));
    assert!(help(&["watch", "--help"]).starts_with("overrust watch"));
    assert!(help(&["help", "compile"]).contains("--copy"));
    assert!(help(&["help", "check"]).contains("--all-diagnostics"));
}
