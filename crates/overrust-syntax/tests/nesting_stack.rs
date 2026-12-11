//! Parsing at the nesting limit must fit a 2 MiB stack in a debug build.
//!
//! Debug frames are large: one level of parentheses passes through the whole
//! expression chain, and `parse_primary` used to hold every arm's locals in a
//! single frame of about 5 KB, so 256 levels overflowed 2 MiB (the default
//! for a test thread) before the depth limit could turn the input into E0104.

use overrust_syntax::ast::Ast;
use overrust_syntax::parser::parse_file;
use overrust_syntax::{Diagnostics, Interner};

fn parse_on_small_stack(src: String) -> Diagnostics {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let mut ast = Ast::default();
            let mut int = Interner::new();
            let mut d = Diagnostics::new();
            parse_file(&src, 0, &mut ast, &mut int, &mut d);
            d
        })
        .unwrap()
        .join()
        .expect("the parser overflowed a 2 MiB stack")
}

fn too_deep(src: String) {
    let d = parse_on_small_stack(src);
    assert!(d.list.iter().any(|d| d.code == "E0104"));
}

#[test]
fn nested_parentheses_stop_at_the_limit() {
    for n in [250, 255, 300, 5_000] {
        let open = "(".repeat(n);
        let close = ")".repeat(n);
        let d = parse_on_small_stack(format!("rule {{ let x = {open}1{close}; }}"));
        assert_eq!(
            d.list.iter().any(|d| d.code == "E0104"),
            n > 250,
            "{n} levels"
        );
    }
}

#[test]
fn nested_arrays_stop_at_the_limit() {
    too_deep(format!(
        "rule {{ let x = {}1{}; }}",
        "[".repeat(5_000),
        "]".repeat(5_000)
    ));
}

#[test]
fn nested_if_expressions_stop_at_the_limit() {
    too_deep(format!(
        "rule {{ let x = {}1{}; }}",
        "if true { ".repeat(5_000),
        " } else { 2 }".repeat(5_000)
    ));
}

#[test]
fn nested_lambdas_stop_at_the_limit() {
    too_deep(format!("rule {{ let f = {}1; }}", "|x| ".repeat(5_000)));
}

#[test]
fn nested_calls_stop_at_the_limit() {
    too_deep(format!(
        "rule {{ let x = {}1{}; }}",
        "f(".repeat(5_000),
        ")".repeat(5_000)
    ));
}
