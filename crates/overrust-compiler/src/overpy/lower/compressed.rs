//! `compressed([...])` (Phase II D4): an array of number or vector
//! literals written as text, decoded when the program runs.
//!
//! The encoding is ours; it was designed from what the game does with
//! Custom Strings (`docs/qualification/phase2-D4-compressed.md`), not from
//! OverPy's output.
//!
//! * Every value becomes an integer `k`: the value times `10^dec`, where
//!   `dec` is the fewest decimals that write every value of the array.
//!   `k - min` is then written in `width` characters, base 35, from the
//!   alphabet [`ALPHABET`]; a vector is three such numbers.
//! * The characters are cut into groups (one per value), joined with the
//!   digit [`DELIM`] into texts of at most [`CHUNK`] characters, one
//!   Custom String literal each.
//! * At run time, `String Split` on the delimiter gives the groups of each
//!   text, `Append To Array` joins the texts' groups, and one `Mapped
//!   Array` reads each group digit by digit: `Index Of String Char` of
//!   the alphabet gives the digit of a `Char In String`, the number is
//!   built by Horner's rule, then `min` is added and the sum divided by
//!   `10^dec`.
//!
//! Exactness: every integer along the way is below 2^24, so each step is
//! exact in the game's 32-bit numbers, and the one division is of two
//! exact integers, so its result is the number nearest `k / 10^dec`, the
//! same one the decimal literal is.
//!
//! The text holds no letter (so no word for the game's text filter, and
//! nothing a case change could alter), no space, no control character, no non-ASCII character, and none of `{ } \ " < >`
//! (a placeholder, escapes, a text tag). What remains is the digits 1 to 9
//! and 26 ASCII punctuation marks, whose round trip through `Char In String` and
//! `Index Of String Char` passed in game on 2026-12-11 (`verify/compressed.ow`,
//! K1 to K16).

use super::*;
use overrust_workshop::count::Counter;

/// The digits of the encoding, lowest first. Grouped by kind so that a
/// failure of `verify/compressed.ow` says which kind the game altered:
/// digits, sentence marks, quotes and brackets, operators, symbols.
pub(crate) const ALPHABET: &str = "123456789!?.,:;'()[]*+-/=^_#$%&@|~`";

/// The separator of groups, the digit 0, which the alphabet leaves out. It
/// is written `First Of(Null)`, the number 0 as a text: `String Split` on
/// it was measured (render.ow V14, 2026-12-05: `x0y0z` has 3 parts).
pub(crate) const DELIM: char = '0';

/// Characters in one text: the limit of a Custom String literal (check
/// A15: the game keeps 128).
pub(crate) const CHUNK: usize = 128;

/// Integers beyond this are not exact in 32-bit numbers.
const EXACT: f64 = 16_777_216.0;

/// The most decimals a value may have.
const MAX_DEC: u32 = 7;

/// The most elements of an array in the game.
const MAX_ITEMS: usize = 1000;

/// What the array holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Numbers,
    Vectors,
}

impl Kind {
    fn parts(self) -> usize {
        match self {
            Kind::Numbers => 1,
            Kind::Vectors => 3,
        }
    }
}

/// An array as it is written: the encoding of its values.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Plan {
    pub kind: Kind,
    /// Values in the array.
    pub count: usize,
    /// Decimals: every value is `k / 10^dec`.
    pub dec: u32,
    /// The least `k`, added back after decoding.
    pub min: i64,
    /// Characters of one number.
    pub width: usize,
    /// The texts, each a run of groups joined by [`DELIM`].
    pub chunks: Vec<String>,
}

fn base() -> i64 {
    ALPHABET.chars().count() as i64
}

