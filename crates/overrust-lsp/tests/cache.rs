//! The project cache: a program is analysed again only when a file it was
//! computed from has changed.

use overrust_lsp::server::{Doc, Server};
use overrust_lsp::text::{normal, uri_of_path};
use std::path::Path;
use std::rc::Rc;

fn put(s: &mut Server<Vec<u8>>, path: &Path, text: &str) {
    let name = normal(path).to_string_lossy().into_owned();
    let uri = uri_of_path(path);
    s.docs.insert(
        name,
        Doc {
            uri,
            text: text.to_string(),
            version: None,
        },
    );
}

fn name(path: &Path) -> String {
    normal(path).to_string_lossy().into_owned()
}

fn scratch(n: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-lsp-cache-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    normal(&d)
}

#[test]
fn an_unchanged_program_is_analysed_once() {
    let d = scratch("same");
    let f = d.join("a.ovr");
    let mut s = Server::new(Vec::new());
    put(&mut s, &f, "global x: Number = 0;\n");
    let first = s.project(&name(&f)).unwrap();
    let second = s.project(&name(&f)).unwrap();
    assert!(Rc::ptr_eq(&first, &second), "the second request reuses it");
    // The compile for diagnostics is cached too.
    let c1 = s.compiled(&name(&f)).unwrap();
    let c2 = s.compiled(&name(&f)).unwrap();
    assert!(Rc::ptr_eq(&c1, &c2));
}

#[test]
fn a_change_recompiles_that_program_only() {
    let d = scratch("one");
    let (a, b) = (d.join("a.ovr"), d.join("b.ovr"));
    let mut s = Server::new(Vec::new());
    put(&mut s, &a, "global x: Number = 0;\n");
    put(&mut s, &b, "global y: Number = 0;\n");
    let a1 = s.project(&name(&a)).unwrap();
    let b1 = s.project(&name(&b)).unwrap();
    put(&mut s, &a, "global x: Number = 1;\n");
    let a2 = s.project(&name(&a)).unwrap();
    let b2 = s.project(&name(&b)).unwrap();
    assert!(
        !Rc::ptr_eq(&a1, &a2),
        "the edited program is analysed again"
    );
    assert!(Rc::ptr_eq(&b1, &b2), "the other one is not");
    // The same text again is no change.
    put(&mut s, &a, "global x: Number = 1;\n");
    assert!(Rc::ptr_eq(&a2, &s.project(&name(&a)).unwrap()));
}

#[test]
fn a_change_to_a_module_reaches_the_program_that_includes_it() {
    let d = scratch("mod");
    let (main, util) = (d.join("main.ovr"), d.join("util.ovr"));
    std::fs::write(&main, "mod util;\nrule \"R\" { bump(); }\n").unwrap();
    std::fs::write(&util, "pub fn bump() { wait(1); }\n").unwrap();
    let mut s = Server::new(Vec::new());
    // Asked through the module, answered for the program it belongs to.
    let first = s.project(&name(&util)).unwrap();
    assert!(Rc::ptr_eq(&first, &s.project(&name(&main)).unwrap()));
    // The module is edited in the editor: the program is analysed again.
    put(&mut s, &util, "pub fn bump() { wait(2); }\n");
    let second = s.project(&name(&main)).unwrap();
    assert!(!Rc::ptr_eq(&first, &second));
    // A change on disk, with no notification, counts as well.
    std::fs::write(&main, "mod util;\nrule \"R\" { bump(); bump(); }\n").unwrap();
    let third = s.project(&name(&main)).unwrap();
    assert!(!Rc::ptr_eq(&second, &third));
    assert!(Rc::ptr_eq(&third, &s.project(&name(&util)).unwrap()));
}

