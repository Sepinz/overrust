//! Prices of the work classes, measured in game: cost model v2.
//!
//! A prices file is written by `verify/load/decode.py` from an in-game
//! session of the load harness. Nothing in the repository invents one:
//! without a file, no server load is estimated. The format is a small
//! subset of TOML:
//!
//! ```toml
//! version = 1
//! measured = "YYYY-MM-DD"
//! source = "free text"
//! noise = 1.23
//! [prices]
//! action = { price = 0.0, low = 0.0, high = 0.0 }
//! ```
//!
//! Keys of `[prices]` are class names ([`super::work::Class::name`]);
//! `price` is the `Server Load` per thousand occurrences a second, `low`
//! and `high` its 95% interval. A surcharge class is priced over its
//! generic class (see `work.rs`). Classes left out have no price.

pub mod fitted;
pub mod fitted_1213;
pub mod table;

use super::work::{CLASS_COUNT, Class, Work};
use std::fmt;

/// One class's price: load per 1000 occurrences a second, with its 95%
/// interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    pub price: f64,
    pub low: f64,
    pub high: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prices {
    pub version: u32,
    /// When the prices were measured (as written).
    pub measured: String,
    pub source: String,
    /// The harness's noise: the spread of the load between blocks.
    pub noise: f64,
    /// By class.
    pub prices: [Option<Price>; CLASS_COUNT],
}

/// A server load estimate, with its interval.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estimate {
    pub load: f64,
    pub low: f64,
    pub high: f64,
    /// Classes with work but no price: the estimate leaves them out.
    pub unpriced: Vec<Class>,
}

/// A malformed prices file, at a 1-based line and column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PricesError {
    pub line: u32,
    pub col: u32,
    pub message: String,
}

impl fmt::Display for PricesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.message)
    }
}

impl std::error::Error for PricesError {}

impl Prices {
    pub fn get(&self, c: Class) -> Option<Price> {
        self.prices[c as usize]
    }

    /// The load that work done over `seconds` adds: each class's rate (per
    /// second, in thousands) times its price, summed; the interval sums
    /// the lows and the highs (conservative: the errors are not assumed
    /// to cancel).
    pub fn estimate(&self, work: &Work, seconds: f64) -> Estimate {
        let mut e = Estimate::default();
        let secs = seconds.max(1e-9);
        for c in super::work::CLASSES {
            let n = work.get(c);
            if n == 0 {
                continue;
            }
            let Some(p) = self.get(c) else {
                e.unpriced.push(c);
                continue;
            };
            let k = n as f64 / secs / 1000.0;
            e.load += k * p.price;
            e.low += k * p.low;
            e.high += k * p.high;
        }
        e
    }

    /// Reads a prices file. A byte-order mark (Windows PowerShell writes
    /// one) is skipped, and `\r\n` and a lone `\r` end a line as `\n` does.
    pub fn parse(text: &str) -> Result<Prices, PricesError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let owned;
        let text = if text.contains('\r') {
            owned = text.replace("\r\n", "\n").replace('\r', "\n");
            owned.as_str()
        } else {
            text
        };
        let mut out = Prices {
            version: 0,
            measured: String::new(),
            source: String::new(),
            noise: 0.0,
            prices: [None; CLASS_COUNT],
        };
        let mut seen: Vec<String> = Vec::new();
        let mut in_prices = false;
        for (n, raw) in text.lines().enumerate() {
            let mut p = Line::new(raw, n as u32 + 1);
            p.ws();
            if p.at_end() {
                continue;
            }
            if p.peek() == Some('[') {
                let at = p.col();
                p.bump();
                p.ws();
                let name = p.key()?;
                p.ws();
                p.expect(']')?;
                p.finish()?;
                if name != "prices" {
                    return Err(p.err_at(at, format!("unknown table `[{name}]`")));
                }
                if in_prices || seen.iter().any(|s| s == "[prices]") {
                    return Err(p.err_at(at, "`[prices]` appears twice".into()));
                }
                seen.push("[prices]".into());
                in_prices = true;
                continue;
            }
            let at = p.col();
            let key = p.key()?;
            p.ws();
            p.expect('=')?;
            p.ws();
            let full = if in_prices {
                format!("prices.{key}")
            } else {
                key.clone()
            };
            if seen.contains(&full) {
                return Err(p.err_at(at, format!("duplicate key `{key}`")));
            }
            seen.push(full);
            if in_prices {
                let Some(class) = Class::parse(&key) else {
                    return Err(p.err_at(at, format!("unknown class `{key}`")));
                };
                out.prices[class as usize] = Some(p.price()?);
            } else {
                match key.as_str() {
                    "version" => {
                        let vat = p.col();
                        let v = p.number()?;
                        if v != 1.0 {
                            return Err(p.err_at(
                                vat,
                                format!("unsupported version {v}: this OverRust reads version 1"),
                            ));
                        }
                        out.version = 1;
                    }
                    "measured" => out.measured = p.string()?,
                    "source" => out.source = p.string()?,
                    "noise" => {
                        let vat = p.col();
                        out.noise = p.number()?;
                        if out.noise < 0.0 {
                            return Err(p.err_at(vat, "`noise` cannot be negative".into()));
                        }
                    }
                    _ => return Err(p.err_at(at, format!("unknown key `{key}`"))),
                }
            }
            p.finish()?;
        }
        let last = text.lines().count() as u32 + 1;
        for key in ["version", "measured", "source", "noise"] {
            if !seen.iter().any(|s| s == key) {
                return Err(PricesError {
                    line: last,
                    col: 1,
                    message: format!("missing `{key}`"),
                });
            }
        }
        Ok(out)
    }
}

