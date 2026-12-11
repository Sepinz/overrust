//! The width functions (Phase II D4): the interface OverPy 9.7 has, with
//! the results of the measured table (`overpy/widths.rs`).

use super::tests::{compile, ok, rule};
use crate::overpy::widths;

/// The first value written to `x` in `Set Global Variable(x, ...)`.
fn set_x(body: &str) -> String {
    let t = rule(&format!("    x = {body}\n"));
    let at = t.find("Set Global Variable(x, ").expect(&t) + "Set Global Variable(x, ".len();
    let rest = &t[at..];
    rest[..rest.find(");").unwrap()].to_string()
}

/// The text of `Custom String("...")` written to `x`.
fn string_x(body: &str) -> String {
    let v = set_x(body);
    v.strip_prefix("Custom String(\"")
        .and_then(|v| v.strip_suffix("\")"))
        .unwrap_or_else(|| panic!("not a string: {v}"))
        .to_string()
}

/// The first error's code and message when `src` is refused.
fn refused(body: &str) -> (String, String) {
    let src = format!("globalvar x\nrule \"r\":\n    {body}\n");
    let (_, d) = compile(&[("main.opy", &src)]);
    let e = d
        .list
        .iter()
        .find(|e| e.severity == overrust_syntax::Severity::Error)
        .unwrap_or_else(|| panic!("`{body}` was accepted"));
    (e.code.to_string(), e.message.to_string())
}

fn width(s: &str) -> f64 {
    widths::visual_length(s).unwrap()
}

#[test]
fn str_visual_length_is_the_sum_of_the_table() {
    for text in ["", "H", "HELLO", "Hello World", "a b", "\u{e9}\u{df}", " "] {
        let want = width(text).round();
        assert_eq!(
            set_x(&format!("strVisualLength(\"{text}\")")),
            format!("{want}"),
            "{text:?}"
        );
    }
    // The table's own numbers: a space and the em space.
    assert_eq!(set_x("strVisualLength(\" \")"), "123");
    assert_eq!(set_x("strVisualLength(\"\u{2003}\")"), "512");
}

#[test]
fn str_visual_length_of_nothing_and_of_zero_width_characters() {
    assert_eq!(set_x("strVisualLength(\"\")"), "0");
    assert_eq!(set_x("strVisualLength(\"\\u200b\")"), "0");
    assert_eq!(set_x("strVisualLength(\"\\u00ad\")"), "0");
    assert_eq!(
        set_x("strVisualLength(\"A\\u200bA\")"),
        set_x("strVisualLength(\"AA\")")
    );
}

#[test]
fn str_visual_length_takes_the_text_by_keyword_and_through_prefixes() {
    assert_eq!(
        set_x("strVisualLength(text=\"HI\")"),
        set_x("strVisualLength(\"HI\")")
    );
    // `w` widens each character to the full-width one: two of those are
    // not in the table, so it is refused, naming the character.
    let (code, msg) = refused("x = strVisualLength(w\"ab\")");
    assert_eq!(code, "E0977");
    assert!(msg.contains("U+FF41"), "{msg}");
    // Joined literals are one string.
    assert_eq!(
        set_x("strVisualLength(\"A\" \"B\")"),
        set_x("strVisualLength(\"AB\")")
    );
}

#[test]
fn an_unmeasured_character_is_named() {
    for (src, cp) in [
        ("strVisualLength(\"A\\tB\")", "U+0009"),
        ("strVisualLength(\"AB\u{2603}\")", "U+2603"),
        ("spacesForString(\"A\u{1F600}\")", "U+1F600"),
        ("spacesForString(\"AB\u{ff41}\")", "U+FF41"),
    ] {
        let (code, msg) = refused(&format!("x = {src}"));
        assert_eq!(code, "E0977", "{src}: {msg}");
        assert!(msg.contains(cp), "{src}: {msg}");
    }
}

