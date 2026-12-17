//! A method call's receiver is its callee's first argument, and is checked
//! like one: `r.max()` with `r: Array<Number>` once compiled to
//! `Max(Global.r, 0)`, and `r.abs()` to `Absolute Value(Global.r)`, while
//! `max(r, 0)` and `abs(r)` were refused (E0451).

use overrust_compiler::{Options, compile_str};

fn compile(src: &str) -> overrust_compiler::Compilation {
    compile_str("recv.ovr", src, Options::default()).0
}

fn codes(src: &str) -> Vec<&'static str> {
    compile(src).diags.list.iter().map(|d| d.code).collect()
}

fn output(src: &str) -> String {
    let c = compile(src);
    c.output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list))
}

fn prog(body: &str, items: &str) -> String {
    format!(
        "global b: Number = 0;\nglobal r: Array<Number> = [];\n{items}\n\
         rule \"r\" on ongoing_global {{\n{body}\n}}\n"
    )
}

#[test]
fn catalog_methods_refuse_a_receiver_of_the_wrong_type() {
    for (method, positional) in [
        ("r.max()", "max(r, 0)"),
        ("r.abs()", "abs(r)"),
        ("r.min(1)", "min(r, 1)"),
        ("r.sqrt()", "sqrt(r)"),
    ] {
        let m = codes(&prog(&format!("b = {method};"), ""));
        let p = codes(&prog(&format!("b = {positional};"), ""));
        assert!(p.contains(&"E0451"), "{positional}: {p:?}");
        assert_eq!(m, p, "{method} against {positional}");
    }
}

#[test]
fn a_catalog_action_method_refuses_it_too() {
    let m = codes(&prog("b.set_status(Status::Burning, 1);", ""));
    assert!(m.contains(&"E0451"), "{m:?}");
}

#[test]
fn user_functions_refuse_a_receiver_of_the_wrong_type() {
    let items = "fn twice(x: Number) -> Number { x * 2 }";
    let m = codes(&prog("b = r.twice();", items));
    let p = codes(&prog("b = twice(r);", items));
    assert!(!p.is_empty(), "positional form is accepted");
    assert_eq!(m, p);
}

#[test]
fn impl_methods_on_a_built_in_type_are_checked() {
    let items = "trait Dbl { fn dbl(self) -> Number; }\nimpl Dbl for Number { fn dbl(self) -> Number { self * 2 } }";
    // The receiver is a Number: fine. An array has no such method.
    let ok = codes(&prog("b = b.dbl();", items));
    assert!(ok.is_empty(), "{ok:?}");
    let bad = codes(&prog("b = r.dbl();", items));
    assert!(!bad.is_empty());
}

#[test]
fn methods_agree_with_the_positional_form_where_valid() {
    let pairs = [
        ("b = r.len();", "b = len(r);"),
        ("b = r.sum();", "b = sum(r);"),
        ("b = r.index_of(2);", "b = index_of(r, 2);"),
        (
            "if r.contains(2) { b = 1; }",
            "if contains(r, 2) { b = 1; }",
        ),
        ("b = r.map(|x| x + 1).len();", "b = len(map(r, |x| x + 1));"),
        ("b = b.max(3);", "b = max(b, 3);"),
        ("b = b.abs();", "b = abs(b);"),
        ("b = (b - 2).abs().min(4);", "b = min(abs(b - 2), 4);"),
        ("b = r.first();", "b = first(r);"),
        ("b = r.sorted().len();", "b = len(sorted(r));"),
    ];
    for (m, p) in pairs {
        let (cm, cp) = (compile(&prog(m, "")), compile(&prog(p, "")));
        if cp.output.is_none() {
            // Not every positional spelling exists; the method must still compile.
            output(&prog(m, ""));
            continue;
        }
        assert_eq!(output(&prog(m, "")), output(&prog(p, "")), "{m}");
        drop((cm, cp));
    }
}

#[test]
fn struct_and_generic_receivers_still_work() {
    let items = "\
struct P { x: Number }
impl P { fn get(&self) -> Number { self.x } fn bump(&mut self) { self.x += 1; } }
fn first_or<T>(a: Array<T>, d: T) -> T { if a.len() > 0 { a[0] } else { d } }
fn plus(x: Number, y: Number) -> Number { x + y }
global p: P = P { x: 1 };
global ps: Array<P> = [];
";
    let body = "b = p.get(); p.bump(); b = r.first_or(7); b = b.plus(2); b = ps.len();";
    let out = output(&prog(body, items));
    assert!(!out.is_empty());
}

#[test]
fn mutation_methods_need_an_array_receiver() {
    for body in ["b.push(1);", "b.remove(1);", "b.remove_at(0);"] {
        let c = codes(&prog(body, ""));
        assert_eq!(c, ["E0444"], "{body}");
    }
    let ok = "global q: Array<Array<Number>> = [];";
    for body in [
        "r.push(1);",
        "r.remove(1);",
        "r.remove_at(0);",
        "q[0].push(1);",
    ] {
        let c = codes(&prog(body, ok));
        assert!(c.is_empty(), "{body}: {c:?}");
    }
    assert_eq!(codes(&prog("q[0][0].push(1);", ok)), ["E0444"]);
}

#[test]
fn a_path_call_checks_its_self_argument() {
    let items = "\
struct P { x: Number }
impl P { fn get(&self) -> Number { self.x } }
trait Dbl { fn dbl(self) -> Number; }
impl Dbl for Number { fn dbl(self) -> Number { self * 2 } }
global p: P = P { x: 1 };
";
    for body in ["b = Number::dbl(r);", "b = P::get(r);", "b = P::get(b);"] {
        let c = codes(&prog(body, items));
        assert!(
            !c.is_empty() && c.iter().all(|c| *c == "E0313"),
            "{body}: {c:?}"
        );
    }
    for body in ["b = Number::dbl(b);", "b = P::get(p);", "b = b.dbl();"] {
        let c = codes(&prog(body, items));
        assert!(c.is_empty(), "{body}: {c:?}");
    }
}