/// The fewest decimals (at most [`MAX_DEC`]) with which `x` is `k / 10^d`
/// exactly, as the nearest f64 to that decimal is. `None` if there is no
/// such `d`, or `x` is not finite or is `-0`.
fn decimals(x: f64) -> Option<u32> {
    if !x.is_finite() || (x == 0.0 && x.is_sign_negative()) {
        return None;
    }
    (0..=MAX_DEC).find(|&d| {
        let p = 10f64.powi(d as i32);
        let k = (x * p).round();
        k.abs() <= EXACT && k / p == x
    })
}

/// How an array cannot be encoded, said in the warning.
fn refusal(what: &str) -> String {
    what.to_string()
}

/// The encoding of `parts`, the numbers of the array (a vector's three
/// consecutive), or why there is none.
pub(crate) fn plan(kind: Kind, parts: &[f64]) -> Result<Plan, String> {
    let per = kind.parts();
    let count = parts.len() / per;
    if count == 0 {
        return Err(refusal("it is empty"));
    }
    if count > MAX_ITEMS {
        return Err(refusal("it has more than 1000 elements"));
    }
    let mut dec = 0;
    for &x in parts {
        match decimals(x) {
            Some(d) => dec = dec.max(d),
            None if x.is_finite() && x.abs() > EXACT => {
                return Err(refusal(&format!(
                    "{x} is beyond 16,777,216, which the game's numbers hold exactly"
                )));
            }
            None => {
                return Err(refusal(&format!(
                    "{x} cannot be written exactly as a decimal of at most {MAX_DEC} places"
                )));
            }
        }
    }
    let scale = 10f64.powi(dec as i32);
    let mut ks = Vec::with_capacity(parts.len());
    for &x in parts {
        let k = (x * scale).round();
        if k.abs() > EXACT || k / scale != x {
            return Err(refusal(&format!(
                "{x} with the array's {dec} decimals is beyond 16,777,216, which the game's numbers hold exactly"
            )));
        }
        ks.push(k as i64);
    }
    let (min, max) = ks
        .iter()
        .fold((i64::MAX, i64::MIN), |(lo, hi), &k| (lo.min(k), hi.max(k)));
    let range = max - min;
    if range as f64 > EXACT {
        return Err(refusal(
            "its values range over more than 16,777,216 steps of its finest decimal",
        ));
    }
    let b = base();
    let mut width = 1;
    let mut reach = b;
    while reach <= range {
        width += 1;
        reach *= b;
    }
    let alphabet: Vec<char> = ALPHABET.chars().collect();
    let groups: Vec<String> = ks
        .chunks(per)
        .map(|g| {
            let mut s = String::with_capacity(per * width);
            for &k in g {
                let mut v = k - min;
                let mut digits = vec![alphabet[0]; width];
                for slot in digits.iter_mut().rev() {
                    *slot = alphabet[(v % b) as usize];
                    v /= b;
                }
                s.extend(digits);
            }
            s
        })
        .collect();
    let per_chunk = (CHUNK + 1) / (per * width + 1);
    let chunks = groups
        .chunks(per_chunk.max(1))
        .map(|g| g.join(&DELIM.to_string()))
        .collect();
    Ok(Plan {
        kind,
        count,
        dec,
        min,
        width,
        chunks,
    })
}

impl Plan {
    /// The values the plan stands for, decoded as the game does it (the
    /// arithmetic in f64 here).
    #[cfg(test)]
    pub(crate) fn decode(&self) -> Vec<f64> {
        let alphabet: Vec<char> = ALPHABET.chars().collect();
        let scale = 10f64.powi(self.dec as i32);
        let mut out = Vec::new();
        for chunk in &self.chunks {
            for group in chunk.split(DELIM) {
                let chars: Vec<char> = group.chars().collect();
                for number in chars.chunks(self.width) {
                    let mut raw = 0i64;
                    for c in number {
                        raw = raw * base() + alphabet.iter().position(|a| a == c).unwrap() as i64;
                    }
                    out.push((raw + self.min) as f64 / scale);
                }
            }
        }
        out
    }

