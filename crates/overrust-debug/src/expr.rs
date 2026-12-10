//! The debugger's expressions: watch expressions, breakpoint conditions,
//! hover and the debug console.
//!
//! An expression reads variables by path (`score`, `zone.radius`,
//! `items[2]`, `players[1].hp`), compares and combines them:
//!
//! ```text
//! expr    = or
//! or      = and ("||" and)*
//! and     = cmp ("&&" cmp)*
//! cmp     = sum (("==" | "!=" | "<" | "<=" | ">" | ">=") sum)?
//! sum     = product (("+" | "-") product)*
//! product = unary (("*" | "/" | "%") unary)*
//! unary   = ("!" | "-") unary | postfix
//! postfix = primary ("." name | "[" expr "]")*
//! primary = number | string | "true" | "false" | "null" | name | "(" expr ")"
//! ```
//!
//! Paths are resolved by the caller ([`Resolve`]), which knows the frame's
//! locals and the program's variables. Arbitrary Workshop expressions are
//! not supported: lowering one can emit actions, and the debugger never
//! runs actions the program did not.

use overrust_workshop::sim::Value;

/// One step of a variable path.
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Name(String),
    Index(f64),
}

/// Resolves the variable a path starts with, consuming as many segments
/// as it understands (a struct's fields, `players[k]`), and returns the
/// value and how many segments it used. Indexes left over are applied to
/// the value as array indexes.
pub trait Resolve {
    fn resolve(&mut self, path: &[Seg]) -> Result<(Value, usize), String>;
}

pub fn eval(text: &str, r: &mut dyn Resolve) -> Result<Value, String> {
    let toks = lex(text)?;
    let mut p = Parser {
        toks,
        i: 0,
        r,
        depth: 0,
    };
    let v = p.or()?;
    if p.i != p.toks.len() {
        return Err(format!("unexpected `{}`", p.toks[p.i].text()));
    }
    Ok(v)
}

/// The variable path an expression is, if it is one (`zone.radius`):
/// what a watch on it watches.
pub fn path_of(text: &str) -> Option<Vec<Seg>> {
    let toks = lex(text).ok()?;
    let mut out = Vec::new();
    let mut i = 0;
    let Some(Tok::Name(n)) = toks.first() else {
        return None;
    };
    out.push(Seg::Name(n.clone()));
    i += 1;
    while i < toks.len() {
        match (&toks[i], toks.get(i + 1), toks.get(i + 2)) {
            (Tok::Punct("."), Some(Tok::Name(n)), _) => {
                out.push(Seg::Name(n.clone()));
                i += 2;
            }
            (Tok::Punct("["), Some(Tok::Num(k)), Some(Tok::Punct("]"))) => {
                out.push(Seg::Index(*k));
                i += 3;
            }
            _ => return None,
        }
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Name(String),
    Punct(&'static str),
}

impl Tok {
    fn text(&self) -> String {
        match self {
            Tok::Num(n) => n.to_string(),
            Tok::Str(s) => format!("\"{s}\""),
            Tok::Name(n) => n.clone(),
            Tok::Punct(p) => (*p).to_string(),
        }
    }
}

const PUNCT: [&str; 20] = [
    "==", "!=", "<=", ">=", "&&", "||", "<", ">", "+", "-", "*", "/", "%", "!", "(", ")", "[", "]",
    ".", ",",
];

fn lex(text: &str) -> Result<Vec<Tok>, String> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b'_') {
                i += 1;
            }
            let s: String = text[start..i].chars().filter(|&c| c != '_').collect();
            out.push(Tok::Num(
                s.parse().map_err(|_| format!("bad number `{s}`"))?,
            ));
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok::Name(text[start..i].to_string()));
        } else if c == b'"' {
            let mut s = String::new();
            i += 1;
            loop {
                match b.get(i) {
                    None => return Err("unterminated string".into()),
                    Some(b'"') => break,
                    Some(b'\\') if i + 1 < b.len() => {
                        // The escaped character may be several bytes.
                        let ch = text[i + 1..].chars().next().unwrap_or(' ');
                        s.push(ch);
                        i += 1 + ch.len_utf8();
                    }
                    Some(_) => {
                        let ch = text[i..].chars().next().unwrap_or(' ');
                        s.push(ch);
                        i += ch.len_utf8();
                    }
                }
            }
            i += 1;
            out.push(Tok::Str(s));
        } else if let Some(p) = PUNCT.iter().find(|p| text[i..].starts_with(**p)) {
            out.push(Tok::Punct(p));
            i += p.len();
        } else {
            let ch = text[i..].chars().next().unwrap_or(' ');
            return Err(format!("unexpected `{ch}`"));
        }
    }
    Ok(out)
}

