//! The settings check must not warn about real exports: every `.ow` file
//! in the repository (and, when `SETTINGS_CORPUS` names directories
//! separated by `;`, every `.ow` file under them) passes without W0510.

use overrust_compiler::settings::check;
use overrust_syntax::Diagnostics;
use std::path::{Path, PathBuf};

fn ow_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            // `out` holds generated diffs, not exports.
            let skip = ["target", ".git", "node_modules", "out"];
            if !skip.iter().any(|s| p.ends_with(s)) {
                ow_files(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "ow") {
            out.push(p);
        }
    }
}

/// The block after `settings`, from `{` to its `}`.
fn settings_block(text: &str) -> Option<&str> {
    let start = text
        .find("settings\n{")
        .or_else(|| text.find("settings\r\n{"))?;
    let open = start + text[start..].find('{')?;
    let bytes = text.as_bytes();
    let (mut depth, mut in_str, mut i) = (0, false, open);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'{' if !in_str => depth += 1,
            b'}' if !in_str => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[open..=i]);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

#[test]
fn real_settings_blocks_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    ow_files(&root, &mut files);
    if let Some(extra) = std::env::var_os("SETTINGS_CORPUS") {
        for d in extra.to_string_lossy().split(';').filter(|d| !d.is_empty()) {
            ow_files(Path::new(d), &mut files);
        }
    }
    let mut checked = 0;
    let mut bad = Vec::new();
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let text = text.replace("\r\n", "\n");
        let Some(block) = settings_block(&text) else {
            continue;
        };
        checked += 1;
        let mut d = Diagnostics::new();
        check(block, 0, &mut d);
        for x in &d.list {
            let name = &block[x.span.lo as usize..x.span.hi as usize];
            bad.push(format!("{}: {} [{name}]", f.display(), x.message));
        }
    }
    assert!(checked > 0, "no settings blocks found");
    assert!(
        bad.is_empty(),
        "{checked} blocks checked:\n{}",
        bad.join("\n")
    );
}
