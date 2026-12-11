//! `strVisualLength`, `spacesForLength`, `spacesForString` and
//! `createCasedProgressBarIwt` (Phase II D4), worked out when compiling from
//! the measured width table in `overpy/widths.rs`.
//!
//! The interface is OverPy 9.7's (observed as a black box, see
//! `docs/qualification/phase2-D4-widths.md`): each takes literals, so each
//! is a value known when compiling. The numbers are not OverPy's: they come
//! from the table, and a character the table lacks is an error (E0977), never
//! a guess.

use super::expr::placeholder;
use super::*;
use crate::lower::strings::{Piece, build_string};
use crate::overpy::widths;

/// An argument that must be a literal, a count out of range, or a result
/// that is too long.
const NOT_LITERAL: &str = "E0984";
const MISSING_WIDTH: &str = "E0977";

/// How many macro expansions deep a literal is looked for.
const MACRO_DEPTH: usize = 16;

/// `createCasedProgressBarIwt`: its keyword names, in order, and the
/// parameter of `Create Progress Bar In-World Text` each one fills (the
/// first, the number of texts, fills none).
const CASED_NAMES: [&str; 9] = [
    "textCount",
    "visibleTo",
    "text",
    "position",
    "scale",
    "clipping",
    "textColor",
    "reevaluation",
    "nonTeamSpectators",
];
const CASED_TARGETS: [usize; 9] = [usize::MAX, 0, 2, 3, 4, 5, 7, 8, 9];

/// What `createCasedProgressBarIwt` leaves out is what OverPy writes
/// (observed), not the editor's defaults; the first row is the progress
/// bar's own colour, which the function does not take.
const CASED_DEFAULTS: [(usize, &str); 5] = [
    (5, "Do Not Clip"),
    (6, "Color(White)"),
    (7, "Color(White)"),
    (8, "Visible To Position Values and Color"),
    (9, "Default Visibility"),
];

/// OverPy draws a lowercase letter with another glyph: `a` to `z` are the
/// full-width `ａ` to `ｚ`, except `i`, `j` and `l`.
fn look_alike(c: char) -> char {
    match c {
        'i' => '\u{456}',
        'j' => '\u{458}',
        'l' => 'I',
        c => char::from_u32(0xFF41 + (c as u32 - 'a' as u32)).unwrap_or(c),
    }
}

/// The first ASCII lowercase letter of a piece of text, outside the colour
/// tags `<fgRRGGBBAA>` and `</fg>`, which OverPy leaves as they are
/// (observed, with the digits in either case; other tags are laid out as
/// text).
fn lowercase_in_text(text: &str) -> Option<char> {
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(r) = rest.strip_prefix("</fg>") {
            rest = r;
        } else if let Some(r) = colour_tag(rest) {
            rest = r;
        } else if c.is_ascii_lowercase() {
            return Some(c);
        } else {
            rest = &rest[c.len_utf8()..];
        }
    }
    None
}

/// `rest` after a leading `<fg` + 8 hexadecimal digits (either case) + `>`.
fn colour_tag(rest: &str) -> Option<&str> {
    let r = rest.strip_prefix("<fg")?;
    let (hex, r) = r.split_at_checked(8)?;
    let r = r.strip_prefix('>')?;
    hex.bytes().all(|b| b.is_ascii_hexdigit()).then_some(r)
}

/// A piece of the text of a cased bar: text as it is written, or a field
/// with the value of a format argument that is not a literal.
enum Tok {
    Text(String),
    Field(ExprId),
}

/// A format argument: a literal, substituted into the text before it is
/// laid out (as OverPy does), or a value left as a field.
enum Arg {
    Lit(String),
    Field(ExprId),
}

