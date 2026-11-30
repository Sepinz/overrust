//! Diagnostics: collection and rustc-style rendering.

use crate::source::{SourceMap, Span};
use std::fmt::Write as _;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Severity {
    Note,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    /// Stable code such as `E0101`; documented in `docs/diagnostics.md`.
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    /// Message attached to the primary span (may be empty).
    pub label: String,
    pub secondary: Vec<Label>,
    pub notes: Vec<String>,
    pub help: Vec<String>,
    /// How sure a static-analysis finding is (`proven`, `possible`,
    /// `heuristic`); `None` for every other diagnostic.
    pub confidence: Option<&'static str>,
}

impl Diagnostic {
    pub fn new(severity: Severity, code: &'static str, msg: impl Into<String>, span: Span) -> Self {
        Diagnostic {
            severity,
            code,
            message: msg.into(),
            span,
            label: String::new(),
            secondary: Vec::new(),
            notes: Vec::new(),
            help: Vec::new(),
            confidence: None,
        }
    }
    pub fn error(code: &'static str, msg: impl Into<String>, span: Span) -> Self {
        Self::new(Severity::Error, code, msg, span)
    }
    pub fn warning(code: &'static str, msg: impl Into<String>, span: Span) -> Self {
        Self::new(Severity::Warning, code, msg, span)
    }
    pub fn with_label(mut self, l: impl Into<String>) -> Self {
        self.label = l.into();
        self
    }
    pub fn with_secondary(mut self, span: Span, l: impl Into<String>) -> Self {
        self.secondary.push(Label {
            span,
            message: l.into(),
        });
        self
    }
    pub fn with_note(mut self, n: impl Into<String>) -> Self {
        self.notes.push(n.into());
        self
    }
    pub fn with_help(mut self, h: impl Into<String>) -> Self {
        self.help.push(h.into());
        self
    }
    pub fn with_confidence(mut self, c: &'static str) -> Self {
        self.confidence = Some(c);
        self
    }
}

/// Accumulates diagnostics. Cheap to create; append-only.
#[derive(Default, Debug)]
pub struct Diagnostics {
    pub list: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn new() -> Self {
        Self::default()
    }
    #[inline]
    pub fn push(&mut self, d: Diagnostic) {
        self.list.push(d);
    }
    pub fn error(&mut self, code: &'static str, msg: impl Into<String>, span: Span) {
        self.push(Diagnostic::error(code, msg, span));
    }
    pub fn has_errors(&self) -> bool {
        self.list.iter().any(|d| d.severity == Severity::Error)
    }
    pub fn error_count(&self) -> usize {
        self.list
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    }
    pub fn warning_count(&self) -> usize {
        self.list
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count()
    }
    pub fn extend(&mut self, other: Diagnostics) {
        self.list.extend(other.list);
    }
    /// Removes repeated diagnostics (same code, span and message), keeping
    /// the first. Inlining reports an error once per call site otherwise.
    pub fn dedup(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.list
            .retain(|d| seen.insert((d.code, d.span.lo, d.span.hi, d.message.clone())));
    }
    /// Sorts by position for stable, readable output.
    pub fn sort(&mut self) {
        self.list.sort_by_key(|d| (d.span.lo, d.span.hi));
    }
}

/// Rendering options.
#[derive(Clone, Copy, Default)]
pub struct RenderOptions {
    pub color: bool,
}

struct Style {
    on: bool,
}
impl Style {
    fn wrap(&self, code: &str, s: &str, out: &mut String) {
        if self.on {
            let _ = write!(out, "\x1b[{code}m{s}\x1b[0m");
        } else {
            out.push_str(s);
        }
    }
}

