//! `overrust.toml`: parsing, validation and comment-preserving edits.

use crate::semver::{Req, Version};
use crate::toml::{self, Pos, Table, Value};
use crate::url;
use std::fmt;

/// A manifest error with the position of the offending key or value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestError {
    pub line: u32,
    pub col: u32,
    pub message: String,
    pub help: Option<String>,
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.message)?;
        if let Some(h) = &self.help {
            write!(f, "\n  help: {h}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ManifestError {}

impl From<toml::Error> for ManifestError {
    fn from(e: toml::Error) -> Self {
        ManifestError {
            line: e.line,
            col: e.col,
            message: e.message,
            help: None,
        }
    }
}

fn err(pos: Pos, message: impl Into<String>, help: Option<String>) -> ManifestError {
    ManifestError {
        line: pos.line,
        col: pos.col,
        message: message.into(),
        help,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: Option<Version>,
    /// Oldest compiler that can build the package.
    pub overrust: Option<Req>,
    pub entry: Option<String>,
    /// Sorted by name.
    pub dependencies: Vec<Dependency>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    pub spec: Spec,
    pub pos: Pos,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spec {
    Path(String),
    Git { url: String, want: GitWant },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitWant {
    Version(Req),
    Tag(String),
    Rev(String),
}

const RESERVED: &[&str] = &[
    "std", "core", "alloc", "rule", "on", "when", "fn", "let", "const", "global", "player", "enum",
    "if", "else", "while", "for", "in", "loop", "break", "continue", "return", "true", "false",
    "null", "mod", "use", "pub", "settings", "match", "as", "mut", "struct", "impl", "self",
    "step", "super", "crate", "type", "trait", "where", "static", "ref", "move", "unsafe",
    "extern", "dyn", "async", "await", "try", "yield", "do", "macro", "box", "final", "override",
    "priv", "virtual", "abstract", "become", "typeof", "unsized",
];

/// Check a package name: `^[a-z][a-z0-9_]{0,15}$` and not a keyword. The error says what to change.
pub fn validate_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let ok_first = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    if !ok_first || !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(format!(
            "`{name}` is not a valid package name: start with a lowercase letter, then use only a-z, 0-9 and `_`"
        ));
    }
    if name.len() > 16 {
        return Err(format!(
            "`{name}` is too long ({} characters); package names have at most 16",
            name.len()
        ));
    }
    if RESERVED.contains(&name) {
        return Err(format!(
            "`{name}` is a reserved word and cannot be a package name"
        ));
    }
    Ok(())
}

/// The closest of `known` to `word` (edit distance at most 2), if any.
pub(crate) fn nearest<'a>(word: &str, known: &[&'a str]) -> Option<&'a str> {
    let best = known.iter().map(|k| (edit_distance(word, k), *k)).min()?;
    (best.0 <= 2 && best.0 < word.chars().count()).then_some(best.1)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push(
                (prev[j] + usize::from(ca != *cb))
                    .min(prev[j + 1] + 1)
                    .min(cur[j] + 1),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}

fn unknown_key(key: &str, pos: Pos, known: &[&str], place: &str) -> ManifestError {
    let help = match nearest(key, known) {
        Some(k) => format!("did you mean `{k}`?"),
        None => format!(
            "valid keys here: {}",
            known
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    err(pos, format!("unknown key `{key}` in {place}"), Some(help))
}

fn string<'a>(v: &'a (Value, Pos), what: &str) -> Result<(&'a str, Pos), ManifestError> {
    match &v.0 {
        Value::Str(s) => Ok((s, v.1)),
        other => Err(err(
            v.1,
            format!("{what} must be a string, not {}", other.kind()),
            None,
        )),
    }
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let root = toml::parse(text)?;
        for (k, (_, pos)) in &root {
            if k != "package" && k != "dependencies" {
                return Err(unknown_key(
                    k,
                    *pos,
                    &["package", "dependencies"],
                    "the manifest",
                ));
            }
        }
        let Some((pkg, ppos)) = root.get("package") else {
            return Err(err(
                Pos { line: 1, col: 1 },
                "missing `[package]` table",
                Some("add `[package]` with `name = \"...\"`".into()),
            ));
        };
        let Value::Table(pkg) = pkg else {
            return Err(err(
                *ppos,
                "`package` must be a table",
                Some("write `[package]`".into()),
            ));
        };
        let m = Self::package(pkg, *ppos)?;
        let dependencies = match root.get("dependencies") {
            None => Vec::new(),
            Some((Value::Table(t), _)) => Self::dependencies(t, &m.name)?,
            Some((_, pos)) => {
                return Err(err(
                    *pos,
                    "`dependencies` must be a table",
                    Some("write `[dependencies]`".into()),
                ));
            }
        };
        Ok(Manifest { dependencies, ..m })
    }

    fn package(t: &Table, tpos: Pos) -> Result<Manifest, ManifestError> {
        const KEYS: &[&str] = &["name", "version", "overrust", "entry"];
        for (k, (_, pos)) in t {
            if !KEYS.contains(&k.as_str()) {
                return Err(unknown_key(k, *pos, KEYS, "`[package]`"));
            }
        }
        let name_v = t.get("name").ok_or_else(|| {
            err(
                tpos,
                "`[package]` has no `name`",
                Some("add `name = \"mypack\"`".into()),
            )
        })?;
        let (name, npos) = string(name_v, "`name`")?;
        validate_name(name).map_err(|m| err(npos, m, None))?;
        let version = match t.get("version") {
            Some(v) => {
                let (s, p) = string(v, "`version`")?;
                Some(Version::parse(s).map_err(|m| err(p, m, None))?)
            }
            None => None,
        };
        let overrust = match t.get("overrust") {
            Some(v) => {
                let (s, p) = string(v, "`overrust`")?;
                Some(Req::parse(s).map_err(|m| err(p, m, None))?)
            }
            None => None,
        };
        let entry = match t.get("entry") {
            Some(v) => {
                let (s, p) = string(v, "`entry`")?;
                check_entry(s).map_err(|m| err(p, m, None))?;
                Some(s.to_string())
            }
            None => None,
        };
        Ok(Manifest {
            name: name.to_string(),
            version,
            overrust,
            entry,
            dependencies: Vec::new(),
        })
    }

    fn dependencies(t: &Table, own: &str) -> Result<Vec<Dependency>, ManifestError> {
        let mut out = Vec::new();
        for (name, (value, pos)) in t {
            validate_name(name).map_err(|m| err(*pos, m, None))?;
            if name == own {
                return Err(err(*pos, format!("`{name}` cannot depend on itself"), None));
            }
            let Value::Table(spec) = value else {
                let help = format!(
                    "write `{name} = {{ path = \"../{name}\" }}` or `{name} = {{ git = \"https://...\", version = \"1.0\" }}`"
                );
                return Err(err(
                    *pos,
                    format!("dependency `{name}` must be a table, not {}", value.kind()),
                    Some(help),
                ));
            };
            out.push(Dependency {
                name: name.clone(),
                spec: Self::spec(name, spec, *pos)?,
                pos: *pos,
            });
        }
        Ok(out)
    }

    fn spec(name: &str, t: &Table, dpos: Pos) -> Result<Spec, ManifestError> {
        const KEYS: &[&str] = &["path", "git", "version", "tag", "rev"];
        for (k, (_, pos)) in t {
            if !KEYS.contains(&k.as_str()) {
                return Err(unknown_key(k, *pos, KEYS, &format!("dependency `{name}`")));
            }
        }
        let text = |k: &str| t.get(k).map(|v| string(v, &format!("`{k}`"))).transpose();
        if let Some((p, pos)) = text("path")? {
            if let Some((_, other)) = t.iter().find(|(k, _)| *k != "path").map(|(k, v)| (k, v.1)) {
                return Err(err(
                    other,
                    "a `path` dependency takes no other keys",
                    Some(format!("use `{name} = {{ path = \"{p}\" }}`")),
                ));
            }
            if p.is_empty() {
                return Err(err(pos, "`path` is empty", None));
            }
            // `\\server\share`, `//server/share`, `\\?\` and `\\.\` reach the network or
            // devices: on Windows, merely reading one sends the user's credentials.
            let b = p.as_bytes();
            if b.len() >= 2 && matches!(b[0], b'/' | b'\\') && matches!(b[1], b'/' | b'\\') {
                return Err(err(
                    pos,
                    "`path` is a network or device path",
                    Some(
                        "copy the package into or next to the project and use a relative path"
                            .into(),
                    ),
                ));
            }
            return Ok(Spec::Path(p.to_string()));
        }
        let Some((u, upos)) = text("git")? else {
            return Err(err(
                dpos,
                format!("dependency `{name}` needs `path` or `git`"),
                None,
            ));
        };
        // `file://` is refused where Git is run (`Cache::allow_file_urls`), so
        // tests can serve repositories from folders.
        url::check(u, true).map_err(|m| err(upos, m, None))?;
        let wants: Vec<&str> = ["version", "tag", "rev"]
            .into_iter()
            .filter(|k| t.contains_key(*k))
            .collect();
        let [which] = wants[..] else {
            let msg = if wants.is_empty() {
                format!("dependency `{name}` has `git` but no `version`, `tag` or `rev`")
            } else {
                format!("dependency `{name}` has more than one of `version`, `tag` and `rev`")
            };
            return Err(err(
                dpos,
                msg,
                Some("use exactly one, for example `version = \"1.0\"`".into()),
            ));
        };
        let (s, p) = text(which)?.expect("key is present");
        let want = match which {
            "version" => GitWant::Version(Req::parse(s).map_err(|m| err(p, m, None))?),
            "tag" => {
                let ok = !s.is_empty()
                    && !s.starts_with(['-', '/'])
                    && !s.contains("..")
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._-/+".contains(c));
                if !ok {
                    return Err(err(p, format!("`{s}` is not a usable tag name"), None));
                }
                GitWant::Tag(s.to_string())
            }
            _ => {
                if !(7..=40).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(err(
                        p,
                        "`rev` must be 7 to 40 hexadecimal characters",
                        Some("use the commit hash, like `3f2a9c1`".into()),
                    ));
                }
                GitWant::Rev(s.to_ascii_lowercase())
            }
        };
        Ok(Spec::Git {
            url: u.to_string(),
            want,
        })
    }

    /// Error unless `compiler` is at least the version the package asks for.
    pub fn check_compiler(&self, compiler: &Version) -> Result<(), String> {
        match &self.overrust {
            Some(req) if *compiler < req.minimum() => Err(format!(
                "package `{}` needs OverRust {} or newer, but this is OverRust {compiler}; update OverRust",
                self.name,
                req.minimum()
            )),
            _ => Ok(()),
        }
    }
}

