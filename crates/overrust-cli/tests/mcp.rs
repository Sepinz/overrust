//! `overrust mcp`, `overrust debug` and `overrust trace`, run as an agent
//! and a terminal run them: the built binary, over its standard streams.

use overrust_json::{Json, parse};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const PROGRAM: &str = "\
global total: Number = 0;

fn add(n: Number) {
    total += n;
}

#[test]
fn sums() {
    for i in 0..3 {
        add(i);
    }
    assert_eq(total, 3);
}
";

struct Agent {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    id: u32,
}

impl Agent {
    fn start() -> Agent {
        let mut child = Command::new(EXE)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("overrust mcp starts");
        let to = child.stdin.take().unwrap();
        let from = BufReader::new(child.stdout.take().unwrap());
        let mut a = Agent {
            child,
            to,
            from,
            id: 0,
        };
        let r = a.ask(
            "initialize",
            r#"{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}"#,
        );
        assert_eq!(
            r.at(&["result", "serverInfo", "name"]).as_str(),
            Some("overrust")
        );
        writeln!(
            a.to,
            r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
        )
        .unwrap();
        a
    }

    fn ask(&mut self, method: &str, params: &str) -> Json {
        self.id += 1;
        writeln!(
            self.to,
            r#"{{"jsonrpc":"2.0","id":{},"method":"{method}","params":{params}}}"#,
            self.id
        )
        .unwrap();
        self.to.flush().unwrap();
        let mut line = String::new();
        self.from.read_line(&mut line).expect("a reply");
        let r = parse(line.trim()).expect("JSON");
        assert_eq!(r.get("id").as_u32(), Some(self.id), "{r}");
        r
    }