/// A number as OverPy writes it into a text: whole numbers plainly, others
/// to two decimals (observed: 1.5 is `1.50`, 12.125 `12.13`, 0.001 `0`).
fn number_text(x: f64) -> Option<String> {
    if !x.is_finite() || x.abs() >= 1e9 {
        return None;
    }
    let scaled = (x.abs() * 100.0).round() as u64;
    if scaled == 0 {
        return Some("0".into());
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let (whole, frac) = (scaled / 100, scaled % 100);
    Some(if frac == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{frac:02}")
    })
}

/// The pieces of a template: `{{` and `}}` stay doubled (as OverPy writes
/// them), `{}` and `{n}` are fields, and any other brace is text (OverPy
/// lays `{abc}` out as text, observed).
fn split_template(template: &str, args: &[Arg]) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = template.chars().collect();
    let (mut toks, mut buf, mut next, mut i) = (Vec::new(), String::new(), 0usize, 0usize);
    while i < c.len() {
        let field = (c[i] == '{' && c.get(i + 1) != Some(&'{'))
            .then(|| c[i + 1..].iter().position(|&x| x == '}'))
            .flatten()
            .map(|n| (c[i + 1..i + 1 + n].iter().collect::<String>(), n))
            .filter(|(inner, _)| inner.bytes().all(|b| b.is_ascii_digit()));
        if (c[i] == '{' || c[i] == '}') && c.get(i + 1) == Some(&c[i]) {
            buf.push(c[i]);
            buf.push(c[i]);
            i += 2;
        } else if let Some((inner, n)) = field {
            let k = if inner.is_empty() {
                next += 1;
                next - 1
            } else {
                inner.parse().unwrap_or(usize::MAX)
            };
            match args.get(k) {
                Some(Arg::Lit(s)) => buf.push_str(s),
                Some(Arg::Field(e)) => {
                    if !buf.is_empty() {
                        toks.push(Tok::Text(std::mem::take(&mut buf)));
                    }
                    toks.push(Tok::Field(*e));
                }
                None => {
                    let plural = if k == 0 { "" } else { "s" };
                    return Err(format!(
                        "the text needs {} argument{plural} (it uses `{{{k}}}`), but {} given",
                        k.saturating_add(1),
                        args.len()
                    ));
                }
            }
            i += n + 2;
        } else {
            buf.push(c[i]);
            i += 1;
        }
    }
    if !buf.is_empty() {
        toks.push(Tok::Text(buf));
    }
    Ok(toks)
}

/// `U+0041` and, where it prints, the character.
fn describe(c: char) -> String {
    if c.is_control() || c.is_whitespace() || c == '\u{ad}' || c == '\u{200b}' {
        format!("U+{:04X}", c as u32)
    } else {
        format!("`{c}` (U+{:04X})", c as u32)
    }
}

