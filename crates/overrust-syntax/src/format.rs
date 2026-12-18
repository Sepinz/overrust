//! The source formatter behind `overrust fmt`.
//!
//! Formatting never changes what a program means: after printing, the
//! formatter parses its own output and checks that the tree has the same
//! shape as the original (by comparing [`canonical`] prints) and that every
//! comment is still there, in order. If either check fails it returns
//! [`FormatError::Unstable`] instead of output, so a printer bug can never
//! damage a file.

use crate::ast::Ast;
use crate::diag::Diagnostics;
use crate::intern::Interner;
use crate::lexer;
use crate::parser::parse_file;
use crate::print::{Printer, Source, canonical};
use crate::source::Span;

#[derive(Debug)]
pub enum FormatError {
    /// The input has syntax errors; it is not formatted.
    Syntax(Diagnostics),
    /// The printer produced output that would change the program. This is a
    /// formatter bug; the input is left as it is.
    Unstable(String),
}

struct Parsed {
    ast: Ast,
    int: Interner,
    comments: Vec<Span>,
}

fn parse(src: &str) -> Result<Parsed, Diagnostics> {
    let mut diags = Diagnostics::new();
    let mut ast = Ast::default();
    let mut int = Interner::new();
    parse_file(src, 0, &mut ast, &mut int, &mut diags);
    if diags.has_errors() {
        return Err(diags);
    }
    // The parser does not keep comments; lex once more for them.
    let comments = lexer::lex(src, 0, &mut Diagnostics::new()).comments;
    Ok(Parsed { ast, int, comments })
}

/// Formats one file of OverRust source.
pub fn format(src: &str) -> Result<String, FormatError> {
    let p = parse(src).map_err(FormatError::Syntax)?;
    let source = Source { text: src, base: 0 };
    let out = Printer::formatter(&p.ast, &p.int, source, &p.comments).file(&p.ast.items);
    check(src, &p, &out)?;
    Ok(out)
}

