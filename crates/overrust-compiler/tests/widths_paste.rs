//! The font width readings (`verify/widths.ovr`, Phase II D4): a paste
//! whose screenshots `verify/widths/analyse.py` turns into the table of
//! character widths OverPy's width functions need. It predicts nothing;
//! these tests keep the paste, its source and its layout in step.

#[path = "common/numbers.rs"]
mod numbers;

use numbers::keeping_numbers;
use overrust_compiler::compile_str;
use std::path::Path;

fn verify() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

#[test]
fn the_paste_is_the_compiled_source() {
    let src = std::fs::read_to_string(verify().join("widths.ovr")).unwrap();
    let (c, _) = compile_str("widths.ovr", &src, keeping_numbers());
    assert!(c.diags.list.is_empty(), "{:?}", c.diags.list);
    let on_disk = std::fs::read_to_string(verify().join("widths.ow")).unwrap();
    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        c.output.expect("widths.ovr compiles").replace("\r\n", "\n"),
        "regenerate with `python verify/widths/gen.py` and \
         `overrust compile --no-opt=short-numbers verify/widths.ovr -o verify/widths.ow`"
    );
}

/// Every character of the layout the analyser reads is in the source as
/// its row, `| ` + the character repeated + ` |`, so a screenshot's rows
/// are the characters the analyser names.
#[test]
fn the_layout_matches_the_rows() {
    let src = std::fs::read_to_string(verify().join("widths.ovr")).unwrap();
    let layout = std::fs::read_to_string(verify().join("widths/layout.json")).unwrap();
    let mut seen = 0;
    for code in layout.split('"').filter(|s| s.starts_with("U+")) {
        let ch = char::from_u32(u32::from_str_radix(&code[2..], 16).unwrap()).unwrap();
        let lit = match ch {
            '"' => "\\\"".to_string(),
            '\\' => "\\\\".to_string(),
            c => c.to_string(),
        };
        let repeated = format!("\"| {} |\"", lit.repeat(15));
        let longer = format!("\"| {} |\"", lit.repeat(30));
        assert!(
            src.contains(&repeated) || src.contains(&longer),
            "no row for {code}"
        );
        seen += 1;
    }
    // 368 characters in the text font, 36 again in each of two larger ones.
    assert_eq!(seen, 368 + 2 * 36);
}