fn check_entry(s: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("`entry` {why}: `{s}`"));
    if s.contains(['\\', '\0', ':']) || s.starts_with('/') {
        return bad("must be a relative path with `/` separators");
    }
    if s.split('/').any(|c| c.is_empty() || c == "." || c == "..") {
        return bad("must stay inside the package");
    }
    if !s.ends_with(".ovr") {
        return bad("must end in `.ovr`");
    }
    Ok(())
}

/// A starter manifest. The name must already pass [`validate_name`].
/// `overrust` asks for the release of OverRust that wrote it.
pub fn new_manifest(name: &str, lib: bool) -> String {
    let entry = if lib { "lib.ovr" } else { "main.ovr" };
    format!(
        "[package]\nname = {}\nversion = \"0.1.0\"\noverrust = \"{}\"\nentry = \"{entry}\"\n\n[dependencies]\n",
        toml::quote(name),
        release_req(env!("CARGO_PKG_VERSION"))
    )
}

/// The `X.Y` of a Cargo version, for `overrust = "X.Y"`: `1.0.0-rc.4`
/// gives `1.0` (a pre-release counts as its release), `0.9.2` gives `0.9`.
fn release_req(cargo: &str) -> String {
    let core = cargo.split(['-', '+']).next().unwrap_or(cargo);
    let mut parts = core.split('.');
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) => format!("{major}.{minor}"),
        _ => core.to_string(),
    }
}

