//! Self-checking behaviour programs that are also pasted into the game
//! (behaviour sitting 1): `verify/<paste>.ow` must be the compiled program,
//! so the paste is what `tests/simulate.rs` checks. In game, each shows
//! `DONE ok` a few seconds after it starts.

use overrust_compiler::{Options, compile_str};
use std::path::Path;

const PASTES: [(&str, &str); 2] = [
    ("recursion_spill.ovr", "recursion-spill.ow"),
    ("struct_arrays.ovr", "struct-arrays.ow"),
];

#[test]
fn each_paste_is_its_compiled_program() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (src, paste) in PASTES {
        let text = std::fs::read_to_string(dir.join("tests/behaviour").join(src)).unwrap();
        let (c, _) = compile_str(src, &text, Options::default());
        let compiled = c.output.unwrap_or_else(|| panic!("{src} compiles"));
        let on_disk = std::fs::read_to_string(dir.join("../../verify").join(paste)).unwrap();
        assert_eq!(
            on_disk.replace("\r\n", "\n"),
            compiled.replace("\r\n", "\n"),
            "regenerate with `overrust compile crates/overrust-compiler/tests/behaviour/{src} -o verify/{paste}`"
        );
    }
}
