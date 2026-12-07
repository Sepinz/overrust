//! Writes the locale probe pastes (Phase II C1) into a directory:
//!
//!   cargo run -p overrust-catalog --example locale_probe -- verify/locale
//!
//! With `--preset`, the paste that holds `Current Array Element` and
//! `Current Array Index` is written as its preset variant
//! (`overrust_catalog::probe::preset_variant`), for a client in another
//! text language, which takes a mode only as a saved preset:
//!
//!   cargo run -p overrust-catalog --example locale_probe -- --preset out/preset
//!
//! `tests/locale_probes.rs` (overrust-compiler) checks that the files in
//! `verify/locale` are what this writes without `--preset`.

use overrust_catalog::probe::{locale_probes, preset_probes};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let preset = args.iter().any(|a| a == "--preset");
    let dir = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_else(|| "verify/locale".to_string());
    let pastes = if preset {
        preset_probes().unwrap_or_else(|e| panic!("preset variant: {e}"))
    } else {
        locale_probes()
    };
    std::fs::create_dir_all(&dir).expect("create the directory");
    for p in pastes {
        let path = std::path::Path::new(&dir).join(p.file);
        std::fs::write(&path, p.text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        println!("wrote {}", path.display());
    }
}
