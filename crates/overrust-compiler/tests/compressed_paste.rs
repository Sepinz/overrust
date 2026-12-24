//! `compressed([...])` in game (`verify/compressed.opy`, Phase II D4):
//! `verify/compressed.ow` must be the compiled paste, every row must
//! compress (a plain array would test nothing), the rows together must
//! use every character of the alphabet and every pair of them, and the
//! simulator must show PASS in each row. The game's answers are pending
//! (see verify/README.md, "Compressed array checks").

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::compile_program;
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

fn compiled() -> String {
    let path = root().join("compressed.opy");
    let src = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    let mut sm = SourceMap::new();
    let file = sm.add("compressed.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("compressed.opy includes nothing".into());
    let prog = overrust_compiler::overpy::compile(&mut sm, file, &path, &mut load, &mut d);
    assert!(d.list.is_empty(), "{:?}", d.list);
    let c = compile_program(prog, keeping_numbers());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    c.output.expect("compressed.opy compiles")
}

#[test]
fn the_paste_is_the_compiled_source() {
    let path = root().join("compressed.ow");
    let want = compiled().replace("\r\n", "\n");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&path, &want).unwrap();
        return;
    }
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        want,
        "regenerate with `BLESS=1 cargo test -p overrust-compiler --test compressed_paste` \
         (or `overrust compile --no-opt=short-numbers verify/compressed.opy -o verify/compressed.ow`)"
    );
}

/// The texts of the paste's Custom Strings.
fn texts(ow: &str) -> Vec<String> {
    ow.split("Custom String(\"")
        .skip(1)
        .map(|p| p[..p.find('"').unwrap()].to_string())
        .collect()
}

#[test]
fn every_row_is_compressed_and_the_texts_cover_the_alphabet() {
    let ow = compiled();
    // K1 to K14 and K16 are `compressed` arrays: a decoder each.
    assert_eq!(ow.matches("Mapped Array(").count(), 15, "{ow}");
    let all = texts(&ow);
    let alphabet: Vec<char> = "123456789!?.,:;'()[]*+-/=^_#$%&@|~`".chars().collect();
    // Texts of the data: made of the alphabet and the delimiter only.
    let data: Vec<&String> = all
        .iter()
        .filter(|t| t.len() > 8 && t.chars().all(|c| alphabet.contains(&c) || c == '0'))
        .collect();
    assert!(data.len() >= 15, "{}", data.len());
    // Every character is read.
    for c in &alphabet {
        assert!(
            data.iter().any(|t| t.contains(*c)),
            "{c} is not in any text"
        );
    }
    // Every pair of characters, one after the other in a group: K7 and K8.
    for a in &alphabet {
        for b in &alphabet {
            let pair = format!("{a}{b}");
            assert!(
                data.iter().any(|t| t.contains(&pair)),
                "{pair} is in no text"
            );
        }
    }
}

#[test]
fn the_simulator_shows_pass_in_each_row() {
    let ow = compiled();
    let mut d = Diagnostics::new();
    let p = parse_workshop(&ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 1200,
        ..Config::default()
    };
    let out = simulate(&p, &cfg);
    assert!(out.stop.is_none(), "stopped: {:?}", out.stop);
    let s = |v: Option<&Value>| match v {
        Some(Value::Null) | None => String::new(),
        Some(v) => {
            let mut out = String::new();
            overrust_workshop::sim::value::write_text(&mut out, v);
            out
        }
    };
    let rows: Vec<[String; 2]> = out
        .effects
        .iter()
        .filter(|e| e.args.len() == 11)
        .map(|e| [s(e.args.get(1)), s(e.args.get(3))])
        .collect();
    for i in 1..=16 {
        let id = format!("K{i}");
        let row = rows
            .iter()
            .find(|r| r[0] == id)
            .unwrap_or_else(|| panic!("{id} not shown: {rows:?}"));
        assert!(row[1].starts_with("PASS"), "{id}: {}", row[1]);
    }
    // The sizes the rows say.
    let count = |id: &str| -> String { rows.iter().find(|r| r[0] == id).unwrap()[1].clone() };
    assert!(count("K1").contains("count 28 "), "{}", count("K1"));
    assert!(count("K7").contains("count 613 "), "{}", count("K7"));
    assert!(count("K14").contains("count 990 "), "{}", count("K14"));
    assert!(count("K16").contains("count 60 "), "{}", count("K16"));
    assert!(count("K15").contains("count 181 "), "{}", count("K15"));
}

/// The game refuses a rule of 98 KB or more by its own measure (Script
/// Diagnostics). The single "Rows" rule of 30,175 bytes of text measured
/// 101 KB in game on 2026-12-11 and did not load, so each rule here stays
/// under half that text.
#[test]
fn every_rule_is_well_under_the_games_rule_size_limit() {
    let ow = compiled();
    let starts: Vec<usize> = ow.match_indices("rule(\"").map(|(i, _)| i).collect();
    for (n, &a) in starts.iter().enumerate() {
        let b = starts.get(n + 1).copied().unwrap_or(ow.len());
        let name = &ow[a + 6..a + 6 + ow[a + 6..].find('"').unwrap()];
        assert!(b - a < 15_000, "rule {name} is {} bytes of text", b - a);
    }
}
