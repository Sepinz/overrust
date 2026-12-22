//! Research aid: what `--goal size`'s `cmp-ord` pass does with the ordered
//! comparisons with 0 of a Workshop text, and why it refuses the others
//! (`overrust_compiler::research::ordered_zeros`). Give it a size build made
//! without the pass; one made with it shows only what the pass left.
//!
//! `cargo run --release -p overrust-compiler --features research --example cmp_ord -- A.ow`
//!
//! Prints one JSON object of counts.

use overrust_syntax::Diagnostics;

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: cmp_ord A.ow");
        std::process::exit(2);
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{path} does not parse");
    let fields: Vec<String> = overrust_compiler::research::ordered_zeros(p)
        .into_iter()
        .map(|(k, n)| format!("\"{k}\":{n}"))
        .collect();
    println!("{{{}}}", fields.join(","));
}
