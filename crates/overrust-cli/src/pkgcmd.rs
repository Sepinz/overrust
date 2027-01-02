//! The package commands: `new`, `add`, `remove`, `update`, `fetch` and
//! `tree`. They change `overrust.toml` only when asked to, and keep the
//! user's layout and comments when they do.

use crate::fixwrite::{read_whole, write_whole};
use crate::project::{self, Flags, LOCKFILE, MANIFEST};
use overrust_compiler::{Options, compile};
use overrust_pkg::cache::Cache;
use overrust_pkg::git::GitRegistry;
use overrust_pkg::lock::{Lockfile, relative};
use overrust_pkg::manifest::{
    GitWant, Spec, add_dependency, new_manifest, remove_dependency, validate_name,
};
use overrust_pkg::resolve::{Registry, Source};
use overrust_pkg::semver::{Req, Version};
use overrust_pkg::toml::quote;
use overrust_syntax::SourceMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// What `overrust add` was given besides the source.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct AddArgs {
    pub(crate) source: String,
    pub(crate) name: Option<String>,
    pub(crate) version: Option<String>,
    pub(crate) tag: Option<String>,
    pub(crate) rev: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PkgCmd {
    New { name: String, lib: bool },
    Add(AddArgs),
    Remove { name: String },
    Update { name: Option<String> },
    Fetch,
    Tree,
}