/// A cursor on one line of a prices file.
struct Line {
    s: Vec<char>,
    i: usize,
    line: u32,
}

impl Line {
    fn new(s: &str, line: u32) -> Line {
        Line {
            s: s.trim_end_matches('\r').chars().collect(),
            i: 0,
            line,
        }
    }

    fn col(&self) -> u32 {
        self.i as u32 + 1
    }

    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn bump(&mut self) {
        self.i += 1;
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.bump();
        }
    }

    /// Only a comment is left.
    fn at_end(&self) -> bool {
        matches!(self.peek(), None | Some('#'))
    }

    fn err_at(&self, col: u32, message: String) -> PricesError {
        PricesError {
            line: self.line,
            col,
            message,
        }
    }

    fn err(&self, message: String) -> PricesError {
        self.err_at(self.col(), message)
    }

    fn expect(&mut self, c: char) -> Result<(), PricesError> {
        if self.peek() == Some(c) {
            self.bump();
            Ok(())
        } else {
            Err(self.err(format!("expected `{c}`")))
        }
    }

    fn finish(&mut self) -> Result<(), PricesError> {
        self.ws();
        if self.at_end() {
            Ok(())
        } else {
            Err(self.err("unexpected text after the value".into()))
        }
    }

    fn key(&mut self) -> Result<String, PricesError> {
        let start = self.i;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            self.bump();
        }
        if self.i == start {
            return Err(self.err("expected a key".into()));
        }
        Ok(self.s[start..self.i].iter().collect())
    }

    fn string(&mut self) -> Result<String, PricesError> {
        if self.peek() != Some('"') {
            return Err(self.err("expected a string in double quotes".into()));
        }
        let open = self.col();
        self.bump();
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err(self.err_at(open, "unterminated string".into())),
                Some('"') => {
                    self.bump();
                    return Ok(out);
                }
                Some('\\') => {
                    self.bump();
                    let c = match self.peek() {
                        Some('"') => '"',
                        Some('\\') => '\\',
                        Some('n') => '\n',
                        Some('t') => '\t',
                        _ => return Err(self.err("unknown escape in string".into())),
                    };
                    out.push(c);
                    self.bump();
                }
                Some(c) => {
                    out.push(c);
                    self.bump();
                }
            }
        }
    }

    /// A TOML integer or float (no `inf`, `nan` or `_` separators).
    fn number(&mut self) -> Result<f64, PricesError> {
        let at = self.col();
        let start = self.i;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
        {
            self.bump();
        }
        let t: String = self.s[start..self.i].iter().collect();
        let digits = t.trim_start_matches(['+', '-']);
        let ok = !digits.is_empty()
            && digits.starts_with(|c: char| c.is_ascii_digit())
            && !digits.ends_with('.');
        match t.parse::<f64>() {
            Ok(v) if ok && v.is_finite() => Ok(v),
            _ => Err(self.err_at(at, "expected a number".into())),
        }
    }

    /// `{ price = P, low = L, high = H }`.
    fn price(&mut self) -> Result<Price, PricesError> {
        let open = self.col();
        self.expect('{')?;
        let mut got: [Option<f64>; 3] = [None; 3];
        loop {
            self.ws();
            let at = self.col();
            let key = self.key()?;
            let k = match key.as_str() {
                "price" => 0,
                "low" => 1,
                "high" => 2,
                _ => return Err(self.err_at(at, format!("unknown key `{key}` in a price"))),
            };
            if got[k].is_some() {
                return Err(self.err_at(at, format!("duplicate key `{key}`")));
            }
            self.ws();
            self.expect('=')?;
            self.ws();
            got[k] = Some(self.number()?);
            self.ws();
            match self.peek() {
                Some(',') => self.bump(),
                Some('}') => {
                    self.bump();
                    break;
                }
                _ => return Err(self.err("expected `,` or `}`".into())),
            }
        }
        let [Some(price), Some(low), Some(high)] = got else {
            return Err(self.err_at(open, "a price needs `price`, `low` and `high`".into()));
        };
        if !(low <= price && price <= high) {
            return Err(self.err_at(open, "a price needs low <= price <= high".into()));
        }
        Ok(Price { price, low, high })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Invented numbers: a test fixture, not a measurement.
    const SYNTHETIC: &str = "\
# synthetic: invented for tests, not measured
version = 1
measured = \"2000-01-01\"
source = \"synthetic \\\"test\\\" fixture\"
noise = 1.5

[prices]
action = { price = 2.0, low = 1.0, high = 3 }
value = {price=0.5,low=-0.25,high=1e0}   # a comment
custom_string = { price = 10, low = 8, high = 12 }
";

    #[test]
    fn reads_a_prices_file() {
        let p = Prices::parse(SYNTHETIC).expect("parses");
        assert_eq!(p.version, 1);
        assert_eq!(p.measured, "2000-01-01");
        assert_eq!(p.source, "synthetic \"test\" fixture");
        assert_eq!(p.noise, 1.5);
        assert_eq!(
            p.get(Class::Action),
            Some(Price {
                price: 2.0,
                low: 1.0,
                high: 3.0
            })
        );
        assert_eq!(p.get(Class::Value).map(|v| v.low), Some(-0.25));
        assert_eq!(p.get(Class::Raycast), None);
    }

    #[test]
    fn a_byte_order_mark_and_any_line_ending_are_read() {
        let want = Prices::parse(SYNTHETIC).expect("parses");
        for text in [
            format!("\u{feff}{SYNTHETIC}"),
            SYNTHETIC.replace('\n', "\r\n"),
            SYNTHETIC.replace('\n', "\r"),
            format!("\u{feff}{}", SYNTHETIC.replace('\n', "\r\n")),
        ] {
            let p = Prices::parse(&text).expect("parses");
            assert_eq!(p.source, want.source);
            assert_eq!(p.get(Class::Action), want.get(Class::Action));
            assert_eq!(p.get(Class::CustomString), want.get(Class::CustomString));
        }
    }

    #[test]
    fn estimates_with_an_interval_and_names_unpriced_classes() {
        let p = Prices::parse(SYNTHETIC).unwrap();
        let mut w = Work::default();
        w.set(Class::Action, 2000); // 1000/s over 2 s
        w.set(Class::Value, 4000); // 2000/s
        w.set(Class::Raycast, 10);
        let e = p.estimate(&w, 2.0);
        assert!((e.load - (2.0 + 1.0)).abs() < 1e-9, "{e:?}");
        assert!((e.low - (1.0 - 0.5)).abs() < 1e-9, "{e:?}");
        assert!((e.high - (3.0 + 2.0)).abs() < 1e-9, "{e:?}");
        assert_eq!(e.unpriced, vec![Class::Raycast]);
    }

    #[test]
    fn malformed_files_say_where() {
        let head = "version = 1\nmeasured = \"x\"\nsource = \"y\"\nnoise = 1\n";
        let cases: &[(&str, u32, u32, &str)] = &[
            ("version = 2\n", 1, 11, "unsupported version"),
            ("versio = 1\n", 1, 1, "unknown key"),
            ("version = \"1\"\n", 1, 11, "expected a number"),
            (
                &format!("{head}[prices]\nraycasts = {{ price = 1, low = 0, high = 2 }}\n"),
                6,
                1,
                "unknown class `raycasts`",
            ),
            (
                &format!("{head}[prices]\naction = {{ price = 1, low = 2, high = 3 }}\n"),
                6,
                10,
                "low <= price <= high",
            ),
            (
                &format!("{head}[prices]\naction = {{ price = 1, low = 0 }}\n"),
                6,
                10,
                "needs `price`, `low` and `high`",
            ),
            (
                &format!("{head}[prices]\naction = {{ price = 1, low = 0, high = 2 \n"),
                6,
                41,
                "expected `,` or `}`",
            ),
            (
                &format!("{head}[prices]\naction = {{ price = 1., low = 0, high = 2 }}\n"),
                6,
                20,
                "expected a number",
            ),
            (
                &format!(
                    "{head}[prices]\naction = {{ price = 1, low = 0, high = 2 }}\naction = {{ price = 1, low = 0, high = 2 }}\n"
                ),
                7,
                1,
                "duplicate key",
            ),
            (&format!("{head}[cost]\n"), 5, 1, "unknown table"),
            (&format!("{head}noise = 2\n"), 5, 1, "duplicate key"),
            (
                "version = 1\nmeasured = \"x\nnoise = 1\n",
                2,
                12,
                "unterminated",
            ),
            ("version = 1\nnoise = -1\n", 2, 9, "cannot be negative"),
            ("version = 1 2\n", 1, 13, "unexpected text"),
            ("version = 1\n", 2, 1, "missing `measured`"),
        ];
        for (text, line, col, msg) in cases {
            let e = Prices::parse(text).expect_err(text);
            assert!(
                e.line == *line && e.col == *col && e.message.contains(msg),
                "{text:?}: got {e}, want {line}:{col}: {msg}"
            );
        }
    }

    #[test]
    fn every_class_can_be_priced() {
        let mut text =
            String::from("version = 1\nmeasured = \"x\"\nsource = \"y\"\nnoise = 0\n[prices]\n");
        for c in super::super::work::CLASSES {
            text.push_str(&format!(
                "{} = {{ price = 1, low = 0, high = 2 }}\n",
                c.name()
            ));
        }
        let p = Prices::parse(&text).unwrap();
        assert!(p.prices.iter().all(Option::is_some));
    }
}