    /// Calls a tool: its text, and whether it reported an error.
    fn call(&mut self, tool: &str, args: &str) -> (String, bool) {
        let r = self.ask(
            "tools/call",
            &format!(r#"{{"name":"{tool}","arguments":{args}}}"#),
        );
        let text = r.at(&["result", "content"]).as_arr()[0]
            .get("text")
            .as_str()
            .unwrap()
            .to_string();
        (text, r.at(&["result", "isError"]).as_bool() == Some(true))
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `s` as a JSON string.
fn quote(s: &str) -> String {
    Json::Str(s.to_string()).to_string()
}

/// A line that is not UTF-8, or longer than any message (kept to 64 MiB,
/// the rest dropped unread into memory), is an error for that line; the
/// session goes on.
#[test]
fn odd_lines_are_errors_and_the_session_goes_on() {
    let mut a = Agent::start();
    let reply = |a: &mut Agent, bytes: &[u8]| {
        a.to.write_all(bytes).unwrap();
        a.to.flush().unwrap();
        let mut line = String::new();
        a.from.read_line(&mut line).expect("a reply");
        parse(line.trim()).expect("JSON")
    };
    let r = reply(&mut a, b"\xff\xfe{}\n");
    assert_eq!(
        r.at(&["error", "message"]).as_str(),
        Some("the message is not UTF-8")
    );
    let mut long = vec![b' '; (64 << 20) + 10];
    long.push(b'\n');
    let r = reply(&mut a, &long);
    assert_eq!(
        r.at(&["error", "message"]).as_str(),
        Some("the message is over 64 MiB")
    );
    let r = a.ask("ping", "{}");
    assert!(r.get("error").is_null(), "{r}");
}

#[test]
fn an_agent_checks_tests_and_traces_a_program() {
    let mut a = Agent::start();
    let src = quote(PROGRAM);

    let (text, err) = a.call("overrust_check", &format!(r#"{{"source":{src}}}"#));
    assert!(!err, "{text}");

    let (text, err) = a.call("overrust_test", &format!(r#"{{"source":{src}}}"#));
    assert!(!err, "{text}");
    assert!(text.contains("sums"), "{text}");

    // A broken program is an answer, not a failed call: the error, the
    // line it points at, and the exit code.
    let (text, err) = a.call("overrust_check", r#"{"source":"global x: Number = ;\n"}"#);
    assert!(!err, "{text}");
    assert!(
        text.contains("error[E0109]") && text.contains(":1:20"),
        "{text}"
    );
    assert!(text.contains("exit code 1"), "{text}");

    let (text, err) = a.call(
        "overrust_trace",
        &format!(r#"{{"source":{src},"test":"sums","summary":true}}"#),
    );
    assert!(!err, "{text}");
    assert!(
        text.contains(":4"),
        "the line `total += n` did the work: {text}"
    );

    let (text, err) = a.call("overrust_format", r#"{"source":"global   x:Number=1;"}"#);
    assert!(!err, "{text}");
    assert!(text.contains("global x: Number = 1;"), "{text}");

    let (text, err) = a.call("overrust_docs", r#"{"topic":"debugging"}"#);
    assert!(!err && text.contains("breakpoint"), "{text}");

    let (text, err) = a.call("overrust_check", r#"{"path":"no/such/file.ovr"}"#);
    assert!(err && text.contains("not a file"), "{text}");
}

/// `overrust_simulate` takes a world and asks for JSON.
#[test]
fn simulate_takes_a_scenario_and_json() {
    let mut a = Agent::start();
    let src = quote(PROGRAM);
    let (text, err) = a.call(
        "overrust_simulate",
        &format!(r#"{{"source":{src},"scenario":"duel","json":true,"seconds":1,"limit":1}}"#),
    );
    assert!(!err, "{text}");
    let j = parse(text.lines().next().unwrap()).expect("the first line is the JSON");
    assert_eq!(j.get("schema").as_u32(), Some(2));
    assert_eq!(j.at(&["config", "scenario"]).as_str(), Some("duel"));
    let (text, err) = a.call(
        "overrust_simulate",
        &format!(r#"{{"source":{src},"scenario":"all"}}"#),
    );
    assert!(err || text.contains("one world"), "{text}");
}

/// The note on rules that never ran is a text of its own, so the first one
/// is the JSON and nothing else.
#[test]
fn simulate_json_stays_json_beside_a_note() {
    let mut a = Agent::start();
    let src = quote(
        "global n: Number = 0;\nrule \"left\" on player_left_match(team: All, player: All) { n += 1; }\n",
    );
    let r = a.ask(
        "tools/call",
        &format!(
            r#"{{"name":"overrust_simulate","arguments":{{"source":{src},"json":true,"seconds":1}}}}"#
        ),
    );
    let content = r.at(&["result", "content"]).as_arr();
    let text = |k: usize| content[k].get("text").as_str().unwrap();
    assert_eq!(content.len(), 2, "{r}");
    let j = parse(text(0).trim()).expect("the whole first text is JSON");
    assert_eq!(j.get("schema").as_u32(), Some(2));
    assert!(text(1).contains("never happened"), "{}", text(1));
}

#[test]
fn an_agent_debugs_a_test() {
    let mut a = Agent::start();
    let src = quote(PROGRAM);
    let (text, err) = a.call(
        "overrust_debug_start",
        &format!(r#"{{"source":{src},"test":"sums","breakpoints":["4 if n > 0"]}}"#),
    );
    assert!(!err, "{text}");
    assert!(text.contains(":4"), "{text}");
    let session = a.ask(
        "tools/call",
        &format!(
            r#"{{"name":"overrust_debug_start","arguments":{{"source":{src},"test":"sums"}}}}"#
        ),
    );
    // Two sessions at once: the second has its own number.
    let second = session.at(&["result", "content"]).as_arr()[0]
        .get("text")
        .as_str()
        .unwrap()
        .to_string();
    assert!(second.contains("session 2"), "{second}");

    let (text, err) = a.call(
        "overrust_debug_command",
        r#"{"session":1,"commands":["print n","print total","stack"]}"#,
    );
    assert!(!err, "{text}");
    assert!(text.contains("n = 1"), "{text}");
    assert!(text.contains("total = 0"), "{text}");
    assert!(text.contains("add") && text.contains("sums"), "{text}");

    let (text, err) = a.call(
        "overrust_debug_command",
        r#"{"session":1,"command":"continue"}"#,
    );
    assert!(!err, "{text}");
    assert!(text.contains("n = 2") || text.contains(":4"), "{text}");

    let (text, err) = a.call("overrust_debug_stop", r#"{"session":1}"#);
    assert!(!err, "{text}");
    let (text, err) = a.call(
        "overrust_debug_command",
        r#"{"session":1,"command":"print n"}"#,
    );
    assert!(err, "a stopped session is gone: {text}");
}

#[test]
fn an_agent_watches_from_the_start_and_reads_only_programs() {
    let mut a = Agent::start();
    let src = quote(PROGRAM);
    // A watch names a variable of the running program: it is set at the
    // entry, and the run goes on to the first change.
    let (text, err) = a.call(
        "overrust_debug_start",
        &format!(r#"{{"source":{src},"test":"sums","watch":["total"]}}"#),
    );
    assert!(!err, "{text}");
    assert!(text.contains("watching total"), "{text}");
    assert!(text.contains("total"), "{text}");
    assert!(
        !text.contains("at the start"),
        "stopped at the change, not the entry: {text}"
    );
    assert!(
        text.contains("total changed") && text.contains("0 -> 1"),
        "{text}"
    );

    let path = program_file("ext");
    let other = std::path::Path::new(&path).with_extension("rs");
    std::fs::copy(&path, &other).unwrap();
    let (text, err) = a.call(
        "overrust_check",
        &format!(r#"{{"path":{}}}"#, quote(&other.to_string_lossy())),
    );
    assert!(err && text.contains(".ovr"), "{text}");
    let (text, err) = a.call("overrust_check", &format!(r#"{{"path":{}}}"#, quote(&path)));
    assert!(!err, "{text}");
}

fn program_file(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("overrust-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sums.ovr");
    std::fs::write(&path, PROGRAM).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn debug_runs_a_script_of_commands() {
    let path = program_file("debug");
    let mut child = Command::new(EXE)
        .args(["debug", &path, "--test", "sums", "--commands", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"break 4 if n == 2\nrun\nprint n\nback\nprint n\nprint total\ncontinue\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("n = 2"), "{text}");
    // Back from `total += n` with n = 2: the same line one turn of the
    // loop earlier (n = 1), before it ran (0 + 0 so far).
    let back = &text[text.find("(ovr) back").unwrap()..];
    assert!(
        back.contains("sums.ovr:4 (step)") && back.contains("n = 1"),
        "{text}"
    );
    assert!(back.contains("total = 0"), "{text}");
}

#[test]
fn a_goto_or_step_before_run_starts_from_the_first_action() {
    let path = program_file("goto");
    for (script, want) in [
        (
            "goto 5
quit
",
            "(goto)",
        ),
        (
            "step
quit
",
            "(step)",
        ),
    ] {
        let mut child = Command::new(EXE)
            .args(["debug", &path, "--test", "sums", "--commands", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(want), "{script:?}: {text}");
        assert!(!text.contains("the run ended"), "{script:?}: {text}");
    }
}

#[test]
fn trace_prints_actions_and_changes() {
    let path = program_file("trace");
    let out = Command::new(EXE)
        .args([
            "trace",
            &path,
            "--test",
            "sums",
            "--var",
            "total",
            "--no-actions",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("total = 3   (was 1)"), "{text}");
    assert!(!text.contains("Modify"), "--no-actions: {text}");

    let out = Command::new(EXE)
        .args([
            "trace",
            &path,
            "--test",
            "sums",
            "--summary",
            "--message-format",
            "json",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    let j = parse(text.trim()).expect("JSON");
    assert!(
        j.at(&["summary", "actions"])
            .as_f64()
            .is_some_and(|n| n > 0.0),
        "{text}"
    );
}

#[test]
fn trace_builds_the_goal_and_flags_it_is_given() {
    // A one-action `If` is a `Skip If` under `--goal size`.
    let dir = std::env::temp_dir().join(format!("overrust-cli-{}-goal", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("goal.ovr");
    std::fs::write(
        &path,
        "global n: Number = 0;\nglobal k: Number = 0;\n\
         rule \"r\" {\n    if k == 0 {\n        n = 1;\n    }\n    wait(1);\n    k = 1;\n}\n",
    )
    .unwrap();
    let path = path.to_string_lossy().into_owned();
    let trace = |extra: &[&str]| {
        let out = Command::new(EXE)
            .args(["trace", &path, "--seconds", "0.1"])
            .args(extra)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{extra:?}: {text}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        text
    };
    let default = trace(&[]);
    assert!(
        default.contains("  If\n") && !default.contains("Skip If"),
        "{default}"
    );
    let size = trace(&["--goal", "size"]);
    assert!(size.contains("  Skip If\n"), "{size}");
    assert!(trace(&["--experimental", "outline"]).contains("ran 0.10 s"));
    for (bad, want) in [
        (
            ["--goal", "tiny"],
            "`--goal` takes size, balanced, speed or a number",
        ),
        (
            ["--experimental", "nope"],
            "unknown experimental flag `nope`",
        ),
    ] {
        let out = Command::new(EXE)
            .args(["trace", &path])
            .args(bad)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(want),
            "{bad:?}"
        );
    }
}
