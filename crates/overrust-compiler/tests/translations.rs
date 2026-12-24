//! Translated strings (Phase II C4): `tr!` with a gettext table
//! (`--translation FILE.po`), and OverPy's `#!translations`, `_("...")`
//! and `t"..."` written with the same table. The program is written in
//! one language; choosing one per player (`--per-player-language`) is
//! tested in `translations_per_player.rs`.

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::po::Translation;
use overrust_compiler::{Options, compile_str, overpy};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::emit::{EmitOptions, emit};
use std::path::Path;

const FR: &str = r#"msgid ""
msgstr ""
"Language: fr\n"

msgid "Hello, {}!"
msgstr "Bonjour, {} !"

msgid "Score: {0} of {1}"
msgstr "{1} points, dont {0}"

msgid "Bad {}"
msgstr "Mauvais"

msgid "Long {}"
msgstr "Un texte bien plus long que la limite de cent vingt-huit caractères qu'une chaîne personnalisée du Workshop accepte, avec {} dedans"

msgctxt "menu"
msgid "Open"
msgstr "Ouvrir (menu)"

msgid "Open"
msgstr "Ouvrir"
"#;

fn table(text: &str) -> &'static Translation {
    Box::leak(Box::new(Translation::parse(text, "xx").unwrap()))
}

fn codes(d: &Diagnostics) -> Vec<&'static str> {
    d.list.iter().map(|x| x.code).collect()
}

fn compile(src: &str, t: Option<&'static Translation>) -> (Option<String>, Vec<&'static str>) {
    let opts = Options {
        translation: t,
        ..Options::default()
    };
    let c = compile_str("t.ovr", src, opts).0;
    let codes = codes(&c.diags);
    (c.output, codes)
}

fn rule(body: &str) -> String {
    format!("global score: Number = 0;\nrule \"r\" on joined {{\n{body}\n}}\n")
}

