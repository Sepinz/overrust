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
use overrust_workshop::{Origin, Src};
use std::fmt::Write;

pub(crate) fn string(out: &mut String, s: &str) {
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
pub(crate) fn position(sm: &SourceMap, pos: u32) -> Option<(String, usize, usize)> {
    let id = sm.lookup(pos)?;
    let f = sm.file(id);
    let (line, byte) = f.line_col(pos - f.base);
    let col = f
        .line_text(line)
        .get(..byte)
        .map_or(byte, |s| s.chars().count());
    Some((f.name.clone(), line + 1, col + 1))
}

/// `compile --source-map`: where each line of the Workshop output came
/// from, as one JSON object (the format is in `docs/source-maps.md`).
///
/// ```json
/// {"version":1,"file":"out.ow","sources":["main.ovr"],
///  "origins":[[0,9,5,-1],[0,2,5,0]],"lines":[[12,0],[13,1]]}
/// ```
///
/// Only the origins some line uses, and their parents, are written,
/// renumbered in the order the compiler made them (a parent comes before
/// the statements inlined into it).
pub fn source_map(lines: &[(u32, Src)], origins: &[Origin], sm: &SourceMap, file: &str) -> String {
    // The origins used, with their parents.
    let mut used = vec![false; origins.len()];
    for &(_, src) in lines {
        let mut at = src.index();
        while let Some(i) = at.filter(|&i| i < used.len() && !used[i]) {
            used[i] = true;
            at = origins[i].parent.index();
        }
    }
    let mut renum = vec![usize::MAX; origins.len()];
    let mut sources: Vec<String> = Vec::new();
    let mut frames = String::new();
    let mut n = 0;
    for (i, o) in origins.iter().enumerate() {
        if !used[i] {
            continue;
        }
        let Some((name, l, c)) = position(sm, o.span.lo) else {
            continue;
        };
        let k = match sources.iter().position(|s| *s == name) {
            Some(k) => k,
            None => {
                sources.push(name);
                sources.len() - 1
            }
        };
        let parent = o
            .parent
            .index()
            .map(|p| renum.get(p).copied().unwrap_or(usize::MAX))
            .filter(|&p| p != usize::MAX)
            .map_or(-1, |p| p as i64);
        if n > 0 {
            frames.push(',');
        }
        let _ = write!(frames, "[{k},{l},{c},{parent}]");
        renum[i] = n;
        n += 1;
    }
    let mut out = String::from("{\"version\":1,\"file\":");
    string(&mut out, file);
    out.push_str(",\"sources\":");
    list(&mut out, &sources);
    out.push_str(",\"origins\":[");
    out.push_str(&frames);
    out.push_str("],\"lines\":[");
    let mut first = true;
    for &(line, src) in lines {
        let Some(&k) = src.index().and_then(|i| renum.get(i)) else {
            continue;
        };
        if k == usize::MAX {
            continue;
        }
        if !first {
            out.push(',');
        }
        first = false;
        let _ = write!(out, "[{},{k}]", line + 1);
    }
    out.push_str("]}\n");
    out
}

/// The diagnostic as one line of JSON.
pub fn diagnostic(d: &Diagnostic, sm: &SourceMap) -> String {
    let mut out = String::from("{\"severity\":");
    string(
        &mut out,
        match d.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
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
    if let Some(k) = d.confidence {
        out.push_str(",\"confidence\":");
        string(&mut out, k);
    }
    out.push_str(",\"label\":");
    string(&mut out, &d.label);
    // Secondary labels: the other places a diagnostic names (where an
    // inlined function's finding was inlined, a conflicting definition).
    out.push_str(",\"related\":[");
    for (i, l) in d.secondary.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"message\":");
        string(&mut out, &l.message);
        match position(sm, l.span.lo) {
            Some((file, line, col)) => {
                out.push_str(",\"file\":");
                string(&mut out, &file);
                let _ = write!(out, ",\"line\":{line},\"column\":{col}");
            }
            None => out.push_str(",\"file\":null"),
        }
        out.push('}');
    }
    out.push(']');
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
             \"label\":\"\",\"related\":[],\"notes\":[],\"help\":[\"a\\nb\"]}"
        );
        let d = d.with_secondary(Span::new(base, base + 3), "here");
        assert!(
            diagnostic(&d, &sm).contains(
                "\"related\":[{\"message\":\"here\",\"file\":\"a.ovr\",\"line\":1,\"column\":1}]"
            ),
            "{}",
            diagnostic(&d, &sm)
        );
    }

    #[test]
    fn source_map_writes_used_origins_and_their_parents() {
        use overrust_workshop::Program;
        let mut sm = SourceMap::new();
        let a = sm.add("a.ovr", "x;\n  y;\n");
        let b = sm.add("b\"c.ovr", "z;\n");
        let (a, b) = (sm.file(a).base, sm.file(b).base);
        let mut p = Program::default();
        let unused = p.origin(Span::new(a, a + 1), Src::NONE);
        let call = p.origin(Span::new(a + 5, a + 7), Src::NONE);
        let body = p.origin(Span::new(b, b + 2), call);
        let top = p.origin(Span::new(a, a + 2), Src::NONE);
        assert!(unused.index().is_some());
        let lines = [(4, body), (5, top), (6, Src::NONE)];
        assert_eq!(
            source_map(&lines, &p.origins, &sm, "out.ow"),
            "{\"version\":1,\"file\":\"out.ow\",\"sources\":[\"a.ovr\",\"b\\\"c.ovr\"],\
             \"origins\":[[0,2,3,-1],[1,1,1,0],[0,1,1,-1]],\"lines\":[[5,1],[6,2]]}\n"
        );
    }
}
