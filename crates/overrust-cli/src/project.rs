//! Projects: a folder with an `overrust.toml`. Finds the manifest,
//! resolves the dependencies (from the lockfile when it still fits),
//! fetches what is missing into the cache, and gives the compiler the
//! packages through a [`FileLoader`].
//!
//! A project without dependencies touches nothing: no lockfile is written
//! and no cache is created.

use overrust_compiler::{FileLoader, PackageInfo};
use overrust_pkg::cache::Cache;
use overrust_pkg::git::GitRegistry;
use overrust_pkg::lock::{LockedPackage, Lockfile};
use overrust_pkg::manifest::Manifest;
use overrust_pkg::resolve::{Registry, Resolution, Source, resolve};
use overrust_pkg::semver::Version;
use std::path::{Path, PathBuf};

pub(crate) const MANIFEST: &str = "overrust.toml";
pub(crate) const LOCKFILE: &str = "overrust.lock";

/// How a command may change the lockfile and reach the network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Flags {
    /// Fail instead of writing a lockfile that differs (for CI).
    pub(crate) locked: bool,
    /// Fail instead of fetching.
    pub(crate) offline: bool,
}

/// Reads files from disk and lists the project's packages.
pub(crate) struct ProjectLoader {
    pub(crate) packages: Vec<PackageInfo>,
    pub(crate) root_deps: Vec<String>,
}

impl FileLoader for ProjectLoader {
    fn load(&self, path: &Path) -> std::io::Result<String> {
        overrust_compiler::source_text(path)
    }
    fn packages(&self) -> Vec<PackageInfo> {
        self.packages.clone()
    }
    fn root_deps(&self) -> Vec<String> {
        self.root_deps.clone()
    }
}

/// An opened project: where it is, what it says, and what it resolved to.
pub(crate) struct Project {
    pub(crate) manifest: Manifest,
    /// The root file: the manifest's `entry`, or `main.ovr`.
    pub(crate) entry: PathBuf,
    pub(crate) resolution: Resolution,
    pub(crate) loader: ProjectLoader,
}

/// The folder holding `overrust.toml`, looking in `start` (or the folder
/// of the file `start`) and then each folder above it.
pub(crate) fn find(start: &Path) -> Option<PathBuf> {
    let abs = std::path::absolute(start).ok()?;
    let mut dir = if abs.is_dir() {
        abs
    } else {
        abs.parent()?.to_path_buf()
    };
    loop {
        if dir.join(MANIFEST).is_file() {
            return Some(dir);
        }
        dir = dir.parent()?.to_path_buf();
    }
}

/// Where packages are cached: `$OVERRUST_HOME/cache`, or
/// `~/.overrust/cache`.
pub(crate) fn cache_dir() -> Result<PathBuf, String> {
    if let Some(h) = std::env::var_os("OVERRUST_HOME").filter(|h| !h.is_empty()) {
        return Ok(PathBuf::from(h).join("cache"));
    }
    let home = std::env::var_os("USERPROFILE")
        .filter(|h| !h.is_empty())
        .or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()))
        .ok_or("cannot find your home folder: set OVERRUST_HOME to where overrust may keep its package cache")?;
    Ok(PathBuf::from(home).join(".overrust").join("cache"))
}

/// The package cache, with the flags applied.
pub(crate) fn cache(flags: Flags) -> Result<Cache, String> {
    let mut c = Cache::new(cache_dir()?);
    c.offline = flags.offline;
    c.allow_file_urls = file_urls_allowed();
    Ok(c)
}

/// Whether `file://` Git URLs are allowed: only for the test suite, which
/// serves repositories from local folders. Programs use `path` instead.
fn file_urls_allowed() -> bool {
    std::env::var_os("OVERRUST_TEST_FILE_URLS").is_some_and(|v| v == "1")
}

/// The compiler's own version, which manifests' `overrust = "..."` is
/// checked against.
fn compiler_version() -> Version {
    release_version(env!("CARGO_PKG_VERSION"))
}

/// The `X.Y.Z` of a Cargo version. A pre-release counts as its release
/// (`1.0.0-rc.1` as `1.0.0`): `overrust = "..."` names releases, and the
/// package versions it is compared with have no pre-releases.
fn release_version(cargo: &str) -> Version {
    let core = cargo.split(['-', '+']).next().unwrap_or(cargo);
    Version::parse(core).unwrap_or(Version::new(0, 0, 0))
}