/// Renders a diagnostic in a format modelled on rustc's:
///
/// ```text
/// error[E0201]: unknown function `foo`
///   --> main.ovr:3:5
///    |
///  3 |     foo(1);
///    |     ^^^ not found
///    |
///    = help: did you mean `floor`?
/// ```
pub fn render(d: &Diagnostic, sm: &SourceMap, opts: RenderOptions) -> String {
    let st = Style { on: opts.color };
    let mut out = String::with_capacity(256);
    let (sev, sev_color) = match d.severity {
        Severity::Error => ("error", "1;31"),
        Severity::Warning => ("warning", "1;33"),
        Severity::Note => ("note", "1;36"),
    };
    let head = if d.code.is_empty() {
        sev.to_string()
    } else {
        format!("{sev}[{}]", d.code)
    };
    st.wrap(sev_color, &head, &mut out);
    match d.confidence {
        Some(c) => st.wrap("1", &format!(" {c}: {}", d.message), &mut out),
        None => st.wrap("1", &format!(": {}", d.message), &mut out),
    }
    out.push('\n');

    let mut spans: Vec<(Span, &str, bool)> = vec![(d.span, d.label.as_str(), true)];
    for l in &d.secondary {
        spans.push((l.span, l.message.as_str(), false));
    }

    let Some(fid) = sm.lookup(d.span.lo) else {
        for n in &d.notes {
            let _ = writeln!(out, "  = note: {n}");
        }
        for h in &d.help {
            let _ = writeln!(out, "  = help: {h}");
        }
        return out;
    };
    let file = sm.file(fid);
    let (pl, pc) = file.line_col(d.span.lo - file.base);

    // Gutter width from the largest line number shown.
    let max_line = spans
        .iter()
        .filter_map(|(s, _, _)| sm.lookup(s.lo).filter(|f| *f == fid).map(|_| s))
        .map(|s| file.line_col(s.lo - file.base).0 + 1)
        .max()
        .unwrap_or(pl + 1);
    let gw = max_line.to_string().len();
    let pad = " ".repeat(gw);

    st.wrap("1;34", &format!("{pad}--> "), &mut out);
    let _ = writeln!(out, "{}:{}:{}", file.name, pl + 1, pc + 1);
    st.wrap("1;34", &format!("{pad} |"), &mut out);
    out.push('\n');

    // Group spans by line (only single-file spans shown in the snippet).
    let mut by_line: Vec<(usize, usize, usize, &str, bool)> = Vec::new();
    for (s, msg, primary) in &spans {
        if sm.lookup(s.lo) != Some(fid) {
            continue;
        }
        let (l, c) = file.line_col(s.lo - file.base);
        let line_len = file.line_text(l).len();
        let (el, ec) = file.line_col(s.hi.max(s.lo) - file.base);
        let end_col = if el == l {
            ec.max(c + 1)
        } else {
            line_len.max(c + 1)
        };
        by_line.push((l, c, end_col, msg, *primary));
    }
    by_line.sort_by_key(|x| (x.0, x.1));

    let mut last_line: Option<usize> = None;
    for &(l, c, e, msg, primary) in &by_line {
        if last_line != Some(l) {
            if let Some(prev) = last_line
                && l > prev + 1
            {
                st.wrap("1;34", "...", &mut out);
                out.push('\n');
            }
            st.wrap("1;34", &format!("{:>gw$} | ", l + 1), &mut out);
            let _ = writeln!(out, "{}", expand_tabs(file.line_text(l)));
        }
        last_line = Some(l);
        let line_text = file.line_text(l);
        let col = display_width(&line_text[..c.min(line_text.len())]);
        let width = display_width(line_text.get(c..e.min(line_text.len())).unwrap_or(" ")).max(1);
        st.wrap("1;34", &format!("{pad} | "), &mut out);
        out.push_str(&" ".repeat(col));
        let (ch, color) = if primary {
            ('^', sev_color)
        } else {
            ('-', "1;34")
        };
        let mut marks: String = std::iter::repeat_n(ch, width).collect();
        if !msg.is_empty() {
            marks.push(' ');
            marks.push_str(msg);
        }
        st.wrap(color, &marks, &mut out);
        out.push('\n');
    }

    if !d.notes.is_empty() || !d.help.is_empty() {
        st.wrap("1;34", &format!("{pad} |"), &mut out);
        out.push('\n');
    }
    for n in &d.notes {
        st.wrap("1;34", &format!("{pad} = "), &mut out);
        st.wrap("1", "note", &mut out);
        let _ = writeln!(out, ": {n}");
    }
    for h in &d.help {
        st.wrap("1;34", &format!("{pad} = "), &mut out);
        st.wrap("1", "help", &mut out);
        let _ = writeln!(out, ": {h}");
    }
    out
}

