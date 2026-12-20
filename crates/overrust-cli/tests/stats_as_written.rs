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

/// The `rule_sizes` of `stats --json`: (name, KB), as listed.
fn sizes(json: &str) -> Vec<(String, f64)> {
    let at = json.find("\"rule_sizes\":").expect("rule_sizes");
    let rules = &json[at..json[at..].find("]}").unwrap() + at];
    rules
        .split("{\"name\":\"")
        .skip(1)
        .map(|r| {
            let (name, rest) = r.split_once('"').unwrap();
            let kb = rest.split("\"kb\":").nth(1).unwrap();
            let kb = kb.trim_end_matches(['}', ',', ']']).parse().unwrap();
            (name.to_string(), kb)
        })
        .collect()
}

#[test]
fn every_rule_has_an_estimated_size() {
    // Flagship friction T6: how close each rule is to the game's 98 KB.
    let d = scratch("sizes");
    let src = "global n: Number = 0;\n\
               rule \"big\" {\n    n = [1, 2, 3, 4, 5, 6, 7, 8].len();\n    small_message(all_players(), \"a longer message\");\n}\n\
               rule \"small\" {\n    n = 1;\n}\n";
    let f = write(&d, "main.ovr", src);
    let s = stats(&[&f]);
    let at = s
        .find("largest rules, estimated KB (the game refuses a rule of 98; provisional")
        .unwrap_or_else(|| panic!("{s}"));
    let listed: Vec<&str> = s[at..].lines().skip(1).take(2).collect();
    assert!(
        listed[0].ends_with("  big") && listed[1].ends_with("  small"),
        "{s}"
    );
    let (_, json, _) = run(&["stats", &f, "--json", "-q"]);
    assert!(json.contains("\"rule_sizes\":{\"limit_kb\":98,\"provisional\":true,\"rules\":[{\"name\":\"big\",\"kb\":"), "{json}");
    let compiled = sizes(&json);
    assert_eq!(compiled.len(), 2, "{json}");
    assert!(
        compiled[0].1 > compiled[1].1 && compiled[1].1 > 0.0,
        "{json}"
    );
    // The Workshop text it compiles to has the same sizes, as written.
    let (ok, ow, err) = run(&["compile", &f]);
    assert!(ok, "{err}");
    let o = write(&d, "main.ow", &ow);
    let (_, written, _) = run(&["stats", &o, "--json", "-q"]);
    assert_eq!(sizes(&written), compiled);
    let t = stats(&[&o]);
    assert!(t.contains(listed[0]) && t.contains(listed[1]), "{t}");
}

/// Two player variables, one global and a subroutine, in OverPy.
const TALLY_OPY: &str = "globalvar total = 0
playervar points = 0
playervar streak
subroutine reward

rule \"Count\":
    @Event eachPlayer
    @Condition eventPlayer.isAlive()
    eventPlayer.points += 1
    eventPlayer.streak = eventPlayer.points * 2
    reward()

def reward():
    @Name \"Reward\"
    total += eventPlayer.streak
";

