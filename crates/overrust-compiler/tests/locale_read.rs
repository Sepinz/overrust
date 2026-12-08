//! Reading Workshop text written in another text language (Phase II C3):
//! the parser and the decompiler take a copy from any client language
//! whose table they are given, telling the language from the text. The
//! real tables (`catalog/locales/`) are checked in `locale_tables.rs`; these use made-up
//! languages built from the English table, so any name or keyword that is
//! not read through the table shows.

use overrust_catalog::locale::{Lang, NUMBER_KEY};
use overrust_catalog::probe::locale_probes;
use overrust_compiler::decompile::{decompile_workshop, decompile_workshop_in};
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::emit::emit_checked;
use overrust_workshop::{EmitOptions, Program, Reader, emit, parse_workshop, parse_workshop_in};
use std::path::{Path, PathBuf};

/// The English table with every text (names and keywords) passed
/// through `f`; `edit` then changes single lines (`key`, new text). The
/// comparison operators stay symbols, as the game is taken to write them
/// in every language (`<` is read as an operator, not a name).
fn table(f: impl Fn(&str) -> String, edit: &[(&str, &str)]) -> String {
    Lang::english()
        .to_table()
        .lines()
        .map(|l| {
            let Some((k, v)) = l.split_once('\t') else {
                return format!("{l}\n");
            };
            if let Some((_, new)) = edit.iter().find(|e| e.0 == k) {
                format!("{k}\t{new}\n")
            } else if k != NUMBER_KEY && !k.starts_with("c:Operator:") && !v.is_empty() {
                format!("{k}\t{}\n", f(v))
            } else {
                format!("{l}\n")
            }
        })
        .collect()
}

fn lang(code: &str, table: &str) -> &'static Lang {
    let l = Lang::from_table(code, table).unwrap_or_else(|e| panic!("{e:?}"));
    Box::leak(Box::new(l))
}

fn reader(l: &Lang) -> &'static Reader {
    Box::leak(Box::new(Reader::new(l.clone())))
}

/// Every name and keyword written `«English»`.
fn marked() -> &'static Lang {
    lang("xx-MARK", &table(|v| format!("«{v}»"), &[]))
}

fn written_in(prog: &Program, l: &'static Lang, infix: bool) -> String {
    let opts = EmitOptions {
        lang: Some(l),
        infix,
        ..EmitOptions::default()
    };
    emit_checked(prog, opts).0
}

fn english_of(prog: &Program, infix: bool) -> String {
    emit(
        prog,
        EmitOptions {
            infix,
            ..EmitOptions::default()
        },
    )
}

fn parse(text: &str) -> (Program, Diagnostics) {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    (p, d)
}

fn parse_in(text: &str, readers: &[&Reader]) -> (Program, String, Diagnostics) {
    let mut d = Diagnostics::new();
    let (p, code) = parse_workshop_in(text, 0, readers, &mut d);
    (p, code, d)
}

fn codes(d: &Diagnostics) -> Vec<&'static str> {
    let mut c: Vec<_> = d.list.iter().map(|d| d.code).collect();
    c.sort();
    c
}

/// The findings but for undeclared variables (W0702).
fn findings(d: &Diagnostics) -> Vec<&'static str> {
    let mut c: Vec<_> = d
        .list
        .iter()
        .map(|d| d.code)
        .filter(|c| *c != "W0702")
        .collect();
    c.sort();
    c
}

fn files(ext: &str) -> Vec<PathBuf> {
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
            } else if name.ends_with(ext) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Workshop text to read: every `.ow` in the repository and the compiled
/// output of every `.ovr`.
fn corpus() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for p in files(".ow") {
        let text = std::fs::read_to_string(&p).unwrap();
        out.push((p.display().to_string(), text));
    }
    for p in files(".ovr") {
        let src = std::fs::read_to_string(&p).unwrap();
        if let Some(text) = compile_str("a.ovr", &src, Options::default()).0.output {
            out.push((p.display().to_string(), text));
        }
    }
    assert!(out.len() >= 100, "only {} texts", out.len());
    out
}

