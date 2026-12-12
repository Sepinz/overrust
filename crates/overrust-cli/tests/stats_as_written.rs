//! `overrust stats` (and `cost`) of Workshop text report the text as it is
//! written: nothing optimised, lowered again, renumbered or dropped.
//! `--optimise` reports what the optimiser makes of it, and says so.
//!
//! The expected figures were counted by hand and agree with
//! `bench/wsstats.py`, an independent counter (`bench/validate_wsstats.py`
//! runs them against each other over the compiler's own outputs).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-stats-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

/// Runs `overrust ARGS`; returns whether it succeeded, standard output and
/// standard error.
fn run(args: &[&str]) -> (bool, String, String) {
    let o = Command::new(EXE)
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let f = dir.join(name);
    std::fs::write(&f, text).unwrap();
    f.to_string_lossy().into_owned()
}

/// A figure of `stats`: the first number after `key` at the start of a line.
fn figure(report: &str, key: &str) -> u32 {
    let line = report
        .lines()
        .find(|l| l.starts_with(key))
        .unwrap_or_else(|| panic!("no `{key}` line in\n{report}"));
    line[key.len()..]
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no figure on `{line}`"))
}

fn stats(args: &[&str]) -> String {
    let mut a = vec!["stats"];
    a.extend_from_slice(args);
    a.push("-q");
    let (ok, out, err) = run(&a);
    assert!(ok, "{err}");
    out
}

