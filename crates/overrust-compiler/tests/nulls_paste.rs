//! The Null readings (`verify/nulls.ovr`, Phase II B2): a paste that
//! shows which values the game's `==` calls equal to Null, which decides
//! the types `Option<T>` may hold. It predicts nothing, so the test checks
//! only that `verify/nulls.ow` is the compiled source.

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::compile_str;
use std::path::Path;

#[test]
fn the_paste_is_the_compiled_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let src = std::fs::read_to_string(root.join("nulls.ovr")).unwrap();
    let (c, _) = compile_str("nulls.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    let on_disk = std::fs::read_to_string(root.join("nulls.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        c.output.expect("nulls.ovr compiles").replace("\r\n", "\n"),
        "regenerate with `overrust compile --no-opt=short-numbers verify/nulls.ovr -o verify/nulls.ow`"
    );
}
