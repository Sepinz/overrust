//! Applying the fixes diagnostics carry (`overrust check --fix`).

use crate::diag::Diagnostic;
use crate::source::SourceMap;

/// A file whose text the fixes changed.
#[derive(Debug, PartialEq, Eq)]
pub struct Fixed {
    pub file: String,
    /// The text with the fixes applied.
    pub text: String,
    /// How many edits were applied.
    pub edits: usize,
}

/// The fixes of `diags` applied to the files of `sm`, one entry per changed
/// file. Of each diagnostic only its first fix is used (the others are
/// alternatives), and only when it is certain, or `guesses` is set. Edits
/// that overlap an earlier one, or that do not fall inside one file on
/// character boundaries, are left out; the same edit asked for twice is
/// applied once.
pub fn apply(sm: &SourceMap, diags: &[Diagnostic], guesses: bool) -> Vec<Fixed> {
    // (file index, start, end, text) in file-relative bytes.
    let mut edits: Vec<(usize, usize, usize, &str)> = Vec::new();
    let files: Vec<_> = sm.files().collect();
    for d in diags {
        let Some(fix) = d.fixes.first().filter(|f| f.certain || guesses) else {
            continue;
        };
        let located: Option<Vec<_>> = fix
            .edits
            .iter()
            .map(|e| {
                let fid = sm.lookup(e.span.lo)?;
                let i = files.iter().position(|(id, _)| *id == fid)?;
                let f = files[i].1;
                let (lo, hi) = ((e.span.lo - f.base) as usize, (e.span.hi - f.base) as usize);
                (lo <= hi
                    && hi <= f.text.len()
                    && f.text.is_char_boundary(lo)
                    && f.text.is_char_boundary(hi))
                .then_some((i, lo, hi, e.text.as_str()))
            })
            .collect();
        // A fix is applied whole or not at all.
        if let Some(list) = located {
            edits.extend(list);
        }
    }
    edits.sort();
    edits.dedup();
    let mut out = Vec::new();
    for (i, (_, f)) in files.iter().enumerate() {
        let mut text = String::new();
        let (mut at, mut n) = (0, 0);
        for &(_, lo, hi, with) in edits.iter().filter(|e| e.0 == i) {
            // An edit that starts before the last one ended (or an insertion
            // at the same place as another edit) conflicts with it.
            if lo < at || (n > 0 && lo == at && lo == hi) {
                continue;
            }
            text.push_str(&f.text[at..lo]);
            text.push_str(with);
            at = hi;
            n += 1;
        }
        if n > 0 {
            text.push_str(&f.text[at..]);
            if text != f.text {
                out.push(Fixed {
                    file: f.name.clone(),
                    text,
                    edits: n,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Span;

    fn sm(text: &str) -> SourceMap {
        let mut sm = SourceMap::new();
        sm.add("a.ovr", text);
        sm
    }

    fn d(lo: u32, hi: u32, with: &str, certain: bool) -> Diagnostic {
        Diagnostic::error("E0100", "x", Span::new(lo, hi)).with_fix(
            "t",
            Span::new(lo, hi),
            with,
            certain,
        )
    }

    #[test]
    fn edits_apply_in_order_and_once() {
        let m = sm("let a = 1\nlet b = 2\n");
        let ds = [d(9, 9, ";", true), d(19, 19, ";", true), d(9, 9, ";", true)];
        let r = apply(&m, &ds, false);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].text, "let a = 1;\nlet b = 2;\n");
        assert_eq!(r[0].edits, 2);
    }

    #[test]
    fn guesses_wait_for_the_request() {
        let m = sm("scor");
        let ds = [d(0, 4, "score", false)];
        assert!(apply(&m, &ds, false).is_empty());
        assert_eq!(apply(&m, &ds, true)[0].text, "score");
    }

    #[test]
    fn overlapping_edits_keep_the_first() {
        let m = sm("abcdef");
        let ds = [d(0, 4, "X", true), d(2, 6, "Y", true)];
        assert_eq!(apply(&m, &ds, false)[0].text, "Xef");
    }

    #[test]
    fn out_of_range_edits_are_ignored() {
        let m = sm("é");
        // Inside the two bytes of `é`.
        assert!(apply(&m, &[d(1, 1, ";", true)], false).is_empty());
        assert!(apply(&m, &[d(0, 99, ";", true)], false).is_empty());
    }
}