// ---- text editing that keeps the user's comments and layout ----

struct Doc<'a> {
    lines: Vec<&'a str>,
    nl: &'static str,
    trailing_nl: bool,
}

impl<'a> Doc<'a> {
    fn new(text: &'a str) -> Self {
        Doc {
            lines: text.lines().collect(),
            nl: if text.contains("\r\n") { "\r\n" } else { "\n" },
            trailing_nl: text.ends_with('\n') || text.is_empty(),
        }
    }
    /// The `[dependencies]` header line index and the end of its section (exclusive).
    fn section(&self) -> Option<(usize, usize)> {
        let start = self
            .lines
            .iter()
            .position(|l| strip_comment(l) == "[dependencies]")?;
        let end = self.lines[start + 1..]
            .iter()
            .position(|l| l.trim_start().starts_with('['))
            .map_or(self.lines.len(), |i| start + 1 + i);
        Some((start, end))
    }
    fn render(&self, lines: &[String]) -> String {
        let mut s = lines.join(self.nl);
        if self.trailing_nl && !lines.is_empty() {
            s.push_str(self.nl);
        }
        s
    }
}

fn strip_comment(line: &str) -> &str {
    line.split('#').next().unwrap_or("").trim()
}

fn line_key(line: &str) -> Option<String> {
    let (k, _) = line.split_once('=')?;
    let k = k.trim();
    Some(k.trim_matches(['"', '\'']).to_string())
}

