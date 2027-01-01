//! Minimal version selection over Git and path dependencies.
//!
//! The result is a pure function of the manifests (and the tags the [`Registry`] reports):
//!
//! * One copy per package identity: the normalised Git URL, or the normalised absolute path.
//! * A version requirement is a minimum. The selected version is the *smallest existing tag*
//!   that is at least the highest minimum asked for and satisfies every requirement; all
//!   requirements must share one compatibility key (1.x vs 2.x is an error).
//! * `tag` and `rev` pins are exact. A pin and a version requirement mix only if the pin's
//!   version lies inside the requirement's range.
//! * Selection repeats, reading the manifest of each newly selected version, until nothing
//!   changes. Requirements that only a replaced or unreachable version made are dropped.
//! * With a lock, locked commits are reused (no `versions` call) if every git package in the
//!   graph is still satisfied by its lock entry; otherwise the whole resolution runs fresh.
//!   Even then a repository selected at the version its lock entry has keeps that entry's
//!   commit: a tag moved upstream changes no package the user did not ask to change.

use crate::lock::Lockfile;
use crate::manifest::{GitWant, Manifest, Spec};
use crate::semver::{Req, Version};
use crate::url;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt;
use std::path::{Component, Path, PathBuf};

/// What resolution needs to ask about Git sources.
pub trait Registry {
    /// Every `vX.Y.Z` tag with the commit it points to.
    fn versions(&mut self, url: &str) -> Result<Vec<(Version, String)>, String>;
    fn tag(&mut self, url: &str, tag: &str) -> Result<String, String>;
    /// Expand a (possibly abbreviated) revision to the full commit hash.
    fn rev(&mut self, url: &str, rev: &str) -> Result<String, String>;
    fn manifest(&mut self, url: &str, commit: &str) -> Result<Manifest, String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Path(PathBuf),
    Git { url: String, commit: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub name: String,
    pub source: Source,
    pub version: Option<Version>,
    /// Git packages: the highest minimum any version requirement asked for (none for pure
    /// `tag`/`rev` pins). The lock records it so reuse is a function of the manifests.
    pub minimum: Option<Version>,
    /// The `tag` pins that name no version, sorted. The lock records them for the same reason.
    pub tags: Vec<String>,
    /// Names of its direct dependencies, sorted.
    pub deps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    /// Every dependency (not the root), sorted by name.
    pub packages: Vec<Resolved>,
    /// The root's direct dependencies, sorted.
    pub root_deps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolveError {
    pub message: String,
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ResolveError {}

pub fn resolve(
    root: &Manifest,
    root_dir: &Path,
    path_manifest: &mut dyn FnMut(&Path) -> Result<Manifest, String>,
    reg: &mut dyn Registry,
    lock: Option<&Lockfile>,
) -> Result<Resolution, Vec<ResolveError>> {
    if lock.is_some() {
        let mut s = Solver::new(root, root_dir, &mut *path_manifest, &mut *reg, lock);
        if s.run().is_ok() {
            return s.finish();
        }
    }
    let mut s = Solver::new(root, root_dir, path_manifest, reg, None);
    s.keep = lock;
    let _ = s.run();
    s.finish()
}

type Id = String;
const ROOT: &str = "root";
const MAX_ROUNDS: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Want {
    Ver(Req),
    Tag(String),
    Rev(String),
    Path,
}

impl fmt::Display for Want {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Want::Ver(r) => write!(f, "{r}"),
            Want::Tag(t) => write!(f, "tag {t}"),
            Want::Rev(r) => write!(f, "rev {r}"),
            Want::Path => f.write_str("(path)"),
        }
    }
}

/// One requirement: `by` asks for the package under `name`.
#[derive(Clone, Debug)]
struct Contrib {
    by: Id,
    name: String,
    want: Want,
    /// The URL as written, or the path key.
    raw: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Sel {
    Git {
        commit: String,
        version: Option<Version>,
        /// Highest minimum among the version requirements when selected.
        minimum: Option<Version>,
        /// The `tag` pins that name no version.
        tags: Vec<String>,
    },
    Path,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    sel: Sel,
    manifest: Manifest,
}

/// Why a package could not be selected; `involved` indexes the requirement list.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Problem {
    msg: String,
    involved: Vec<usize>,
}

fn problem(msg: impl Into<String>, involved: Vec<usize>) -> Problem {
    Problem {
        msg: msg.into(),
        involved,
    }
}

enum Loc {
    Git(String),
    Path(PathBuf),
}

/// The lock cannot be used as it is.
struct Miss;

struct Solver<'a> {
    root: &'a Manifest,
    root_dir: &'a Path,
    root_key: String,
    path_manifest: &'a mut dyn FnMut(&Path) -> Result<Manifest, String>,
    reg: &'a mut dyn Registry,
    lock: Option<&'a Lockfile>,
    /// In a fresh run: the lock whose commits stay where the version does.
    keep: Option<&'a Lockfile>,
    locs: BTreeMap<Id, Loc>,
    /// target -> requirer -> requirements
    contribs: BTreeMap<Id, BTreeMap<Id, Vec<Contrib>>>,
    nodes: BTreeMap<Id, Result<Node, Problem>>,
    diverged: bool,
    versions_memo: HashMap<Id, Result<Vec<(Version, String)>, String>>,
    pin_memo: HashMap<(Id, String), Result<String, String>>,
    manifest_memo: HashMap<(Id, String), Result<Manifest, String>>,
    path_memo: HashMap<Id, Result<Manifest, String>>,
}

