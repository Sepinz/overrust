//! Writing the files `--fix` changed: all of them or, when one cannot be
//! written, none, and never half a file.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A file's new text next to the path it replaces.
pub(crate) struct Replacement<'a> {
    pub(crate) path: &'a Path,
    pub(crate) text: &'a str,
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// Creates a new file beside `real` with a name nothing else has (never
/// overwriting a file that exists) and writes `text` to it.
fn create_temp(real: &Path, text: &str) -> std::io::Result<PathBuf> {
    let name = real
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    for _ in 0..100 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = real.with_file_name(format!(".{name}.overrust-fix-{}-{n}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(text.as_bytes()).and_then(|()| f.flush()) {
                    drop(f);
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
                return Ok(tmp);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no unused temporary name"))
}

/// The file a path really is: a symbolic link is followed, so that the new
/// text replaces the file it points to and the link stays a link. A file
/// with other hard links is refused (on Unix, where they can be counted): a
/// rename would leave the other names with the old text, and writing in
/// place would not be atomic.
fn real_path(path: &Path) -> Result<PathBuf, String> {
    let real = std::fs::canonicalize(path)
        .map_err(|e| format!("cannot find `{}`: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let links = std::fs::metadata(&real).map_or(1, |m| m.nlink());
        if links > 1 {
            return Err(format!(
                "`{}` has {links} hard links: replacing it would leave the others with the old text; fix it by hand or break the link",
                path.display()
            ));
        }
    }
    Ok(real)
}

/// Writes every replacement to a temporary file beside its original (with
/// the original's permissions), and only when all of those are written
/// renames them over the originals. A failure while writing leaves every
/// original untouched; a failure while renaming is reported with the files
/// already replaced, and the rest left as they were. A path that is a
/// symbolic link is written through: the file it points to is replaced and
/// the link stays.
pub(crate) fn write_all(files: &[Replacement<'_>]) -> Result<(), String> {
    let mut reals: Vec<PathBuf> = Vec::new();
    for f in files {
        reals.push(real_path(f.path).map_err(|e| format!("{e}; no file was changed"))?);
    }
    let mut temps: Vec<PathBuf> = Vec::new();
    for (f, real) in files.iter().zip(&reals) {
        let made = create_temp(real, f.text).and_then(|tmp| {
            temps.push(tmp.clone());
            let perm = std::fs::metadata(real)?.permissions();
            std::fs::set_permissions(&tmp, perm)
        });
        if let Err(e) = made {
            for t in &temps {
                let _ = std::fs::remove_file(t);
            }
            return Err(format!(
                "cannot write `{}`: {e}; no file was changed",
                f.path.display()
            ));
        }
    }
    for (i, real) in reals.iter().enumerate() {
        if let Err(e) = std::fs::rename(&temps[i], real) {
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
                files[i].path.display()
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

    #[test]
    fn an_existing_file_is_never_taken_for_a_temporary() {
        let d = dir("exists");
        let a = d.join("a.ovr");
        std::fs::write(&a, "old").unwrap();
        // Files named like the temporaries of this process are left alone.
        let name = format!(".a.ovr.overrust-fix-{}-", std::process::id());
        for n in 0..50 {
            std::fs::write(d.join(format!("{name}{n}")), "keep").unwrap();
        }
        write_all(&[Replacement {
            path: &a,
            text: "new",
        }])
        .unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "new");
        for n in 0..50 {
            assert_eq!(
                std::fs::read_to_string(d.join(format!("{name}{n}"))).unwrap(),
                "keep"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_stays_a_symlink() {
        let d = dir("link");
        let real = d.join("real.ovr");
        std::fs::write(&real, "old").unwrap();
        let link = d.join("link.ovr");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_all(&[Replacement {
            path: &link,
            text: "new",
        }])
        .unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
    }

    #[cfg(unix)]
    #[test]
    fn a_hard_linked_file_is_refused() {
        let d = dir("hard");
        let a = d.join("a.ovr");
        std::fs::write(&a, "old").unwrap();
        std::fs::hard_link(&a, d.join("b.ovr")).unwrap();
        let err = write_all(&[Replacement {
            path: &a,
            text: "new",
        }])
        .unwrap_err();
        assert!(
            err.contains("hard links") && err.contains("no file was changed"),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "old");
    }
}
