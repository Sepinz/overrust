//! `overrust stats --by-function`, `--variables` and `--json` (Phase III
//! P7): where a program's elements and variables go. Report only: the
//! usual report, the compiled text and `-q` are what they were.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const PROGRAM: &str = r#"use std::timer::Countdown;
use std::math::clamp;

struct Pt { x: Number, y: Number }

global clock: Countdown = Countdown::done();
global spot: Pt = Pt { x: 1, y: 2 };
player kills: Number = 0;

fn bump(n: Number) {
    kills += n;
    spot.x = clamp(spot.x + n, 0, 10);
}

#[subroutine]
fn heavy(a: Number) -> Number {
    let t = a * 2;
    wait(1);
    t + kills
}

rule "A" on each_player {
    bump(1);
    let keep = kills + 1;
    wait(1);
    bump(2);
    let h = heavy(3);
    clock.start(5);
    if clock.is_done() { kills = h + keep; }
}

rule "B" {
    clock.show("Time");
}
"#;

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-acct-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let o = Command::new(EXE)
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn program(dir: &Path) -> String {
    let f = dir.join("main.ovr");
    std::fs::write(&f, PROGRAM).unwrap();
    f.to_string_lossy().into_owned()
}

fn stats(args: &[&str]) -> String {
    let mut a = vec!["stats"];
    a.extend_from_slice(args);
    a.push("-q");
    let (code, out, err) = run(&a);
    assert_eq!(code, Some(0), "{err}");
    out
}

/// The first number after `key` at the start of a line.
fn figure(report: &str, key: &str) -> u32 {
    let line = report
        .lines()
        .find(|l| l.trim_start().starts_with(key))
        .unwrap_or_else(|| panic!("no `{key}` line in\n{report}"));
    line.trim_start()[key.len()..]
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no figure on `{line}`"))
}

