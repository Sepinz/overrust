//! `overrust test`: runs the program's `#[test]` functions.
//!
//! Each test is compiled on its own, with the whole program, into one more
//! rule (`test: name`, `Ongoing - Global`, last), through the same pipeline
//! and options as `compile`: the Workshop text a test runs is the text a
//! paste of that build would hold. The text is read back and run in the
//! simulator's test world, where nothing happens unless an action makes it
//! happen (no player events of their own, no deaths but those actions
//! cause), until the test's rule ends.
//!
//! A failed `assert` logs `[test] failed: ...` to the Inspector and ends
//! the test; a test that reaches its end logs `[test] passed`. Reading the
//! result from the Inspector log, rather than from the simulator's state,
//! keeps the same build checkable in the game itself: paste it and read
//! the Inspector.

use overrust_compiler::lower::{TEST_FAILED, TEST_PASSED, TEST_RULE};
use overrust_compiler::srcmap::{LineIndex, SourceLines};
use overrust_compiler::{Compilation, Options};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::ir::Src;
use overrust_workshop::sim::{Config, Outcome, Stop, TICK, simulate_until};
use std::fmt::Write;

/// The result of one test.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    /// Reached its end after this many seconds.
    Passed(f64),
    /// What failed, and where (`main.ovr:12`, or empty).
    Failed { why: String, at: String },
}

/// The world a test runs in: the default players, and no events but
/// those the program's actions cause.
pub fn world(seconds: f64) -> Config {
    Config {
        ticks: (seconds / TICK).round().clamp(1.0, 1e7) as u32,
        event_period: 0,
        rare_event_period: 0,
        death_period: 0,
        ..Config::default()
    }
}

/// Runs one compiled test (`c`, compiled with `Options::test`) named
/// `name`, for at most `seconds`.
pub fn run_one(c: &Compilation, sm: &SourceMap, name: &str, seconds: f64) -> Verdict {
    let fail = |why: String| Verdict::Failed {
        why,
        at: String::new(),
    };
    let Some(text) = c.output.as_deref() else {
        return fail("does not compile".into());
    };
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return fail("the compiled program could not be read back".into());
    }
    let rule_name = format!("{TEST_RULE}{name}");
    let Some(rule) = p.rules.iter().rposition(|r| r.name == rule_name) else {
        return fail("the test's rule is missing from the output".into());
    };
    let cfg = world(seconds);
    let (o, ended) = simulate_until(&p, &cfg, rule);
    let lines = SourceLines::new(c, sm);
    let index = LineIndex::new(text);
    let at = |src: Src| {
        p.origin_of(src)
            .map(|o| lines.describe(index.line(o.span.lo)))
            .unwrap_or_default()
    };
    verdict(&o, ended, seconds, &at)
}

/// The verdict on a run: its first failed assert, or how it ended.
fn verdict(o: &Outcome, ended: Option<u32>, seconds: f64, at: &dyn Fn(Src) -> String) -> Verdict {
    let log = overrust_catalog::catalog().action_by_ident("log_to_inspector");
    let logged = |text: &dyn Fn(&str) -> bool| {
        o.effects
            .iter()
            .filter(|e| Some(e.action) == log)
            .find_map(|e| {
                let s = e.args.first()?.to_string();
                text(&s).then_some((s, e.at))
            })
    };
    if let Some((s, src)) = logged(&|s| s.starts_with(TEST_FAILED)) {
        return Verdict::Failed {
            why: s[TEST_FAILED.len()..].to_string(),
            at: at(src),
        };
    }
    if let Some(stop) = o.stop {
        let why = match stop {
            Stop::ActionLimit { .. } => {
                "the server would crash: too many actions in one tick \
                                         (a loop that never waits?)"
            }
            Stop::CallDepth { .. } => "subroutine calls nested too deeply",
            Stop::ResourceLimit { .. } => "the simulator's memory bound was reached",
        };
        return Verdict::Failed {
            why: why.into(),
            at: at(o.stopped_at),
        };
    }
    match ended {
        Some(tick) if logged(&|s| s == TEST_PASSED).is_some() => {
            Verdict::Passed(f64::from(tick + 1) * TICK)
        }
        Some(_) => Verdict::Failed {
            why: "ended before its last line (an `abort`?)".into(),
            at: String::new(),
        },
        None => Verdict::Failed {
            why: format!("did not end within {seconds} s (try `--seconds`)"),
            at: String::new(),
        },
    }
}