fn validated(text: String) -> Result<String, String> {
    Manifest::parse(&text).map_err(|e| format!("the edit would leave an invalid manifest: {e}"))?;
    Ok(text)
}

/// Set `name = <spec_inline_toml>` in `[dependencies]`: replace that key's line, or append it
/// (creating the table if needed). Everything else is kept as written.
pub fn add_dependency(text: &str, name: &str, spec_inline_toml: &str) -> Result<String, String> {
    validate_name(name)?;
    let doc = Doc::new(text);
    let new_line = format!("{name} = {spec_inline_toml}");
    let mut lines: Vec<String> = doc.lines.iter().map(|l| l.to_string()).collect();
    match doc.section() {
        Some((start, end)) => {
            if let Some(i) = (start + 1..end)
                .find(|i| line_key(strip_comment(doc.lines[*i])).as_deref() == Some(name))
            {
                lines[i] = new_line;
            } else {
                let mut at = end;
                while at > start + 1 && lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                lines.insert(at, new_line);
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[dependencies]".into());
            lines.push(new_line);
        }
    }
    let mut out = Doc {
        trailing_nl: true,
        ..doc
    }
    .render(&lines);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    validated(out)
}

/// Remove the dependency's line from `[dependencies]`.
pub fn remove_dependency(text: &str, name: &str) -> Result<String, String> {
    let doc = Doc::new(text);
    let found = doc.section().and_then(|(s, e)| {
        (s + 1..e).find(|i| line_key(strip_comment(doc.lines[*i])).as_deref() == Some(name))
    });
    let Some(i) = found else {
        return Err(format!(
            "there is no dependency named `{name}` in overrust.toml"
        ));
    };
    let lines: Vec<String> = doc
        .lines
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .map(|(_, l)| l.to_string())
        .collect();
    Ok(doc.render(&lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = r#"
[package]
name = "koth"        # the mode
version = "0.1.0"
overrust = "0.7"
entry = "src/main.ovr"

[dependencies]
zones = { path = "../zones" }
kit = { git = "https://github.com/x/y", version = "1.2" }
fx = { git = "https://github.com/x/z", rev = "3F2a9c1" }
t = { git = "https://github.com/x/t", tag = "v2.0.1" }
"#;

    fn fail(text: &str) -> ManifestError {
        Manifest::parse(text).expect_err(text)
    }

    #[test]
    fn parses_a_full_manifest() {
        let m = Manifest::parse(FULL).unwrap();
        assert_eq!(m.name, "koth");
        assert_eq!(m.version, Some(Version::new(0, 1, 0)));
        assert_eq!(m.entry.as_deref(), Some("src/main.ovr"));
        let names: Vec<_> = m.dependencies.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["fx", "kit", "t", "zones"]);
        assert_eq!(
            m.dependencies[0].spec,
            Spec::Git {
                url: "https://github.com/x/z".into(),
                want: GitWant::Rev("3f2a9c1".into())
            }
        );
        assert_eq!(m.dependencies[3].spec, Spec::Path("../zones".into()));
        assert_eq!(m.dependencies[3].pos, Pos { line: 9, col: 1 });
        assert!(matches!(
            &m.dependencies[1].spec,
            Spec::Git {
                want: GitWant::Version(_),
                ..
            }
        ));
    }

    #[test]
    fn the_starter_manifest_asks_for_this_release() {
        assert_eq!(release_req("1.0.0-rc.4"), "1.0");
        assert_eq!(release_req("0.9.2"), "0.9");
        assert_eq!(release_req("2.13.0+build"), "2.13");
        let text = new_manifest("koth", false);
        let m = Manifest::parse(&text).unwrap();
        assert_eq!(m.name, "koth");
        assert_eq!(m.entry.as_deref(), Some("main.ovr"));
        let want = release_req(env!("CARGO_PKG_VERSION"));
        assert!(text.contains(&format!("overrust = \"{want}\"\n")), "{text}");
        // The compiler that wrote it accepts it.
        let core = env!("CARGO_PKG_VERSION").split(['-', '+']).next().unwrap();
        assert!(m.check_compiler(&Version::parse(core).unwrap()).is_ok());
        let lib = Manifest::parse(&new_manifest("kit", true)).unwrap();
        assert_eq!(lib.entry.as_deref(), Some("lib.ovr"));
    }

    #[test]
    fn minimal_manifest_and_compiler_check() {
        let m = Manifest::parse("[package]\nname = \"a\"\n").unwrap();
        assert!(m.dependencies.is_empty() && m.version.is_none());
        let m = Manifest::parse("[package]\nname = \"a\"\noverrust = \"0.7.1\"\n").unwrap();
        assert!(m.check_compiler(&Version::new(0, 7, 1)).is_ok());
        assert!(m.check_compiler(&Version::new(0, 8, 0)).is_ok());
        assert!(
            m.check_compiler(&Version::new(0, 7, 0))
                .unwrap_err()
                .contains("needs OverRust 0.7.1")
        );
    }

    #[test]
    fn suggests_the_nearest_key() {
        let e = fail("[package]\nname = \"a\"\nversoin = \"1.0.0\"\n");
        assert_eq!((e.line, e.col), (3, 1));
        assert_eq!(e.help.as_deref(), Some("did you mean `version`?"));
        let e = fail(
            "[package]\nname = \"a\"\n[dependencies]\nk = { git = \"https://h/x\", vresion = \"1\" }\n",
        );
        assert_eq!((e.line, e.col), (4, 28));
        assert!(e.help.unwrap().contains("`version`"));
        let e = fail("[pakage]\nname = \"a\"\n");
        assert_eq!(e.help.as_deref(), Some("did you mean `package`?"));
        let e = fail("[package]\nname = \"a\"\nzzzzzz = 1\n");
        assert!(e.help.unwrap().contains("valid keys"));
    }

    #[test]
    fn rejects_bad_names() {
        for bad in [
            "Koth",
            "1a",
            "a-b",
            "",
            "abcdefghijklmnopq",
            "std",
            "self",
            "super",
            "crate",
            "use",
            "pub",
            "fn",
            "rule",
            "global",
            "player",
        ] {
            assert!(validate_name(bad).is_err(), "{bad}");
        }
        assert!(validate_name("abcdefghijklmnop").is_ok() && validate_name("a_1").is_ok());
        let e = fail("[package]\nname = \"Bad\"\n");
        assert_eq!((e.line, e.col), (2, 1));
        let e = fail("[package]\nname = \"a\"\n[dependencies]\nStd = { path = \"x\" }\n");
        assert_eq!(e.line, 4);
    }

    #[test]
    fn rejects_bad_dependencies() {
        let base = "[package]\nname = \"a\"\n[dependencies]\n";
        for (dep, needle) in [
            ("k = \"../k\"", "must be a table"),
            ("k = { }", "needs `path` or `git`"),
            (
                "k = { path = \"x\", version = \"1\" }",
                "takes no other keys",
            ),
            ("k = { git = \"https://h/x\" }", "no `version`"),
            (
                "k = { git = \"https://h/x\", tag = \"v1\", rev = \"abcdef1\" }",
                "more than one",
            ),
            (
                "k = { git = \"http://h/x\", version = \"1\" }",
                "plain http",
            ),
            ("k = { git = \"https://h/x\", rev = \"abc\" }", "7 to 40"),
            (
                "k = { git = \"https://h/x\", rev = \"zzzzzzzz\" }",
                "7 to 40",
            ),
            ("k = { git = \"https://h/x\", tag = \"-x\" }", "usable tag"),
            ("k = { git = \"https://h/x\", version = \">=1\" }", "only"),
            ("a = { path = \"x\" }", "itself"),
            ("k = { path = 3 }", "must be a string"),
        ] {
            let e = fail(&format!("{base}{dep}\n"));
            assert!(e.to_string().contains(needle), "{dep}: {e}");
        }
    }

    #[test]
    fn rejects_bad_entry_and_structure() {
        for bad in [
            "../x.ovr",
            "/x.ovr",
            "a\\\\b.ovr",
            "x.txt",
            "a//b.ovr",
            "C:x.ovr",
        ] {
            let e = Manifest::parse(&format!("[package]\nname = \"a\"\nentry = \"{bad}\"\n"));
            assert!(e.is_err(), "{bad}");
        }
        assert!(fail("name = \"a\"\n").message.contains("unknown key"));
        assert!(
            fail("[dependencies]\n")
                .message
                .contains("missing `[package]`")
        );
        assert!(fail("[package]\n").message.contains("no `name`"));
        assert!(
            fail("[package]\nname = \"a\"\nversion = \"1.0.0-rc1\"\n")
                .message
                .contains("pre-release")
        );
        assert_eq!(fail("[package]\nname = 'a\n").line, 2);
    }

    #[test]
    fn new_manifest_parses() {
        for lib in [false, true] {
            let m = Manifest::parse(&new_manifest("zones", lib)).unwrap();
            assert_eq!(
                m.entry.as_deref(),
                Some(if lib { "lib.ovr" } else { "main.ovr" })
            );
        }
    }

    #[test]
    fn add_appends_replaces_and_creates() {
        let text = "# mine\n[package]\nname = \"a\"\n\n[dependencies]\n# first\nx = { path = \"../x\" } # keep\n\n[other]\n";
        // [other] is not valid for Manifest::parse, so use a manifest without it for validated edits
        let text = text.replace("\n[other]\n", "");
        let out = add_dependency(&text, "y", "{ path = \"../y\" }").unwrap();
        assert_eq!(
            out,
            "# mine\n[package]\nname = \"a\"\n\n[dependencies]\n# first\nx = { path = \"../x\" } # keep\ny = { path = \"../y\" }\n"
        );
        let out2 = add_dependency(&out, "x", "{ path = \"../xx\" }").unwrap();
        assert!(out2.contains("x = { path = \"../xx\" }\ny = "));
        assert!(!out2.contains("keep"));
        let out3 = add_dependency("[package]\nname = \"a\"\n", "y", "{ path = \"../y\" }").unwrap();
        assert_eq!(
            out3,
            "[package]\nname = \"a\"\n\n[dependencies]\ny = { path = \"../y\" }\n"
        );
        let crlf =
            add_dependency("[package]\r\nname = \"a\"\r\n", "y", "{ path = \"y\" }").unwrap();
        assert!(crlf.contains("\r\ny = ") && !crlf.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn add_validates_and_remove_works() {
        let base = "[package]\nname = \"a\"\n";
        assert!(add_dependency(base, "Bad", "{ path = \"x\" }").is_err());
        assert!(
            add_dependency(base, "y", "{ pth = \"x\" }")
                .unwrap_err()
                .contains("did you mean `path`")
        );
        let with = add_dependency(base, "y", "{ path = \"../y\" }").unwrap();
        let back = remove_dependency(&with, "y").unwrap();
        assert!(!back.contains("y ="));
        assert!(Manifest::parse(&back).unwrap().dependencies.is_empty());
        assert!(
            remove_dependency(&back, "y")
                .unwrap_err()
                .contains("no dependency named `y`")
        );
        assert!(remove_dependency("[package]\nname = \"a\"\n", "y").is_err());
    }
}