    /// The elements of the decoder (as an argument, not a top-level
    /// value): see [`Counter`].
    pub(crate) fn cost(&self) -> u32 {
        // A Custom String is 5 elements: the value, its text and its three
        // arguments, Null here (count.rs; checks of 2026-11-29).
        let text = 5;
        // `First Of(Null)`.
        let sep = 2;
        let w = self.width as u32;
        // `Index Of String Char(alphabet, group)`, or of its `Char In
        // String(group, j)`.
        // A vector's group holds three numbers, so only a number of width 1
        // is the whole group.
        let whole = self.width == 1 && self.kind == Kind::Numbers;
        let digit = if whole { 1 + text + 1 } else { 1 + text + 4 };
        let mut number = w * digit + (w - 1) * 4;
        if self.min != 0 {
            number += 3;
        }
        if self.dec > 0 {
            number += 3;
        }
        let body = match self.kind {
            Kind::Numbers => number,
            Kind::Vectors => 1 + 3 * number,
        };
        let k = self.chunks.len() as u32;
        let groups = k * (1 + text + sep) + (k - 1);
        1 + groups + body
    }
}

/// The array as literals: a list of numbers, or of vectors of numbers.
fn literals(b: &Builder, items: &[ExprId]) -> Result<(Kind, Vec<f64>), String> {
    let sp = b.sp;
    let num = |id: ExprId| match b.get(id) {
        Expr::Num(n) => Some(*n),
        _ => None,
    };
    let vector = |id: ExprId| match b.get(id) {
        Expr::Value(v, args) if *v == sp.vector && args.len() == 3 => {
            let xs: Vec<f64> = args.iter().filter_map(|&a| num(a)).collect();
            (xs.len() == 3).then_some(xs)
        }
        _ => None,
    };
    let numbers = items.iter().filter(|&&i| num(i).is_some()).count();
    let vectors = items.iter().filter(|&&i| vector(i).is_some()).count();
    if numbers == items.len() {
        return Ok((
            Kind::Numbers,
            items.iter().filter_map(|&i| num(i)).collect(),
        ));
    }
    if vectors == items.len() {
        let parts = items.iter().filter_map(|&i| vector(i)).flatten().collect();
        return Ok((Kind::Vectors, parts));
    }
    Err(refusal(if numbers + vectors == items.len() {
        "it mixes numbers and vectors"
    } else {
        "it holds an element that is not a number or a vector of number literals"
    }))
}

