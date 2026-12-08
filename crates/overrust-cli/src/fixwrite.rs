//! Writing the files `--fix` changed: all of them or, when one cannot be
//! written, none, and never half a file.

use std::path::{Path, PathBuf};

/// A file's new text next to the path it replaces.
pub(crate) struct Replacement<'a> {
    pub(crate) path: &'a Path,
    pub(crate) text: &'a str,
}

fn temp_of(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    path.with_file_name(format!(".{name}.overrust-fix"))
}

/// Writes every replacement to a temporary file beside its original (with
/// the original's permissions), and only when all of those are written
/// renames them over the originals. A failure while writing leaves every
/// original untouched; a failure while renaming is reported with the files
/// already replaced, and the rest left as they were.
pub(crate) fn write_all(files: &[Replacement<'_>]) -> Result<(), String> {
    let mut temps: Vec<PathBuf> = Vec::new();
    for f in files {
        let tmp = temp_of(f.path);
        let written = std::fs::write(&tmp, f.text).and_then(|()| {
            let perm = std::fs::metadata(f.path)?.permissions();
            std::fs::set_permissions(&tmp, perm)
        });
        temps.push(tmp);
        if let Err(e) = written {
            for t in &temps {
                let _ = std::fs::remove_file(t);
            }
            return Err(format!(
                "cannot write `{}`: {e}; no file was changed",
                f.path.display()
            ));
        }
    }
    for (i, f) in files.iter().enumerate() {
        if let Err(e) = std::fs::rename(&temps[i], f.path) {
            for t in &temps[i..] {
                let _ = std::fs::remove_file(t);
            }
            let done: Vec<String> = files[..i]
                .iter()
                .map(|f| f.path.display().to_string())
                .collect();
            let note = if done.is_empty() {
                "no file was changed".to_string()
            } else {
                format!(
                    "already fixed: {}; the others are untouched",
                    done.join(", ")
                )
            };
            return Err(format!(
                "cannot replace `{}`: {e}; {note}",
                f.path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("overrust-fixwrite-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn every_file_is_replaced_and_no_temporary_is_left() {
        let d = dir("ok");
        let (a, b) = (d.join("a.ovr"), d.join("b.ovr"));
        std::fs::write(&a, "old a").unwrap();
        std::fs::write(&b, "old b").unwrap();
        write_all(&[
            Replacement {
                path: &a,
                text: "new a",
            },
            Replacement {
                path: &b,
                text: "new b",
            },
        ])
        .unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "new a");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "new b");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
    }

    #[test]
    fn one_failure_leaves_every_file_as_it_was() {
        let d = dir("fail");
        let a = d.join("a.ovr");
        std::fs::write(&a, "old a").unwrap();
        // The second file's folder does not exist: its temporary cannot be made.
        let gone = d.join("missing").join("b.ovr");
        let err = write_all(&[
            Replacement {
                path: &a,
                text: "new a",
            },
            Replacement {
                path: &gone,
                text: "new b",
            },
        ])
        .unwrap_err();
        assert!(
            err.contains("b.ovr") && err.contains("no file was changed"),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "old a");
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            1,
            "no temporary left"
        );
    }

    #[cfg(unix)]
    #[test]
    fn permissions_are_kept() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("perm");
        let a = d.join("a.ovr");
        std::fs::write(&a, "x").unwrap();
        std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o640)).unwrap();
        write_all(&[Replacement {
            path: &a,
            text: "y",
        }])
        .unwrap();
        assert_eq!(
            std::fs::metadata(&a).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }
}
