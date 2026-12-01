//! The design note's checks of the debugger as a whole, on the repository's
//! programs rather than small hand-made ones:
//!
//! * every action of every program maps to a source line;
//! * stepping back then forward lands where it was, in the same state;
//! * a local the debugger shows has the value the program itself logs.

use overrust_compiler::FsLoader;
use overrust_debug::engine::{Event, Exception, Query, Reason, Reply, Resume, Stopped};
use overrust_debug::prepare::{Prepared, Target, prepare};
use overrust_debug::session::Session;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The repository's programs (a `mod` program by its main file).
fn corpus() -> Vec<PathBuf> {
    let r = root();
    let mut files = Vec::new();
    for dir in [
        "crates/overrust-compiler/tests/cases",
        "crates/overrust-compiler/tests/behaviour",
        "examples",
        "verify",
        "bench/modes/koth",
    ] {
        for e in std::fs::read_dir(r.join(dir)).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|e| e == "ovr") {
                files.push(p);
            }
        }
    }
    files.push(r.join("examples/zone/main.ovr"));
    files.sort();
    files
}

fn load(p: &Path, target: &Target) -> Option<Prepared> {
    let text = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
    prepare(&p.to_string_lossy(), text, &FsLoader, target).ok()
}

/// The names of a program's tests (none when it does not compile).
fn tests_of(p: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
    let (c, _) = overrust_compiler::compile_str("t.ovr", &text, Default::default());
    c.tests.iter().map(|t| t.name.clone()).collect()
}

#[test]
fn every_action_maps_to_a_source_line() {
    let mut programs = 0;
    let mut actions = 0;
    for p in corpus() {
        let tests = tests_of(&p);
        let targets = std::iter::once(None).chain(tests.into_iter().map(Some));
        for test in targets {
            for optimize in [true, false] {
                let target = Target {
                    test: test.clone(),
                    optimize,
                    ..Target::default()
                };
                // Programs that are meant not to compile (`*.err.ovr`).
                let Some(prep) = load(&p, &target) else {
                    continue;
                };
                let map = &prep.launch.map;
                let (mapped, all) = map.coverage();
                let mut missing = Vec::new();
                for (li, list) in map.lists.iter().enumerate() {
                    let rule = map.rules.get(list.rule).map_or("?", String::as_str);
                    // Rules the compiler adds (globals' initial values).
                    if rule.starts_with("OverRust: ") {
                        continue;
                    }
                    for e in 0..list.srcs.len() {
                        if map.chain(li, e).is_empty() {
                            missing.push(format!("{rule} #{e}"));
                        }
                    }
                }
                assert!(
                    missing.is_empty(),
                    "{} (test {test:?}, optimize {optimize}): {mapped} of {all} actions mapped; unmapped: {missing:?}",
                    p.display()
                );
                // Each line with actions is a place a breakpoint binds.
                for f in 0..map.files.len() as u32 {
                    for line in map.lines_with_actions(f) {
                        assert_eq!(map.bind(f, line).map(|b| b.0), Some(line));
                    }
                }
                programs += 1;
                actions += all;
            }
        }
    }
    assert!(programs > 60, "{programs} builds");
    eprintln!("{programs} builds, {actions} actions, all mapped");
}

struct Driver {
    s: Session,
    ev: Receiver<Event>,
}

impl Driver {
    fn start(prep: Prepared, catch: &[Exception]) -> Driver {
        let (tx, ev) = channel();
        let mut launch = prep.launch;
        launch.stop_on_entry = true;
        let s = Session::start(launch, move |e| {
            let _ = tx.send(e);
        });
        s.set_exceptions(catch.to_vec());
        s.begin();
        Driver { s, ev }
    }

    fn stop(&mut self) -> Option<Stopped> {
        loop {
            match self
                .ev
                .recv_timeout(Duration::from_secs(60))
                .expect("an event")
            {
                Event::Stopped(s) => return Some(s),
                Event::Ended(_) => return None,
                _ => {}
            }
        }
    }

    fn go(&mut self, how: Resume) -> Option<Stopped> {
        self.s.resume(how);
        self.stop()
    }

    /// Everything a user can see at a stop: where, the stack, and the
    /// values of the globals.
    fn state(&self, s: &Stopped) -> String {
        let Reply::Stack(frames) = self.s.query(Query::Stack { thread: s.thread }) else {
            panic!()
        };
        let mut out = format!("{} {} {:?}\n", s.actions, s.tick, s.at);
        for f in &frames {
            out += &format!("  {} {:?}\n", f.name, f.at.as_ref().map(|a| a.line));
        }
        let Reply::Scopes(scopes) = self.s.query(Query::Scopes {
            frame: frames[0].id,
        }) else {
            panic!()
        };
        for sc in scopes.iter().filter(|s| s.name != "Players") {
            if let Reply::Variables(vars) = self.s.query(Query::Variables {
                reference: sc.reference,
            }) {
                for v in vars {
                    out += &format!("  {}.{} = {}\n", sc.name, v.name, v.value);
                }
            }
        }
        out
    }
}

/// A small deterministic generator (no external crates).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