/// Lexically normalise a path (no file system access).
fn lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

fn path_key(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}

impl<'a> Solver<'a> {
    fn new(
        root: &'a Manifest,
        root_dir: &'a Path,
        path_manifest: &'a mut dyn FnMut(&Path) -> Result<Manifest, String>,
        reg: &'a mut dyn Registry,
        lock: Option<&'a Lockfile>,
    ) -> Self {
        Solver {
            root,
            root_dir,
            root_key: path_key(&lexical(root_dir)),
            path_manifest,
            reg,
            lock,
            keep: None,
            locs: BTreeMap::new(),
            contribs: BTreeMap::new(),
            nodes: BTreeMap::new(),
            diverged: false,
            versions_memo: HashMap::new(),
            pin_memo: HashMap::new(),
            manifest_memo: HashMap::new(),
            path_memo: HashMap::new(),
        }
    }

    fn run(&mut self) -> Result<(), Miss> {
        self.locs
            .insert(ROOT.into(), Loc::Path(self.root_dir.to_path_buf()));
        self.nodes.insert(
            ROOT.into(),
            Ok(Node {
                sel: Sel::Path,
                manifest: self.root.clone(),
            }),
        );
        self.add_edges(ROOT, self.root, Some(self.root_dir.to_path_buf()));
        for _ in 0..MAX_ROUNDS {
            let mut changed = false;
            let ids: Vec<Id> = self
                .contribs
                .keys()
                .filter(|i| *i != ROOT)
                .cloned()
                .collect();
            for id in ids {
                let reqs = self.flat(&id);
                if reqs.is_empty() {
                    continue;
                }
                let new = self.select_node(&id, &reqs)?;
                if self.nodes.get(&id) != Some(&new) {
                    self.drop_edges_from(&id);
                    if let Ok(n) = &new {
                        let dir = match self.locs.get(&id) {
                            Some(Loc::Path(d)) => Some(d.clone()),
                            _ => None,
                        };
                        self.add_edges(&id, &n.manifest.clone(), dir);
                    }
                    self.nodes.insert(id, new);
                    changed = true;
                }
            }
            if !changed && !self.prune() {
                return Ok(());
            }
        }
        self.diverged = true;
        Ok(())
    }

    fn flat(&self, id: &str) -> Vec<Contrib> {
        self.contribs
            .get(id)
            .map(|m| m.values().flatten().cloned().collect())
            .unwrap_or_default()
    }

