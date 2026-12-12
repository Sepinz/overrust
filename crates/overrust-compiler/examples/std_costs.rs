//! Writes `docs/std-costs.md`, the cost of each standard library function
//! (`overrust_compiler::stdcosts`).
//!
//! `cargo run -p overrust-compiler --example std_costs` writes it;
//! `-- --check` fails if the file is out of date (CI does that).

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/std-costs.md");
    let table = overrust_compiler::stdcosts::render();
    if std::env::args().any(|a| a == "--check") {
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        if have.replace("\r\n", "\n") == table {
            return ExitCode::SUCCESS;
        }
        eprintln!(
            "docs/std-costs.md is out of date: run `cargo run -p overrust-compiler --example std_costs`"
        );
        return ExitCode::FAILURE;
    }
    if let Err(e) = std::fs::write(&path, table) {
        eprintln!("cannot write {}: {e}", path.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
