//! Talking to Git: the user's `git` executable, run with fixed arguments and no shell.
//!
//! Package bytes are read straight from Git objects (`ls-tree`, `cat-file --batch`), never from
//! a checkout, so `core.autocrlf` cannot change what is hashed or compiled.

use crate::cache::{Cache, remove_tree};
use crate::hash::is_package_file;
use crate::manifest::Manifest;
use crate::resolve::Registry;
use crate::semver::Version;
use crate::url;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// Most package bytes accepted for one package.
pub const MAX_PACKAGE_BYTES: u64 = 16 * 1024 * 1024;

const GIT_MISSING: &str =
    "git was not found: install Git (https://git-scm.com) or use a path dependency";

/// A `Registry` over a [`Cache`]: lists tags with `ls-remote`, reads manifests from Git objects.
pub struct GitRegistry<'a>(pub &'a Cache);

impl Registry for GitRegistry<'_> {
    fn versions(&mut self, url: &str) -> Result<Vec<(Version, String)>, String> {
        let mut out: Vec<(Version, String)> = self
            .0
            .tags(url)?
            .into_iter()
            .filter(|(t, _)| t.starts_with('v'))
            .filter_map(|(t, c)| Version::parse(&t).ok().map(|v| (v, c)))
            .collect();
        out.sort();
        Ok(out)
    }
    fn tag(&mut self, url: &str, tag: &str) -> Result<String, String> {
        let tags = self.0.tags(url)?;
        tags.get(tag).cloned().ok_or_else(|| {
            let some: Vec<&str> = tags.keys().take(8).map(String::as_str).collect();
            format!(
                "{url} has no tag `{tag}` (tags found: {})",
                if some.is_empty() {
                    "none".into()
                } else {
                    some.join(", ")
                }
            )
        })
    }
    fn rev(&mut self, url: &str, rev: &str) -> Result<String, String> {
        self.0.resolve_rev(url, rev)
    }
    fn manifest(&mut self, url: &str, commit: &str) -> Result<Manifest, String> {
        self.0.manifest(url, commit)
    }
}