    fn add_edges(&mut self, by: &str, m: &Manifest, dir: Option<PathBuf>) {
        let mut deps: Vec<_> = m.dependencies.iter().collect();
        deps.sort_by(|a, b| a.name.cmp(&b.name));
        for d in deps {
            let (id, want, raw) = match &d.spec {
                Spec::Path(p) => {
                    let Some(dir) = &dir else { continue };
                    let full = lexical(&dir.join(p));
                    let key = path_key(&full);
                    let id = if key == self.root_key {
                        ROOT.to_string()
                    } else {
                        format!("path+{key}")
                    };
                    self.locs.entry(id.clone()).or_insert(Loc::Path(full));
                    (id, Want::Path, key)
                }
                Spec::Git { url: u, want } => {
                    let norm = url::normalize(u);
                    let id = format!("git+{norm}");
                    self.locs.entry(id.clone()).or_insert(Loc::Git(norm));
                    let want = match want {
                        GitWant::Version(r) => Want::Ver(*r),
                        GitWant::Tag(t) => Want::Tag(t.clone()),
                        GitWant::Rev(r) => Want::Rev(r.clone()),
                    };
                    (id, want, u.clone())
                }
            };
            let c = Contrib {
                by: by.to_string(),
                name: d.name.clone(),
                want,
                raw,
            };
            self.contribs
                .entry(id)
                .or_default()
                .entry(by.to_string())
                .or_default()
                .push(c);
        }
    }

    fn drop_edges_from(&mut self, requirer: &str) {
        for m in self.contribs.values_mut() {
            m.remove(requirer);
        }
        self.contribs.retain(|_, m| !m.is_empty());
    }

    /// Forget requirements made by packages nothing reaches. True if anything changed.
    fn prune(&mut self) -> bool {
        let reach = self.reachable();
        let dead: BTreeSet<Id> = self
            .contribs
            .values()
            .flat_map(|m| m.keys())
            .filter(|r| !reach.contains(*r))
            .cloned()
            .collect();
        for r in &dead {
            self.drop_edges_from(r);
        }
        let before = self.nodes.len();
        self.nodes.retain(|id, _| reach.contains(id));
        !dead.is_empty() || self.nodes.len() != before
    }

    fn reachable(&self) -> BTreeSet<Id> {
        let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (t, m) in &self.contribs {
            for r in m.keys() {
                adj.entry(r).or_default().push(t);
            }
        }
        let mut seen: BTreeSet<Id> = BTreeSet::from([ROOT.to_string()]);
        let mut q = VecDeque::from([ROOT.to_string()]);
        while let Some(x) = q.pop_front() {
            for t in adj.get(x.as_str()).into_iter().flatten() {
                if seen.insert(t.to_string()) {
                    q.push_back(t.to_string());
                }
            }
        }
        seen
    }

    // ---- selecting one package ----

    fn select_node(&mut self, id: &str, reqs: &[Contrib]) -> Result<Result<Node, Problem>, Miss> {
        match self.locs.get(id) {
            Some(Loc::Path(dir)) => {
                let dir = dir.clone();
                let memo = self
                    .path_memo
                    .entry(id.to_string())
                    .or_insert_with(|| (self.path_manifest)(&dir));
                Ok(match memo.clone() {
                    Ok(manifest) => Ok(Node {
                        sel: Sel::Path,
                        manifest,
                    }),
                    Err(e) => Err(problem(
                        format!(
                            "cannot read package `{}` at {}: {e}",
                            reqs[0].name,
                            dir.display()
                        ),
                        vec![0],
                    )),
                })
            }
            Some(Loc::Git(norm)) => {
                let norm = norm.clone();
                let r = self.git_node(id, &norm, reqs);
                if self.lock.is_some() && !matches!(r, Ok(Ok(_))) {
                    Err(Miss)
                } else {
                    r
                }
            }
            None => Err(Miss),
        }
    }

