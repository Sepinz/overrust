//! Writing one field of an element of a local array of structs. A field no
//! statement writes stays a constant without a variable; that must not stop a
//! write to another one. The values are in tests/behaviour.

use overrust_compiler::{Options, compile_str};

const DECLS: &str = "struct Bag { items: [Number], last: Number }
    global k: Number = 1; global out: Any;";

fn compile(body: &str) -> (Option<String>, Vec<String>) {
    let src = format!(
        "{DECLS} rule \"r\" {{ let mut ls = [Bag {{ items: [1], last: 1 }}, \
         Bag {{ items: [2], last: 2 }}]; {body} }}"
    );
    let c = compile_str("t.ovr", &src, Options::default()).0;
    let codes = c.diags.list.iter().map(|d| d.code.to_string()).collect();
    (c.output, codes)
}

#[test]
fn a_field_of_an_element_is_written_when_the_others_are_constants() {
    for body in [
        "ls[0].items = [9];",
        "ls[k].last += 1;",
        "ls[k].last = k;",
        "ls[0].items.push(4);",
        "ls[0].items[1] = 4;",
    ] {
        let (text, codes) = compile(&format!("{body} out = ls[k].items; out = ls[k].last;"));
        assert!(text.is_some(), "{body} {codes:?}");
    }
}

/// The field left alone has no variable of its own.
#[test]
fn the_field_never_written_stays_a_constant() {
    let (text, _) = compile("wait(k); ls[k].last = 5; out = ls[k].items; out = ls[k].last;");
    let text = text.expect("compiles");
    assert_eq!(text.matches("] = 5;").count(), 1, "{text}");
    assert!(text.contains("Array(Array(1), Array(2))"), "{text}");
}

#[test]
fn what_is_read_only_is_still_refused() {
    for body in [
        "for b in ls { b.last = 3; }",
        "out = ls.map(|b| b.last); for b in ls { b.items = [3]; }",
    ] {
        let (text, codes) = compile(body);
        assert!(text.is_none(), "{body}");
        assert!(codes.iter().any(|c| c == "E0475"), "{body} {codes:?}");
    }
}