impl Lower<'_> {
    fn op(&mut self, ident: &str, args: &[ExprId]) -> ExprId {
        let v = self.val(ident);
        self.b.value(v, args)
    }

    /// `Custom String("text")`.
    fn literal_text(&mut self, text: &str) -> ExprId {
        let t = self.b.text(text);
        let n = self.b.null();
        let cs = self.sp.custom_string;
        self.b.value(cs, &[t, n, n, n])
    }

    /// `compressed(list)`: the decoder of its encoding, or the plain
    /// list with W0906 saying why not. `name` is the call written.
    pub(super) fn compressed(&mut self, arg: &ast::Expr, span: Span, name: &str) -> ExprId {
        let plain = self.expr(arg, Ty::ANY);
        match self.encoded(plain) {
            Ok(e) => e,
            Err(why) => {
                self.warn(
                    "W0906",
                    format!(
                        "`{name}(...)` is written as the plain array (same values, more elements): {why}"
                    ),
                    span,
                );
                plain
            }
        }
    }

    fn encoded(&mut self, plain: ExprId) -> Result<ExprId, String> {
        if !self.lambdas.is_empty() {
            return Err(refusal(
                "it is inside a lambda, where a `Mapped Array` cannot be nested",
            ));
        }
        let items = match self.b.get(plain) {
            Expr::Value(v, items) if *v == self.sp.array => items.to_vec(),
            Expr::Value(v, _) if *v == self.sp.empty_array => {
                return Err(refusal("it is empty"));
            }
            _ => return Err(refusal("it is not a list written out")),
        };
        let (kind, parts) = literals(&self.b, &items)?;
        let plan = plan(kind, &parts)?;
        let plain_cost = Counter::new(&self.b.prog).expr(plain);
        if plan.cost() >= plain_cost {
            return Err(refusal(&format!(
                "it would not save elements ({} against {plain_cost})",
                plan.cost()
            )));
        }
        Ok(self.decoder(&plan))
    }

    /// The expression that decodes `plan`.
    fn decoder(&mut self, plan: &Plan) -> ExprId {
        let null = self.b.null();
        let delim = self.op("first_of", &[null]);
        let mut groups: Option<ExprId> = None;
        for chunk in &plan.chunks {
            let text = self.literal_text(chunk);
            let split = self.op("string_split", &[text, delim]);
            groups = Some(match groups {
                None => split,
                Some(so_far) => self.op("append_to_array", &[so_far, split]),
            });
        }
        let groups = groups.expect("a plan has a text");
        let body = match plan.kind {
            Kind::Numbers => self.number(plan, 0),
            Kind::Vectors => {
                let parts: Vec<ExprId> =
                    (0..3).map(|c| self.number(plan, c * plan.width)).collect();
                self.op("vector", &parts)
            }
        };
        self.op("mapped_array", &[groups, body])
    }

    /// The number written in the characters of the current group from
    /// `at`.
    fn number(&mut self, plan: &Plan, at: usize) -> ExprId {
        let group = self.b.value0(self.sp.current_array_element);
        let alphabet = self.literal_text(ALPHABET);
        let digit = |l: &mut Self, j: usize| {
            let ch = if plan.width == 1 && plan.kind == Kind::Numbers {
                group
            } else {
                let i = l.b.num((at + j) as f64);
                l.op("char_in_string", &[group, i])
            };
            l.op("index_of_string_char", &[alphabet, ch])
        };
        let mut acc = digit(self, 0);
        for j in 1..plan.width {
            let b = self.b.num(base() as f64);
            let shifted = self.op("multiply", &[acc, b]);
            let d = digit(self, j);
            acc = self.op("add", &[shifted, d]);
        }
        if plan.min != 0 {
            let m = self.b.num(plan.min as f64);
            acc = self.op("add", &[acc, m]);
        }
        if plan.dec > 0 {
            let s = self.b.num(10f64.powi(plan.dec as i32));
            acc = self.op("divide", &[acc, s]);
        }
        acc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alphabet_is_35_distinct_safe_characters() {
        assert_eq!(ALPHABET.chars().count(), 35);
        let mut seen = std::collections::HashSet::new();
        for c in ALPHABET.chars() {
            assert!(seen.insert(c), "{c} twice");
            assert!(c.is_ascii_graphic(), "{c:?}");
            assert!(!c.is_ascii_alphabetic(), "{c:?}");
            assert!(!"{}\\\"<>".contains(c), "{c:?}");
        }
        assert!(!ALPHABET.contains(DELIM));
        assert!(DELIM.is_ascii_digit());
    }

    #[test]
    fn decimals_are_the_fewest_that_write_the_value() {
        assert_eq!(decimals(7.0), Some(0));
        assert_eq!(decimals(-7.0), Some(0));
        assert_eq!(decimals(0.1), Some(1));
        assert_eq!(decimals(4.35), Some(2));
        assert_eq!(decimals(0.0000001), Some(7));
        assert_eq!(decimals(1.0 / 3.0), None);
        assert_eq!(decimals(-0.0), None);
        assert_eq!(decimals(f64::NAN), None);
        assert_eq!(decimals(f64::INFINITY), None);
        assert_eq!(decimals(0.00000001), None);
    }

    #[test]
    fn small_numbers_take_one_character() {
        let p = plan(Kind::Numbers, &[3.0, 1.0, 4.0, 1.0, 5.0]).unwrap();
        assert_eq!((p.width, p.dec, p.min), (1, 0, 1));
        assert_eq!(p.chunks, ["301040105"]);
        assert_eq!(p.decode(), [3.0, 1.0, 4.0, 1.0, 5.0]);
    }

    #[test]
    fn refusals_say_why() {
        let why = |kind, v: &[f64]| plan(kind, v).unwrap_err();
        assert!(why(Kind::Numbers, &[]).contains("empty"));
        assert!(why(Kind::Numbers, &[1.0 / 3.0]).contains("exactly"));
        assert!(why(Kind::Numbers, &[0.0, 20_000_000.0]).contains("16,777,216"));
        assert!(why(Kind::Numbers, &[-20_000_000.0, 5.0]).contains("16,777,216"));
        assert!(why(Kind::Numbers, &[-10_000_000.0, 10_000_000.0]).contains("16,777,216"));
        assert!(why(Kind::Numbers, &vec![1.0; 1001]).contains("1000"));
        assert!(why(Kind::Numbers, &[0.5, 100_000_000.0]).contains("16,777,216"));
    }

    /// A small deterministic generator for the property tests.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 11
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    #[test]
    fn many_arrays_decode_to_themselves() {
        let mut r = Rng(7);
        for round in 0..400 {
            let n = 1 + r.below(150) as usize;
            let dec = r.below(5) as u32;
            let span = [10, 100, 1_000, 100_000, 10_000_000][r.below(5) as usize];
            let lo = r.below(2 * span) as i64 - span as i64;
            let values: Vec<f64> = (0..n)
                .map(|_| {
                    let k = lo + r.below(span) as i64;
                    k as f64 / 10f64.powi(dec as i32)
                })
                .collect();
            let kind = if round % 3 == 0 && n >= 3 {
                Kind::Vectors
            } else {
                Kind::Numbers
            };
            let used = if kind == Kind::Vectors { n / 3 * 3 } else { n };
            match plan(kind, &values[..used]) {
                Ok(p) => {
                    assert_eq!(p.decode(), &values[..used], "{p:?}");
                    for c in &p.chunks {
                        assert!(c.chars().count() <= CHUNK, "{c}");
                    }
                    assert_eq!(p.count, used / kind.parts());
                }
                // Too many decimals over a wide range: the refusal is the
                // way out, never a wrong value.
                Err(why) => assert!(
                    why.contains("16,777,216") || why.contains("exactly"),
                    "{why}"
                ),
            }
        }
    }

    #[test]
    fn every_digit_and_every_width_round_trips() {
        for width in 1..=5usize {
            // A range of 35^(width-1) needs `width`.
            let top = 35i64.pow(width as u32) - 1;
            // The most a width holds, within the exact integers.
            let top = top.min(EXACT as i64 - 1);
            let vals = [0.0, 1.0, (top / 2) as f64, (top - 1) as f64, top as f64];
            let p = plan(Kind::Numbers, &vals).unwrap();
            assert_eq!(p.width, width.min(5), "width {width}");
            assert_eq!(p.decode(), vals);
        }
    }

    /// The elements of `g = <rhs>`, from the element count comments.
    fn counted(rhs: &str) -> u32 {
        let src = format!(
            "#!debugElementCount
globalvar g
rule \"r\":
    g = {rhs}
"
        );
        let mut sm = overrust_syntax::SourceMap::new();
        let root = sm.add("main.opy", src);
        let mut d = overrust_syntax::Diagnostics::new();
        let mut load = |_: &std::path::Path| Err("not found".to_string());
        let prog = crate::overpy::compile(
            &mut sm,
            root,
            std::path::Path::new("main.opy"),
            &mut load,
            &mut d,
        );
        assert!(!d.has_errors(), "{d:?}");
        let t =
            overrust_workshop::emit::emit(&prog, overrust_workshop::emit::EmitOptions::default());
        let line = t.lines().find(|l| l.contains("Global.g = ")).unwrap();
        let n = line.rsplit("// ").next().unwrap();
        n.trim_end_matches(" elements")
            .trim_end_matches(" element")
            .parse()
            .unwrap()
    }

    fn list(xs: &[f64]) -> String {
        format!(
            "[{}]",
            xs.iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }

    /// What the optimiser leaves is what `Plan::cost` said: the decision
    /// to compress rests on it.
    #[test]
    fn the_estimate_is_the_count() {
        let a: Vec<f64> = (0..20).map(|i| f64::from(i % 6)).collect();
        let b: Vec<f64> = (0..20).map(|i| f64::from(i * 53 % 900 + 5)).collect();
        let c: Vec<f64> = (0..60)
            .map(|i| f64::from(i * 53 % 900 - 400) / 8.0)
            .collect();
        let d: Vec<f64> = (0..300).map(|i| f64::from(i * 977 % 90000)).collect();
        for xs in [a, b, c, d] {
            let p = plan(Kind::Numbers, &xs).unwrap();
            assert_eq!(
                counted(&format!("compressed({})", list(&xs))),
                p.cost(),
                "{xs:?}"
            );
        }
        let v: Vec<[f64; 3]> = (0..20)
            .map(|i| [f64::from(i), f64::from(i * i), 0.0 - f64::from(i)])
            .collect();
        let flat: Vec<f64> = v.iter().flatten().copied().collect();
        let text: Vec<String> = v
            .iter()
            .map(|v| format!("vect({}, {}, {})", v[0], v[1], v[2]))
            .collect();
        let p = plan(Kind::Vectors, &flat).unwrap();
        assert_eq!(
            counted(&format!("compressed([{}])", text.join(", "))),
            p.cost()
        );

        // Vectors of width 1: three characters a group, none the whole.
        let v1: Vec<[f64; 3]> = (0..30)
            .map(|i| {
                [
                    f64::from(i % 5),
                    f64::from(2 * i % 7),
                    f64::from(3 * i % 11),
                ]
            })
            .collect();
        let flat: Vec<f64> = v1.iter().flatten().copied().collect();
        let text: Vec<String> = v1
            .iter()
            .map(|v| format!("vect({}, {}, {})", v[0], v[1], v[2]))
            .collect();
        let p = plan(Kind::Vectors, &flat).unwrap();
        assert_eq!(p.width, 1);
        assert_eq!(
            counted(&format!("compressed([{}])", text.join(", "))),
            p.cost()
        );
    }

    /// The figures of `docs/qualification/phase2-D4-compressed.md`:
    /// (plain, compressed) elements.
    #[test]
    fn the_figures_in_the_note() {
        let figures = |kind: Kind, xs: &[f64], plain: u32| (plain, plan(kind, xs).unwrap().cost());
        let ints: Vec<f64> = (0..50).map(|i| f64::from((i * 211) % 1000)).collect();
        assert_eq!(figures(Kind::Numbers, &ints, 102), (102, 42));
        let digits: Vec<f64> = (0..30).map(|i| f64::from(i % 7)).collect();
        assert_eq!(figures(Kind::Numbers, &digits, 62), (62, 16));
        let many: Vec<f64> = (0..300).map(|i| f64::from((i * 977) % 1000)).collect();
        assert_eq!(figures(Kind::Numbers, &many, 602), (602, 87));
        let long: Vec<f64> = (0..990).map(|i| f64::from((i * 7) % 35)).collect();
        assert_eq!(figures(Kind::Numbers, &long, 1982), (1982, 151));
        // The fewest numbers that save, at each width: the range of the
        // values needs the width, the rest are 1.
        let at = |w: usize| {
            (2..400)
                .find(|&n| {
                    let mut xs = vec![1.0; n];
                    xs[0] = 0.0;
                    xs[1] = 35f64.powi(w as i32) - 1.0;
                    plan(Kind::Numbers, &xs)
                        .is_ok_and(|p| p.width == w && p.cost() < 2 + 2 * n as u32)
                })
                .unwrap()
        };
        assert_eq!((at(1), at(2), at(3)), (8, 16, 23));
    }
}
