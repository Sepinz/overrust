//! Every OverRust sample of the public pages compiles (1.0 audit, A8). Most
//! samples are excerpts: a statement or two, or a name the text around them
//! explains. `CONTEXT` says what such a sample needs; what is left out as
//! `...` is taken out. docs/tutorial.md, docs/std/entity.md and
//! docs/std/ui.md have tests of their own, which also run what they show.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");
const PAGES: [&str; 7] = [
    "README.md",
    "docs/getting-started.md",
    "docs/language.md",
    "docs/testing.md",
    "docs/packages.md",
    "docs/diagnostics.md",
    "docs/std.md",
];

/// Words of a sample, the items it needs, and what comes before its
/// statements in the rule they are put in.
const CONTEXT: &[(&str, &str, &str)] = &[
    ("#[subroutine] fn spawn(p: Player", "", ""),
    ("rule \"Heal on kill\"", "player kills: Number;", ""),
    (
        "gs.kills = (gs as Any).kills + 5;",
        "player kills: Number;",
        "let gs = all_players();",
    ),
    ("/// Reset the round", "global round: Number;", ""),
    (
        "let x = 5;                 // locals",
        "global arr: [Number] = []; global grid: [[Number]] = []; global round: Number;\n\
         global i: Number; player j: Number; global c: Bool; global d: Bool;\n\
         fn a() { wait(1); } fn b() { wait(2); } fn stop() { wait(3); }",
        "let v = 1; let p = host_player(); let j = 0;",
    ),
    ("fn cheer()", "global rounds: Number;", ""),
    (
        "fn count_where",
        "global scores: [Number] = []; global limit: Number;",
        "",
    ),
    (
        "let n = largest(3, 9);",
        "global players: [Player] = [];",
        "",
    ),
    (
        "trait Scored {",
        "struct Zone { radius: Number }\ntrait Weighted { fn weight(self) -> Number; }\n\
         global zone_a: Zone; global zone_b: Zone;",
        "",
    ),
    ("fn flat(self) -> Self", "", "let p = host_player();"),
    ("amount;\n}\nrule \"Kill\"", "player coins: Number;", ""),
    (
        "state = State::Chasing",
        "global cooling: Number;\nfn start_chase() { wait(1); }",
        "",
    ),
    (
        "use kit::{start_round, Mode as KitMode};",
        "global score: Number;",
        "",
    ),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A mode with a package `kit`, which the samples about packages name.
fn project() -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-docs-{}", std::process::id()));
    std::fs::create_dir_all(d.join("kit")).unwrap();
    let write = |p: &str, t: &str| std::fs::write(d.join(p), t).unwrap();
    write(
        "overrust.toml",
        "[package]\nname = \"docs\"\nversion = \"0.1.0\"\n\n[dependencies]\nkit = { path = \"kit\" }\n",
    );
    write(
        "kit/overrust.toml",
        "[package]\nname = \"kit\"\nversion = \"0.1.0\"\n",
    );
    write(
        "kit/lib.ovr",
        "pub struct Countdown { left: Number }\npub enum Mode { Easy, Hard }\n\
         pub fn start_round(seconds: Number) { wait(seconds); }\n\
         pub fn announce(text: String) { big_message(all_players(), text); }\n",
    );
    write("util.ovr", "");
    d
}

/// The samples of a page, with the line each begins on.
fn samples(page: &str) -> Vec<(usize, String)> {
    let text = std::fs::read_to_string(root().join(page)).unwrap();
    let mut out = Vec::new();
    let mut open: Option<(usize, usize, String)> = None;
    for (n, line) in text.lines().enumerate() {
        let indent = line.len() - line.trim_start().len();
        match &mut open {
            None if line.trim_start().starts_with("```rust") => {
                open = Some((n + 1, indent, String::new()));
            }
            None => {}
            Some(_) if line.trim() == "```" => {
                let (at, _, sample) = open.take().unwrap();
                out.push((at, sample));
            }
            Some((_, indent, sample)) => {
                sample.push_str(line.get(*indent..).unwrap_or(""));
                sample.push('\n');
            }
        }
    }
    out
}

/// A sample's items, and its statements: pieces end where a line leaves no
/// bracket open.
fn split(sample: &str) -> (String, String) {
    const ITEMS: [&str; 15] = [
        "fn ",
        "pub ",
        "struct ",
        "impl ",
        "impl<",
        "trait ",
        "enum ",
        "global ",
        "player ",
        "const ",
        "rule ",
        "use ",
        "mod ",
        "settings ",
        "#[",
    ];
    let (mut items, mut body, mut piece) = (String::new(), String::new(), String::new());
    let mut depth = 0i32;
    for line in sample.lines() {
        let code = line.split("//").next().unwrap();
        depth += code.matches(['{', '(', '[']).count() as i32;
        depth -= code.matches(['}', ')', ']']).count() as i32;
        piece.push_str(line);
        piece.push('\n');
        let attribute = code.trim_start().starts_with("#[") && code.trim_end().ends_with(']');
        if depth == 0 && !attribute && !code.trim().is_empty() {
            let first = piece
                .lines()
                .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//"))
                .unwrap_or("");
            let statement = first.starts_with("#[disabled]") && !piece.contains("rule ");
            let item = !statement && ITEMS.iter().any(|i| first.starts_with(i));
            (if item { &mut items } else { &mut body }).push_str(&piece);
            piece.clear();
        }
    }
    (items, body + &piece)
}

fn program(sample: &str) -> String {
    let sample = sample
        .replace("-> Number { ... }", "-> Number { 0 }")
        .replace(
            "on event(filters) when cond { ... }",
            "when is_game_in_progress() { }",
        )
        .replace("settings { ... }", "settings { main { } }")
        .replace("{ ... }", "{ }")
        .replace("...\n", "\n");
    let (mut items, body) = split(&sample);
    let mut before = "";
    for (words, needs, first) in CONTEXT {
        if sample.contains(words) {
            items = format!("{needs}\n{items}");
            before = first;
        }
    }
    if body.trim().is_empty() {
        return items;
    }
    format!(
        "{items}\nrule \"sample\" on each_player(team: All, player: All) {{\n{before}\n{body}}}\n"
    )
}

#[test]
fn every_sample_of_the_public_pages_compiles() {
    let d = project();
    let mut wrong = Vec::new();
    let mut count = 0;
    for page in PAGES {
        for (line, sample) in samples(page) {
            count += 1;
            let text = program(&sample);
            std::fs::write(d.join("main.ovr"), &text).unwrap();
            let out = Command::new(EXE)
                .args(["check", "--offline"])
                .current_dir(&d)
                .output()
                .unwrap();
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr);
                wrong.push(format!("{page}:{line}\n{err}"));
            }
        }
    }
    assert!(count >= 25, "only {count} samples found");
    assert!(
        wrong.is_empty(),
        "{} of {count}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
