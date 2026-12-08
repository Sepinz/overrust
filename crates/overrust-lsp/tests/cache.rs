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
