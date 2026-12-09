//! Every reference the semantic index records for a name declared in the
//! program must cover exactly that name in the source. The language server
//! renames by replacing these spans, so a span that covers anything else (a
//! whole format string, say) would make rename overwrite the program's text.

use overrust_compiler::index::RefKind;
use overrust_compiler::{FsLoader, analyze};
use overrust_syntax::SourceMap;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The programs to check: the test cases (with errors or not), the
/// behaviour programs, the verification modes and the examples.
fn programs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in [
        "crates/overrust-compiler/tests/cases",
        "crates/overrust-compiler/tests/behaviour",
        "verify",
        "examples",
    ] {
        for e in std::fs::read_dir(repo().join(dir)).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() && p.join("main.ovr").exists() {
                out.push(p.join("main.ovr"));
            } else if p.extension().is_some_and(|x| x == "ovr") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// The references of `src` (as file `name`) that cover something other than
/// the name they declare, as `(covered text, declared name)`.
fn bad_spans(name: &Path, src: &str) -> Vec<(String, String)> {
    let mut sm = SourceMap::new();
    let root = sm.add(name.to_string_lossy(), src);
    let a = analyze(&mut sm, root, &FsLoader);
    a.index
        .refs
        .iter()
        .filter(|r| r.kind != RefKind::Event)
        .filter_map(|r| {
            let decl = r.decl?;
            let (text, want) = (sm.snippet(r.span), sm.snippet(decl));
            (text != want).then(|| (text.to_string(), want.to_string()))
        })
        .collect()
}

#[test]
fn references_cover_exactly_their_name_in_every_program() {
    let progs = programs();
    assert!(progs.len() > 20, "{progs:?}");
    for p in progs {
        let src = std::fs::read_to_string(&p).unwrap();
        // The copies `#[each]` makes keep the span of the text they were
        // made from, which is not the name each is called.
        if src.contains("#[each(") {
            continue;
        }
        let bad = bad_spans(&p, &src);
        assert!(bad.is_empty(), "{}: {bad:?}", p.display());
    }
}

/// Names read inside format strings, written every way the lexer accepts
/// around them.
#[test]
fn references_inside_format_strings_cover_only_the_name() {
    let src = "global score: Number = 0;\n\
global max_hp: Number = 0;\n\
rule \"R\" {\n\
    let n = 1;\n\
    small_message(all_players(), format!(\"{score} {score}/{max_hp}\"));\n\
    small_message(all_players(), format!(\"\\\"q\\\" \\n {{score}} { score } {n}\"));\n\
    small_message(all_players(), format!(\"\u{e9}\u{1F600} \\u{1F600} {} {max_hp}\", n));\n\
}\n";
    let path = Path::new("fmt.ovr");
    assert_eq!(bad_spans(path, src), Vec::<(String, String)>::new());
    let mut sm = SourceMap::new();
    let root = sm.add("fmt.ovr", src);
    let a = analyze(&mut sm, root, &FsLoader);
    assert!(!a.diags.has_errors(), "{:?}", a.diags);
    let uses = |name: &str| {
        a.index
            .refs
            .iter()
            .filter(|r| r.decl.is_some_and(|d| sm.snippet(d) == name))
            .count()
    };
    // The declaration plus every use: `{{score}}` is literal text.
    assert_eq!(uses("score"), 1 + 3);
    assert_eq!(uses("max_hp"), 1 + 2);
    assert_eq!(uses("n"), 1 + 2);
}

/// The same with Windows line endings, names side by side, positional
/// `{}` between names, and a string that spans lines.
#[test]
fn references_in_crlf_and_multi_line_format_strings() {
    let src = "global a: Number = 0;\r\nglobal b: Number = 0;\r\nrule \"R\" {\r\n    \
small_message(all_players(), format!(\"{a}{b}{}{a}\", 1));\r\n    \
small_message(all_players(), format!(\"first\r\n{b} second\r\n  {a}\"));\r\n}\r\n";
    assert_eq!(
        bad_spans(Path::new("crlf.ovr"), src),
        Vec::<(String, String)>::new()
    );
    let mut sm = SourceMap::new();
    let root = sm.add("crlf.ovr", src);
    let a = analyze(&mut sm, root, &FsLoader);
    assert!(!a.diags.has_errors(), "{:?}", a.diags);
    let count = |name: &str| {
        a.index
            .refs
            .iter()
            .filter(|r| r.decl.is_some_and(|d| sm.snippet(d) == name))
            .count()
    };
    assert_eq!((count("a"), count("b")), (1 + 3, 1 + 2));
}

/// A misspelt name is reported where it is written, once per occurrence,
/// and errors about braces point at the brace or placeholder.
#[test]
fn format_string_errors_cover_the_part_that_is_wrong() {
    let src = "rule \"R\" {\n    \
small_message(all_players(), format!(\"\u{1F600}{scroe} {scroe} \\u{48}}\"));\n    \
small_message(all_players(), format!(\"{} {7}\", 1));\n}\n";
    let mut sm = SourceMap::new();
    let root = sm.add("err.ovr", src);
    let a = analyze(&mut sm, root, &FsLoader);
    let got: Vec<(&str, &str)> = a
        .diags
        .list
        .iter()
        .map(|d| (d.code, sm.snippet(d.span)))
        .collect();
    assert_eq!(
        got,
        [
            ("E0410", "scroe"),
            ("E0410", "scroe"),
            ("E0434", "}"),
            ("E0433", "{7}"),
        ]
    );
}
