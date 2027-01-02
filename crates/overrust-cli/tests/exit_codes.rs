//! The exit codes of docs/getting-started.md, for every command: 0 done, 1
//! the program or the check failed, 2 the command itself cannot run.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const GOOD: &str =
    "global n: Number;\nrule \"r\" { n = 1; }\n#[test]\nfn t() { assert_eq(1, 1); }\n";

/// Commands that take a program; the arguments that follow it.
const ON_A_PROGRAM: &[&str] = &[
    "compile",
    "check",
    "stats",
    "simulate",
    "cost",
    "explain",
    "test",
    "analyze",
    "fmt",
    "trace",
    "debug",
    "decompile",
    "migrate",
];

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("overrust-exit-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn code(dir: &Path, args: &[&str]) -> i32 {
    let out = Command::new(EXE)
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    out.status.code().unwrap_or(-1)
}

#[test]
fn every_command_on_a_program() {
    let dir = folder("program");
    for (name, text) in [
        ("good.ovr", GOOD),
        ("bad.ovr", "rule \"r\" { nope( }\n"),
        (
            "good.ow",
            "rule(\"r\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n}\n",
        ),
        ("bad.ow", "rule(\"r\")\n{\n\tevent\n"),
        ("good.opy", "rule \"r\":\n    @Event global\n    wait(1)\n"),
        ("bad.opy", "rule \"r\":\n    @Event global\n    nope(((\n"),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    for &c in ON_A_PROGRAM {
        let ext = match c {
            "decompile" => "ow",
            "migrate" => "opy",
            _ => "ovr",
        };
        let (good, bad, none) = (
            format!("good.{ext}"),
            format!("bad.{ext}"),
            format!("none.{ext}"),
        );
        // `fmt` writes: the file is as it would have it after the first run.
        assert_eq!(code(&dir, &[c, &good]), 0, "{c} on a program in order");
        assert_eq!(code(&dir, &[c, &bad]), 1, "{c} on a program with an error");
        assert_eq!(code(&dir, &[c, &none]), 2, "{c} on a file not there");
        assert_eq!(code(&dir, &[c, &good, "--no-such"]), 2, "{c} --no-such");
    }
    assert_eq!(code(&dir, &["compare", "good.ovr", "good.ovr"]), 0);
    assert_eq!(code(&dir, &["compare", "good.ovr", "bad.ovr"]), 2);
    assert_eq!(code(&dir, &["compare", "good.ovr", "none.ovr"]), 2);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn package_commands_outside_a_package() {
    let dir = folder("nopackage");
    for args in [
        &["fetch"][..],
        &["update"],
        &["tree"],
        &["remove", "kit"],
        &["add", "kit", "--path", "kit"],
    ] {
        assert_eq!(code(&dir, args), 2, "{args:?}");
    }
    // In a package, a name it does not have is the request that fails.
    assert_eq!(code(&dir, &["new", "pk"]), 0);
    assert_eq!(code(&dir.join("pk"), &["remove", "kit"]), 1);
    assert_eq!(code(&dir, &["new", "pk"]), 1, "the folder is there");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An option only some commands take is in the help of each of them.
#[test]
fn the_help_lists_what_the_commands_take() {
    let args = include_str!("../src/args.rs").replace([' ', '\n', '\r'], "");
    let mut seen = 0;
    for part in args.split("only.push((\"").skip(1) {
        let (option, rest) = part.split_once('"').unwrap();
        let Some((list, _)) = rest.split_once("))") else {
            continue;
        };
        for command in list.split("Command::").skip(1) {
            let command: String = command
                .chars()
                .take_while(char::is_ascii_alphabetic)
                .collect::<String>()
                .to_lowercase();
            let out = Command::new(EXE).args(["help", &command]).output().unwrap();
            if !out.status.success() {
                continue;
            }
            let help = String::from_utf8_lossy(&out.stdout).into_owned();
            let listed = help
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .any(|w| w == option);
            assert!(listed, "`overrust help {command}` does not list {option}");
            seen += 1;
        }
    }
    assert!(seen > 20, "only {seen} options found in args.rs");
}
