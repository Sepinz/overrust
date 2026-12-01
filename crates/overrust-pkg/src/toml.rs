//! A strict subset of TOML, enough for `overrust.toml` and `overrust.lock`.
//!
//! Supported: comments, `[table]`, `[a.b]`, `[[array.of.tables]]`, `key = value` with bare or
//! quoted keys, basic strings (`\" \\ \n \r \t \uXXXX`), literal strings, integers, booleans,
//! arrays and single-line inline tables. Floats, dates, multi-line strings and dotted keys are
//! rejected with a positioned error. Parsing never panics.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// A 1-based line and column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub line: u32,
    pub col: u32,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.message)
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Int(i64),
    Bool(bool),
    Array(Vec<Value>),
    Table(Table),
}

/// Keys in sorted order, each with the position of the key for diagnostics.
pub type Table = BTreeMap<String, (Value, Pos)>;

impl Value {
    /// The kind of value, for messages: "a string", "a table", ...
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Str(_) => "a string",
            Value::Int(_) => "an integer",
            Value::Bool(_) => "a boolean",
            Value::Array(_) => "an array",
            Value::Table(_) => "a table",
        }
    }
}

/// Maximum nesting of arrays and inline tables, so hostile input cannot overflow the stack.
const MAX_DEPTH: u32 = 32;

pub fn parse(text: &str) -> Result<Table, Error> {
    let mut p = Parser {
        s: text.chars().collect(),
        i: 0,
        line: 1,
        col: 1,
    };
    let mut root = Table::new();
    let mut st = State::default();
    let mut cur: Vec<String> = Vec::new();
    loop {
        p.skip_blank_lines();
        let Some(c) = p.peek() else { break };
        if c == '[' {
            cur = p.header(&mut root, &mut st)?;
        } else {
            let (key, pos) = p.key()?;
            p.ws();
            p.expect('=', "expected `=` after the key")?;
            p.ws();
            let value = p.value(0)?;
            let table = descend(&mut root, &cur, pos)?;
            if table.contains_key(&key) {
                return Err(p.err_at(pos, format!("duplicate key `{key}`")));
            }
            if matches!(value, Value::Table(_) | Value::Array(_)) {
                let mut path = cur.clone();
                path.push(key.clone());
                st.closed.insert(path);
            }
            table.insert(key, (value, pos));
        }
        p.end_of_line()?;
    }
    Ok(root)
}

/// Quote `s` as a TOML basic string.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Default)]
struct State {
    /// Tables defined by an explicit `[header]`.
    defined: BTreeSet<Vec<String>>,
    /// Arrays of tables created by `[[header]]`.
    aot: BTreeSet<Vec<String>>,
    /// Values assigned with `key = value` that are tables or arrays: they cannot be extended.
    closed: BTreeSet<Vec<String>>,
}

/// Walk to the table at `path`, creating missing tables; arrays of tables resolve to their
/// last element.
fn descend<'a>(mut t: &'a mut Table, path: &[String], pos: Pos) -> Result<&'a mut Table, Error> {
    for seg in path {
        let e = t
            .entry(seg.clone())
            .or_insert_with(|| (Value::Table(Table::new()), pos));
        let bad = |what: &str| Error {
            line: pos.line,
            col: pos.col,
            message: format!("`{seg}` is {what}, not a table"),
        };
        t = match &mut e.0 {
            Value::Table(x) => x,
            Value::Array(a) => match a.last_mut() {
                Some(Value::Table(x)) => x,
                _ => return Err(bad("an array")),
            },
            other => return Err(bad(other.kind())),
        };
    }
    Ok(t)
}

struct Parser {
    s: Vec<char>,
    i: usize,
    line: u32,
    col: u32,
}

