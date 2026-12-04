//! `overrust --explain CODE`: a diagnostic's entry in docs/diagnostics.md.

const DOC: &str = include_str!("../../../docs/diagnostics.md");

/// The text shown for `code` (`E0464`, `w0601`), or `None` if no table
/// lists it.
pub(crate) fn explain(code: &str) -> Option<String> {
    let code = code.trim().to_ascii_uppercase();
    let entry = entries(DOC).into_iter().find(|e| e.code == code)?;
    let mut out = format!("{} ({})\n\n", entry.code, entry.section);
    out.push_str(&wrap(&plain(&entry.text), 76));
    for (name, value) in &entry.more {
        out.push_str("\n\n");
        out.push_str(&wrap(&format!("{name}: {}", plain(value)), 76));
    }
    if let Some(note) = note(DOC, &code) {
        out.push_str("\n\n");
        out.push_str(&wrap(&plain(&note), 76));
    }
    out.push_str("\n\nAll codes: docs/diagnostics.md\n");
    Some(out)
}

#[derive(Debug)]
struct Entry {
    code: String,
    section: String,
    /// The second column.
    text: String,
    /// Further columns, by their header.
    more: Vec<(String, String)>,
}

fn is_code(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5 && matches!(b[0], b'E' | b'W') && b[1..].iter().all(u8::is_ascii_digit)
}

/// The cells of a table row: `| a | b |` gives `a`, `b`. Cells are split
/// at ` | `, so a `|` inside a cell (a closure in backticks) stays.
fn cells(line: &str) -> Vec<&str> {
    let inner = line.trim().trim_start_matches('|').trim_end_matches('|');
    inner.split(" | ").map(str::trim).collect()
}

fn entries(doc: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut section = String::new();
    let mut header: Vec<&str> = Vec::new();
    for line in doc.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            section = h.trim().to_string();
            header.clear();
            continue;
        }
        if !line.starts_with('|') {
            header.clear();
            continue;
        }
        let row = cells(line);
        if header.is_empty() {
            header = row;
            continue;
        }
        if !row.first().is_some_and(|c| is_code(c)) {
            continue;
        }
        out.push(Entry {
            code: row[0].to_string(),
            section: section.clone(),
            text: row.get(1).copied().unwrap_or("").to_string(),
            more: header
                .iter()
                .zip(&row)
                .skip(2)
                .map(|(h, c)| (h.to_string(), c.to_string()))
                .collect(),
        });
    }
    out
}

/// The bullet in "Notes on selected codes" that names `code` in bold.
fn note(doc: &str, code: &str) -> Option<String> {
    let notes = doc.split("\n## Notes on selected codes").nth(1)?;
    let bold = format!("**{code}**");
    let mut found: Option<String> = None;
    for line in notes.lines() {
        if line.starts_with("## ") {
            break;
        }
        if let Some(item) = line.strip_prefix("* ") {
            if found.is_some() {
                break;
            }
            // `**E0119**, **W0119**: text`: the text after the codes.
            if let Some((head, text)) = item.split_once(": ")
                && head.contains(&bold)
            {
                found = Some(text.to_string());
            }
        } else if let Some(text) = found.as_mut() {
            if line.trim().is_empty() {
                break;
            }
            text.push(' ');
            text.push_str(line.trim());
        }
    }
    found
}

/// Markdown links as their text and target: `[the note](design/x.md)`
/// gives `the note (docs/design/x.md)`.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some((label, tail)) = rest[open + 1..].split_once("](") else {
            break;
        };
        let Some((target, tail)) = tail.split_once(')') else {
            break;
        };
        if label.contains('[') || label.contains(']') {
            // Not a link (`#[disabled]`): keep the bracket, look further.
            out.push_str(&rest[..=open]);
            rest = &rest[open + 1..];
            continue;
        }
        out.push_str(&rest[..open]);
        if target.starts_with("http") {
            out.push_str(&format!("{label} ({target})"));
        } else {
            out.push_str(&format!("{label} (docs/{target})"));
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// Wraps at spaces to at most `width` characters a line where it can.
fn wrap(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut len = 0;
    for word in text.split_whitespace() {
        let n = word.chars().count();
        if len > 0 && len + 1 + n > width {
            out.push('\n');
            len = 0;
        } else if len > 0 {
            out.push(' ');
            len += 1;
        }
        out.push_str(word);
        len += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_its_table_s_columns() {
        let mut header = 0;
        let mut rows = 0;
        for line in DOC.lines() {
            if !line.starts_with('|') {
                header = 0;
                continue;
            }
            let n = cells(line).len();
            if header == 0 {
                header = n;
            } else if cells(line).first().is_some_and(|c| is_code(c)) {
                assert_eq!(n, header, "{line}");
                rows += 1;
            }
        }
        assert!(rows > 250, "{rows}");
    }

    #[test]
    fn codes_are_listed_once() {
        let mut seen = std::collections::HashSet::new();
        for e in entries(DOC) {
            assert!(seen.insert(e.code.clone()), "{} listed twice", e.code);
        }
    }

    #[test]
    fn an_error_with_a_note() {
        let t = explain("e0464").unwrap();
        assert!(t.starts_with("E0464 ("), "{t}");
        assert!(t.contains("\n\na call that re-enters"), "{t}");
        assert!(t.contains("n * fact(n - 1)"), "{t}");
        assert!(t.contains("(docs/design/v0.3-calling"), "{t}");
        assert!(!t.contains("**") && !t.contains("]("), "{t}");
    }

    #[test]
    fn a_shared_note_and_more_columns() {
        assert!(explain("W0119").unwrap().contains("at most 1,000"));
        let t = explain("W0601").unwrap();
        assert!(t.contains("(Static analysis)"), "{t}");
        assert!(t.contains("\n\nConfidence: proven"), "{t}");
        for line in t.lines() {
            assert!(line.chars().count() <= 76, "{line}");
        }
    }

    #[test]
    fn every_code_explains() {
        for e in entries(DOC) {
            let t = explain(&e.code).unwrap();
            assert!(!t.contains("**") && !t.contains("]("), "{t}");
            for line in t.lines() {
                assert!(line.chars().count() <= 76 || !line.contains(' '), "{line}");
            }
        }
    }

    #[test]
    fn unknown_codes() {
        assert!(explain("E9999").is_none());
        assert!(explain("x").is_none());
        assert!(explain("").is_none());
    }

    #[test]
    fn lines_are_wrapped() {
        for line in explain("E0464").unwrap().lines() {
            assert!(line.chars().count() <= 76 || !line.contains(' '), "{line}");
        }
    }
}
