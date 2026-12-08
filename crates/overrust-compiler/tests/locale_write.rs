//! Writing Workshop text in another text language (Phase II C2,
//! `--workshop-language`). The real tables are checked in `locale_tables.rs`;
//! these tests use English and a made-up language in which every name is
//! written `«English»`, so a name that does not go through the table shows.

use overrust_catalog::catalog;
use overrust_catalog::locale::{KEYWORDS, Kw, Lang, NUMBER_KEY};
use overrust_catalog::probe::locale_probes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::emit::emit_checked;
use overrust_workshop::{EmitOptions, parse_workshop};
use std::path::Path;

fn english() -> &'static Lang {
    Box::leak(Box::new(Lang::english()))
}

/// Every name and keyword of English, written `«name»`.
fn marked() -> &'static Lang {
    let table: String = Lang::english()
        .to_table()
        .lines()
        .map(|l| match l.split_once('\t') {
            Some((k, v)) if k != NUMBER_KEY && !v.is_empty() => format!("{k}\t«{v}»\n"),
            _ => format!("{l}\n"),
        })
        .collect();
    let lang = Lang::from_table("xx-MARK", &table).unwrap_or_else(|e| panic!("{e:?}"));
    Box::leak(Box::new(lang))
}

fn unmark(s: &str) -> String {
    s.replace(['«', '»'], "")
}

fn programs() -> Vec<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !matches!(name.as_str(), "target" | "competitors" | "out" | ".git") {
                    stack.push(p);
                }
            } else if name.ends_with(".ovr") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

#[test]
fn english_by_name_writes_what_the_default_writes() {
    let files = programs();
    assert!(files.len() >= 20, "found only {} programs", files.len());
    let en = english();
    for p in &files {
        let src = std::fs::read_to_string(p).unwrap();
        for infix in [true, false] {
            let d = Options::default();
            let plain = Options {
                emit: EmitOptions { infix, ..d.emit },
                ..d
            };
            let named = Options {
                emit: EmitOptions {
                    infix,
                    lang: Some(en),
                    ..d.emit
                },
                ..d
            };
            let a = compile_str("a.ovr", &src, plain).0;
            let b = compile_str("a.ovr", &src, named).0;
            assert_eq!(a.output, b.output, "{} (infix {infix})", p.display());
            assert!(
                !b.diags.list.iter().any(|d| d.code == "E0520"),
                "{}",
                p.display()
            );
        }
    }
}

/// The probe pastes, read and written again in `lang`.
fn probes_in(lang: &'static Lang) -> Vec<(String, String, Vec<String>)> {
    locale_probes()
        .into_iter()
        .map(|p| {
            let mut d = Diagnostics::new();
            let prog = parse_workshop(&p.text, 0, &mut d);
            assert!(!d.has_errors(), "{}", p.file);
            let opts = EmitOptions {
                lang: Some(lang),
                ..EmitOptions::default()
            };
            let (text, _, problems) = emit_checked(&prog, opts);
            (p.file.to_string(), text, problems)
        })
        .collect()
}

#[test]
fn every_element_and_keyword_is_written_from_the_table() {
    let lang = marked();
    let c = catalog();
    let mut all = String::new();
    for (file, text, problems) in probes_in(lang) {
        // The extension paste has a settings block, which the tables do
        // not cover yet: that is reported, and nothing else.
        let want: Vec<String> = if text.contains("settings") || text.contains("«settings»") {
            vec![
                "settings: written as in the source; the language tables do not hold settings names yet"
                    .into(),
            ]
        } else {
            Vec::new()
        };
        assert_eq!(problems, want, "{file}");
        all.push_str(&text);
    }
    // Every name the pastes use came from the table: none is written bare.
    let bare = |name: &str| {
        all.match_indices(name).any(|(i, _)| {
            let before = all[..i].chars().next_back();
            let after = all[i + name.len()..].chars().next();
            before != Some('«')
                && !before.is_some_and(|b| b.is_alphanumeric() || b == '"')
                && matches!(after, Some('(') | Some(';'))
        })
    };
    let mut found = Vec::new();
    for f in c.actions.iter().chain(&c.values) {
        if f.wname.len() > 3 && bare(f.wname) {
            found.push(f.wname);
        }
    }
    for e in &c.events {
        if bare(e.wname) {
            found.push(e.wname);
        }
    }
    assert!(found.is_empty(), "written without the table: {found:?}");
    // A disabled condition is dropped on reading, so never written.
    for (_, _, english) in KEYWORDS.iter().filter(|k| k.0 != Kw::DisabledCondition) {
        assert!(
            all.contains(&format!("«{english}»")),
            "keyword {english:?} never written"
        );
    }
}

#[test]
fn a_language_changes_only_the_names() {
    // Taking the marks off gives the English text back, byte for byte:
    // structure, numbers, strings, variable and rule names are untouched.
    let en: Vec<_> = probes_in(english());
    for ((file, marked, _), (_, plain, _)) in probes_in(marked()).into_iter().zip(en) {
        assert_eq!(unmark(&marked), plain, "{file}");
    }
}

#[test]
fn the_compiler_refuses_what_a_language_cannot_write() {
    let lang = marked();
    let d = Options::default();
    let opts = Options {
        emit: EmitOptions {
            lang: Some(lang),
            ..d.emit
        },
        ..d
    };
    let plain = "rule \"a\" { wait(1); }";
    let c = compile_str("a.ovr", plain, opts).0;
    let out = c.output.expect("compiles");
    assert!(out.contains("«rule»(\"a\")"), "{out}");
    assert!(out.contains("«Wait»("), "{out}");
    let with_settings = "settings { main { description: \"x\" } }\nrule \"a\" { wait(1); }";
    let c = compile_str("a.ovr", with_settings, opts).0;
    assert!(c.output.is_none());
    assert!(c.diags.list.iter().any(|d| d.code == "E0520"));
}
