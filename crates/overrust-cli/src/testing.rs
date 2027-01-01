//! `overrust test`: runs the program's `#[test]` functions.
//!
//! Each test is compiled on its own, with the whole program, into one more
//! rule (`test: name`, `Ongoing - Global`, last), through the same pipeline
//! and options as `compile`: the Workshop text a test runs is the text a
//! paste of that build would hold. The text is read back and run in the
//! simulator's test world (`sim/script.rs`), where nothing happens unless
//! an action makes it happen, until the test's rule ends.
//!
//! A failed `assert` logs `[test] failed: ...` to the Inspector and ends
//! the test; a test that reaches its end logs `[test] passed`. Reading the
//! result from the Inspector log, rather than from the simulator's state,
//! keeps the same build checkable in the game itself: paste it and read
//! the Inspector.

use overrust_compiler::lower::{TEST_FAILED, TEST_PASSED, TEST_RULE, TestInfo};
use overrust_compiler::srcmap::{LineIndex, SourceLines};
use overrust_compiler::{Compilation, Options};
use overrust_debug::map::DebugMap;
use overrust_syntax::diag::Severity;
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::ir::Src;
use overrust_workshop::sim::fidelity::Reliance;
use overrust_workshop::sim::{
    Config, JOIN_DELAY_MEASURED, Join, LATE_SAMPLING_TICKS, Order, Outcome, Schedule, Stop, TICK,
    simulate_until,
};
use std::fmt::Write;

mod calls;
use calls::Calls;

/// Actions on the game shown before a failure.
const TRACE: usize = 8;

/// How a rule of statements shared between places starts in the output.
const SHARED_RULE: &str = "rule(\"_outline";

/// Where something happened in the source.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// `main.ovr:12 via main.ovr:30`.
    pub describe: String,
    /// The innermost file and line (1-based).
    pub file: String,
    pub line: u32,
}

/// The place of an action, given its origin and the frames that ran it
/// (none: not known).
type PlaceOf<'a> = dyn Fn(Src, &[(usize, usize)]) -> Option<Place> + 'a;

/// The result of one test.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    /// Reached its end after this many seconds.
    Passed(f64),
    /// What failed, where, and the last actions on the game before it.
    Failed {
        why: String,
        at: Option<Place>,
        trace: Vec<String>,
    },
    /// `#[ignore]`.
    Ignored,
}

/// What the command line asks of every test.
#[derive(Clone, Copy, Debug)]
pub struct RunOptions<'a> {
    /// Run the tests whose names contain this.
    pub filter: Option<&'a str>,
    /// `--exact`: the filter is the whole name, not a part of it.
    pub exact: bool,
    /// The time limit of a test that sets none.
    pub seconds: f64,
    /// The seed of every test, over its own.
    pub seed: Option<u64>,
    /// Run `#[ignore]` tests too.
    pub ignored: bool,
    /// `--fidelity strict`: a test that passes only by relying on
    /// behaviour the simulator does not know (unknown or contradicted,
    /// `sim/fidelity.rs`) fails.
    pub strict: bool,
}

/// The world a test runs in: its players, seed and time limit, and no
/// events but those the program's actions cause (unless it asks for
/// random ones). The debugger runs tests in the same world.
pub fn world(t: &TestInfo, o: &RunOptions) -> Config {
    overrust_debug::prepare::test_world(t, o.seconds, o.seed)
}