/// Every `.ovr` in the repository.
fn programs() -> Vec<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name();
            let name = name.to_string_lossy();
            if p.is_dir() {
                if !matches!(&*name, "target" | ".git" | "competitors" | "node_modules") {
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
fn tr_without_a_table_is_format() {
    // Every `format!` of every program, written `tr!`: the same output and
    // findings; with a table that translates nothing, W0436 besides.
    let empty = table("msgid \"\"\nmsgstr \"Language: xx\\n\"\n");
    let mut n = 0;
    for p in programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        if !src.contains("format!(") || src.contains("macro_rules") {
            continue;
        }
        n += 1;
        let tr = src.replace("format!(", "tr!(");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let a = compile_str(&name, &src, Options::default()).0;
        for t in [None, Some(empty)] {
            let opts = Options {
                translation: t,
                ..Options::default()
            };
            let b = compile_str(&name, &tr, opts).0;
            assert_eq!(a.output, b.output, "{}", p.display());
            let other: Vec<_> = codes(&b.diags)
                .into_iter()
                .filter(|c| *c != "W0436")
                .collect();
            assert_eq!(codes(&a.diags), other, "{}", p.display());
            if t.is_none() {
                assert!(!codes(&b.diags).contains(&"W0436"));
            }
        }
    }
    assert!(n >= 10, "only {n} programs use format!");
}

#[test]
fn tr_writes_the_translation() {
    let src = rule(
        "    big_message(event_player(), tr!(\"Hello, {}!\", event_player()));\n    \
         small_message(event_player(), tr!(\"Score: {0} of {1}\", score, 10));",
    );
    let (out, codes) = compile(&src, None);
    let out = out.unwrap();
    assert!(
        out.contains("Custom String(\"Hello, {0}!\", Event Player)"),
        "{out}"
    );
    assert!(codes.is_empty(), "{codes:?}");
    let (out, codes) = compile(&src, Some(table(FR)));
    let out = out.unwrap();
    assert!(
        out.contains("Custom String(\"Bonjour, {0} !\", Event Player)"),
        "{out}"
    );
    // The arguments in the translation's order.
    assert!(
        out.contains("Custom String(\"10 points, dont {0}\", Global.score)"),
        "{out}"
    );
    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn a_long_translation_is_split_like_any_string() {
    let src = rule("    small_message(event_player(), tr!(\"Long {}\", score));");
    let (out, codes) = compile(&src, Some(table(FR)));
    let out = out.unwrap();
    assert!(codes.is_empty(), "{codes:?}");
    assert!(out.contains("Un texte bien plus long"), "{out}");
    // Over the custom string's length: nested strings.
    assert!(out.matches("Custom String(").count() >= 2, "{out}");
}

#[test]
fn missing_and_mismatched_translations_are_written_untranslated() {
    let src = rule(
        "    small_message(event_player(), tr!(\"Missing\"));\n    \
         small_message(event_player(), tr!(\"Bad {}\", 1));",
    );
    let (out, codes) = compile(&src, Some(table(FR)));
    let out = out.unwrap();
    assert_eq!(codes, ["W0436", "W0437"]);
    assert!(out.contains("Custom String(\"Missing\")"), "{out}");
    assert!(out.contains("Custom String(\"Bad 1\")"), "{out}");
}

#[test]
fn tr_reads_the_entry_without_a_context() {
    let src = rule("    small_message(event_player(), tr!(\"Open\"));");
    let out = compile(&src, Some(table(FR))).0.unwrap();
    assert!(out.contains("Custom String(\"Ouvrir\")"), "{out}");
}

#[test]
fn tr_takes_a_literal_first() {
    let (_, c) = compile(&rule("    small_message(event_player(), tr!());"), None);
    assert_eq!(c, ["E0430"]);
    let (_, c) = compile(
        &rule("    small_message(event_player(), tr!(score));"),
        None,
    );
    assert_eq!(c, ["E0431"]);
    let (_, c) = compile(
        &rule("    small_message(event_player(), tr!(\"{} {}\", 1));"),
        None,
    );
    assert_eq!(c, ["E0433"]);
}

/// Compiles an OverPy program with `t`.
fn opy(src: &str, t: Option<&'static Translation>) -> (String, Diagnostics) {
    let mut sm = SourceMap::new();
    let root = sm.add("main.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("not found".into());
    let prog = overpy::compile_in(
        &mut sm,
        root,
        Path::new("main.opy"),
        &mut load,
        t.into(),
        &mut d,
    );
    let text = emit(
        &prog,
        EmitOptions {
            infix: false,
            portable: true,
            lang: None,
        },
    );
    (text, d)
}

fn opy_rule(head: &str, body: &str) -> String {
    format!("{head}\nglobalvar x\nrule \"r\":\n    @Event eachPlayer\n{body}")
}

#[test]
fn overpy_translations_are_written_in_one_language() {
    let src = opy_rule(
        "#!translations en fr\n#!define OPEN \"Open\"\nmacro MENU = \"menu\"",
        "    bigMessage(eventPlayer, _(\"Hello, {}!\").format(eventPlayer))\n    \
         smallMessage(eventPlayer, t\"Hello, {}!\".format(eventPlayer))\n    \
         smallMessage(eventPlayer, _(MENU, OPEN))\n    \
         smallMessage(eventPlayer, wt\"Bad {}\".format(1))\n",
    );
    // No table: the source language, with W0915.
    let (out, d) = opy(&src, None);
    assert_eq!(codes(&d), ["W0915"], "{out}");
    assert!(
        d.list[0].message.contains("in `en`"),
        "{}",
        d.list[0].message
    );
    assert_eq!(
        out.matches("Custom String(\"Hello, {0}!\"").count(),
        2,
        "{out}"
    );
    assert!(out.contains("Custom String(\"Open\")"), "{out}");
    // A table of a language listed: its translations, the context's too.
    let (out, d) = opy(&src, Some(table(FR)));
    assert_eq!(codes(&d), ["W0915", "W0437"], "{out}");
    assert!(
        d.list[0].message.contains("in `fr`"),
        "{}",
        d.list[0].message
    );
    assert_eq!(
        out.matches("Custom String(\"Bonjour, {0} !\"").count(),
        2,
        "{out}"
    );
    assert!(out.contains("Custom String(\"Ouvrir (menu)\")"), "{out}");
    // `w` applies to the translation: "Mauvais" shows no argument, so the
    // source is kept (W0437), widened.
    assert!(!out.contains("Mauvais"), "{out}");
    // A table of a language not listed is not used.
    let de = table("msgid \"\"\nmsgstr \"Language: de\\n\"\n\nmsgid \"Open\"\nmsgstr \"Öffnen\"\n");
    let (out, d) = opy(&src, Some(de));
    assert_eq!(codes(&d), ["W0915"], "{out}");
    assert!(
        d.list[0].message.contains("does not list"),
        "{}",
        d.list[0].message
    );
    assert!(!out.contains("Öffnen"), "{out}");
}

#[test]
fn overpy_mismatched_and_missing_translations() {
    let src = opy_rule(
        "#!translations en fr",
        "    smallMessage(eventPlayer, t\"Bad {}\".format(1))\n    \
         smallMessage(eventPlayer, _(\"Missing\"))\n",
    );
    let (out, d) = opy(&src, Some(table(FR)));
    assert_eq!(codes(&d), ["W0915", "W0437", "W0436"], "{out}");
    assert!(out.contains("Custom String(\"Missing\")"), "{out}");
}

#[test]
fn overpy_refuses_what_it_cannot_translate() {
    // Without `#!translations`, as OverPy refuses it.
    let (_, d) = opy(
        &opy_rule("", "    smallMessage(eventPlayer, _(\"a\"))\n"),
        None,
    );
    assert_eq!(codes(&d), ["E0973"]);
    let (_, d) = opy(
        &opy_rule("", "    smallMessage(eventPlayer, t\"a\")\n"),
        None,
    );
    assert_eq!(codes(&d), ["E0973"]);
    // A value translated at run time.
    let (_, d) = opy(
        &opy_rule(
            "#!translations en fr",
            "    smallMessage(eventPlayer, _(x))\n",
        ),
        None,
    );
    assert_eq!(codes(&d), ["W0915", "E0973"]);
    assert!(
        d.list[1].message.contains("run time"),
        "{}",
        d.list[1].message
    );
    // One language per player.
    let (_, d) = opy(
        &opy_rule("#!translations en fr\n#!translateWithPlayerVar", ""),
        None,
    );
    assert!(codes(&d).contains(&"E0973"), "{:?}", codes(&d));
    let (_, d) = opy(&opy_rule("#!translations", ""), None);
    assert!(codes(&d).contains(&"E0978"), "{:?}", codes(&d));
}

#[test]
fn language_codes_match_their_regions() {
    let src = opy_rule(
        "#!translations en fr_FR",
        "    smallMessage(eventPlayer, _(\"Open\"))\n",
    );
    let (out, d) = opy(&src, Some(table(FR)));
    assert_eq!(codes(&d), ["W0915"]);
    assert!(out.contains("Custom String(\"Ouvrir\")"), "{out}");
}

#[test]
fn the_detection_probe_is_the_compiled_program() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let src = std::fs::read_to_string(dir.join("language-detect.ovr")).unwrap();
    let c = compile_str("language-detect.ovr", &src, keeping_numbers()).0;
    assert!(!c.diags.has_errors(), "{:?}", c.diags.list);
    let out = c.output.unwrap();
    let on_disk = std::fs::read_to_string(dir.join("language-detect.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        out.replace("\r\n", "\n"),
        "regenerate with `overrust compile --no-opt=short-numbers verify/language-detect.ovr -o verify/language-detect.ow`"
    );
    // Each row's text is in its HUD, not computed first into a variable:
    // a HUD text is evaluated again for each viewer.
    for row in ["D2 hud", "D5 contains", "D6 pick", "D7 local"] {
        let line = out.lines().find(|l| l.contains(row)).unwrap();
        assert!(
            line.contains("Create HUD Text") && line.contains("String(\"Hello\")"),
            "{line}"
        );
    }
}

#[test]
fn a_malformed_translation_is_not_used() {
    let t = table(
        "msgid \"Score: {}\"\nmsgstr \"Points } {}\"\n\nmsgid \"Open {}\"\nmsgstr \"Ouvrir {\"\n",
    );
    let src = rule(
        "    small_message(event_player(), tr!(\"Score: {}\", score));\n    \
         small_message(event_player(), tr!(\"Open {}\", score));",
    );
    let (out, codes) = compile(&src, Some(t));
    assert_eq!(codes, ["W0437", "W0437"]);
    let out = out.unwrap();
    assert!(
        out.contains("Score: {0}") && out.contains("Open {0}"),
        "{out}"
    );
}

#[test]
fn an_f_string_translated_and_formatted_is_reported_once() {
    // `.format` on `_(f"...")` is not the translated `.format`: nothing is
    // translated before that is known, so no finding comes twice.
    for head in ["#!translations en fr", ""] {
        let src = opy_rule(
            head,
            "    smallMessage(eventPlayer, _(f\"{x} a\").format(1))
",
        );
        let (_, d) = opy(&src, Some(table(FR)));
        let mut c = codes(&d);
        let n = c.len();
        c.dedup();
        assert_eq!(c.len(), n, "{:?}", codes(&d));
        assert!(d.has_errors());
    }
}

#[test]
fn the_run_time_refusal_reads_as_one_sentence() {
    let (_, d) = opy(
        &opy_rule(
            "#!translations en fr",
            "    smallMessage(eventPlayer, _(x))\n",
        ),
        None,
    );
    let m = &d.list[1].message;
    assert!(!m.contains("  "), "{m}");
}
