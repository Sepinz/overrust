//! A `&self` method called on a struct made at the call reads the values the
//! struct was made with, whatever the body did before it reads them
//! (`lower/call.rs`, `bind_struct_param`).

use overrust_compiler::{Options, compile_str};

const HEAD: &str = "struct Num { v: Number }\nglobal n: Number;\nglobal got: Number;\n\
    impl Num {\n\
    fn bump(&self) { n += 1; got = self.v; }\n\
    fn plain(&self) -> Number { self.v }\n}\n";

fn compiled(body: &str) -> String {
    let src = format!("{HEAD}rule \"r\" {{ {body} }}\n");
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    c.output
        .unwrap_or_else(|| panic!("{body}: {:?}", c.diags.list))
}

/// Where `a` and then `b` are in `out`.
fn in_order(out: &str, a: &str, b: &str) {
    let at = |x: &str| out.find(x).unwrap_or_else(|| panic!("no `{x}` in:\n{out}"));
    assert!(at(a) < at(b), "`{a}` is not before `{b}` in:\n{out}");
}

#[test]
fn a_computed_field_is_read_before_the_body_changes_it() {
    let out = compiled("n = 5; Num { v: n * 2 }.bump();");
    in_order(&out, "= Global.n * 2;", "Global.n += 1;");
    let out = compiled("n = 5; Num { v: n }.bump();");
    in_order(&out, "= Global.n;", "Global.n += 1;");
}

#[test]
fn a_constant_field_and_a_method_that_only_reads_cost_no_variable() {
    for body in ["Num { v: 3 }.bump();", "got = Num { v: n * 2 }.plain();"] {
        let out = compiled(body);
        assert!(!out.contains("_tmp"), "{body}:\n{out}");
    }
}