/// Reads and checks `dir/overrust.toml`.
pub(crate) fn read_manifest(dir: &Path) -> Result<(String, Manifest), String> {
    let path = dir.join(MANIFEST);
    let text = crate::fixwrite::read_whole(&path)
        .and_then(|t| t.ok_or_else(|| std::io::ErrorKind::NotFound.into()))
        .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
    let m = Manifest::parse(&text).map_err(|e| {
        let mut s = format!("{}:{}:{}: {}", path.display(), e.line, e.col, e.message);
        if let Some(h) = e.help {
            s.push_str(&format!("\n  help: {h}"));
        }
        s
    })?;
    m.check_compiler(&compiler_version())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let allow_file = file_urls_allowed();
    for d in &m.dependencies {
        if let overrust_pkg::manifest::Spec::Git { url, .. } = &d.spec {
            overrust_pkg::url::check(url, allow_file)
                .map_err(|e| format!("{}:{}:{}: {e}", path.display(), d.pos.line, d.pos.col))?;
        }
    }
    Ok((text, m))
}

/// The file a package's items start from.
fn entry_of(dir: &Path, m: &Manifest, library: bool) -> PathBuf {
    if let Some(e) = &m.entry {
        return dir.join(e);
    }
    if library && dir.join("lib.ovr").is_file() {
        return dir.join("lib.ovr");
    }
    dir.join("main.ovr")
}

/// [`open`], once per folder and run: `test` and `compare` compile a
/// program many times, and resolve it only the first time.
pub(crate) fn open_once(dir: &Path, flags: Flags) -> Result<std::sync::Arc<Project>, String> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    type Opened = HashMap<(PathBuf, Flags), Arc<Project>>;
    static OPENED: OnceLock<Mutex<Opened>> = OnceLock::new();
    let map = OPENED.get_or_init(Default::default);
    let key = (dir.to_path_buf(), flags);
    if let Some(p) = map
        .lock()
        .map_err(|_| "a previous resolution failed")?
        .get(&key)
    {
        return Ok(Arc::clone(p));
    }
    let p = Arc::new(open(dir, flags)?);
    map.lock()
        .map_err(|_| "a previous resolution failed")?
        .insert(key, Arc::clone(&p));
    Ok(p)
}

/// The lockfile's text, `None` where there is none. One that cannot be read
/// is an error: taken as missing, it would be written anew and the versions
/// it holds could move.
pub(crate) fn read_lock(path: &Path) -> Result<Option<String>, String> {
    crate::fixwrite::read_whole(path).map_err(|e| {
        let damaged = e.kind() == std::io::ErrorKind::InvalidData;
        let help = if damaged {
            " (it holds the versions in use: restore it, or delete it to choose them again)"
        } else {
            ""
        };
        format!("cannot read `{}`: {e}{help}", path.display())
    })
}

/// Opens the project in `dir`: resolves, writes the lockfile when it
/// changed (unless `--locked`), and fetches what is not cached (unless
/// `--offline`).
pub(crate) fn open(dir: &Path, flags: Flags) -> Result<Project, String> {
    let (manifest_text, manifest) = read_manifest(dir)?;
    let entry = entry_of(dir, &manifest, false);
    let lock_path = dir.join(LOCKFILE);
    if manifest.dependencies.is_empty() {
        if flags.locked && lock_path.is_file() {
            let old = read_lock(&lock_path)?.unwrap_or_default();
            if Lockfile::parse(&old).is_ok_and(|l| !l.packages.is_empty()) {
                return Err(format!(
                    "{LOCKFILE} lists packages the manifest no longer has, and `--locked` keeps it as it is"
                ));
            }
        }
        let resolution = Resolution {
            packages: Vec::new(),
            root_deps: Vec::new(),
        };
        let loader = ProjectLoader {
            packages: Vec::new(),
            root_deps: Vec::new(),
        };
        return Ok(Project {
            manifest,
            entry,
            resolution,
            loader,
        });
    }
    let old_text = read_lock(&lock_path)?;
    let old = match &old_text {
        Some(t) => Some(Lockfile::parse(t).map_err(|e| format!("{}: {e}", lock_path.display()))?),
        None => None,
    };
    let cache = cache(flags)?;
    let resolution = resolve_with(dir, &manifest, &cache, old.as_ref())?;
    // A commit the old lockfile records keeps its hash: `materialise`
    // checks the files against it. Only new commits are hashed from Git.
    let lock = Lockfile::from_resolution(&resolution, dir, &mut |u, c| match locked(
        old.as_ref(),
        u,
        c,
    ) {
        Some((_, Some(h))) => Ok(h.to_string()),
        _ => cache.package_hash(u, c),
    })?;
    let text = lock.to_string();
    // A lockfile from before tags were recorded that says the same otherwise
    // is good for `--locked`: the tags were just asked for upstream.
    // Git for Windows checks files out with CRLF: that is the same lockfile.
    let old_lf = old_text.as_ref().map(|t| t.replace("\r\n", "\n"));
    let untagged = || old_lf.as_deref() == Some(lock.without_tags().to_string().as_str());
    if old_lf.as_deref() != Some(text.as_str()) && !(flags.locked && untagged()) {
        if flags.locked {
            return Err(match old_text {
                None => format!(
                    "there is no {LOCKFILE}, and `--locked` does not write one: run `overrust fetch` and commit it"
                ),
                Some(_) => format!(
                    "{LOCKFILE} does not match overrust.toml, and `--locked` keeps it as it is: run `overrust fetch` and commit the new lockfile"
                ),
            });
        }
        // `overrust add` or `remove` may have run since the manifest was read:
        // the lockfile is then theirs, and this one is out of date.
        if manifest_is(dir, &manifest_text) {
            crate::fixwrite::write_whole(&lock_path, &text)
                .map_err(|e| format!("cannot write `{}`: {e}", lock_path.display()))?;
        }
        for note in old.iter().flat_map(|old| moved_commits(old, &lock)) {
            eprintln!("note: {note}");
        }
    }
    let packages = materialise(&resolution, &lock, &cache)?;
    let loader = ProjectLoader {
        packages,
        root_deps: resolution.root_deps.clone(),
    };
    Ok(Project {
        manifest,
        entry,
        resolution,
        loader,
    })
}

