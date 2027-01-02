//! `overrust.lock`: a deterministic record of the resolved graph.

use crate::resolve::{Resolution, Source};
use crate::semver::Version;
use crate::toml::{self, Table, Value, quote};
use std::path::{Component, Path};

pub const HEADER: &str = "# Written by overrust. Commit it; do not edit it.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lockfile {
    pub version: u32,
    pub packages: Vec<LockedPackage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedPackage {
    pub name: String,
    pub version: Option<Version>,
    /// Git packages: the highest minimum a version requirement asked for when this was
    /// locked; absent for `tag`/`rev` pins. Reuse needs it to equal the current one.
    pub minimum: Option<Version>,
    /// `git+URL` or `path+RELATIVE/PATH`.
    pub source: String,
    pub commit: Option<String>,
    pub hash: Option<String>,
    /// The `tag` pins that name no version (`beta`), sorted: nothing else in the entry says
    /// that `commit` is theirs. A file with any is version 2.
    pub tags: Vec<String>,
    pub dependencies: Vec<String>,
}

impl LockedPackage {
    /// The URL, for a `git+` source.
    pub fn git_url(&self) -> Option<&str> {
        self.source.strip_prefix("git+")
    }
}

impl Lockfile {
    /// Build the lock for a resolution. `hash_of(url, commit)` supplies content hashes for git
    /// packages; `root_dir` is what path sources are made relative to.
    pub fn from_resolution(
        res: &Resolution,
        root_dir: &Path,
        hash_of: &mut dyn FnMut(&str, &str) -> Result<String, String>,
    ) -> Result<Lockfile, String> {
        let mut packages = Vec::new();
        for p in &res.packages {
            let (source, commit, hash) = match &p.source {
                Source::Path(dir) => (format!("path+{}", relative(root_dir, dir)), None, None),
                Source::Git { url, commit } => (
                    format!("git+{}", crate::url::redact(url)),
                    Some(commit.clone()),
                    Some(hash_of(url, commit)?),
                ),
            };
            packages.push(LockedPackage {
                name: p.name.clone(),
                version: p.version,
                minimum: p.minimum,
                source,
                commit,
                hash,
                tags: p.tags.clone(),
                dependencies: p.deps.clone(),
            });
        }
        // An older OverRust refuses a file with tags (for the key: it looks at the version
        // later); every other file stays one that it reads.
        let version = if packages.iter().any(|p| !p.tags.is_empty()) {
            2
        } else {
            1
        };
        Ok(Lockfile { version, packages })
    }

    /// This lock as OverRust wrote it before it recorded tags.
    pub fn without_tags(&self) -> Lockfile {
        Lockfile {
            version: 1,
            packages: self
                .packages
                .iter()
                .map(|p| LockedPackage {
                    tags: Vec::new(),
                    ..p.clone()
                })
                .collect(),
        }
    }

    pub fn find(&self, name: &str) -> Option<&LockedPackage> {
        self.packages.iter().find(|p| p.name == name)
    }

    pub fn parse(text: &str) -> Result<Lockfile, String> {
        let root = toml::parse(text).map_err(|e| format!("overrust.lock: {e}"))?;
        let bad =
            |pos: toml::Pos, m: String| format!("overrust.lock: {}:{}: {m}", pos.line, pos.col);
        // First: a newer file may have keys that mean nothing here.
        let version = match root.get("version") {
            Some((Value::Int(n @ 1..=2), _)) => Some(*n as u32),
            Some((Value::Int(n), pos)) => {
                return Err(bad(
                    *pos,
                    format!(
                        "lockfile version {n} is not supported by this OverRust; update OverRust"
                    ),
                ));
            }
            _ => None,
        };
        let mut packages = Vec::new();
        for (k, (v, pos)) in &root {
            match (k.as_str(), v) {
                ("version", Value::Int(_)) => {}
                ("package", Value::Array(items)) => {
                    for item in items {
                        let Value::Table(t) = item else {
                            return Err(bad(*pos, "`[[package]]` must be a table".into()));
                        };
                        packages.push(locked(t).map_err(|(p, m)| bad(p.unwrap_or(*pos), m))?);
                    }
                }
                _ => {
                    return Err(bad(
                        *pos,
                        format!("unexpected `{k}`; delete overrust.lock and run `overrust fetch`"),
                    ));
                }
            }
        }
        let version = version.ok_or(
            "overrust.lock: missing `version = 1`; delete the file and run `overrust fetch`",
        )?;
        Ok(Lockfile { version, packages })
    }

