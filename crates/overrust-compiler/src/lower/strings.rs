//! Strings: literals, `format!`, and `+` concatenation, all lowered to
//! `Custom String` values.
//!
//! A Workshop custom string holds at most 3 `{n}` arguments and ~128
//! characters. Longer strings are split automatically into nested custom
//! strings, and concatenations of custom strings are flattened into one
//! string where possible (saving elements).

use super::*;
use overrust_syntax::ast::Arg;

/// Characters per custom-string literal (the documented limit is 128; we keep
/// a small margin).
pub const TEXT_LIMIT: usize = 125;

#[derive(Clone, Debug)]
pub enum Piece {
    Text(String),
    Arg(ExprId),
}

impl<'a> Lowerer<'a> {
    pub fn string_literal(&mut self, text: &str, _span: Span) -> ExprId {
        self.build_string(vec![Piece::Text(text.to_string())])
    }

    pub fn build_string(&mut self, pieces: Vec<Piece>) -> ExprId {
        build_string(&mut self.b, pieces)
    }

    fn pieces_of(&self, e: ExprId, out: &mut Vec<Piece>, depth: u32) {
        pieces_of(&self.b, e, out, depth)
    }

    pub fn concat(&mut self, a: ExprId, b: ExprId) -> ExprId {
        let mut pieces = Vec::new();
        self.pieces_of(a, &mut pieces, 0);
        self.pieces_of(b, &mut pieces, 0);
        self.build_string(pieces)
    }

    /// `format!("Score: {} / {max}", score)`
    pub fn format_macro(&mut self, args: &[Arg], span: Span) -> ExprId {
        let Some(first) = args.first() else {
            self.err("E0430", "`format!` requires a format string", span);
            return self.b.null();
        };
        let fmt_span = self.span_of(first.value);
        let ExprKind::Str(s) = self.ast.expr(first.value).kind else {
            self.err(
                "E0431",
                "the first argument of `format!` must be a string literal",
                fmt_span,
            );
            return self.b.null();
        };
        let fmt = self.name(s).to_string();
        let mut lowered: Vec<Option<ExprId>> = Vec::new();
        for a in &args[1..] {
            let (e, _) = self.expr(a.value, None);
            lowered.push(Some(e));
        }
        let mut used = vec![false; lowered.len()];
        let mut pieces = Vec::new();
        let mut buf = String::new();
        let mut next = 0usize;
        // E0433 once per format string.
        let mut missing = false;
        let mut chars = fmt.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '{' if chars.peek() == Some(&'{') => {
                    chars.next();
                    buf.push('{');
                }
                '}' if chars.peek() == Some(&'}') => {
                    chars.next();
                    buf.push('}');
                }
                '{' => {
                    let mut inner = String::new();
                    let mut closed = false;
                    for c in chars.by_ref() {
                        if c == '}' {
                            closed = true;
                            break;
                        }
                        inner.push(c);
                    }
                    if !closed {
                        self.err("E0432", "unclosed `{` in format string", fmt_span)
                            .with_help("write `{{` for a literal brace");
                        break;
                    }
                    if !buf.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut buf)));
                    }
                    let inner = inner.trim();
                    let arg = if inner.is_empty() {
                        let i = next;
                        next += 1;
                        Some(i)
                    } else if let Ok(i) = inner.parse::<usize>() {
                        Some(i)
                    } else {
                        // Inline variable: `{score}`
                        let sym = self.int.intern(inner);
                        let (e, _) = self.expr_name_in_format(sym, fmt_span);
                        pieces.push(Piece::Arg(e));
                        None
                    };
                    if let Some(i) = arg {
                        match lowered.get(i).copied().flatten() {
                            Some(e) => {
                                used[i] = true;
                                pieces.push(Piece::Arg(e));
                            }
                            // An argument that failed to lower was reported.
                            None if i < lowered.len() => {}
                            None if !missing => {
                                missing = true;
                                let n = lowered.len();
                                let given = match n {
                                    0 => "no arguments were given".to_string(),
                                    1 => "only 1 argument was given".to_string(),
                                    n => format!("only {n} arguments were given"),
                                };
                                self.err(
                                    "E0433",
                                    format!(
                                        "format string uses argument {} (counting from 1), but {given}",
                                        i + 1
                                    ),
                                    fmt_span,
                                )
                                .with_help(
                                    "each `{}` takes the next argument, `{0}` the first; \
                                     `{name}` reads a variable",
                                );
                            }
                            None => {}
                        }
                    }
                }
                '}' => {
                    self.err("E0434", "unmatched `}` in format string", fmt_span)
                        .with_help("write `}}` for a literal brace");
                }
                c => buf.push(c),
            }
        }
        if !buf.is_empty() {
            pieces.push(Piece::Text(buf));
        }
        for (i, u) in used.iter().enumerate() {
            if !u {
                let sp = self.span_of(args[i + 1].value);
                self.err("E0435", "argument never used in format string", sp);
            }
        }
        let mut flat = Vec::new();
        for p in pieces {
            match p {
                Piece::Arg(e) => self.pieces_of(e, &mut flat, 0),
                t => flat.push(t),
            }
        }
        self.build_string(flat)
    }

    fn expr_name_in_format(&mut self, sym: Sym, span: Span) -> (ExprId, Type) {
        self.name_expr(Ident { sym, span }, None)
    }
}

