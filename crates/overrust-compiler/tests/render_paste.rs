//! The text rendering readings (`verify/render.ovr`, Phase II D2): a
//! paste that shows how the game writes arrays, vectors and input
//! bindings into a Custom String, which OverPy's `debug`, `arrayToString`
//! and `buttonToString` rely on. The paste predicts nothing; the game's
//! answers (sitting of 2026-12-05) are in `verify/render-observed.txt`,
//! and the simulator must show the same where it models the value.

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::compile_str;
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::Path;

/// Rows the simulator does not model: the viewer's input bindings (V17 to
/// V21, stand-ins: a player's bindings are their own) and player names
/// (V22).
const NOT_MODELLED: &[&str] = &["V17", "V18", "V19", "V20", "V21", "V22"];

/// The values between `<` and `>` of a row's text.
fn values(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        // A value may hold `<` itself only if the game wrote one; none do.
        let Some(j) = rest[i..].find("> ").or_else(|| rest[i..].rfind('>')) else {
            break;
        };
        out.push(rest[i + 1..i + j].to_string());
        rest = &rest[i + j + 1..];
    }
    out
}

#[test]
fn the_simulator_shows_what_the_game_showed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let paste = std::fs::read_to_string(root.join("render.ow")).unwrap();
    let mut d = Diagnostics::new();
    let p = parse_workshop(&paste, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 300,
        ..Config::default()
    };
    let shown: Vec<(String, Vec<String>)> = simulate(&p, &cfg)
        .effects
        .iter()
        .filter_map(|e| match (e.args.get(1), e.args.get(2)) {
            (Some(Value::Str(id)), Some(Value::Str(text))) if id.starts_with('V') => {
                Some((id.to_string(), values(text)))
            }
            _ => None,
        })
        .collect();
    let observed = std::fs::read_to_string(root.join("render-observed.txt")).unwrap();
    let mut checked = 0;
    for line in observed
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
    {
        let (id, game) = line.split_once(" | ").expect("`row | values`");
        if NOT_MODELLED.contains(&id) {
            continue;
        }
        let sim = shown
            .iter()
            .find(|(k, _)| k == id)
            .unwrap_or_else(|| panic!("{id} not shown in the simulator"));
        // The HUD font is all capitals: case cannot be compared.
        assert_eq!(
            sim.1.iter().map(|v| v.to_uppercase()).collect::<Vec<_>>(),
            values(game),
            "{id}: the simulator differs from the game"
        );
        checked += 1;
    }
    assert_eq!(checked, 16);
}

#[test]
fn the_paste_is_the_compiled_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let src = std::fs::read_to_string(root.join("render.ovr")).unwrap();
    let (c, _) = compile_str("render.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    let on_disk = std::fs::read_to_string(root.join("render.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        c.output.expect("render.ovr compiles").replace("\r\n", "\n"),
        "regenerate with `overrust compile --no-opt=short-numbers verify/render.ovr -o verify/render.ow`"
    );
}
