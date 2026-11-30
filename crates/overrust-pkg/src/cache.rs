//! The on-disk cache: bare repositories under `git/` and verified package files under `src/`.
//!
//! ```text
//! root/git/<first 16 hex of sha256(normalized url)>/   bare repository
//! root/src/<name>-<commit>/                            extracted package files, read-only
//! ```

use crate::hash::{content_hash, is_package_file};
use crate::manifest::validate_name;
use crate::sha256::{hex, sha256};
use crate::url;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Cache {
    pub root: PathBuf,
    /// Allow `file://` URLs. For tests only.
    pub allow_file_urls: bool,
    /// The `git` executable.
    pub git: PathBuf,
    /// Refuse every network operation; only what is already cached works.
    pub offline: bool,
}

impl Cache {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Cache {
            root: root.into(),
            allow_file_urls: false,
            git: PathBuf::from("git"),
            offline: false,
        }
    }

    /// The bare repository for a URL.
    pub fn repo_dir(&self, url: &str) -> PathBuf {
        let id = hex(&sha256(url::normalize(url).as_bytes()));
        self.root.join("git").join(&id[..16])
    }

    /// Where a package's files are extracted.
    pub fn src_dir(&self, name: &str, commit: &str) -> PathBuf {
        self.root.join("src").join(format!("{name}-{commit}"))
    }

    /// The content hash of a package at a commit, computed from the Git objects.
    pub fn package_hash(&self, url: &str, commit: &str) -> Result<String, String> {
        Ok(content_hash(&self.files(url, commit)?))
    }

    /// Make the package's files available on disk and return the folder. The files come
    /// from Git objects, are checked against `expected_hash` when given, are written to a
    /// temporary folder and renamed into place, and are read-only afterwards. Calling it
    /// again is cheap and checks the files on disk.
    pub fn extract(
        &self,
        name: &str,
        url: &str,
        commit: &str,
        expected_hash: Option<&str>,
    ) -> Result<PathBuf, String> {
        validate_name(name)?;
        crate::git::check_commit(commit)?;
        let wrap = |e: String| format!("package `{name}`: {e}");
        let dst = self.src_dir(name, commit);
        if dst.is_dir() {
            let files = read_package_dir(&dst).map_err(wrap)?;
            match expected_hash {
                Some(want) if content_hash(&files) != want => {
                    return Err(format!(
                        "package `{name}`: the cached copy in {} was edited or damaged; delete that folder and run again",
                        dst.display()
                    ));
                }
                _ => return Ok(dst),
            }
        }
        let files = self.files(url, commit).map_err(wrap)?;
        let got = content_hash(&files);
        if let Some(want) = expected_hash.filter(|w| *w != got) {
            return Err(format!(
                "package `{name}` ({url}) does not match overrust.lock: expected {want} but found {got}. \
                 The tag may have been moved on the remote, or the cache edited. \
                 Run `overrust update {name}` to accept the new contents, or delete {} to fetch it again",
                self.root.join("git").display()
            ));
        }
        let tmp = self
            .root
            .join("src")
            .join(format!(".tmp-{}-{name}-{commit}", std::process::id()));
        remove_tree(&tmp);
        let written = write_files(&tmp, &files);
        if let Err(e) = written {
            remove_tree(&tmp);
            return Err(wrap(e));
        }
        match fs::rename(&tmp, &dst) {
            Ok(()) => Ok(dst),
            Err(_) if dst.is_dir() => {
                // another process finished first: its copy is checked like any cached one
                remove_tree(&tmp);
                let theirs = read_package_dir(&dst).map_err(wrap)?;
                if content_hash(&theirs) == got {
                    Ok(dst)
                } else {
                    Err(format!(
                        "package `{name}`: the cached copy in {} does not match its commit; delete that folder and run again",
                        dst.display()
                    ))
                }
            }
            Err(e) => {
                remove_tree(&tmp);
                Err(wrap(format!(
                    "cannot move the files into {}: {e}",
                    dst.display()
                )))
            }
        }
    }
}

fn write_files(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    let io = |p: &Path, e: std::io::Error| format!("cannot write {}: {e}", p.display());
    fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    let mut written = Vec::new();
    for (path, bytes) in files {
        let dest = path.split('/').fold(dir.to_path_buf(), |p, c| p.join(c));
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
        }
        fs::write(&dest, bytes).map_err(|e| io(&dest, e))?;
        written.push(dest);
    }
    for dest in written {
        let mut perm = fs::metadata(&dest).map_err(|e| io(&dest, e))?.permissions();
        perm.set_readonly(true);
        fs::set_permissions(&dest, perm).map_err(|e| io(&dest, e))?;
    }
    Ok(())
}

/// The package files below `dir`, with `/` separated relative paths.
pub fn read_package_dir(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    fn walk(base: &Path, rel: &str, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
        let here = if rel.is_empty() {
            base.to_path_buf()
        } else {
            base.join(rel)
        };
        let entries =
            fs::read_dir(&here).map_err(|e| format!("cannot read {}: {e}", here.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot read {}: {e}", here.display()))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            let kind = entry
                .file_type()
                .map_err(|e| format!("cannot read {path}: {e}"))?;
            if kind.is_dir() {
                walk(base, &path, out)?;
            } else if kind.is_file() && is_package_file(&path) {
                let bytes =
                    fs::read(entry.path()).map_err(|e| format!("cannot read {path}: {e}"))?;
                out.push((path, bytes));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out)?;
    out.sort();
    Ok(out)
}

/// Delete a folder tree, clearing read-only flags first (needed on Windows). Best effort.
pub fn remove_tree(path: &Path) {
    fn unlock(p: &Path) {
        let Ok(meta) = fs::symlink_metadata(p) else {
            return;
        };
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(p) {
                entries.flatten().for_each(|e| unlock(&e.path()));
            }
        } else if meta.permissions().readonly() {
            let mut perm = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(p, perm);
        }
    }
    unlock(path);
    let _ = fs::remove_dir_all(path);
}
