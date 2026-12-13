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

/// One replacement of source text: the bytes of `span` become `text` (an
/// insertion has an empty span).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub span: Span,
    pub text: String,
}

/// A change that removes a diagnostic's cause, as edits of the source.
///
/// It is data, not part of the rendered message: the command line's `--fix`
/// and the editor's quick fixes apply it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    /// What the fix does, as a quick fix is titled.
    pub title: String,
    pub edits: Vec<Edit>,
    /// Whether the fix is the only sensible reading of the problem. A
    /// guess (the nearest known name for a misspelt one) is offered by the
    /// editor but applied by `--fix` only on request.
    pub certain: bool,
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
    /// Ways to fix it, as edits; empty for most diagnostics. Never
    /// rendered.
    pub fixes: Vec<Fix>,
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
            fixes: Vec::new(),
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
    /// Adds a fix that replaces the bytes of `span` with `text`.
    pub fn with_fix(
        mut self,
        title: impl Into<String>,
        span: Span,
        text: impl Into<String>,
        certain: bool,
    ) -> Self {
        self.fixes.push(Fix {
            title: title.into(),
            edits: vec![Edit {
                span,
                text: text.into(),
            }],
            certain,
        });
        self
    }
    /// Adds the "did you mean `s`?" help line, and the fix that replaces
    /// the primary span (which must be the misspelt name) with `s`.
    pub fn did_you_mean(&mut self, s: &str) {
        self.help.push(format!("did you mean `{s}`?"));
        self.fixes.push(Fix {
            title: format!("Change to `{s}`"),
            edits: vec![Edit {
                span: self.span,
                text: s.to_string(),
            }],
            certain: false,
        });
    }
}

/// Distinct diagnostics of one severity kept before the rest are dropped:
/// pathological input (a million bad lines) must not flood the output or
/// fill memory. Repeats of a kept diagnostic do not count, since `dedup`
/// removes them later.
pub const MAX_PER_SEVERITY: usize = 1000;