/// Builds a custom string from pieces, splitting it where it exceeds the
/// Workshop limits (3 arguments, ~128 characters per string).
pub fn build_string(b: &mut Builder, pieces: Vec<Piece>) -> ExprId {
    // Merge adjacent text pieces.
    let mut merged: Vec<Piece> = Vec::with_capacity(pieces.len());
    for p in pieces {
        match (merged.last_mut(), p) {
            (Some(Piece::Text(a)), Piece::Text(b)) => a.push_str(&b),
            (_, p) => merged.push(p),
        }
    }
    build_chunk(b, merged)
}

fn build_chunk(b: &mut Builder, pieces: Vec<Piece>) -> ExprId {
    let mut text = String::new();
    let mut chars = 0usize;
    let mut args: Vec<ExprId> = Vec::new();
    let mut rest: Vec<Piece> = Vec::new();
    // Where the pieces after a point fit in this string without a fourth
    // field (no new argument and little text), nothing is nested there,
    // so no field needs keeping free for the rest.
    // tail[i]: the characters the pieces from i on add (a repeated
    // argument is 3), or None if they bring a new argument.
    let tail: Vec<Option<usize>> = {
        let mut t = vec![Some(0); pieces.len() + 1];
        for i in (0..pieces.len()).rev() {
            t[i] = match &pieces[i] {
                Piece::Text(s) => t[i + 1].map(|n| n + s.chars().count()),
                Piece::Arg(e)
                    if reusable(b, *e)
                        && pieces[..i]
                            .iter()
                            .any(|p| matches!(p, Piece::Arg(x) if x == e)) =>
                {
                    t[i + 1].map(|n| n + 3)
                }
                Piece::Arg(_) => None,
            };
        }
        t
    };
    let mut it = pieces.into_iter().enumerate().peekable();
    while let Some((i, p)) = it.next() {
        // The rest fits in this string: no field is needed for nesting.
        let rest_fits = match &p {
            Piece::Arg(_) => tail[i + 1].is_some_and(|n| chars + 3 + n <= TEXT_LIMIT),
            Piece::Text(_) => tail[i].is_some_and(|n| chars + n <= TEXT_LIMIT),
        };
        let more = it.peek().is_some() && !rest_fits;
        let it = it.by_ref().map(|(_, p)| p);
        match p {
            Piece::Text(t) => {
                let n = t.chars().count();
                let limit = if more { TEXT_LIMIT - 3 } else { TEXT_LIMIT };
                if chars + n <= limit {
                    text.push_str(&t);
                    chars += n;
                } else {
                    let room = (TEXT_LIMIT - 3).saturating_sub(chars);
                    let cut = t
                        .char_indices()
                        .nth(room)
                        .map(|(i, _)| i)
                        .unwrap_or(t.len());
                    text.push_str(&t[..cut]);
                    rest.push(Piece::Text(t[cut..].to_string()));
                    rest.extend(it);
                    break;
                }
            }
            Piece::Arg(e) => {
                let fits_text = chars + 3 <= if more { TEXT_LIMIT - 3 } else { TEXT_LIMIT };
                // The same expression again reuses its field (not a random
                // value: each occurrence is a new draw).
                if let Some(k) = args.iter().position(|&a| a == e)
                    && fits_text
                    && reusable(b, e)
                {
                    text.push('{');
                    text.push(char::from(b'0' + k as u8));
                    text.push('}');
                    chars += 3;
                    continue;
                }
                if fits_text && (args.len() < 2 || (args.len() == 2 && !more)) {
                    text.push('{');
                    text.push(char::from(b'0' + args.len() as u8));
                    text.push('}');
                    chars += 3;
                    args.push(e);
                } else {
                    rest.push(Piece::Arg(e));
                    rest.extend(it);
                    break;
                }
            }
        }
    }
    if !rest.is_empty() {
        let nested = build_chunk(b, rest);
        text.push('{');
        text.push(char::from(b'0' + args.len() as u8));
        text.push('}');
        args.push(nested);
    }
    let t = b.text(&text);
    let null = b.null();
    let mut all = vec![t];
    all.extend_from_slice(&args);
    while all.len() < 4 {
        all.push(null);
    }
    let cs = b.sp.custom_string;
    b.value(cs, &all)
}

/// Can a second occurrence of `e` share the first one's field?
fn reusable(b: &Builder, e: ExprId) -> bool {
    !crate::opt::nondeterministic(b, e)
}

/// Decomposes an IR string into pieces, flattening custom strings.
pub fn pieces_of(b: &Builder, e: ExprId, out: &mut Vec<Piece>, depth: u32) {
    if depth < 8
        && let Expr::Value(v, args) = b.get(e)
        && *v == b.sp.custom_string
        && let Expr::Text(t) = b.get(args[0])
    {
        let t = t.to_string();
        let mut buf = String::new();
        let mut chars = t.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '{' {
                let mut look = chars.clone();
                if let (Some(d @ '0'..='2'), Some('}')) = (look.next(), look.next()) {
                    chars.next();
                    chars.next();
                    if !buf.is_empty() {
                        out.push(Piece::Text(std::mem::take(&mut buf)));
                    }
                    let idx = (d as u8 - b'0') as usize + 1;
                    let arg = args.get(idx).copied().unwrap_or_else(|| args[0]);
                    pieces_of(b, arg, out, depth + 1);
                    continue;
                }
            }
            buf.push(c);
        }
        if !buf.is_empty() {
            out.push(Piece::Text(buf));
        }
        return;
    }
    // A small integer constant is written into the text itself
    // (integers display without decimals: verified in game, check A8).
    if let Expr::Num(n) = b.get(e)
        && n.fract() == 0.0
        && n.abs() < 1_000_000.0
    {
        // `as i64` also turns -0 into "0", which is how it displays.
        out.push(Piece::Text((*n as i64).to_string()));
        return;
    }
    out.push(Piece::Arg(e));
}