    /// Canonical text: packages sorted, fixed key order, LF line endings, no timestamps.
    #[allow(clippy::inherent_to_string)]
    pub fn to_string(&self) -> String {
        let mut pkgs: Vec<&LockedPackage> = self.packages.iter().collect();
        pkgs.sort_by(|a, b| (&a.name, &a.source).cmp(&(&b.name, &b.source)));
        let mut out = format!("{HEADER}\nversion = {}\n", self.version);
        for p in pkgs {
            out.push_str(&format!("\n[[package]]\nname = {}\n", quote(&p.name)));
            if let Some(v) = &p.version {
                out.push_str(&format!("version = \"{v}\"\n"));
            }
            if let Some(m) = &p.minimum {
                out.push_str(&format!("minimum = \"{m}\"\n"));
            }
            out.push_str(&format!("source = {}\n", quote(&p.source)));
            if let Some(c) = &p.commit {
                out.push_str(&format!("commit = {}\n", quote(c)));
            }
            if let Some(h) = &p.hash {
                out.push_str(&format!("hash = {}\n", quote(h)));
            }
            if !p.tags.is_empty() {
                out.push_str(&format!("tags = {}\n", list_text(&p.tags)));
            }
            out.push_str(&format!("dependencies = {}\n", list_text(&p.dependencies)));
        }
        out
    }
}

/// `["a", "b"]`, sorted.
fn list_text(items: &[String]) -> String {
    let mut items = items.to_vec();
    items.sort();
    let quoted: Vec<String> = items.iter().map(|i| quote(i)).collect();
    format!("[{}]", quoted.join(", "))
}

type Fail = (Option<toml::Pos>, String);

