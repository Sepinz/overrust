//! Hand-written byte-oriented lexer.
//!
//! Produces the whole token vector up front: it is cache friendly, makes
//! arbitrary lookahead free, and on typical inputs runs at several hundred
//! MB/s. Unknown characters become [`Tok::Unknown`] tokens rather than hard
//! errors so the parser can recover (and so raw `settings { }` blocks may
//! contain arbitrary text).

use crate::diag::{Diagnostic, Diagnostics};
use crate::source::Span;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum Tok {
    Ident,
    Num,
    Str,
    // keywords
    KwRule,
    KwOn,
    KwWhen,
    KwFn,
    KwLet,
    KwConst,
    KwGlobal,
    KwPlayer,
    KwEnum,
    KwIf,
    KwElse,
    KwWhile,
    KwFor,
    KwIn,
    KwLoop,
    KwBreak,
    KwContinue,
    KwReturn,
    KwTrue,
    KwFalse,
    KwNull,
    KwMod,
    KwUse,
    KwPub,
    KwSettings,
    KwMatch,
    KwAs,
    KwMut,
    KwStruct,
    KwImpl,
    KwSelf,
    KwStep,
    // punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semi,
    Colon,
    ColonColon,
    Dot,
    DotDot,
    DotDotEq,
    Arrow,
    FatArrow,
    Eq,
    EqEq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    StarStar,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    StarStarEq,
    Bang,
    AndAnd,
    OrOr,
    Pipe,
    Hash,
    Question,
    At,
    /// `&` alone (`&self`, `&mut self`).
    Amp,
    Unknown,
    Eof,
}