/// Accumulates diagnostics. Cheap to create; append-only.
#[derive(Clone, Default, Debug)]
pub struct Diagnostics {
    pub list: Vec<Diagnostic>,
    /// Distinct diagnostics kept, by severity (note, warning, error).
    kept: [usize; 3],
    seen: std::collections::HashSet<(&'static str, u32, u32, String)>,
}

impl Diagnostics {
    pub fn new() -> Self {
        Self::default()
    }
    /// Adds `d`, unless `MAX_PER_SEVERITY` distinct diagnostics of its
    /// severity are already kept: then the first one over is replaced by
    /// E0119 (or W0119) saying reporting stopped, and the rest are dropped.
    /// An error is never dropped silently, so `has_errors` stays true.
    pub fn push(&mut self, d: Diagnostic) {
        let k = match d.severity {
            Severity::Note => 0,
            Severity::Warning => 1,
            Severity::Error => 2,
        };
        let key = (d.code, d.span.lo, d.span.hi, d.message.clone());
        if self.kept[k] < MAX_PER_SEVERITY {
            if self.seen.insert(key) {
                self.kept[k] += 1;
            }
            self.list.push(d);
        } else if self.seen.contains(&key) {
            self.list.push(d);
        } else if self.kept[k] == MAX_PER_SEVERITY {
            self.kept[k] += 1;
            let what = ["notes", "warnings", "errors"][k];
            let code = ["", "W0119", "E0119"][k];
            let msg = format!("too many {what}; stopped reporting after {MAX_PER_SEVERITY}");
            self.list
                .push(Diagnostic::new(d.severity, code, msg, d.span));
        }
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
        for d in other.list {
            self.push(d);
        }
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
    let mut shown = (0, 0);
    for &(l, c, e, msg, primary) in &by_line {
        let line_text = file.line_text(l);
        if last_line != Some(l) {
            if let Some(prev) = last_line
                && l > prev + 1
            {
                st.wrap("1;34", "...", &mut out);
                out.push('\n');
            }
            // The first span on a line has the smallest column.
            shown = window(line_text, c);
            st.wrap("1;34", &format!("{:>gw$} | ", l + 1), &mut out);
            let (ws, we) = shown;
            let cut_before = if ws > 0 { "..." } else { "" };
            let cut_after = if we < line_text.len() { "..." } else { "" };
            let _ = writeln!(
                out,
                "{cut_before}{}{cut_after}",
                expand_tabs(&line_text[ws..we])
            );
        }
        last_line = Some(l);
        let (ws, we) = shown;
        let lead = if ws > 0 { 3 } else { 0 };
        let c = floor_boundary(line_text, c.clamp(ws, we));
        let e = floor_boundary(line_text, e.clamp(c, we));
        let col = lead + display_width(&line_text[ws..c]);
        let width = display_width(line_text.get(c..e).unwrap_or(" ")).max(1);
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

    // A label in another file cannot go in the excerpt: it is a note with
    // its place.
    let elsewhere: Vec<String> = d
        .secondary
        .iter()
        .filter_map(|l| {
            let f = sm.lookup(l.span.lo).filter(|&f| f != fid)?;
            let file = sm.file(f);
            let (line, col) = file.line_col(l.span.lo - file.base);
            Some(format!(
                "{}: {}:{}:{}",
                l.message,
                file.name,
                line + 1,
                col + 1
            ))
        })
        .collect();
    if !d.notes.is_empty() || !d.help.is_empty() || !elsewhere.is_empty() {
        st.wrap("1;34", &format!("{pad} |"), &mut out);
        out.push('\n');
    }
    for n in elsewhere.iter().chain(&d.notes) {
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

/// Characters of a source line a snippet shows. A longer line (minified or
/// generated input) is cut to a window around the first span on it, so one
/// diagnostic never prints megabytes.
const MAX_SHOWN: usize = 160;

/// The byte range of `line` a snippet shows when its first span starts at
/// byte `c`: the whole line, or `MAX_SHOWN` characters from a little before
/// `c`.
fn window(line: &str, c: usize) -> (usize, usize) {
    if line.len() <= MAX_SHOWN || line.chars().count() <= MAX_SHOWN {
        return (0, line.len());
    }
    let c = floor_boundary(line, c.min(line.len()));
    let start = line[..c].char_indices().rev().nth(39).map_or(0, |(i, _)| i);
    let end = line[start..]
        .char_indices()
        .nth(MAX_SHOWN)
        .map_or(line.len(), |(i, _)| start + i);
    (start, end)
}

/// The largest character boundary of `s` at or before byte `i`.
fn floor_boundary(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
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

    /// A label in another file than the diagnostic's is written as a
    /// note with its place, not dropped.
    #[test]
    fn a_label_in_another_file_is_a_note() {
        let mut sm = SourceMap::new();
        let lib = sm.add("lib.ovr", "fn f() {\n    x();\n}\n");
        let main = sm.add("main.ovr", "rule \"r\" {\n    f();\n}\n");
        let (lb, mb) = (sm.file(lib).base, sm.file(main).base);
        let d = Diagnostic::new(Severity::Warning, "W0601", "m", Span::new(lb + 13, lb + 16))
            .with_secondary(Span::new(mb + 15, mb + 18), "inlined into rule `r` here")
            .with_note("n");
        let s = render(&d, &sm, RenderOptions::default());
        assert!(
            s.ends_with("  |\n  = note: inlined into rule `r` here: main.ovr:2:5\n  = note: n\n"),
            "{s}"
        );
        assert!(!s.contains("2 |     f();"), "{s}");
    }

    /// A diagnostic on a line of megabytes (minified or generated input)
    /// shows a window of it around the span, not the whole line.
    #[test]
    fn a_long_line_is_cut_around_the_span() {
        let mut sm = SourceMap::new();
        let line = format!("{}é?{}", "a".repeat(100_000), "b".repeat(100_000));
        let f = sm.add("main.ovr", &line);
        let at = sm.file(f).base + 100_002;
        let d = Diagnostic::error("E0109", "expected expression", Span::new(at, at + 1));
        let s = render(&d, &sm, RenderOptions::default());
        assert!(s.len() < 600, "{s}");
        let shown = s.lines().nth(3).unwrap();
        assert!(
            shown.starts_with("1 | ...") && shown.ends_with("..."),
            "{s}"
        );
        // The caret is under the `?`.
        let caret = s.lines().nth(4).unwrap();
        assert_eq!(
            caret.find('^').unwrap() - 4,
            shown[4..].chars().position(|c| c == '?').unwrap(),
            "{s}"
        );
        // A short line is shown whole, as before.
        let f = sm.add("b.ovr", "let x = ;");
        let at = sm.file(f).base + 8;
        let d = Diagnostic::error("E0109", "expected expression", Span::new(at, at + 1));
        let s = render(&d, &sm, RenderOptions::default());
        assert!(s.contains("1 | let x = ;\n  |         ^"), "{s}");
    }

    /// A million distinct errors keep the first `MAX_PER_SEVERITY` and say
    /// reporting stopped; repeats of a kept one do not count, and an error
    /// is never hidden by warnings.
    #[test]
    fn diagnostics_stop_after_a_limit() {
        let mut d = Diagnostics::new();
        for i in 0..5_000u32 {
            d.push(Diagnostic::warning("W0108", "unused", Span::new(i, i + 1)));
        }
        for i in 0..1_000_000u32 {
            d.push(Diagnostic::error("E0201", "unknown", Span::new(i, i + 1)));
        }
        assert!(d.has_errors());
        assert_eq!(d.error_count(), MAX_PER_SEVERITY + 1);
        assert_eq!(d.warning_count(), MAX_PER_SEVERITY + 1);
        assert!(d.list.iter().any(|x| x.code == "E0119"));
        assert!(d.list.iter().any(|x| x.code == "W0119"));
        // A repeat of a kept error is still recorded (dedup removes it).
        d.push(Diagnostic::error("E0201", "unknown", Span::new(3, 4)));
        assert_eq!(d.error_count(), MAX_PER_SEVERITY + 2);
        d.dedup();
        assert_eq!(d.error_count(), MAX_PER_SEVERITY + 1);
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