/// Runs one compiled test (`c`, compiled with `Options::test`): its
/// verdict, and what the simulator relied on to reach it. With
/// `Options::places`, what statements shared between places did is told of
/// the place they ran for; where that is not known, of none.
pub fn run_one(
    c: &Compilation,
    sm: &SourceMap,
    t: &TestInfo,
    o: &RunOptions,
) -> (Verdict, Reliance) {
    let fail = |why: String| {
        (
            Verdict::Failed {
                why,
                at: None,
                trace: Vec::new(),
            },
            Reliance::default(),
        )
    };
    let Some(text) = c.output.as_deref() else {
        return fail(not_compiled(c, sm));
    };
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return fail(crate::unreadable(&d));
    }
    let rule_name = format!("{TEST_RULE}{}", t.name);
    let Some(rule) = p.rules.iter().rposition(|r| r.name == rule_name) else {
        return fail("the test's rule is missing from the output".into());
    };
    let cfg = world(t, o);
    let lines = SourceLines::new(c, sm);
    let index = LineIndex::new(text);
    let shared = shared_lines(text);
    let map = c.debug.is_some().then(|| DebugMap::new(c, sm, &p));
    let run = |cfg: &Config| match map {
        Some(_) => calls::simulate(&p, cfg, rule),
        None => {
            let (out, ended) = simulate_until(&p, cfg, rule);
            (out, ended, Calls::default())
        }
    };
    let (out, ended, calls) = run(&cfg);
    let at = |src: Src, frames: &[(usize, usize)]| -> Option<Place> {
        let ran = map.as_ref().zip(frames.last());
        if let Some((map, _)) = ran.filter(|(map, last)| map.is_shared(last.0)) {
            return shared_place(map, &lines, frames);
        }
        let line = index.line(p.origin_of(src)?.span.lo);
        if ran.is_none() && shared.iter().any(|r| r.contains(&line)) {
            return None;
        }
        let chain = lines.chain(line);
        let inner = chain.first()?;
        Some(Place {
            describe: lines.describe(line),
            file: inner.file.clone(),
            line: inner.line,
        })
    };
    let secs = f64::from(cfg.ticks) * TICK;
    let v = verdict(&out, ended, secs, &calls, &at);
    let v = match v {
        // The join delay varies in game (49 to 84 ticks measured), and its
        // detector (`sched.join-tick`) sees only one way a run can depend on
        // it: with players in the world, strict always runs both measured
        // extremes too.
        Verdict::Passed(_)
            if o.strict && (out.reliance.is_doubtful() || !cfg.players.is_empty()) =>
        {
            // An unknown schedule is settled when the alternative gives
            // the same verdict.
            let mut settled: Vec<&str> = Vec::new();
            for (alt, ids, what) in alternatives(&out.reliance, !cfg.players.is_empty()) {
                let cfg = Config {
                    schedule: alt,
                    ..cfg.clone()
                };
                let (alt_out, alt_ended, calls) = run(&cfg);
                match verdict(&alt_out, alt_ended, secs, &calls, &at) {
                    // A run is never ignored: that is the test's own mark.
                    Verdict::Passed(_) | Verdict::Ignored => settled.extend_from_slice(ids),
                    Verdict::Failed { why, at, trace } => {
                        let v = Verdict::Failed {
                            why: format!(
                                "passes in the simulator's schedule, but fails {what}, which the game may do: {why}"
                            ),
                            at,
                            trace,
                        };
                        return (v, out.reliance);
                    }
                }
            }
            let doubtful = |r: &&overrust_workshop::sim::fidelity::Relied| {
                r.evidence().is_doubtful() && !settled.contains(&r.id().as_str())
            };
            let Some(first) = out.reliance.items.iter().find(doubtful) else {
                return (v, out.reliance);
            };
            Verdict::Failed {
                why: format!(
                    "passes only by relying on behaviour the simulator does not know ({}): {}",
                    first.id(),
                    first.summary()
                ),
                at: at(first.first_at, &[]),
                trace: Vec::new(),
            }
        }
        v => v,
    };
    (v, out.reliance)
}

