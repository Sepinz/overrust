//! Golden debugging sessions: a program with every statement kind, stepped
//! into one stop at a time from its start to its end, each stop written
//! as its line, its stack and its locals. A change in where stepping
//! stops, or in what a stop shows, changes the text.
//!
//! Run with `BLESS=1` to write the expectations (then read them: each
//! stop must be where the program is, with the values it has there).

use overrust_compiler::FsLoader;
use overrust_debug::engine::{Event, Query, Reply, Resume, Stopped};
use overrust_debug::prepare::{Target, prepare};
use overrust_debug::session::Session;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// Stops a session may make before it is cut short (a loop that never
/// ends would otherwise hang the test).
const MAX_STOPS: usize = 400;

struct Driver {
    s: Session,
    ev: Receiver<Event>,
}

impl Driver {
    fn next(&mut self) -> Option<Stopped> {
        loop {
            match self
                .ev
                .recv_timeout(Duration::from_secs(30))
                .expect("an event")
            {
                Event::Stopped(s) => return Some(s),
                Event::Ended(_) => return None,
                _ => {}
            }
        }
    }

    /// A stop as text: its line and reason, each frame, and the top
    /// frame's locals.
    fn describe(&self, s: &Stopped) -> String {
        let mut out = String::new();
        let line = s.at.as_ref().map_or(0, |a| a.line);
        let _ = writeln!(out, "line {line} ({:?})", s.reason);
        let Reply::Stack(frames) = self.s.query(Query::Stack { thread: s.thread }) else {
            panic!("no stack")
        };
        for f in &frames {
            let _ = writeln!(
                out,
                "  in {} :{}",
                f.name,
                f.at.as_ref().map_or(0, |a| a.line)
            );
        }
        let Reply::Scopes(scopes) = self.s.query(Query::Scopes {
            frame: frames[0].id,
        }) else {
            panic!("no scopes")
        };
        for sc in scopes
            .iter()
            .filter(|s| s.name == "Locals" || s.name == "Globals")
        {
            if let Reply::Variables(vars) = self.s.query(Query::Variables {
                reference: sc.reference,
            }) {
                for v in vars {
                    let _ = writeln!(out, "    {}.{} = {}", sc.name, v.name, v.value);
                }
            }
        }
        out
    }
}

fn session(file: &Path, test: &str, optimize: bool) -> String {
    let text = std::fs::read_to_string(file).unwrap().replace("\r\n", "\n");
    let target = Target {
        test: Some(test.into()),
        optimize,
        stop_on_entry: true,
        ..Target::default()
    };
    let p = prepare("kinds.ovr", text, &FsLoader, &target).unwrap_or_else(|e| panic!("{e}"));
    let (tx, ev) = channel();
    let s = Session::start(p.launch, move |e| {
        let _ = tx.send(e);
    });
    s.begin();
    let mut d = Driver { s, ev };
    let mut out = String::new();
    let mut stop = d.next();
    let mut n = 0;
    while let Some(s) = stop {
        out += &d.describe(&s);
        n += 1;
        assert!(n < MAX_STOPS, "over {MAX_STOPS} stops:\n{out}");
        d.s.resume(Resume::StepIn);
        stop = d.next();
    }
    out += "ended\n";
    d.s.halt();
    out
}

fn check(name: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/sessions")
        .join(name);
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e} (run with BLESS=1 to write it)", path.display()))
        .replace("\r\n", "\n");
    assert!(
        expected == actual,
        "session {name} differs\n--- expected\n{expected}\n--- actual\n{actual}\n(run with BLESS=1 to update)"
    );
}

#[test]
fn stepping_through_every_statement_kind() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sessions/kinds.ovr");
    check("kinds.unoptimized.txt", &session(&file, "kinds", false));
    check("kinds.optimized.txt", &session(&file, "kinds", true));
}
