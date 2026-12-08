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
use std::sync::OnceLock;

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
    static ALL: OnceLock<Vec<&'static Lang>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        LANGS
            .iter()
            .map(|c| {
                let l = Lang::from_table(c, &text(c)).unwrap_or_else(|e| panic!("{c}: {e:?}"));
                &*Box::leak(Box::new(l))
            })
            .collect()
    });
    all[LANGS.iter().position(|c| *c == code).expect("a table")]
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
/// writes them so (statistic sitting 2026-12-08), they are not gaps. The
/// languages that translate only some name the ones they translate.
#[test]
fn statistics_the_game_writes_in_english() {
    let table = Lang::english().to_table();
    let names: HashMap<&str, &str> = table
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(k, _)| k.starts_with(STAT))
        .collect();
    assert_eq!(names.len(), 33);
    // Per language, the statistics it translates: all, none, or these.
    let all: Vec<&str> = {
        let mut v: Vec<&str> = names.keys().map(|k| k.trim_start_matches(STAT)).collect();
        v.sort();
        v
    };
    for (code, translated) in [
        (
            "de-DE",
            &["ScopedCriticalHitKills", "ScopedCriticalHits"][..],
        ),
        ("it-IT", &["MultikillBest"][..]),
        ("es-ES", &[][..]),
        ("ko-KR", &[][..]),
        ("pl-PL", &[][..]),
        ("ru-RU", &[][..]),
        ("zh-TW", &[][..]),
        ("es-MX", &all[..]),
        ("fr-FR", &all[..]),
        ("ja-JP", &all[..]),
        ("pt-BR", &all[..]),
        ("th-TH", &all[..]),
        ("tr-TR", &all[..]),
        ("zh-CN", &all[..]),
    ] {
        let mut got: Vec<String> = statistics(code)
            .into_iter()
            .filter(|(k, v)| names.get(k.as_str()) != Some(&v.as_str()))
            .map(|(k, _)| k.trim_start_matches(STAT).to_string())
            .collect();
        got.sort();
        assert_eq!(got, translated, "{code}");
    }
}

/// A probe rule written under another name (the game's text filter
/// refuses `ShotsHit`) is no key of its own, and no two keys share one.
#[test]
fn probe_rule_names_are_not_keys() {
    let table = Lang::english().to_table();
    let keys: std::collections::HashSet<&str> = table
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(k, _)| k)
        .collect();
    let mut seen = std::collections::HashSet::new();
    for (key, name) in overrust_catalog::probe::RULE_NAMES {
        assert!(keys.contains(key), "{key} is not a key");
        assert!(!keys.contains(name), "{name} is a key");
        assert!(seen.insert(*name), "{name} written for two keys");
        assert_eq!(overrust_catalog::probe::rule_key(name), *key);
    }
}

/// A program reading every statistic, for a hero constant and for the
/// hero a player is.
fn every_statistic() -> String {
    let mut s = String::from(
        "global a: Number = 0;\n\nrule \"S\" on each_player(team: All, player: All) {\n",
    );
    let mut keys: Vec<_> = statistics("de-DE").into_keys().collect();
    keys.sort();
    for k in keys {
        let v = k.trim_start_matches(STAT);
        for hero in ["Hero::Ana", "hero_of(event_player())"] {
            s.push_str(&format!(
                "    a = player_hero_stat(event_player(), {hero}, Statistic::{v});\n"
            ));
        }
    }
    s.push_str("}\n");
    s
}

/// The whole program, written with each table, reads back to the English
/// output: rules, event filters and all (`locale_roundtrip.rs` does the
/// same for every element).
#[test]
fn every_statistic_reads_back_in_every_language() {
    let src = every_statistic();
    let d = Options::default();
    let english = compile_str("a.ovr", &src, d).0.output.expect("compiles");
    let readers: Vec<&Reader> = LANGS.iter().map(|c| Reader::of(lang(c))).collect();
    for code in LANGS {
        let l = lang(code);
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
        let mut d = Diagnostics::new();
        let (prog, read_as) = parse_workshop_in(&written, 0, &readers, &mut d);
        assert!(!d.has_errors(), "{code}: {:?}", d.list);
        assert_eq!(read_as, code);
        assert_eq!(emit(&prog, EmitOptions::default()), english, "{code}");
    }
}