/// A report less its `time` line, which differs from one run to the next.
fn without_time(report: &str) -> String {
    report
        .lines()
        .filter(|l| !l.starts_with("time"))
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

/// Declared and unused variables, a subroutine, redundant code the
/// optimiser removes (a constant condition, an `If(False)`, a repeated and
/// a foldable assignment) and a trailing `End` in its last rule.
const PASTE: &str = r#"variables
{
	global:
		0: unused_g
		5: kept
		9: other
	player:
		0: unused_p
		3: pv
}

subroutines
{
	0: helper
}

rule("A")
{
	event
	{
		Ongoing - Global;
	}

	conditions
	{
		Global.kept == 0;
		1 == 1;
	}

	actions
	{
		Global.kept = 1 + 2;
		Global.other = 4;
		Global.other = 4;
		Event Player.pv = 3;
		If(False);
			Global.kept = 9;
		End;
		Wait(1, Ignore Condition);
	}
}

rule("dead")
{
	event
	{
		Subroutine;
		helper;
	}

	actions
	{
		Global.kept = 7;
	}
}
"#;

#[test]
fn redundant_code_the_optimiser_removes_is_still_counted() {
    let d = scratch("redundant");
    let f = write(&d, "paste.ow", PASTE);
    let w = stats(&[&f]);
    assert!(w.starts_with("mode        as written\n"), "{w}");
    assert_eq!(figure(&w, "elements"), 27, "{w}");
    assert_eq!(figure(&w, "rules"), 2);
    assert_eq!(figure(&w, "conditions"), 2);
    assert_eq!(figure(&w, "actions"), 9);
    // `--no-opt` used to recompile it, and says what it always did: no
    // optimiser. Its figures are the same, and the text's.
    assert_eq!(without_time(&stats(&[&f, "--no-opt"])), without_time(&w));
}

#[test]
fn the_optimise_flag_reports_the_optimisers_output() {
    let d = scratch("optimise");
    let f = write(&d, "paste.ow", PASTE);
    let written = stats(&[&f]);
    let optimised = stats(&[&f, "--optimise"]);
    assert!(
        optimised.starts_with("mode        after optimisation\n"),
        "{optimised}"
    );
    assert!(figure(&optimised, "elements") < figure(&written, "elements"));
    assert!(figure(&optimised, "actions") < figure(&written, "actions"));
    // What it reports are the counts of the text `compile` writes, read as
    // written.
    let (ok, compiled, err) = run(&["compile", &f]);
    assert!(ok, "{err}");
    let c = write(&d, "compiled.ow", &compiled);
    let of_output = stats(&[&c]);
    for key in ["elements", "rules", "conditions", "actions"] {
        assert_eq!(figure(&optimised, key), figure(&of_output, key), "{key}");
    }
    // The American spelling is the same flag.
    assert_eq!(
        figure(&stats(&[&f, "--optimize"]), "elements"),
        figure(&optimised, "elements")
    );
}

#[test]
fn declarations_are_counted_used_or_not() {
    let d = scratch("decl");
    let f = write(&d, "paste.ow", PASTE);
    let w = stats(&[&f]);
    // Three global and two player variables are declared; one of each is
    // never named. The subroutine is declared and has its rule, and nothing
    // calls it.
    assert_eq!(figure(&w, "global vars"), 3, "{w}");
    assert!(
        w.contains("global vars       3 / 128 (2 used, 1 unused, 0 undeclared)"),
        "{w}"
    );
    assert_eq!(figure(&w, "player vars"), 2, "{w}");
    assert!(w.contains("(1 used, 1 unused, 0 undeclared)"), "{w}");
    assert_eq!(figure(&w, "subroutines"), 1);
    assert!(w.contains("(1 rules, 0 used)"), "{w}");
}

#[test]
fn nothing_is_renumbered_or_declared_for_the_text() {
    // Slots far apart stay what the text says (three slots, not a block of
    // 128), and a name used and never declared is reported, not declared.
    let d = scratch("slots");
    let text = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t64: b\n\t\t127: c\n\tplayer:\n\t\t100: p\n}\n\n\
                rule(\"R\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\
                Global.a = Global.stranger;\n\t}\n}\n";
    let f = write(&d, "paste.ow", text);
    let w = stats(&[&f]);
    assert_eq!(figure(&w, "global vars"), 3, "{w}");
    assert!(w.contains("(2 used, 2 unused, 1 undeclared)"), "{w}");
    assert!(
        w.contains("player vars       1 / 128 (0 used, 1 unused, 0 undeclared)"),
        "{w}"
    );
    // The file is read, not written.
    assert_eq!(std::fs::read_to_string(&f).unwrap(), text);
}

#[test]
fn what_the_reader_drops_is_counted() {
    // A trailing `End`, a disabled condition and a stray `End`: the IR keeps
    // none of them, and the game counts them all.
    let d = scratch("dropped");
    let text = r#"variables
{
	global:
		0: a
}

rule("R")
{
	event
	{
		Ongoing - Global;
	}

	conditions
	{
		Global.a == 0;
		disabled Global.a != 5;
	}

	actions
	{
		If(Global.a == 0);
			Global.a = 1;
		End;
		End;
	}
}
"#;
    let f = write(&d, "paste.ow", text);
    let w = stats(&[&f]);
    // 17, as bench/wsstats.py counts the text.
    assert_eq!(figure(&w, "elements"), 17, "{w}");
    assert_eq!(figure(&w, "conditions"), 2);
    assert_eq!(figure(&w, "actions"), 4);
    assert!(w.contains("0 rules, 1 conditions, 0 actions"), "{w}");
}

#[test]
fn lone_else_and_hero_pairs_agree_with_the_game() {
    // verify/lone-else.ow (A14): its `Else If` and `Else` jump to their
    // `End`; the reader drops them, and they are in the count: 72, as
    // bench/wsstats.py counts them. hero-count.ow: the game counted 53.
    let w = stats(&[repo("verify/lone-else.ow").to_str().unwrap()]);
    assert_eq!(figure(&w, "elements"), 72, "{w}");
    assert_eq!(figure(&w, "actions"), 16);
    assert!(
        w.contains("global vars       4 / 128 (4 used, 0 unused"),
        "{w}"
    );
    let w = stats(&[repo("verify/hero-count.ow").to_str().unwrap()]);
    assert_eq!(figure(&w, "elements"), 53, "{w}");
}

#[test]
fn source_is_still_reported_as_compiled() {
    let d = scratch("source");
    let src =
        "global n: Number = 0;\nrule \"R\" {\n    n = 1 + 2;\n    wait(1);\n    n = n + 1;\n}\n";
    let f = write(&d, "main.ovr", src);
    let s = stats(&[&f]);
    assert!(s.starts_with("mode        compiled\n"), "{s}");
    assert!(s.contains("shared temporaries"), "{s}");
    // Its figures are those of the Workshop text it compiles to.
    let (ok, ow, err) = run(&["compile", &f]);
    assert!(ok, "{err}");
    let o = write(&d, "main.ow", &ow);
    let t = stats(&[&o]);
    for key in ["elements", "rules", "conditions", "actions"] {
        assert_eq!(figure(&s, key), figure(&t, key), "{key}\n{s}\n{t}");
    }
    // `--optimise` says what source does anyway; `--no-opt` still turns the
    // optimiser off for it.
    assert_eq!(
        figure(&stats(&[&f, "--optimise"]), "elements"),
        figure(&s, "elements")
    );
    let off = stats(&[&f, "--no-opt"]);
    assert!(off.starts_with("mode        compiled\n"), "{off}");
    assert!(figure(&off, "elements") >= figure(&s, "elements"));
}

#[test]
fn text_with_no_extension_is_workshop_text() {
    let d = scratch("noext");
    let f = write(&d, "paste", PASTE);
    let w = stats(&[&f]);
    assert!(w.starts_with("mode        as written\n"), "{w}");
    assert_eq!(figure(&w, "elements"), 27);
    // And on standard input.
    let mut child = Command::new(EXE)
        .args(["stats", "-", "-q"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), PASTE.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let w = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && w.contains("as written"), "{w}");
    assert_eq!(figure(&w, "elements"), 27);
}

#[test]
fn the_flags_that_contradict_are_refused() {
    let d = scratch("flags");
    let f = write(&d, "paste.ow", PASTE);
    let (ok, _, err) = run(&["stats", &f, "--optimise", "--no-opt"]);
    assert!(!ok && err.contains("contradict"), "{err}");
    let (ok, _, err) = run(&["check", &f, "--optimise"]);
    assert!(!ok && err.contains("does not take `--optimise`"), "{err}");
}

#[test]
fn cost_measures_the_text_as_written_too() {
    let d = scratch("cost");
    let f = write(&d, "paste.ow", PASTE);
    let json = |extra: &[&str]| {
        let mut a = vec!["cost", &f, "--json", "--seconds", "1", "-q"];
        a.extend_from_slice(extra);
        let (ok, out, err) = run(&a);
        assert!(ok, "{err}");
        out
    };
    let written = json(&[]);
    assert!(written.contains("\"mode\":\"as written\""), "{written}");
    assert!(written.contains("\"elements\":27,"), "{written}");
    let optimised = json(&["--optimise"]);
    assert!(
        optimised.contains("\"mode\":\"after optimisation\""),
        "{optimised}"
    );
    assert!(!optimised.contains("\"elements\":27,"), "{optimised}");
    let (ok, text, err) = run(&["cost", &f, "--seconds", "1", "-q"]);
    assert!(ok && text.contains("mode: as written"), "{err}\n{text}");
    assert!(text.contains("elements 27 "), "{text}");
}

#[test]
fn a_text_over_the_limit_is_reported_and_fails() {
    let d = scratch("limit");
    let mut text = String::from(
        "variables
{
	global:
		0: a
}
",
    );
    for i in 0..13_000 {
        text.push_str(&format!(
            "rule(\"r{i}\")
{{
	event
	{{
		Ongoing - Global;
	}}

	actions
	{{
		Global.a = {i};
	}}
}}
"
        ));
    }
    let f = write(&d, "big.ow", &text);
    let (ok, out, err) = run(&["stats", &f, "-q"]);
    assert!(!ok && err.contains("E0501"), "{err}");
    assert!(
        out.starts_with(
            "mode        as written
"
        ),
        "{out}"
    );
    assert!(figure(&out, "elements") > 32_768, "{out}");
}