#[test]
fn english_reads_as_before_with_other_languages_offered() {
    let other = reader(marked());
    for (name, text) in corpus() {
        let (a, da) = parse(&text);
        let (b, code, db) = parse_in(&text, &[other]);
        assert_eq!(code, "en-US", "{name}");
        assert_eq!(format!("{:?}", da.list), format!("{:?}", db.list), "{name}");
        assert_eq!(english_of(&a, true), english_of(&b, true), "{name}");
    }
}

#[test]
fn every_text_reads_back_from_another_language() {
    // Written in the marked language and read back, every text is the
    // program English reads: the same IR, in both infix and function form.
    let l = marked();
    let r = reader(l);
    let mut read = 0;
    let mut skipped = Vec::new();
    for (name, text) in corpus().into_iter().chain(
        locale_probes()
            .into_iter()
            .map(|p| (p.file.to_string(), p.text)),
    ) {
        let (prog, d) = parse(&text);
        // An empty program (a library compiles to nothing) has no language.
        if d.has_errors() || text.trim().is_empty() {
            continue;
        }
        for infix in [true, false] {
            let opts = EmitOptions {
                lang: Some(l),
                infix,
                ..EmitOptions::default()
            };
            let (foreign, _, problems) = emit_checked(&prog, opts);
            // What the language cannot write (a game string the catalog
            // does not list) is refused by the compiler; reading it back is
            // tested separately.
            if problems.iter().any(|p| !p.starts_with("settings")) {
                skipped.push(format!("{name}: {problems:?}"));
                continue;
            }
            let (back, code, d2) = parse_in(&foreign, &[r]);
            assert_eq!(code, "xx-MARK", "{name}");
            assert!(!d2.has_errors(), "{name} (infix {infix}): {:?}", d2.list);
            assert_eq!(
                english_of(&back, infix),
                english_of(&prog, infix),
                "{name} (infix {infix})"
            );
            // The findings of the same text written in English, but for
            // the note that settings stay as written.
            let (_, d1) = parse(&english_of(&prog, infix));
            let mut want = codes(&d1);
            if prog.settings.is_some() {
                want.push("W0708");
                want.sort();
            }
            assert_eq!(codes(&d2), want, "{name} (infix {infix}): {:?}", d2.list);
            read += 1;
        }
    }
    assert!(read >= 200, "{read}");
    // Only the game string the catalog does not list (`{0} - {1}`).
    assert!(
        skipped.iter().all(|s| s.contains(r#"\"{0} - {1}\""#)),
        "{skipped:#?}"
    );
}

#[test]
fn case_is_folded_beyond_ascii() {
    // The table writes `Äname`; the text writes every name and keyword in
    // lower case (`äname`): it reads, as the game reads names in any case.
    let upper = lang("xx-UP", &table(|v| format!("Ä{v}"), &[]));
    let lower = lang("xx-LOW", &table(|v| format!("Ä{v}").to_lowercase(), &[]));
    let r = reader(upper);
    let mut all = String::new();
    for p in locale_probes() {
        let (prog, _) = parse(&p.text);
        let text = written_in(&prog, lower, true);
        all.push_str(&text);
        let (back, code, d) = parse_in(&text, &[r]);
        assert_eq!(code, "xx-UP");
        assert!(!d.has_errors(), "{}: {:?}", p.file, d.list);
        assert_eq!(
            english_of(&back, true),
            english_of(&prog, true),
            "{}",
            p.file
        );
    }
    assert!(all.contains("äwait("));
    assert!(all.contains("ärule(\""));
}

#[test]
fn the_language_is_told_from_the_text() {
    let m = reader(marked());
    let same = reader(marked());
    let rule = "rule(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\tWait(1, Ignore Condition);\n\t}\n}\n";
    let (_, code, d) = parse_in(rule, &[m]);
    assert_eq!(code, "en-US");
    assert!(d.list.is_empty(), "{:?}", d.list);
    let (prog, _) = parse(rule);
    let text = written_in(&prog, marked(), true);
    let (_, code, d) = parse_in(&text, &[m]);
    assert_eq!(code, "xx-MARK");
    assert!(d.list.is_empty(), "{:?}", d.list);
    // Two languages the text fits equally: the first is read, and said.
    let (_, code, d) = parse_in(&text, &[m, same]);
    assert_eq!(code, "xx-MARK");
    assert_eq!(codes(&d), vec!["W0710"]);
    // A language not offered is not guessed: read as English, it fails.
    let (_, code, d) = parse_in(&text, &[]);
    assert_eq!(code, "en-US");
    assert!(d.has_errors());
}

#[test]
fn a_name_two_elements_share_is_refused_and_reported() {
    // `Attacker` names two values in this language (its keywords differ
    // from English so that the text is told apart).
    let l = lang(
        "xx-SAME",
        &table(
            |v| v.to_string(),
            &[("v:event_player", "Attacker"), ("k:rule", "regel")],
        ),
    );
    let r = reader(l);
    let c = r.collisions();
    assert!(
        c.iter()
            .any(|x| x == "value: attacker (Event Player, Attacker)"),
        "{c:?}"
    );
    let rule = |v: &str| {
        format!(
            "regel(\"a\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Each Player;\n\t\tAll;\n\t\tAll;\n\t}}\n\n\tactions\n\t{{\n\t\tGlobal.x = {v};\n\t}}\n}}\n"
        )
    };
    let (_, code, d) = parse_in(&rule("Victim"), &[r]);
    assert_eq!(code, "xx-SAME");
    assert!(!d.has_errors(), "{:?}", d.list);
    let (_, _, d) = parse_in(&rule("Attacker"), &[r]);
    let msg: Vec<_> = d.list.iter().map(|d| d.message.as_str()).collect();
    assert!(
        msg.iter()
            .any(|m| m.contains("Event Player and Attacker") && m.contains("cannot say which")),
        "{msg:?}"
    );
}

#[test]
fn a_keyword_a_name_begins_with_is_the_name() {
    // `disabled` before an action is `Wait` here: `Wait(..)` is the action,
    // `Wait Wait(..)` the action disabled.
    let l = lang(
        "xx-KW",
        &table(
            |v| v.to_string(),
            &[("k:disabled_action", "Wait"), ("k:rule", "regel")],
        ),
    );
    let r = reader(l);
    let text = "regel(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\tWait(1, Ignore Condition);\n\t\tWait Wait(2, Ignore Condition);\n\t}\n}\n";
    let (prog, code, d) = parse_in(text, &[r]);
    assert_eq!(code, "xx-KW");
    assert!(!d.has_errors(), "{:?}", d.list);
    let out = english_of(&prog, true);
    assert!(out.contains("\t\tWait(1, Ignore Condition);"), "{out}");
    assert!(
        out.contains("\t\tdisabled Wait(2, Ignore Condition);"),
        "{out}"
    );
}

#[test]
fn disabled_rules_actions_and_conditions_read() {
    let l = marked();
    let r = reader(l);
    let text = "«disabled rule»(\"a\")\n{\n\t«event»\n\t{\n\t\t«Ongoing - Each Player»;\n\t\t«Team 1»;\n\t\t«Ana»;\n\t}\n\n\t«conditions»\n\t{\n\t\t«disabled» «Global».x == «True»;\n\t\t«Global».y == «False»;\n\t}\n\n\t«actions»\n\t{\n\t\t«disabled» «Wait»(1, «Ignore Condition»);\n\t\t«Global».s = «String»(\"«Hello»\");\n\t}\n}\n";
    let (prog, code, d) = parse_in(text, &[r]);
    assert_eq!(code, "xx-MARK");
    assert_eq!(findings(&d), vec!["W0700"], "{:?}", d.list);
    let out = english_of(&prog, true);
    for want in [
        "disabled rule(\"a\")",
        "\t\tTeam 1;\n\t\tAna;",
        "\t\tGlobal.y == False;",
        "\t\tdisabled Wait(1, Ignore Condition);",
        "String(\"Hello\")",
    ] {
        assert!(out.contains(want), "{want:?} in\n{out}");
    }
    assert!(!out.contains("Global.x =="), "{out}");
}

#[test]
fn what_the_language_does_not_have_is_kept_and_said() {
    let r = reader(marked());
    let text = "«rule»(\"a\")\n{\n\t«event»\n\t{\n\t\t«Ongoing - Each Player»;\n\t\t«All»;\n\t\tNobody;\n\t}\n\n\t«actions»\n\t{\n\t\t«Global».s = «String»(\"Hallo\");\n\t}\n}\n";
    let (prog, _, d) = parse_in(text, &[r]);
    assert_eq!(findings(&d), vec!["W0709", "W0709"], "{:?}", d.list);
    let out = english_of(&prog, true);
    assert!(out.contains("\t\tNobody;"), "{out}");
    assert!(out.contains("String(\"Hallo\")"), "{out}");
}

#[test]
fn settings_are_kept_as_written_and_said() {
    let r = reader(marked());
    let text = "«settings»\n{\n\tmain\n\t{\n\t\tDescription: \"x\"\n\t}\n}\n\n«rule»(\"a\")\n{\n\t«event»\n\t{\n\t\t«Ongoing - Global»;\n\t}\n}\n";
    let (prog, code, d) = parse_in(text, &[r]);
    assert_eq!(code, "xx-MARK");
    assert_eq!(codes(&d), vec!["W0708"], "{:?}", d.list);
    assert_eq!(
        prog.settings.as_deref(),
        Some("{\n\tmain\n\t{\n\t\tDescription: \"x\"\n\t}\n}")
    );
}

#[test]
fn the_decompiler_reads_any_language_offered() {
    let l = marked();
    let r = reader(l);
    let mut n = 0;
    for p in files(".ow") {
        let text = std::fs::read_to_string(&p).unwrap();
        let (prog, d) = parse(&text);
        if d.has_errors() {
            continue;
        }
        let (foreign, _, problems) = emit_checked(
            &prog,
            EmitOptions {
                lang: Some(l),
                ..EmitOptions::default()
            },
        );
        if !problems.is_empty() {
            continue;
        }
        let a = decompile_workshop(&text);
        let b = decompile_workshop_in(&foreign, &[r]);
        assert_eq!(a.source, b.source, "{}", p.display());
        n += 1;
    }
    assert!(n >= 30, "{n}");
}

#[test]
fn malformed_english_reads_as_before() {
    // Error recovery, too, is English's own: the same findings whatever
    // languages are offered (an English table among them).
    let offered = [reader(marked()), reader(&Lang::english())];
    for text in [
        "rule(1)\ndisabled Wait(1);\nrule(\"b\") { event { Ongoing - Global; } }\n",
        "variables { global: 0: a }\nrule(\"a\") { event { Nothing; } actions { Wait(; } }\n",
        "disabled\nsettings {\nrule(\"a\") { event { Ongoing - Global; } conditions { disabled } }\n",
        "rule(\"a\") { event { Ongoing - Each Player; Team 1; } actions { Global. = 1; disabled; } }",
    ] {
        let (_, da) = parse(text);
        let (_, code, db) = parse_in(text, &offered);
        assert_eq!(code, "en-US", "{text}");
        assert_eq!(format!("{:?}", da.list), format!("{:?}", db.list), "{text}");
    }
}

#[test]
fn an_english_table_adds_no_note() {
    let en = reader(&Lang::english());
    let text = "rule(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n}\n";
    let (_, code, d) = parse_in(text, &[en]);
    assert_eq!(code, "en-US");
    assert!(d.list.is_empty(), "{:?}", d.list);
}

/// A language that differs from English in `k:rule` and the `edit`s.
fn english_but(code: &str, edit: &[(&str, &str)]) -> &'static Reader {
    let mut all = vec![("k:rule", "regel")];
    all.extend_from_slice(edit);
    reader(lang(code, &table(|v| v.to_string(), &all)))
}

fn regel(event: &str, actions: &str) -> String {
    format!("regel(\"a\")\n{{\n\tevent\n\t{{\n{event}\t}}\n\n\tactions\n\t{{\n{actions}\t}}\n}}\n")
}

#[test]
fn a_clash_in_a_class_that_loses_is_no_error() {
    // `Team` names two values here, but `Team 1` is longer: the constant.
    let r = english_but("xx-TEAM", &[("v:event_player", "Team")]);
    let global = "\t\tOngoing - Global;\n";
    let (prog, _, d) = parse_in(&regel(global, "\t\tGlobal.x = Team 1;\n"), &[r]);
    assert!(!d.has_errors(), "{:?}", d.list);
    assert!(english_of(&prog, true).contains("Global.x = Team 1;"));
    // Where the name alone is the clash, the call tells: `Team` with no
    // arguments is Event Player, `Team(...)` the value taking a team.
    let (prog, _, d) = parse_in(&regel(global, "\t\tGlobal.x = Team;\n"), &[r]);
    assert!(!d.has_errors(), "{:?}", d.list);
    assert!(english_of(&prog, true).contains("Global.x = Event Player;"));
    let (prog, _, d) = parse_in(&regel(global, "\t\tGlobal.x = Team(Team 1);\n"), &[r]);
    assert!(!d.has_errors(), "{:?}", d.list);
    // The game writes the team value as the constant alone.
    assert!(english_of(&prog, true).contains("Global.x = Team 1;"));
}

#[test]
fn an_event_two_events_share_is_refused() {
    let r = english_but("xx-EV", &[("ev:ongoing_each_player", "Ongoing - Global")]);
    let (_, code, d) = parse_in(
        &regel(
            "\t\tOngoing - Global;\n",
            "\t\tWait(1, Ignore Condition);\n",
        ),
        &[r],
    );
    assert_eq!(code, "xx-EV");
    assert!(
        d.list
            .iter()
            .any(|d| d.message.contains("cannot say which")),
        "{:?}",
        d.list
    );
}

#[test]
fn spacing_inside_a_name_does_not_matter() {
    let r = reader(marked());
    let text = "«rule»(\"a\")\n{\n\t«event»\n\t{\n\t\t«Ongoing  -   Global»;\n\t}\n\n\t«actions»\n\t{\n\t\t«Wait»(1, «Ignore \t Condition»);\n\t\t«Global».x = «White»;\n\t}\n}\n";
    let (prog, code, d) = parse_in(text, &[r]);
    assert_eq!(code, "xx-MARK");
    // `«White»` without `«Color»(...)` reads as an old export's constant.
    assert_eq!(findings(&d), vec!["W0707"], "{:?}", d.list);
    assert!(
        d.list
            .iter()
            .any(|d| d.message.contains("«Color»(«White»)")),
        "{:?}",
        d.list
    );
    let out = english_of(&prog, true);
    assert!(out.contains("Wait(1, Ignore Condition);"), "{out}");
    assert!(out.contains("Global.x = Color(White);"), "{out}");
}

#[test]
fn a_language_of_one_word_names_reads() {
    // Spaces and punctuation taken out of every name: names of one token
    // where English has several (`Team1`, `OngoingGlobal`), so a name read
    // by English's word joining instead of the table would fail.
    let squeeze = |v: &str| {
        v.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    // The game's strings stay as they are (squeezed, `{0} {1}` and
    // `{0}{1}` would be one).
    let en = Lang::english().to_table();
    let squeezed: String = table(squeeze, &[])
        .lines()
        .map(|l| match l.split_once('\t') {
            Some((k, _)) if k.starts_with("c:LocalizedString:") => {
                let line = en
                    .lines()
                    .find(|e| e.split_once('\t').is_some_and(|x| x.0 == k));
                format!("{}\n", line.unwrap_or(l))
            }
            _ => format!("{l}\n"),
        })
        .collect();
    let l = lang("xx-JOIN", &squeezed);
    let r = reader(l);
    let clashes = r.collisions();
    let mut n = 0;
    for p in locale_probes() {
        let (prog, _) = parse(&p.text);
        let text = written_in(&prog, l, true);
        let (back, code, d) = parse_in(&text, &[r]);
        assert_eq!(code, "xx-JOIN");
        if d.has_errors() {
            // Only a name the squeezing made two elements share.
            for e in d.list.iter().filter(|d| d.code == "E0700") {
                assert!(
                    e.message.contains("cannot say which"),
                    "{}: {}",
                    p.file,
                    e.message
                );
            }
            assert!(!clashes.is_empty());
            continue;
        }
        let (a, b) = (english_of(&back, true), english_of(&prog, true));
        let first = a.lines().zip(b.lines()).find(|(x, y)| x != y);
        assert!(a == b, "{}: {first:?}", p.file);
        n += 1;
    }
    assert!(n >= 3, "{n} of 7 pastes read; clashes: {clashes:?}");
}
