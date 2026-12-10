//! OverPy's translated strings (`#!translations`, `_("...")`, `t"..."`),
//! written in one language: the source's, or the one `--translation`
//! gives when `#!translations` lists it (W0915). With
//! `--per-player-language` each is chosen for each player among the
//! tables whose languages are listed, the source's text for the others
//! (`crate::viewer`).

use super::*;
use crate::po::{Translation, same_placeholders};
use crate::viewer::PerPlayer;

/// Whether two language codes name the same language: case and `-`/`_`
/// do not matter, and a code names its regional forms (`fr`, `fr-FR`).
pub(super) fn same_language(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.to_ascii_lowercase().replace('-', "_");
    let (a, b) = (norm(a), norm(b));
    let within = |x: &str, y: &str| y.strip_prefix(x).is_some_and(|r| r.starts_with('_'));
    a == b || within(&a, &b) || within(&b, &a)
}

/// The table to write `#!translations`' strings with, and W0915 saying
/// which language they are written in.
pub(super) fn choose<'t>(
    langs: &[String],
    span: Span,
    table: Option<&'t Translation>,
    diags: &mut Diagnostics,
) -> Option<&'t Translation> {
    let source = &langs[0];
    let (chosen, written) = match table {
        Some(t) if langs.iter().any(|l| same_language(l, &t.language)) => {
            (Some(t), format!("in `{}` (`--translation`)", t.language))
        }
        Some(t) => (
            None,
            format!(
                "in `{source}`, the first language listed: `--translation` gives `{}`, \
                 which `#!translations` does not list",
                t.language
            ),
        ),
        None => (None, format!("in `{source}`, the first language listed")),
    };
    diags.push(
        Diagnostic::warning(
            "W0915",
            format!(
                "the translated strings are written {written}; OverPy shows each player \
                 their own language: `--per-player-language` chooses among the tables \
                 for each player"
            ),
            span,
        )
        .with_help("`--translation FILE.po` writes them in the language of a gettext file"),
    );
    chosen
}

