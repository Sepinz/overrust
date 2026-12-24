//! `sum` and `sum_by` (Phase II A4): how they compile, and where they are
//! refused. What they compute is in `tests/behaviour/sum.ovr` (run in
//! every mode by `tests/simulate.rs`) and in the struct-array differential
//! (`tests/v03`).

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::check::nested_lambda_count;
use overrust_workshop::parse_workshop;

const HEAD: &str = "global xs: Array<Number> = [];\n\
    global ys: Array<Number> = [];\n\
    global out: Number = 0;\n\
    struct Z { r: Number, w: Number }\n\
    global zs: Array<Z> = [];\n";

fn compile(body: &str, opts: Options) -> (Option<String>, Vec<&'static str>) {
    let src = format!("{HEAD}{body}");
    let (c, _) = compile_str("sum.ovr", &src, opts);
    (c.output, c.diags.list.iter().map(|d| d.code).collect())
}

fn ok(body: &str) -> String {
    let (out, codes) = compile(body, Options::default());
    out.unwrap_or_else(|| panic!("{codes:?}"))
}

fn codes(body: &str) -> Vec<&'static str> {
    compile(body, Options::default()).1
}

/// The value in index order, one add at a time, in a loop that reads the
/// array element by element: no array function at all.
#[test]
fn a_sum_is_a_loop_in_index_order() {
    let out = ok("rule \"r\" { out = xs.sum(); }");
    assert!(out.contains("For Global Variable("), "{out}");
    assert!(out.contains("+= Global.xs["), "{out}");
    for f in [
        "Filtered Array",
        "Mapped Array",
        "Sorted Array",
        "Is True For",
    ] {
        assert!(!out.contains(f), "{f} in {out}");
    }
}

/// An empty array adds nothing: the total starts at 0.
#[test]
fn the_total_starts_at_zero() {
    let out = ok("rule \"r\" { out = xs.sum(); }");
    let loop_at = out.find("For Global Variable(").unwrap();
    let before = &out[..loop_at];
    assert!(before.trim_end().ends_with("= 0;"), "{out}");
}

#[test]
fn each_sum_is_its_own_loop() {
    let out = ok("rule \"r\" { out = xs.sum() + ys.sum() + zs.sum_by(|z| z.r); }");
    assert_eq!(out.matches("For Global Variable(").count(), 3, "{out}");
}

/// The closure's body is a statement of the loop, so an array function in
/// it stands in no other's argument, and one that reads the element is not
/// refused (E0535).
#[test]
fn an_array_function_in_the_closure_nests_in_nothing() {
    for body in [
        "rule \"r\" { out = xs.sum_by(|x| ys.filter(|y| y < x).len()); }",
        "rule \"r\" { out = zs.sum_by(|z| xs.filter(|x| x > z.r).len()); }",
        "rule \"r\" { out = zs.filter(|z| z.w > 1).sum_by(|z| ys.sum_by(|y| y * z.r)); }",
    ] {
        let out = ok(body);
        let mut d = Diagnostics::new();
        let p = parse_workshop(&out, 0, &mut d);
        assert_eq!(nested_lambda_count(&p), 0, "{body}\n{out}");
    }
}

#[test]
fn the_same_output_in_the_other_modes() {
    let body = "rule \"r\" { out = xs.sum_by(|x, i| x * i) + zs.sum_by(|z| z.r); }";
    for opts in [
        Options::default(),
        Options {
            optimize: false,
            ..Options::default()
        },
    ] {
        let (out, codes) = compile(body, opts);
        assert!(out.is_some(), "{codes:?}");
    }
}

/// A loop cannot go where no statement can run before the value is used,
/// nor where the game keeps evaluating the argument.
#[test]
fn a_loop_is_refused_where_it_cannot_go() {
    for body in [
        "rule \"r\" when xs.sum() > 3 { out = 1; }",
        "rule \"r\" { while xs.sum_by(|x| x) < 3 { out += 1; } }",
        "rule \"r\" { if out > 5 { out = 1; } else if xs.sum() > 3 { out = 2; } }",
        "rule \"r\" { out = ys.filter(|y| y > xs.sum()).len(); }",
        "rule \"r\" { out = zs.filter(|z| z.r > xs.sum()).len(); }",
        "rule \"r\" { out = xs.sum_by(|x| 1) + ys.any(|y| y > zs.sum_by(|z| z.r)); }",
        "rule \"r\" { create_hud_text(visible_to: all_players(), header: format!(\"{}\", xs.sum()), location: HudLocation::Left, sort_order: 1); }",
    ] {
        let c = codes(body);
        assert!(c.contains(&"E0537"), "{body}: {c:?}");
    }
}

