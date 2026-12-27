//! A program and a package it uses, both on disk, one or both open.

mod common;

use common::{Session, diagnostics_for, scratch, uri};
use overrust_compiler::{PackageInfo, PackageSource};
use overrust_json::{Json, obj};
use overrust_lsp::Config;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LIB: &str = "pub fn two() -> Number { 2 }\n";
const PRIVATE: &str = "fn two() -> Number { 2 }\n";
const MAIN: &str = "use a::two;\nglobal o: Number;\nrule \"r\" { o = two(); }\n";

struct Files {
    dir: PathBuf,
    lib: String,
    main: String,
}

fn files(name: &str) -> Files {
    let dir = scratch(name);
    for (p, text) in [("a/lib.ovr", LIB), ("m/main.ovr", MAIN)] {
        let p = dir.join(p);
        std::fs::create_dir_all(p.parent().expect("a folder")).expect("made");
        std::fs::write(p, text).expect("written");
    }
    let (lib, main) = (uri(&dir, "a/lib.ovr"), uri(&dir, "m/main.ovr"));
    Files { dir, lib, main }
}

/// `m` uses the package `a`; they are ready once `lock` exists.
fn source(dir: &Path, needs_lock: bool) -> PackageSource {
    let dir = dir.to_path_buf();
    std::sync::Arc::new(move |path: &Path| {
        if !path.ends_with("m/main.ovr") {
            return Ok((Vec::new(), Vec::new()));
        }
        if needs_lock && !dir.join("lock").exists() {
            return Err("overrust.lock is missing".to_string());
        }
        let a = PackageInfo {
            name: "a".to_string(),
            entry: dir.join("a").join("lib.ovr"),
            deps: Vec::new(),
        };
        Ok((vec![a], vec!["a".to_string()]))
    })
}

/// Runs the session; nothing waits for a debounce to pass before `shutdown`,
/// which does all that was asked for.
fn run(mut s: Session, packages: PackageSource) -> Vec<Json> {
    s.request("shutdown", Json::Null);
    s.notify("exit", Json::Null);
    let slow = Config {
        debounce: Duration::from_secs(60),
        idle: Duration::from_secs(60),
        hook: None,
    };
    let mut out = Vec::new();
    let input = s.input.as_bytes();
    assert!(overrust_lsp::run_configured(input, &mut out, Some(packages), slow).expect("ran"));
    common::messages(&out)
}

fn codes<'a>(msgs: &'a [Json], uri: &str) -> Vec<&'a str> {
    (diagnostics_for(msgs, uri).iter())
        .filter_map(|d| d.get("code").as_str())
        .collect()
}

fn close(s: &mut Session, uri: &str) {
    let doc = obj([("uri", uri.into())]);
    s.notify("textDocument/didClose", obj([("textDocument", doc)]));
}

#[test]
fn an_edit_in_a_package_reaches_the_open_program_that_uses_it() {
    let f = files("dep-edit");
    let packages = || source(&f.dir, false);
    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    s.open(&f.lib, LIB);
    assert_eq!(codes(&run(s, packages()), &f.main), [""; 0]);

    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    s.open(&f.lib, LIB);
    s.change(&f.lib, PRIVATE);
    assert!(codes(&run(s, packages()), &f.main).contains(&"E0512"));

    // Opened with a text that is not the one on disk.
    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    s.open(&f.lib, PRIVATE);
    assert!(codes(&run(s, packages()), &f.main).contains(&"E0512"));

    // Closed without saving: the file on disk counts again.
    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    s.open(&f.lib, PRIVATE);
    close(&mut s, &f.lib);
    assert_eq!(codes(&run(s, packages()), &f.main), [""; 0]);
}

/// The program's check knows less of a package's file than the file's own.
#[test]
fn a_program_leaves_the_diagnostics_of_an_open_package_alone() {
    let f = files("dep-own");
    let bad = "pub fn two() -> Number { 2 }\nrule \"mine\" { let unused = 1; }\n";
    let own = {
        let mut s = Session::new(false);
        s.open(&f.lib, bad);
        diagnostics_for(&run(s, source(&f.dir, false)), &f.lib).len()
    };
    assert!(own > 0);
    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    s.open(&f.lib, bad);
    s.change(&f.main, &format!("{MAIN}\n"));
    let msgs = run(s, source(&f.dir, false));
    assert_eq!(diagnostics_for(&msgs, &f.lib).len(), own);
    // Nor does a program that no longer reads the file take them away.
    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    s.open(&f.lib, bad);
    s.change(&f.main, "rule \"r\" { }\n");
    let gone: PackageSource = {
        let (inner, asked) = (source(&f.dir, false), std::sync::Mutex::new(0));
        std::sync::Arc::new(move |p: &Path| {
            let mut asked = asked.lock().expect("unlocked");
            *asked += u32::from(p.ends_with("m/main.ovr"));
            if *asked > 1 {
                return Ok((Vec::new(), Vec::new()));
            }
            inner(p)
        })
    };
    let msgs = run(s, gone);
    assert_eq!(diagnostics_for(&msgs, &f.lib).len(), own);
    // Nor does closing the program.
    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    s.open(&f.lib, bad);
    close(&mut s, &f.main);
    let msgs = run(s, source(&f.dir, false));
    assert_eq!(diagnostics_for(&msgs, &f.lib).len(), own);
}

#[test]
fn packages_that_are_not_ready_are_one_error_until_they_are() {
    let f = files("dep-ready");
    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    let found = run(s, source(&f.dir, true));
    let found = codes(&found, &f.main);
    assert!(found.contains(&"E0519"), "{found:?}");
    assert!(!found.contains(&"E0510"), "{found:?}");

    // `use` of a file of the program is wrong with or without packages.
    let mut s = Session::new(false);
    std::fs::write(f.dir.join("m").join("zone.ovr"), LIB).expect("written");
    s.open(&f.main, &format!("mod zone;\nuse zone::two;\n{MAIN}"));
    let msgs = run(s, source(&f.dir, true));
    let found = codes(&msgs, &f.main);
    assert!(
        found.contains(&"E0510"),
        "{found:?} {:?}",
        diagnostics_for(&msgs, &f.main)
    );

    // The lockfile appears: the client says a watched file changed.
    let lock = f.dir.join("lock");
    let ready: PackageSource = {
        let inner = source(&f.dir, true);
        let asked = std::sync::atomic::AtomicBool::new(false);
        std::sync::Arc::new(move |p: &Path| {
            let r = inner(p);
            if !asked.swap(true, std::sync::atomic::Ordering::SeqCst) {
                std::fs::write(&lock, "").expect("written");
            }
            r
        })
    };
    let mut s = Session::new(false);
    s.open(&f.main, MAIN);
    s.notify("workspace/didChangeWatchedFiles", obj([]));
    let msgs = run(s, ready);
    assert!(msgs.iter().any(|m| m.to_string().contains("E0519")));
    assert_eq!(codes(&msgs, &f.main), [""; 0]);
}
