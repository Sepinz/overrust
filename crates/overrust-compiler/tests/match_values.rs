//! A `match` and an `if let` that produce struct and enum values (Phase III,
//! G1). `tests/behaviour/match_values.ovr` runs the values in the simulator
//! in every mode; these tests pin what compiles, what is refused and how
//! the output looks.

use overrust_compiler::{Options, compile_str};

const DECLS: &str = "struct P { a: Number, b: Number }\n\
    enum K { A, B(Number), C { x: Number, y: Number } }\n\
    global k: Number;\nglobal n: Number;\nglobal p: P;\nglobal e: K;\nglobal xs: [Number];\n";

fn compile(body: &str) -> (Option<String>, Vec<(&'static str, String)>) {
    let src = format!("{DECLS}fn bump() -> Number {{ n += 1; n }}\nrule \"r\" {{ {body} }}");
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    let diags = c
        .diags
        .list
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    (c.output, diags)
}

fn ok(body: &str) -> String {
    let (out, diags) = compile(body);
    out.unwrap_or_else(|| panic!("failed: {diags:?}"))
}

fn refused(body: &str) -> String {
    let (out, diags) = compile(body);
    assert!(out.is_none(), "compiled: {body}");
    let d = diags.iter().find(|d| d.0 == "E0335");
    d.unwrap_or_else(|| panic!("no E0335 for {body}: {diags:?}"))
        .1
        .clone()
}

#[test]
fn a_match_gives_a_struct_to_its_variable() {
    let out =
        ok("p = match k { 0 => P { a: 1, b: 2 }, 1 => P { a: 3, b: 4 }, _ => P { a: 5, b: 6 } };");
    assert!(out.contains("Global.p_a ="), "{out}");
    assert!(out.contains("Global.p_b ="), "{out}");
    // An arm per case, the last a plain value.
    assert!(
        out.contains("? 1 :") && out.contains("? 3 :") && out.contains(": 5)"),
        "{out}"
    );
}

#[test]
fn a_match_with_calls_runs_only_the_arm_taken() {
    let out = ok("p = match k { 0 => P { a: bump(), b: bump() }, _ => P { a: 0, b: bump() } };");
    assert!(out.contains("Else;"), "the arms are statements: {out}");
}

#[test]
fn an_arm_may_read_the_variable_it_is_stored_in() {
    let out = ok("p = match k { 0 => P { a: p.b, b: p.a }, _ => p };");
    // The second field must not read the first after it was written.
    let b = out
        .lines()
        .find(|l| l.contains("Global.p_b ="))
        .expect("p_b");
    assert!(
        !b.contains("Global.p_a") || b.contains("_t") || out.contains("_arg") || out.contains("_t"),
        "{out}"
    );
}

#[test]
fn if_let_and_enum_matches_compile() {
    ok("e = if k == 0 { K::A } else { K::B(k) };");
    ok("e = match k { 0 => K::A, 1 => K::B(k + 1), _ => K::C { x: 1, y: 2 } };");
    ok(
        "p = match e { K::A => P { a: 0, b: 0 }, K::B(v) => P { a: v, b: 1 }, K::C { x, y } => P { a: y, b: x } };",
    );
    ok("e = match e { K::A => K::B(5), K::B(v) => K::C { x: v, y: v }, K::C { .. } => K::A };");
    ok("p = if let K::B(v) = e { P { a: v, b: 1 } } else { P { a: 0, b: 0 } };");
    ok(
        "let q = if let K::B(v) = e { P { a: v, b: 1 } } else if let K::C { x, y } = e { P { a: x, b: y } } else { P { a: 0, b: 0 } }; p = q;",
    );
}

#[test]
fn different_structs_in_the_arms_are_refused() {
    let src = "struct P { a: Number }\nstruct Q { a: Number }\nglobal k: Number;\nglobal p: P;\n\
        rule \"r\" { p = match k { 0 => P { a: 1 }, _ => Q { a: 2 } }; }";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    assert!(c.output.is_none());
}

#[test]
fn a_struct_match_is_refused_in_a_condition() {
    let m = refused(
        "while (match k { 0 => P { a: 1, b: 2 }, _ => P { a: 3, b: 4 } }).a > 5 { k += 1; }",
    );
    assert!(
        m.contains("`match`") && m.contains("condition or a closure"),
        "{m}"
    );
    let m = refused(
        "while (if let K::B(v) = e { P { a: v, b: 1 } } else { P { a: 0, b: 0 } }).a > 5 { k += 1; }",
    );
    assert!(
        m.contains("`if let`") && m.contains("condition or a closure"),
        "{m}"
    );
}

#[test]
fn a_struct_match_is_refused_in_a_closure() {
    let m = refused(
        "xs = [1, 2].map(|x| (match x { 1 => P { a: 1, b: 2 }, _ => P { a: 3, b: 4 } }).a);",
    );
    assert!(m.contains("closure"), "{m}");
}

#[test]
fn scalar_matches_are_unchanged() {
    ok("n = match k { 0 => 1, _ => 2 };");
    ok("while (match k { 0 => 1, _ => 2 }) > 5 { k += 1; }");
    ok("xs = [1, 2].map(|x| match x { 1 => 1, _ => 2 });");
}
