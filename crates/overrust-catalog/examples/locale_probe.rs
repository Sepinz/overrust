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
//! `--preset` needs a directory, so it never overwrites `verify/locale`.
//!
//! `tests/locale_probes.rs` (overrust-compiler) checks that the files in
//! `verify/locale` are what this writes without `--preset`.

use overrust_catalog::probe::{locale_probes, preset_probes};

fn main() {
    let mut preset = false;
    let mut dir = None;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--preset" => preset = true,
            f if f.starts_with('-') => fail(&format!("unknown flag `{f}`")),
            _ if dir.is_some() => fail("give one directory"),
            _ => dir = Some(a),
        }
    }
    // The preset variant never goes where the checked-in probes are.
    let dir = match (dir, preset) {
        (Some(d), _) => d,
        (None, false) => "verify/locale".to_string(),
        (None, true) => fail("--preset needs a directory"),
    };
    let pastes = if preset {
        preset_probes().unwrap_or_else(|e| fail(&format!("preset variant: {e}")))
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

fn fail(msg: &str) -> ! {
    eprintln!("locale_probe: {msg}\nusage: locale_probe [<dir>] | locale_probe --preset <dir>");
    std::process::exit(2)
}