/// The alternative schedules a run's reliance calls for: each with the
/// ledger entries it settles when the verdict holds under it, and what it
/// does, for the failure message. With `players` (starting players in the
/// world) the joins at the earliest and latest measured delays are always
/// among them: a run can depend on the delay without recording
/// `sched.join-tick`.
fn alternatives(
    r: &Reliance,
    players: bool,
) -> Vec<(Schedule, &'static [&'static str], &'static str)> {
    let relies = |id: &str| r.items.iter().any(|x| x.id() == id);
    let mut out: Vec<(Schedule, &'static [&'static str], &'static str)> = Vec::new();
    if relies("sched.order-mixed") {
        for (order, what) in [
            (
                Order::Listed,
                "when all rules run in list order, a resumed wait in its rule's place",
            ),
            (
                Order::PlayersFirst,
                "when player rules run before global rules",
            ),
        ] {
            out.push((
                Schedule {
                    order,
                    ..Schedule::default()
                },
                &["sched.order-mixed"],
                what,
            ));
        }
    }
    if players || relies("sched.join-tick") {
        let [early, late] = JOIN_DELAY_MEASURED;
        for (d, what) in [
            (
                early,
                "when the players join at the earliest measured delay (49 ticks after the first pass)",
            ),
            (
                late,
                "when the players join at the latest measured delay (84 ticks after the first pass)",
            ),
        ] {
            out.push((
                Schedule {
                    join: Join::After(d),
                    ..Schedule::default()
                },
                &["sched.join-tick"],
                what,
            ));
        }
    }
    if relies("cond.sampled") || relies("cond.volatile") {
        out.push((
            Schedule {
                sample_every: LATE_SAMPLING_TICKS,
                ..Schedule::default()
            },
            &["cond.sampled", "cond.volatile"],
            "when conditions see sampled values late",
        ));
    }
    out
}

/// The Inspector logs of the test's own markers, and its other actions.
fn is_marker(e: &overrust_workshop::sim::Effect, log: Option<overrust_catalog::ActionId>) -> bool {
    Some(e.action) == log
        && e.args
            .first()
            .is_some_and(|a| a.to_string().starts_with("[test] "))
}

/// The verdict on a run: its first failed assert, or how it ended.
fn verdict(o: &Outcome, ended: Option<u32>, seconds: f64, calls: &Calls, at: &PlaceOf) -> Verdict {
    // Of the effect at index `i`.
    let place = |i: usize| at(o.effects[i].at, calls.effects.get(i).map_or(&[], |f| f));
    let log = overrust_catalog::catalog().action_by_ident("log_to_inspector");
    let marker = |prefix: &str| {
        o.effects
            .iter()
            .position(|e| is_marker(e, log) && e.args[0].to_string().starts_with(prefix))
    };
    // The last actions on the game before index `end`, with their lines.
    let trace = |end: usize| -> Vec<String> {
        let shown: Vec<_> = o.effects[..end]
            .iter()
            .enumerate()
            .filter(|(_, e)| !is_marker(e, log))
            .collect();
        shown[shown.len().saturating_sub(TRACE)..]
            .iter()
            .map(|&(i, e)| {
                let place = place(i)
                    .map(|p| format!("  [{}]", p.describe))
                    .unwrap_or_default();
                format!(
                    "{:7.2} s  {}{place}",
                    f64::from(e.tick) * TICK,
                    e.describe()
                )
            })
            .collect()
    };
    if let Some(i) = marker(TEST_FAILED) {
        let e = &o.effects[i];
        return Verdict::Failed {
            why: e.args[0].to_string()[TEST_FAILED.len()..].to_string(),
            at: place(i),
            trace: trace(i),
        };
    }
    if let Some(stop) = o.stop {
        let why = match stop {
            Stop::ActionLimit { .. } => {
                "the server would crash: too many actions in one tick (a loop that never waits?)"
            }
            Stop::WorkLimit { .. } => {
                "the server would crash: more work in one tick than the simulator's provisional budget (a loop that never waits?)"
            }
            Stop::CallDepth { .. } => "subroutine calls nested too deeply",
            Stop::ResourceLimit { .. } => "the simulator's memory bound was reached",
            Stop::Halted { .. } => "stopped by the debugger",
        };
        return Verdict::Failed {
            why: why.into(),
            at: at(o.stopped_at, &calls.last),
            trace: trace(o.effects.len()),
        };
    }
    match ended {
        Some(tick) if marker(TEST_PASSED).is_some() => Verdict::Passed(f64::from(tick + 1) * TICK),
        Some(_) => Verdict::Failed {
            why: "ended before its last line (an `abort`?)".into(),
            at: None,
            trace: trace(o.effects.len()),
        },
        None => Verdict::Failed {
            why: format!("did not end within {seconds} s (`#[test(seconds: N)]` or `--seconds`)"),
            at: None,
            trace: trace(o.effects.len()),
        },
    }
}