impl Lower<'_> {
    /// The expression `e` stands for, with macros expanded.
    fn through_macros(&mut self, e: &ast::Expr) -> ast::Expr {
        let mut cur = e.clone();
        for _ in 0..MACRO_DEPTH {
            match self.macro_target(&cur) {
                Some(x) => cur = x,
                None => break,
            }
        }
        cur
    }

    /// The text of a string literal, as it is written (prefixes applied),
    /// for a function that works from the text when compiling.
    fn width_text(&mut self, n: &str, e: &ast::Expr) -> Option<String> {
        let e = self.through_macros(e);
        let E::Str {
            prefix,
            text,
            fargs,
        } = &e.k
        else {
            self.err(
                NOT_LITERAL,
                format!(
                    "the text of `{n}` must be a literal string: it is worked out when compiling"
                ),
                e.span,
            );
            return None;
        };
        if !fargs.is_empty() || prefix.contains('l') || prefix.contains('t') {
            self.err(
                NOT_LITERAL,
                format!(
                    "the text of `{n}` must be a literal string, without values or translation"
                ),
                e.span,
            );
            return None;
        }
        let text = self.prefixed_text(prefix, text, e.span);
        if let Some(k) = placeholder(&text) {
            self.err(
                "E0947",
                format!("the string uses argument {k}, but no arguments were given"),
                e.span,
            );
            return None;
        }
        if text.contains('\n') || text.contains('\r') {
            self.err(
                NOT_LITERAL,
                format!("the text of `{n}` must not have newlines (OverPy refuses them too)"),
                e.span,
            );
            return None;
        }
        Some(text)
    }

    /// A number known when compiling: a literal, arithmetic on literals, a
    /// macro for one, or `strVisualLength` of a literal text.
    fn literal_number(&mut self, n: &str, what: &str, e: &ast::Expr) -> Option<f64> {
        let e = self.through_macros(e);
        let not = |l: &mut Self| {
            l.err(
                NOT_LITERAL,
                format!(
                    "the {what} of `{n}` must be a literal number: it is worked out when compiling"
                ),
                e.span,
            );
            None
        };
        match &e.k {
            E::Num(x) => Some(*x),
            E::Unary("-", x) => self.literal_number(n, what, x).map(|v| -v),
            E::Unary("+", x) => self.literal_number(n, what, x),
            E::Binary(op @ ("+" | "-" | "*" | "/" | "%" | "**"), l, r) => {
                let a = self.literal_number(n, what, l)?;
                let b = self.literal_number(n, what, r)?;
                Some(match *op {
                    "+" => a + b,
                    "-" => a - b,
                    "*" => a * b,
                    // The Workshop computes x / 0 as 0.
                    "/" if b == 0.0 => 0.0,
                    "/" => a / b,
                    "%" if b == 0.0 => 0.0,
                    "%" => a % b,
                    _ => a.powf(b),
                })
            }
            E::Call(f, args) if matches!(&f.k, E::Name(m) if &**m == "strVisualLength") => {
                self.visual_length_of(args, e.span)
            }
            _ => not(self),
        }
    }

    /// The one argument of `n`, positional or named `name`.
    fn one_arg<'a>(
        &mut self,
        n: &str,
        name: &str,
        args: &'a [ast::Arg],
        span: Span,
    ) -> Option<&'a ast::Expr> {
        match args {
            [] => {
                self.err("E0955", format!("`{n}` needs its `{name}`"), span);
                None
            }
            [a] => match &a.name {
                Some(k) if &**k != name => {
                    self.err(
                        "E0955",
                        format!("`{n}` has no argument `{k}` (it has `{name}`)"),
                        a.value.span,
                    );
                    None
                }
                _ => Some(&a.value),
            },
            _ => {
                self.err(
                    "E0955",
                    format!("`{n}` takes 1 argument, but {} were given", args.len()),
                    span,
                );
                None
            }
        }
    }

    /// The width of a character the table lacks.
    fn no_width(&mut self, n: &str, c: char, span: Span) {
        let d = Diagnostic::error(
            MISSING_WIDTH,
            format!("`{n}`: the width of {} has not been measured", describe(c)),
            span,
        )
        .with_note(format!(
            "OverRust has the widths of {} characters of the game's HUD text font, read in game on 2026-12-11; it does not guess the others",
            widths::len()
        ))
        .with_help("use characters that are measured (verify/widths/observed/widths.tsv), or write the padding or number out");
        self.diags.push(d);
    }

    /// `strVisualLength("...")` as a number (None after an error).
    fn visual_length_of(&mut self, args: &[ast::Arg], span: Span) -> Option<f64> {
        let a = self.one_arg("strVisualLength", "text", args, span)?;
        let text = self.width_text("strVisualLength", a)?;
        match widths::visual_length(&text) {
            Ok(w) => Some(widths::rounded(w)),
            Err(c) => {
                self.no_width("strVisualLength", c, a.span);
                None
            }
        }
    }

    /// A string of `text`, as a plain literal is written.
    fn plain_string(&mut self, text: &str) -> ExprId {
        let pieces = self.tag_pieces(vec![Piece::Text(text.to_string())]);
        build_string(&mut self.b, pieces)
    }

    /// `strVisualLength`, `spacesForString` and `spacesForLength`.
    pub(super) fn width_value(&mut self, n: &str, args: &[ast::Arg], span: Span) -> ExprId {
        let out = match n {
            "strVisualLength" => self.visual_length_of(args, span).map(|w| self.b.num(w)),
            "spacesForString" => self.spaces_for_string(args, span),
            _ => self.spaces_for_length(args, span),
        };
        out.unwrap_or_else(|| self.b.null())
    }

    fn spaces_for_string(&mut self, args: &[ast::Arg], span: Span) -> Option<ExprId> {
        let a = self.one_arg("spacesForString", "text", args, span)?;
        let text = self.width_text("spacesForString", a)?;
        match widths::pad_for_string(&text) {
            Ok(p) => self.padding("spacesForString", &p, a.span),
            Err(c) => {
                self.no_width("spacesForString", c, a.span);
                None
            }
        }
    }

    fn spaces_for_length(&mut self, args: &[ast::Arg], span: Span) -> Option<ExprId> {
        let a = self.one_arg("spacesForLength", "length", args, span)?;
        let x = self.literal_number("spacesForLength", "length", a)?;
        if !x.is_finite() {
            self.err(
                NOT_LITERAL,
                "the length of `spacesForLength` must be a finite number",
                a.span,
            );
            return None;
        }
        if x > (widths::MAX_PADDING as f64) * widths::EM {
            let max = widths::MAX_PADDING;
            self.err(
                NOT_LITERAL,
                format!("a padding of {x} would be more than {max} characters"),
                a.span,
            );
            return None;
        }
        self.padding("spacesForLength", &widths::pad_for_length(x), a.span)
    }

    fn padding(&mut self, n: &str, p: &widths::Padding, span: Span) -> Option<ExprId> {
        if p.text.chars().count() > widths::MAX_PADDING {
            let max = widths::MAX_PADDING;
            self.err(
                NOT_LITERAL,
                format!("the padding of `{n}` would be more than {max} characters"),
                span,
            );
            return None;
        }
        Some(self.plain_string(&p.text))
    }

    /// `createCasedProgressBarIwt(textCount, visibleTo, text, position,
    /// scale, clipping, textColor, reevaluation, nonTeamSpectators)`: one
    /// `Create Progress Bar In-World Text` for each of `textCount` (2 to 6,
    /// 3 if left out), the k-th with the value k, as OverPy writes them.
    /// What OverPy puts in each text is the string laid out in rows of
    /// look-alike glyphs for its lowercase letters; those are not measured,
    /// so a text with a lowercase letter is refused (E0977), and any other
    /// text is the same in each row, followed by a soft hyphen (observed).
    pub(super) fn cased_bar(&mut self, args: &[ast::Arg], span: Span, out: &mut Vec<Stmt>) {
        const N: &str = "createCasedProgressBarIwt";
        let id = self.act("create_progress_bar_in_world_text");
        let params = catalog().action(id).params.clone();
        let mut given: Vec<Option<&ast::Expr>> = vec![None; CASED_NAMES.len()];
        let mut positional = 0;
        for a in args {
            let at = match &a.name {
                None => {
                    positional += 1;
                    positional - 1
                }
                Some(name) => match CASED_NAMES.iter().position(|k| *k == &**name) {
                    Some(at) => at,
                    None => {
                        let all = CASED_NAMES.join(", ");
                        let m = format!("`{N}` has no argument `{name}` (it has {all})");
                        self.err("E0955", m, a.value.span);
                        return;
                    }
                },
            };
            if at >= CASED_NAMES.len() || given[at].is_some() {
                let m = if at >= CASED_NAMES.len() {
                    format!("`{N}` takes at most {} arguments", CASED_NAMES.len())
                } else {
                    format!("`{}` of `{N}` is given twice", CASED_NAMES[at])
                };
                self.err("E0955", m, a.value.span);
                return;
            }
            given[at] = Some(&a.value);
        }
        for at in [2, 3, 4] {
            if given[at].is_none() {
                self.err(
                    "E0955",
                    format!("`{N}` needs its `{}`", CASED_NAMES[at]),
                    span,
                );
                return;
            }
        }
        let Some(count) = self.cased_count(given[0]) else {
            return;
        };
        let text_span = given[2].map_or(span, |t| t.span);
        let Some(toks) = given[2].and_then(|t| self.cased_template(t)) else {
            return;
        };
        for t in &toks {
            if let Tok::Text(s) = t
                && let Some(c) = lowercase_in_text(s)
            {
                self.cased_lowercase(c, text_span);
                return;
            }
        }
        let row_text = toks;
        let mut xs: Vec<Option<ExprId>> = vec![None; params.len()];
        for at in 1..CASED_NAMES.len() {
            if at == 2 {
                continue;
            }
            if let Some(e) = given[at] {
                let k = CASED_TARGETS[at];
                xs[k] = Some(self.expr(e, params[k].ty));
            }
        }
        for (k, x) in xs.iter_mut().enumerate() {
            if x.is_none() {
                let d = CASED_DEFAULTS.iter().find(|(i, _)| *i == k).map(|d| d.1);
                let d = d.or(params[k].default);
                *x = d.and_then(|t| crate::defaults::lower_default(&mut self.b, t, params[k].ty));
            }
        }
        let null = self.b.null();
        for row in 0..count {
            let mut row_xs: Vec<ExprId> = xs.iter().map(|x| x.unwrap_or(null)).collect();
            row_xs[1] = self.b.num(row as f64);
            row_xs[2] = self.cased_row(&row_text);
            self.push_action(id, row_xs, span, out);
        }
    }

    /// The number of texts: a literal whole number from 2 to 6.
    fn cased_count(&mut self, e: Option<&ast::Expr>) -> Option<usize> {
        let Some(e) = e else {
            return Some(3);
        };
        let x = self.literal_number("createCasedProgressBarIwt", "number of texts", e)?;
        if x.fract() != 0.0 || !(2.0..=6.0).contains(&x) {
            self.err(
                NOT_LITERAL,
                "the number of texts of `createCasedProgressBarIwt` must be between 2 and 6",
                e.span,
            );
            return None;
        }
        Some(x as usize)
    }

    /// The text of `createCasedProgressBarIwt`: a string literal, an
    /// f-string, or a literal's `.format(...)` (OverPy accepts these,
    /// observed). Literal arguments (strings, numbers, `null`) are put into
    /// the text; the others stay fields.
    fn cased_template(&mut self, e: &ast::Expr) -> Option<Vec<Tok>> {
        const N: &str = "createCasedProgressBarIwt";
        let e = self.through_macros(e);
        let (str_expr, call_args): (&ast::Expr, Option<&[ast::Arg]>) = match &e.k {
            E::Call(f, args) => match &f.k {
                E::Member(obj, m) if &**m == "format" && matches!(obj.k, E::Str { .. }) => {
                    (&**obj, Some(args))
                }
                _ => (&e, None),
            },
            _ => (&e, None),
        };
        let E::Str {
            prefix,
            text,
            fargs,
        } = &str_expr.k
        else {
            self.err(
                NOT_LITERAL,
                format!(
                    "the text of `{N}` must be a string literal, or one with `.format(...)`: its rows are written when compiling"
                ),
                e.span,
            );
            return None;
        };
        if prefix.contains('l')
            || prefix.contains('t')
            || (call_args.is_some() && !fargs.is_empty())
        {
            self.err(
                NOT_LITERAL,
                format!("the text of `{N}` must be a plain string literal (a prefix `l` or `t` is not worked out when compiling)"),
                e.span,
            );
            return None;
        }
        let template = self.prefixed_text(prefix, text, str_expr.span);
        if template.contains('\r') {
            self.err(
                NOT_LITERAL,
                format!("the text of `{N}` must not have carriage returns"),
                e.span,
            );
            return None;
        }
        let values: Vec<&ast::Expr> = if prefix.contains('f') {
            fargs.iter().collect()
        } else {
            call_args
                .unwrap_or_default()
                .iter()
                .map(|a| &a.value)
                .collect()
        };
        let args: Vec<Arg> = values.into_iter().map(|v| self.cased_arg(v)).collect();
        match split_template(&template, &args) {
            Ok(t) => Some(t),
            Err(m) => {
                self.err("E0947", m, e.span);
                None
            }
        }
    }

    /// A format argument of the cased bar's text: a string, a number or
    /// `null` known when compiling is a literal.
    fn cased_arg(&mut self, v: &ast::Expr) -> Arg {
        let v = self.through_macros(v);
        match &v.k {
            E::Str {
                prefix,
                text,
                fargs,
            } if fargs.is_empty() && !prefix.contains('l') && !prefix.contains('t') => {
                Arg::Lit(self.prefixed_text(prefix, text, v.span))
            }
            E::Name(n) if &**n == "null" => Arg::Lit("0".into()),
            _ => match self.quiet_number(&v).and_then(number_text) {
                Some(s) => Arg::Lit(s),
                None => Arg::Field(self.expr(&v, Ty::ANY)),
            },
        }
    }

    /// A number made of literals, or None, with no error either way.
    fn quiet_number(&mut self, e: &ast::Expr) -> Option<f64> {
        let e = self.through_macros(e);
        match &e.k {
            E::Num(x) => Some(*x),
            E::Unary("-", x) => self.quiet_number(x).map(|v| -v),
            E::Unary("+", x) => self.quiet_number(x),
            E::Binary(op @ ("+" | "-" | "*" | "/" | "%" | "**"), l, r) => {
                let (a, b) = (self.quiet_number(l)?, self.quiet_number(r)?);
                Some(match *op {
                    "+" => a + b,
                    "-" => a - b,
                    "*" => a * b,
                    "/" if b == 0.0 => 0.0,
                    "/" => a / b,
                    "%" if b == 0.0 => 0.0,
                    "%" => a % b,
                    _ => a.powf(b),
                })
            }
            _ => None,
        }
    }

    /// The text of a row: each line followed by a soft hyphen, and a line
    /// break written as two spaces, the break and two spaces (observed).
    fn cased_row(&mut self, toks: &[Tok]) -> ExprId {
        let mut pieces = Vec::new();
        for t in toks {
            match t {
                Tok::Text(s) => pieces.push(Piece::Text(s.replace('\n', "  \u{ad}\n  "))),
                Tok::Field(a) => crate::lower::strings::pieces_of(&self.b, *a, &mut pieces, 0),
            }
        }
        pieces.push(Piece::Text("\u{ad}".into()));
        let pieces = self.tag_pieces(pieces);
        build_string(&mut self.b, pieces)
    }

    fn cased_lowercase(&mut self, c: char, span: Span) {
        let glyph = look_alike(c);
        let d = Diagnostic::error(
            MISSING_WIDTH,
            format!(
                "`createCasedProgressBarIwt` draws the lowercase letter `{c}` with {} and places it by its width, which has not been measured",
                describe(glyph)
            ),
            span,
        )
        .with_note(
            "OverPy lays a text with lowercase letters out in several rows of look-alike glyphs, spaced by their widths; the HUD font draws capitals, so only the text without lowercase letters (capitals, digits, symbols) is written, as OverPy writes it",
        )
        .with_help("write the text in capitals, or lay out the rows by hand with `createProgressBarInWorldText`");
        self.diags.push(d);
    }
}
