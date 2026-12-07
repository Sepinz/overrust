//! The locale probe pastes (`verify/locale/`, Phase II C1): Workshop text
//! with every element of the catalog, one per rule, for the user to paste
//! in an English client and copy back out in each text language. These
//! tests keep the pastes what the generator writes, valid Workshop text,
//! complete, and small enough for one mode.

use overrust_catalog::catalog;
use overrust_catalog::probe::locale_probes;
use overrust_syntax::Diagnostics;
use overrust_workshop::count::{ELEMENT_LIMIT, count};
use overrust_workshop::parse_workshop;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify/locale")
}

#[test]
fn the_pastes_are_what_the_generator_writes() {
    for p in locale_probes() {
        let on_disk = std::fs::read_to_string(dir().join(p.file))
            .unwrap_or_else(|e| panic!("{}: {e}", p.file));
        assert_eq!(
            on_disk.replace("\r\n", "\n"),
            p.text,
            "regenerate with `cargo run -p overrust-catalog --example locale_probe -- verify/locale`"
        );
    }
    let files: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|f| f.ends_with(".ow"))
        .collect();
    assert_eq!(
        files.len(),
        locale_probes().len(),
        "a stray paste: {files:?}"
    );
}

/// The rule names of each paste, by kind (`a`, `v`, `c`, `ev`, `k`).
fn rule_names(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.trim_start_matches("disabled ").strip_prefix("rule(\""))
        .map(|l| l.trim_end_matches("\")").to_string())
        .collect()
}

#[test]
fn every_paste_parses_and_all_fit_in_one_mode() {
    let mut total = 0;
    for p in locale_probes() {
        let mut d = Diagnostics::new();
        let prog = parse_workshop(&p.text, 0, &mut d);
        assert!(!d.has_errors(), "{}: {:?}", p.file, d.list);
        assert_eq!(prog.rules.len(), rule_names(&p.text).len(), "{}", p.file);
        total += count(&prog).elements;
    }
    // Pasted together, one copy per language takes them all.
    assert!(total < ELEMENT_LIMIT, "{total} elements");
}

#[test]
fn every_element_of_the_catalog_has_one_rule() {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for p in locale_probes() {
        for n in rule_names(&p.text) {
            *seen.entry(n).or_default() += 1;
        }
    }
    let twice: Vec<_> = seen.iter().filter(|(_, n)| **n > 1).collect();
    assert!(twice.is_empty(), "named twice: {twice:?}");
    let c = catalog();
    let mut want: Vec<String> = Vec::new();
    want.extend(c.actions.iter().map(|f| format!("a:{}", f.ident)));
    want.extend(c.values.iter().map(|f| format!("v:{}", f.ident)));
    want.extend(c.events.iter().map(|e| format!("ev:{}", e.ident)));
    for e in &c.enums {
        want.extend(
            e.variants
                .iter()
                .map(|v| format!("c:{}:{}", e.name, v.ident)),
        );
    }
    let missing: Vec<&String> = want.iter().filter(|w| !seen.contains_key(*w)).collect();
    assert!(
        missing.is_empty(),
        "no rule for {} elements: {missing:?}",
        missing.len()
    );
}

// ------------------------------------------------------------ reading back

use overrust_catalog::probe::align;

/// All the pastes as one copy, as the game would hand them back together.
fn english() -> String {
    locale_probes().into_iter().map(|p| p.text).collect()
}

/// What `align` finds, by key.
fn aligned(src: &str) -> (BTreeMap<String, String>, Vec<String>) {
    let (found, problems) = align(src);
    (
        found.into_iter().map(|a| (a.key, a.text)).collect(),
        problems,
    )
}

