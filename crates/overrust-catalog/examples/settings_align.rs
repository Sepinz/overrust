//! Aligns copies of the settings presets taken from a client in one text
//! language with the English copies of the same presets, and writes what
//! the language calls each setting (Phase II C1, settings):
//!
//!   cargo run -p overrust-catalog --example settings_align -- de-DE \
//!       catalog/locales/settings/de-DE.tsv en-1.txt de-1.txt en-2.txt de-2.txt ...
//!
//! What could not be matched is listed on standard error and in
//! `<table>.problems.txt`; the table holds only what was.

use overrust_catalog::locale::Lang;
use overrust_catalog::locale_settings::SettingsTable;
use overrust_catalog::probe::settings::align;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 || !args.len().is_multiple_of(2) {
        eprintln!(
            "usage: settings_align <lang> <table.tsv> <english copy> <copy> [<english copy> <copy> ...]"
        );
        std::process::exit(2);
    }
    let (code, output) = (&args[0], &args[1]);
    let lang = Lang::builtin(code).unwrap_or_else(|| panic!("no table for {code}"));
    let read = |p: &String| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p}: {e}"));
    let texts: Vec<(String, String)> = args[2..]
        .chunks(2)
        .map(|c| (read(&c[0]), read(&c[1])))
        .collect();
    let pairs: Vec<(&str, &str)> = texts
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let s = align(&lang, &pairs);
    let sources: Vec<String> = args[2..]
        .iter()
        .map(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    let table = s.table().to_table(&format!(
        "{code} settings, aligned from {}",
        sources.join(" ")
    ));
    if let Err(e) = SettingsTable::from_table(&table) {
        panic!("the table does not read back: {e:?}");
    }
    std::fs::write(output, &table).unwrap_or_else(|e| panic!("{output}: {e}"));
    let mut problems = s.problems.join("\n");
    problems.push('\n');
    std::fs::write(format!("{output}.problems.txt"), problems).expect("write the problems");
    println!(
        "{code}: {} headers, {} keys, {} values, {} names, disabled {:?}, decimal point {:?}, {} not matched",
        s.headers.len(),
        s.keys.len(),
        s.values.len(),
        s.names.len(),
        s.disabled,
        s.decimal_point,
        s.problems.len()
    );
}