/// Where a statement can come first, it can go.
#[test]
fn a_loop_goes_where_a_statement_can_come_first() {
    for body in [
        "rule \"r\" { let t = xs.sum(); out = t; }",
        "rule \"r\" { if xs.sum() > 3 { out = 1; } }",
        "rule \"r\" { out = (if xs.sum() > 3 { 1 } else { 2 }) + ys.sum(); }",
        "rule \"r\" { for i in 0..xs.sum() { out += 1; } }",
        "rule \"r\" { big_message(all_players(), format!(\"{}\", xs.sum())); }",
        "fn total(a: [Number]) -> Number { a.sum() } rule \"r\" { out = total(xs); }",
        "#[subroutine] fn s() { out = xs.sum_by(|x| x); } rule \"r\" { s(); }",
    ] {
        let c = codes(body);
        assert!(c.is_empty(), "{body}: {c:?}");
    }
}

#[test]
fn wrong_uses_are_errors() {
    let want = [
        ("rule \"r\" { out = xs.sum(1); }", "E0463"),
        ("rule \"r\" { out = xs.sum_by(); }", "E0463"),
        ("rule \"r\" { out = zs.sum(); }", "E0335"),
        ("rule \"r\" { out = zs.sum(|z| z.r); }", "E0463"),
        ("rule \"r\" { out = xs.sum_by(out); }", "E0335"),
        ("rule \"r\" { out = xs.sum_by(|x| x > 1); }", "E0313"),
        ("rule \"r\" { out = xs.sum_by(|x, i, j| x); }", "E0452"),
    ];
    for (body, code) in want {
        let c = codes(body);
        assert!(c.contains(&code), "{body}: {c:?}");
    }
}

/// A function the user names `sum` still wins, as for every method.
#[test]
fn a_user_function_named_sum_wins_on_a_plain_array() {
    let c = codes("fn sum(_a: [Number]) -> Number { 7 } rule \"r\" { out = xs.sum(); }");
    assert!(c.is_empty(), "{c:?}");
}

/// A bare `sum()` adds two elements an iteration (a read past the end is
/// 0, so an odd length needs no tail); a closure's term is not 0 there, so
/// `sum_by` adds one, and so does the sum of an array of structs.
#[test]
fn only_a_bare_sum_takes_two_elements_an_iteration() {
    let two = ok("rule \"r\" { out = xs.sum(); }");
    assert!(two.contains("Count Of(Global.xs), 2);"), "{two}");
    assert!(two.contains("+ 1]"), "{two}");
    for body in [
        "rule \"r\" { out = xs.sum_by(|x| x + 1); }",
        "rule \"r\" { out = zs.sum_by(|z| z.r + 1); }",
    ] {
        let one = ok(body);
        assert!(!one.contains("+ 1]"), "{one}");
        assert!(one.contains(", True);"), "{one}");
    }
}

/// An inlined helper's `let` is a statement that runs once; where its
/// caller is an argument the game keeps evaluating, the loop is refused too,
/// naming the helper.
#[test]
fn a_helper_called_from_a_live_argument_is_refused() {
    for call in [
        "wait_until(total() > 3, 10);",
        "create_hud_text(visible_to: all_players(), header: format!(\"{}\", total()), location: HudLocation::Left, sort_order: 1);",
    ] {
        let src = format!(
            "{HEAD}fn total() -> Number {{ let t = xs.sum(); t + 1 }}\nrule \"r\" {{ {call} }}"
        );
        let (c, _) = compile_str("sum.ovr", &src, Options::default());
        let d = c.diags.list.iter().find(|d| d.code == "E0537");
        let d = d.unwrap_or_else(|| panic!("{call}: {:?}", c.diags.list));
        assert!(d.message.contains("`total`"), "{}", d.message);
    }
    // Outside a live argument the same helper is fine.
    let c =
        codes("fn total() -> Number { let t = xs.sum(); t + 1 }\nrule \"r\" { out = total(); }");
    assert!(c.is_empty(), "{c:?}");
}

/// A sum of a literal array of numbers is folded, so it goes anywhere.
#[test]
fn a_literal_sum_is_folded() {
    let out = ok(
        "const C: Number = [4, 5, 6].sum();\nrule \"r\" when [1, 2].sum() > 2 { out = C + [].sum(); }",
    );
    assert!(out.contains("15"), "{out}");
    assert!(!out.contains("For Global Variable("), "{out}");
    let c = codes(
        "const C: Number = [4, 5].sum_by(|x| x);
rule \"r\" { out = C; }",
    );
    assert!(c.contains(&"E0537"), "{c:?}");
}

/// An element that is plainly not a number is refused; one whose type is
/// `Any` is not (the elements must be numbers).
#[test]
fn elements_that_are_not_numbers_are_refused() {
    for body in [
        "rule \"r\" { out = [\"a\", 1].sum(); }",
        "rule \"r\" { out = [1, null].sum(); }",
        "rule \"r\" { out = xs.sum_by(|x| null); }",
    ] {
        let c = codes(body);
        assert!(c.contains(&"E0313"), "{body}: {c:?}");
    }
    let c = codes("fn t(a: [Any]) -> Number { a.sum() } rule \"r\" { out = t(xs); }");
    assert!(c.is_empty(), "{c:?}");
}