/// The tables of `pp` whose languages `#!translations` lists, chosen per
/// player. W0916 for a table it does not list and for a listed language
/// without a table.
pub(super) fn per_player(
    langs: &[String],
    span: Span,
    pp: &PerPlayer,
    diags: &mut Diagnostics,
) -> PerPlayer {
    let source = &langs[0];
    let listed = |t: &Translation| langs.iter().any(|l| same_language(l, &t.language));
    let given: Vec<&'static Translation> = pp
        .choices
        .iter()
        .map(|c| c.table)
        .chain(pp.unused.iter().copied())
        .collect();
    let mut kept = Vec::new();
    for t in given {
        if listed(t) {
            kept.push(t);
        } else {
            diags.push(Diagnostic::warning(
                "W0916",
                format!(
                    "the `{}` table is not used: `#!translations` does not list its language",
                    t.language
                ),
                span,
            ));
        }
    }
    let without: Vec<&str> = langs[1..]
        .iter()
        .filter(|l| !kept.iter().any(|t| same_language(l, &t.language)))
        .map(String::as_str)
        .collect();
    if !without.is_empty() {
        diags.push(Diagnostic::warning(
            "W0916",
            format!(
                "{} {} no table (`--translation`): {} players see the text in `{source}`, the \
                 first language listed",
                without
                    .iter()
                    .map(|l| format!("`{l}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
                if without.len() == 1 { "has" } else { "have" },
                if without.len() == 1 { "its" } else { "their" },
            ),
            span,
        ));
    }
    // A subset of a choice that could be made can be made.
    PerPlayer::plan(&kept).expect("a part of a valid choice")
}

impl Lower<'_> {
    /// The text each viewer sees: `written` (built from the source's text),
    /// or, chosen per player, `build` run again in each table's language.
    /// What a run in another language reports is dropped: the source's run
    /// reported it.
    pub(super) fn per_viewer(
        &mut self,
        written: ExprId,
        build: impl Fn(&mut Self) -> ExprId,
    ) -> ExprId {
        let n = match &self.per_player {
            Some(pp) if self.lang.is_none() => pp.choices.len(),
            _ => return written,
        };
        let mut texts = Vec::with_capacity(n);
        for k in 0..n {
            let saved = std::mem::take(&mut *self.diags);
            self.lang = Some(k);
            let t = build(self);
            self.lang = None;
            *self.diags = saved;
            texts.push(Some(t));
        }
        let choices = self.per_player.as_ref().map(|p| p.choices.clone());
        let choices = choices.unwrap_or_default();
        crate::viewer::select(&mut self.b, &choices, &texts, written)
    }

    /// The text of a translated string: its translation in the table
    /// chosen, else itself (W0436 where the table lacks it, W0437 where
    /// the translation shows other arguments). Without `#!translations`
    /// a translated string is refused, as OverPy refuses it.
    pub(super) fn translated(&mut self, text: &str, span: Span) -> String {
        self.translated_in(None, text, span)
    }

    /// [`Self::translated`] in a gettext context (`msgctxt`).
    fn translated_in(&mut self, context: Option<&str>, text: &str, span: Span) -> String {
        if !self.translating {
            self.err("E0973", super::call::TRANSLATION, span);
            return text.to_string();
        }
        if let Some(pp) = &self.per_player {
            // Building one table's text: reported when the source's was.
            if let Some(k) = self.lang {
                let t = pp.choices[k].table;
                return match t.get_in(context, text) {
                    Some(e) if same_placeholders(&e.text, text) => e.text.clone(),
                    _ => text.to_string(),
                };
            }
            let tables: Vec<&'static Translation> = pp.choices.iter().map(|c| c.table).collect();
            if !self.per_player_noted {
                self.per_player_noted = true;
                for n in pp.notes.clone() {
                    self.warn("W0438", n, span);
                }
            }
            for t in tables {
                self.check_translation(t, context, text, span);
            }
            return text.to_string();
        }
        let Some(t) = self.translation else {
            return text.to_string();
        };
        self.check_translation(t, context, text, span)
    }

    /// `text`'s translation in `t`, or `text` (W0436 where `t` lacks it,
    /// W0437 where it shows other arguments).
    fn check_translation(
        &mut self,
        t: &Translation,
        context: Option<&str>,
        text: &str,
        span: Span,
    ) -> String {
        match t.get_in(context, text) {
            Some(e) if same_placeholders(&e.text, text) => e.text.clone(),
            Some(e) => {
                let msg = format!(
                    "the `{}` translation of this text (line {}) shows other arguments than \
                     the text: written untranslated",
                    t.language, e.line
                );
                self.warn("W0437", msg, span);
                text.to_string()
            }
            None => {
                let msg = format!(
                    "no `{}` translation of this text: written untranslated",
                    t.language
                );
                self.warn("W0436", msg, span);
                text.to_string()
            }
        }
    }
}

/// A string `_(...)` translates: its prefixes (without `t`), its text
/// translated, and an f-string's fields.
pub(super) struct Underscored {
    pub prefix: String,
    pub text: String,
    pub fargs: Vec<ast::Expr>,
}

impl Lower<'_> {
    /// `_("text")` or `_("context", "text")`, OverPy's other way of
    /// writing `t"text"` (with a gettext context): the string, translated.
    /// Each argument is a string literal or a macro that is one. `None`
    /// for anything else (`_` is then refused as an unknown function).
    pub(super) fn underscore_string(&mut self, e: &ast::Expr) -> Option<Underscored> {
        let (context, prefix, text, fargs) = self.underscore_parts(e)?;
        let text = self.translated_in(context.as_deref(), &text, e.span);
        Some(Underscored {
            prefix,
            text,
            fargs,
        })
    }

    /// The parts of `_(...)` before it is translated (nothing is
    /// reported): the context, the prefixes, the text, the f-string's
    /// fields.
    #[allow(clippy::type_complexity)]
    pub(super) fn underscore_parts(
        &self,
        e: &ast::Expr,
    ) -> Option<(Option<String>, String, String, Vec<ast::Expr>)> {
        let E::Call(callee, args) = &e.k else {
            return None;
        };
        let E::Name(n) = &callee.k else { return None };
        if &**n != "_" || args.iter().any(|a| a.name.is_some()) {
            return None;
        }
        let (context, arg) = match args.as_slice() {
            [a] => (None, a),
            [c, a] => {
                let (p, c, f) = self.literal_string(&c.value, 0)?;
                if !p.is_empty() || !f.is_empty() {
                    return None;
                }
                (Some(c), a)
            }
            _ => return None,
        };
        let (prefix, text, fargs) = self.literal_string(&arg.value, 0)?;
        if prefix.contains('l') || prefix.contains('t') {
            return None;
        }
        Some((context, prefix, text, fargs))
    }

    /// A string literal, or a macro without parameters that is one.
    fn literal_string(
        &self,
        e: &ast::Expr,
        depth: u32,
    ) -> Option<(String, String, Vec<ast::Expr>)> {
        match &e.k {
            E::Str {
                prefix,
                text,
                fargs,
            } => Some((prefix.to_string(), text.to_string(), fargs.clone())),
            E::Name(n) if depth < 8 => {
                let m = self.find_macro(n, false, None)?;
                match (&m.params, &m.body) {
                    (None, MacroBody::Expr(b)) => self.literal_string(b, depth + 1),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}