/// The tests to run, by index into `tests`: those whose names contain the
/// filter, or with `--exact` those named it. An `#[ignore]` test runs only
/// with `--ignored`, or when the filter is its exact name.
fn chosen<'t>(tests: &'t [TestInfo], o: &RunOptions) -> Vec<(usize, &'t TestInfo, bool)> {
    tests
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            o.filter.is_none_or(|f| {
                if o.exact {
                    t.name == f
                } else {
                    t.name.contains(f)
                }
            })
        })
        .map(|(i, t)| {
            let run = !t.ignore || o.ignored || o.filter == Some(t.name.as_str());
            (i, t, run)
        })
        .collect()
}

/// One test's name and verdict, and what the simulator relied on.
pub struct Ran<'t> {
    pub test: &'t TestInfo,
    pub verdict: Verdict,
    pub reliance: Reliance,
    /// Why values may have been shared in a failed test's own build.
    pub shared: Vec<String>,
}

/// Warnings that two runs of a body share what it stores. A test's own
/// build can have one that the mode does not: there the test calls too.
const SHARED: [&str; 4] = ["W0106", "W0109", "W0110", "W0112"];

/// Those of `c` that `mode` does not have.
fn newly_shared(c: &Compilation, mode: &Compilation) -> Vec<String> {
    let of = |c: &Compilation| -> Vec<String> {
        (c.diags.list.iter())
            .filter(|d| SHARED.contains(&d.code))
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect()
    };
    let known = of(mode);
    of(c).into_iter().filter(|w| !known.contains(w)).collect()
}

/// "does not compile", with the errors of the test's build and where
/// each is: a test's build can fail where `check` passes (a copy of a
/// subroutine of its own, more subroutines), and saying nothing more
/// would leave the user with no way on.
fn not_compiled(c: &Compilation, sm: &SourceMap) -> String {
    let errors: Vec<_> = (c.diags.list.iter())
        .filter(|d| d.severity == Severity::Error)
        .collect();
    // The test's own part does not fit on the mode (E0476): said as it is.
    if !errors.is_empty() && errors.iter().all(|d| d.code == "E0476") {
        let said: Vec<&str> = errors.iter().map(|d| d.message.as_str()).collect();
        return said.join("; ");
    }
    let mut out = String::from("does not compile");
    let errors = c
        .diags
        .list
        .iter()
        .filter(|d| d.severity == Severity::Error);
    for d in errors.take(5) {
        let at = sm.lookup(d.span.lo).map(|id| {
            let f = sm.file(id);
            let (line, col) = f.line_col(d.span.lo - f.base);
            let name = std::path::Path::new(&f.name)
                .file_name()
                .map_or(f.name.clone(), |n| n.to_string_lossy().into_owned());
            format!(" ({name}:{}:{})", line + 1, col + 1)
        });
        out.push_str(&format!(
            "\n      error[{}]: {}{}",
            d.code,
            d.message,
            at.unwrap_or_default()
        ));
        for n in &d.notes {
            out.push_str(&format!("\n        note: {n}"));
        }
    }
    out
}

/// Why the build `c` of a test would not test what ships: its rules of
/// the mode are not those of `mode` (a compiler fault; nothing is run).
fn not_the_mode(mode: &Compilation, c: &Compilation) -> Option<String> {
    let (Some(m), Some(b)) = (&mode.output, &c.output) else {
        return None;
    };
    overrust_compiler::mode_differs(m, b).map(|at| {
        format!(
            "not run: in this test's build, {at} of the mode is not as \
             `overrust compile` gives it, so the test would not test what ships \
             (a compiler fault; please report it)"
        )
    })
}