    fn git_node(
        &mut self,
        id: &str,
        norm: &str,
        reqs: &[Contrib],
    ) -> Result<Result<Node, Problem>, Miss> {
        let url = reqs
            .iter()
            .map(|c| c.raw.as_str())
            .min()
            .unwrap_or(norm)
            .to_string();
        let sel = match self.lock {
            Some(lock) => match locked_sel(lock, norm, reqs) {
                Some(s) => s,
                None => return Err(Miss),
            },
            None => match self.fresh(id, &url, reqs) {
                Ok(s) => s,
                // A tag may be gone upstream, or two that were one commit no longer are:
                // the lock still answers for the requirements it was made for. Not beside a
                // `rev`: the lock knows that commit's version, and upstream no longer does.
                Err(p) => match self
                    .keep
                    .filter(|_| !asks_rev(reqs))
                    .and_then(|l| locked_sel(l, norm, reqs))
                {
                    Some(s) => s,
                    None => return Ok(Err(p)),
                },
            },
        };
        let kept = self.keep.and_then(|l| kept_commit(l, norm, reqs, &sel));
        let moved = kept.is_some();
        let sel = kept.unwrap_or(sel);
        let Sel::Git { commit, .. } = &sel else {
            return Err(Miss);
        };
        let key = (id.to_string(), commit.clone());
        let reg = &mut self.reg;
        let m = self
            .manifest_memo
            .entry(key)
            .or_insert_with(|| reg.manifest(&url, commit))
            .clone();
        Ok(match m {
            Ok(manifest) => Ok(Node { sel, manifest }),
            Err(e) => Err(problem(
                format!(
                    "cannot read the manifest of `{}` ({url} at {}): {e}{}",
                    reqs[0].name,
                    short(commit),
                    if moved {
                        " (overrust.lock holds this commit, and its tag has moved since; delete overrust.lock to follow the tags)"
                    } else {
                        ""
                    }
                ),
                vec![0],
            )),
        })
    }

    fn versions(&mut self, id: &str, url: &str) -> Result<Vec<(Version, String)>, String> {
        let reg = &mut self.reg;
        self.versions_memo
            .entry(id.to_string())
            .or_insert_with(|| {
                let mut v = reg.versions(url)?;
                v.sort();
                v.dedup_by(|a, b| a.0 == b.0);
                Ok(v)
            })
            .clone()
    }

    fn pin(&mut self, id: &str, url: &str, tag: bool, s: &str) -> Result<String, String> {
        let reg = &mut self.reg;
        self.pin_memo
            .entry((
                id.to_string(),
                format!("{}:{s}", if tag { "tag" } else { "rev" }),
            ))
            .or_insert_with(|| {
                if tag {
                    reg.tag(url, s)
                } else {
                    reg.rev(url, s)
                }
            })
            .clone()
    }

