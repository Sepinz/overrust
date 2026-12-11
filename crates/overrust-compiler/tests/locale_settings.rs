//! The settings block in another text language (Phase II C2/C3,
//! settings): the built-in settings tables (`catalog/locales/settings/`)
//! each load and translate every setting they name out and back; a build
//! in a language writes its settings in it, or refuses (E0520); and text
//! in a language reads its settings back into English, or keeps them as
//! written (W0708).

use overrust_catalog::locale::{Lang, TABLES};
use overrust_catalog::locale_settings::{SETTINGS_TABLES, SWITCH_IMPORTED, builtin};
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::read::Reader;
use overrust_workshop::{EmitOptions, parse_workshop_in};
use std::collections::BTreeMap;

/// An English block holding every block and setting of `table`, with a
/// word value where the table has one and `1` (or a string) otherwise.
/// Settings the copies gave a decimal are left out, and with `numbers`
/// false every setting that would get a number: where a language drops
/// the decimal point no number is read back (a test of its own).
fn every_setting(table: &str, numbers: bool) -> String {
    let mut heads: Vec<String> = Vec::new();
    let mut keys: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut words: BTreeMap<(String, String), String> = BTreeMap::new();
    let decimal: Vec<(String, String)> = table
        .lines()
        .filter_map(|l| match l.split('\t').collect::<Vec<_>>().as_slice() {
            ["dec", p, k] => Some((p.to_string(), k.to_string())),
            _ => None,
        })
        .collect();
    for l in table.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = l.split('\t').collect();
        match f.as_slice() {
            ["head", p, _] => heads.push(p.to_string()),
            ["value", pk, e, _] => {
                let (p, k) = pk.split_once('|').expect("path|key");
                words
                    .entry((p.into(), k.into()))
                    .or_insert_with(|| e.to_string());
            }
            ["key", p, e, _] if !decimal.contains(&(p.to_string(), e.to_string())) => keys
                .entry(p.to_string())
                .or_default()
                .push((e.to_string(), String::new())),
            _ => {}
        }
    }
    for (p, ks) in keys.iter_mut() {
        for (k, v) in ks.iter_mut() {
            *v = match words.get(&(p.clone(), k.clone())) {
                Some(w) => w.clone(),
                None if k == "Description" => "\"x\"".into(),
                None => "1".into(),
            };
        }
        if !numbers {
            ks.retain(|(_, v)| v != "1");
        }
    }
    heads.sort();
    fn write(
        path: &str,
        depth: usize,
        heads: &[String],
        keys: &BTreeMap<String, Vec<(String, String)>>,
        out: &mut String,
    ) {
        let tab = "\t".repeat(depth);
        out.push_str(&format!("{}{{\n", "\t".repeat(depth - 1)));
        for (k, v) in keys.get(path).into_iter().flatten() {
            out.push_str(&format!("{tab}{k}: {v}\n"));
        }
        for h in heads {
            let (parent, name) = h.rsplit_once('/').unwrap_or(("", h));
            // Lists hold names, not settings: left out.
            if parent == path && !name.ends_with("heroes") && !name.ends_with("maps") {
                out.push_str(&format!("{tab}{name}\n"));
                write(h, depth + 1, heads, keys, out);
            }
        }
        out.push_str(&format!("{}}}\n", "\t".repeat(depth - 1)));
    }
    let mut out = String::new();
    write("", 1, &heads, &keys, &mut out);
    out.trim_end().to_string()
}

#[test]
fn every_language_has_a_settings_table() {
    let codes: Vec<&str> = TABLES.iter().map(|t| t.0).collect();
    let settings: Vec<&str> = SETTINGS_TABLES.iter().map(|t| t.0).collect();
    assert_eq!(codes, settings);
    for (code, _) in TABLES {
        let lang = Lang::builtin(code).expect("built in");
        assert!(lang.settings().is_some_and(|t| !t.is_empty()), "{code}");
    }
    assert!(Lang::english().settings().is_none());
}