/// The place of a shared statement these frames run it for.
fn shared_place(map: &DebugMap, lines: &SourceLines, frames: &[(usize, usize)]) -> Option<Place> {
    let chain = map.chain_of(map.chain_in(frames, frames.len() - 1));
    let inner = chain.first()?;
    let names: Vec<String> = chain
        .iter()
        .filter_map(|l| Some(lines.origin_chain(l.origin).first()?.0.short()))
        .collect();
    Some(Place {
        describe: names.join(" via "),
        file: map.files.get(inner.file as usize)?.clone(),
        line: inner.line,
    })
}

/// The lines of the output with statements shared between places.
fn shared_lines(text: &str) -> Vec<std::ops::Range<u32>> {
    let mut out: Vec<std::ops::Range<u32>> = Vec::new();
    for (l, line) in (0..).zip(text.lines()) {
        if line.starts_with(SHARED_RULE) {
            out.push(l..u32::MAX);
        } else if line.starts_with("rule(")
            && let Some(r) = out.last_mut().filter(|r| r.end == u32::MAX)
        {
            r.end = l;
        }
    }
    out
}

/// The build of a failed test again, with what tells the places of its
/// shared statements apart. `None`: it shares none.
fn placed(
    c: &Compilation,
    opts: Options,
    compile: &dyn Fn(Options) -> Result<(Compilation, SourceMap), String>,
) -> Option<(Compilation, SourceMap)> {
    c.output.as_ref().filter(|t| !shared_lines(t).is_empty())?;
    let again = compile(Options {
        places: true,
        ..opts
    });
    again.ok().filter(|(d, _)| d.output == c.output)
}

/// Runs the chosen tests of `mode`, each compiled with `opts` and `compile`.
pub fn run_all<'t>(
    mode: &'t Compilation,
    o: &RunOptions,
    opts: Options,
    compile: &dyn Fn(Options) -> Result<(Compilation, SourceMap), String>,
) -> Vec<Ran<'t>> {
    let shown = Some(mode.counts.elements);
    // A test's build keeps the Inspector on (O10): its mode is compared
    // with the mode compiled the same way, which differs from what ships
    // only in that documented, test-only setting.
    let same_inspector;
    let reference = if opts.experimental.inspector_off {
        let mut x = opts.experimental;
        x.inspector_off = false;
        let ro = Options {
            experimental: x,
            mode_elements: shown,
            ..opts
        };
        same_inspector = compile(ro).ok().map(|(c, _)| c);
        same_inspector.as_ref()
    } else {
        Some(mode)
    };
    chosen(&mode.tests, o)
        .into_iter()
        .map(|(i, t, run)| {
            let mut shared = Vec::new();
            let (verdict, reliance) = if !run {
                (Verdict::Ignored, Reliance::default())
            } else {
                let opts = Options {
                    test: Some(i),
                    mode_elements: shown,
                    ..opts
                };
                match compile(opts) {
                    Ok((c, sm)) => {
                        let why = match reference {
                            Some(r) => not_the_mode(r, &c),
                            None => Some("not run: the mode does not compile with the Inspector on, as a test's build has it".to_string()),
                        };
                        if let Some(why) = why {
                            return Ran {
                                test: t,
                                verdict: Verdict::Failed {
                                    why,
                                    at: None,
                                    trace: Vec::new(),
                                },
                                reliance: Reliance::default(),
                                shared,
                            };
                        }
                        let ran = run_one(&c, &sm, t, o);
                        if matches!(ran.0, Verdict::Failed { .. }) {
                            shared = newly_shared(&c, mode);
                            placed(&c, opts, compile)
                                .map_or(ran, |(c, sm)| run_one(&c, &sm, t, o))
                        } else {
                            ran
                        }
                    }
                    Err(e) => (
                        Verdict::Failed {
                            why: e,
                            at: None,
                            trace: Vec::new(),
                        },
                        Reliance::default(),
                    ),
                }
            };
            Ran {
                test: t,
                verdict,
                reliance,
                shared,
            }
        })
        .collect()
}

