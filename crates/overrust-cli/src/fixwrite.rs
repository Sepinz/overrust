//! Writing the files `--fix` changed: all of them or, when one cannot be
//! written, none, and never half a file. And writing `overrust.toml` and
//! `overrust.lock`, which another `overrust` may be reading.

use std::fs::{File, Metadata, OpenOptions};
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
/// overwriting a file that exists).
fn new_beside(real: &Path) -> std::io::Result<(File, PathBuf)> {
    let name = real
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    for _ in 0..100 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = real.with_file_name(format!(".{name}.overrust-new-{}-{n}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => return Ok((f, tmp)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no unused temporary name"))
}

/// Writes `text` to the new file `tmp`, which is removed if that fails.
fn fill(mut f: File, tmp: PathBuf, text: &str) -> std::io::Result<PathBuf> {
    let done = f.write_all(text.as_bytes()).and_then(|()| f.flush());
    drop(f);
    if let Err(e) = done {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

fn create_temp(real: &Path, text: &str) -> std::io::Result<PathBuf> {
    let (f, tmp) = new_beside(real)?;
    fill(f, tmp, text)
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

/// Tries at a file that others read or replace too: Windows may refuse for
/// a moment. They wait 190 ms in all.
const TRIES: u64 = 20;

/// Refused, as Windows does while another program replaces or holds a file
/// (32: a sharing violation, which has no kind of its own).
fn in_use(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied
        || cfg!(windows) && e.raw_os_error() == Some(32)
}

fn patiently<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for wait in 0..TRIES {
        match f() {
            Err(e) if in_use(&e) => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
            }
            done => return done,
        }
    }
    f()
}

/// The text of `path`, or `None` where there is no such file. Another
/// `overrust` may be replacing it.
pub(crate) fn read_whole(path: &Path) -> std::io::Result<Option<String>> {
    match patiently(|| std::fs::read_to_string(path)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Writes `text` to `path`, new or not, so that who reads it meanwhile gets
/// the old text or the new, not a part: it is written beside it and renamed.
///
/// It is written in place, as `std::fs::write` does, where that cannot be
/// done or would do something else: a symbolic link or a file with other
/// names (hard links) or another owner (Unix), a folder that takes no new
/// file, and a file a program keeps open so that it cannot be replaced
/// (Windows). A file that may not be written stays as it is.
pub(crate) fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    if other_names(path) {
        return std::fs::write(path, text);
    }
    // A rename asks for the folder's permission only.
    let old = match patiently(|| OpenOptions::new().write(true).open(path)) {
        Ok(f) => Some(f.metadata()?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let Ok((file, tmp)) = new_beside(path) else {
        return std::fs::write(path, text);
    };
    let tmp = fill(file, tmp, text)?;
    let alike = old.is_none_or(|m| made_like(&tmp, &m));
    if alike && patiently(|| std::fs::rename(&tmp, path)).is_ok() {
        return Ok(());
    }
    let _ = std::fs::remove_file(&tmp);
    std::fs::write(path, text)
}

/// Gives `tmp` the permissions of the file `old` describes. `false` where it
/// cannot stand in for that: on Unix also where it has another owner or
/// group, whom the permissions would then let in or keep out.
fn made_like(tmp: &Path, old: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let same = |m: Metadata| (m.uid(), m.gid()) == (old.uid(), old.gid());
        if !std::fs::metadata(tmp).is_ok_and(same) {
            return false;
        }
    }
    std::fs::set_permissions(tmp, old.permissions()).is_ok()
}

/// `path` is a symbolic link, or (on Unix, where they can be counted) a file
/// with other hard links.
fn other_names(path: &Path) -> bool {
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&m) > 1 && m.is_file() {
        return true;
    }
    m.is_symlink()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_written_by_many_is_read_whole() {
        let d = dir("whole");
        let p = d.join("overrust.lock");
        let texts = ["version = 1\n".repeat(4000), "version = 2\n".repeat(5000)];
        write_whole(&p, &texts[0]).unwrap();
        let read = AtomicU32::new(0);
        std::thread::scope(|s| {
            for text in &texts {
                s.spawn(|| (0..50).for_each(|_| write_whole(&p, text).unwrap()));
            }
            for _ in 0..2 {
                s.spawn(|| {
                    for _ in 0..200 {
                        // Windows may refuse to open it for a moment.
                        let t = read_whole(&p).unwrap().expect("it is there");
                        assert!(texts.contains(&t), "{} bytes", t.len());
                        read.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        assert!(read.into_inner() > 0);
        // No temporary file is left.
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_may_not_be_written_stays() {
        let d = dir("readonly");
        let p = d.join("overrust.lock");
        std::fs::write(&p, "old").unwrap();
        let free = std::fs::metadata(&p).unwrap().permissions();
        let mut kept = free.clone();
        kept.set_readonly(true);
        std::fs::set_permissions(&p, kept).unwrap();
        // Root may write it all the same, as with a plain write.
        let may = OpenOptions::new().write(true).open(&p).is_ok();
        assert_eq!(write_whole(&p, "new").is_ok(), may);
        let now = std::fs::read_to_string(&p).unwrap();
        assert_eq!(now, if may { "new" } else { "old" });
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::set_permissions(&p, free).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// As Python's `open` and some editors hold it: it can be written, not
    /// replaced.
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_is_written_in_place() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("held");
        let p = d.join("overrust.lock");
        std::fs::write(&p, "old, and longer").unwrap();
        let read_and_write = 3;
        let held = (OpenOptions::new().read(true).share_mode(read_and_write))
            .open(&p)
            .unwrap();
        write_whole(&p, "new").unwrap();
        drop(held);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "new");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn links_stay_links() {
        let d = dir("links");
        let (real, link, twin) = (d.join("real"), d.join("link"), d.join("twin"));
        std::os::unix::fs::symlink("real", &link).unwrap();
        // The link leads nowhere yet: its target is made.
        write_whole(&link, "one").unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "one");
        std::fs::hard_link(&real, &twin).unwrap();
        write_whole(&twin, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&link).unwrap(), "two");
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        let _ = std::fs::remove_dir_all(&d);
    }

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
        let name = format!(".a.ovr.overrust-new-{}-", std::process::id());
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
