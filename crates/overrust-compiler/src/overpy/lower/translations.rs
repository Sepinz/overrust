//! OverPy's translated strings (`#!translations`, `_("...")`, `t"..."`),
//! written in one language: the source's, or the one `--translation`
//! gives when `#!translations` lists it. OverPy shows each player their
//! own language; that waits for a run-time language probe (W0915).

use super::*;
use crate::po::{Translation, same_placeholders};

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
                 their own language, which OverRust does not do yet"
            ),
            span,
        )
        .with_help("`--translation FILE.po` writes them in the language of a gettext file"),
    );
    chosen
}

impl Lower<'_> {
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
        let Some(t) = self.translation else {
            return text.to_string();
        };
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
