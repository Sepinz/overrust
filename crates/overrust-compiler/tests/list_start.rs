//! A list declared without a value is set to `Empty Array` where the 0 a
//! variable starts at could show, and nowhere else.

use overrust_compiler::{Options, compile_str};

fn starts(src: &str) -> Vec<String> {
    let c = compile_str("t.ovr", src, Options::default()).0;
    let text = c
        .output
        .unwrap_or_else(|| panic!("{src}\n{:?}", c.diags.list));
    text.lines()
        .map(str::trim)
        .filter(|l| l.contains("= Empty Array;"))
        .map(|l| l.trim_end_matches(" = Empty Array;").to_string())
        .collect()
}

#[test]
fn a_list_whose_start_shows_is_set() {
    for (decl, body, want) in [
        ("global xs: [Number];", "xs.push(5);", "Global.xs"),
        ("global xs: [Number];", "xs.remove(5);", "Global.xs"),
        (
            "global xs: [Number]; global n: Any;",
            "n = xs;",
            "Global.xs",
        ),
        (
            "global xs: [Number]; global b: Bool;",
            "b = xs.contains(0);",
            "Global.xs",
        ),
        (
            "struct B { items: [Number], n: Number } global b: B;",
            "b.items.push(1);",
            "Global.b_items",
        ),
    ] {
        assert_eq!(
            starts(&format!("{decl} rule \"r\" {{ {body} }}")),
            [want],
            "{body}"
        );
    }
    let of_player = "player ys: [Number]; rule \"r\" on each_player { ys.push(5); }";
    assert_eq!(starts(of_player), ["Event Player.ys"]);
}

#[test]
fn a_list_whose_start_cannot_show_is_left_alone() {
    for body in [
        "n = xs.len();",
        "n = xs[2];",
        "xs[1] = 5;",
        "xs = [1, 2];",
        "xs = [1, 2]; n = xs[0] + xs.len();",
        "xs = [1]; xs.push(5);",
        "xs = [1]; wait(1); if n > 0 { xs.push(5); } n = xs.sorted(|x| x)[0];",
        "n = 1; loop { xs = [n]; xs.push(5); wait(1); }",
    ] {
        let src = format!("global xs: [Number]; global n: Number; rule \"r\" {{ {body} }}");
        assert_eq!(starts(&src), [""; 0], "{body}");
    }
    // Not a list, or one with a value.
    assert_eq!(starts("global n: Number; rule \"r\" { n += 5; }"), [""; 0]);
    let given = "global xs: [Number] = [1]; rule \"r\" { xs.push(5); }";
    assert_eq!(starts(given), [""; 0]);
}

/// A value given before counts only where it surely ran, for that variable.
#[test]
fn a_value_that_may_not_have_been_given_does_not_count() {
    for body in [
        "if n > 0 { xs = [1]; } xs.push(5);",
        "if n > 0 { xs = [1]; } else { xs.push(5); }",
        "while n > 0 { n = xs.sorted(|x| x)[0]; xs = [1]; wait(1); }",
        "xs.push(5); xs = [1];",
        "xs[1] = 2; xs.push(5);",
        "skip_if(n > 0, 1); xs = [1]; xs.push(5);",
    ] {
        let src = format!("global xs: [Number]; global n: Number; rule \"r\" {{ {body} }}");
        assert_eq!(starts(&src), ["Global.xs"], "{body}");
    }
    let other_rule = "global xs: [Number]; rule \"a\" { xs = [1]; } rule \"b\" { xs.push(5); }";
    assert_eq!(starts(other_rule), ["Global.xs"]);
    let other_player = "player ys: [Number]; rule \"r\" on each_player {
        host_player().ys = [1]; ys.push(5); }";
    assert_eq!(starts(other_player), ["Event Player.ys"]);
    let all_players = "player ys: [Number]; rule \"r\" on each_player {
        ys = [1]; for p in all_players() { p.ys.push(5); } }";
    assert_eq!(starts(all_players), ["Event Player.ys"]);
}

#[test]
fn nested_lists_and_generic_and_enum_fields_start_empty() {
    let src = "struct In { items: [Number], k: Number } struct Out { inner: In, w: Number }
        struct G<T> { list: Array<T>, n: Number } enum E { Many([Number]), Nothing }
        global o: Out; global g: G<Number>; global e: E; global rows: [[Number]];
        global bags: [In]; global r: Any;
        rule \"r\" { o.inner.items.push(1); g.list.push(2); rows.push([3]);
            bags.push(In { items: [4], k: 5 }); if let E::Many(xs) = e { r = xs; } }";
    let mut got = starts(src);
    got.sort();
    let want = [
        "bags_items",
        "bags_k",
        "e_s0",
        "g_list",
        "o_inner_items",
        "rows",
    ];
    assert_eq!(got, want.map(|n| format!("Global.{n}")));
}

/// An initial value that reads the list sees it empty.
#[test]
fn a_start_comes_before_the_programs_own_values() {
    let src = "global b: Bool = xs.contains(0); global xs: [Number]; player ys: [Number];
        rule \"r\" on each_player { ys.push(1); }";
    let c = compile_str("t.ovr", src, Options::default()).0;
    let text = c.output.expect("compiles");
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s}: {text}"));
    assert!(at("Global.xs = Empty Array;") < at("Global.b = "));
    assert!(at("initialize globals") < at("initialize player variables"));
    assert!(at("initialize player variables") < at("rule(\"r\")"));
}

#[test]
fn a_packed_struct_starts_its_lists_empty() {
    let src = "#[packed] struct B { n: Number, items: [Number] } global b: B;
        rule \"r\" { b.items.push(1); }";
    let c = compile_str("t.ovr", src, Options::default()).0;
    let text = c.output.expect("compiles");
    assert!(text.contains(", Empty Array);"), "{text}");
}