impl Tok {
    pub fn describe(self) -> &'static str {
        use Tok::*;
        match self {
            Ident => "identifier",
            Num => "number",
            Str => "string",
            KwRule => "`rule`",
            KwOn => "`on`",
            KwWhen => "`when`",
            KwFn => "`fn`",
            KwLet => "`let`",
            KwConst => "`const`",
            KwGlobal => "`global`",
            KwPlayer => "`player`",
            KwEnum => "`enum`",
            KwIf => "`if`",
            KwElse => "`else`",
            KwWhile => "`while`",
            KwFor => "`for`",
            KwIn => "`in`",
            KwLoop => "`loop`",
            KwBreak => "`break`",
            KwContinue => "`continue`",
            KwReturn => "`return`",
            KwTrue => "`true`",
            KwFalse => "`false`",
            KwNull => "`null`",
            KwMod => "`mod`",
            KwUse => "`use`",
            KwPub => "`pub`",
            KwSettings => "`settings`",
            KwMatch => "`match`",
            KwAs => "`as`",
            KwMut => "`mut`",
            KwStruct => "`struct`",
            KwImpl => "`impl`",
            KwSelf => "`self`",
            KwStep => "`step`",
            LParen => "`(`",
            RParen => "`)`",
            LBrace => "`{`",
            RBrace => "`}`",
            LBracket => "`[`",
            RBracket => "`]`",
            Comma => "`,`",
            Semi => "`;`",
            Colon => "`:`",
            ColonColon => "`::`",
            Dot => "`.`",
            DotDot => "`..`",
            DotDotEq => "`..=`",
            Arrow => "`->`",
            FatArrow => "`=>`",
            Eq => "`=`",
            EqEq => "`==`",
            Ne => "`!=`",
            Lt => "`<`",
            Le => "`<=`",
            Gt => "`>`",
            Ge => "`>=`",
            Plus => "`+`",
            Minus => "`-`",
            Star => "`*`",
            Slash => "`/`",
            Percent => "`%`",
            StarStar => "`**`",
            PlusEq => "`+=`",
            MinusEq => "`-=`",
            StarEq => "`*=`",
            SlashEq => "`/=`",
            PercentEq => "`%=`",
            StarStarEq => "`**=`",
            Bang => "`!`",
            AndAnd => "`&&`",
            OrOr => "`||`",
            Pipe => "`|`",
            Hash => "`#`",
            Question => "`?`",
            At => "`@`",
            Amp => "`&`",
            Unknown => "unknown character",
            Eof => "end of file",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Token {
    pub kind: Tok,
    pub span: Span,
}

/// Whether `s` is a keyword (a name spelled `r#s` to use it as an identifier).
pub fn is_keyword(s: &str) -> bool {
    keyword(s.as_bytes()).is_some()
}

fn keyword(s: &[u8]) -> Option<Tok> {
    use Tok::*;
    Some(match s {
        b"rule" => KwRule,
        b"on" => KwOn,
        b"when" => KwWhen,
        b"fn" => KwFn,
        b"let" => KwLet,
        b"const" => KwConst,
        b"global" => KwGlobal,
        b"player" => KwPlayer,
        b"enum" => KwEnum,
        b"if" => KwIf,
        b"else" => KwElse,
        b"while" => KwWhile,
        b"for" => KwFor,
        b"in" => KwIn,
        b"loop" => KwLoop,
        b"break" => KwBreak,
        b"continue" => KwContinue,
        b"return" => KwReturn,
        b"true" => KwTrue,
        b"false" => KwFalse,
        b"null" => KwNull,
        b"mod" => KwMod,
        b"use" => KwUse,
        b"pub" => KwPub,
        b"settings" => KwSettings,
        b"match" => KwMatch,
        b"as" => KwAs,
        b"mut" => KwMut,
        b"struct" => KwStruct,
        b"impl" => KwImpl,
        b"self" => KwSelf,
        b"step" => KwStep,
        _ => return None,
    })
}

/// The length of a `{name}` placeholder at the start of `rest`, which
/// continues an identifier ending in `prev`. It must follow `_` or another
/// placeholder, so `Zone{radius}` stays a struct literal.
fn placeholder_len(rest: &[u8], prev: u8) -> Option<usize> {
    if !matches!(prev, b'_' | b'}') || rest.first() != Some(&b'{') {
        return None;
    }
    let name = rest[1..].iter().take_while(|&&b| is_ident_cont(b)).count();
    (name > 0 && is_ident_start(rest[1]) && rest.get(1 + name) == Some(&b'}')).then_some(name + 2)
}

#[inline]
fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}
#[inline]
fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// A doc comment (`/// ...`) attached to the token that follows it.
#[derive(Clone, Debug)]
pub struct DocComment {
    /// Index of the token the comment precedes.
    pub token: u32,
    pub span: Span,
}

pub struct Lexed {
    pub tokens: Vec<Token>,
    pub docs: Vec<DocComment>,
    /// Every comment, doc comments included, as its full source span (from
    /// `//` or `/*` to the end of the line or the closing `*/`), in order.
    /// The formatter uses these; the parser ignores them.
    pub comments: Vec<Span>,
    /// Identifiers with a `{name}` placeholder (`score_{team}`), by span.
    /// Only read inside an item with `#[each]`.
    pub placeholders: Vec<Span>,
    /// Where a placeholder would have been read outside such an item:
    /// `name_{word}`, which is a name and a struct literal there. The
    /// parser reports these (E0343) if the file has a syntax error.
    pub suspects: Vec<Span>,
}

/// Lexes `src` whose first byte has global offset `base`.
pub fn lex(src: &str, base: u32, diags: &mut Diagnostics) -> Lexed {
    let bytes = src.as_bytes();
    let mut tokens = Vec::with_capacity(src.len() / 4 + 1);
    let mut docs = Vec::new();
    let mut comments = Vec::new();
    let mut placeholders = Vec::new();
    let mut suspects = Vec::new();
    // Inside an item with `#[each]`, where `{name}` continues an
    // identifier: from the attribute to the `;` or the `}` that ends it.
    let mut live = false;
    let mut depth = 0i32;
    let mut braced = false;
    // A UTF-8 byte-order mark (Windows editors and PowerShell pipes write
    // one) is not part of the program.
    let mut i = if src.starts_with('\u{feff}') { 3 } else { 0 };
    let n = bytes.len();
    let sp = |lo: usize, hi: usize| Span::new(base + lo as u32, base + hi as u32);

    while i < n {
        let b = bytes[i];
        // whitespace
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        // comments
        if b == b'/' && i + 1 < n {
            if bytes[i + 1] == b'/' {
                let is_doc =
                    i + 2 < n && bytes[i + 2] == b'/' && !(i + 3 < n && bytes[i + 3] == b'/');
                // A lone `\r` (classic Mac line ends) ends the line too, or
                // the comment would swallow the code after it.
                while i < n && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
                if is_doc {
                    docs.push(DocComment {
                        token: tokens.len() as u32,
                        span: sp(start + 3, i),
                    });
                }
                comments.push(sp(start, i));
                continue;
            }
            if bytes[i + 1] == b'*' {
                let mut depth = 1u32;
                i += 2;
                while i < n && depth > 0 {
                    if bytes[i] == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && i + 1 < n && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                if depth > 0 {
                    diags.push(
                        Diagnostic::error(
                            "E0001",
                            "unterminated block comment",
                            sp(start, start + 2),
                        )
                        .with_label("comment starts here"),
                    );
                }
                comments.push(sp(start, i));
                continue;
            }
        }

        let kind = if b == b'r' && i + 2 < n && bytes[i + 1] == b'#' && is_ident_start(bytes[i + 2])
        {
            // A raw identifier: `r#loop` is the name `loop`.
            i += 2;
            while i < n && is_ident_cont(bytes[i]) {
                i += 1;
            }
            Tok::Ident
        } else if is_ident_start(b) {
            let mut holes = false;
            loop {
                while i < n && is_ident_cont(bytes[i]) {
                    i += 1;
                }
                match placeholder_len(&bytes[i..], bytes[i - 1]) {
                    Some(len) if live => {
                        i += len;
                        holes = true;
                    }
                    Some(len) => {
                        suspects.push(sp(start, i + len));
                        break;
                    }
                    None => break,
                }
            }
            if holes {
                placeholders.push(sp(start, i));
                Tok::Ident
            } else {
                keyword(&bytes[start..i]).unwrap_or(Tok::Ident)
            }
        } else if b.is_ascii_digit() {
            lex_number(bytes, &mut i);
            Tok::Num
        } else if b == b'"' {
            i += 1;
            let mut closed = false;
            while i < n {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        i += 1;
                        closed = true;
                        break;
                    }
                    _ => i += 1,
                }
            }
            i = i.min(n);
            if !closed {
                diags.push(
                    Diagnostic::error("E0002", "unterminated string literal", sp(start, start + 1))
                        .with_label("string starts here"),
                );
            }
            Tok::Str
        } else {
            let peek = |k: usize| if i + k < n { bytes[i + k] } else { 0 };
            let (t, len) = match (b, peek(1), peek(2)) {
                (b'(', _, _) => (Tok::LParen, 1),
                (b')', _, _) => (Tok::RParen, 1),
                (b'{', _, _) => (Tok::LBrace, 1),
                (b'}', _, _) => (Tok::RBrace, 1),
                (b'[', _, _) => (Tok::LBracket, 1),
                (b']', _, _) => (Tok::RBracket, 1),
                (b',', _, _) => (Tok::Comma, 1),
                (b';', _, _) => (Tok::Semi, 1),
                (b':', b':', _) => (Tok::ColonColon, 2),
                (b':', _, _) => (Tok::Colon, 1),
                (b'.', b'.', b'=') => (Tok::DotDotEq, 3),
                (b'.', b'.', _) => (Tok::DotDot, 2),
                (b'.', _, _) => (Tok::Dot, 1),
                (b'-', b'>', _) => (Tok::Arrow, 2),
                (b'-', b'=', _) => (Tok::MinusEq, 2),
                (b'-', _, _) => (Tok::Minus, 1),
                (b'=', b'>', _) => (Tok::FatArrow, 2),
                (b'=', b'=', _) => (Tok::EqEq, 2),
                (b'=', _, _) => (Tok::Eq, 1),
                (b'!', b'=', _) => (Tok::Ne, 2),
                (b'!', _, _) => (Tok::Bang, 1),
                (b'<', b'=', _) => (Tok::Le, 2),
                (b'<', _, _) => (Tok::Lt, 1),
                (b'>', b'=', _) => (Tok::Ge, 2),
                (b'>', _, _) => (Tok::Gt, 1),
                (b'+', b'=', _) => (Tok::PlusEq, 2),
                (b'+', _, _) => (Tok::Plus, 1),
                (b'*', b'*', b'=') => (Tok::StarStarEq, 3),
                (b'*', b'*', _) => (Tok::StarStar, 2),
                (b'*', b'=', _) => (Tok::StarEq, 2),
                (b'*', _, _) => (Tok::Star, 1),
                (b'/', b'=', _) => (Tok::SlashEq, 2),
                (b'/', _, _) => (Tok::Slash, 1),
                (b'%', b'=', _) => (Tok::PercentEq, 2),
                (b'%', _, _) => (Tok::Percent, 1),
                (b'&', b'&', _) => (Tok::AndAnd, 2),
                (b'&', _, _) => (Tok::Amp, 1),
                (b'|', b'|', _) => (Tok::OrOr, 2),
                (b'|', _, _) => (Tok::Pipe, 1),
                (b'#', _, _) => (Tok::Hash, 1),
                (b'?', _, _) => (Tok::Question, 1),
                (b'@', _, _) => (Tok::At, 1),
                _ => (Tok::Unknown, 1),
            };
            i += len;
            t
        };
        tokens.push(Token {
            kind,
            span: sp(start, i),
        });
        let k = tokens.len();
        match kind {
            Tok::Ident
                if !live
                    && &src[start..i] == "each"
                    && k >= 3
                    && tokens[k - 3].kind == Tok::Hash
                    && tokens[k - 2].kind == Tok::LBracket =>
            {
                (live, depth, braced) = (true, 0, false);
            }
            Tok::KwRule | Tok::KwFn if live && depth == 0 => braced = true,
            Tok::LBrace if live => depth += 1,
            Tok::RBrace if live => {
                depth -= 1;
                if depth <= 0 && braced {
                    live = false;
                }
            }
            Tok::Semi if live && depth == 0 => live = false,
            _ => {}
        }
    }
    tokens.push(Token {
        kind: Tok::Eof,
        span: sp(n, n),
    });
    Lexed {
        tokens,
        docs,
        comments,
        placeholders,
        suspects,
    }
}