fn expand_tabs(s: &str) -> String {
    s.replace('\t', "    ")
}

fn display_width(s: &str) -> usize {
    s.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

/// Edit distance for "did you mean" suggestions: insertions, deletions,
/// substitutions and swaps of two neighbouring characters (`Rigth`)
/// each count one; a difference only in case counts nothing.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().map(|c| c.to_ascii_lowercase()).collect();
    let b: Vec<char> = b.chars().map(|c| c.to_ascii_lowercase()).collect();
    // Rows i-2, i-1 and i of the table.
    let mut prev2: Vec<usize> = vec![0; b.len() + 1];
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 0..a.len() {
        cur[0] = i + 1;
        for j in 0..b.len() {
            let cost = usize::from(a[i] != b[j]);
            let mut d = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
            if i > 0 && j > 0 && a[i] == b[j - 1] && a[i - 1] == b[j] {
                d = d.min(prev2[j - 1] + 1);
            }
            cur[j + 1] = d;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Best "did you mean" candidate, if any is close enough: the nearest by
/// edit distance, else the shortest candidate that starts with `name`
/// (`All` suggests `AllTeams`).
pub fn suggest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let max = (name.len() / 3).max(1);
    let cands: Vec<&'a str> = candidates.into_iter().collect();
    cands
        .iter()
        .map(|&c| (edit_distance(name, c), c))
        .filter(|(d, _)| *d <= max)
        .min_by_key(|(d, c)| (*d, c.len()))
        .map(|(_, c)| c)
        .or_else(|| {
            (name.len() >= 2)
                .then(|| {
                    cands
                        .iter()
                        .copied()
                        .filter(|c| c.starts_with(name))
                        .min_by_key(|c| c.len())
                })
                .flatten()
        })
}

/// Builder methods on a diagnostic that has already been pushed (`&mut`).
pub trait DiagExt {
    fn with_label(self, l: impl Into<String>) -> Self;
    fn with_note(self, n: impl Into<String>) -> Self;
    fn with_help(self, h: impl Into<String>) -> Self;
    fn with_secondary(self, span: Span, l: impl Into<String>) -> Self;
}

impl DiagExt for &mut Diagnostic {
    fn with_label(self, l: impl Into<String>) -> Self {
        self.label = l.into();
        self
    }
    fn with_note(self, n: impl Into<String>) -> Self {
        self.notes.push(n.into());
        self
    }
    fn with_help(self, h: impl Into<String>) -> Self {
        self.help.push(h.into());
        self
    }
    fn with_secondary(self, span: Span, l: impl Into<String>) -> Self {
        self.secondary.push(Label {
            span,
            message: l.into(),
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_snippet() {
        let mut sm = SourceMap::new();
        let f = sm.add("main.ovr", "rule {\n    foo(1);\n}\n");
        let base = sm.file(f).base;
        let d = Diagnostic::error(
            "E0201",
            "unknown function `foo`",
            Span::new(base + 11, base + 14),
        )
        .with_label("not found")
        .with_help("did you mean `floor`?");
        let s = render(&d, &sm, RenderOptions::default());
        assert_eq!(
            s,
            "error[E0201]: unknown function `foo`\n --> main.ovr:2:5\n  |\n2 |     foo(1);\n  |     ^^^ not found\n  |\n  = help: did you mean `floor`?\n"
        );
    }

    #[test]
    fn suggestions() {
        assert_eq!(suggest("flor", ["floor", "abs", "flag"]), Some("floor"));
        assert_eq!(suggest("zzzzzz", ["floor"]), None);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(
            suggest("All", ["Team1", "AllTeams", "Team2"]),
            Some("AllTeams")
        );
    }
}