#[test]
fn costs_follow_the_files_of_the_program_not_a_counter() {
    let d = scratch("costs");
    let (main, util) = (d.join("main.ovr"), d.join("util.ovr"));
    std::fs::write(&main, "mod util;\nrule \"R\" { bump(); }\n").unwrap();
    std::fs::write(&util, "pub fn bump() { wait(1); }\n").unwrap();
    let s = Server::new(Vec::new());
    let first = s.costs(&name(&main)).unwrap();
    assert!(Rc::ptr_eq(&first, &s.costs(&name(&main)).unwrap()));
    // A dependency that is not open changes on disk, with no notification.
    std::fs::write(&util, "pub fn bump() { wait(1); wait(2); }\n").unwrap();
    let second = s.costs(&name(&main)).unwrap();
    assert!(!Rc::ptr_eq(&first, &second));
}

#[test]
fn the_root_of_a_file_is_remembered_until_a_folder_may_differ() {
    use overrust_json::parse;
    let d = scratch("roots");
    let (main, util) = (d.join("main.ovr"), d.join("util.ovr"));
    std::fs::write(&main, "mod util;\n").unwrap();
    std::fs::write(&util, "fn f() {}\n").unwrap();
    let mut s = Server::new(Vec::new());
    assert_eq!(s.root_of(&name(&util)), name(&main));
    // The declaration goes from the disk: the old answer stands (no scan).
    std::fs::write(&main, "fn g() {}\n").unwrap();
    assert_eq!(s.root_of(&name(&util)), name(&main));
    // Until the client says files changed.
    let msg = parse(
        r#"{"jsonrpc":"2.0","method":"workspace/didChangeWatchedFiles","params":{"changes":[]}}"#,
    )
    .unwrap();
    s.handle(&msg).unwrap();
    assert_eq!(s.root_of(&name(&util)), name(&util));
}

#[test]
fn editing_a_mod_line_in_an_open_document_forgets_the_roots() {
    use overrust_json::parse;
    let d = scratch("modline");
    let (main, util) = (d.join("main.ovr"), d.join("util.ovr"));
    std::fs::write(&main, "fn g() {}\n").unwrap();
    std::fs::write(&util, "fn f() {}\n").unwrap();
    let mut s = Server::new(Vec::new());
    put(&mut s, &main, "fn g() {}\n");
    assert_eq!(s.root_of(&name(&util)), name(&util));
    // Typing `mod util;` into the open main makes it util's root.
    let uri = uri_of_path(&main);
    let msg = parse(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}"}},"contentChanges":[{{"text":"mod util;\n"}}]}}}}"#
    ))
    .unwrap();
    s.handle(&msg).unwrap();
    assert_eq!(s.root_of(&name(&util)), name(&main));
}

/// The unoptimised build the costs compare with is never given out: a
/// setting it writes twice (the optimised build reads it once) does not
/// stop the costs (review repro g2.ovr).
#[test]
fn costs_of_a_setting_inlined_twice_are_given() {
    let d = scratch("costs-setting");
    let f = d.join("g2.ovr");
    std::fs::write(
        &f,
        "global a: Number = 0;\nglobal b: Number = 0;\n\
         fn s1() -> Number { workshop_setting_integer(\"c\", \"S1 value\", 5, 0, 100, 0) }\n\
         rule \"one\" { a = s1(); b = s1(); }\n",
    )
    .unwrap();
    let s = Server::new(Vec::new());
    let c = s.costs(&name(&f)).expect("both builds compile");
    assert!(!c.plain.is_empty());
    assert!(!c.optimised.is_empty());
}

/// An OverPy program is checked as `check` checks it: what the game
/// refuses at import is reported in the editor too.
#[test]
fn an_overpy_root_is_checked_for_what_the_game_refuses() {
    let d = scratch("opy-unique");
    let f = d.join("main.opy");
    let src = "globalvar a\nsubroutine f\n\ndef f():\n    a = 1\n\ndef f():\n    a = 2\n\nrule \"r\":\n    f()\n";
    let mut s = Server::new(Vec::new());
    put(&mut s, &f, src);
    let c = s.compiled(&name(&f)).unwrap();
    assert!(c.list.iter().any(|d| d.code == "E0506"), "{:?}", c.list);
}
