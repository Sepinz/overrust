//! `overrust watch`: compiles the program again each time one of its files
//! changes, and prints the diagnostics of each round. A file's change is
//! found by polling its modification time and size: no file-watching
//! library, and the same on every system. Not part of the wasm build.

use crate::args::Args;
use crate::{compile_file, plural, report};
use overrust_compiler::Compilation;
use overrust_syntax::SourceMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

/// What a file looked like when it was last looked at: `None` when it was
/// not there.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn stamps(files: &[PathBuf]) -> Vec<Stamp> {
    files.iter().map(|f| stamp(f)).collect()
}

/// Whether a file's stamp is no longer the one recorded for it.
fn changed_since(before: &[(PathBuf, Stamp)]) -> bool {
    before.iter().any(|(f, s)| stamp(f) != *s)
}

/// The `mod` names an OverRust source declares (`mod name;`, `pub` allowed).
fn mods_of(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let l = l.strip_prefix("pub ").map_or(l, str::trim_start);
            let rest = l.strip_prefix("mod ")?.trim_start();
            let end = rest
                .find(|c: char| !(c == '_' || c.is_alphanumeric()))
                .unwrap_or(rest.len());
            (end > 0 && rest[end..].trim_start().starts_with(';')).then_some(&rest[..end])
        })
        .collect()
}

/// The files on disk a compilation depends on: the program's own, its
/// modules and its packages (not the standard library, which is built in),
/// the files its `mod` lines look for (a missing one is waited for), and,
/// for a package, its manifest and lockfile.
fn files_of(sm: &SourceMap, input: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if !files.contains(&p) {
            files.push(p);
        }
    };
    for (_, f) in sm.files() {
        if f.name.starts_with('<') {
            continue;
        }
        let path = PathBuf::from(&f.name);
        if path.extension().is_some_and(|e| e == "ovr") {
            let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
            for m in mods_of(&f.text) {
                add(dir.join(format!("{m}.ovr")));
            }
        }
        add(path);
    }
    // A file the program did not read (it is missing, or mistyped) is
    // waited for too.
    if !input.is_dir() {
        add(input.to_path_buf());
    }
    if let Some(dir) = crate::project::find(input) {
        add(dir.join(crate::project::MANIFEST));
        add(dir.join(crate::project::LOCKFILE));
    }
    files
}

/// One round: compile, report, and write or copy the output. Returns the
/// files to watch for the next.
///
/// `before` holds the files' stamps from before the compile read them. If
/// one has changed since, the compile may have read it half-written (an
/// editor that empties a file and then writes it), so the round reports
/// nothing and leaves the output alone: the next look sees the change and
/// compiles again.
fn round(args: &Args, before: &[(PathBuf, Stamp)]) -> Vec<PathBuf> {
    let start = Instant::now();
    let (c, sm) = match compile_file(&args.input, args.opts, args.flags) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return vec![args.input.clone()];
        }
    };
    let files = files_of(&sm, &args.input);
    if changed_since(before) {
        eprintln!("watch: a file changed while compiling; compiling again");
        return files;
    }
    report(&c, &sm, args);
    match &c.output {
        None => eprintln!(
            "watch: failed with {} error{}; waiting for a change",
            c.diags.error_count(),
            plural(c.diags.error_count())
        ),
        Some(out) => deliver(args, &c, out, start.elapsed()),
    }
    files
}

/// What a successful round does with the output: nothing (a check), a file,
/// the clipboard, or both.
fn deliver(args: &Args, c: &Compilation, out: &str, took: Duration) {
    let mut did = Vec::new();
    if let Some(p) = &args.output {
        match std::fs::write(p, out) {
            Ok(()) => did.push(format!("wrote {}", p.display())),
            Err(e) => eprintln!("error: cannot write `{}`: {e}", p.display()),
        }
    }
    if args.copy {
        match crate::clipboard::copy(out) {
            Ok(_) => did.push("copied to the clipboard".to_string()),
            Err(e) => eprintln!("error: --copy: {e}"),
        }
    }
    let did = if did.is_empty() {
        String::new()
    } else {
        format!(", {}", did.join(", "))
    };
    eprintln!(
        "watch: ok, {} elements in {:.1} ms{did}; waiting for a change",
        c.counts.elements,
        took.as_secs_f64() * 1000.0
    );
}

