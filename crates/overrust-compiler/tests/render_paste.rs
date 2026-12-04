//! The text rendering readings (`verify/render.ovr`, Phase II D2): a
//! paste that shows how the game writes arrays, vectors and input
//! bindings into a Custom String, which OverPy's `debug`, `arrayToString`
//! and `buttonToString` rely on. It predicts nothing, so the test checks
//! only that `verify/render.ow` is the compiled source.

use overrust_compiler::{Options, compile_str};
use std::path::Path;

#[test]
fn the_paste_is_the_compiled_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let src = std::fs::read_to_string(root.join("render.ovr")).unwrap();
    let (c, _) = compile_str("render.ovr", &src, Options::default());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    let on_disk = std::fs::read_to_string(root.join("render.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        c.output.expect("render.ovr compiles").replace("\r\n", "\n"),
        "regenerate with `overrust compile verify/render.ovr -o verify/render.ow`"
    );
}