/// Counts of passed, failed and ignored tests.
fn counts(ran: &[Ran]) -> (usize, usize, usize) {
    let n = |f: fn(&Verdict) -> bool| ran.iter().filter(|r| f(&r.verdict)).count();
    (
        n(|v| matches!(v, Verdict::Passed(_))),
        n(|v| matches!(v, Verdict::Failed { .. })),
        n(|v| matches!(v, Verdict::Ignored)),
    )
}

/// Whether every test that ran passed.
pub fn all_passed(ran: &[Ran]) -> bool {
    counts(ran).1 == 0
}

/// Whether strict fails a passing test with this reliance whatever its
/// alternative schedules give: something doubtful that none can settle.
fn strict_must_fail(r: &Reliance) -> bool {
    let settled: Vec<&str> = alternatives(r, true)
        .iter()
        .flat_map(|(_, ids, _)| ids.iter().copied())
        .collect();
    (r.items.iter()).any(|x| x.evidence().is_doubtful() && !settled.contains(&x.id().as_str()))
}

/// The report for a person. A run with `strict` has given its verdict on
/// doubtful behaviour, so only another says what strict would do.
pub fn human(ran: &[Ran], total: usize, strict: bool) -> String {
    let mut s = String::new();
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let _ = writeln!(s, "running {} test{}", ran.len(), plural(ran.len()));
    for r in ran {
        let name = &r.test.name;
        match &r.verdict {
            Verdict::Passed(t) => {
                let _ = writeln!(s, "test {name} ... ok ({t:.2} s)");
                if let Some(line) = r.reliance.line(4) {
                    let _ = writeln!(s, "    {line}");
                }
            }
            Verdict::Ignored => {
                let _ = writeln!(s, "test {name} ... ignored");
            }
            Verdict::Failed { why, at, trace } => {
                let _ = writeln!(s, "test {name} ... FAILED");
                let _ = match at {
                    Some(p) => writeln!(s, "    {}: {why}", p.describe),
                    None => writeln!(s, "    {why}"),
                };
                for w in &r.shared {
                    let _ = writeln!(s, "    in this test's build, {w}");
                }
                if let Some(line) = r.reliance.line(4) {
                    let _ = writeln!(s, "    {line}");
                }
                if !trace.is_empty() {
                    let _ = writeln!(s, "    last actions on the game:");
                    for line in trace {
                        let _ = writeln!(s, "    {line}");
                    }
                }
            }
        }
    }
    let doubts: Vec<&Ran> = ran.iter().filter(|r| r.reliance.is_doubtful()).collect();
    let doubtful = doubts.len();
    if doubtful > 0 && !strict {
        let sure = doubts.iter().all(|r| strict_must_fail(&r.reliance));
        let _ = writeln!(
            s,
            "\n{doubtful} test{} rel{} on behaviour the simulator does not know \
             (unknown or contradicted): `overrust test --fidelity strict` {} {}",
            plural(doubtful),
            if doubtful == 1 { "ies" } else { "y" },
            if sure { "fails" } else { "may fail" },
            if doubtful == 1 { "it" } else { "them" },
        );
    }
    let (passed, failed, ignored) = counts(ran);
    let _ = writeln!(
        s,
        "\ntest result: {}. {passed} passed; {failed} failed{}{}",
        if failed == 0 { "ok" } else { "FAILED" },
        match ignored {
            0 => String::new(),
            n => format!("; {n} ignored"),
        },
        match total - ran.len() {
            0 => String::new(),
            n => format!("; {n} filtered out"),
        }
    );
    s
}

