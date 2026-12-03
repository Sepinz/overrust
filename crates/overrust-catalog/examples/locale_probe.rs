//! Writes the locale probe pastes (Phase II C1) into a directory:
//!
//!   cargo run -p overrust-catalog --example locale_probe -- verify/locale
//!
//! `tests/locale_probes.rs` (overrust-compiler) checks that the files there
//! are what this writes.

use overrust_catalog::probe::locale_probes;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "verify/locale".to_string());
    std::fs::create_dir_all(&dir).expect("create the directory");
    for p in locale_probes() {
        let path = std::path::Path::new(&dir).join(p.file);
        std::fs::write(&path, p.text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        println!("wrote {}", path.display());
    }
}
