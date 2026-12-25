//! Compiling a program for debugging: the build the debugger runs, its
//! map, and the world it runs in.
//!
//! The build is the one `compile` makes, with the same options, plus the
//! debug information (which changes nothing in the output: see the test
//! `debug_info_changes_no_output`). A test is built as `overrust test`
//! builds it, and runs in the same world.

use crate::engine::Launch;
use crate::map::DebugMap;
use overrust_compiler::goal::Goal;
use overrust_compiler::lower::{TEST_RULE, TestInfo};
use overrust_compiler::{Compilation, FileLoader, Options, compile};
use overrust_json::Json;
use overrust_syntax::diag::{RenderOptions, render};
use overrust_syntax::{Diagnostics, Severity, SourceMap};
use overrust_workshop::Program;
use overrust_workshop::sim::{Config, SimPlayer, TICK};
use std::sync::Arc;

/// Players in a test's match unless it says otherwise: two in each team.
pub const DEFAULT_PLAYERS: u8 = overrust_compiler::lower::DEFAULT_TEST_PLAYERS;
/// Seed of a test that names none.
pub const DEFAULT_SEED: u64 = 0x5eed;

/// What to debug.
#[derive(Clone, Debug, Default)]
pub struct Target {
    /// Run this `#[test]` (by name) in the test world, until it ends.
    pub test: Option<String>,
    /// Seconds of game to run (default 60; a test's own limit wins).
    pub seconds: Option<f64>,
    pub seed: Option<u64>,
    pub stop_on_entry: bool,
    /// Compiler options (as `compile` takes them).
    pub optimize: bool,
    /// `--goal`, as `compile` takes it.
    pub goal: Goal,
    /// `--experimental`, as `compile` takes it.
    pub experimental: overrust_compiler::experimental::Experimental,
}

impl Target {
    /// The target the arguments of a debug adapter's `launch` name.
    pub fn of_launch(args: &Json) -> Result<Target, String> {
        Ok(Target {
            test: args.get("test").as_str().map(str::to_string),
            seconds: args.get("seconds").as_f64(),
            seed: args.get("seed").as_f64().map(|s| s as u64),
            stop_on_entry: args.get("stopOnEntry").as_bool().unwrap_or(false),
            optimize: args.get("optimize").as_bool().unwrap_or(true),
            goal: launch_goal(args.get("goal"))?,
            ..Target::default()
        })
    }
}

/// The `goal` of a launch, as `--goal` takes it: a name or a number.
fn launch_goal(v: &Json) -> Result<Goal, String> {
    let goal = match (v, v.as_str(), v.as_f64()) {
        (Json::Null, ..) => Some(Goal::default()),
        (_, Some(s), _) => Goal::parse(s),
        (_, _, Some(n)) => Goal::parse(&n.to_string()),
        _ => None,
    };
    goal.ok_or_else(|| {
        format!(
            "`goal` (in VS Code, the `overrust.goal` setting unless the launch \
             has its own) takes size, balanced, speed or a number, not `{v}`"
        )
    })
}

/// A program ready to debug.
pub struct Prepared {
    pub launch: Launch,
    /// The compiled Workshop text (as `compile` writes it).
    pub output: String,
    /// Warnings of the build, rendered.
    pub warnings: Vec<String>,
}

/// The world a test runs in: its players, seed and time limit, and no
/// events but those the program's actions cause (unless it asks for
/// random ones). `overrust test` runs tests in the same world.
pub fn test_world(t: &TestInfo, seconds: f64, seed: Option<u64>) -> Config {
    let n = t.players.unwrap_or(DEFAULT_PLAYERS);
    // Alternate teams: Team 1 slot 0, Team 2 slot 0, Team 1 slot 1, ...
    let players = (0..n)
        .map(|k| {
            let (team, slot) = (1 + k % 2, k / 2);
            SimPlayer::new(
                slot,
                team,
                u16::from(k),
                [
                    10.0 * f64::from(team) + 3.0 * f64::from(slot),
                    0.0,
                    5.0 * f64::from(slot) - 7.0,
                ],
            )
        })
        .collect();
    let seconds = t.seconds.unwrap_or(seconds);
    let events = t.events.unwrap_or(0);
    Config {
        ticks: ticks(seconds),
        players,
        seed: seed.or(t.seed).unwrap_or(DEFAULT_SEED),
        event_period: events,
        rare_event_period: events,
        death_period: 0,
        scripted: true,
        ..Config::default()
    }
}

fn ticks(seconds: f64) -> u32 {
    (seconds / TICK).round().clamp(1.0, 1e7) as u32
}