#[test]
fn literals_only_as_in_overpy() {
    let (code, msg) = refused("x = strVisualLength(y)");
    assert_eq!(code, "E0984", "{msg}");
    assert_eq!(refused("x = strVisualLength(1)").0, "E0984");
    assert_eq!(refused("x = spacesForString(y)").0, "E0984");
    assert_eq!(refused("x = spacesForLength(y)").0, "E0984");
    assert_eq!(refused("x = spacesForLength(\"a\")").0, "E0984");
    assert_eq!(refused("x = strVisualLength(\"a\\nb\")").0, "E0984");
    assert_eq!(refused("x = spacesForString(\"a\\nb\")").0, "E0984");
    // A format field that has no value is E0947, as in any string.
    assert_eq!(refused("x = strVisualLength(\"{0}\")").0, "E0947");
    // Arity and names.
    assert_eq!(refused("x = strVisualLength()").0, "E0955");
    assert_eq!(refused("x = strVisualLength(\"a\", \"b\")").0, "E0955");
    assert_eq!(refused("x = spacesForLength(length=1, 2)").0, "E0955");
    assert_eq!(refused("x = spacesForLength(text=1)").0, "E0955");
}

#[test]
fn spaces_for_length_writes_the_nearest_padding() {
    for target in [0.0, 1.0, 32.0, 100.0, 512.0, 700.0, 1000.0, 5000.0] {
        let s = string_x(&format!("spacesForLength({target})"));
        let p = widths::pad_for_length(target);
        assert_eq!(s, p.text, "{target}");
        assert!(
            (width(&s) - target).abs() <= widths::pad_error_bound(),
            "{target}"
        );
    }
    assert_eq!(string_x("spacesForLength(512)"), "\u{2003}");
    assert_eq!(string_x("spacesForLength(0)"), "");
    assert_eq!(string_x("spacesForLength(-7)"), "");
    assert_eq!(string_x("spacesForLength(length=256)"), "\u{2002}");
}

#[test]
fn spaces_for_length_works_out_literal_arithmetic() {
    assert_eq!(
        string_x("spacesForLength(256 + 256)"),
        string_x("spacesForLength(512)")
    );
    assert_eq!(
        string_x("spacesForLength(2 * 3 * 100)"),
        string_x("spacesForLength(600)")
    );
    assert_eq!(string_x("spacesForLength(-(-512))"), "\u{2003}");
    assert_eq!(
        string_x("spacesForLength(1000 - strVisualLength(\"HI\"))"),
        string_x(&format!(
            "spacesForLength({})",
            1000.0 - width("HI").round()
        ))
    );
}

#[test]
fn spaces_for_length_with_a_length_not_exactly_achievable() {
    // 16.1 is nearer one hair space (32) than none; 15.9 is nearer none.
    assert_eq!(string_x("spacesForLength(16.1)"), "\u{200a}");
    assert_eq!(string_x("spacesForLength(15.9)"), "");
    // A fraction is a target like any other.
    let s = string_x("spacesForLength(100.4)");
    assert!((width(&s) - 100.4).abs() < 3.0, "{s:?}");
}

#[test]
fn spaces_for_length_refuses_a_padding_that_is_too_long() {
    let (code, _) = refused("x = spacesForLength(100000000)");
    assert_eq!(code, "E0984");
}

#[test]
fn spaces_for_string_is_as_wide_as_the_string() {
    for text in [
        "HELLO",
        "Hello World",
        "i",
        "W",
        "a b c",
        "\u{e9}",
        "\u{4e2d}",
        "   ",
    ] {
        let s = string_x(&format!("spacesForString(\"{text}\")"));
        assert!(
            (width(&s) - width(text)).abs() <= widths::pad_error_bound(),
            "{text:?}"
        );
        assert!(s.chars().all(char::is_whitespace), "{s:?}");
    }
    // The em space is exactly one em wide (the CJK character is 502 units).
    assert_eq!(string_x("spacesForString(\"\u{2003}\")"), "\u{2003}");
    assert_eq!(string_x("spacesForString(\"\")"), "");
    assert_eq!(string_x("spacesForString(\"\\u200b\")"), "");
    assert_eq!(string_x("spacesForString(text=\"\u{2003}\")"), "\u{2003}");
}

#[test]
fn the_functions_work_where_a_macro_names_the_literal() {
    let t = ok("#!define PAD \"HELLO\"\nglobalvar x\nrule \"r\":\n    x = strVisualLength(PAD)\n");
    let want = width("HELLO").round();
    assert!(
        t.contains(&format!("Set Global Variable(x, {want})")),
        "{t}"
    );
}

fn cased(args: &str) -> String {
    ok(&format!(
        "rule \"r\":\n    createCasedProgressBarIwt({args})\n"
    ))
}