struct Parser<'r> {
    toks: Vec<Tok>,
    i: usize,
    r: &'r mut dyn Resolve,
    /// Nesting of the unary operator being parsed (every nested
    /// expression goes through it): bounded, so no input overflows the
    /// stack.
    depth: u32,
}

/// Deepest nesting an expression may have.
const MAX_DEPTH: u32 = 100;

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i)
    }

    fn eat(&mut self, p: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Punct(q)) if *q == p) {
            self.i += 1;
            return true;
        }
        false
    }

    fn or(&mut self) -> Result<Value, String> {
        let mut v = self.and()?;
        while self.eat("||") {
            let w = self.and()?;
            v = Value::Bool(v.truthy() || w.truthy());
        }
        Ok(v)
    }

    fn and(&mut self) -> Result<Value, String> {
        let mut v = self.cmp()?;
        while self.eat("&&") {
            let w = self.cmp()?;
            v = Value::Bool(v.truthy() && w.truthy());
        }
        Ok(v)
    }

    fn cmp(&mut self) -> Result<Value, String> {
        let v = self.sum()?;
        for op in ["==", "!=", "<=", ">=", "<", ">"] {
            if self.eat(op) {
                let w = self.sum()?;
                let r = match op {
                    "==" => equal(&v, &w),
                    "!=" => !equal(&v, &w),
                    "<" => v.to_num() < w.to_num(),
                    "<=" => v.to_num() <= w.to_num(),
                    ">" => v.to_num() > w.to_num(),
                    _ => v.to_num() >= w.to_num(),
                };
                return Ok(Value::Bool(r));
            }
        }
        Ok(v)
    }

    fn sum(&mut self) -> Result<Value, String> {
        let mut v = self.product()?;
        loop {
            if self.eat("+") {
                let w = self.product()?;
                v = match (&v, &w) {
                    (Value::Str(a), Value::Str(b)) => Value::Str(format!("{a}{b}").into()),
                    _ => Value::Num(v.to_num() + w.to_num()),
                };
            } else if self.eat("-") {
                let w = self.product()?;
                v = Value::Num(v.to_num() - w.to_num());
            } else {
                return Ok(v);
            }
        }
    }

    fn product(&mut self) -> Result<Value, String> {
        let mut v = self.unary()?;
        loop {
            let op = ["*", "/", "%"].into_iter().find(|op| self.eat(op));
            let Some(op) = op else { return Ok(v) };
            let (a, b) = (v.to_num(), self.unary()?.to_num());
            // The Workshop's division and modulo by zero are 0.
            v = Value::Num(match op {
                "*" => a * b,
                _ if b == 0.0 => 0.0,
                "/" => a / b,
                _ => a % b,
            });
        }
    }

    fn unary(&mut self) -> Result<Value, String> {
        self.depth += 1;
        let v = if self.depth > MAX_DEPTH {
            Err("the expression is nested too deeply".to_string())
        } else {
            self.unary_inner()
        };
        self.depth -= 1;
        v
    }

    fn unary_inner(&mut self) -> Result<Value, String> {
        if self.eat("!") {
            return Ok(Value::Bool(!self.unary()?.truthy()));
        }
        if self.eat("-") {
            return Ok(Value::Num(-self.unary()?.to_num()));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Value, String> {
        let first = match self.peek().cloned() {
            Some(Tok::Name(n)) if !matches!(n.as_str(), "true" | "false" | "null") => {
                self.i += 1;
                n
            }
            _ => {
                let v = self.primary()?;
                return self.indexes(v);
            }
        };
        let mut path = vec![Seg::Name(first)];
        loop {
            if self.eat(".") {
                match self.peek().cloned() {
                    Some(Tok::Name(n)) => {
                        self.i += 1;
                        path.push(Seg::Name(n));
                    }
                    _ => return Err("expected a field name after `.`".into()),
                }
            } else if self.eat("[") {
                let k = self.or()?.to_num();
                if !self.eat("]") {
                    return Err("expected `]`".into());
                }
                path.push(Seg::Index(k));
            } else {
                break;
            }
        }
        let (v, used) = self.r.resolve(&path)?;
        let mut v = v;
        for seg in &path[used..] {
            match seg {
                Seg::Index(k) => v = index(&v, *k),
                Seg::Name(n) => return Err(format!("`{n}` is not a field here")),
            }
        }
        Ok(v)
    }

    fn indexes(&mut self, mut v: Value) -> Result<Value, String> {
        while self.eat("[") {
            let k = self.or()?.to_num();
            if !self.eat("]") {
                return Err("expected `]`".into());
            }
            v = index(&v, k);
        }
        Ok(v)
    }

    fn primary(&mut self) -> Result<Value, String> {
        let t = self.peek().cloned().ok_or("expected a value")?;
        self.i += 1;
        Ok(match t {
            Tok::Num(n) => Value::Num(n),
            Tok::Str(s) => Value::Str(s.into()),
            Tok::Name(n) if n == "true" => Value::Bool(true),
            Tok::Name(n) if n == "false" => Value::Bool(false),
            Tok::Name(_) => Value::Null,
            Tok::Punct("(") => {
                let v = self.or()?;
                if !self.eat(")") {
                    return Err("expected `)`".into());
                }
                v
            }
            t => return Err(format!("unexpected `{}`", t.text())),
        })
    }
}

/// An array's element; out of range: null, as the Workshop's `Value In
/// Array` gives 0. A value that is not an array is indexed as the
/// simulator does (`array.index-non-array`, arrays.ow R6): 0 and null as
/// the empty array, any other value as an array of itself, so `7[0]` is 7.
pub fn index(v: &Value, k: f64) -> Value {
    if k < 0.0 {
        return Value::Null;
    }
    v.items().get(k as usize).cloned().unwrap_or(Value::Null)
}

fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (
            Value::Num(_) | Value::Bool(_) | Value::Null,
            Value::Num(_) | Value::Bool(_) | Value::Null,
        ) => a.to_num() == b.to_num(),
        _ => a.same(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Vars;
    impl Resolve for Vars {
        fn resolve(&mut self, path: &[Seg]) -> Result<(Value, usize), String> {
            match &path[0] {
                Seg::Name(n) if n == "x" => Ok((Value::Num(3.0), 1)),
                Seg::Name(n) if n == "a" => {
                    Ok((Value::array(vec![Value::Num(10.0), Value::Num(20.0)]), 1))
                }
                Seg::Name(n) if n == "zone" => match path.get(1) {
                    Some(Seg::Name(f)) if f == "radius" => Ok((Value::Num(7.0), 2)),
                    _ => Err("zone has fields".into()),
                },
                Seg::Name(n) => Err(format!("no variable `{n}`")),
                Seg::Index(_) => unreachable!(),
            }
        }
    }

    fn ev(s: &str) -> Result<String, String> {
        eval(s, &mut Vars).map(|v| v.to_string())
    }

    #[test]
    fn paths_comparisons_and_arithmetic() {
        assert_eq!(ev("x").unwrap(), "3");
        assert_eq!(ev("x * 2 + 1").unwrap(), "7");
        assert_eq!(ev("a[1]").unwrap(), "20");
        assert_eq!(ev("a[x - 2]").unwrap(), "20");
        assert_eq!(ev("a[5]").unwrap(), Value::Null.to_string());
        // As the game (arrays.ow R6) and the simulator: a value that is
        // not an array is an array of itself, 0 the empty array.
        assert_eq!(ev("x[0]").unwrap(), "3");
        assert_eq!(ev("x[1]").unwrap(), Value::Null.to_string());
        assert_eq!(ev("(x - 3)[0]").unwrap(), Value::Null.to_string());
        assert_eq!(ev("a[-1]").unwrap(), Value::Null.to_string());
        assert_eq!(ev("zone.radius > 5 && x == 3").unwrap(), "True");
        assert_eq!(ev("!(x != 3) || false").unwrap(), "True");
        assert_eq!(ev("x / 0").unwrap(), "0");
        assert_eq!(ev("\"a\" + \"b\"").unwrap(), "ab");
        assert_eq!(ev("-x").unwrap(), "-3");
    }

    #[test]
    fn errors_name_what_is_wrong() {
        assert!(ev("y").unwrap_err().contains("`y`"));
        assert!(ev("x +").is_err());
        assert!(ev("(x").unwrap_err().contains(")"));
        assert!(ev("x.y").unwrap_err().contains("`y`"));
        assert!(ev("x $").unwrap_err().contains("$"));
        assert!(ev("\"open").is_err());
        // Escapes of characters of several bytes, and deep nesting: errors
        // or values, never a panic or a stack overflow.
        assert!(ev("\"\\\u{e9}\" == \"\u{e9}\"").is_ok());
        assert!(ev("\"a\\\u{1f600}b\"").is_ok());
        let deep = format!("{}1{}", "(".repeat(100_000), ")".repeat(100_000));
        assert!(ev(&deep).unwrap_err().contains("nested"));
        assert!(ev(&"!".repeat(100_000)).unwrap_err().contains("nested"));
    }

    #[test]
    fn a_plain_path_is_a_path() {
        assert_eq!(
            path_of("zone.radius"),
            Some(vec![Seg::Name("zone".into()), Seg::Name("radius".into())])
        );
        assert_eq!(
            path_of("a[2]"),
            Some(vec![Seg::Name("a".into()), Seg::Index(2.0)])
        );
        assert_eq!(path_of("x + 1"), None);
        assert_eq!(path_of("a[i]"), None);
    }
}
