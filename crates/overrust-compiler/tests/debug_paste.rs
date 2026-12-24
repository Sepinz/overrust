//! OverPy's debugging helpers in game (`verify/debug.opy`, Phase II D2):
//! `verify/debug.ow` must be the compiled paste, and the simulator must
//! show what each row predicts. The game's answers are pending (see
//! verify/README.md, "OverPy debugging helper checks").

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
    let path = root().join("debug.opy");
    let src = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    let mut sm = SourceMap::new();
    let file = sm.add("debug.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("debug.opy includes nothing".into());
    let prog = overrust_compiler::overpy::compile(&mut sm, file, &path, &mut load, &mut d);
    assert!(d.list.is_empty(), "{:?}", d.list);
    let c = compile_program(prog, keeping_numbers());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    c.output.expect("debug.opy compiles")
}

#[test]
fn the_paste_is_the_compiled_source() {
    let on_disk = std::fs::read_to_string(root().join("debug.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        compiled().replace("\r\n", "\n"),
        "regenerate with `overrust compile --no-opt=short-numbers verify/debug.opy -o verify/debug.ow`"
    );
}

/// The values between `<` and `>` in `text`.
fn values(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        let Some(j) = rest[i..].find("> ").or_else(|| rest[i..].rfind('>')) else {
            break;
        };
        out.push(rest[i + 1..i + j].to_string());
        rest = &rest[i + j + 1..];
    }
    out
}

/// Every HUD text the simulated paste creates: header, subheader, text.
fn texts() -> Vec<[String; 3]> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(&compiled(), 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 300,
        ..Config::default()
    };
    let s = |v: Option<&Value>| match v {
        Some(Value::Null) | None => String::new(),
        Some(v) => {
            let mut out = String::new();
            overrust_workshop::sim::value::write_text(&mut out, v);
            out
        }
    };
    simulate(&p, &cfg)
        .effects
        .iter()
        .filter(|e| e.args.len() == 11)
        .map(|e| [s(e.args.get(1)), s(e.args.get(2)), s(e.args.get(3))])
        .collect()
}

#[test]
fn each_row_shows_its_prediction_in_the_simulator() {
    let texts = texts();
    let row = |id: &str| {
        texts
            .iter()
            .find(|t| t[0] == id)
            .unwrap_or_else(|| panic!("{id} not shown: {texts:?}"))
            .clone()
    };
    for id in ["D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8"] {
        let [_, sub, text] = row(id);
        assert_eq!(
            values(&text.to_lowercase()),
            values(&sub.to_lowercase()),
            "{id}: {sub} / {text}"
        );
    }
    // D9: twelve vectors, longer than a Custom String's own text may be.
    let [_, _, text] = row("D9");
    let up = "(0.00, 1.00, 0.00)";
    assert_eq!(text, format!("game <[{}]>", [up; 12].join(", ")));
    // D10 and D11 show what the simulator does not model (a player's name,
    // the viewer's bindings), but they show.
    row("D10");
    assert!(row("D11")[2].starts_with("game <["), "{:?}", row("D11"));
    // `debug`: a text of its own for each.
    for line in ["three = [1, 2, 3]", "seven = 7", "empty = []"] {
        assert!(texts.iter().any(|t| t[1] == line), "{line}: {texts:?}");
    }
}