/// Is this Workshop text (rather than OverRust): by extension, else by
/// what only Workshop text has. Both languages can open with a `settings`
/// block (OverRust copies the Workshop's lobby settings as written, and
/// `overrust new` starts with one), so the opening word does not decide:
/// a Workshop rule is `rule("...")`, an OverRust one `rule "..." {`, and
/// only the Workshop declares `variables` or `subroutines` blocks.
pub fn is_workshop(path: &str, text: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if ["ow", "txt", "workshop"].contains(&ext.as_str()) {
        return true;
    }
    if ext == "ovr" {
        return false;
    }
    let text = blank(text.trim_start_matches('\u{feff}'));
    let text = text.as_str();
    // The first item must be one the game writes: a file that opens with
    // anything else (`fn`, `global`, a `use`) is not a paste, whatever a
    // later line looks like.
    let first = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .find(|w| !w.is_empty());
    if !matches!(
        first,
        Some("settings" | "variables" | "subroutines" | "rule" | "disabled")
    ) {
        return false;
    }
    let marked = text.lines().any(|line| {
        let l = line.trim_start();
        let l = l.strip_prefix("disabled").map_or(l, str::trim_start);
        let block = |w: &str| {
            l.strip_prefix(w)
                .is_some_and(|r| r.trim().is_empty() || r.trim_start().starts_with('{'))
        };
        l.strip_prefix("rule")
            .and_then(|r| r.trim_start().strip_prefix('('))
            .is_some_and(|r| r.trim_start().starts_with('"'))
            || (line.starts_with(l) && (block("variables") || block("subroutines")))
    });
    marked || settings_only(text)
}

/// `text` with its comments (`// ...`, `/* ... */` anywhere on a line,
/// across lines) and the insides of its string literals made blank, line
/// breaks and the quotes kept: what is left is code, whichever language.
fn blank(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                out.push('"');
                while let Some(d) = it.next() {
                    match d {
                        '\\' => {
                            out.push(' ');
                            if let Some(e) = it.next() {
                                out.push(if e == '\n' { '\n' } else { ' ' });
                            }
                        }
                        '"' => {
                            out.push('"');
                            break;
                        }
                        '\n' => out.push('\n'),
                        _ => out.push(' '),
                    }
                }
            }
            '/' if it.peek() == Some(&'/') => {
                while it.peek().is_some_and(|&d| d != '\n') {
                    it.next();
                    out.push(' ');
                }
                out.push(' ');
            }
            '/' if it.peek() == Some(&'*') => {
                it.next();
                out.push_str("  ");
                let mut prev = ' ';
                for d in it.by_ref() {
                    out.push(if d == '\n' { '\n' } else { ' ' });
                    if prev == '*' && d == '/' {
                        break;
                    }
                    prev = d;
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// A paste of the Workshop's lobby settings alone: one `settings { ... }`
/// block and nothing else. OverRust accepts the same block, but a file
/// that is only that is a settings paste.
fn settings_only(text: &str) -> bool {
    let Some(rest) = text.trim_start().strip_prefix("settings") else {
        return false;
    };
    let rest = rest.trim_start();
    if !rest.starts_with('{') {
        return false;
    }
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for (i, c) in rest.char_indices() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return rest[i + 1..].trim().is_empty();
                }
            }
            _ => {}
        }
    }
    false
}

/// What the debugger says when it runs a test: its build is not the one
/// `overrust test` runs.
pub const TEST_BUILD_NOTE: &str = "note: the debugger runs this test compiled with the whole program, \
     with debug information; `overrust test` runs it on the mode exactly as `compile` gives it, \
     so the mode's rules here may differ from what ships";

/// Compiles (or reads) a program for debugging.
pub fn prepare(
    path: &str,
    text: String,
    loader: &dyn FileLoader,
    target: &Target,
) -> Result<Prepared, String> {
    if is_workshop(path, &text) {
        return workshop(path, text, target);
    }
    let seconds = target.seconds.unwrap_or(60.0);
    let mut sm = SourceMap::new();
    let root = sm.add(path.to_string(), text);
    let opts = |test| Options {
        optimize: target.optimize,
        // The unoptimised build is run, never given out.
        unshipped: !target.optimize,
        goal: target.goal,
        experimental: target.experimental,
        debug_info: true,
        test,
        ..Options::default()
    };
    let (c, cfg, until_name) = match &target.test {
        None => {
            let c = compile(&mut sm, root, loader, opts(None));
            let cfg = Config {
                ticks: ticks(seconds),
                seed: target.seed.unwrap_or(Config::default().seed),
                ..Config::default()
            };
            (c, cfg, None)
        }
        Some(name) => {
            // The tests are known after a first build.
            let first = compile(&mut sm, root, loader, opts(None));
            failed(&first, &sm)?;
            let Some(i) = first.tests.iter().position(|t| t.name == *name) else {
                let names: Vec<&str> = first.tests.iter().map(|t| t.name.as_str()).collect();
                return Err(if names.is_empty() {
                    "the program has no tests".to_string()
                } else {
                    format!("no test `{name}`: the tests are {}", names.join(", "))
                });
            };
            let info = first.tests[i].clone();
            let mut sm2 = SourceMap::new();
            let root2 = sm2.add(path.to_string(), sm.file(root).text.clone());
            sm = sm2;
            let c = compile(&mut sm, root2, loader, opts(Some(i)));
            let cfg = test_world(&info, seconds, target.seed);
            (c, cfg, Some(format!("{TEST_RULE}{name}")))
        }
    };
    failed(&c, &sm)?;
    let output = c.output.clone().unwrap_or_default();
    let prog = read_back(&output)?;
    let until = match until_name {
        Some(n) => Some(
            prog.rules
                .iter()
                .rposition(|r| r.name == n)
                .ok_or("the test's rule is missing from the output")?,
        ),
        None => None,
    };
    let map = DebugMap::new(&c, &sm, &prog);
    let mut warnings: Vec<String> = c
        .diags
        .list
        .iter()
        .filter(|d| d.severity != Severity::Error)
        .map(|d| render(d, &sm, RenderOptions { color: false }))
        .collect();
    if target.test.is_some() {
        warnings.push(TEST_BUILD_NOTE.to_string());
    }
    Ok(Prepared {
        launch: Launch {
            map: Arc::new(map),
            prog: Arc::new(prog),
            cfg,
            until,
            stop_on_entry: target.stop_on_entry,
        },
        output,
        warnings,
    })
}