/// One JSON object per line: each test, then the totals
/// (`docs/testing.md` lists the fields).
pub fn json_lines(ran: &[Ran], total: usize) -> String {
    let mut s = String::new();
    for r in ran {
        s.push_str("{\"type\":\"test\",\"name\":");
        overrust_json::write_str(&mut s, &r.test.name);
        match &r.verdict {
            Verdict::Passed(t) => {
                let _ = write!(s, ",\"result\":\"passed\",\"seconds\":{t:.3}");
            }
            Verdict::Ignored => s.push_str(",\"result\":\"ignored\""),
            Verdict::Failed { why, at, trace } => {
                s.push_str(",\"result\":\"failed\",\"message\":");
                overrust_json::write_str(&mut s, why);
                if let Some(p) = at {
                    s.push_str(",\"file\":");
                    overrust_json::write_str(&mut s, &p.file);
                    let _ = write!(s, ",\"line\":{},\"location\":", p.line);
                    overrust_json::write_str(&mut s, &p.describe);
                }
                s.push_str(",\"trace\":[");
                for (k, line) in trace.iter().enumerate() {
                    if k > 0 {
                        s.push(',');
                    }
                    overrust_json::write_str(&mut s, line.trim());
                }
                s.push(']');
            }
        }
        assumptions_json(&mut s, &r.reliance);
        s.push_str("}\n");
    }
    let (passed, failed, ignored) = counts(ran);
    let _ = writeln!(
        s,
        "{{\"type\":\"summary\",\"passed\":{passed},\"failed\":{failed},\"ignored\":{ignored},\"filtered\":{}}}",
        total - ran.len()
    );
    s
}

/// `,"assumptions":[...]`: what the simulator relied on that is not
/// measured in game, most doubtful first (nothing if none).
pub fn assumptions_json(s: &mut String, r: &Reliance) {
    if r.is_empty() {
        return;
    }
    s.push_str(",\"assumptions\":[");
    for (k, item) in r.items.iter().enumerate() {
        if k > 0 {
            s.push(',');
        }
        s.push_str("{\"id\":");
        overrust_json::write_str(s, &item.id());
        let _ = write!(
            s,
            ",\"evidence\":\"{}\",\"count\":{},\"first_tick\":{},\"summary\":",
            item.evidence(),
            item.count,
            item.first_tick
        );
        overrust_json::write_str(s, &item.summary());
        s.push('}');
    }
    s.push(']');
}

/// `text` with the five XML special characters escaped.
fn xml(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\'' => s.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\t') => {}
            c => s.push(c),
        }
    }
    s
}

/// A JUnit XML report, the format CI systems read test results in.
pub fn junit(ran: &[Ran], suite: &str) -> String {
    let (_, failed, ignored) = counts(ran);
    let time: f64 = ran
        .iter()
        .map(|r| match r.verdict {
            Verdict::Passed(t) => t,
            _ => 0.0,
        })
        .sum();
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        s,
        "<testsuites><testsuite name=\"{}\" tests=\"{}\" failures=\"{failed}\" errors=\"0\" skipped=\"{ignored}\" time=\"{time:.3}\">",
        xml(suite),
        ran.len()
    );
    for r in ran {
        let name = xml(&r.test.name);
        let (t, body) = match &r.verdict {
            Verdict::Passed(t) => (*t, String::new()),
            Verdict::Ignored => (0.0, "<skipped/>".to_string()),
            Verdict::Failed { why, at, trace } => {
                let message = match at {
                    Some(p) => format!("{}: {why}", p.describe),
                    None => why.clone(),
                };
                (
                    0.0,
                    format!(
                        "<failure message=\"{}\">{}</failure>",
                        xml(&message),
                        xml(&trace.join("\n"))
                    ),
                )
            }
        };
        let _ = writeln!(
            s,
            "  <testcase name=\"{name}\" classname=\"{}\" time=\"{t:.3}\">{body}</testcase>",
            xml(suite)
        );
    }
    s.push_str("</testsuite></testsuites>\n");
    s
}

#[cfg(test)]
mod tests;
