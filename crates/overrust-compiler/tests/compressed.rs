//! `compressed([...])` (Phase II D4): the array written as text and decoded
//! when it runs. Each case compiles OverPy, runs the compiled program in
//! the simulator and compares what the decoder gave with the values
//! written. The encoding is in `overpy/lower/compressed.rs`; the game kept
//! its characters (`verify/compressed.ow` K1 to K16, 2026-12-11).

use overrust_compiler::{Options, compile_program};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::Path;

struct Built {
    /// The Workshop text.
    ow: String,
    /// The diagnostics of both stages: (code, message).
    warnings: Vec<(String, String)>,
}

fn build(src: &str) -> Built {
    let mut sm = SourceMap::new();
    let file = sm.add("main.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &Path| Err::<String, String>("nothing to include".into());
    let prog =
        overrust_compiler::overpy::compile(&mut sm, file, Path::new("main.opy"), &mut load, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let mut warnings: Vec<(String, String)> = d
        .list
        .iter()
        .map(|x| (x.code.to_string(), x.message.clone()))
        .collect();
    let c = compile_program(prog, Options::default());
    assert!(!c.diags.has_errors(), "{:?}", c.diags.list);
    warnings.extend(
        c.diags
            .list
            .iter()
            .map(|x| (x.code.to_string(), x.message.clone())),
    );
    Built {
        ow: c.output.expect("compiles"),
        warnings,
    }
}

fn program(rhs: &str) -> String {
    format!("globalvar g\nrule \"r\":\n    g = {rhs}\n")
}

/// `g` after the program ran.
fn run(ow: &str) -> Value {
    let mut d = Diagnostics::new();
    let p = parse_workshop(ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{ow}", d.list);
    let out = simulate(
        &p,
        &Config {
            ticks: 10,
            ..Config::default()
        },
    );
    assert!(out.stop.is_none(), "stopped: {:?}", out.stop);
    out.globals
        .iter()
        .find(|(n, _)| n == "g")
        .map(|(_, v)| v.clone())
        .expect("g is set")
}

fn num(x: f64) -> String {
    format!("{x}")
}

fn list_of_numbers(xs: &[f64]) -> String {
    format!(
        "[{}]",
        xs.iter().map(|&x| num(x)).collect::<Vec<_>>().join(", ")
    )
}

fn list_of_vectors(xs: &[[f64; 3]]) -> String {
    format!(
        "[{}]",
        xs.iter()
            .map(|v| format!("vect({}, {}, {})", num(v[0]), num(v[1]), num(v[2])))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn compressed(rhs: &str) -> Built {
    build(&program(&format!("compressed({rhs})")))
}

fn numbers_of(v: &Value) -> Vec<f64> {
    v.items()
        .iter()
        .map(|x| match x {
            Value::Num(n) => *n,
            other => panic!("not a number: {other:?}"),
        })
        .collect()
}

fn vectors_of(v: &Value) -> Vec<[f64; 3]> {
    v.items()
        .iter()
        .map(|x| match x {
            Value::Vector(n) => *n,
            other => panic!("not a vector: {other:?}"),
        })
        .collect()
}

/// The numbers as the game keeps them: 32-bit.
fn f32s(xs: &[f64]) -> Vec<f64> {
    xs.iter().map(|&x| f64::from(x as f32)).collect()
}

fn f32v(xs: &[[f64; 3]]) -> Vec<[f64; 3]> {
    xs.iter()
        .map(|v| [v[0], v[1], v[2]].map(|x| f64::from(x as f32)))
        .collect()
}

fn encoded(b: &Built) -> bool {
    b.ow.contains("String Split(")
}

/// A small deterministic generator.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) % n
    }
}

#[test]
fn numbers_decode_to_the_numbers_written() {
    let mut r = Rng(11);
    let mut plain = 0;
    for round in 0..60 {
        let n = 30 + r.below(150) as usize;
        let dec = r.below(4) as i32;
        let span = [30, 500, 3_000, 90_000, 4_000_000][r.below(5) as usize] as i64;
        let lo = -(r.below(span as u64) as i64);
        let xs: Vec<f64> = (0..n)
            .map(|_| (lo + r.below(span as u64) as i64) as f64 / 10f64.powi(dec))
            .collect();
        let b = compressed(&list_of_numbers(&xs));
        if encoded(&b) {
            assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        } else {
            // Wide values over few elements: the plain array is smaller.
            assert!(
                b.warnings[0].1.contains("would not save"),
                "{:?}",
                b.warnings
            );
            plain += 1;
        }
        let got = numbers_of(&run(&b.ow));
        assert_eq!(got, f32s(&xs), "round {round}");
    }
    assert!(plain < 15, "{plain} of 60 were not compressed");
}

#[test]
fn vectors_decode_to_the_vectors_written() {
    let mut r = Rng(5);
    let mut plain = 0;
    for round in 0..40 {
        let n = 25 + r.below(60) as usize;
        let dec = r.below(3) as i32;
        let span = [200, 5_000, 300_000][r.below(3) as usize] as u64;
        let c = |r: &mut Rng| (r.below(span) as i64 - span as i64 / 2) as f64 / 10f64.powi(dec);
        let xs: Vec<[f64; 3]> = (0..n).map(|_| [c(&mut r), c(&mut r), c(&mut r)]).collect();
        let b = compressed(&list_of_vectors(&xs));
        if encoded(&b) {
            assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        } else {
            // Wide values over few elements: the plain array is smaller.
            assert!(
                b.warnings[0].1.contains("would not save"),
                "{:?}",
                b.warnings
            );
            plain += 1;
        }
        assert_eq!(vectors_of(&run(&b.ow)), f32v(&xs), "round {round}");
    }
    assert!(plain < 15, "{plain} of 40 were not compressed");
}

#[test]
fn the_edges_of_every_width_decode() {
    // Powers of 36 and their neighbours, over and under zero.
    let mut xs = vec![0.0];
    let mut p = 1i64;
    for _ in 0..5 {
        for d in [-1, 0, 1] {
            xs.push((p + d) as f64);
            xs.push(-(p + d) as f64);
        }
        p *= 36;
    }
    xs.push(16_777_216.0);
    xs.push(-16_777_216.0);
    // A range of 16,777,216 steps is the widest.
    let b = compressed(&list_of_numbers(&xs));
    // The span of this array is 2^25: too wide, so it is the plain array.
    assert!(!encoded(&b));
    assert_eq!(b.warnings.len(), 1, "{:?}", b.warnings);
    assert!(b.warnings[0].1.contains("16,777,216"), "{:?}", b.warnings);
    let once: Vec<f64> = xs.into_iter().filter(|x| *x >= 0.0).collect();
    let xs: Vec<f64> = once.iter().cycle().take(once.len() * 4).copied().collect();
    let b = compressed(&list_of_numbers(&xs));
    assert!(encoded(&b), "{}", b.ow);
    assert_eq!(numbers_of(&run(&b.ow)), f32s(&xs));
}

#[test]
fn decimals_are_what_the_literal_is() {
    let xs: Vec<f64> = [
        0.1, 0.2, 0.3, 4.35, -2.675, 99.99, 0.5, -0.25, 7.0, 1e-3, 3.14151, 2.5, 0.7, 0.15,
    ]
    .iter()
    .cycle()
    .take(70)
    .copied()
    .collect();
    let b = compressed(&list_of_numbers(&xs));
    assert!(encoded(&b), "{}", b.ow);
    assert_eq!(numbers_of(&run(&b.ow)), f32s(&xs));
    // Seven decimals, over a narrow range.
    let xs: Vec<f64> = (0..60).map(|i| f64::from(i % 9) / 1e7).collect();
    let b = compressed(&list_of_numbers(&xs));
    assert!(encoded(&b), "{}", b.ow);
    assert_eq!(numbers_of(&run(&b.ow)), f32s(&xs));
}

#[test]
fn long_arrays_are_in_several_texts() {
    let xs: Vec<f64> = (0..600).map(|i| f64::from((i * 37) % 1000)).collect();
    let b = compressed(&list_of_numbers(&xs));
    assert!(encoded(&b));
    assert!(b.ow.matches("String Split(").count() > 10, "{}", b.ow);
    assert_eq!(numbers_of(&run(&b.ow)), f32s(&xs));
}

#[test]
fn the_pair_decompress_compress_is_compressed_too() {
    let xs: Vec<f64> = (0..40).map(|i| f64::from(i * 3 - 20)).collect();
    for f in ["decompressNumbers", "decompressVectors"] {
        let b = build(&program(&format!(
            "{f}(compress({}))",
            list_of_numbers(&xs)
        )));
        assert!(encoded(&b), "{f}");
        assert!(b.warnings.is_empty(), "{f}: {:?}", b.warnings);
        assert_eq!(numbers_of(&run(&b.ow)), f32s(&xs));
    }
    // `compress` by itself is still the plain array.
    let b = build(&program(&format!("compress({})", list_of_numbers(&xs))));
    assert!(!encoded(&b));
    assert_eq!(b.warnings.len(), 1);
    assert_eq!(numbers_of(&run(&b.ow)), f32s(&xs));
}

/// The elements `g = ...` costs, from the element count comment.
fn elements(rhs: &str) -> u32 {
    let src = format!("#!debugElementCount\n{}", program(rhs));
    let b = build(&src);
    let line =
        b.ow.lines()
            .find(|l| l.contains("Global.g = "))
            .unwrap_or_else(|| panic!("{}", b.ow));
    let n = line.rsplit("// ").next().unwrap();
    n.trim_end_matches(" elements")
        .trim_end_matches(" element")
        .parse()
        .unwrap()
}

#[test]
fn the_encoding_saves_elements() {
    let ints: Vec<f64> = (0..50).map(|i| f64::from((i * 211) % 1000)).collect();
    let small: Vec<f64> = (0..30).map(|i| f64::from(i % 7)).collect();
    let decimals: Vec<f64> = (0..40)
        .map(|i| f64::from(i * 7 % 200 - 100) / 4.0)
        .collect();
    let vectors: Vec<[f64; 3]> = (0..30)
        .map(|i| {
            let i = f64::from(i);
            [i * 3.5 - 40.0, 12.0 + i, -i * 2.25]
        })
        .collect();
    let cases: Vec<(&str, String)> = vec![
        ("50 integers under 1000", list_of_numbers(&ints)),
        ("30 digits", list_of_numbers(&small)),
        ("40 quarters", list_of_numbers(&decimals)),
        ("30 vectors", list_of_vectors(&vectors)),
    ];
    for (what, list) in &cases {
        let plain = elements(list);
        let packed = elements(&format!("compressed({list})"));
        eprintln!("{what}: {plain} -> {packed}");
        assert!(packed < plain, "{what}: {plain} -> {packed}");
    }
}

#[test]
fn what_cannot_be_encoded_is_the_plain_array_with_a_reason() {
    let reasons = |rhs: &str| {
        let b = compressed(rhs);
        assert!(!encoded(&b), "{rhs}: {}", b.ow);
        assert_eq!(b.warnings.len(), 1, "{rhs}: {:?}", b.warnings);
        assert_eq!(b.warnings[0].0, "W0906");
        b.warnings[0].1.clone()
    };
    assert!(reasons("[1, 2, 3]").contains("would not save elements"));
    assert!(reasons("[]").contains("empty"));
    assert!(reasons("[0.3333333333, 0.5, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30]").contains("exactly"));
    assert!(reasons(&format!("[1, 99999999, {}]", "7, ".repeat(40))).contains("16,777,216"));
    assert!(reasons(&format!("[1, g, {}]", "7, ".repeat(40))).contains("not a number or a vector"));
    assert!(reasons(&format!("[vect(1,2,3), 4, {}]", "7, ".repeat(40))).contains("mixes"));
    assert!(
        reasons(&format!("[vect(1,2,g), {}]", "vect(1,2,3), ".repeat(40)))
            .contains("not a number or a vector")
    );
    // The plain array is the same values.
    let b = compressed("[4, 5, 6]");
    assert_eq!(numbers_of(&run(&b.ow)), [4.0, 5.0, 6.0]);
}

#[test]
fn inside_a_lambda_it_is_the_plain_array() {
    let xs: Vec<f64> = (0..40).map(f64::from).collect();
    let src = format!(
        "globalvar g\nglobalvar x\nrule \"r\":\n    x = [1, 2]\n    g = x.map(lambda y: y + compressed({})[3])\n",
        list_of_numbers(&xs)
    );
    let b = build(&src);
    assert!(!encoded(&b), "{}", b.ow);
    assert_eq!(b.warnings.len(), 1, "{:?}", b.warnings);
    assert!(b.warnings[0].1.contains("lambda"), "{:?}", b.warnings);
    assert_eq!(numbers_of(&run(&b.ow)), [4.0, 5.0]);
}

#[test]
fn the_text_is_only_what_the_game_keeps() {
    // Every character of every text of an encoded array is one of the
    // alphabet or the delimiter, and no text is over 128 characters.
    let xs: Vec<f64> = (0..400).map(|i| f64::from((i * 7919) % 1296)).collect();
    let b = compressed(&list_of_numbers(&xs));
    assert!(encoded(&b));
    for line in b.ow.lines() {
        for piece in line.split("Custom String(\"").skip(1) {
            let text = &piece[..piece.find('"').unwrap()];
            assert!(text.chars().count() <= 128, "{text}");
            assert!(text.chars().all(|c| c.is_ascii_graphic()), "{text:?}");
            assert!(!text.contains(['{', '}', '\\', '<', '>']), "{text:?}");
        }
    }
    // And the text reads back as the same program.
    let mut d = Diagnostics::new();
    let p = parse_workshop(&b.ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let again = overrust_workshop::emit::emit(&p, overrust_workshop::emit::EmitOptions::default());
    let again2 = {
        let mut d = Diagnostics::new();
        let p = parse_workshop(&again, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        overrust_workshop::emit::emit(&p, overrust_workshop::emit::EmitOptions::default())
    };
    assert_eq!(again, again2);
}

#[test]
fn the_decoder_rests_on_no_unmeasured_punctuation() {
    // The alphabet's 26 marks were measured by compressed.ow K1 to K16
    // (2026-12-11, `text.punctuation`), so the decoder relies on nothing
    // unmeasured for them.
    let xs: Vec<f64> = (0..40).map(|i| f64::from(i % 30)).collect();
    let b = compressed(&list_of_numbers(&xs));
    let mut d = Diagnostics::new();
    let p = parse_workshop(&b.ow, 0, &mut d);
    let out = simulate(&p, &Config::default());
    let line = out.reliance.line(10).unwrap_or_default();
    assert!(!line.contains("text.punctuation"), "{line}");
    // A split on one of the six marks the alphabet leaves out does.
    let src = "globalvar g
rule \"r\":
    g = \"a<b<c\".split(\"<\")
";
    let b = build(src);
    let mut d = Diagnostics::new();
    let p = parse_workshop(&b.ow, 0, &mut d);
    let out = simulate(&p, &Config::default());
    let line = out.reliance.line(10).expect("it relies on something");
    assert!(line.contains("text.punctuation-other"), "{line}");
}

#[test]
fn the_lowered_decoder_is_the_plan_at_every_kind_and_width() {
    // Ranges that need each width, as numbers and as vectors (a vector of
    // width 1 has a 3-character group), run through the simulator.
    for width in 1..=5u32 {
        let top = (35f64.powi(width as i32) - 1.0).min(16_000_000.0);
        let pick = |i: usize| match i % 4 {
            0 => 0.0,
            1 => top,
            2 => (top / 3.0).floor(),
            _ => (i % 5) as f64,
        };
        let xs: Vec<f64> = (0..120).map(pick).collect();
        let b = compressed(&list_of_numbers(&xs));
        assert!(encoded(&b), "numbers, width {width}");
        assert_eq!(numbers_of(&run(&b.ow)), f32s(&xs), "numbers, width {width}");
        let vs: Vec<[f64; 3]> = (0..90)
            .map(|i| [pick(i), pick(i + 1), pick(i + 2)])
            .collect();
        let b = compressed(&list_of_vectors(&vs));
        assert!(encoded(&b), "vectors, width {width}");
        assert_eq!(vectors_of(&run(&b.ow)), f32v(&vs), "vectors, width {width}");
    }
    // The review's case: 30 vectors with every coordinate under 35.
    let vs: Vec<[f64; 3]> = (0..60)
        .map(|i| [(i % 5) as f64, (2 * i % 7) as f64, (3 * i % 11) as f64])
        .collect();
    let b = compressed(&list_of_vectors(&vs));
    assert!(encoded(&b), "{:?}", b.warnings);
    assert_eq!(vectors_of(&run(&b.ow)), vs);
}
