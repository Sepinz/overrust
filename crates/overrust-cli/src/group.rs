//! Repeated diagnostics in the command line's output: a program with one
//! mistake in a hundred places has a hundred identical errors, and the
//! first few say it all. After [`PER_CODE`] diagnostics of one code, the
//! rest are counted instead of printed. JSON output and the language server
//! always list every diagnostic.

use overrust_syntax::diag::{RenderOptions, render};
use overrust_syntax::{Diagnostic, Severity, SourceMap};
use std::collections::HashMap;
use std::fmt::Write;

/// How many diagnostics of each code are printed in full.
pub(crate) const PER_CODE: usize = 3;

/// The diagnostics of `list`, in order, as the human output prints them:
/// the first `limit` of each code in full, and after the last of them one
/// line that counts the others. `limit` of `usize::MAX` prints them all.
pub(crate) fn render_list(
    list: &[&Diagnostic],
    sm: &SourceMap,
    color: bool,
    limit: usize,
) -> String {
    let mut total: HashMap<&str, usize> = HashMap::new();
    for d in list {
        *total.entry(d.code).or_insert(0) += 1;
    }
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut out = String::new();
    for d in list {
        let n = seen.entry(d.code).or_insert(0);
        *n += 1;
        if *n > limit {
            continue;
        }
        let _ = writeln!(out, "{}", render(d, sm, RenderOptions { color }));
        let hidden = total[d.code] - *n;
        if *n == limit && hidden > 0 {
            let _ = writeln!(out, "{}", more_line(d, hidden));
        }
    }
    out
}

/// "note: and 7 more errors like this (E0443); --all-diagnostics shows each".
fn more_line(d: &Diagnostic, hidden: usize) -> String {
    let kind = match d.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    };
    let s = if hidden == 1 { "" } else { "s" };
    format!(
        "note: and {hidden} more {kind}{s} like this ({code}); --all-diagnostics shows each",
        code = d.code
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_compiler::{Options, compile_str};

    fn program(calls: usize) -> String {
        let mut s = String::from("rule \"R\" {\n");
        for _ in 0..calls {
            s.push_str("    nope_one();\n");
        }
        s.push_str("    nope_two();\n}\n");
        s
    }

    fn render_of(calls: usize, limit: usize) -> String {
        let (c, sm) = compile_str("t.ovr", &program(calls), Options::default());
        let list: Vec<&Diagnostic> = c.diags.list.iter().collect();
        render_list(&list, &sm, false, limit)
    }

    #[test]
    fn the_first_of_each_code_are_printed_and_the_rest_counted() {
        let out = render_of(8, PER_CODE);
        assert_eq!(out.matches("cannot find function `nope_one`").count(), 3);
        assert!(out.contains("and 6 more errors like this (E0443)"), "{out}");
        // The second function is a different diagnostic of the same code:
        // it is counted with the rest, not printed.
        assert!(!out.contains("`nope_two`"), "{out}");
    }

    #[test]
    fn a_few_are_all_printed() {
        let out = render_of(1, PER_CODE);
        assert!(!out.contains("more"), "{out}");
        assert_eq!(out.matches("cannot find function").count(), 2);
    }

    #[test]
    fn one_left_over_is_counted_in_the_singular() {
        let out = render_of(3, 3);
        assert!(out.contains("and 1 more error like this"), "{out}");
    }

    #[test]
    fn no_limit_prints_everything() {
        let out = render_of(8, usize::MAX);
        assert_eq!(out.matches("cannot find function").count(), 9);
        assert!(!out.contains("more error"), "{out}");
    }
}