fn lex_number(bytes: &[u8], i: &mut usize) {
    let n = bytes.len();
    while *i < n && (bytes[*i].is_ascii_digit() || bytes[*i] == b'_') {
        *i += 1;
    }
    // fraction: `1.5` but not `1..2` and not `1.foo()`
    if *i + 1 < n && bytes[*i] == b'.' && bytes[*i + 1].is_ascii_digit() {
        *i += 1;
        while *i < n && (bytes[*i].is_ascii_digit() || bytes[*i] == b'_') {
            *i += 1;
        }
    }
    // exponent
    if *i < n && (bytes[*i] == b'e' || bytes[*i] == b'E') {
        let mut j = *i + 1;
        if j < n && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        if j < n && bytes[j].is_ascii_digit() {
            while j < n && bytes[j].is_ascii_digit() {
                j += 1;
            }
            *i = j;
        }
    }
}

/// Parses the text of a `Num` token. Underscores are ignored.
pub fn parse_number(text: &str) -> Option<f64> {
    if text.contains('_') {
        text.replace('_', "").parse().ok()
    } else {
        text.parse().ok()
    }
}

/// Decodes the escapes of a string token's text (including the quotes).
/// Returns the decoded string and the byte offset (relative to the token) of
/// any invalid escape.
pub fn unescape(text: &str) -> (String, Option<usize>) {
    let inner = text.strip_prefix('"').unwrap_or(text);
    let inner = inner.strip_suffix('"').unwrap_or(inner);
    if !inner.contains('\\') {
        return (inner.to_string(), None);
    }
    let mut out = String::with_capacity(inner.len());
    let mut bad = None;
    let mut chars = inner.char_indices();
    while let Some((idx, c)) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some((_, 'n')) => out.push('\n'),
            Some((_, 't')) => out.push('\t'),
            Some((_, 'r')) => out.push('\r'),
            Some((_, '\\')) => out.push('\\'),
            Some((_, '"')) => out.push('"'),
            Some((_, '0')) => out.push('\0'),
            Some((_, 'u')) => match unicode_escape(&mut chars) {
                Some(c) => out.push(c),
                None => {
                    bad.get_or_insert(idx + 1);
                }
            },
            Some((_, other)) => {
                bad.get_or_insert(idx + 1);
                out.push(other);
            }
            None => {
                bad.get_or_insert(idx + 1);
            }
        }
    }
    (out, bad)
}