#[test]
fn a_cased_bar_is_one_progress_bar_for_each_text() {
    let t = cased(
        "3, getAllPlayers(), \"HELLO 1\", vect(1, 2, 3), 2.5, Clip.NONE, Color.RED, ProgressWorldTextReeval.VISIBILITY, SpecVisibility.ALWAYS",
    );
    let rows: Vec<&str> = t
        .lines()
        .filter(|l| l.contains("Create Progress Bar"))
        .collect();
    assert_eq!(rows.len(), 3, "{t}");
    for (k, r) in rows.iter().enumerate() {
        let want = format!(
            "Create Progress Bar In-World Text(All Players(All Teams), {k}, Custom String(\"HELLO 1\u{ad}\"), Vector(1, 2, 3), 2.5, Do Not Clip, Color(White), Color(Red), Visible To, Visible Always);"
        );
        assert!(r.contains(&want), "{r}\n{want}");
    }
}

#[test]
fn a_cased_bar_leaves_out_what_overpy_leaves_out() {
    let t = cased("text=\"A\", position=vect(0, 0, 0), scale=1");
    // Three texts, to all players, not clipped, white, as OverPy writes.
    assert_eq!(t.matches("Create Progress Bar").count(), 3, "{t}");
    assert!(t.contains(
        "Create Progress Bar In-World Text(All Players(All Teams), 2, Custom String(\"A\u{ad}\"), Vector(0, 0, 0), 1, Do Not Clip, Color(White), Color(White), Visible To Position Values and Color, Default Visibility);"
    ), "{t}");
    let t = cased(
        "5, text=\"A\", position=vect(0, 0, 0), scale=1, clipping=Clip.SURFACES, textColor=Color.BLUE, nonTeamSpectators=SpecVisibility.NEVER",
    );
    assert_eq!(t.matches("Create Progress Bar").count(), 5, "{t}");
    assert!(
        t.contains("Clip Against Surfaces, Color(White), Color(Blue)"),
        "{t}"
    );
    assert!(t.contains("Visible Never"), "{t}");
}

#[test]
fn a_cased_bar_checks_its_arguments() {
    let body = |a: &str| refused_stmt(&format!("createCasedProgressBarIwt({a})"));
    let ok_rest = "text=\"A\", position=vect(0, 0, 0), scale=1";
    assert_eq!(body(&format!("1, {ok_rest}")).0, "E0984");
    assert_eq!(body(&format!("7, {ok_rest}")).0, "E0984");
    assert_eq!(body(&format!("2.5, {ok_rest}")).0, "E0984");
    assert_eq!(body(&format!("y, {ok_rest}")).0, "E0984");
    assert_eq!(body("2, text=\"A\", position=vect(0, 0, 0)").0, "E0955");
    assert_eq!(body("2, scale=1, position=vect(0, 0, 0)").0, "E0955");
    assert_eq!(body("2, getAllPlayers(), y, vect(0, 0, 0), 1").0, "E0984");
    assert_eq!(
        body("2, getAllPlayers(), \"A\\rB\", vect(0, 0, 0), 1").0,
        "E0984"
    );
    assert_eq!(
        body("2, getAllPlayers(), \"{0}\", vect(0, 0, 0), 1").0,
        "E0947"
    );
    assert_eq!(body(&format!("2, {ok_rest}, nope=1")).0, "E0955");
    // As in OverPy a call that starts with the players, not the count,
    // is refused: with four arguments its scale is missing, and with five
    // its first is not a literal number.
    assert_eq!(body("getAllPlayers(), \"A\", vect(0, 0, 0), 2").0, "E0955");
    assert_eq!(
        body("getAllPlayers(), getAllPlayers(), \"A\", vect(0, 0, 0), 2").0,
        "E0984"
    );
}

fn refused_stmt(stmt: &str) -> (String, String) {
    let src = format!("globalvar y\nrule \"r\":\n    {stmt}\n");
    let (_, d) = compile(&[("main.opy", &src)]);
    let e = d
        .list
        .iter()
        .find(|e| e.severity == overrust_syntax::Severity::Error)
        .unwrap_or_else(|| panic!("`{stmt}` was accepted"));
    (e.code.to_string(), e.message.to_string())
}

