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
        match self.format_string(args, span, "format") {
            Some((text, fmt_span)) => self.format_text(&text, fmt_span, args),
            None => self.b.null(),
        }
    }

    /// `tr!("text", args...)`: `format!` with the text translated by the
    /// table given (`Options::translation`). Without a table, or where the
    /// table has no translation of the text (W0436) or one that shows
    /// other arguments (W0437), the text is written as it is. With tables
    /// to choose among per player (`Options::per_player`), each viewer
    /// sees the text in their table (`crate::viewer`).
    pub fn tr_macro(&mut self, args: &[Arg], span: Span) -> ExprId {
        let Some((source, fmt_span)) = self.format_string(args, span, "tr") else {
            return self.b.null();
        };
        if let Some(pp) = self.per_player {
            return self.tr_per_player(pp, &source, fmt_span, args);
        }
        let text = match self.translation {
            None => source,
            Some(t) => self.translated(t, &source, fmt_span).unwrap_or(source),
        };
        self.format_text(&text, fmt_span, args)
    }

    /// `source`'s translation in `t`, or `None` (W0436 where `t` has none,
    /// W0437 where it shows other arguments).
    fn translated(
        &mut self,
        t: &crate::po::Translation,
        source: &str,
        fmt_span: Span,
    ) -> Option<String> {
        match t.get(source) {
            Some(e) if crate::po::same_placeholders(&e.text, source) => Some(e.text.clone()),
            Some(e) => {
                let line = e.line;
                self.warn(
                    "W0437",
                    format!(
                        "the `{}` translation of this text (line {line}) shows other \
                         arguments than the text: written untranslated",
                        t.language
                    ),
                    fmt_span,
                )
                .help
                .push("a translation shows each `{}`, `{n}` and `{name}` of its source".into());
                None
            }
            None => {
                self.warn(
                    "W0436",
                    format!(
                        "no `{}` translation of this text: written untranslated",
                        t.language
                    ),
                    fmt_span,
                );
                None
            }
        }
    }

    /// `tr!` chosen per player: the text in each table, with the arguments
    /// evaluated once, chosen by the viewer's language.
    fn tr_per_player(
        &mut self,
        pp: &'static crate::viewer::PerPlayer,
        source: &str,
        fmt_span: Span,
        args: &[Arg],
    ) -> ExprId {
        if !self.per_player_noted {
            self.per_player_noted = true;
            for n in &pp.notes {
                self.warn("W0438", n.clone(), fmt_span);
            }
        }
        let translations: Vec<Option<String>> = pp
            .choices
            .iter()
            .map(|c| self.translated(c.table, source, fmt_span))
            .collect();
        let (parts, fa) = self.format_source(source, fmt_span, args);
        let mut texts = vec![parts];
        let mut which = Vec::new();
        for t in &translations {
            match t.as_deref().and_then(|t| translation_parts(t, &fa)) {
                Some(p) => {
                    which.push(Some(texts.len()));
                    texts.push(p);
                }
                None => which.push(None),
            }
        }
        let built = self.format_build(texts, &fa);
        let per: Vec<Option<ExprId>> = which.iter().map(|w| w.map(|i| built[i])).collect();
        crate::viewer::select(&mut self.b, &pp.choices, &per, built[0])
    }

    /// The literal text a `format!` or `tr!` starts with, and its span;
    /// `None` after E0430 or E0431.
    fn format_string(&mut self, args: &[Arg], span: Span, mac: &str) -> Option<(String, Span)> {
        let Some(first) = args.first() else {
            self.err("E0430", format!("`{mac}!` requires a format string"), span);
            return None;
        };
        let fmt_span = self.span_of(first.value);
        let ExprKind::Str(s) = self.ast.expr(first.value).kind else {
            self.err(
                "E0431",
                format!("the first argument of `{mac}!` must be a string literal"),
                fmt_span,
            );
            return None;
        };
        Some((self.name(s).to_string(), fmt_span))
    }

    /// The string `text` shows with `args[1..]` in its placeholders.
    /// `fmt_span` is the literal's: a text that is not the literal's
    /// (a translation) is located at the whole literal.
    fn format_text(&mut self, text: &str, fmt_span: Span, args: &[Arg]) -> ExprId {
        let (parts, fa) = self.format_source(text, fmt_span, args);
        self.format_build(vec![parts], &fa)[0]
    }

    /// `text` read as a format string, its arguments `args[1..]` lowered
    /// (each once) and its errors reported.
    fn format_source(
        &mut self,
        text: &str,
        fmt_span: Span,
        args: &[Arg],
    ) -> (Vec<Part>, FormatArgs) {
        let fmt: Vec<char> = text.chars().collect();
        let at = SpansIn::new(self.sm.snippet(fmt_span), &fmt, fmt_span);
        let mut done: Vec<(ExprId, Type)> = Vec::new();
        for a in &args[1..] {
            let mut m = self.mark();
            let e = self.expr(a.value, None);
            self.settle_all(&mut m, &mut done);
            done.push(e);
        }
        let tys: Vec<Type> = done.iter().map(|d| d.1).collect();
        let lowered: Vec<Option<ExprId>> = done.into_iter().map(|d| Some(d.0)).collect();
        let mut used = vec![false; lowered.len()];
        let mut named: Vec<(String, ExprId)> = Vec::new();
        let mut parts = Vec::new();
        let mut buf = String::new();
        let mut next = 0usize;
        // E0433 once per format string.
        let mut missing = false;
        let n = fmt.len();
        let mut i = 0;
        while i < n {
            let c = fmt[i];
            i += 1;
            match c {
                '{' if fmt.get(i) == Some(&'{') => {
                    i += 1;
                    buf.push('{');
                }
                '}' if fmt.get(i) == Some(&'}') => {
                    i += 1;
                    buf.push('}');
                }
                '{' => {
                    let open = i - 1;
                    let Some(close) = fmt[i..].iter().position(|&c| c == '}').map(|k| i + k) else {
                        self.err("E0432", "unclosed `{` in format string", at.span(open, n))
                            .with_help("write `{{` for a literal brace");
                        break;
                    };
                    i = close + 1;
                    if !buf.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut buf)));
                    }
                    // The name or index between the braces, without spaces.
                    let (mut lo, mut hi) = (open + 1, close);
                    while lo < hi && fmt[lo].is_whitespace() {
                        lo += 1;
                    }
                    while hi > lo && fmt[hi - 1].is_whitespace() {
                        hi -= 1;
                    }
                    let inner: String = fmt[lo..hi].iter().collect();
                    let placeholder = at.span(open, close + 1);
                    let arg = if inner.is_empty() {
                        let i = next;
                        next += 1;
                        Some(i)
                    } else if let Ok(i) = inner.parse::<usize>() {
                        Some(i)
                    } else {
                        // Inline variable: `{score}`, located at its own
                        // characters so that the editor renames only them.
                        let sym = self.int.intern(&inner);
                        let (e, _) = self.expr_name_in_format(sym, at.span(lo, hi));
                        named.push((inner, e));
                        parts.push(Part::Named(e));
                        None
                    };
                    if let Some(i) = arg {
                        match lowered.get(i).copied().flatten() {
                            Some(_) => {
                                used[i] = true;
                                parts.push(Part::Arg(i));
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
                                    placeholder,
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
                    self.err("E0434", "unmatched `}` in format string", at.span(i - 1, i))
                        .with_help("write `}}` for a literal brace");
                }
                c => buf.push(c),
            }
        }
        if !buf.is_empty() {
            parts.push(Part::Text(buf));
        }
        for (i, u) in used.iter().enumerate() {
            if !u {
                let sp = self.span_of(args[i + 1].value);
                self.err("E0435", "argument never used in format string", sp);
            }
        }
        let fa = FormatArgs {
            lowered,
            tys,
            named,
        };
        (parts, fa)
    }

    /// The strings `texts` show, their arguments those of `fa`.
    fn format_build(&mut self, texts: Vec<Vec<Part>>, fa: &FormatArgs) -> Vec<ExprId> {
        // An argument shown twice (`{0} {0}`) is one evaluation: a random
        // one is drawn once, into a temporary, as Rust evaluates it once.
        let mut lowered = fa.lowered.clone();
        for i in 0..lowered.len() {
            let twice = texts.iter().any(|t| {
                t.iter()
                    .filter(|p| matches!(p, Part::Arg(k) if *k == i))
                    .count()
                    > 1
            });
            if twice
                && let Some(e) = lowered[i]
                && crate::opt::nondeterministic(&self.b, e)
            {
                let n = self.int.intern("_arg");
                let l = self.new_local(n, fa.tys[i]);
                self.write_local(l, e);
                lowered[i] = Some(self.read_local(l));
            }
        }
        texts
            .into_iter()
            .map(|parts| {
                let mut flat = Vec::new();
                for p in parts {
                    match p {
                        Part::Text(t) => flat.push(Piece::Text(t)),
                        Part::Arg(i) => {
                            if let Some(e) = lowered[i] {
                                self.pieces_of(e, &mut flat, 0);
                            }
                        }
                        Part::Named(e) => self.pieces_of(e, &mut flat, 0),
                    }
                }
                self.build_string(flat)
            })
            .collect()
    }

    fn expr_name_in_format(&mut self, sym: Sym, span: Span) -> (ExprId, Type) {
        self.name_expr(Ident { sym, span }, None)
    }
}

