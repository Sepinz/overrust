//! The OverPy lexer: Python-style tokens with indentation.
//!
//! Lines are grouped as in Python: a newline inside brackets or after a
//! backslash does not end the line; the indentation of each line that
//! ends one opens (`Indent`) or closes (`Dedent`) blocks; a tab counts as
//! four spaces. Comments are `#` to the end of the line and `/* ... */`.
//! A line starting with `#!` is a directive, kept whole (with its
//! backslash-continued lines) for the preprocessor.
//!
//! The lexer never fails: what it cannot read becomes an error diagnostic
//! and is skipped, so that half-written code still gives a token stream.

use overrust_syntax::{Diagnostic, Diagnostics, Span};

/// The string entities (`\&name;`) OverRust knows, and their characters
/// as OverPy 9.7 writes them (observed: `zero_width_space` is the soft
/// hyphen, as `\z` is).
const ENTITIES: [(&str, char); 3] = [
    ("black_square", '\u{25a0}'),
    ("fullwidth_space", '\u{3000}'),
    ("zero_width_space", '\u{ad}'),
];

fn string_entity(name: &str) -> Option<char> {
    ENTITIES.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
}

/// The `{...}` fields of an f-string's raw text, as byte ranges of their
/// contents (`{{` and `}}` are escapes, not fields).
pub fn fstring_fields(raw: &str) -> Vec<(usize, usize)> {
    let b = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'{' | b'}' if b.get(i + 1) == Some(&b[i]) => i += 2,
            b'{' => {
                let start = i + 1;
                let mut depth = 1;
                let mut j = start;
                while j < b.len() {
                    match b[j] {
                        b'{' | b'(' | b'[' => depth += 1,
                        b'}' | b')' | b']' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                out.push((start, j.min(b.len())));
                i = j + 1;
            }
            _ => i += 1,
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum K {
    Name(Box<str>),
    Num(f64),
    /// A string literal: its prefix letters (`l`, `f`, ...) and its text
    /// with escapes decoded; `raw` keeps the text as written (f-strings
    /// parse their `{...}` parts from it) and `raw_lo` where it starts.
    Str {
        prefix: Box<str>,
        text: Box<str>,
        raw: Box<str>,
        raw_lo: u32,
        /// An f-string's `{...}` fields as tokens, with defines expanded
        /// (set by the preprocessor; `None` until then).
        fields: Option<Box<[Vec<Tok>]>>,
    },
    Op(&'static str),
    Newline,
    Indent,
    Dedent,
    /// `#!name rest`: `rest` is the rest of the line, continued lines
    /// joined with `\n`, and `rest_lo` where it starts.
    Directive {
        name: Box<str>,
        rest: Box<str>,
        rest_lo: u32,
        /// Between a block's header and its first line, and indented more
        /// than the header: a line of that block.
        inner: bool,
    },
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tok {
    pub k: K,
    pub span: Span,
}

const OPS: &[&str] = &[
    "**=", "**", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "->", "+", "-", "*", "/",
    "%", "<", ">", "=", "(", ")", "[", "]", "{", "}", ",", ":", ".", "@", ";", "~", "&", "|", "^",
    "?", "!",
];

/// How a text is read: a whole file (indentation is significant), or the
/// body of a `#!define` (no indentation; a continued line ends a
/// statement, so that a multi-line body expands into several).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    File,
    Define,
}

pub struct Lexer<'a> {
    src: &'a str,
    b: &'a [u8],
    pos: usize,
    base: u32,
    mode: Mode,
    depth: u32,
    /// Indentation of the lines that opened the enclosing blocks. As in
    /// OverPy, a block is every following line indented more than its
    /// header; lines in it need not line up.
    indents: Vec<usize>,
    /// Indentation of the last line with code.
    width: usize,
    /// Added to the indentation of every line after the first (see
    /// [`lex_pasted`]).
    extra: usize,
    /// What `after_header` found for the directive lines read since the
    /// last line with code, so that each does not look past all the others.
    header: Option<bool>,
    at_line_start: bool,
    pub out: Vec<Tok>,
    diags: &'a mut Diagnostics,
}

pub fn lex(src: &str, base: u32, mode: Mode, diags: &mut Diagnostics) -> Vec<Tok> {
    lex_from(src, base, mode, 0, 0, diags)
}

/// Lexes `src` as file text pasted into a line indented `width`, inside
/// `depth` brackets (a `__script__` macro's result): its first line goes
/// on where it is pasted, each later line is indented `width` more than
/// written, and the blocks it opens are closed at its end.
pub fn lex_pasted(
    src: &str,
    base: u32,
    width: usize,
    depth: u32,
    diags: &mut Diagnostics,
) -> Vec<Tok> {
    lex_from(src, base, Mode::File, width + 1, depth, diags)
}

/// `pasted` is 0 for a whole text, else 1 + the width it is pasted at.
fn lex_from(
    src: &str,
    base: u32,
    mode: Mode,
    pasted: usize,
    depth: u32,
    diags: &mut Diagnostics,
) -> Vec<Tok> {
    // A lone `\r` (classic Mac line ends) ends a line, as in Python: it
    // becomes `\n`, one byte for one, so every span stays where it was.
    let owned;
    let src = if has_lone_cr(src.as_bytes()) {
        let mut b = src.as_bytes().to_vec();
        for i in 0..b.len() {
            if b[i] == b'\r' && b.get(i + 1) != Some(&b'\n') {
                b[i] = b'\n';
            }
        }
        owned = String::from_utf8(b).expect("ASCII replaced by ASCII");
        owned.as_str()
    } else {
        src
    };
    // A byte order mark starting a file is not text.
    let start = if mode == Mode::File && pasted == 0 && src.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let mut lx = Lexer {
        src,
        b: src.as_bytes(),
        pos: start,
        base,
        mode,
        depth,
        indents: Vec::new(),
        header: None,
        width: pasted.saturating_sub(1),
        extra: pasted.saturating_sub(1),
        at_line_start: mode == Mode::File && pasted == 0,
        out: Vec::new(),
        diags,
    };
    // A pasted text starts mid-line, so its first lines are not seen
    // starting: directive lines leading it are read here.
    if pasted > 0 {
        lx.bracketed_directives();
    }
    lx.run();
    lx.out
}

fn has_lone_cr(b: &[u8]) -> bool {
    b.iter()
        .enumerate()
        .any(|(i, &c)| c == b'\r' && b.get(i + 1) != Some(&b'\n'))
}

impl Lexer<'_> {
    fn span(&self, lo: usize, hi: usize) -> Span {
        Span::new(self.base + lo as u32, self.base + hi as u32)
    }

    /// Whether the last token ends an operand, so a `.` after it is a
    /// member access.
    fn after_operand(&self) -> bool {
        matches!(
            self.out.last().map(|t| &t.k),
            Some(K::Name(_) | K::Num(_) | K::Str { .. } | K::Op(")" | "]"))
        )
    }

    fn push(&mut self, k: K, lo: usize, hi: usize) {
        let span = self.span(lo, hi);
        self.out.push(Tok { k, span });
    }

    /// Whether the `\` at the cursor ends the line (spaces may follow).
    fn continuation(&self) -> bool {
        let mut k = 1;
        while matches!(self.peek(k), b' ' | b'\t' | b'\r') {
            k += 1;
        }
        matches!(self.peek(k), b'\n' | 0)
    }

    fn peek(&self, k: usize) -> u8 {
        self.b.get(self.pos + k).copied().unwrap_or(0)
    }

    fn error(&mut self, lo: usize, hi: usize, msg: impl Into<String>) {
        let sp = self.span(lo, hi.max(lo + 1).min(self.b.len().max(lo)));
        self.diags.push(Diagnostic::error("E0900", msg, sp));
    }

    fn newline(&mut self, at: usize) {
        if !matches!(
            self.out.last().map(|t| &t.k),
            None | Some(K::Newline | K::Indent | K::Dedent | K::Directive { .. })
        ) {
            self.push(K::Newline, at, at);
        }
    }

    fn run(&mut self) {
        while self.pos < self.b.len() {
            if self.at_line_start {
                self.at_line_start = false;
                if self.line_start() {
                    continue;
                }
            }
            let c = self.peek(0);
            match c {
                b' ' | b'\t' | b'\r' | 0x0c => self.pos += 1,
                b'\n' => {
                    let at = self.pos;
                    self.pos += 1;
                    // In a define body, lines end only where continued.
                    if self.depth == 0 && self.mode == Mode::File {
                        self.newline(at);
                        self.at_line_start = true;
                    } else if self.mode == Mode::File {
                        self.bracketed_directives();
                    }
                }
                // A line continuation (trailing spaces allowed, as in OverPy).
                b'\\' if self.continuation() => {
                    let at = self.pos;
                    self.pos += 1;
                    while matches!(self.peek(0), b' ' | b'\t' | b'\r') {
                        self.pos += 1;
                    }
                    if self.peek(0) == b'\n' {
                        self.pos += 1;
                    }
                    if self.mode == Mode::Define && self.depth == 0 {
                        self.newline(at);
                    }
                }
                // Observed: in a define, a stray `\ ` mid-line is ignored
                // (`#!define A 1 \ + 2` is `1 + 2`).
                b'\\' if self.mode == Mode::Define && matches!(self.peek(1), b' ' | b'\t') => {
                    self.pos += 1;
                }
                b'#' => {
                    while self.pos < self.b.len() && self.b[self.pos] != b'\n' {
                        self.pos += 1;
                    }
                }
                b'/' if self.peek(1) == b'*' => self.block_comment(),
                b'"' | b'\'' => self.string(self.pos, self.pos),
                b'0'..=b'9' => self.number(),
                // `.5` is a number, but `Team.1` and `x[0].1` are members.
                b'.' if self.peek(1).is_ascii_digit() && !self.after_operand() => self.number(),
                c if c == b'_' || c.is_ascii_alphabetic() || c >= 0x80 => self.name(self.pos),
                // `$rule`: a name, as OverPy reads it (a rule prefix
                // template's variable; elsewhere an unknown name).
                b'$' if self.peek(1) == b'_' || self.peek(1).is_ascii_alphabetic() => {
                    let lo = self.pos;
                    self.pos += 1;
                    self.name(lo)
                }
                _ => self.op(),
            }
        }
        let end = self.b.len();
        if self.mode == Mode::File {
            self.newline(end);
            while self.indents.pop().is_some() {
                self.push(K::Dedent, end, end);
            }
        }
        self.push(K::Eof, end, end);
    }

    /// Indentation of a new line. Returns true if the line was consumed
    /// (blank, comment only, or a directive).
    fn line_start(&mut self) -> bool {
        let lo = self.pos;
        let mut width = self.extra;
        while self.pos < self.b.len() {
            match self.b[self.pos] {
                b' ' => width += 1,
                b'\t' => width += 4,
                b'\r' | 0x0c => {}
                _ => break,
            }
            self.pos += 1;
        }
        match self.peek(0) {
            // Blank line.
            b'\n' => {
                self.pos += 1;
                self.at_line_start = true;
                return true;
            }
            0 => return true,
            b'#' if self.peek(1) == b'!' => {
                // A directive less indented than the block closes it, as
                // the text an include stands for would.
                self.close_blocks(width);
                let inner = width > self.width && self.after_header();
                self.directive(inner);
                self.at_line_start = true;
                return true;
            }
            b'#' => {
                while self.pos < self.b.len() && self.b[self.pos] != b'\n' {
                    self.pos += 1;
                }
                if self.pos < self.b.len() {
                    self.pos += 1;
                }
                self.at_line_start = true;
                return true;
            }
            _ => {}
        }
        // A line after `header:` that is indented more opens its block
        // (one that is not leaves the block empty, as OverPy allows).
        if width > self.width && self.after_header() {
            self.indents.push(self.width);
            self.push(K::Indent, lo, self.pos);
        } else {
            self.close_blocks(width);
        }
        self.header = None;
        self.width = width;
        false
    }

    /// Whether the last line with code ended in `:` (directive lines after
    /// it do not count).
    fn after_header(&mut self) -> bool {
        if let Some(known) = self.header {
            return known;
        }
        let mut code = self
            .out
            .iter()
            .rev()
            .filter(|t| !matches!(t.k, K::Directive { .. }));
        let after = matches!(code.next().map(|t| &t.k), Some(K::Newline))
            && matches!(code.next().map(|t| &t.k), Some(K::Op(":")));
        self.header = Some(after);
        after
    }

    /// Directive lines inside brackets: OverPy reads directives line by
    /// line before anything else (observed: `#!define` on a line of a
    /// multi-line array defines its macro), so they are directives there
    /// too, not comments.
    fn bracketed_directives(&mut self) {
        loop {
            let mut k = 0;
            while matches!(self.peek(k), b' ' | b'\t' | b'\r' | 0x0c) {
                k += 1;
            }
            if self.peek(k) != b'#' || self.peek(k + 1) != b'!' {
                return;
            }
            self.pos += k;
            self.directive(false);
        }
    }

    /// Ends the blocks whose header is not less indented than `width`.
    fn close_blocks(&mut self, width: usize) {
        while self.indents.last().is_some_and(|&h| width <= h) {
            self.indents.pop();
            self.header = None;
            self.push(K::Dedent, self.pos, self.pos);
        }
    }

    fn directive(&mut self, inner: bool) {
        let lo = self.pos;
        self.pos += 2;
        let name_lo = self.pos;
        while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'_' {
            self.pos += 1;
        }
        let name = self.src[name_lo..self.pos].into();
        while matches!(self.peek(0), b' ' | b'\t') {
            self.pos += 1;
        }
        let rest_lo = self.pos;
        let mut rest = String::new();
        loop {
            let start = self.pos;
            while self.pos < self.b.len() && self.b[self.pos] != b'\n' {
                self.pos += 1;
            }
            let line = self.src[start..self.pos].trim_end_matches('\r');
            if self.pos < self.b.len() {
                self.pos += 1;
            }
            match line.strip_suffix('\\') {
                Some(l) => {
                    // Kept with its line break: a multi-line define body
                    // is several statements.
                    rest.push_str(l);
                    rest.push_str("\\\n");
                    if self.pos >= self.b.len() {
                        break;
                    }
                }
                None => {
                    rest.push_str(line);
                    break;
                }
            }
        }
        let hi = self.pos;
        self.push(
            K::Directive {
                name,
                rest: rest.into(),
                rest_lo: self.base + rest_lo as u32,
                inner,
            },
            lo,
            hi,
        );
    }

    fn block_comment(&mut self) {
        let lo = self.pos;
        self.pos += 2;
        while self.pos < self.b.len() && !(self.b[self.pos] == b'*' && self.peek(1) == b'/') {
            self.pos += 1;
        }
        if self.pos >= self.b.len() {
            self.error(lo, lo + 2, "unclosed `/*` comment");
            return;
        }
        self.pos += 2;
    }

    /// A name from `lo` (`self.pos` is at its first letter).
    fn name(&mut self, lo: usize) {
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            if c == b'_' || c.is_ascii_alphanumeric() || c >= 0x80 {
                self.pos += 1;
            } else {
                break;
            }
        }
        // Keep whole UTF-8 characters.
        while !self.src.is_char_boundary(self.pos) {
            self.pos += 1;
        }
        let text = &self.src[lo..self.pos];
        let is_prefix = text.len() <= 3
            && text
                .bytes()
                .all(|c| matches!(c, b'l' | b'w' | b'b' | b'c' | b't' | b'f' | b'F' | b'p'));
        if is_prefix && matches!(self.peek(0), b'"' | b'\'') {
            self.string(lo, self.pos);
            return;
        }
        self.push(K::Name(text.into()), lo, self.pos);
    }

    fn number(&mut self) {
        let lo = self.pos;
        if self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'X') {
            self.pos += 2;
            while self.peek(0).is_ascii_hexdigit() {
                self.pos += 1;
            }
            let n = i64::from_str_radix(&self.src[lo + 2..self.pos], 16).unwrap_or(0);
            self.push(K::Num(n as f64), lo, self.pos);
            return;
        }
        while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
            self.pos += 1;
        }
        if self.peek(0) == b'.' && self.peek(1).is_ascii_digit() {
            self.pos += 1;
            while self.peek(0).is_ascii_digit() {
                self.pos += 1;
            }
        } else if self.peek(0) == b'.' && !self.peek(1).is_ascii_alphabetic() {
            // `1.` is a number; `1.x` is a member of 1.
            self.pos += 1;
        }
        if matches!(self.peek(0), b'e' | b'E')
            && (self.peek(1).is_ascii_digit()
                || matches!(self.peek(1), b'+' | b'-') && self.peek(2).is_ascii_digit())
        {
            self.pos += 2;
            while self.peek(0).is_ascii_digit() {
                self.pos += 1;
            }
        }
        let text: String = self.src[lo..self.pos]
            .chars()
            .filter(|&c| c != '_')
            .collect();
        match text.parse::<f64>() {
            Ok(n) if n.is_finite() => self.push(K::Num(n), lo, self.pos),
            Ok(_) => {
                self.error(lo, self.pos, format!("`{text}` is too large for a number"));
                self.push(K::Num(0.0), lo, self.pos);
            }
            Err(_) => {
                self.error(lo, self.pos, format!("`{text}` is not a number"));
                self.push(K::Num(0.0), lo, self.pos);
            }
        }
    }

    /// A string starting at `lo`; the quote is at `self.pos`.
    fn string(&mut self, lo: usize, quote_at: usize) {
        let prefix: Box<str> = self.src[lo..quote_at].into();
        let q = self.b[quote_at];
        self.pos = quote_at + 1;
        let raw_lo = self.pos;
        let mut text = String::new();
        loop {
            if self.pos >= self.b.len() {
                self.error(lo, quote_at + 1, "unclosed string");
                break;
            }
            let c = self.b[self.pos];
            if c == q {
                break;
            }
            if c == b'\\' {
                self.escape(&mut text);
                continue;
            }
            let ch = self.src[self.pos..].chars().next().unwrap_or('\0');
            text.push(ch);
            self.pos += ch.len_utf8();
        }
        let raw = self.src[raw_lo..self.pos.min(self.b.len())].into();
        if self.pos < self.b.len() {
            self.pos += 1;
        }
        self.push(
            K::Str {
                prefix,
                text: text.into(),
                raw,
                raw_lo: self.base + raw_lo as u32,
                fields: None,
            },
            lo,
            self.pos,
        );
    }

    fn escape(&mut self, text: &mut String) {
        let next = self.peek(1);
        let hex = |s: &str| u32::from_str_radix(s, 16).ok().and_then(char::from_u32);
        let simple = match next {
            b'n' => Some('\n'),
            b't' => Some('\t'),
            b'r' => Some('\r'),
            b'\\' => Some('\\'),
            b'"' => Some('"'),
            b'\'' => Some('\''),
            b'0' => Some('\0'),
            // Observed in OverPy 9.7: `\b`, `\f`, and `\z` (a soft hyphen).
            b'b' => Some('\u{8}'),
            b'f' => Some('\u{c}'),
            b'z' => Some('\u{ad}'),
            _ => None,
        };
        if let Some(c) = simple {
            text.push(c);
            self.pos += 2;
            return;
        }
        if next == b'&' {
            // `\&name;`: a named character. OverPy's own list is not
            // published; these are the names its documentation and public
            // programs use, each checked against its output.
            let rest = &self.src[self.pos + 2..];
            let end = rest
                .find(|c: char| !(c == '_' || c.is_ascii_alphanumeric()))
                .unwrap_or(rest.len());
            if rest[end..].starts_with(';') {
                let name = &rest[..end];
                let lo = self.pos;
                self.pos += 2 + end + 1;
                match string_entity(name) {
                    Some(c) => text.push(c),
                    None => self.error(
                        lo,
                        self.pos,
                        format!(
                            "unknown string entity `\\&{name};` (known: {}); \
                             write the character itself or `\\uHHHH`",
                            ENTITIES.map(|(n, _)| n).join(", ")
                        ),
                    ),
                }
                return;
            }
        }
        if next == b'\n' {
            // A backslash-newline inside a string continues it.
            self.pos += 2;
            return;
        }
        let len = match next {
            b'x' => 2,
            b'u' => 4,
            _ => 0,
        };
        if len > 0 && self.pos + 2 + len <= self.b.len() {
            let digits = self.src.get(self.pos + 2..self.pos + 2 + len);
            if let Some(c) = digits.and_then(hex) {
                text.push(c);
                self.pos += 2 + len;
                return;
            }
        }
        // Not an escape this lexer knows: kept as written.
        text.push('\\');
        self.pos += 1;
    }

    fn op(&mut self) {
        let lo = self.pos;
        let rest = &self.src[lo..];
        // `x++` / `x--` at the end of a statement (elsewhere `--` is two
        // minus signs).
        if (rest.starts_with("++") || rest.starts_with("--"))
            && matches!(
                rest[2..]
                    .trim_start_matches([' ', '\t', '\r'])
                    .bytes()
                    .next(),
                None | Some(b'\n' | b'#' | b';')
            )
        {
            let op = if rest.starts_with("++") { "++" } else { "--" };
            self.pos += 2;
            self.push(K::Op(op), lo, self.pos);
            return;
        }
        let Some(op) = OPS.iter().find(|o| rest.starts_with(**o)) else {
            let ch = rest.chars().next().unwrap_or('?');
            self.error(
                lo,
                lo + ch.len_utf8(),
                format!("unexpected character `{ch}`"),
            );
            self.pos += ch.len_utf8();
            return;
        };
        self.pos += op.len();
        match *op {
            "(" | "[" | "{" => self.depth += 1,
            ")" | "]" | "}" => self.depth = self.depth.saturating_sub(1),
            _ => {}
        }
        self.push(K::Op(op), lo, self.pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<String> {
        let mut d = Diagnostics::new();
        lex(src, 0, Mode::File, &mut d)
            .into_iter()
            .map(|t| match t.k {
                K::Name(n) => n.to_string(),
                K::Num(n) => format!("{n}"),
                K::Str { prefix, text, .. } => format!("{prefix}{text:?}"),
                K::Op(o) => o.to_string(),
                K::Newline => "NL".into(),
                K::Indent => "IN".into(),
                K::Dedent => "DE".into(),
                K::Directive { name, rest, .. } => format!("#!{name}[{rest}]"),
                K::Eof => "EOF".into(),
            })
            .collect()
    }

    #[test]
    fn indentation_opens_and_closes_blocks() {
        let k = kinds("rule \"r\":\n    if x:\n        a = 1\n\n    b = (1 +\n 2)\nc()\n");
        assert_eq!(
            k.join(" "),
            "rule \"r\" : NL IN if x : NL IN a = 1 NL DE b = ( 1 + 2 ) NL DE c ( ) NL EOF"
        );
    }

    #[test]
    fn strings_prefixes_and_escapes() {
        let k = kinds(r#"x = l"Hi" + f'{a}\n' + "\x41\u00e9""#);
        assert_eq!(k.join(" "), r#"x = l"Hi" + f"{a}\n" + "Aé" NL EOF"#);
    }

    #[test]
    fn directives_keep_continued_lines() {
        let k = kinds("#!define f(a) a +\\\n    1\nx = f(2)\n");
        assert_eq!(k[0], "#!define[f(a) a +\\\n    1]");
    }

    #[test]
    fn comments_and_tabs() {
        let k = kinds("a = 1 # c\n/* x\ny */\nif a:\n\tb = 2\n");
        assert_eq!(k.join(" "), "a = 1 NL if a : NL IN b = 2 NL DE EOF");
    }

    #[test]
    fn define_bodies_split_statements_at_continuations() {
        let mut d = Diagnostics::new();
        let t = lex("a = 1\\\n    b = (2,\n 3)", 0, Mode::Define, &mut d);
        let n = t.iter().filter(|t| t.k == K::Newline).count();
        assert_eq!(n, 1);
    }
}