/// `block` without its mode and hero settings written `On` or `Off`.
fn no_switch_words(block: &str) -> String {
    block
        .lines()
        .filter(|l| !(l.starts_with("\t\t\t") && (l.ends_with(": On") || l.ends_with(": Off"))))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_setting_goes_out_and_comes_back() {
    for (code, text) in SETTINGS_TABLES {
        let t = builtin(code).unwrap_or_else(|| panic!("{code}"));
        let kept = text.contains("word\t-\tdecimal_point\tyes");
        let mut en = every_setting(text, kept);
        if !SWITCH_IMPORTED.contains(&code) {
            // A mode or hero switch the copies showed `On` or `Off` is
            // refused where that word is not proven to import, and only
            // it; the rest goes out and back without those lines.
            let e = t.to_language(&en).expect_err(code);
            assert!(
                e.iter().all(|p| p.contains("not proven to import")),
                "{code}: {e:?}"
            );
            en = no_switch_words(&en);
            assert_eq!(
                e.len(),
                every_setting(text, kept).lines().count() - en.lines().count(),
                "{code}"
            );
        }
        let lo = t
            .to_language(&en)
            .unwrap_or_else(|e| panic!("{code}: {e:?}"));
        assert_ne!(lo, en, "{code}");
        let back = t
            .to_english(&lo)
            .unwrap_or_else(|e| panic!("{code}: {e:?}"));
        assert_eq!(back, en, "{code}");
        if !kept {
            // Numbers go out, but none comes back: each may have lost its
            // point.
            let mut en = every_setting(text, true);
            if !SWITCH_IMPORTED.contains(&code) {
                en = no_switch_words(&en);
            }
            let lo = t
                .to_language(&en)
                .unwrap_or_else(|e| panic!("{code}: {e:?}"));
            let e = t.to_english(&lo).unwrap_err();
            assert!(!e.is_empty(), "{code}");
            assert!(
                e.iter().all(|p| p.contains("decimal point")),
                "{code}: {e:?}"
            );
        }
    }
}

/// Every built-in language reader, as `parse_workshop_in` takes them.
fn read(text: &str) -> (Option<String>, String, Diagnostics) {
    let rs: Vec<Reader> = Lang::builtins().iter().cloned().map(Reader::new).collect();
    let refs: Vec<&Reader> = rs.iter().collect();
    let mut d = Diagnostics::new();
    let (prog, code) = parse_workshop_in(text, 0, &refs, &mut d);
    (prog.settings, code, d)
}

fn options(code: &str) -> Options {
    let lang: &'static Lang = Box::leak(Box::new(Lang::builtin(code).expect("built in")));
    Options {
        emit: EmitOptions {
            lang: Some(lang),
            ..EmitOptions::default()
        },
        ..Options::default()
    }
}

const SRC: &str =
    "settings {\n\tlobby\n\t{\n\t\tMax Spectators: 3\n\t}\n}\nrule \"a\" { wait(1); }\n";

#[test]
fn a_build_writes_its_settings_in_the_language() {
    let c = compile_str("a.ovr", SRC, options("de-DE")).0;
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    assert!(
        out.contains("einstellungen\n{\n\tLobby\n\t{\n\t\tMax. Anzahl Zuschauer: 3\n\t}\n}"),
        "{out}"
    );
    // de-DE copies drop the decimal point, so `3` may have been 0.3: it is
    // kept as written, and said (W0708).
    let (settings, code, d) = read(&out);
    assert_eq!(code, "de-DE");
    let w: Vec<_> = d.list.iter().filter(|x| x.code == "W0708").collect();
    assert_eq!(w.len(), 1, "{:?}", d.list);
    assert!(w[0].message.contains("decimal point"), "{}", w[0].message);
    assert_eq!(
        settings.as_deref(),
        Some("{\n\tLobby\n\t{\n\t\tMax. Anzahl Zuschauer: 3\n\t}\n}")
    );
}

#[test]
fn a_build_reads_back_where_the_language_keeps_the_point() {
    let c = compile_str("a.ovr", SRC, options("ja-JP")).0;
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    assert!(
        out.contains("\tロビー\n\t{\n\t\t最大観戦者数: 3\n"),
        "{out}"
    );
    let (settings, code, d) = read(&out);
    assert_eq!(code, "ja-JP");
    assert!(!d.list.iter().any(|x| x.code == "W0708"), "{:?}", d.list);
    assert_eq!(
        settings.as_deref(),
        Some("{\n\tlobby\n\t{\n\t\tMax Spectators: 3\n\t}\n}")
    );
}

#[test]
fn a_decimal_percentage_is_not_read_back_where_the_point_is_dropped() {
    // Written from 125.5% by a de-DE client, copied as 1255%.
    let text = "einstellungen\n{\n\tmodi\n\t{\n\t\tEskorte\n\t\t{\n\t\t\tFrachtgeschwindigkeit: 1255%\n\t\t}\n\t}\n}\n\nregel(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n}\n";
    let (settings, code, d) = read(text);
    assert_eq!(code, "de-DE");
    let w: Vec<_> = d.list.iter().filter(|x| x.code == "W0708").collect();
    assert_eq!(w.len(), 1, "{:?}", d.list);
    assert!(w[0].message.contains("1255%"), "{}", w[0].message);
    assert!(settings.is_some_and(|s| s.contains("Frachtgeschwindigkeit: 1255%")));
}

#[test]
fn english_output_is_unchanged_by_the_settings_tables() {
    let base = compile_str("a.ovr", SRC, Options::default()).0;
    let english: &'static Lang = Box::leak(Box::new(Lang::english()));
    let en = compile_str(
        "a.ovr",
        SRC,
        Options {
            emit: EmitOptions {
                lang: Some(english),
                ..EmitOptions::default()
            },
            ..Options::default()
        },
    )
    .0;
    let base = base.output.expect("builds");
    assert_eq!(en.output.as_deref(), Some(base.as_str()));
    assert!(
        base.contains("settings\n{\n\tlobby\n\t{\n\t\tMax Spectators: 3\n\t}\n}"),
        "{base}"
    );
}

#[test]
fn some_languages_write_disabled_in_english() {
    let src = "settings {\n\tmodes\n\t{\n\t\tdisabled Assault\n\t\t{\n\t\t}\n\t}\n}\nrule \"a\" { wait(1); }\n";
    for (code, text) in [
        ("ko-KR", "disabled 점령"),
        ("es-ES", "disabled Asalto"),
        ("ru-RU", "disabled Захват точек"),
        ("de-DE", "deaktiviert Angriff"),
    ] {
        let c = compile_str("a.ovr", src, options(code)).0;
        let out = c
            .output
            .unwrap_or_else(|| panic!("{code}: {:?}", c.diags.list));
        assert!(out.contains(&format!("\t\t{text}\n")), "{code}: {out}");
        let (settings, _, d) = read(&out);
        assert!(
            !d.list.iter().any(|x| x.code == "W0708"),
            "{code}: {:?}",
            d.list
        );
        assert!(
            settings.is_some_and(|s| s.contains("\t\tdisabled Assault\n")),
            "{code}"
        );
    }
}

#[test]
fn a_setting_the_table_lacks_is_refused() {
    let src = SRC.replace(
        "Max Spectators: 3",
        "Max Spectators: 3\n\t\tNo Such Setting: 1",
    );
    let c = compile_str("a.ovr", &src, options("de-DE")).0;
    assert!(c.output.is_none());
    let e: Vec<_> = c.diags.list.iter().filter(|d| d.code == "E0520").collect();
    assert_eq!(e.len(), 1, "{:?}", c.diags.list);
    assert!(e[0].message.contains("No Such Setting"), "{}", e[0].message);
}

#[test]
fn a_decimal_is_refused_where_the_language_drops_the_point() {
    let src = "settings {\n\tmodes\n\t{\n\t\tdisabled Capture the Flag\n\t\t{\n\t\t\tFlag Pickup Time: 1.3\n\t\t}\n\t}\n}\nrule \"a\" { wait(1); }\n";
    // de-DE copies wrote 1.3 as 13; ja-JP kept the point.
    let c = compile_str("a.ovr", src, options("de-DE")).0;
    assert!(
        c.diags
            .list
            .iter()
            .any(|d| d.code == "E0520" && d.message.contains("decimal")),
        "{:?}",
        c.diags.list
    );
    let c = compile_str("a.ovr", src, options("ja-JP")).0;
    let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags.list));
    assert!(out.contains(": 1.3\n"), "{out}");
}