/// The number after `"key":` (the first one).
fn json_number(json: &str, key: &str) -> u64 {
    let at = json
        .find(&format!("\"{key}\":"))
        .unwrap_or_else(|| panic!("no `{key}` in {json}"));
    json[at + key.len() + 3..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap_or_else(|_| panic!("`{key}` is no number in {json}"))
}

fn without_time(report: &str) -> String {
    report
        .lines()
        .filter(|l| !l.starts_with("time"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The rows of the `--by-function` table, the glue and the program's
/// elements.
fn table(report: &str) -> (Vec<u32>, u32, u32) {
    let mut rows = Vec::new();
    let (mut glue, mut total) = (0, 0);
    let mut inside = false;
    for l in report.lines() {
        if l.starts_with("elements by function") {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        let t = l.trim_start();
        let n: Option<u32> = t.split_whitespace().next().and_then(|w| w.parse().ok());
        match n {
            Some(n) if t.contains("glue / unattributed") => glue = n,
            Some(n) if t.contains("= program") => total = n,
            Some(n) if t.contains("more row") => rows.push(n),
            Some(n) => rows.push(n),
            None => {}
        }
    }
    (rows, glue, total)
}

#[test]
fn per_function_elements_add_up_to_the_program() {
    let dir = scratch("sum");
    let f = program(&dir);
    for top in ["0", "2", "1000"] {
        let out = stats(&[&f, "--by-function", "--top", top]);
        let (rows, glue, total) = table(&out);
        let elements = figure(&out, "elements");
        assert_eq!(total, elements, "{out}");
        // The header row (`own  total  calls`) is no row: its first word
        // is not a number, so `table` skipped it.
        assert_eq!(
            rows.iter().sum::<u32>() + glue,
            elements,
            "--top {top}\n{out}"
        );
    }
    let out = stats(&[&f, "--by-function", "--top", "0"]);
    for name in [
        "fn bump",
        "subroutine heavy",
        "fn std::timer::Countdown::start",
        "fn std::timer::Countdown::show",
        "rule \"A\"",
        "rule \"B\"",
        "glue / unattributed",
    ] {
        assert!(out.contains(name), "{name} is a row:\n{out}");
    }
    assert!(!out.contains("more row"), "--top 0 lists every row");
    let few = stats(&[&f, "--by-function", "--top", "2"]);
    assert!(few.contains("more row"), "{few}");
}

#[test]
fn the_usual_report_is_what_it_was() {
    let dir = scratch("usual");
    let f = program(&dir);
    let plain = stats(&[&f]);
    let with = stats(&[&f, "--by-function", "--variables"]);
    let head = without_time(&plain);
    assert!(
        without_time(&with).starts_with(&head),
        "the flags only add to the report:\n{with}"
    );
    // And the compiled text is the same with them (stats prints no text;
    // compile has no such flags).
    let (code, _, err) = run(&["compile", &f, "--by-function"]);
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("--by-function"), "{err}");
}

#[test]
fn variables_add_up_to_the_totals() {
    let dir = scratch("vars");
    let f = program(&dir);
    let out = stats(&[&f, "--variables"]);
    let global = figure(&out, "global vars");
    let player = figure(&out, "player vars");
    let total = out
        .lines()
        .find(|l| l.trim_start().starts_with("total") && l.contains("of 128 each"))
        .unwrap_or_else(|| panic!("no total row in\n{out}"));
    let w: Vec<u32> = total
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .collect();
    assert_eq!(w[..2], [global, player], "{out}");
    // Each column adds up to its total.
    let mut col = [0u32; 2];
    let mut inside = false;
    for l in out.lines() {
        if l.starts_with("variables") {
            inside = true;
            continue;
        }
        if inside && l.trim_start().starts_with("total") {
            break;
        }
        if inside {
            let n: Vec<u32> = l
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            if let [g, p] = n[..] {
                col[0] += g;
                col[1] += p;
            }
        }
    }
    assert_eq!(col, [global, player], "{out}");
    // Struct fields and a subroutine are rows of their own.
    assert_eq!(figure(&out, "struct fields"), 3);
    assert!(out.contains("subroutines"), "{out}");
}

#[test]
fn json_has_the_figures_of_the_report() {
    let dir = scratch("json");
    let f = program(&dir);
    let plain = stats(&[&f]);
    let json = stats(&[&f, "--json"]);
    assert!(
        json.starts_with("{\"schema\":1,\"mode\":\"compiled\""),
        "{json}"
    );
    assert_eq!(json.lines().count(), 1, "one object, one line");
    assert_eq!(
        json_number(&json, "total"),
        u64::from(figure(&plain, "elements"))
    );
    assert_eq!(
        json_number(&json, "rules"),
        u64::from(figure(&plain, "rules"))
    );
    // The attribution adds up in the JSON too.
    let attributed = json_number(&json, "attributed");
    let program = json_number(&json, "program");
    let glue = {
        let g = json.find("\"glue\":{").expect("glue");
        json_number(&json[g..], "total")
    };
    assert_eq!(attributed + glue, program, "{json}");
    assert_eq!(program, u64::from(figure(&plain, "elements")));
    for key in [
        "\"variables\":{\"global\":{",
        "\"struct_fields\":3",
        "\"functions\":[",
        "\"std::timer::Countdown::start\"",
        "\"kind\":\"subroutine\"",
    ] {
        assert!(json.contains(key), "{key} in {json}");
    }
}

#[test]
fn workshop_text_has_a_json_form_and_refuses_the_source_flags() {
    let dir = scratch("text");
    let f = program(&dir);
    let text = dir.join("out.ow");
    let (code, out, err) = run(&["compile", &f, "-q"]);
    assert_eq!(code, Some(0), "{err}");
    std::fs::write(&text, out).unwrap();
    let t = text.to_string_lossy().into_owned();

    let plain = stats(&[&t]);
    let json = stats(&[&t, "--json"]);
    assert!(
        json.starts_with("{\"schema\":1,\"mode\":\"as written\""),
        "{json}"
    );
    assert_eq!(
        json_number(&json, "total"),
        u64::from(figure(&plain, "elements"))
    );
    let json = stats(&[&t, "--json", "--optimise"]);
    assert!(
        json.starts_with("{\"schema\":1,\"mode\":\"after optimisation\""),
        "{json}"
    );

    for flag in ["--by-function", "--variables"] {
        let (code, _, err) = run(&["stats", &t, flag]);
        assert_eq!(code, Some(2), "{flag}");
        assert!(err.contains("need OverRust source"), "{err}");
    }
}

#[test]
fn our_own_programs_account_for_every_element() {
    for p in [
        "bench/modes/koth/koth.ovr",
        "verify/verify.ovr",
        "examples/streaks.ovr",
    ] {
        let path = repo(p);
        if !path.exists() {
            continue;
        }
        let f = path.to_string_lossy().into_owned();
        let out = stats(&[&f, "--by-function", "--top", "0"]);
        let (rows, glue, total) = table(&out);
        assert_eq!(rows.iter().sum::<u32>() + glue, total, "{p}\n{out}");
        assert_eq!(total, figure(&out, "elements"), "{p}");
    }
}

#[test]
fn a_program_over_the_element_limit_is_accounted() {
    let dir = scratch("over");
    let mut src = String::new();
    for g in 0..20 {
        src.push_str(&format!("global g{g}: Number = 0;\n"));
    }
    for r in 0..800 {
        src.push_str(&format!("rule \"R{r}\" {{\n"));
        for g in 0..20 {
            src.push_str(&format!("    g{g} = {};\n", r * 20 + g + 1));
        }
        src.push_str("}\n");
    }
    let f = dir.join("big.ovr");
    std::fs::write(&f, src).unwrap();
    let f = f.to_string_lossy().into_owned();
    let (code, out, _) = run(&["stats", &f, "--by-function", "--top", "2", "-q"]);
    assert_eq!(code, Some(1), "over the limit still fails");
    assert!(out.contains("elements by function"), "{out}");
    assert!(!out.contains("produced no text"), "{out}");
    let (rows, glue, total) = table(&out);
    assert!(total > 32_768);
    assert_eq!(rows.iter().sum::<u32>() + glue, total, "{out}");
    let (_, json, _) = run(&["stats", &f, "--json", "-q"]);
    assert!(json.contains("\"by_function\""), "{json}");
}

#[test]
fn outlined_subroutines_name_their_callers() {
    let dir = scratch("outline");
    let f = dir.join("o.ovr");
    std::fs::write(
        &f,
        "global a: Number = 0;\nglobal b: Number = 0;\nglobal c: Number = 0;\n\
         rule \"one\" { a = 1; b = 2; c = 3; wait(1); a = 7; }\n\
         rule \"two\" { a = 1; b = 2; c = 3; wait(1); b = 7; }\n\
         rule \"three\" { a = 1; b = 2; c = 3; wait(1); c = 7; }\n",
    )
    .unwrap();
    let f = f.to_string_lossy().into_owned();
    let out = stats(&[&f, "--goal", "size", "--by-function", "--top", "0"]);
    assert!(
        out.contains("outlined _outline0: called from rule \"one\", rule \"two\", rule \"three\""),
        "{out}"
    );
    let json = stats(&[&f, "--goal", "size", "--json"]);
    assert!(json.contains("\"kind\":\"outlined\""), "{json}");
    assert!(
        json.contains("\"callers\":[{\"name\":\"rule \\\"one\\\"\""),
        "{json}"
    );
}

#[test]
fn top_without_by_function_warns() {
    let dir = scratch("top");
    let f = program(&dir);
    let (code, _, err) = run(&["stats", &f, "--top", "3", "-q"]);
    assert_eq!(code, Some(0));
    assert!(
        err.contains("`--top` limits the rows of `--by-function`"),
        "{err}"
    );
}

#[test]
fn the_json_has_a_version_and_the_same_shapes_for_text() {
    let dir = scratch("shape");
    let f = program(&dir);
    let source = stats(&[&f, "--json"]);
    let (_, text, _) = run(&["compile", &f, "-q"]);
    let t = dir.join("o.ow");
    std::fs::write(&t, text).unwrap();
    let text = stats(&[&t.to_string_lossy(), "--json"]);
    for j in [&source, &text] {
        assert!(j.starts_with("{\"schema\":1,"), "{j}");
        // The same keys in both: a limit and a total per scope, and
        // subroutines declared, used and the limit.
        for key in [
            "\"variables\":{\"global\":{\"limit\":128,\"total\":",
            "\"player\":{\"limit\":128,\"total\":",
            "\"subroutines\":{",
            "\"declared\":",
            "\"used\":",
            "\"limit\":128}",
        ] {
            assert!(j.contains(key), "{key} in {j}");
        }
    }
}