fn locked(t: &Table) -> Result<LockedPackage, Fail> {
    let str_of = |k: &str| -> Result<Option<String>, Fail> {
        match t.get(k) {
            None => Ok(None),
            Some((Value::Str(s), _)) => Ok(Some(s.clone())),
            Some((v, p)) => Err((
                Some(*p),
                format!("`{k}` must be a string, not {}", v.kind()),
            )),
        }
    };
    for (k, (_, p)) in t {
        if ![
            "name",
            "version",
            "minimum",
            "source",
            "commit",
            "hash",
            "tags",
            "dependencies",
        ]
        .contains(&k.as_str())
        {
            return Err((Some(*p), format!("unknown key `{k}`")));
        }
    }
    let need = |k: &str| str_of(k)?.ok_or((None, format!("a package is missing `{k}`")));
    let version = str_of("version")?
        .map(|s| Version::parse(&s))
        .transpose()
        .map_err(|m| (t.get("version").map(|v| v.1), m))?;
    let minimum = str_of("minimum")?
        .map(|s| Version::parse(&s))
        .transpose()
        .map_err(|m| (t.get("minimum").map(|v| v.1), m))?;
    let list_of = |k: &str| -> Result<Vec<String>, Fail> {
        let Some((v, p)) = t.get(k) else {
            return Ok(Vec::new());
        };
        let names = match v {
            Value::Array(a) => a
                .iter()
                .map(|v| match v {
                    Value::Str(s) => Some(s.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>(),
            _ => None,
        };
        names.ok_or_else(|| (Some(*p), format!("`{k}` must be a list of names")))
    };
    let dependencies = list_of("dependencies")?;
    let mut tags = list_of("tags")?;
    tags.sort();
    let source = need("source")?;
    if !source.starts_with("git+") && !source.starts_with("path+") {
        return Err((
            t.get("source").map(|v| v.1),
            format!("unknown source `{source}`"),
        ));
    }
    let commit = str_of("commit")?;
    if let Some(c) = &commit {
        // Used as a folder name in the cache: only a full commit id.
        if c.len() != 40 || !c.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err((
                t.get("commit").map(|v| v.1),
                format!("`commit` must be a full 40-digit commit hash, not `{c}`"),
            ));
        }
    }
    let commit = commit.map(|c| c.to_ascii_lowercase());
    Ok(LockedPackage {
        name: need("name")?,
        version,
        minimum,
        source,
        commit,
        hash: str_of("hash")?,
        tags,
        dependencies,
    })
}

/// `to` relative to `from`, with `/` separators (lexical; both should be absolute).
pub fn relative(from: &Path, to: &Path) -> String {
    let norm = |p: &Path| {
        let mut out: Vec<String> = Vec::new();
        for c in p.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir => {
                    if out.last().is_some_and(|l| l != "..") {
                        out.pop();
                    } else {
                        out.push("..".into())
                    }
                }
                c => out.push(c.as_os_str().to_string_lossy().into_owned()),
            }
        }
        out
    };
    let (a, b) = (norm(from), norm(to));
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<String> = vec!["..".into(); a.len() - common];
    parts.extend(b[common..].iter().cloned());
    if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Lockfile {
        Lockfile {
            version: 1,
            packages: vec![
                LockedPackage {
                    name: "zones".into(),
                    version: None,
                    minimum: None,
                    source: "path+../zones".into(),
                    commit: None,
                    hash: None,
                    tags: vec![],
                    dependencies: vec![],
                },
                LockedPackage {
                    name: "kit".into(),
                    version: Some(Version::new(1, 2, 0)),
                    minimum: Some(Version::new(1, 1, 0)),
                    source: "git+https://github.com/x/y".into(),
                    commit: Some("9c1e".repeat(10)),
                    hash: Some("sha256-ab".into()),
                    tags: vec![],
                    dependencies: vec!["zones".into(), "fx".into()],
                },
            ],
        }
    }

    /// Version 2 only where a tag needs it: an older OverRust reads every other file.
    #[test]
    fn a_tag_makes_the_file_version_2() {
        let mut lock = sample();
        lock.packages[1].tags = vec!["nightly".into(), "beta".into()];
        lock.version = 2;
        let text = lock.to_string();
        assert!(text.contains("version = 2\n"), "{text}");
        assert!(text.contains("tags = [\"beta\", \"nightly\"]\n"), "{text}");
        let back = Lockfile::parse(&text).unwrap();
        assert_eq!(back.to_string(), text);
        assert_eq!(back.without_tags().to_string(), sample().to_string());
        let e = Lockfile::parse(&text.replace("[\"beta\", \"nightly\"]", "\"beta\"")).unwrap_err();
        assert!(e.contains("`tags` must be a list"), "{e}");
        let newer = text.replace("version = 2", "version = 3");
        let e = Lockfile::parse(&newer.replace("tags =", "later =")).unwrap_err();
        assert!(e.contains("update OverRust"), "{e}");
    }

    #[test]
    fn writes_sorted_canonical_text() {
        let text = sample().to_string();
        assert!(text.starts_with("# Written by overrust. Commit it; do not edit it.\nversion = 1\n\n[[package]]\nname = \"kit\"\nversion = \"1.2.0\"\nminimum = \"1.1.0\"\nsource = \"git+https://github.com/x/y\"\n"));
        assert!(text.contains("dependencies = [\"fx\", \"zones\"]\n"));
        assert!(text.find("name = \"kit\"").unwrap() < text.find("name = \"zones\"").unwrap());
        assert!(!text.contains('\r'));
    }

    #[test]
    fn round_trips() {
        let text = sample().to_string();
        let back = Lockfile::parse(&text).unwrap();
        assert_eq!(back.to_string(), text);
        assert_eq!(
            back.find("kit").unwrap().minimum,
            Some(Version::new(1, 1, 0))
        );
        assert_eq!(back.find("zones").unwrap().minimum, None);
        assert_eq!(text.matches("minimum =").count(), 1);
        assert_eq!(
            back.find("kit").unwrap().git_url(),
            Some("https://github.com/x/y")
        );
        assert_eq!(
            Lockfile::parse(
                &Lockfile {
                    version: 1,
                    packages: vec![]
                }
                .to_string()
            )
            .unwrap()
            .packages
            .len(),
            0
        );
    }

    /// Files as rc.10 writes them, which every 1.x must read and write again unchanged
    /// (docs/design/v1-requirements.md): change the code, not these texts.
    #[test]
    fn both_versions_are_read_and_written_as_they_were() {
        let entry = "name = \"kit\"\nversion = \"1.2.0\"\nminimum = \"1.1.0\"\nsource = \"git+https://github.com/x/y\"\ncommit = \"0123456789abcdef0123456789abcdef01234567\"\nhash = \"sha256-aa\"\ndependencies = [\"fx\"]\n";
        let pinned = "name = \"fx\"\nsource = \"git+https://github.com/x/fx\"\ncommit = \"89abcdef0123456789abcdef0123456789abcdef\"\nhash = \"sha256-bb\"\ntags = [\"beta\", \"v1.0.0-rc.1\"]\ndependencies = []\n";
        let local = "name = \"zones\"\nsource = \"path+../zones\"\ndependencies = []\n";
        let one = format!("{HEADER}\nversion = 1\n\n[[package]]\n{entry}\n[[package]]\n{local}");
        let two = format!(
            "{HEADER}\nversion = 2\n\n[[package]]\n{pinned}\n[[package]]\n{entry}\n[[package]]\n{local}"
        );
        for (version, text) in [(1, one), (2, two)] {
            let lock = Lockfile::parse(&text).unwrap();
            assert_eq!(lock.version, version);
            assert_eq!(lock.to_string(), text);
            let crlf = Lockfile::parse(&text.replace('\n', "\r\n")).unwrap();
            assert_eq!(crlf, lock);
        }
    }

    #[test]
    fn rejects_bad_locks() {
        assert!(
            Lockfile::parse("version = 3\n")
                .unwrap_err()
                .contains("update OverRust")
        );
        assert!(
            Lockfile::parse("")
                .unwrap_err()
                .contains("missing `version")
        );
        assert!(
            Lockfile::parse("version = 1\n[[package]]\nname = \"a\"\n")
                .unwrap_err()
                .contains("missing `source`")
        );
        assert!(
            Lockfile::parse("version = 1\n[[package]]\nname = \"a\"\nsource = \"x\"\n")
                .unwrap_err()
                .contains("unknown source")
        );
        assert!(
            Lockfile::parse(
                "version = 1\n[[package]]\nname = \"a\"\nsource = \"path+.\"\nbogus = 1\n"
            )
            .unwrap_err()
            .contains("5:1")
        );
        assert!(Lockfile::parse("version = 1\nfoo = 1\n").is_err());
    }

    #[test]
    fn relative_paths() {
        let r = |a: &str, b: &str| relative(Path::new(a), Path::new(b));
        assert_eq!(r("/w/root", "/w/zones"), "../zones");
        assert_eq!(r("/w/root", "/w/root/libs/x"), "libs/x");
        assert_eq!(r("/w/root", "/w/root"), ".");
        assert_eq!(r("/w/root/./a/..", "/w/other"), "../other");
    }
}