/// Git's words for a repository that another process is writing.
fn held_by_another(e: &str) -> bool {
    e.contains(".lock'") || e.contains("shallow file has changed")
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A full commit id: 40 lowercase-or-uppercase hex digits.
pub(crate) fn check_commit(commit: &str) -> Result<(), String> {
    if commit.len() == 40 && is_hex(commit) {
        Ok(())
    } else {
        Err(format!("`{commit}` is not a full 40-digit commit hash"))
    }
}

/// Reject paths that could leave the package folder or confuse a file system.
fn check_path(p: &str) -> Result<(), String> {
    let bad = p.is_empty()
        || p.starts_with('/')
        || p.contains(['\\', '\0'])
        || p.split('/').any(|c| c.is_empty() || c == ".." || c == ".");
    if bad {
        Err(format!(
            "the repository contains the unsafe path `{}`",
            p.escape_debug()
        ))
    } else {
        Ok(())
    }
}

struct Entry {
    path: String,
    oid: String,
    size: u64,
}

impl Cache {
    fn run_git(
        &self,
        git_dir: Option<&Path>,
        args: &[&str],
        input: Option<Vec<u8>>,
    ) -> Result<Vec<u8>, String> {
        let mut cmd = Command::new(&self.git);
        cmd.args([
            "-c",
            "protocol.allow=never",
            "-c",
            "protocol.https.allow=always",
            "-c",
            "protocol.ssh.allow=always",
        ]);
        if self.allow_file_urls {
            cmd.args(["-c", "protocol.file.allow=always"]);
        }
        if let Some(d) = git_dir {
            cmd.arg("--git-dir").arg(d);
        }
        cmd.args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                GIT_MISSING.to_string()
            } else {
                format!("cannot run git: {e}")
            }
        })?;
        let stdin = child.stdin.take();
        let output = std::thread::scope(|s| {
            if let (Some(mut si), Some(data)) = (stdin, input) {
                s.spawn(move || {
                    let _ = si.write_all(&data);
                });
            }
            child.wait_with_output()
        })
        .map_err(|e| format!("git failed: {e}"))?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            let err = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "git {} failed: {}",
                args.first().unwrap_or(&""),
                err.trim()
            ))
        }
    }

    fn check_url(&self, url: &str) -> Result<(), String> {
        url::check(url, self.allow_file_urls)
    }

    fn need_network(&self, url: &str, what: &str) -> Result<(), String> {
        if self.offline {
            Err(format!(
                "`--offline`: cannot {what} for {url} without the network (run once without `--offline` to fill the cache)"
            ))
        } else {
            Ok(())
        }
    }

    /// Every tag of the remote with the commit it points to (annotated tags are peeled).
    pub fn tags(&self, url: &str) -> Result<BTreeMap<String, String>, String> {
        self.check_url(url)?;
        self.need_network(url, "list tags")?;
        let out = self.run_git(None, &["ls-remote", "--tags", "--", url], None)?;
        let mut tags = BTreeMap::new();
        let mut peeled = BTreeMap::new();
        for line in String::from_utf8_lossy(&out).lines() {
            let Some((sha, name)) = line.split_once('\t') else {
                continue;
            };
            let Some(name) = name.strip_prefix("refs/tags/") else {
                continue;
            };
            match name.strip_suffix("^{}") {
                Some(base) => peeled.insert(base.to_string(), sha.to_string()),
                None => tags.insert(name.to_string(), sha.to_string()),
            };
        }
        tags.extend(peeled);
        Ok(tags)
    }

    /// The bare repository for a URL. It is made beside its place and renamed into it:
    /// another process may be making the same one, or about to use it.
    fn ensure_repo(&self, url: &str) -> Result<PathBuf, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = self.repo_dir(url);
        if dir.join("HEAD").exists() {
            return Ok(dir);
        }
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = self
            .root
            .join("git")
            .join(format!(".tmp-{}-{n}", std::process::id()));
        remove_tree(&tmp);
        let made = self
            .init(&tmp)
            .map(|()| std::fs::rename(&tmp, &dir).is_ok());
        if !matches!(made, Ok(true)) {
            remove_tree(&tmp);
        }
        // Not moved: another process was first, or an unfinished folder is in the way.
        if !made? && !dir.join("HEAD").exists() {
            self.init(&dir)?;
        }
        Ok(dir)
    }

    fn init(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let d = dir.to_string_lossy();
        self.run_git(None, &["init", "--bare", "--quiet", "--", &d], None)
            .map(|_| ())
    }

    /// Runs a `git fetch`, waiting a moment while another process fetches into the same
    /// repository.
    fn run_fetch(&self, dir: &Path, args: &[&str]) -> Result<(), String> {
        const TRIES: u32 = 20;
        let mut tries = 0;
        loop {
            match self.run_git(Some(dir), args, None) {
                Err(e) if tries < TRIES && held_by_another(&e) => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(100));
                }
                r => return r.map(|_| ()),
            }
        }
    }

    fn has_commit(&self, dir: &Path, commit: &str) -> bool {
        self.run_git(
            Some(dir),
            &["cat-file", "-e", &format!("{commit}^{{commit}}")],
            None,
        )
        .is_ok()
    }

    fn fetch_all(&self, dir: &Path, url: &str) -> Result<(), String> {
        let refs = [
            "+refs/heads/*:refs/remotes/origin/*",
            "+refs/tags/*:refs/tags/*",
        ];
        self.run_fetch(
            dir,
            &["fetch", "--no-tags", "--quiet", "--", url, refs[0], refs[1]],
        )
    }

    /// Make `commit` available in the cache (shallow fetch, then a full fetch if refused).
    /// Returns the bare repository.
    pub fn fetch(&self, url: &str, commit: &str) -> Result<PathBuf, String> {
        self.check_url(url)?;
        check_commit(commit)?;
        let commit = commit.to_ascii_lowercase();
        let dir = self.ensure_repo(url)?;
        if self.has_commit(&dir, &commit) {
            return Ok(dir);
        }
        self.need_network(url, "fetch")?;
        let shallow = self.run_fetch(
            &dir,
            &[
                "fetch",
                "--depth",
                "1",
                "--no-tags",
                "--quiet",
                "--",
                url,
                &commit,
            ],
        );
        if shallow.is_err() || !self.has_commit(&dir, &commit) {
            self.fetch_all(&dir, url)?;
        }
        if self.has_commit(&dir, &commit) {
            Ok(dir)
        } else {
            Err(format!("commit {commit} was not found in {url}"))
        }
    }

    /// Expand an abbreviated revision (7 to 40 hex digits) to a full commit hash.
    pub fn resolve_rev(&self, url: &str, rev: &str) -> Result<String, String> {
        self.check_url(url)?;
        if !(7..=40).contains(&rev.len()) || !is_hex(rev) {
            return Err(format!("`{rev}` is not a commit hash (7 to 40 hex digits)"));
        }
        if rev.len() == 40 {
            return Ok(rev.to_ascii_lowercase());
        }
        let dir = self.ensure_repo(url)?;
        // Look the prefix up among object ids only: `rev-parse <rev>` would prefer a
        // tag or branch named like the prefix over the commit it abbreviates.
        let rev = rev.to_ascii_lowercase();
        let parse = |c: &Cache| {
            let out = c
                .run_git(
                    Some(&dir),
                    &["rev-parse", &format!("--disambiguate={rev}")],
                    None,
                )
                .ok()?;
            let mut commits = String::from_utf8_lossy(&out)
                .lines()
                .map(|l| l.trim().to_ascii_lowercase())
                .filter(|id| id.len() == 40 && is_hex(id) && id.starts_with(&rev))
                .filter(|id| {
                    c.run_git(Some(&dir), &["cat-file", "-t", id], None)
                        .is_ok_and(|t| t.trim_ascii() == b"commit")
                })
                .collect::<Vec<_>>();
            (commits.len() == 1).then(|| commits.remove(0))
        };
        if let Some(c) = parse(self) {
            return Ok(c);
        }
        self.need_network(url, "look up a revision")?;
        self.fetch_all(&dir, url)?;
        parse(self).ok_or_else(|| format!("{url} has no commit starting with `{rev}` (or the prefix is ambiguous); use a longer hash"))
    }

    fn tree(&self, dir: &Path, commit: &str) -> Result<Vec<Entry>, String> {
        let out = self.run_git(
            Some(dir),
            &["ls-tree", "-r", "-z", "--full-tree", "--long", commit],
            None,
        )?;
        let mut entries = Vec::new();
        for rec in out.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            let text = std::str::from_utf8(rec).map_err(|_| {
                "the repository contains a path that is not valid UTF-8".to_string()
            })?;
            let (meta, path) = text
                .split_once('\t')
                .ok_or("unexpected output from git ls-tree")?;
            let f: Vec<&str> = meta.split_whitespace().collect();
            let [mode, kind, oid, size] = f[..] else {
                return Err("unexpected output from git ls-tree".into());
            };
            check_path(path)?;
            if mode == "120000" {
                return Err(format!(
                    "the repository contains a symbolic link (`{path}`); packages may not contain symlinks"
                ));
            }
            if mode == "160000" || kind == "commit" {
                return Err(format!(
                    "the repository contains a submodule (`{path}`); packages may not contain submodules"
                ));
            }
            entries.push(Entry {
                path: path.to_string(),
                oid: oid.to_string(),
                size: size.parse().unwrap_or(0),
            });
        }
        Ok(entries)
    }

    /// The package files (`.ovr` and `overrust.toml`) at a commit, bytes exactly as committed,
    /// sorted by path. Fetches the commit if needed.
    pub fn files(&self, url: &str, commit: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
        let dir = self.fetch(url, commit)?;
        let commit = commit.to_ascii_lowercase();
        let mut entries: Vec<Entry> = self
            .tree(&dir, &commit)?
            .into_iter()
            .filter(|e| is_package_file(&e.path))
            .collect();
        let total: u64 = entries.iter().map(|e| e.size).sum();
        if total > MAX_PACKAGE_BYTES {
            return Err(format!(
                "the package has {} MiB of source; the limit is {} MiB",
                total >> 20,
                MAX_PACKAGE_BYTES >> 20
            ));
        }
        let mut seen = BTreeSet::new();
        for e in &entries {
            if e.path.contains(':') {
                return Err(format!(
                    "the repository contains the path `{}`, which is not portable (`:`)",
                    e.path
                ));
            }
            if !seen.insert(e.path.to_lowercase()) {
                return Err(format!(
                    "`{}` differs from another file only in letter case; that breaks on Windows and macOS",
                    e.path
                ));
            }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let request: String = entries.iter().map(|e| format!("{}\n", e.oid)).collect();
        let out = self.run_git(
            Some(&dir),
            &["cat-file", "--batch"],
            Some(request.into_bytes()),
        )?;
        let mut files = Vec::with_capacity(entries.len());
        let mut at = 0usize;
        for e in entries {
            let nl = out[at..]
                .iter()
                .position(|b| *b == b'\n')
                .ok_or("git cat-file ended early")?;
            let header = String::from_utf8_lossy(&out[at..at + nl]).into_owned();
            let f: Vec<&str> = header.split(' ').collect();
            let [oid, "blob", len] = f[..] else {
                return Err(format!("git could not read `{}`: {header}", e.path));
            };
            let len: usize = len.parse().map_err(|_| "bad size from git cat-file")?;
            let start = at + nl + 1;
            if oid != e.oid || out.len() < start + len + 1 {
                return Err(format!("git returned unexpected data for `{}`", e.path));
            }
            files.push((e.path, out[start..start + len].to_vec()));
            at = start + len + 1;
        }
        Ok(files)
    }

    /// The `overrust.toml` of the package at a commit.
    pub fn manifest(&self, url: &str, commit: &str) -> Result<Manifest, String> {
        let files = self.files(url, commit)?;
        let (_, bytes) = files
            .iter()
            .find(|(p, _)| p == "overrust.toml")
            .ok_or_else(|| {
                format!("{url} has no overrust.toml at {commit:.10}; it is not an OverRust package")
            })?;
        let text = String::from_utf8(bytes.clone())
            .map_err(|_| format!("overrust.toml in {url} is not valid UTF-8"))?;
        Manifest::parse(&text).map_err(|e| format!("overrust.toml in {url}: {e}"))
    }
}

#[cfg(test)]
mod tests;