/// Whether `overrust.toml` still has the text `text`.
fn manifest_is(dir: &Path, text: &str) -> bool {
    crate::fixwrite::read_whole(&dir.join(MANIFEST)).is_ok_and(|t| t.as_deref() == Some(text))
}

/// What to say of the packages whose commit is not the one `old` has though
/// their version is the same, or they are at a plain tag (`beta`).
fn moved_commits(old: &Lockfile, new: &Lockfile) -> Vec<String> {
    let commit = |p: &LockedPackage| p.commit.clone().unwrap_or_default();
    new.packages
        .iter()
        .filter_map(|n| {
            let o = old.find(&n.name)?;
            let same = o.source == n.source && o.version == n.version;
            // Between two `rev`s the user named the commit.
            let named = n.version.is_none() && n.tags.is_empty();
            (same && !named && o.commit != n.commit).then(|| {
                format!(
                    "`{}` is now at commit {:.10}; {LOCKFILE} had {:.10}",
                    n.name,
                    commit(n),
                    commit(o)
                )
            })
        })
        .collect()
}

/// Resolves the project's dependencies, reusing `lock` where it fits.
pub(crate) fn resolve_with(
    dir: &Path,
    manifest: &Manifest,
    cache: &Cache,
    lock: Option<&Lockfile>,
) -> Result<Resolution, String> {
    let mut read_path = |p: &Path| read_manifest(p).map(|(_, m)| m);
    let mut reg = LockedRegistry {
        git: GitRegistry(cache),
        cache,
        lock,
    };
    resolve(manifest, dir, &mut read_path, &mut reg, lock).map_err(|errs| {
        let lines: Vec<String> = errs.iter().map(|e| e.message.clone()).collect();
        lines.join("\n")
    })
}

/// The lockfile's entry for a commit of a repository: its name and hash.
fn locked<'l>(
    lock: Option<&'l Lockfile>,
    url: &str,
    commit: &str,
) -> Option<(&'l str, Option<&'l str>)> {
    let norm = overrust_pkg::url::normalize(url);
    lock?
        .packages
        .iter()
        .find(|p| {
            p.commit.as_deref() == Some(commit)
                && p.git_url()
                    .is_some_and(|u| overrust_pkg::url::normalize(u) == norm)
        })
        .map(|p| (p.name.as_str(), p.hash.as_deref()))
}

/// Reads a locked commit's manifest from its cached files, checked against
/// the lockfile's content hash, instead of asking Git: every Git command is
/// a process, and a locked build should not need one.
struct LockedRegistry<'a> {
    git: GitRegistry<'a>,
    cache: &'a Cache,
    lock: Option<&'a Lockfile>,
}

impl Registry for LockedRegistry<'_> {
    fn versions(&mut self, url: &str) -> Result<Vec<(Version, String)>, String> {
        self.git.versions(url)
    }
    fn tag(&mut self, url: &str, tag: &str) -> Result<String, String> {
        self.git.tag(url, tag)
    }
    fn rev(&mut self, url: &str, rev: &str) -> Result<String, String> {
        self.git.rev(url, rev)
    }
    fn manifest(&mut self, url: &str, commit: &str) -> Result<Manifest, String> {
        if let Some((name, Some(hash))) = locked(self.lock, url, commit) {
            let dir = self.cache.extract(name, url, commit, Some(hash))?;
            let text = std::fs::read_to_string(dir.join(MANIFEST))
                .map_err(|e| format!("package `{name}`: cannot read its {MANIFEST}: {e}"))?;
            return Manifest::parse(&text).map_err(|e| {
                format!(
                    "package `{name}`: {MANIFEST}:{}:{}: {}",
                    e.line, e.col, e.message
                )
            });
        }
        self.git.manifest(url, commit)
    }
}

