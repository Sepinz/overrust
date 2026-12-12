//! The programs in `examples/` are what newcomers copy first: each must
//! compile without a single diagnostic, already be formatted, and read back
//! from its own Workshop output.

use overrust_compiler::{FsLoader, Options, compile};
use overrust_syntax::{Diagnostics, SourceMap};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// Entry points: top-level files, and `main.ovr` of each directory.
fn programs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(root()).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.push(p.join("main.ovr"));
        } else if p.extension().is_some_and(|x| x == "ovr") {
            out.push(p);
        }
    }
    out.sort();
    out
}

#[test]
fn examples_compile_cleanly() {
    let progs = programs();
    assert!(progs.len() >= 3, "{progs:?}");
    for path in progs {
        let src = std::fs::read_to_string(&path).unwrap();
        let mut sm = SourceMap::new();
        let root = sm.add(path.to_string_lossy().into_owned(), src);
        let c = compile(&mut sm, root, &FsLoader, Options::default());
        assert!(
            c.diags.list.is_empty(),
            "{}: {:?}",
            path.display(),
            c.diags.list
        );
        let out = c.output.expect("output");
        let mut d = Diagnostics::new();
        overrust_workshop::parse_workshop(&out, 0, &mut d);
        assert!(
            !d.has_errors(),
            "{}: output does not read back",
            path.display()
        );
        // Every source file of the program is formatted. The std modules a
        // program uses are in the source map too, but they are not the
        // example's files (and `fmt` currently mis-formats a doc comment
        // that opens an `impl` block, as in `std/round.ovr`).
        for (_, f) in sm.files().filter(|(_, f)| !f.name.starts_with("<std>/")) {
            let formatted = overrust_syntax::format::format(&f.text).unwrap();
            assert_eq!(formatted, f.text, "{} is not formatted", f.name);
        }
    }
}