fn workshop(path: &str, text: String, target: &Target) -> Result<Prepared, String> {
    if target.test.is_some() {
        return Err("tests are written in OverRust: Workshop text has none".into());
    }
    let prog = read_back(&text)?;
    let map = DebugMap::workshop(path, &text, &prog);
    let cfg = Config {
        ticks: ticks(target.seconds.unwrap_or(60.0)),
        seed: target.seed.unwrap_or(Config::default().seed),
        ..Config::default()
    };
    Ok(Prepared {
        launch: Launch {
            map: Arc::new(map),
            prog: Arc::new(prog),
            cfg,
            until: None,
            stop_on_entry: target.stop_on_entry,
        },
        output: text,
        warnings: Vec::new(),
    })
}

fn read_back(text: &str) -> Result<Program, String> {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        let first = d
            .list
            .iter()
            .find(|x| x.severity == Severity::Error)
            .map(|x| x.message.clone())
            .unwrap_or_default();
        return Err(format!("the Workshop text could not be read: {first}"));
    }
    Ok(p)
}

fn failed(c: &Compilation, sm: &SourceMap) -> Result<(), String> {
    if c.output.is_some() {
        return Ok(());
    }
    let errs: Vec<String> = c
        .diags
        .list
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| render(d, sm, RenderOptions { color: false }))
        .collect();
    Err(if errs.is_empty() {
        "the program does not compile".into()
    } else {
        errs.join("\n")
    })
}

#[cfg(test)]
mod workshop_text_tests {
    use super::is_workshop;

    #[test]
    fn workshop_and_overrust_are_told_apart_without_an_extension() {
        let workshop = [
            "rule(\"A\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n}\n",
            "disabled rule(\"A\")\n{\n}\n",
            "settings\n{\n\tmain\n\t{\n\t}\n}\n\nrule(\"A\")\n{\n}\n",
            "variables\n{\n\tglobal:\n\t\t0: a\n}\n",
            "\u{feff}subroutines\n{\n\t0: f\n}\n",
        ];
        for t in workshop {
            assert!(is_workshop("", t), "{t:?}");
        }
        let overrust = [
            "settings {\n    main {\n    }\n}\n\nrule \"Hello\" {\n    wait(1);\n}\n",
            "// The lobby settings\nsettings {\n}\nrule \"A\" {\n}\n",
            "rule \"A\" when x > 1 {\n}\n",
            "global variables: Number = 0;\nrule \"A\" {\n}\n",
            "fn rule_count() -> Number { 1 }\n",
        ];
        for t in overrust {
            assert!(!is_workshop("", t), "{t:?}");
        }
        // A settings paste alone is Workshop text; a `rule(` in an
        // OverRust comment or a call named `rule` is not.
        assert!(is_workshop(
            "",
            "settings\n{\n\tmain\n\t{\n\t\tDescription: \"a } b\"\n\t}\n}\n"
        ));
        assert!(!is_workshop("", "/*\nrule(\"x\")\n*/\nrule \"A\" {\n}\n"));
        assert!(!is_workshop(
            "",
            "settings {\n}\nrule \"A\" {\n    rule(1);\n}\n"
        ));
        // A paste inside a comment or a string is not one, wherever the
        // comment starts on its line; an empty file is not.
        for t in [
            "fn main() {} /* old\nrule(\"x\") was here */\n",
            "/* a */ /* b\nrule(\"x\")\n*/ fn main() {}\n",
            "fn main() {} // rule(\"x\")\nrule \"A\" {\n}\n",
            "let s = \"\nrule(\\\"x\\\")\";\nrule \"A\" {\n}\n",
            "global a: Number = 0;\nlet t = \"\nvariables\n{\n\";\n",
            "",
            "   \n",
        ] {
            assert!(!is_workshop("", t), "{t:?}");
            assert!(!is_workshop("prog", t), "{t:?}");
        }
        // Comments before the first item do not hide a paste.
        assert!(is_workshop(
            "",
            "/* exported */\n// by the game\nrule(\"A\")\n{\n}\n"
        ));
        assert!(is_workshop("mode.txt", "rule \"A\" {}"));
        assert!(!is_workshop("main.ovr", "rule(\"A\") {}"));
    }
}