/// Makes every resolved package's files available, checked against the
/// lockfile's hashes, and lists them for the compiler.
fn materialise(
    res: &Resolution,
    lock: &Lockfile,
    cache: &Cache,
) -> Result<Vec<PackageInfo>, String> {
    let mut out = Vec::with_capacity(res.packages.len());
    for p in &res.packages {
        let dir = match &p.source {
            Source::Path(d) => d.clone(),
            Source::Git { url, commit } => {
                let hash = lock.find(&p.name).and_then(|l| l.hash.as_deref());
                cache.extract(&p.name, url, commit, hash)?
            }
        };
        let (_, m) = read_manifest(&dir).map_err(|e| format!("package `{}`: {e}", p.name))?;
        let entry = entry_of(&dir, &m, true);
        if !entry.is_file() {
            return Err(format!(
                "package `{}` has no `{}`: name its first file with `entry = \"...\"` in its overrust.toml",
                p.name,
                entry
                    .file_name()
                    .map_or_else(String::new, |f| f.to_string_lossy().into_owned())
            ));
        }
        out.push(PackageInfo {
            name: p.name.clone(),
            entry,
            deps: p.deps.clone(),
        });
    }
    Ok(out)
}

/// The packages of the program in file `path`, for `debug`, `trace` and the
/// debug adapter: what `check` would use, with the same `flags`.
pub(crate) fn packages_of(
    path: &Path,
    flags: Flags,
) -> Result<(Vec<PackageInfo>, Vec<String>), String> {
    match find(path) {
        Some(dir) => {
            let p = open_once(&dir, flags)?;
            Ok((p.loader.packages.clone(), p.loader.root_deps.clone()))
        }
        None => Ok((Vec::new(), Vec::new())),
    }
}

/// The package source the language server uses. It reads the lockfile and
/// the cache only (`--locked --offline`): the editor never fetches and
/// never writes the lockfile. A project is resolved again when its
/// manifest or lockfile changes.
pub(crate) fn editor_packages() -> overrust_compiler::PackageSource {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::SystemTime;
    type Stamp = (Option<SystemTime>, Option<SystemTime>);
    type Found = Result<(Vec<PackageInfo>, Vec<String>), String>;
    let seen: Mutex<HashMap<PathBuf, (Stamp, Found)>> = Mutex::new(HashMap::new());
    std::sync::Arc::new(move |path: &Path| {
        if crate::Language::of(path) != crate::Language::OverRust {
            return Ok((Vec::new(), Vec::new()));
        }
        let Some(dir) = find(path) else {
            return Ok((Vec::new(), Vec::new()));
        };
        let mtime = |f: &str| {
            std::fs::metadata(dir.join(f))
                .and_then(|m| m.modified())
                .ok()
        };
        let stamp = (mtime(MANIFEST), mtime(LOCKFILE));
        let mut seen = seen.lock().map_err(|_| "a previous resolution failed")?;
        if let Some((s, found)) = seen.get(&dir)
            && *s == stamp
        {
            return found.clone();
        }
        let flags = Flags {
            locked: true,
            offline: true,
        };
        let found = open(&dir, flags).map(|p| (p.loader.packages, p.loader.root_deps));
        seen.insert(dir, (stamp, found.clone()));
        found
    })
}

#[cfg(test)]
mod version_tests {
    use super::*;

    #[test]
    fn the_compiler_knows_its_own_version() {
        // A version it cannot read became 0.0.0 and refused every package
        // that names a minimum (1.0.0-rc.1, before this test).
        let want = Version::new(
            env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap(),
            env!("CARGO_PKG_VERSION_MINOR").parse().unwrap(),
            env!("CARGO_PKG_VERSION_PATCH").parse().unwrap(),
        );
        assert_eq!(compiler_version(), want);
        assert_ne!(compiler_version(), Version::new(0, 0, 0));
    }

    #[test]
    fn a_pre_release_counts_as_its_release() {
        assert_eq!(release_version("1.0.0-rc.1"), Version::new(1, 0, 0));
        assert_eq!(release_version("1.2.3+build.5"), Version::new(1, 2, 3));
        assert_eq!(release_version("0.7.0"), Version::new(0, 7, 0));
    }
}