#[test]
fn a_cased_bar_with_a_lowercase_letter_is_refused_naming_it() {
    let (code, msg) =
        refused_stmt("createCasedProgressBarIwt(2, getAllPlayers(), \"HeLLO\", vect(0, 0, 0), 1)");
    assert_eq!(code, "E0977");
    assert!(msg.contains("`e`") && msg.contains("U+FF45"), "{msg}");
    // `i`, `j` and `l` have other look-alikes.
    let (_, msg) =
        refused_stmt("createCasedProgressBarIwt(2, getAllPlayers(), \"Hi\", vect(0, 0, 0), 1)");
    assert!(msg.contains("U+0456"), "{msg}");
    let (_, msg) =
        refused_stmt("createCasedProgressBarIwt(2, getAllPlayers(), \"Hl\", vect(0, 0, 0), 1)");
    assert!(msg.contains("`l`"), "{msg}");
    // Accented lowercase letters are written as they are, as in OverPy.
    let t = cased("2, getAllPlayers(), \"\u{e9}\u{df}\", vect(0, 0, 0), 1");
    assert!(t.contains("Custom String(\"\u{e9}\u{df}\u{ad}\")"), "{t}");
}

#[test]
fn a_cased_bar_is_an_action() {
    let (code, _) =
        refused("x = createCasedProgressBarIwt(2, getAllPlayers(), \"A\", vect(0, 0, 0), 1)");
    assert_eq!(code, "E0957");
}

/// The text of the first `Create Progress Bar In-World Text`, which is
/// the same in every row.
fn cased_text(text: &str) -> String {
    let t = ok(&format!(
        "globalvar a\nglobalvar b\nrule \"r\":\n    createCasedProgressBarIwt(2, getAllPlayers(), {text}, null, 1.5)\n"
    ));
    let rows: Vec<&str> = t
        .lines()
        .filter(|l| l.contains("Create Progress Bar"))
        .collect();
    assert_eq!(rows.len(), 2, "{t}");
    let cut = |r: &str| {
        let at = r.find(", Custom String(").unwrap() + ", ".len();
        r[at..r.find("), Null, ").unwrap() + 1].to_string()
    };
    assert_eq!(cut(rows[0]), cut(rows[1]), "{t}");
    cut(rows[0])
}

#[test]
fn a_cased_bar_text_may_have_values_and_line_breaks() {
    let s = "\u{ad}";
    // Values stay fields; the soft hyphen follows them.
    assert_eq!(
        cased_text("\"AB{0}CD{1}\".format(a, b)"),
        format!("Custom String(\"AB{{0}}CD{{1}}{s}\", Global Variable(a), Global Variable(b))")
    );
    assert_eq!(
        cased_text("f\"AB{a}\""),
        format!("Custom String(\"AB{{0}}{s}\", Global Variable(a))")
    );
    // A line break is two spaces, the break and two spaces, and every line
    // ends with the soft hyphen (as OverPy writes it, observed).
    // (The Workshop text writes the break as `\n`.)
    assert_eq!(
        cased_text("\"A\\nB\""),
        format!("Custom String(\"A  {s}\\n  B{s}\")")
    );
    assert_eq!(
        cased_text("\"A\\n\\nB\""),
        format!("Custom String(\"A  {s}\\n    {s}\\n  B{s}\")")
    );
    assert_eq!(
        cased_text("\"\\n\""),
        format!("Custom String(\"  {s}\\n  {s}\")")
    );
    assert_eq!(cased_text("\"\""), format!("Custom String(\"{s}\")"));
    assert_eq!(
        cased_text("\"{0}\\nHELLO\".format(a)"),
        format!("Custom String(\"{{0}}  {s}\\n  HELLO{s}\", Global Variable(a))")
    );
    // A line break typed in the string is the same.
    assert_eq!(cased_text("\"A\nB\""), cased_text("\"A\\nB\""));
}

#[test]
fn a_cased_bar_leaves_colour_tags_and_fields_alone() {
    let s = "\u{ad}";
    assert_eq!(
        cased_text("\"A<fgFF00FFFF>B</fg>C\""),
        format!("Custom String(\"A<fgFF00FFFF>B</fg>C{s}\")")
    );
    // A lowercase letter in a field's braces is not a letter of the text.
    let t = cased_text("\"A{0}\".format(a)");
    assert!(t.contains("A{0}"), "{t}");
    // Other tags are laid out as text (OverPy puts their letters in rows).
    let (code, msg) = refused_stmt(
        "createCasedProgressBarIwt(2, getAllPlayers(), \"<txb667> A\", vect(0, 0, 0), 1)",
    );
    assert_eq!(code, "E0977");
    assert!(msg.contains("`t`"), "{msg}");
    // The digits of a colour tag may be in either case (observed).
    let t = cased_text("\"<fgff0000ff>X</fg>\"");
    assert!(t.contains("<fgff0000ff>X</fg>"), "{t}");
}

