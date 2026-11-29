//! `--message-format json`: one JSON object per diagnostic, one per line,
//! for editors and CI.
//!
//! ```json
//! {"severity":"warning","code":"W0108","message":"unused variable `x`",
//!  "file":"main.ovr","line":3,"column":9,"end_line":3,"end_column":10,
//!  "label":"","notes":[],"help":["..."]}
//! ```
//!
//! Lines and columns start at 1; columns count characters. `end_*` is the
//! position just after the span. A diagnostic without a source position
//! has `"file":null` and no line or column fields.

use overrust_syntax::{Diagnostic, Severity, SourceMap};
use std::fmt::Write;

fn string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn list(out: &mut String, items: &[String]) {
    out.push('[');
    for (i, s) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        string(out, s);
    }
    out.push(']');
}

/// 1-based line and character column of a global offset.
fn position(sm: &SourceMap, pos: u32) -> Option<(String, usize, usize)> {
    let id = sm.lookup(pos)?;
    let f = sm.file(id);
    let (line, byte) = f.line_col(pos - f.base);
    let col = f
        .line_text(line)
        .get(..byte)
        .map_or(byte, |s| s.chars().count());
    Some((f.name.clone(), line + 1, col + 1))
}

/// The diagnostic as one line of JSON.
pub fn diagnostic(d: &Diagnostic, sm: &SourceMap) -> String {
    let mut out = String::from("{\"severity\":");
    string(
        &mut out,
        match d.severity {
            Severity::Error => "error",
            _ => "warning",
        },
    );
    out.push_str(",\"code\":");
    string(&mut out, d.code);
    out.push_str(",\"message\":");
    string(&mut out, &d.message);
    match (position(sm, d.span.lo), position(sm, d.span.hi)) {
        (Some((file, line, col)), end) => {
            out.push_str(",\"file\":");
            string(&mut out, &file);
            let (el, ec) = end.map_or((line, col), |(_, l, c)| (l, c));
            let _ = write!(
                out,
                ",\"line\":{line},\"column\":{col},\"end_line\":{el},\"end_column\":{ec}"
            );
        }
        _ => out.push_str(",\"file\":null"),
    }
    out.push_str(",\"label\":");
    string(&mut out, &d.label);
    out.push_str(",\"notes\":");
    list(&mut out, &d.notes);
    out.push_str(",\"help\":");
    list(&mut out, &d.help);
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_syntax::Span;

    #[test]
    fn diagnostics_as_json_lines() {
        let mut sm = SourceMap::new();
        let f = sm.add("a.ovr", "let x = 1;\nlet \"é\" = 2;\n");
        let base = sm.file(f).base;
        let d = Diagnostic::warning("W0108", "unused \"x\"", Span::new(base + 16, base + 19))
            .with_help("a\nb");
        assert_eq!(
            diagnostic(&d, &sm),
            "{\"severity\":\"warning\",\"code\":\"W0108\",\"message\":\"unused \\\"x\\\"\",\
             \"file\":\"a.ovr\",\"line\":2,\"column\":6,\"end_line\":2,\"end_column\":8,\
             \"label\":\"\",\"notes\":[],\"help\":[\"a\\nb\"]}"
        );
    }
}