    fn fresh(&mut self, id: &str, url: &str, reqs: &[Contrib]) -> Result<Sel, Problem> {
        let name = reqs[0].name.clone();
        let all: Vec<usize> = (0..reqs.len()).collect();
        // pins first
        let mut pin: Option<(String, usize, Option<Version>)> = None;
        for (i, c) in reqs.iter().enumerate() {
            let (is_tag, s) = match &c.want {
                Want::Tag(t) => (true, t),
                Want::Rev(r) => (false, r),
                _ => continue,
            };
            let commit = self
                .pin(id, url, is_tag, s)
                .map_err(|e| problem(format!("cannot resolve `{name}`: {e}"), vec![i]))?;
            let ver = if is_tag { Version::parse(s).ok() } else { None };
            match &mut pin {
                Some((pc, pi, _)) if *pc != commit => {
                    let msg = format!(
                        "`{name}` is pinned to two different commits ({} and {})",
                        short(pc),
                        short(&commit)
                    );
                    return Err(problem(msg, vec![*pi, i]));
                }
                Some((_, _, v)) => *v = v.or(ver),
                None => pin = Some((commit, i, ver)),
            }
        }
        let vreqs: Vec<(usize, Req)> = reqs
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                if let Want::Ver(r) = &c.want {
                    Some((i, *r))
                } else {
                    None
                }
            })
            .collect();
        if let Some((commit, pi, mut ver)) = pin {
            for (i, r) in &vreqs {
                if ver.is_none() {
                    let list = self.versions(id, url).map_err(|e| {
                        problem(
                            format!("cannot list versions of `{name}`: {e}"),
                            vec![pi, *i],
                        )
                    })?;
                    ver = list
                        .iter()
                        .find(|(v, c)| *c == commit && r.matches(v))
                        .map(|(v, _)| *v);
                }
                if !ver.is_some_and(|v| r.matches(&v)) {
                    let msg = format!(
                        "`{name}` is pinned to {}, which is not a version that satisfies {r}",
                        short(&commit)
                    );
                    return Err(problem(msg, vec![pi, *i]));
                }
            }
            return Ok(Sel::Git {
                commit,
                version: ver,
                minimum: highest_min(reqs),
                tags: plain_tags(reqs),
            });
        }
        let first = vreqs[0].1.compatible_key();
        if let Some((i, _)) = vreqs.iter().find(|(_, r)| r.compatible_key() != first) {
            return Err(problem(
                format!("`{name}` is needed in two incompatible versions"),
                vec![vreqs[0].0, *i],
            ));
        }
        let min = vreqs
            .iter()
            .map(|(_, r)| r.minimum())
            .max()
            .expect("a git requirement exists");
        let list = self.versions(id, url).map_err(|e| {
            problem(
                format!("cannot list the versions of `{name}` ({url}): {e}"),
                all.clone(),
            )
        })?;
        match list
            .iter()
            .find(|(v, _)| *v >= min && vreqs.iter().all(|(_, r)| r.matches(v)))
        {
            Some((v, c)) => Ok(Sel::Git {
                commit: c.clone(),
                version: Some(*v),
                minimum: Some(min),
                tags: Vec::new(),
            }),
            None => {
                let tags: Vec<String> = list.iter().map(|(v, _)| v.to_string()).collect();
                let have = if tags.is_empty() {
                    "it has no vX.Y.Z tags".to_string()
                } else {
                    format!("tags: {}", tags.join(", "))
                };
                Err(problem(
                    format!(
                        "no tag of {url} is at least {min} and satisfies every requirement for `{name}` ({have})"
                    ),
                    all,
                ))
            }
        }
    }

    // ---- the result ----

    fn name_of(&self, id: &str) -> String {
        if id == ROOT {
            return self.root.name.clone();
        }
        self.contribs
            .get(id)
            .and_then(|m| m.values().flatten().map(|c| c.name.clone()).min())
            .unwrap_or_else(|| id.to_string())
    }

    fn describe(&self, id: &str) -> String {
        match (self.locs.get(id), self.contribs.get(id)) {
            (Some(Loc::Git(n)), Some(m)) => m
                .values()
                .flatten()
                .map(|c| c.raw.clone())
                .min()
                .unwrap_or_else(|| n.clone()),
            (Some(Loc::Path(p)), _) => p.display().to_string(),
            _ => id.to_string(),
        }
    }

    fn edges(&self) -> BTreeMap<Id, Vec<(String, Id)>> {
        let mut e: BTreeMap<Id, Vec<(String, Id)>> = BTreeMap::new();
        for (t, m) in &self.contribs {
            for (by, cs) in m {
                for c in cs {
                    e.entry(by.clone())
                        .or_default()
                        .push((c.name.clone(), t.clone()));
                }
            }
        }
        e.values_mut().for_each(|v| v.sort());
        e
    }

    /// Chains from the root, `koth → kit 1.2.0`, by breadth-first order.
    fn labels(&self, edges: &BTreeMap<Id, Vec<(String, Id)>>) -> BTreeMap<Id, String> {
        let version = |id: &str| match self.nodes.get(id) {
            Some(Ok(Node {
                sel: Sel::Git {
                    version: Some(v), ..
                },
                ..
            })) => format!(" {v}"),
            _ => String::new(),
        };
        let mut chain: BTreeMap<Id, String> =
            BTreeMap::from([(ROOT.to_string(), self.root.name.clone())]);
        let mut q = VecDeque::from([ROOT.to_string()]);
        while let Some(x) = q.pop_front() {
            let base = chain[&x].clone();
            for (name, t) in edges.get(&x).into_iter().flatten() {
                if !chain.contains_key(t) {
                    chain.insert(t.clone(), format!("{base} → {name}"));
                    q.push_back(t.clone());
                }
            }
        }
        // annotate each chain's last element with its version
        chain
            .iter()
            .map(|(id, c)| (id.clone(), format!("{c}{}", version(id))))
            .collect()
    }

    fn render(&self, p: &Problem, reqs: &[Contrib], labels: &BTreeMap<Id, String>) -> String {
        let line = |i: usize| {
            let c = &reqs[i];
            let who = labels.get(&c.by).cloned().unwrap_or_else(|| c.by.clone());
            format!("{who} requires {} {}", c.name, c.want)
        };
        let inv: Vec<usize> = p
            .involved
            .iter()
            .copied()
            .filter(|i| *i < reqs.len())
            .collect();
        match inv[..] {
            [a, b] => format!("{}: {}, but {}", p.msg, line(a), line(b)),
            _ => inv
                .iter()
                .fold(p.msg.clone(), |s, i| format!("{s}\n  {}", line(*i))),
        }
    }

    fn finish(self) -> Result<Resolution, Vec<ResolveError>> {
        let edges = self.edges();
        let labels = self.labels(&edges);
        let mut errs: Vec<String> = Vec::new();
        if self.diverged {
            errs.push("dependency resolution did not settle; the manifests keep changing each other's requirements".into());
        }
        for (id, node) in &self.nodes {
            match node {
                Err(p) => errs.push(self.render(p, &self.flat(id), &labels)),
                Ok(Node {
                    sel: Sel::Git { .. },
                    manifest,
                }) => {
                    if let Some(d) = manifest
                        .dependencies
                        .iter()
                        .find(|d| matches!(d.spec, Spec::Path(_)))
                    {
                        let who = labels.get(id).cloned().unwrap_or_default();
                        errs.push(format!(
                            "{who} depends on `{}` by path; a package fetched from Git cannot use path dependencies",
                            d.name
                        ));
                    }
                }
                Ok(_) => {}
            }
        }
        errs.extend(self.name_conflicts(&labels));
        if let Some(cycle) = self.find_cycle(&edges) {
            let names: Vec<String> = cycle.iter().map(|i| self.name_of(i)).collect();
            errs.push(format!("dependency cycle: {}", names.join(" → ")));
        }
        if !errs.is_empty() {
            errs.dedup();
            return Err(errs
                .into_iter()
                .map(|message| ResolveError { message })
                .collect());
        }
        let mut packages = Vec::new();
        for (id, node) in &self.nodes {
            let Ok(node) = node else { continue };
            if id == ROOT {
                continue;
            }
            let (source, version, minimum, tags) = match &node.sel {
                Sel::Git {
                    commit,
                    version,
                    minimum,
                    tags,
                } => (
                    Source::Git {
                        url: self.describe(id),
                        commit: commit.clone(),
                    },
                    *version,
                    *minimum,
                    tags.clone(),
                ),
                Sel::Path => (
                    Source::Path(match self.locs.get(id) {
                        Some(Loc::Path(p)) => p.clone(),
                        _ => PathBuf::new(),
                    }),
                    node.manifest.version,
                    None,
                    Vec::new(),
                ),
            };
            packages.push(Resolved {
                name: self.name_of(id),
                source,
                version,
                minimum,
                tags,
                deps: dep_names(&edges, id),
            });
        }
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Resolution {
            packages,
            root_deps: dep_names(&edges, ROOT),
        })
    }

    fn name_conflicts(&self, labels: &BTreeMap<Id, String>) -> Vec<String> {
        let mut by_name: BTreeMap<&str, BTreeMap<&str, &Contrib>> = BTreeMap::new();
        let mut by_id: BTreeMap<&str, BTreeMap<&str, &Contrib>> = BTreeMap::new();
        for (t, m) in &self.contribs {
            for c in m.values().flatten() {
                by_name.entry(&c.name).or_default().entry(t).or_insert(c);
                by_id.entry(t).or_default().entry(&c.name).or_insert(c);
            }
        }
        let who = |c: &Contrib| labels.get(&c.by).cloned().unwrap_or_default();
        let mut out = Vec::new();
        for (name, ids) in &by_name {
            if let [(a, ca), (b, cb), ..] = ids.iter().collect::<Vec<_>>()[..] {
                out.push(format!(
                    "the name `{name}` is used for two different packages: {} ({} asks for it) and {} ({} asks for it); package names are global in a program, so rename one",
                    self.describe(a), who(ca), self.describe(b), who(cb)
                ));
            }
        }
        for (id, names) in &by_id {
            if let [(a, ca), (b, cb), ..] = names.iter().collect::<Vec<_>>()[..] {
                out.push(format!(
                    "{} is required under two names, `{a}` ({}) and `{b}` ({}); use one name for it everywhere",
                    self.describe(id), who(ca), who(cb)
                ));
            }
        }
        out
    }

    fn find_cycle(&self, edges: &BTreeMap<Id, Vec<(String, Id)>>) -> Option<Vec<Id>> {
        fn dfs(
            x: &str,
            edges: &BTreeMap<Id, Vec<(String, Id)>>,
            stack: &mut Vec<Id>,
            done: &mut BTreeSet<Id>,
        ) -> Option<Vec<Id>> {
            if let Some(i) = stack.iter().position(|s| s == x) {
                let mut c = stack[i..].to_vec();
                c.push(x.to_string());
                return Some(c);
            }
            if done.contains(x) {
                return None;
            }
            stack.push(x.to_string());
            for (_, t) in edges.get(x).into_iter().flatten() {
                if let Some(c) = dfs(t, edges, stack, done) {
                    return Some(c);
                }
            }
            stack.pop();
            done.insert(x.to_string());
            None
        }
        dfs(ROOT, edges, &mut Vec::new(), &mut BTreeSet::new())
    }
}