/// A part of a format string: text, the n-th argument, or a variable
/// named in it (`{score}`), already read.
#[derive(Clone, Debug)]
enum Part {
    Text(String),
    Arg(usize),
    Named(ExprId),
}

/// A format string's arguments, lowered once for every text it is shown
/// in: positional (`None` for one that failed to lower), and named.
struct FormatArgs {
    lowered: Vec<Option<ExprId>>,
    tys: Vec<Type>,
    named: Vec<(String, ExprId)>,
}

/// The parts of a translation whose placeholders are its source's
/// (`po::same_placeholders`), with the source's arguments; `None` where
/// it names one the source does not lower (it is then not used).
fn translation_parts(text: &str, fa: &FormatArgs) -> Option<Vec<Part>> {
    let fmt: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut next = 0usize;
    let mut i = 0;
    while i < fmt.len() {
        let c = fmt[i];
        i += 1;
        match c {
            '{' if fmt.get(i) == Some(&'{') => {
                i += 1;
                buf.push('{');
            }
            '}' if fmt.get(i) == Some(&'}') => {
                i += 1;
                buf.push('}');
            }
            '{' => {
                let close = fmt[i..].iter().position(|&c| c == '}')? + i;
                let inner: String = fmt[i..close].iter().collect();
                let inner = inner.trim();
                i = close + 1;
                if !buf.is_empty() {
                    parts.push(Part::Text(std::mem::take(&mut buf)));
                }
                let k = if inner.is_empty() {
                    next += 1;
                    next - 1
                } else if let Ok(k) = inner.parse::<usize>() {
                    k
                } else {
                    let e = fa.named.iter().find(|(n, _)| n == inner)?.1;
                    parts.push(Part::Named(e));
                    continue;
                };
                fa.lowered.get(k).copied().flatten()?;
                parts.push(Part::Arg(k));
            }
            '}' => return None,
            c => buf.push(c),
        }
    }
    if !buf.is_empty() {
        parts.push(Part::Text(buf));
    }
    Some(parts)
}