/// Runs the tests of the program at `input` whose names contain `filter`,
/// each compiled with `opts`, and renders the report; `compile` compiles
/// the program with the options it is given. Returns the report and
/// whether every test passed.
pub fn run(
    tests: &[String],
    filter: Option<&str>,
    seconds: f64,
    opts: Options,
    compile: &dyn Fn(Options) -> Result<(Compilation, SourceMap), String>,
) -> (String, bool) {
    let chosen: Vec<(usize, &String)> = tests
        .iter()
        .enumerate()
        .filter(|(_, n)| filter.is_none_or(|f| n.contains(f)))
        .collect();
    let mut s = String::new();
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let _ = writeln!(s, "running {} test{}", chosen.len(), plural(chosen.len()));
    let mut failed = Vec::new();
    for &(i, name) in &chosen {
        let opts = Options {
            test: Some(i),
            ..opts
        };
        let v = match compile(opts) {
            Ok((c, sm)) => run_one(&c, &sm, name, seconds),
            Err(e) => Verdict::Failed {
                why: e,
                at: String::new(),
            },
        };
        match v {
            Verdict::Passed(t) => {
                let _ = writeln!(s, "test {name} ... ok ({t:.2} s)");
            }
            Verdict::Failed { why, at } => {
                let _ = writeln!(s, "test {name} ... FAILED");
                let _ = match at.as_str() {
                    "" => writeln!(s, "    {why}"),
                    at => writeln!(s, "    {at}: {why}"),
                };
                failed.push(name.as_str());
            }
        }
    }
    let ok = failed.is_empty();
    let _ = writeln!(
        s,
        "\ntest result: {}. {} passed; {} failed{}",
        if ok { "ok" } else { "FAILED" },
        chosen.len() - failed.len(),
        failed.len(),
        match tests.len() - chosen.len() {
            0 => String::new(),
            n => format!("; {n} filtered out"),
        }
    );
    (s, ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_compiler::compile_str;

    fn report(src: &str, filter: Option<&str>) -> (String, bool) {
        let (c, _) = compile_str("t.ovr", src, Options::default());
        assert!(c.output.is_some(), "{:?}", c.diags.list);
        let names: Vec<String> = c.tests.iter().map(|t| t.0.clone()).collect();
        run(&names, filter, 10.0, Options::default(), &|o| {
            Ok(compile_str("t.ovr", src, o))
        })
    }

    const GAME: &str = "global score: Number = 0;\n\
        fn add(n: Number) { score += n; }\n\
        rule \"doubles\" when score == 3 { score = 6; }\n\
        #[test]\nfn adds() {\n    add(3);\n    wait(0.1);\n    assert_eq(score, 6);\n}\n\
        #[test]\nfn wrong() {\n    add(1);\n    assert(score == 2, \"one is not two\");\n    add(5);\n}\n\
        #[test]\nfn hangs() {\n    wait_until(score > 100, 99999);\n}\n";

    #[test]
    fn passes_fails_and_names_the_failing_line() {
        let (r, ok) = report(GAME, None);
        assert!(!ok, "{r}");
        assert!(r.starts_with("running 3 tests\n"), "{r}");
        assert!(r.contains("test adds ... ok (0.1"), "{r}");
        assert!(
            r.contains("test wrong ... FAILED\n    t.ovr:13: one is not two\n"),
            "{r}"
        );
        assert!(
            r.contains("test hangs ... FAILED\n    did not end within 10 s"),
            "{r}"
        );
        assert!(r.contains("test result: FAILED. 1 passed; 2 failed"), "{r}");
    }

    #[test]
    fn assert_eq_shows_both_values() {
        let src = "global x: Number = 4;\n#[test]\nfn t() {\n    assert_eq(x + 1, 6);\n}\n";
        let (r, _) = report(src, None);
        assert!(r.contains("t.ovr:4: x + 1 == 6 (5 != 6)"), "{r}");
        // A comma inside an argument is not the one between them.
        let src = "global x: Number = 4;\n#[test]\nfn t() {\n    assert_eq(max(x, 1), 6);\n}\n";
        let (r, _) = report(src, None);
        assert!(r.contains("t.ovr:4: max(x, 1) == 6 (4 != 6)"), "{r}");
    }

    #[test]
    fn a_filter_picks_tests_by_name() {
        let (r, ok) = report(GAME, Some("add"));
        assert!(ok, "{r}");
        assert!(r.contains("1 passed; 0 failed; 2 filtered out"), "{r}");
    }

    #[test]
    fn deaths_actions_cause_fire_player_died_rules() {
        let src = "global deaths: Number = 0;\n\
            rule \"count\" on player_died { deaths += 1; }\n\
            #[test]\nfn kill_counts() {\n    kill(all_players());\n    wait(0.1);\n    assert_eq(deaths, 4);\n}\n";
        let (r, ok) = report(src, None);
        assert!(ok, "{r}");
    }

    #[test]
    fn tests_are_left_out_of_a_normal_build() {
        let (c, _) = compile_str("t.ovr", GAME, Options::default());
        let out = c.output.unwrap();
        assert!(!out.contains("[test]") && !out.contains("test: "), "{out}");
        assert_eq!(c.tests.len(), 3);
    }

    #[test]
    fn a_test_build_ends_with_the_test_rule_and_its_inspector_logs() {
        let opts = Options {
            test: Some(1),
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", GAME, opts);
        let out = c.output.unwrap();
        let last = out.rfind("rule(").unwrap();
        let rule = &out[last..];
        assert!(rule.starts_with("rule(\"test: wrong\")"), "{rule}");
        assert!(rule.contains("Ongoing - Global"), "{rule}");
        assert!(
            rule.contains("Log To Inspector(Custom String(\"[test] failed: one is not two\"))"),
            "{rule}"
        );
        assert!(rule.contains("[test] passed"), "{rule}");
        // The other tests stay out.
        assert!(!out.contains("test: adds"), "{out}");
    }

    #[test]
    fn a_test_returning_early_passes() {
        let src = "global x: Number = 1;\n#[test]\nfn t() {\n    if x == 1 {\n        return;\n    }\n    assert(false);\n}\n";
        let (r, ok) = report(src, None);
        assert!(ok, "{r}");
    }

    #[test]
    fn a_test_with_parameters_is_an_error() {
        let src = "#[test]\nfn t(n: Number) {\n}\n";
        let opts = Options {
            test: Some(0),
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", src, opts);
        assert!(
            c.diags.list.iter().any(|d| d.code == "E0477"),
            "{:?}",
            c.diags.list
        );
    }

    #[test]
    fn assert_outside_a_test_is_an_error() {
        let src = "rule \"r\" { assert(true); }\n";
        let (c, _) = compile_str("t.ovr", src, Options::default());
        assert!(
            c.diags.list.iter().any(|d| d.code == "E0474"),
            "{:?}",
            c.diags.list
        );
    }
}