/// Compiles, then compiles again at every change, until interrupted.
pub(crate) fn run(args: &Args) -> ExitCode {
    if args.input.as_os_str() == "-" {
        eprintln!("error: `watch` needs a file, not standard input");
        return ExitCode::from(2);
    }
    let poll = Duration::from_millis(args.poll_ms.max(10));
    let mut files = vec![args.input.clone()];
    loop {
        // Stamped before the compile reads the files: a save while it runs
        // is a change the next look finds.
        let before: Vec<(PathBuf, Stamp)> = files.iter().map(|f| (f.clone(), stamp(f))).collect();
        files = round(args, &before);
        let seen: Vec<Stamp> = files
            .iter()
            .map(|f| {
                before
                    .iter()
                    .find(|(p, _)| p == f)
                    .map_or_else(|| stamp(f), |(_, s)| *s)
            })
            .collect();
        wait_for_change(&files, &seen, poll);
        eprintln!("watch: change found, compiling");
        let _ = std::io::stderr().flush();
    }
}

/// Returns once a file's stamp is not what `seen` says, and then once more
/// after a wait: an editor may write a file in steps.
fn wait_for_change(files: &[PathBuf], seen: &[Stamp], poll: Duration) {
    loop {
        std::thread::sleep(poll);
        if stamps(files) != seen {
            std::thread::sleep(poll);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_size_or_time_or_presence_is_seen() {
        let f = std::env::temp_dir().join(format!("overrust-watch-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&f);
        let none = stamp(&f);
        assert_eq!(none, None);
        std::fs::write(&f, "a").unwrap();
        let one = stamp(&f);
        assert_ne!(one, none);
        std::fs::write(&f, "ab").unwrap();
        assert_ne!(stamp(&f), one);
        let _ = std::fs::remove_file(&f);
        assert_eq!(stamp(&f), None);
    }

    #[test]
    fn a_file_changed_after_its_stamp_is_seen_as_changed() {
        let f =
            std::env::temp_dir().join(format!("overrust-watch-since-{}.txt", std::process::id()));
        std::fs::write(&f, "rule").unwrap();
        let before = vec![(f.clone(), stamp(&f))];
        assert!(!changed_since(&before));
        // An editor that empties the file before writing it.
        std::fs::write(&f, "").unwrap();
        assert!(changed_since(&before));
        let _ = std::fs::remove_file(&f);
        assert!(changed_since(&before));
    }

    #[test]
    fn the_files_watched_include_the_modules_looked_for() {
        let d = std::env::temp_dir().join(format!("overrust-watch-files-{}", std::process::id()));
        let a = d.join("a.ovr");
        let (a_name, b_name) = (
            a.to_string_lossy().into_owned(),
            d.join("lib").join("b.ovr"),
        );
        let mut sm = SourceMap::new();
        sm.add(
            a_name,
            "mod helper;
pub mod  other ;
mod nope
",
        );
        sm.add("<std>/math.ovr", "mod hidden;");
        sm.add(b_name.to_string_lossy().into_owned(), "");
        let files = files_of(&sm, &a);
        // The standard library is built in; a module that is not there yet
        // is waited for; a `mod` without its `;` is not one.
        assert_eq!(
            files,
            [d.join("helper.ovr"), d.join("other.ovr"), a.clone(), b_name]
        );
        // A file the program did not read is still waited for.
        let missing = d.join("missing.ovr");
        assert_eq!(files_of(&sm, &missing).last(), Some(&missing));
    }

    #[test]
    fn mod_lines_are_found() {
        assert_eq!(
            mods_of(
                "mod a;
  pub mod b_2 ;
module c;
mod d"
            ),
            ["a", "b_2"]
        );
    }
}