fn dep_names(edges: &BTreeMap<Id, Vec<(String, Id)>>, id: &str) -> Vec<String> {
    let set: BTreeSet<&String> = edges
        .get(id)
        .into_iter()
        .flatten()
        .map(|(n, _)| n)
        .collect();
    set.into_iter().cloned().collect()
}

/// The tags asked for that name no version, sorted.
fn plain_tags(reqs: &[Contrib]) -> Vec<String> {
    let tags: BTreeSet<&String> = reqs
        .iter()
        .filter_map(|c| match &c.want {
            Want::Tag(t) if Version::parse(t).is_err() => Some(t),
            _ => None,
        })
        .collect();
    tags.into_iter().cloned().collect()
}

/// The highest minimum among the version requirements (none if there are only pins).
fn highest_min(reqs: &[Contrib]) -> Option<Version> {
    reqs.iter()
        .filter_map(|c| match &c.want {
            Want::Ver(r) => Some(r.minimum()),
            _ => None,
        })
        .max()
}

/// `sel`, chosen fresh, at the commit the lock has for the same version of this repository,
/// or for the same tags where they name no version. `None` where that is the same commit, or
/// a `rev` names one itself.
fn kept_commit(lock: &Lockfile, norm: &str, reqs: &[Contrib], sel: &Sel) -> Option<Sel> {
    let Sel::Git {
        commit,
        version,
        minimum,
        tags,
    } = sel
    else {
        return None;
    };
    let p = lock_entry(lock, norm)?;
    let locked = p.commit.as_ref()?;
    let same = p.version == *version
        && (version.is_some() || !tags.is_empty())
        && tags.iter().all(|t| p.tags.contains(t));
    (same && locked != commit && !asks_rev(reqs)).then(|| Sel::Git {
        commit: locked.clone(),
        version: *version,
        minimum: *minimum,
        tags: tags.clone(),
    })
}