fn check(src: &str, before: &Parsed, out: &str) -> Result<(), FormatError> {
    let after = parse(out).map_err(|d| {
        let first = d.list.first().map_or(String::new(), |d| d.message.clone());
        FormatError::Unstable(format!("the formatted text does not parse: {first}"))
    })?;
    let shape = |p: &Parsed, text: &str| {
        canonical(&p.ast, &p.int, Some(Source { text, base: 0 }), &p.ast.items)
    };
    let (a, b) = (shape(before, src), shape(&after, out));
    if a != b {
        let line = a
            .lines()
            .zip(b.lines())
            .position(|(x, y)| x != y)
            .unwrap_or(0);
        return Err(FormatError::Unstable(format!(
            "the formatted program differs from the original (canonical line {})",
            line + 1
        )));
    }
    let texts = |p: &Parsed, text: &str| -> Vec<String> {
        p.comments
            .iter()
            .map(|c| {
                let t = &text[c.lo as usize..c.hi as usize];
                t.lines().map(str::trim).collect::<Vec<_>>().join("\n")
            })
            .collect()
    };
    if texts(before, src) != texts(&after, out) {
        return Err(FormatError::Unstable(
            "the formatted text lost or reordered a comment".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(src: &str) -> String {
        match format(src) {
            Ok(s) => s,
            Err(e) => panic!("format failed: {e:?}\n--- input\n{src}"),
        }
    }

    #[track_caller]
    fn same(src: &str) {
        assert_eq!(fmt(src), src);
    }

    #[test]
    fn already_formatted_text_is_unchanged() {
        same(
            "global score = 0;\nplayer lives: Number = 3;\n\n\
             rule \"Count\" on each_player(team: All) when self.is_alive() {\n    \
             score += 1;\n    wait(0.25);\n}\n",
        );
    }

    #[test]
    fn indentation_and_spacing_are_normalised() {
        let out = fmt("rule \"x\"{\nif a==b{x=1;}else if c{x=2;}else{ x = 3 ; }\n}");
        assert_eq!(
            out,
            "rule \"x\" {\n    if a == b {\n        x = 1;\n    } else if c {\n        x = 2;\n    } \
             else {\n        x = 3;\n    }\n}\n"
        );
    }

    /// A lone `\r` ends a line for the lexer, so the printer must not
    /// join the comments on either side of it into one (a `//!` line
    /// with a classic Mac line end failed `fmt`).
    #[test]
    fn a_lone_carriage_return_separates_comments() {
        for src in [
            "//! a\r//! b\nglobal x: Number = 0;\n",
            "// a\r// b\nglobal x: Number = 0;\n",
            "global x: Number = 0; // a\r// b\n",
            "// a\r\r// b\nglobal x: Number = 0;\n",
        ] {
            let out = fmt(src);
            let again = fmt(&out);
            assert_eq!(out, again, "{src:?}");
            assert_eq!(out.matches("//").count(), 2, "{src:?} -> {out:?}");
        }
        let blank = fmt("// a\r\r// b\nglobal x: Number = 0;\n");
        assert!(blank.starts_with("// a\n\n// b\n"), "{blank:?}");
    }

    #[test]
    fn comments_stay_where_they_were() {
        same(
            "// header\n\n/// Docs.\nrule \"x\" { // on the brace line\n    a = 1; // trailing\n    \
             // own line\n\n    b = 2;\n    /* before the end */\n}\n// the end\n",
        );
    }

    #[test]
    fn comments_inside_expressions_keep_the_statement_verbatim() {
        let src = "rule \"x\" {\n        f(a, /* why */ b);\n    g( c );\n}\n";
        assert_eq!(
            fmt(src),
            "rule \"x\" {\n    f(a, /* why */ b);\n    g(c);\n}\n"
        );
    }

    #[test]
    fn verbatim_statements_are_reindented() {
        let src = "rule \"x\" {\n  if a {\n      f(1, // one\n        2);\n  }\n}\n";
        assert_eq!(
            fmt(src),
            "rule \"x\" {\n    if a {\n        f(1, // one\n          2);\n    }\n}\n"
        );
    }

    #[test]
    fn blank_lines_collapse_to_one() {
        assert_eq!(
            fmt("global a;\n\n\n\nglobal b;\n"),
            "global a;\n\nglobal b;\n"
        );
    }

    #[test]
    fn long_calls_break_one_argument_per_line() {
        let long = "x".repeat(40);
        let out = fmt(&format!("rule {{ f({long}, {long}, {long}); }}"));
        assert_eq!(
            out,
            format!(
                "rule {{\n    f(\n        {long},\n        {long},\n        {long},\n    );\n}}\n"
            )
        );
    }

    #[test]
    fn long_operator_chains_break_before_operators() {
        let long = "y".repeat(45);
        let out = fmt(&format!("rule {{ x = {long} + {long} * 2 + 1; }}"));
        assert_eq!(
            out,
            format!("rule {{\n    x = {long}\n        + {long} * 2\n        + 1;\n}}\n")
        );
    }

    #[test]
    fn parentheses_and_literals_keep_their_spelling() {
        same(
            "const A = (1 + 2) * 1.50;\nconst B = \"a\\tb\";\nconst C = 1_000;\nconst D = -2 ** 2;\n",
        );
    }

    #[test]
    fn match_arms_keep_their_form() {
        same(
            "rule {\n    match x {\n        1 | 2 => y = 1,\n        3 => {\n            y = 2;\n        }\n        \
             // rest\n        _ => f(),\n    }\n}\n",
        );
    }

    #[test]
    fn multi_line_strings_are_not_reindented() {
        same("rule {\n    f(1, // c\n        \"a\n  b\");\n}\n");
    }

    #[test]
    fn an_impl_block_opens_on_its_own_line() {
        // Its first item, doc comment or not, was glued to the brace
        // (`impl R {/// Doc.`), as in `std/round.ovr`.
        same(
            "impl R {\n    /// Doc.\n    pub fn f() -> Number {\n        1\n    }\n\n    \
             fn g() {}\n}\n",
        );
        same("impl R {\n    fn g() {}\n}\n");
        same("trait T {\n    /// Doc.\n    fn g(&self);\n}\n");
        same("impl R { // why\n    fn g() {}\n}\n");
        assert_eq!(fmt("impl R {fn g() {}}"), "impl R {\n    fn g() {}\n}\n");
    }

    #[test]
    fn a_doc_comment_glued_to_a_brace_is_moved_to_its_own_line() {
        // rc.4's formatter wrote `impl R {/// Doc.`: formatting that text
        // again repairs it rather than keeping the doc on the brace line.
        let want = "impl R {\n    /// Doc.\n    fn g() {}\n}\n";
        assert_eq!(fmt("impl R {/// Doc.\n    fn g() {}\n}\n"), want);
        assert_eq!(fmt("impl R { /// Doc.\n    fn g() {}\n}\n"), want);
        assert_eq!(
            fmt("trait T {/// Doc.\n    fn g(&self);\n}\n"),
            "trait T {\n    /// Doc.\n    fn g(&self);\n}\n"
        );
        // A plain comment on the brace line stays there.
        same("impl R { // why\n    fn g() {}\n}\n");
    }

    #[test]
    fn formatting_is_deterministic_across_runs_and_threads() {
        // A flaky "std/round.ovr is not formatted" was reported: the same
        // text must format to the same bytes every time, on any thread,
        // and formatting the output again must change nothing.
        let src = include_str!("../../overrust-compiler/std/round.ovr");
        let first = fmt(src);
        assert_eq!(fmt(&first), first, "not idempotent");
        let runs: Vec<String> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..8)
                .map(|_| s.spawn(|| (0..8).map(|_| fmt(src)).collect::<Vec<_>>()))
                .collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        assert_eq!(runs.len(), 64);
        assert!(
            runs.iter().all(|r| *r == first),
            "output varied between runs"
        );
    }

    #[test]
    fn keywords_in_attributes_stay_bare_words() {
        // `global` and `player` were written `r#global` and `r#player`.
        same("#[subroutine(global)]\nfn f() {}\n\n#[subroutine(player)]\nfn g() {}\n");
        same("#[test(players: 2)]\nfn t() {}\n");
        // Outside attributes a keyword used as a name keeps its `r#`.
        same("rule \"x\" {\n    r#global = 1;\n}\n");
    }

    #[test]
    fn syntax_errors_are_reported_not_formatted() {
        assert!(matches!(format("rule {"), Err(FormatError::Syntax(_))));
    }

    #[test]
    fn settings_are_kept_verbatim() {
        same("settings {\n\tmain\n\t{\n\t\tDescription: \"x\"\n\t}\n}\n");
    }

    #[test]
    fn enum_variants_with_fields_are_kept() {
        same(
            "enum State {\n    Idle,\n    Chasing { target: Player },\n    Cooldown(Number),\n    Pair(Number, Bool) = 5,\n}\n",
        );
    }

    #[test]
    fn variant_values_and_patterns_are_kept() {
        same(concat!(
            "rule \"x\" {\n",
            "    s = State::Chasing { target: p };\n",
            "    s = State::Cooldown(3);\n",
            "    match s {\n",
            "        State::Idle => a = 1,\n",
            "        State::Chasing { target, .. } => a = 2,\n",
            "        State::Cooldown(_) => a = 3,\n",
            "    }\n",
            "    if let State::Cooldown(t) = s {\n",
            "        a = t;\n",
            "    } else if let State::Chasing { target: who } = s {\n",
            "        a = 4;\n",
            "    }\n",
            "    b = if let State::Cooldown(t) = s { t } else { 0 };\n",
            "}\n",
        ));
    }

    #[test]
    fn variant_fields_are_parsed() {
        use crate::ast::{ItemKind, VariantFields};
        let src = "enum S { A, B(Number, Player), C { x: Number } }";
        let parsed = parse(src).expect("parses");
        let ItemKind::Enum { variants, .. } = &parsed.ast.items[0].kind else {
            panic!("an enum")
        };
        assert!(matches!(variants[0].fields, VariantFields::Unit));
        assert!(matches!(&variants[1].fields, VariantFields::Tuple(t) if t.len() == 2));
        assert!(matches!(&variants[2].fields, VariantFields::Named(f) if f.len() == 1));
        assert!(!variants[0].has_fields() && variants[2].has_fields());
    }
}