/// Runs a package command in the project around the current folder.
pub(crate) fn run(cmd: &PkgCmd, flags: Flags) -> ExitCode {
    let r = match cmd {
        PkgCmd::New { name, lib } => new(name, *lib),
        PkgCmd::Add(a) => here().and_then(|d| add(&d, a, flags)),
        PkgCmd::Remove { name } => here().and_then(|d| remove(&d, name, flags)),
        PkgCmd::Update { name } => here().and_then(|d| update(&d, name.as_deref(), flags)),
        PkgCmd::Fetch => here().and_then(|d| fetch(&d, flags)),
        PkgCmd::Tree => here().and_then(|d| tree(&d, flags)),
    };
    match r {
        Ok(msg) => {
            if !msg.is_empty() {
                println!("{msg}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            if !matches!(cmd, PkgCmd::New { .. }) && here().is_err() {
                // No package to work on, as with a file that is not there.
                return ExitCode::from(2);
            }
            ExitCode::FAILURE
        }
    }
}

/// The project around the current folder.
fn here() -> Result<PathBuf, String> {
    project::find(Path::new(".")).ok_or_else(|| {
        format!(
            "no {MANIFEST} here or in any folder above: create a project with `overrust new NAME`"
        )
    })
}

const MAIN: &str = r#"//! A mode. `overrust check` checks it, `overrust compile -o mode.txt`
//! builds it, `overrust test` runs its tests.

// The lobby settings, copied to the game as written, in the Workshop's own
// format. Mode, map and hero names are checked; setting keys are not.
settings {
    main {
        Description: "NAME, made with OverRust."
    }
    modes {
        Skirmish {
        }
        General {
            Game Mode Start: Immediately
        }
    }
}

global eliminations: Number = 0;

rule "Count eliminations" on elimination {
    eliminations += 1;
}

#[test(players: 2)]
fn an_elimination_is_counted() {
    kill(players_in_slot(0, Team::Team2), players_in_slot(0, Team::Team1));
    wait(0.1);
    assert_eq(eliminations, 1);
}
"#;

const LIB: &str = r#"//! A library. Mark with `pub` what other packages may use; they reach it
//! as `NAME::item` or with `use NAME::item;`.

/// `x` kept between 0 and `most`.
pub fn bounded(x: Number, most: Number) -> Number {
    min(max(x, 0), most)
}

#[test]
fn bounded_keeps_values_in_range() {
    assert_eq(bounded(-1, 5), 0);
    assert_eq(bounded(9, 5), 5);
}
"#;

const GITIGNORE: &str = "# Built Workshop code (`overrust compile -o mode.txt`).
/mode.txt
";

const README_MODE: &str = "# NAME

A Workshop mode written in [OverRust](https://github.com/Sepinz/overrust).

* `overrust check` reports errors and warnings.
* `overrust test` runs the `#[test]` functions in the simulator.
* `overrust compile -o mode.txt` builds the mode. Copy all of `mode.txt`,
  then in a custom game open the **Workshop** and choose
  **Paste Rule Set**.

The source starts in `main.ovr`; `overrust.toml` names the package and its
dependencies.
";

const README_LIB: &str = "# NAME

An [OverRust](https://github.com/Sepinz/overrust) library. A mode adds it
with `overrust add` and uses it as `NAME::item`.

* `overrust check` reports errors and warnings.
* `overrust test` runs the `#[test]` functions in the simulator.

The source starts in `lib.ovr`. Publish a version by tagging a commit
`vX.Y.Z`.
";

/// The files `overrust new` writes, besides `overrust.toml`.
fn template(name: &str, lib: bool) -> [(&'static str, String); 3] {
    let (file, text, readme) = if lib {
        ("lib.ovr", LIB, README_LIB)
    } else {
        ("main.ovr", MAIN, README_MODE)
    };
    [
        (file, text.replace("NAME", name)),
        ("README.md", readme.replace("NAME", name)),
        (".gitignore", GITIGNORE.to_string()),
    ]
}

fn new(name: &str, lib: bool) -> Result<String, String> {
    validate_name(name)?;
    let dir = PathBuf::from(name);
    if dir.exists() {
        return Err(format!("`{name}` already exists"));
    }
    std::fs::create_dir(&dir).map_err(|e| format!("cannot create `{name}`: {e}"))?;
    let write = |file: &str, text: &str| {
        std::fs::write(dir.join(file), text)
            .map_err(|e| format!("cannot write `{name}/{file}`: {e}"))
    };
    write(MANIFEST, &new_manifest(name, lib))?;
    let files = template(name, lib);
    for (file, text) in &files {
        write(file, text)?;
    }
    Ok(format!(
        "created {} `{name}`: {name}/{MANIFEST}, {name}/{}, {name}/README.md and {name}/.gitignore",
        if lib { "library" } else { "mode" },
        files[0].0
    ))
}

/// Whether `source` is a folder rather than a Git URL.
fn is_path(source: &str) -> bool {
    if source.contains("://") || source.contains("::") {
        return false;
    }
    // `git@host:path` (but not `C:\folder`).
    let scp = source.split_once(':').is_some_and(|(l, _)| l.contains('@'));
    !scp
}

/// A name for a Git dependency from its URL: the last part, without
/// `.git`, in lower case, with `-` as `_`.
fn name_from_url(url: &str) -> String {
    let last = url
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("");
    let last = last.strip_suffix(".git").unwrap_or(last);
    last.to_ascii_lowercase().replace(['-', '.'], "_")
}

/// The newest `vX.Y.Z` tag of `url`, or with `major`, the newest with
/// that compatible major (`0.y` counts its minor).
fn newest(
    url: &str,
    cache: &overrust_pkg::cache::Cache,
    like: Option<&Req>,
) -> Result<Option<Version>, String> {
    let tags = cache.tags(url)?;
    Ok(tags
        .keys()
        .filter_map(|t| t.strip_prefix('v').and_then(|v| Version::parse(v).ok()))
        .filter(|v| like.is_none_or(|r| r.matches(v)))
        .max())
}

fn add(dir: &Path, a: &AddArgs, flags: Flags) -> Result<String, String> {
    let (text, _) = project::read_manifest(dir)?;
    let (name, spec, what) = if is_path(&a.source) {
        if a.version.is_some() || a.tag.is_some() || a.rev.is_some() {
            return Err(
                "a folder dependency has no version, tag or rev: it is used as it is".into(),
            );
        }
        let src = std::path::absolute(&a.source).map_err(|e| format!("`{}`: {e}", a.source))?;
        if !src.join(MANIFEST).is_file() {
            return Err(format!(
                "`{}` has no {MANIFEST}: is it a package folder?",
                a.source
            ));
        }
        let (_, m) = project::read_manifest(&src)?;
        let name = a.name.clone().unwrap_or(m.name);
        let rel = relative(dir, &src);
        (
            name,
            format!("{{ path = {} }}", quote(&rel)),
            format!("path {rel}"),
        )
    } else {
        overrust_pkg::url::check(&a.source, project::cache(flags)?.allow_file_urls)?;
        let name = a.name.clone().unwrap_or_else(|| name_from_url(&a.source));
        let url = quote(&a.source);
        match (&a.version, &a.tag, &a.rev) {
            (Some(v), None, None) => {
                Req::parse(v)?;
                (
                    name,
                    format!("{{ git = {url}, version = {} }}", quote(v)),
                    format!("version {v}"),
                )
            }
            (None, Some(t), None) => (
                name,
                format!("{{ git = {url}, tag = {} }}", quote(t)),
                format!("tag {t}"),
            ),
            (None, None, Some(r)) => (
                name,
                format!("{{ git = {url}, rev = {} }}", quote(r)),
                format!("rev {r}"),
            ),
            (None, None, None) => {
                let cache = project::cache(flags)?;
                let v = newest(&a.source, &cache, None)?.ok_or_else(|| {
                    format!("{} has no version tags (vX.Y.Z): add it with `--tag NAME` or `--rev COMMIT`", a.source)
                })?;
                (
                    name,
                    format!("{{ git = {url}, version = {} }}", quote(&v.to_string())),
                    format!("version {v}"),
                )
            }
            _ => return Err("give at most one of `--version`, `--tag` and `--rev`".into()),
        }
    };
    validate_name(&name).map_err(|e| format!("{e} (choose another with `--name`)"))?;
    let edited = add_dependency(&text, &name, &spec)?;
    change_manifest(dir, &text, &edited, &[], flags)?;
    Ok(format!("added `{name}` ({what})"))
}

/// Writes the edited manifest and resolves; puts the old one and the old
/// lockfile back if that fails. The packages `forget` lose their locked
/// commits.
fn change_manifest(
    dir: &Path,
    old: &str,
    new: &str,
    forget: &[String],
    flags: Flags,
) -> Result<project::Project, String> {
    if flags.locked {
        return Err(
            "`--locked` keeps overrust.lock as it is, so the manifest cannot change".into(),
        );
    }
    let path = dir.join(MANIFEST);
    let lock_path = dir.join(LOCKFILE);
    let old_lock = project::read_lock(&lock_path)?;
    // Before anything is written: a lockfile of a newer OverRust is not this
    // one's to change, nor to delete with the last dependency.
    if let Some(text) = &old_lock {
        Lockfile::parse(text).map_err(|e| format!("{e}\n({MANIFEST} was left as it was)"))?;
    }
    write_whole(&path, new).map_err(|e| format!("cannot write `{}`: {e}", path.display()))?;
    let opened = forget_locked(&lock_path, old_lock.as_deref(), forget)
        .and_then(|()| project::open(dir, flags))
        .and_then(|p| {
            // Nothing is left to lock.
            if p.manifest.dependencies.is_empty() {
                put_back(&lock_path, None)
                    .map_err(|e| format!("cannot remove `{}`: {e}", lock_path.display()))?;
            }
            Ok(p)
        });
    match opened {
        Ok(p) => Ok(p),
        Err(e) => {
            let manifest = write_whole(&path, old);
            let lock = put_back(&lock_path, old_lock.as_deref());
            Err(format!("{e}\n({})", left_as(&manifest, &lock)))
        }
    }
}

/// Takes the packages `names` out of the lockfile: they are chosen anew.
fn forget_locked(path: &Path, old: Option<&str>, names: &[String]) -> Result<(), String> {
    let (Some(old), false) = (old, names.is_empty()) else {
        return Ok(());
    };
    let mut lock = Lockfile::parse(old)?;
    lock.packages.retain(|p| !names.contains(&p.name));
    write_whole(path, &lock.to_string())
        .map_err(|e| format!("cannot write `{}`: {e}", path.display()))
}

/// Gives the lockfile the text `old`, or removes it where that is `None`.
fn put_back(path: &Path, old: Option<&str>) -> std::io::Result<()> {
    match (read_whole(path)?, old) {
        (now, old) if now.as_deref() == old => Ok(()),
        (_, Some(old)) => write_whole(path, old),
        (_, None) => std::fs::remove_file(path),
    }
}

/// What a failed change left, from how putting each file back went.
fn left_as(manifest: &std::io::Result<()>, lock: &std::io::Result<()>) -> String {
    let kept = |file: &str, e: &std::io::Error| {
        format!("{file} could not be put back and holds the change: {e}")
    };
    match (manifest, lock) {
        (Ok(()), Ok(())) => format!("{MANIFEST} was left as it was"),
        (Err(e), Ok(())) => kept(MANIFEST, e),
        (Ok(()), Err(e)) => kept(LOCKFILE, e),
        (Err(m), Err(l)) => format!("{}; {}", kept(MANIFEST, m), kept(LOCKFILE, l)),
    }
}

fn remove(dir: &Path, name: &str, flags: Flags) -> Result<String, String> {
    let (text, _) = project::read_manifest(dir)?;
    let edited = remove_dependency(&text, name)?;
    change_manifest(dir, &text, &edited, &[], flags)?;
    Ok(format!("removed `{name}`"))
}

/// Raises version requirements to the newest compatible tag: the only
/// way versions move.
fn update(dir: &Path, only: Option<&str>, flags: Flags) -> Result<String, String> {
    let (text, m) = project::read_manifest(dir)?;
    if let Some(n) = only
        && !m.dependencies.iter().any(|d| d.name == n)
    {
        return Err(format!("there is no dependency named `{n}` in {MANIFEST}"));
    }
    let cache = project::cache(flags)?;
    let mut edited = text.clone();
    let mut moved = Vec::new();
    let mut forget = Vec::new();
    // A lockfile with an error in it is reported when the project is opened.
    let lock = project::read_lock(&dir.join(LOCKFILE))?.and_then(|t| Lockfile::parse(&t).ok());
    for d in &m.dependencies {
        if only.is_some_and(|n| n != d.name) {
            continue;
        }
        let (url, req) = match &d.spec {
            Spec::Git {
                url,
                want: GitWant::Version(req),
            } => (url, req),
            Spec::Git {
                url,
                want: GitWant::Tag(tag),
            } => {
                if let Some((from, to)) = moved_tag(&d.name, url, tag, lock.as_ref(), &cache)? {
                    moved.push(format!("{} (tag {tag}) {from:.10} -> {to:.10}", d.name));
                    forget.push(d.name.clone());
                }
                continue;
            }
            _ => continue,
        };
        let Some(v) = newest(url, &cache, Some(req))? else {
            continue;
        };
        if v > req.minimum() {
            let spec = format!(
                "{{ git = {}, version = {} }}",
                quote(url),
                quote(&v.to_string())
            );
            edited = add_dependency(&edited, &d.name, &spec)?;
            moved.push(format!("{} {} -> {v}", d.name, req.minimum()));
        }
    }
    if moved.is_empty() {
        project::open(dir, flags)?;
        return Ok("everything is at its newest compatible version".into());
    }
    change_manifest(dir, &text, &edited, &forget, flags).map_err(|e| {
        if moved.len() > 1 {
            format!("{e}\n(`overrust update NAME` updates one package)")
        } else {
            e
        }
    })?;
    Ok(format!("updated {}", moved.join(", ")))
}

/// The commit the lockfile has for a tag that names no version (`beta`), and
/// the one it points to now, where they differ.
fn moved_tag(
    name: &str,
    url: &str,
    tag: &str,
    lock: Option<&Lockfile>,
    cache: &Cache,
) -> Result<Option<(String, String)>, String> {
    let entry = lock.and_then(|l| l.find(name));
    let Some(from) = entry
        .filter(|p| p.tags.iter().any(|t| t == tag))
        .and_then(|p| p.commit.clone())
    else {
        return Ok(None);
    };
    let to = GitRegistry(cache).tag(url, tag)?;
    Ok((from != to).then_some((from, to)))
}

fn fetch(dir: &Path, flags: Flags) -> Result<String, String> {
    let p = project::open(dir, flags)?;
    let n = p.resolution.packages.len();
    Ok(match n {
        0 => "no dependencies".into(),
        1 => "1 package is ready".into(),
        n => format!("{n} packages are ready"),
    })
}

fn tree(dir: &Path, flags: Flags) -> Result<String, String> {
    let p = project::open(dir, flags)?;
    let text = overrust_compiler::source_text(&p.entry)
        .map_err(|e| format!("cannot read `{}`: {e}", p.entry.display()))?;
    let mut sm = SourceMap::new();
    let root = sm.add(p.entry.to_string_lossy().into_owned(), text);
    let c = compile(&mut sm, root, &p.loader, Options::default());
    let cost = |name: &str| {
        c.packages
            .iter()
            .find(|k| k.name == name)
            .map_or_else(String::new, |k| {
                let s = |n: u32| if n == 1 { "" } else { "s" };
                format!(
                    "  {} element{}, {} rule{}, {} global and {} player variables",
                    k.elements,
                    s(k.elements),
                    k.rules,
                    s(k.rules),
                    k.globals,
                    k.players
                )
            })
    };
    let mut out = format!("{}{}", p.manifest.name, cost(""));
    if c.output.is_none() {
        out.push_str("\n(the program does not compile: run `overrust check`; costs are missing)");
    }
    let mut seen = Vec::new();
    for (i, d) in p.resolution.root_deps.iter().enumerate() {
        let tree = Tree {
            root: dir,
            res: &p.resolution,
            cost: &cost,
        };
        branch(
            &mut out,
            &tree,
            d,
            "",
            i + 1 == p.resolution.root_deps.len(),
            &mut seen,
        );
    }
    let std: Vec<&str> = c
        .packages
        .iter()
        .map(|k| k.name.as_str())
        .filter(|n| n.starts_with("std::"))
        .collect();
    for n in std {
        out.push_str(&format!("\n{n} (built in){}", cost(n)));
    }
    Ok(out)
}

/// What every line of the dependency tree is drawn from.
struct Tree<'a> {
    root: &'a Path,
    res: &'a overrust_pkg::resolve::Resolution,
    cost: &'a dyn Fn(&str) -> String,
}

fn branch(
    out: &mut String,
    tree: &Tree,
    name: &str,
    indent: &str,
    last: bool,
    seen: &mut Vec<String>,
) {
    let (root, res, cost) = (tree.root, tree.res, tree.cost);
    let Some(r) = res.packages.iter().find(|p| p.name == name) else {
        return;
    };
    let src = match &r.source {
        // Relative to the project, as in overrust.lock.
        Source::Path(d) => {
            let root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
            format!("path {}", overrust_pkg::lock::relative(&root, d))
        }
        Source::Git { url, commit } => format!("{url} @ {}", commit.get(..10).unwrap_or(commit)),
    };
    let ver = r.version.map_or_else(String::new, |v| format!(" {v}"));
    let again = seen.iter().any(|s| s == name);
    out.push_str(&format!(
        "\n{indent}{}{name}{ver} ({src}){}",
        if last { "`-- " } else { "|-- " },
        if again {
            " (shown above)".to_string()
        } else {
            cost(name)
        }
    ));
    if again {
        return;
    }
    seen.push(name.to_string());
    let next = format!("{indent}{}", if last { "    " } else { "|   " });
    for (i, d) in r.deps.iter().enumerate() {
        branch(out, tree, d, &next, i + 1 == r.deps.len(), seen);
    }
}

/// Parses the arguments of a package command (after its name).
pub(crate) fn parse(
    cmd: &str,
    argv: impl Iterator<Item = String>,
) -> Result<(PkgCmd, Flags), String> {
    let mut flags = Flags::default();
    let mut pos: Vec<String> = Vec::new();
    let mut a = AddArgs::default();
    let mut lib = false;
    let mut it = argv;
    while let Some(s) = it.next() {
        let mut value = |opt: &str| it.next().ok_or_else(|| format!("`{opt}` needs a value"));
        match s.as_str() {
            "--locked" => flags.locked = true,
            "--offline" => flags.offline = true,
            "--lib" if cmd == "new" => lib = true,
            "--name" if cmd == "add" => a.name = Some(value("--name")?),
            "--version" if cmd == "add" => a.version = Some(value("--version")?),
            "--tag" if cmd == "add" => a.tag = Some(value("--tag")?),
            "--rev" if cmd == "add" => a.rev = Some(value("--rev")?),
            o if o.starts_with('-') && o.len() > 1 => {
                return Err(format!(
                    "`{cmd}` does not take `{o}` (see `overrust help {cmd}`)"
                ));
            }
            _ => pos.push(s),
        }
    }
    let one = |what: &str| -> Result<String, String> {
        match pos.as_slice() {
            [x] => Ok(x.clone()),
            [] => Err(format!("`{cmd}` needs {what}")),
            [_, extra, ..] => Err(format!("unexpected argument `{extra}`")),
        }
    };
    let c = match cmd {
        "new" => PkgCmd::New {
            name: one("a name")?,
            lib,
        },
        "add" => {
            a.source = one("a Git URL or a folder")?;
            PkgCmd::Add(a)
        }
        "remove" => PkgCmd::Remove {
            name: one("the name of a dependency")?,
        },
        "update" => match pos.as_slice() {
            [] => PkgCmd::Update { name: None },
            _ => PkgCmd::Update {
                name: Some(one("")?),
            },
        },
        "fetch" | "tree" => {
            if let Some(x) = pos.first() {
                return Err(format!("unexpected argument `{x}`"));
            }
            if cmd == "fetch" {
                PkgCmd::Fetch
            } else {
                PkgCmd::Tree
            }
        }
        _ => return Err(format!("unknown command `{cmd}`")),
    };
    Ok((c, flags))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> impl Iterator<Item = String> {
        v.iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn parses_each_command() {
        assert_eq!(
            parse("new", args(&["koth", "--lib"])).unwrap().0,
            PkgCmd::New {
                name: "koth".into(),
                lib: true
            }
        );
        let (c, f) = parse(
            "add",
            args(&["https://h/x/ow-kit.git", "--version", "1.2", "--offline"]),
        )
        .unwrap();
        assert!(f.offline && !f.locked);
        assert_eq!(
            c,
            PkgCmd::Add(AddArgs {
                source: "https://h/x/ow-kit.git".into(),
                version: Some("1.2".into()),
                ..Default::default()
            })
        );
        assert_eq!(
            parse("update", args(&[])).unwrap().0,
            PkgCmd::Update { name: None }
        );
        assert_eq!(
            parse("tree", args(&["--locked"])).unwrap().1,
            Flags {
                locked: true,
                offline: false
            }
        );
        assert!(parse("remove", args(&[])).unwrap_err().contains("needs"));
        assert!(parse("fetch", args(&["x"])).is_err());
        assert!(
            parse("new", args(&["a", "--tag", "v1"]))
                .unwrap_err()
                .contains("does not take")
        );
    }

    #[test]
    fn a_failed_change_says_what_it_left() {
        let no = || Err(std::io::Error::other("refused"));
        assert_eq!(
            left_as(&Ok(()), &Ok(())),
            "overrust.toml was left as it was"
        );
        let m = left_as(&no(), &Ok(()));
        assert_eq!(
            m,
            "overrust.toml could not be put back and holds the change: refused"
        );
        assert!(left_as(&Ok(()), &no()).starts_with("overrust.lock could not"));
        let both = left_as(&no(), &no());
        assert!(both.contains("overrust.toml could") && both.contains("overrust.lock could"));
    }

    #[test]
    fn a_lockfile_is_put_back_or_removed() {
        let d = std::env::temp_dir().join(format!("overrust-put-back-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(LOCKFILE);
        // None before, none after: nothing to do.
        put_back(&p, None).unwrap();
        std::fs::write(&p, "new").unwrap();
        put_back(&p, Some("old")).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "old");
        put_back(&p, None).unwrap();
        assert!(!p.exists());
        put_back(&p, Some("old")).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tells_folders_from_urls() {
        for p in ["../kit", "kit", "C:\\mods\\kit", "/home/me/kit", "./a:b"] {
            assert!(is_path(p), "{p}");
        }
        for u in [
            "https://github.com/a/b",
            "git@github.com:a/b.git",
            "ssh://git@h/a/b",
        ] {
            assert!(!is_path(u), "{u}");
        }
    }

    #[test]
    fn names_a_dependency_after_its_repository() {
        assert_eq!(
            name_from_url("https://github.com/someone/ow-kit.git"),
            "ow_kit"
        );
        assert_eq!(name_from_url("git@github.com:a/Zones"), "zones");
        assert_eq!(name_from_url("https://h/a/fx/"), "fx");
    }
}
