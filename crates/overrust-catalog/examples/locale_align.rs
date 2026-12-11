//! Aligns a copy of the locale probes, taken from a client in one text
//! language, with the catalog, and writes what that language calls each
//! element (Phase II C1):
//!
//!   cargo run -p overrust-catalog --example locale_align -- \
//!       verify/locale/observed/de-DE.txt catalog/locales/de-DE.tsv
//!
//! Each line of the table is `key<TAB>text`; keys are the probe rule names
//! (`a:wait`, `v:event_player`, `c:Hero:Ana`, `ev:ongoing_global`) and the
//! keywords (`k:rule`, `k:section:0`, ...). Keys the copy does not hold are
//! listed on standard error, and the command fails if there are any.

use overrust_catalog::locale::Lang;
use overrust_catalog::probe::{align, to_table};

fn main() {
    let mut a = std::env::args().skip(1);
    let (Some(input), Some(output)) = (a.next(), a.next()) else {
        eprintln!("usage: locale_align <copy.txt> <table.tsv>");
        std::process::exit(2);
    };
    let src = std::fs::read_to_string(&input).unwrap_or_else(|e| panic!("{input}: {e}"));
    let (found, mut problems) = align(&src);
    let (out, unwritable) = to_table(&format!("aligned from {input}: key\ttext"), &found);
    problems.extend(unwritable);
    if let Some(dir) = std::path::Path::new(&output).parent() {
        std::fs::create_dir_all(dir).expect("create the directory");
    }
    std::fs::write(&output, &out).unwrap_or_else(|e| panic!("{output}: {e}"));
    println!("{}: {} keys", output, found.len());
    // The table must load as a language: report what keeps it from it.
    if let Err(e) = Lang::from_custom_table("check", &out) {
        problems.extend(e);
    }
    for p in &problems {
        eprintln!("{p}");
    }
    if !problems.is_empty() {
        std::process::exit(1);
    }
}
