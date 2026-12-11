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
/// alternatives), and only when it is certain, or `guesses` is set. A fix is
/// applied whole or not at all: it is left out when one of its edits does not
/// fall inside one file on character boundaries, overlaps another of its own
/// edits, or overlaps an edit of a fix taken before it. An edit identical to
/// one already taken counts as taken.
pub fn apply(sm: &SourceMap, diags: &[Diagnostic], guesses: bool) -> Vec<Fixed> {
    type Edit<'a> = (usize, usize, usize, &'a str);
    let files: Vec<_> = sm.files().collect();
    let mut taken: Vec<Edit<'_>> = Vec::new();
    for d in diags {
        let Some(fix) = d.fixes.first().filter(|f| f.certain || guesses) else {
            continue;
        };
        let located: Option<Vec<Edit<'_>>> = fix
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
        let Some(mut list) = located else { continue };
        list.sort();
        list.dedup();
        // Edits of one fix must not touch each other.
        if list.windows(2).any(|w| conflicts(w[0], w[1])) {
            continue;
        }
        let fresh: Vec<Edit<'_>> = list.into_iter().filter(|e| !taken.contains(e)).collect();
        if fresh
            .iter()
            .any(|e| taken.iter().any(|t| conflicts(*t, *e)))
        {
            continue;
        }
        taken.extend(fresh);
    }
    taken.sort();
    let mut out = Vec::new();
    for (i, (_, f)) in files.iter().enumerate() {
        let mut text = String::new();
        let (mut at, mut n) = (0, 0);
        for &(_, lo, hi, with) in taken.iter().filter(|e| e.0 == i) {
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

/// Whether two edits of the same file overlap, or insert at the same place.
fn conflicts(a: (usize, usize, usize, &str), b: (usize, usize, usize, &str)) -> bool {
    a.0 == b.0 && (a.1 < b.2 && b.1 < a.2 || a.1 == b.1 && (a.1 == a.2 || b.1 == b.2))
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

    #[test]
    fn a_fix_with_overlapping_edits_is_left_out_whole() {
        let m = sm("abcdef");
        let mut bad = Diagnostic::error("E0100", "x", Span::new(0, 1));
        bad.fixes.push(crate::diag::Fix {
            title: "t".into(),
            edits: vec![
                crate::diag::Edit {
                    span: Span::new(0, 3),
                    text: "X".into(),
                },
                crate::diag::Edit {
                    span: Span::new(2, 5),
                    text: "Y".into(),
                },
            ],
            certain: true,
        });
        assert!(apply(&m, &[bad], false).is_empty());
    }

    #[test]
    fn a_fix_that_meets_an_earlier_one_is_not_applied_in_part() {
        let m = sm("abcdef");
        let first = d(0, 3, "X", true);
        let mut second = Diagnostic::error("E0100", "x", Span::new(5, 6));
        second.fixes.push(crate::diag::Fix {
            title: "t".into(),
            edits: vec![
                crate::diag::Edit {
                    span: Span::new(5, 6),
                    text: "Z".into(),
                },
                crate::diag::Edit {
                    span: Span::new(1, 2),
                    text: "Y".into(),
                },
            ],
            certain: true,
        });
        // The second fix's edit at 1..2 meets the first: none of it applies.
        assert_eq!(apply(&m, &[first, second], false)[0].text, "Xdef");
    }
}
