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
                dependencies: p.deps.clone(),
            });
        }
        Ok(Lockfile {
            version: 1,
            packages,
        })
    }

    pub fn find(&self, name: &str) -> Option<&LockedPackage> {
        self.packages.iter().find(|p| p.name == name)
    }

    pub fn parse(text: &str) -> Result<Lockfile, String> {
        let root = toml::parse(text).map_err(|e| format!("overrust.lock: {e}"))?;
        let bad =
            |pos: toml::Pos, m: String| format!("overrust.lock: {}:{}: {m}", pos.line, pos.col);
        let mut version = None;
        let mut packages = Vec::new();
        for (k, (v, pos)) in &root {
            match (k.as_str(), v) {
                ("version", Value::Int(1)) => version = Some(1),
                ("version", Value::Int(n)) => {
                    return Err(bad(
                        *pos,
                        format!(
                            "lockfile version {n} is not supported by this OverRust; update OverRust"
                        ),
                    ));
                }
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
                        format!("unexpected `{k}`; delete overrust.lock and run `overrust lock`"),
                    ));
                }
            }
        }
        let version = version.ok_or(
            "overrust.lock: missing `version = 1`; delete the file and run `overrust lock`",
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
            let mut deps = p.dependencies.clone();
            deps.sort();
            let list: Vec<String> = deps.iter().map(|d| quote(d)).collect();
            out.push_str(&format!("dependencies = [{}]\n", list.join(", ")));
        }
        out
    }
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
    let dependencies = match t.get("dependencies") {
        None => Vec::new(),
        Some((Value::Array(a), p)) => a
            .iter()
            .map(|v| match v {
                Value::Str(s) => Ok(s.clone()),
                _ => Err((
                    Some(*p),
                    "`dependencies` must be a list of names".to_string(),
                )),
            })
            .collect::<Result<_, _>>()?,
        Some((_, p)) => return Err((Some(*p), "`dependencies` must be a list of names".into())),
    };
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
                    dependencies: vec![],
                },
                LockedPackage {
                    name: "kit".into(),
                    version: Some(Version::new(1, 2, 0)),
                    minimum: Some(Version::new(1, 1, 0)),
                    source: "git+https://github.com/x/y".into(),
                    commit: Some("9c1e".repeat(10)),
                    hash: Some("sha256-ab".into()),
                    dependencies: vec!["zones".into(), "fx".into()],
                },
            ],
        }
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

    #[test]
    fn rejects_bad_locks() {
        assert!(
            Lockfile::parse("version = 2\n")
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