#[test]
fn stepping_back_then_forward_lands_where_it_was() {
    let r = root();
    let mut rng = Rng(0x5eed_1234);
    let mut checked = 0;
    let programs = [
        "crates/overrust-compiler/tests/behaviour/subroutines.ovr",
        "crates/overrust-compiler/tests/behaviour/structs.ovr",
        "crates/overrust-compiler/tests/behaviour/checks.ovr",
        "examples/streaks.ovr",
        "bench/modes/koth/koth.ovr",
    ];
    for path in programs {
        for optimize in [true, false] {
            let target = Target {
                optimize,
                seconds: Some(5.0),
                ..Target::default()
            };
            let prep = load(&r.join(path), &target).unwrap_or_else(|| panic!("{path} compiles"));
            let mut d = Driver::start(prep, &[]);
            let Some(mut s) = d.stop() else { continue };
            for _ in 0..150 {
                if rng.below(3) == 0 {
                    let here = d.state(&s);
                    let Some(back) = d.go(Resume::StepBack) else {
                        panic!("{path}: stepping back ended the run")
                    };
                    if back.actions == s.actions {
                        // At the very start: nothing before it.
                        s = back;
                        continue;
                    }
                    assert!(
                        back.actions < s.actions,
                        "{path}: back went forward: {back:?}"
                    );
                    let mut again = d.go(Resume::StepIn).expect("forward again");
                    // Arriving at an inlined call shows the call line first
                    // (the callee's frames hidden); stepping in shows them
                    // without running anything. Same action, same state.
                    for _ in 0..4 {
                        if again.actions != s.actions || d.state(&again) == here {
                            break;
                        }
                        let next = d.go(Resume::StepIn).expect("into the call");
                        if next.actions != again.actions {
                            again = next;
                            break;
                        }
                        again = next;
                    }
                    assert_eq!(
                        d.state(&again),
                        here,
                        "{path} (optimize {optimize}): back then forward"
                    );
                    s = again;
                    checked += 1;
                } else {
                    match d.go(Resume::StepIn) {
                        Some(n) => s = n,
                        None => break,
                    }
                }
            }
            d.s.halt();
        }
    }
    assert!(checked > 40, "{checked} round trips");
    eprintln!("{checked} round trips, all back where they were");
}

/// Locals assigned in many ways, each logged: at each log the debugger
/// stops (it catches Inspector logs), and the local it shows must hold
/// what the log prints. A local the compiler did away with may show as
/// `<inlined>`; it must never show a wrong value.
const LOGGED: &str = "\
global total: Number = 0;
global items: Array<Number> = [];

fn twice(x: Number) -> Number {
    let y = x * 2;
    log_to_inspector(y);
    return y;
}

fn bump(by: Number) {
    total += by;
    log_to_inspector(by);
}

#[test]
fn logged() {
    let a = 3;
    log_to_inspector(a);
    let b = a + 4;
    log_to_inspector(b);
    let mut c = 0;
    for i in 0..4 {
        c += i;
        log_to_inspector(c);
        bump(i);
    }
    let d = twice(c);
    log_to_inspector(d);
    let mut e = 1;
    while e < 20 {
        e = e * 3;
        log_to_inspector(e);
    }
    items.push(e);
    let f = items[0] + total;
    log_to_inspector(f);
    wait(0.1);
    let g = f - 1;
    log_to_inspector(g);
    if g > 10 {
        let h = g / 2;
        log_to_inspector(h);
    } else {
        let h = 0;
        log_to_inspector(h);
    }
}
";

/// The name each `log_to_inspector` line logs.
fn logged_name(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix("log_to_inspector(")?
        .strip_suffix(");")
}

#[test]
fn locals_shown_are_the_values_the_program_logs() {
    let dir = std::env::temp_dir().join(format!("overrust-logged-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("logged.ovr");
    std::fs::write(&path, LOGGED).unwrap();
    let lines: Vec<&str> = LOGGED.lines().collect();
    for optimize in [true, false] {
        let target = Target {
            test: Some("logged".into()),
            optimize,
            ..Target::default()
        };
        let prep = load(&path, &target).expect("compiles");
        let mut d = Driver::start(prep, &[Exception::InspectorLog]);
        let mut seen = 0;
        let mut shown = 0;
        let mut s = d.stop();
        while let Some(stop) = s {
            if let Reason::Exception(Exception::InspectorLog, text) = &stop.reason {
                let line = stop.at.as_ref().expect("a log has a line").line;
                let name = logged_name(lines[line as usize - 1])
                    .unwrap_or_else(|| panic!("line {line} logs: {}", lines[line as usize - 1]));
                let logged = text
                    .split_once(": ")
                    .map_or(text.as_str(), |(_, t)| t)
                    .trim();
                let value = match d.s.query(Query::Evaluate {
                    text: name.into(),
                    frame: None,
                }) {
                    Reply::Value(v) => v.value,
                    Reply::Error(e) => format!("error: {e}"),
                    r => panic!("{r:?}"),
                };
                if value == "<inlined>" || value.contains("inlined") {
                    // Honest: no value rather than a wrong one.
                } else {
                    assert_eq!(
                        value, logged,
                        "optimize {optimize}: `{name}` at line {line} ({text})"
                    );
                    shown += 1;
                }
                seen += 1;
            }
            s = d.go(Resume::Continue);
        }
        // a, b, c x4, by x4, y, d, e x3, f, g, h.
        assert_eq!(seen, 18, "optimize {optimize}: logs seen");
        eprintln!("optimize {optimize}: {shown} of {seen} logged locals shown, all equal");
        if !optimize {
            assert_eq!(shown, seen, "unoptimised, every local has a variable");
        }
    }
}