impl Parser {
    fn pos(&self) -> Pos {
        Pos {
            line: self.line,
            col: self.col,
        }
    }
    fn err(&self, message: impl Into<String>) -> Error {
        self.err_at(self.pos(), message)
    }
    fn err_at(&self, p: Pos, message: impl Into<String>) -> Error {
        Error {
            line: p.line,
            col: p.col,
            message: message.into(),
        }
    }
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }
    fn peek_at(&self, n: usize) -> Option<char> {
        self.s.get(self.i + n).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }
    fn ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.bump();
        }
    }
    fn comment(&mut self) {
        if self.peek() == Some('#') {
            while !matches!(self.peek(), None | Some('\n')) {
                self.bump();
            }
        }
    }
    /// Skip whitespace, comments and newlines (between statements and inside arrays).
    fn skip_blank_lines(&mut self) {
        loop {
            self.ws();
            self.comment();
            if matches!(self.peek(), Some('\n' | '\r')) {
                self.bump();
            } else {
                return;
            }
        }
    }
    fn expect(&mut self, c: char, msg: &str) -> Result<(), Error> {
        if self.peek() == Some(c) {
            self.bump();
            Ok(())
        } else {
            Err(self.err(msg))
        }
    }
    fn end_of_line(&mut self) -> Result<(), Error> {
        self.ws();
        self.comment();
        match self.peek() {
            None | Some('\n') => Ok(()),
            Some('\r') if self.peek_at(1) == Some('\n') => Ok(()),
            Some(_) => Err(self.err("expected the end of the line here")),
        }
    }

    fn key(&mut self) -> Result<(String, Pos), Error> {
        self.key_part(false)
    }

    /// A key; `dotted_ok` is for table headers, where `.` separates the parts.
    fn key_part(&mut self, dotted_ok: bool) -> Result<(String, Pos), Error> {
        let pos = self.pos();
        match self.peek() {
            Some('"') => Ok((self.basic_string()?, pos)),
            Some('\'') => Ok((self.literal_string()?, pos)),
            Some(c) if is_bare(c) => {
                let mut k = String::new();
                while let Some(c) = self.peek().filter(|c| is_bare(*c)) {
                    k.push(c);
                    self.bump();
                }
                if !dotted_ok && self.peek() == Some('.') {
                    return Err(self.err(
                        "dotted keys are not supported; use a `[table]` or `{ inline = 1 }`",
                    ));
                }
                Ok((k, pos))
            }
            Some(c) => Err(self.err(format!("expected a key, found `{}`", c.escape_default()))),
            None => Err(self.err("expected a key, found the end of the file")),
        }
    }

    fn header(&mut self, root: &mut Table, st: &mut State) -> Result<Vec<String>, Error> {
        let start = self.pos();
        self.bump();
        let array = self.peek() == Some('[');
        if array {
            self.bump();
        }
        let mut path = Vec::new();
        loop {
            self.ws();
            path.push(self.key_part(true)?.0);
            if path.len() > MAX_DEPTH as usize {
                return Err(self.err_at(
                    start,
                    format!("a table name may have at most {MAX_DEPTH} parts"),
                ));
            }
            self.ws();
            if self.peek() == Some('.') {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(']', "expected `]` to close the table name")?;
        if array {
            self.expect(']', "expected `]]` to close the array-of-tables name")?;
        }
        if let Some(n) = (1..=path.len()).find(|n| st.closed.contains(&path[..*n])) {
            return Err(self.err_at(
                start,
                format!(
                    "`{}` was defined as a value and cannot be extended",
                    path[..n].join(".")
                ),
            ));
        }
        let (last, parents) = path.split_last().expect("path is non-empty");
        let parent = descend(root, parents, start)?;
        if array {
            let is_aot = st.aot.contains(&path);
            let entry = parent
                .entry(last.clone())
                .or_insert_with(|| (Value::Array(Vec::new()), start));
            match &mut entry.0 {
                Value::Array(a) if is_aot || a.is_empty() => a.push(Value::Table(Table::new())),
                _ => {
                    return Err(self.err_at(
                        start,
                        format!("`{last}` is already defined and is not an array of tables"),
                    ));
                }
            }
            st.aot.insert(path.clone());
            // A new element starts fresh: forget the sub-tables of the previous one.
            st.defined
                .retain(|d| !(d.len() > path.len() && d.starts_with(&path)));
            st.closed
                .retain(|d| !(d.len() > path.len() && d.starts_with(&path)));
        } else {
            if !st.defined.insert(path.clone()) {
                return Err(self.err_at(start, format!("duplicate table `[{}]`", path.join("."))));
            }
            descend(root, &path, start)?;
        }
        Ok(path)
    }

    fn value(&mut self, depth: u32) -> Result<Value, Error> {
        if depth > MAX_DEPTH {
            return Err(self.err("values are nested too deeply"));
        }
        match self.peek() {
            Some('"') => {
                if self.peek_at(1) == Some('"') && self.peek_at(2) == Some('"') {
                    return Err(
                        self.err("multi-line strings are not supported; use a single-line string")
                    );
                }
                Ok(Value::Str(self.basic_string()?))
            }
            Some('\'') => {
                if self.peek_at(1) == Some('\'') && self.peek_at(2) == Some('\'') {
                    return Err(
                        self.err("multi-line strings are not supported; use a single-line string")
                    );
                }
                Ok(Value::Str(self.literal_string()?))
            }
            Some('[') => self.array(depth),
            Some('{') => self.inline_table(depth),
            Some(c) if c.is_ascii_digit() || c == '+' || c == '-' => self.number(),
            Some(c) if c.is_ascii_alphabetic() => {
                let pos = self.pos();
                let mut w = String::new();
                while let Some(c) = self
                    .peek()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                {
                    w.push(c);
                    self.bump();
                }
                match w.as_str() {
                    "true" => Ok(Value::Bool(true)),
                    "false" => Ok(Value::Bool(false)),
                    "inf" | "nan" => Err(self.err_at(pos, "floats are not supported")),
                    _ => Err(self.err_at(pos, format!("unexpected `{w}`; strings need quotes"))),
                }
            }
            Some(c) => Err(self.err(format!("expected a value, found `{}`", c.escape_default()))),
            None => Err(self.err("expected a value, found the end of the file")),
        }
    }

    fn number(&mut self) -> Result<Value, Error> {
        let pos = self.pos();
        let mut t = String::new();
        if let Some(c) = self.peek().filter(|c| *c == '+' || *c == '-') {
            t.push(c);
            self.bump();
        }
        while let Some(c) = self.peek().filter(char::is_ascii_digit) {
            t.push(c);
            self.bump();
        }
        if matches!(
            self.peek(),
            Some('.' | 'e' | 'E' | '-' | ':' | '_' | 'x' | 'o' | 'b')
        ) {
            return Err(self.err_at(
                pos,
                "floats, dates and non-decimal integers are not supported",
            ));
        }
        t.parse::<i64>().map(Value::Int).map_err(|_| {
            self.err_at(
                pos,
                format!("`{t}` is not a valid integer (64-bit, decimal)"),
            )
        })
    }

    fn basic_string(&mut self) -> Result<String, Error> {
        let start = self.pos();
        self.bump();
        let mut out = String::new();
        loop {
            match self.bump() {
                None | Some('\n') => return Err(self.err_at(start, "unterminated string")),
                Some('"') => return Ok(out),
                Some('\\') => {
                    let at = self.pos();
                    match self.bump() {
                        Some('"') => out.push('"'),
                        Some('\\') => out.push('\\'),
                        Some('n') => out.push('\n'),
                        Some('r') => out.push('\r'),
                        Some('t') => out.push('\t'),
                        Some('u') => {
                            let mut n = 0u32;
                            for _ in 0..4 {
                                let d = self.bump().and_then(|c| c.to_digit(16));
                                n = n * 16
                                    + d.ok_or_else(|| {
                                        self.err_at(at, "`\\u` needs four hex digits")
                                    })?;
                            }
                            out.push(char::from_u32(n).ok_or_else(|| {
                                self.err_at(at, "`\\u` is not a valid character")
                            })?);
                        }
                        _ => {
                            return Err(self.err_at(
                                at,
                                "unknown escape; use \\\" \\\\ \\n \\r \\t or \\uXXXX",
                            ));
                        }
                    }
                }
                Some(c) if c.is_control() && c != '\t' => {
                    return Err(self.err_at(start, "control characters in strings must be escaped"));
                }
                Some(c) => out.push(c),
            }
        }
    }

    fn literal_string(&mut self) -> Result<String, Error> {
        let start = self.pos();
        self.bump();
        let mut out = String::new();
        loop {
            match self.bump() {
                None | Some('\n') => return Err(self.err_at(start, "unterminated string")),
                Some('\'') => return Ok(out),
                Some(c) => out.push(c),
            }
        }
    }

    fn array(&mut self, depth: u32) -> Result<Value, Error> {
        self.bump();
        let mut items = Vec::new();
        loop {
            self.skip_blank_lines();
            if self.peek() == Some(']') {
                self.bump();
                return Ok(Value::Array(items));
            }
            items.push(self.value(depth + 1)?);
            self.skip_blank_lines();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(']') => {}
                _ => return Err(self.err("expected `,` or `]` in the array")),
            }
        }
    }

    fn inline_table(&mut self, depth: u32) -> Result<Value, Error> {
        self.bump();
        let mut t = Table::new();
        self.ws();
        if self.peek() == Some('}') {
            self.bump();
            return Ok(Value::Table(t));
        }
        loop {
            self.ws();
            if matches!(self.peek(), Some('\n' | '\r')) {
                return Err(self.err("inline tables must stay on one line"));
            }
            let (k, pos) = self.key()?;
            self.ws();
            self.expect('=', "expected `=` after the key")?;
            self.ws();
            let v = self.value(depth + 1)?;
            if t.insert(k.clone(), (v, pos)).is_some() {
                return Err(self.err_at(pos, format!("duplicate key `{k}`")));
            }
            self.ws();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some('}') => {
                    self.bump();
                    return Ok(Value::Table(t));
                }
                _ => return Err(self.err("expected `,` or `}` (inline tables stay on one line)")),
            }
        }
    }
}