/// Where the characters of a decoded string literal were written in the
/// source, so that a part of the string (a name in `{name}`, a stray `}`)
/// gets its own span. Escapes make the two differ: `\u{48}` is one
/// character written as six bytes.
struct SpansIn {
    whole: Span,
    /// For each decoded character, its byte range in the literal; `None`
    /// when the literal's source does not decode to the string (it does
    /// not come straight from a string token), so every part gets the
    /// whole literal's span.
    ranges: Option<Vec<std::ops::Range<usize>>>,
}

impl SpansIn {
    fn new(source: &str, decoded: &[char], whole: Span) -> SpansIn {
        let spans = overrust_syntax::lexer::unescape_spans(source);
        let same = spans.len() == decoded.len()
            && spans.iter().zip(decoded).all(|((c, _), d)| c == d)
            && source.len() == whole.len() as usize;
        SpansIn {
            whole,
            ranges: same.then(|| spans.into_iter().map(|(_, r)| r).collect()),
        }
    }

    /// The span of decoded characters `lo..hi`.
    fn span(&self, lo: usize, hi: usize) -> Span {
        match &self.ranges {
            Some(r) if lo < hi && hi <= r.len() => Span::new(
                self.whole.lo + r[lo].start as u32,
                self.whole.lo + r[hi - 1].end as u32,
            ),
            _ => self.whole,
        }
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
    let merged = escape_placeholders(b, merged);
    build_chunk(b, merged)
}

/// Text that reads `{0}`, `{1}` or `{2}` would be a placeholder of the
/// Custom String it lands in (check Q4: `[{0}]` shows `[0]`). Its `{`
/// becomes an argument holding `Custom String("{")`, which is text.
fn escape_placeholders(b: &mut Builder, pieces: Vec<Piece>) -> Vec<Piece> {
    let is_placeholder = |c: &[char], i: usize| {
        c[i] == '{' && matches!(c.get(i + 1), Some('0'..='2')) && c.get(i + 2) == Some(&'}')
    };
    let mut out = Vec::with_capacity(pieces.len());
    for p in pieces {
        let Piece::Text(t) = p else {
            out.push(p);
            continue;
        };
        let c: Vec<char> = t.chars().collect();
        if !(0..c.len()).any(|i| is_placeholder(&c, i)) {
            out.push(Piece::Text(t));
            continue;
        }
        let mut buf = String::new();
        for i in 0..c.len() {
            if is_placeholder(&c, i) {
                if !buf.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut buf)));
                }
                let brace = b.text("{");
                let null = b.null();
                let cs = b.sp.custom_string;
                out.push(Piece::Arg(b.value(cs, &[brace, null, null, null])));
            } else {
                buf.push(c[i]);
            }
        }
        if !buf.is_empty() {
            out.push(Piece::Text(buf));
        }
    }
    out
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