#[test]
fn overpy_source_counts_its_variables_and_subroutines() {
    // rc.5 reported 0 player variables and no subroutines for OverPy.
    let d = scratch("overpy");
    let f = write(&d, "tally.opy", TALLY_OPY);
    let s = stats(&[&f]);
    assert!(s.starts_with("mode        compiled\n"), "{s}");
    assert_eq!(figure(&s, "global vars"), 1, "{s}");
    assert_eq!(figure(&s, "player vars"), 2, "{s}");
    assert!(
        s.contains("subroutines       1 / 128 (1 rules, 1 used)"),
        "{s}"
    );
    let (ok, json, err) = run(&["stats", &f, "--json", "-q"]);
    assert!(ok, "{err}");
    assert!(
        json.contains("\"player\":{\"limit\":128,\"total\":2,\"used\":2")
            && json.contains("\"subroutines\":{\"declared\":1,\"rules\":1,\"used\":1"),
        "{json}"
    );
    // The figures are those of the Workshop text it compiles to.
    let (ok, ow, err) = run(&["compile", &f]);
    assert!(ok, "{err}");
    let t = stats(&[&write(&d, "tally.ow", &ow)]);
    assert_eq!(
        without_time(&s).replacen("mode        compiled", "", 1),
        without_time(&t).replacen("mode        as written", "", 1)
    );
    // What they would report on, OverPy is compiled without: refused, not
    // a summary of zeros (review F5).
    for flag in ["--variables", "--by-function"] {
        let (ok, out, err) = run(&["stats", &f, flag]);
        assert!(!ok && out.is_empty(), "{flag}: {out}");
        assert!(err.contains("need OverRust source"), "{flag}: {err}");
    }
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

/// Text of every construct the reader drops or rewrites: a lone `Else If`
/// inside a `While` (with a nested `If`), a lone `Else` ending an `If`
/// whose `End` is left out, a disabled condition, a stray `End` and a
/// trailing `End`.
const DROPPED: &str = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: c\n\t\t3: d\n}\n\n\
rule(\"L\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tconditions\n\t{\n\t\tGlobal.a == 0;\n\
\t\tdisabled Global.b != 5;\n\t}\n\n\tactions\n\t{\n\t\tWhile(Global.a < 3);\n\t\t\tGlobal.a += 1;\n\
\t\t\tElse If(Global.d == 2);\n\t\t\t\tGlobal.b = 2;\n\t\t\t\tIf(Global.a == 3);\n\t\t\t\t\tGlobal.b = 3;\n\
\t\t\t\tEnd;\n\t\t\tEnd;\n\t\t\tGlobal.c = 5;\n\t\tEnd;\n\t\tEnd;\n\t\tIf(Global.a == 1);\n\t\t\tGlobal.b = 1;\n\
\t\tElse;\n\t\t\tGlobal.b = 2;\n\t\t\tIf(Global.c == 9);\n\t\t\t\tGlobal.d = 1;\n\t\t\tEnd;\n\t\tEnd;\n\t}\n}\n";

#[test]
fn nested_lone_else_and_stray_ends_are_counted() {
    let d = scratch("nested");
    let f = write(&d, "paste.ow", DROPPED);
    let w = stats(&[&f]);
    // As bench/wsstats.py counts the text (its `elements`, `all_actions`).
    assert_eq!(figure(&w, "elements"), 58, "{w}");
    assert_eq!(figure(&w, "actions"), 19, "{w}");
    assert_eq!(figure(&w, "conditions"), 2);
    assert!(w.contains("global vars       4 / 128 (4 used,"), "{w}");
}

#[test]
fn disabled_blocks_are_counted_in_full() {
    let d = scratch("disabled");
    let text = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n}\n\nrule(\"D\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\
        actions\n\t{\n\t\tdisabled If(Global.a == 5);\n\t\tGlobal.b = 6;\n\t\tdisabled End;\n\t\tGlobal.b = 7;\n\t}\n}\n";
    let f = write(
        &d,
        "paste.ow",
        &text.replace("actions\n\t{", "\tactions\n\t{"),
    );
    let w = stats(&[&f]);
    assert_eq!(figure(&w, "actions"), 4, "{w}");
    assert!(w.contains("0 rules, 0 conditions, 2 actions"), "{w}");
    // 1 + If 4 + 3 + End 1 + 3 = 12 for the actions, and the rule.
    assert_eq!(figure(&w, "elements"), 12, "{w}");
}

#[test]
fn line_ends_do_not_change_the_count() {
    let d = scratch("crlf");
    let lf = write(&d, "lf.ow", DROPPED);
    let crlf = write(&d, "crlf.ow", &DROPPED.replace('\n', "\r\n"));
    let (a, b) = (stats(&[&lf]), stats(&[&crlf]));
    assert_eq!(without_time(&a), without_time(&b));
    let paste = write(&d, "paste.ow", &PASTE.replace('\n', "\r\n"));
    assert_eq!(figure(&stats(&[&paste]), "elements"), 27);
}

#[test]
fn cost_counts_what_stats_counts() {
    let d = scratch("costeq");
    let legacy = repo("crates/overrust-compiler/tests/workshop/legacy-export.ow");
    let lone = repo("verify/lone-else.ow");
    let dropped = write(&d, "dropped.ow", DROPPED);
    for f in [
        dropped.as_str(),
        legacy.to_str().unwrap(),
        lone.to_str().unwrap(),
    ] {
        let n = figure(&stats(&[f]), "elements");
        let (ok, out, err) = run(&["cost", f, "--json", "--seconds", "1", "-q"]);
        assert!(ok, "{err}");
        assert!(
            out.contains(&format!("\"elements\":{n},")),
            "{f}: {n}\n{out}"
        );
    }
}

#[test]
fn bare_legacy_constants_are_counted_as_written() {
    // `White` is one element as the text has it, not the two of `Color(White)`
    // the reader makes of it; each bare constant is one less. bench/wsstats.py
    // counts legacy-export.ow as 29.
    let w = stats(&[
        repo("crates/overrust-compiler/tests/workshop/legacy-export.ow")
            .to_str()
            .unwrap(),
    ]);
    assert_eq!(figure(&w, "elements"), 29, "{w}");
}

#[test]
fn overrust_without_an_extension_stays_overrust() {
    let d = scratch("sniff");
    for (name, text) in [
        ("comment", "fn main() {} /* old\nrule(\"x\") was here */\n"),
        ("two", "/* a */ /* b\nrule(\"x\")\n*/ fn main() {}\n"),
        (
            "string",
            "global s: String = \"rule(\\\"x\\\")\";\nrule \"R\" {\n    s = \"a\";\n}\n",
        ),
        ("empty", ""),
    ] {
        let f = write(&d, name, text);
        let (_, out, err) = run(&["check", &f]);
        assert!(
            !err.contains("E0700") && !out.contains("E0700"),
            "{name}: {err}"
        );
        let s = stats(&[&f]);
        assert!(s.starts_with("mode        compiled\n"), "{name}: {s}");
    }
    // The same on standard input.
    let mut child = Command::new(EXE)
        .args(["compile", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(
        &mut child.stdin.take().unwrap(),
        b"fn main() {} /* old\nrule(\"x\") was here */\n",
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(!String::from_utf8_lossy(&out.stderr).contains("E0700"));
}

#[test]
fn optimise_on_source_is_said_to_do_nothing() {
    let d = scratch("optsrc");
    let f = write(
        &d,
        "main.ovr",
        "global n: Number = 0;\nrule \"R\" {\n    n = 1;\n}\n",
    );
    let (ok, _, err) = run(&["stats", &f, "--optimise", "-q"]);
    assert!(
        ok && err.contains("`--optimise` changes nothing for source"),
        "{err}"
    );
}

#[test]
fn a_name_the_workshop_does_not_take_is_refused_as_compiling_refuses_it() {
    let d = scratch("names");
    let text = "variables\n{\n\tglobal:\n\t\t0: café\n}\n\nrule(\"R\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\tGlobal.café = 1;\n\t}\n}\n";
    let f = write(&d, "bad.ow", text);
    for cmd in ["stats", "cost", "compile"] {
        let (ok, _, err) = run(&[cmd, &f]);
        assert!(!ok, "{cmd}");
        assert!(
            err.contains("E0302") && err.contains("`café`"),
            "{cmd}: {err}"
        );
    }
    let good = write(&d, "good.ow", &text.replace("café", "cafe"));
    let (ok, out, err) = run(&["stats", &good]);
    assert!(ok && !err.contains("E0302"), "{out}{err}");
}