#[test]
fn settings_the_table_cannot_read_are_kept_and_said() {
    let rs: Vec<Reader> = Lang::builtins().iter().cloned().map(Reader::new).collect();
    let refs: Vec<&Reader> = rs.iter().collect();
    let text = "einstellungen\n{\n\tLobby\n\t{\n\t\tUnbekannt: 3\n\t}\n}\n\nregel(\"a\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n}\n";
    let mut d = Diagnostics::new();
    let (prog, code) = parse_workshop_in(text, 0, &refs, &mut d);
    assert_eq!(code, "de-DE");
    let w: Vec<_> = d.list.iter().filter(|x| x.code == "W0708").collect();
    assert_eq!(w.len(), 1, "{:?}", d.list);
    assert!(w[0].message.contains("Unbekannt"), "{}", w[0].message);
    assert_eq!(
        prog.settings.as_deref(),
        Some("{\n\tLobby\n\t{\n\t\tUnbekannt: 3\n\t}\n}")
    );
}

/// The `General` block of `modes`, as every program of `verify/` uses it,
/// with a percentage; `SWITCH` adds a switch written `Off`.
const GENERAL: &str = "settings {\n    modes {\n        General {\n            Game Mode Start: Immediately\n            Respawn Time Scalar: 58%\n        }\n    }\n}\n\nrule \"r\" {\n    wait(1.0);\n}\n";