/// The characters [`unescape`] decodes from a string token's text
/// (including the quotes), each with the byte range of the text it was
/// written as, relative to the token: one byte for `a`, four for `😀`, six
/// for `\u{48}`. An invalid escape decodes as `unescape` decodes it.
pub fn unescape_spans(text: &str) -> Vec<(char, std::ops::Range<usize>)> {
    let start = usize::from(text.starts_with('"'));
    let end = if text.len() > start && text.ends_with('"') {
        text.len() - 1
    } else {
        text.len()
    };
    let mut out = Vec::new();
    let mut chars = text[start..end].char_indices();
    while let Some((idx, c)) = chars.next() {
        let lo = start + idx;
        if c != '\\' {
            out.push((c, lo..lo + c.len_utf8()));
            continue;
        }
        let decoded = match chars.next() {
            Some((_, 'n')) => Some('\n'),
            Some((_, 't')) => Some('\t'),
            Some((_, 'r')) => Some('\r'),
            Some((_, '0')) => Some('\0'),
            Some((_, 'u')) => unicode_escape(&mut chars),
            Some((_, other)) => Some(other),
            None => None,
        };
        if let Some(d) = decoded {
            out.push((d, lo..start + chars.offset()));
        }
    }
    out
}

/// The rest of a `\u{XXXX}` escape (1 to 6 hex digits), after the `u`.
fn unicode_escape(chars: &mut std::str::CharIndices) -> Option<char> {
    if chars.next()?.1 != '{' {
        return None;
    }
    let mut code = 0u32;
    let mut digits = 0;
    loop {
        let c = chars.next()?.1;
        if c == '}' {
            break;
        }
        code = code * 16 + c.to_digit(16)?;
        digits += 1;
        if digits > 6 {
            return None;
        }
    }
    if digits == 0 {
        return None;
    }
    char::from_u32(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_escapes() {
        assert_eq!(
            unescape(r#""\u{48}i \u{1F600}""#),
            ("Hi \u{1F600}".to_string(), None)
        );
        assert!(unescape(r#""\u{}""#).1.is_some());
        assert!(unescape(r#""\u{D800}""#).1.is_some());
        assert!(unescape(r#""\u48""#).1.is_some());
    }

    /// `unescape_spans` decodes exactly what `unescape` does, and each
    /// character's range is the text it was written as.
    #[test]
    fn unescape_spans_agree_with_unescape() {
        let cases = [
            r#""""#,
            r#""plain""#,
            r#""a\nb\"c\\d\te\r\0""#,
            r#""\u{48}i \u{1F600} é😀""#,
            r#""{\u{73}core} {{x}} { y }""#,
            r#""\q \u{} \u{D800} \u48 \u{1234567} end""#,
            r#""trailing\""#,
            r#""unterminated"#,
            "\"",
        ];
        for text in cases {
            let spans = unescape_spans(text);
            let chars: String = spans.iter().map(|(c, _)| *c).collect();
            assert_eq!(chars, unescape(text).0, "{text}");
            for (c, r) in &spans {
                let written = &text[r.clone()];
                if !written.starts_with('\\') {
                    assert_eq!(written, c.to_string(), "{text}");
                }
            }
        }
        let s = r#""é\u{48}😀\"x""#;
        let ranges: Vec<_> = unescape_spans(s).into_iter().map(|(_, r)| r).collect();
        assert_eq!(ranges, [1..3, 3..9, 9..13, 13..15, 15..16]);
        // With valid escapes only, the ranges tile the text between the
        // quotes exactly.
        for text in [
            r#""a\nb\"c\\d\te\r\0""#,
            r#""\u{48}i \u{1F600} é😀""#,
            "\"line\r\nnext\"",
        ] {
            let mut at = 1;
            for (_, r) in unescape_spans(text) {
                assert_eq!(r.start, at, "{text}");
                at = r.end;
            }
            assert_eq!(at, text.len() - 1, "{text}");
        }
        // An invalid escape decodes to the character after the backslash
        // and is located at both.
        assert_eq!(unescape_spans(r#""\q""#), [('q', 1..3)]);
        assert_eq!(unescape_spans(r#""\é""#), [('é', 1..4)]);
    }

    fn kinds(src: &str) -> Vec<Tok> {
        let mut d = Diagnostics::new();
        let l = lex(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        l.tokens.into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn basic_tokens() {
        use Tok::*;
        assert_eq!(
            kinds("rule \"x\" { a += 1.5; b **= 2 } // hi\n"),
            vec![
                KwRule, Str, LBrace, Ident, PlusEq, Num, Semi, Ident, StarStarEq, Num, RBrace, Eof
            ]
        );
        assert_eq!(
            kinds("0..10 1..=2 a.b x::y -> =>"),
            vec![
                Num, DotDot, Num, Num, DotDotEq, Num, Ident, Dot, Ident, Ident, ColonColon, Ident,
                Arrow, FatArrow, Eof
            ]
        );
    }

    #[test]
    fn numbers() {
        assert_eq!(
            kinds("1.5e3 1_000 7.x"),
            vec![Tok::Num, Tok::Num, Tok::Num, Tok::Dot, Tok::Ident, Tok::Eof]
        );
        assert_eq!(parse_number("1_000"), Some(1000.0));
        assert_eq!(parse_number("1.5e3"), Some(1500.0));
    }

    #[test]
    fn raw_identifiers_are_identifiers() {
        use Tok::*;
        // `r#loop` is the identifier `loop`, not the keyword; `r` alone and
        // `r#1` are not raw identifiers.
        assert_eq!(kinds("r#loop r#x r"), vec![Ident, Ident, Ident, Eof]);
        assert_eq!(kinds("loop"), vec![KwLoop, Eof]);
        assert!(is_keyword("loop") && is_keyword("for") && !is_keyword("score"));
    }

    #[test]
    fn a_byte_order_mark_is_skipped() {
        let mut d = Diagnostics::new();
        let l = lex("\u{feff}rule", 0, &mut d);
        assert!(!d.has_errors());
        assert_eq!(l.tokens[0].kind, Tok::KwRule);
        assert_eq!(l.tokens[0].span, Span::new(3, 7));
    }

    #[test]
    fn nested_comments_and_docs() {
        let mut d = Diagnostics::new();
        let l = lex("/* a /* b */ c */ /// doc\nfn", 0, &mut d);
        assert!(!d.has_errors());
        assert_eq!(l.tokens.len(), 2);
        assert_eq!(l.docs.len(), 1);
        assert_eq!(l.docs[0].token, 0);
    }

    #[test]
    fn errors() {
        let mut d = Diagnostics::new();
        lex("\"abc", 0, &mut d);
        assert_eq!(d.error_count(), 1);
        let mut d = Diagnostics::new();
        lex("/* abc", 0, &mut d);
        assert_eq!(d.error_count(), 1);
    }

    #[test]
    fn unescaping() {
        assert_eq!(unescape(r#""a\nb\"c""#), ("a\nb\"c".to_string(), None));
        assert_eq!(unescape(r#""\q""#).1, Some(1));
    }
}
