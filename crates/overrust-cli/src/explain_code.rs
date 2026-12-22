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
    for text in prose(DOC, &entry.section, &code)
        .into_iter()
        .chain(note(DOC, &code))
    {
        out.push_str("\n\n");
        out.push_str(&with_lists(&plain(&text)));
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

/// Whether `text` names `code` as a word (`W0612's` counts, `W06xx` and
/// `W06120` do not).
fn names(text: &str, code: &str) -> bool {
    text.match_indices(code).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + code.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_alphanumeric())
            && !after.is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

/// The paragraphs of plain text in `section` (not tables, headings or
/// lists) that name `code`.
fn prose(doc: &str, section: &str, code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    let mut in_list = false;
    let mut para = String::new();
    let flush = |para: &mut String, out: &mut Vec<String>| {
        if names(para, code) {
            out.push(para.trim().to_string());
        }
        para.clear();
    };
    for line in doc.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            flush(&mut para, &mut out);
            inside = h.trim() == section;
            continue;
        }
        if !inside {
            continue;
        }
        let t = line.trim_start();
        if t.starts_with("* ") || (in_list && t.len() < line.len()) {
            // A list item and its indented lines.
            flush(&mut para, &mut out);
            in_list = true;
            continue;
        }
        in_list = false;
        if t.is_empty() || t.starts_with('|') || t.starts_with('#') || t.starts_with("```") {
            flush(&mut para, &mut out);
            continue;
        }
        para.push(' ');
        para.push_str(line.trim());
    }
    flush(&mut para, &mut out);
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
            // An item of a list in the note starts a line of its own.
            let start = line.trim_start().starts_with("* ");
            text.push(if start { '\n' } else { ' ' });
            text.push_str(line.trim());
        }
    }
    found
}

/// Wraps a note, each line of `text` by itself: list items are indented.
fn with_lists(text: &str) -> String {
    let lines: Vec<String> = (text.lines())
        .map(|l| match l.strip_prefix("* ") {
            Some(item) => format!("  * {}", wrap(item, 72).replace('\n', "\n    ")),
            None => wrap(l, 76),
        })
        .collect();
    lines.join("\n")
}

/// Markdown links as their text and target: `[the note](design/x.md)`
/// gives `the note (docs/design/x.md)`.
fn plain(text: &str) -> String {
    // A `|` inside a table cell is written `\|`.
    let text = text.replace("\\|", "|");
    let mut out = String::new();
    let mut rest = text.as_str();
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
            assert!(
                !t.contains("**") && !t.contains("](") && !t.contains("\\|"),
                "{t}"
            );
            for line in t.lines() {
                assert!(line.chars().count() <= 76 || !line.contains(' '), "{line}");
            }
        }
    }

    #[test]
    fn escaped_pipes_and_prose() {
        let t = explain("E0452").unwrap();
        assert!(t.contains("|element, index|") && !t.contains("\\|"), "{t}");
        let t = explain("W0654").unwrap();
        assert!(t.contains("needs simulated games"), "{t}");
        assert!(!explain("W0601").unwrap().contains("needs simulated games"));
        assert!(names("W0612's proven", "W0612"));
        assert!(!names("W06xx and W06120", "W0612"));
    }

    #[test]
    fn every_note_is_found() {
        let notes = DOC.split("\n## Notes on selected codes").nth(1).unwrap();
        let mut n = 0;
        for line in notes.lines().filter(|l| l.starts_with("* **")) {
            let head = line.split_once(": ").unwrap_or_else(|| panic!("{line}")).0;
            for code in head.split("**").filter(|c| is_code(c)) {
                assert!(note(DOC, code).is_some(), "{code}");
                n += 1;
            }
        }
        assert!(n >= 10, "{n}");
    }

    #[test]
    fn a_note_with_a_list_is_shown_whole() {
        let t = explain("W0109").unwrap();
        assert!(t.contains("\n  * *different players*"), "{t}");
        assert!(t.contains("\n  * *the same player"), "{t}");
        for part in [
            "not reported",
            "start_rule",
            "after the end",
            "#[allow(W0109)]",
        ] {
            assert!(t.contains(part), "{part}: {t}");
        }
        assert!(!t.contains("```"), "{t}");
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