fn with_switch() -> String {
    GENERAL.replace(
        "Respawn Time Scalar: 58%\n",
        "Respawn Time Scalar: 58%\n            Kill Cam: Off\n",
    )
}

#[test]
fn the_general_block_of_modes_is_written_in_every_language() {
    for (code, _) in TABLES {
        let c = compile_str("a.ovr", GENERAL, options(code)).0;
        let out = c
            .output
            .unwrap_or_else(|| panic!("{code}: {:?}", c.diags.list));
        // A percentage is `58%` in every language: the game imports only
        // that (fr-FR `58\u{a0}%` and tr-TR `%58`, as their copies write
        // it, were refused).
        assert!(out.contains(": 58%\n"), "{code}: {out}");
        assert!(!out.contains('\u{a0}') && !out.contains("%58"), "{code}");
        assert!(read(&out).0.is_some(), "{code}");
    }
    let out = compile_str("a.ovr", GENERAL, options("de-DE"))
        .0
        .output
        .expect("de-DE");
    assert!(out.contains("Allgemein {"), "{out}");
    assert!(out.contains("Wiederbelebungszeit: 58%\n"), "{out}");
}

#[test]
fn a_switch_is_written_in_every_language_its_word_imported_in() {
    let src = with_switch();
    // Where a paste with the language's `On`/`Off` imported, the switch is
    // written with it: the one text every setting the copies showed `Off`
    // has (it-IT copies write `Disabled` as `Off` too).
    for code in SWITCH_IMPORTED {
        let c = compile_str("a.ovr", &src, options(code)).0;
        let out = c
            .output
            .unwrap_or_else(|| panic!("{code}: {:?}", c.diags.list));
        let table = SETTINGS_TABLES
            .iter()
            .find(|t| t.0 == code)
            .expect("table")
            .1;
        let offs: std::collections::BTreeSet<&str> = table
            .lines()
            .filter_map(|l| match l.split('\t').collect::<Vec<_>>().as_slice() {
                ["value", _, "Off", x] => Some(*x),
                _ => None,
            })
            .collect();
        assert_eq!(offs.len(), 1, "{code}: {offs:?}");
        let off = offs.iter().next().expect("one");
        assert!(out.contains(&format!(": {off}\n")), "{code}: {out}");
    }
    let it = compile_str("a.ovr", &src, options("it-IT"))
        .0
        .output
        .expect("it-IT");
    assert!(it.contains(": Off\n"), "{it}");
    // Every language's switch word has now imported (import check C,
    // sitting 2026-12-09), so none refuses a switch.
    for (code, _) in TABLES {
        assert!(SWITCH_IMPORTED.contains(&code), "{code}");
    }
}