#[test]
fn reading_the_english_pastes_back_gives_the_catalog_names() {
    let (got, problems) = aligned(&english());
    assert!(problems.is_empty(), "{problems:?}");
    let c = catalog();
    let mut wrong = Vec::new();
    let mut check = |key: String, want: &str| {
        if got.get(&key).map(String::as_str) != Some(want) {
            wrong.push(format!("{key}: {:?}, want {want:?}", got.get(&key)));
        }
    };
    for f in &c.actions {
        check(format!("a:{}", f.ident), f.wname);
    }
    for f in &c.values {
        check(format!("v:{}", f.ident), f.wname);
    }
    for e in &c.events {
        check(format!("ev:{}", e.ident), e.wname);
    }
    for e in &c.enums {
        for v in &e.variants {
            // The paste writes every team as `Team(All)`: the game
            // refuses `Team(All Teams)` and its copy writes the bare
            // `All Teams` (sitting 2026-12-06 row 2h).
            let want = match (e.name, v.ident) {
                ("Team", "AllTeams") => "All",
                _ => v.wname,
            };
            check(format!("c:{}:{}", e.name, v.ident), want);
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    for (_, key, english) in overrust_catalog::locale::KEYWORDS {
        assert_eq!(got.get(*key).map(String::as_str), Some(*english), "{key}");
    }
    assert_eq!(got.get("k:number").map(String::as_str), Some("12345.678"));
    assert_eq!(
        got.get("k:comment:2:0").map(String::as_str),
        Some("k:comment")
    );
    assert_eq!(
        got.get("k:syntax:2:0").map(String::as_str),
        Some("Global.out = 12345.678")
    );
}

#[test]
fn assignments_written_infix_still_read() {
    // The game may write `Set Global Variable(out, x)` as `Global.out = x`.
    let infix: String = english()
        .lines()
        .map(|l| {
            let t = l.trim_start();
            match t
                .strip_prefix("Set Global Variable(out, ")
                .and_then(|x| x.strip_suffix(");"))
            {
                Some(x) => format!(
                    "		Global.out = {x};
"
                ),
                None => format!(
                    "{l}
"
                ),
            }
        })
        .collect();
    assert!(!infix.contains("Set Global Variable(out"));
    let (got, problems) = aligned(&infix);
    assert!(problems.is_empty(), "{problems:?}");
    let c = catalog();
    for f in &c.values {
        let key = format!("v:{}", f.ident);
        assert_eq!(got.get(&key).map(String::as_str), Some(f.wname), "{key}");
    }
    assert_eq!(got.get("c:Hero:Ana").map(String::as_str), Some("Ana"));
}

#[test]
fn a_copy_in_another_language_reads_by_rule_name() {
    // Every keyword translated (made-up words): only the rule names and
    // the structure are relied on.
    let copy = "variablen\n{\n\tglobal:\n\t\t0: p0\n\n\tspieler:\n\t\t0: p0\n}\n\n\
        regel(\"ev:ongoing_global\")\n{\n\tereignis\n\t{\n\t\tLaufend - Global;\n\t}\n\n\taktionen\n\t{\n\t\tWarten(1, Bedingung ignorieren);\n\t}\n}\n\n\
        regel(\"v:event_player\")\n{\n\tereignis\n\t{\n\t\tLaufend - Global;\n\t}\n\n\taktionen\n\t{\n\t\tGlobal.out = Ereignisspieler;\n\t}\n}\n\n\
        regel(\"v:add\")\n{\n\tereignis\n\t{\n\t\tLaufend - Global;\n\t}\n\n\taktionen\n\t{\n\t\tGlobal.out = Global.p0 + Global.p1;\n\t}\n}\n\n\
        regel(\"c:Hero:Ana\")\n{\n\tereignis\n\t{\n\t\tLaufend - Global;\n\t}\n\n\taktionen\n\t{\n\t\tGlobal.out = Held(Ana);\n\t}\n}\n\n\
        regel(\"c:EventTeam:Team1\")\n{\n\tereignis\n\t{\n\t\tLaufend - Jeder Spieler;\n\t\tTeam 1;\n\t\tAlle;\n\t}\n\n\taktionen\n\t{\n\t\tWarten(1, Bedingung ignorieren);\n\t}\n}\n\n\
        regel(\"a:else\")\n{\n\tereignis\n\t{\n\t\tLaufend - Global;\n\t}\n\n\taktionen\n\t{\n\t\tWenn(Global.p0);\n\t\tSonst;\n\t\tEnde;\n\t}\n}\n";
    let (got, _) = aligned(copy);
    let want = [
        ("ev:ongoing_global", "Laufend - Global"),
        ("v:event_player", "Ereignisspieler"),
        ("v:add", "infix: Global.p0 + Global.p1"),
        ("c:Hero:Ana", "Ana"),
        ("c:EventTeam:Team1", "Team 1"),
        ("a:else", "Sonst"),
        ("k:variables", "variablen"),
        ("k:global", "global"),
        ("k:player", "spieler"),
    ];
    for (k, v) in want {
        assert_eq!(got.get(k).map(String::as_str), Some(v), "{k}");
    }
}

#[test]
fn array_values_read_through_their_wrapper() {
    // The game refuses Current Array Element and Current Array Index
    // outside an array, so the preset variant of the probe holds them in
    // `Mapped Array(Global.p0, ...)`, whose name is translated too.
    let rule = |key: &str, value: &str| {
        format!(
            "regel(\"{key}\")\n{{\n\tereignis\n\t{{\n\t\tLaufend - Global;\n\t}}\n\n\taktionen\n\t{{\n\t\tGlobal.out = {value};\n\t}}\n}}\n\n"
        )
    };
    let copy = [
        rule(
            "v:current_array_element",
            "Zugeordnetes Array(Global.p0, Aktuelles Array-Element)",
        ),
        rule("v:current_array_index", "Current Array Index"),
        rule("v:mapped_array", "Zugeordnetes Array(Global.p0, Global.p1)"),
    ]
    .concat();
    let (got, _) = aligned(&copy);
    let want = [
        ("v:current_array_element", "Aktuelles Array-Element"),
        ("v:current_array_index", "Current Array Index"),
        ("v:mapped_array", "Zugeordnetes Array"),
    ];
    for (k, v) in want {
        assert_eq!(got.get(k).map(String::as_str), Some(v), "{k}");
    }
}

#[test]
fn the_english_copy_is_a_table_of_english() {
    use overrust_catalog::locale::Lang;
    use overrust_catalog::probe::to_table;
    let (found, problems) = align(&english());
    assert!(problems.is_empty(), "{problems:?}");
    let (table, unwritable) = to_table("en-US", &found);
    assert!(unwritable.is_empty(), "{unwritable:?}");
    let lang = Lang::from_table("en-US", &table).unwrap_or_else(|e| panic!("{e:#?}"));
    // Operators the game writes infix have no name in a copy; the rest
    // is the catalog's English.
    let en = Lang::english();
    let c = catalog();
    for (i, f) in c.values.iter().enumerate() {
        let id = overrust_catalog::ValueId(i as u16);
        if let Some(name) = lang.value(id) {
            assert_eq!(Some(name), en.value(id), "v:{}", f.ident);
        }
    }
    for (i, f) in c.actions.iter().enumerate() {
        let id = overrust_catalog::ActionId(i as u16);
        if let Some(name) = lang.action(id) {
            assert_eq!(Some(name), en.action(id), "a:{}", f.ident);
        }
    }
    assert_eq!(
        lang.to_table().lines().count(),
        en.to_table().lines().count()
    );
}