fn asks_rev(reqs: &[Contrib]) -> bool {
    reqs.iter().any(|c| matches!(c.want, Want::Rev(_)))
}

fn lock_entry<'l>(lock: &'l Lockfile, norm: &str) -> Option<&'l crate::lock::LockedPackage> {
    lock.packages
        .iter()
        .find(|p| p.git_url().is_some_and(|u| url::normalize(u) == norm))
}

/// The lock entry for this repository, if it was made for exactly these requirements: each is
/// still satisfied, the highest minimum is the one recorded, and the pins agree. Anything
/// else means the lock is stale and the resolution must run fresh, so the result stays a
/// function of the manifests and not of the lock's history.
fn locked_sel(lock: &Lockfile, norm: &str, reqs: &[Contrib]) -> Option<Sel> {
    let p = lock_entry(lock, norm)?;
    let commit = p.commit.clone()?;
    let ok = reqs.iter().all(|c| match &c.want {
        Want::Ver(r) => p.version.is_some_and(|v| r.matches(&v)),
        // The tags that name no version are compared below.
        Want::Tag(t) => Version::parse(t).map_or(true, |v| p.version == Some(v)),
        Want::Rev(r) => commit.starts_with(r.as_str()),
        Want::Path => false,
    });
    let minimum = highest_min(reqs);
    let tags = plain_tags(reqs);
    (ok && p.minimum == minimum && p.tags == tags).then_some(Sel::Git {
        commit,
        version: p.version,
        minimum,
        tags,
    })
}

#[cfg(test)]
mod tests;