#[test]
fn a_switch_reads_back_as_written_where_the_point_is_kept() {
    // ko-KR keeps the decimal point and its switch word imported, so the
    // whole block reads back. Its `Off` is the text its copies write for
    // `Disabled`, and the table reads that as the copied word.
    let out = compile_str("a.ovr", &with_switch(), options("ko-KR"))
        .0
        .output
        .expect("ko-KR");
    let (settings, _, d) = read(&out);
    assert!(d.list.iter().all(|x| x.code != "W0708"), "{:?}", d.list);
    let s = settings.expect("a settings block");
    assert!(
        s.contains("Kill Cam: Disabled") && s.contains("Respawn Time Scalar: 58%"),
        "{s}"
    );
}

/// `Enable Perks` of Assault, which every language's copies showed `Off`.
const PERKS: &str = "settings {\n    modes {\n        Assault {\n            Enable Perks: Off\n        }\n    }\n}\n\nrule \"r\" {\n    wait(1.0);\n}\n";

#[test]
fn a_switch_its_copies_showed_off_is_written_in_the_copied_word() {
    // de-DE copies write it `Aus`, and a paste with `Aus` imported (import
    // check C, sitting 2026-12-09): written so, and read back.
    let de = compile_str("a.ovr", PERKS, options("de-DE")).0;
    let de = de
        .output
        .unwrap_or_else(|| panic!("de-DE: {:?}", de.diags.list));
    assert!(de.contains(": Aus\n"), "{de}");
    // So is a hero switch its copies showed `On`.
    let ammo = PERKS.replace(
        "modes {\n        Assault {\n            Enable Perks: Off",
        "heroes {\n        General {\n            No Ammunition Requirement: On",
    );
    let c = compile_str("a.ovr", &ammo, options("de-DE")).0;
    assert!(c.output.is_some(), "{:?}", c.diags.list);
    // it-IT: written, and read back.
    let it = compile_str("a.ovr", PERKS, options("it-IT"))
        .0
        .output
        .expect("it-IT");
    assert!(it.contains("Attiva vantaggi: Off"), "{it}");
    let (settings, _, d) = read(&it);
    assert!(d.list.iter().all(|x| x.code != "W0708"), "{:?}", d.list);
    assert!(settings.expect("settings").contains("Enable Perks: Off"));
}

/// A mode's map list the copies did not show for that mode takes the word
/// every language's copies write for that list under every other mode.
#[test]
fn a_map_list_takes_the_word_its_language_writes_for_every_mode() {
    // Control's `enabled maps` and Clash's `disabled maps`: neither shown
    // under that mode by the copies. Written in each language's word for
    // the list, and read back as written.
    for (mode, list) in [("Control", "enabled maps"), ("Clash", "disabled maps")] {
        let src = format!(
            "settings {{\n    modes {{\n        {mode} {{\n            {list} {{\n                Lijiang Tower\n            }}\n        }}\n    }}\n}}\n\nrule \"r\" {{\n    wait(1.0);\n}}\n"
        );
        for (code, _) in TABLES {
            let c = compile_str("a.ovr", &src, options(code)).0;
            let out = c
                .output
                .unwrap_or_else(|| panic!("{code} {mode}: {:?}", c.diags.list));
            let (settings, _, d) = read(&out);
            assert!(
                d.list.iter().all(|x| x.code != "W0708"),
                "{code} {mode}: {:?}\n{out}",
                d.list
            );
            let s = settings.expect("settings");
            assert!(s.contains(&format!("{list} {{")), "{code} {mode}: {s}");
        }
    }
    let de = compile_str(
        "a.ovr",
        "settings {\n    modes {\n        Control {\n            enabled maps {\n                Lijiang Tower\n            }\n        }\n    }\n}\n\nrule \"r\" {\n    wait(1.0);\n}\n",
        options("de-DE"),
    )
    .0
    .output
    .expect("de-DE");
    assert!(de.contains("verfügbare karten {"), "{de}");
}
