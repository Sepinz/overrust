//! The language tables taken from the game (`catalog/locales/*.tsv`):
//! sitting 2026-12-05 for everything but the statistics, the statistic
//! sitting 2026-12-08 for the 33 statistics Player Hero Stat takes. Each
//! table must load whole, give every statistic its own name, and read
//! back what it writes.

use overrust_catalog::locale::Lang;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::{EmitOptions, Reader, emit, parse_workshop_in};
use std::collections::HashMap;
use std::path::Path;

/// The 14 text languages besides English.
const LANGS: [&str; 14] = [
    "de-DE", "es-ES", "es-MX", "fr-FR", "it-IT", "ja-JP", "ko-KR", "pl-PL", "pt-BR", "ru-RU",
    "th-TH", "tr-TR", "zh-CN", "zh-TW",
];

const STAT: &str = "c:Statistic:";

fn text(code: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../catalog/locales")
        .join(format!("{code}.tsv"));
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn lang(code: &str) -> &'static Lang {
    let l = Lang::from_table(code, &text(code)).unwrap_or_else(|e| panic!("{code}: {e:?}"));
    Box::leak(Box::new(l))
}

/// The statistic names of a table, by key.
fn statistics(code: &str) -> HashMap<String, String> {
    text(code)
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(k, _)| k.starts_with(STAT))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn every_table_loads_whole() {
    for code in LANGS {
        lang(code);
    }
}

#[test]
fn every_statistic_has_its_own_name() {
    for code in LANGS {
        let s = statistics(code);
        assert_eq!(s.len(), 33, "{code}");
        let mut by_name: HashMap<&str, &str> = HashMap::new();
        for (k, v) in &s {
            if let Some(other) = by_name.insert(v, k) {
                panic!("{code}: {k} and {other} are both `{v}`");
            }
        }
    }
}

/// Some statistics are written in English in some languages: the game
/// writes them so (statistic sitting 2026-12-08), they are not gaps.
#[test]
fn statistics_the_game_writes_in_english() {
    let table = Lang::english().to_table();
    let names: HashMap<&str, &str> = table
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(k, _)| k.starts_with(STAT))
        .collect();
    assert_eq!(names.len(), 33);
    let english = |code| {
        statistics(code)
            .iter()
            .filter(|(k, v)| names.get(k.as_str()) == Some(&v.as_str()))
            .count()
    };
    for (code, n) in [
        ("de-DE", 31),
        ("es-ES", 33),
        ("it-IT", 32),
        ("ko-KR", 33),
        ("pl-PL", 33),
        ("ru-RU", 33),
        ("zh-TW", 33),
        ("es-MX", 0),
        ("fr-FR", 0),
        ("ja-JP", 0),
        ("pt-BR", 0),
        ("th-TH", 0),
        ("tr-TR", 0),
        ("zh-CN", 0),
    ] {
        assert_eq!(english(code), n, "{code}");
    }
}

/// A program reading every statistic for the hero `hero`.
fn every_statistic(hero: &str) -> String {
    let mut s = String::from(
        "global a: Number = 0;\n\nrule \"S\" on each_player(team: All, player: All) {\n",
    );
    let mut keys: Vec<_> = statistics("de-DE").into_keys().collect();
    keys.sort();
    for k in keys {
        let v = k.trim_start_matches(STAT);
        s.push_str(&format!(
            "    a = player_hero_stat(event_player(), {hero}, Statistic::{v});\n"
        ));
    }
    s.push_str("}\n");
    s
}

/// The hero argument each language reads back. Two languages cannot read
/// every hero expression yet (found by this check, not statistics):
/// ru-RU does not read its own `Hero(Ана)` or `Все герои`, and tr-TR
/// writes `Kahraman` for both `Hero` and `Hero Of`.
fn hero_for(code: &str) -> &'static str {
    match code {
        "ru-RU" => "hero_of(event_player())",
        "tr-TR" => "all_heroes()[0]",
        _ => "Hero::Ana",
    }
}

#[test]
fn every_statistic_reads_back_in_every_language() {
    for code in LANGS {
        let l = lang(code);
        let src = every_statistic(hero_for(code));
        let d = Options::default();
        let english = compile_str("a.ovr", &src, d).0.output.expect("compiles");
        let opts = Options {
            emit: EmitOptions {
                lang: Some(l),
                ..d.emit
            },
            ..d
        };
        let out = compile_str("a.ovr", &src, opts).0;
        let written = out
            .output
            .unwrap_or_else(|| panic!("{code}: {:?}", out.diags.list));
        for v in statistics(code).values() {
            assert!(written.contains(v.as_str()), "{code}: `{v}` not written");
        }
        let reader: &Reader = Box::leak(Box::new(Reader::new(l.clone())));
        let mut d = Diagnostics::new();
        let (prog, _) = parse_workshop_in(&written, 0, &[reader], &mut d);
        assert!(!d.has_errors(), "{code}: {:?}", d.list);
        // The actions, where the statistics are: the event block is not
        // what this checks (es-ES reads as English and keeps `Todos`).
        let actions = |t: &str| t[t.find("	actions").expect("actions")..].to_string();
        assert_eq!(
            actions(&emit(&prog, EmitOptions::default())),
            actions(&english),
            "{code}"
        );
    }
}