fn cased_refused(text: &str) -> (String, String) {
    refused_stmt(&format!(
        "createCasedProgressBarIwt(2, getAllPlayers(), {text}, vect(0, 0, 0), 1)"
    ))
}

#[test]
fn a_cased_bar_puts_literal_arguments_into_the_text() {
    let s = "\u{ad}";
    // Strings, numbers and null are substituted; the other values stay
    // fields, numbered in the order they are used (OverPy, observed).
    assert_eq!(
        cased_text("\"HP {} {}\".format(a, \"ABC\")"),
        format!("Custom String(\"HP {{0}} ABC{s}\", Global Variable(a))")
    );
    assert_eq!(
        cased_text("\"{0}{0}\".format(\"AB\")"),
        format!("Custom String(\"ABAB{s}\")")
    );
    assert_eq!(
        cased_text("\"{1} {0}\".format(a, b)"),
        format!("Custom String(\"{{0}} {{1}}{s}\", Global Variable(b), Global Variable(a))")
    );
    for (arg, shown) in [
        ("5", "5"),
        ("1.5", "1.50"),
        ("-2", "-2"),
        ("1+2", "3"),
        ("0.001", "0"),
        ("12.125", "12.13"),
        ("null", "0"),
    ] {
        assert_eq!(
            cased_text(&format!("\"N {{}}\".format({arg})")),
            format!("Custom String(\"N {shown}{s}\")"),
            "{arg}"
        );
    }
    // f-strings likewise.
    assert_eq!(
        cased_text("f\"X {'Y'}\""),
        format!("Custom String(\"X Y{s}\")")
    );
    // A lowercase letter in a literal argument is caught.
    let (code, msg) = cased_refused("\"HP {}\".format(\"abc\")");
    assert_eq!(code, "E0977");
    assert!(msg.contains("`a`"), "{msg}");
    assert_eq!(cased_refused("f\"X {'abc'}\"").0, "E0977");
    // Too few arguments is an error.
    assert_eq!(cased_refused("\"{1}\".format(y)").0, "E0947");
}

#[test]
fn a_cased_bar_reads_braces_as_overpy_does() {
    let s = "\u{ad}";
    // Doubled braces are text, doubled in the result, and their contents
    // are checked like any text.
    assert_eq!(cased_refused("\"{{abc}}\"").0, "E0977");
    assert_eq!(
        cased_text("\"{{X}}\""),
        format!("Custom String(\"{{{{X}}}}{s}\")")
    );
    assert_eq!(cased_text("\"}}\""), format!("Custom String(\"}}}}{s}\")"));
    assert_eq!(cased_text("\"{{\""), format!("Custom String(\"{{{{{s}\")"));
    // Other braces are text, not fields.
    assert_eq!(
        cased_text("\"X {ABC}\""),
        format!("Custom String(\"X {{ABC}}{s}\")")
    );
    assert_eq!(
        cased_text("\"X { }\""),
        format!("Custom String(\"X {{ }}{s}\")")
    );
    assert_eq!(cased_text("\"X {\""), format!("Custom String(\"X {{{s}\")"));
    assert_eq!(cased_refused("\"X {abc}\"").0, "E0977");
    // A field's own braces are not text.
    assert!(cased_text("\"{0}\".format(a)").contains("{0}"));
}

#[test]
fn spaces_for_length_refuses_a_length_that_is_not_a_number() {
    for len in ["(-1) ** 0.5", "10 ** 400", "-(10 ** 400)"] {
        let (code, msg) = refused(&format!("x = spacesForLength({len})"));
        assert_eq!(code, "E0984", "{len}: {msg}");
    }
    // 0 / 0 is 0 in the Workshop.
    assert_eq!(string_x("spacesForLength(0 / 0)"), "");
}

#[test]
fn spaces_for_length_rounds_by_the_exact_error() {
    // 16.004 is nearer the hair space (32) than nothing, by 0.008.
    assert_eq!(string_x("spacesForLength(16.004)"), "\u{200a}");
    assert_eq!(string_x("spacesForLength(15.996)"), "");
}