fn is_bare(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(text: &str) -> Table {
        parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
    }
    fn fail(text: &str) -> Error {
        parse(text).expect_err(text)
    }
    fn get<'a>(t: &'a Table, k: &str) -> &'a Value {
        &t[k].0
    }

    #[test]
    fn deep_table_names_are_refused() {
        let deep = format!("[{}]\n", vec!["a"; 100_000].join("."));
        let e = parse(&deep).unwrap_err();
        assert!(e.to_string().contains("at most"), "{e}");
        let fine = format!("[{}]\nx = 1\n", vec!["a"; 32].join("."));
        parse(&fine).unwrap();
    }

    #[test]
    fn scalars_and_comments() {
        let t = ok(
            "# top\na = \"x\\n\\u0041\\\"\" # c\nb = 'lit\\n'\nc = -42\nd = true\n\"q k\" = false\n",
        );
        assert_eq!(get(&t, "a"), &Value::Str("x\nA\"".into()));
        assert_eq!(get(&t, "b"), &Value::Str("lit\\n".into()));
        assert_eq!(get(&t, "c"), &Value::Int(-42));
        assert_eq!(get(&t, "d"), &Value::Bool(true));
        assert_eq!(get(&t, "q k"), &Value::Bool(false));
        assert_eq!(t["c"].1, Pos { line: 4, col: 1 });
    }

    #[test]
    fn tables_arrays_inline() {
        let t = ok(
            "[a.b]\nx = [1,\n 2, # two\n]\n[a]\ny = { p = 1, q = \"s\" }\n[[p]]\nn = 1\n[[p]]\nn = 2\n[p.sub]\nz = 1\r\n",
        );
        let Value::Table(a) = get(&t, "a") else {
            panic!()
        };
        let Value::Table(b) = get(a, "b") else {
            panic!()
        };
        assert_eq!(
            get(b, "x"),
            &Value::Array(vec![Value::Int(1), Value::Int(2)])
        );
        let Value::Table(y) = get(a, "y") else {
            panic!()
        };
        assert_eq!(get(y, "q"), &Value::Str("s".into()));
        let Value::Array(p) = get(&t, "p") else {
            panic!()
        };
        assert_eq!(p.len(), 2);
        let Value::Table(p1) = &p[1] else { panic!() };
        assert!(p1.contains_key("sub") && p1.contains_key("n"));
        let Value::Table(p0) = &p[0] else { panic!() };
        assert!(!p0.contains_key("sub"));
    }

    #[test]
    fn errors_have_positions() {
        let e = fail("a = 1\nb = 1.5\n");
        assert_eq!((e.line, e.col), (2, 5));
        assert!(e.message.contains("floats"));
        let e = fail("a = 1\na = 2\n");
        assert_eq!((e.line, e.col), (2, 1));
        assert!(e.message.contains("duplicate key `a`"));
        let e = fail("[t]\n[t]\n");
        assert!(e.message.contains("duplicate table"));
        assert_eq!(
            fail("a = \"\"\"x\"\"\"\n").message,
            "multi-line strings are not supported; use a single-line string"
        );
        assert!(fail("a = 1979-05-27\n").message.contains("dates"));
        assert!(fail("a = \"abc\n").message.contains("unterminated"));
        assert!(fail("a = b\n").message.contains("quotes"));
        assert!(fail("a.b = 1\n").message.contains("dotted"));
        assert!(fail("a = 1 b\n").message.contains("end of the line"));
        assert!(
            fail("a = 99999999999999999999\n")
                .message
                .contains("integer")
        );
        assert!(
            fail("a = { x = 1,\n y = 2 }\n")
                .message
                .contains("one line")
        );
        assert!(fail("a = { x = 1, }\n").message.contains("expected a key"));
    }

    #[test]
    fn cannot_extend_values_or_mix_kinds() {
        assert!(parse("a = { x = 1 }\n[a.y]\n").is_err());
        assert!(parse("a = [1]\n[[a]]\n").is_err());
        assert!(parse("a = 1\n[a]\n").is_err());
        assert!(parse("[a]\nx = 1\n[a.x]\n").is_err());
    }

    #[test]
    fn deep_nesting_is_rejected_not_overflowed() {
        let s = format!("a = {}{}\n", "[".repeat(5000), "]".repeat(5000));
        assert!(fail(&s).message.contains("nested too deeply"));
    }

    #[test]
    fn quote_round_trips() {
        let s = "a\"b\\c\nd\te\u{1}f é";
        let t = ok(&format!("k = {}\n", quote(s)));
        assert_eq!(get(&t, "k"), &Value::Str(s.into()));
    }

    #[test]
    fn never_panics_on_garbage_or_truncation() {
        let valid = "# c\n[package]\nname = \"koth\"\n[dependencies]\nkit = { git = \"https://h/x\", version = \"1.2\" }\n[[p]]\na = [1, 'x',\n true]\n";
        for n in 0..=valid.len() {
            if valid.is_char_boundary(n) {
                let _ = parse(&valid[..n]);
            }
        }
        // xorshift bytes, plus single-byte mutations of the valid file
        let mut x = 0x9E3779B97F4A7C15u64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..2000 {
            let len = (next() % 64) as usize;
            let bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            let _ = parse(&String::from_utf8_lossy(&bytes));
        }
        for _ in 0..2000 {
            let mut b = valid.as_bytes().to_vec();
            let i = (next() as usize) % b.len();
            b[i] = b"[]{}=\"'#,.\n\\ x1-"[(next() % 16) as usize];
            let _ = parse(&String::from_utf8_lossy(&b));
        }
    }
}
