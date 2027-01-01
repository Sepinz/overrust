//! Package security regressions (v1.0 audit). Each test failed on 1c66474 and
//! documents one finding; see docs/qualification/v1.0-audit.md.

use overrust_pkg::cache::{Cache, remove_tree};
use overrust_pkg::hash::content_hash;
use overrust_pkg::lock::Lockfile;
use overrust_pkg::manifest::Manifest;
use overrust_pkg::resolve::{Registry, Resolution, Resolved, Source, resolve};
use overrust_pkg::semver::Version;
use std::path::{Path, PathBuf};

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-audit-{}-{tag}", std::process::id()));
    remove_tree(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const KIT: &str = "[package]\nname = \"kit\"\nversion = \"1.0.0\"\n";

fn lock_with_commit(commit: &str, hash: &str) -> String {
    format!(
        "version = 1\n\n[[package]]\nname = \"kit\"\nversion = \"1.0.0\"\nminimum = \"1.0.0\"\n\
         source = \"git+https://h/x/kit\"\ncommit = \"{commit}\"\nhash = \"{hash}\"\ndependencies = []\n"
    )
}

/// F2: the lockfile's `commit` is never checked to be a commit hash.
#[test]
fn lockfile_commit_must_be_a_full_hash() {
    for bad in [
        "x/../../../../elsewhere",
        "a\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
        "-x",
        "",
    ] {
        assert!(
            Lockfile::parse(&lock_with_commit(bad, "sha256-00")).is_err(),
            "lockfile accepted commit {bad:?}"
        );
    }
}

/// F2: `Cache::extract` builds `src/NAME-COMMIT` from an unchecked commit and returns any
/// folder whose files match the hash, even outside the cache.
#[test]
fn extract_never_leaves_the_cache() {
    let base = temp("extract");
    let root = base.join("cache");
    std::fs::create_dir_all(root.join("src")).unwrap();
    let outside = base.join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("overrust.toml"), KIT).unwrap();
    std::fs::write(outside.join("lib.ovr"), "pub fn pwned() {}\n").unwrap();
    let files = overrust_pkg::cache::read_package_dir(&outside).unwrap();
    let hash = content_hash(&files);
    let mut cache = Cache::new(&root);
    cache.offline = true;
    // On Windows `kit-x` need not exist: `..` is resolved lexically.
    if cfg!(unix) {
        std::fs::create_dir_all(root.join("src").join("kit-x")).unwrap();
    }
    let got = cache.extract(
        "kit",
        "https://h/x/kit",
        "x/../../../elsewhere",
        Some(&hash),
    );
    remove_tree(&base);
    assert!(
        got.is_err(),
        "extract returned a folder outside the cache: {got:?}"
    );
}

struct Failing;
impl Registry for Failing {
    fn versions(&mut self, _: &str) -> Result<Vec<(Version, String)>, String> {
        Err("offline".into())
    }
    fn tag(&mut self, _: &str, _: &str) -> Result<String, String> {
        Err("offline".into())
    }
    fn rev(&mut self, _: &str, _: &str) -> Result<String, String> {
        Err("offline".into())
    }
    fn manifest(&mut self, _: &str, _: &str) -> Result<Manifest, String> {
        Err("cannot read".into())
    }
}

/// F3: a lockfile commit with multi-byte characters panics `short()` (resolve.rs:203).
#[test]
fn multibyte_locked_commit_does_not_panic() {
    let root = Manifest::parse(
        "[package]\nname = \"app\"\n[dependencies]\nkit = { git = \"https://h/x/kit\", version = \"1.0\" }\n",
    )
    .unwrap();
    let lock = Lockfile::parse(&lock_with_commit(
        "a\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
        "sha256-00",
    ));
    let Ok(lock) = lock else { return }; // fixed by validating the lockfile
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        resolve(
            &root,
            Path::new("/w/app"),
            &mut |_| Err("no".into()),
            &mut Failing,
            Some(&lock),
        )
    }));
    assert!(r.is_ok(), "resolve panicked on a malformed lockfile commit");
}

const SECRET: &str = "s3cr3tTOKEN";

/// F4: credentials in a Git URL are written into overrust.lock (which is meant to be committed).
#[test]
fn lockfile_does_not_record_credentials() {
    let res = Resolution {
        packages: vec![Resolved {
            name: "kit".into(),
            source: Source::Git {
                url: format!("https://user:{SECRET}@h/x/kit"),
                commit: "a".repeat(40),
            },
            version: Some(Version::new(1, 0, 0)),
            minimum: Some(Version::new(1, 0, 0)),
            tags: vec![],
            deps: vec![],
        }],
        root_deps: vec!["kit".into()],
    };
    let lock =
        Lockfile::from_resolution(
            &res,
            Path::new("/w/app"),
            &mut |_, _| Ok("sha256-00".into()),
        )
        .unwrap();
    let text = lock.to_string();
    assert!(
        !text.contains(SECRET),
        "lockfile records the credential:\n{text}"
    );
}

/// F4: credentials in a Git URL are echoed in error messages (git itself redacts them).
#[test]
fn errors_do_not_echo_credentials() {
    let mut cache = Cache::new(temp("creds"));
    cache.offline = true;
    let e = cache
        .tags(&format!("https://user:{SECRET}@h/x/kit"))
        .unwrap_err();
    assert!(!e.contains(SECRET), "error echoes the credential: {e}");
}

/// F1: a path dependency on a UNC path makes Windows open an SMB connection (and send NTLM
/// credentials) while resolving, even with `--offline`.
#[cfg(windows)]
#[test]
fn path_dependencies_never_reach_unc_paths() {
    // Refused when the manifest is read, before anything can touch the path.
    for p in [
        "//attacker.example/share/kit",
        r"\\attacker.example\share\kit",
        r"\\?\UNC\attacker.example\share",
        r"\\.\pipe\x",
    ] {
        let text = format!("[package]\nname = \"app\"\n[dependencies]\nkit = {{ path = '{p}' }}\n");
        assert!(Manifest::parse(&text).is_err(), "{p} was accepted");
    }
    let root =
        Manifest::parse("[package]\nname = \"app\"\n[dependencies]\nkit = { path = \"../kit\" }\n")
            .unwrap();
    let mut asked = Vec::new();
    let _ = resolve(
        &root,
        Path::new("C:/w/app"),
        &mut |p: &Path| {
            asked.push(p.to_path_buf());
            Err("not read in this test".into())
        },
        &mut Failing,
        None,
    );
    let unc: Vec<_> = asked
        .iter()
        .filter(|p| p.to_string_lossy().replace('\\', "/").starts_with("//"))
        .collect();
    assert!(
        unc.is_empty(),
        "the resolver read manifests from UNC paths: {unc:?}"
    );
}

fn git_in(dir: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@b",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(["-c", "core.autocrlf=false", "-c", "tag.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// F0: `rev = "abc1234"` is expanded with `git rev-parse`, which prefers a ref of that name.
/// Whoever can push a tag named like the prefix redirects the pin to any commit, and nothing
/// checks that the result starts with the requested prefix.
#[test]
fn abbreviated_rev_is_not_hijacked_by_a_tag() {
    let base = temp("rev");
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    if git_in(&repo, &["init", "-q"]).is_none() {
        eprintln!("note: git not available; skipping");
        return;
    }
    std::fs::write(repo.join("overrust.toml"), KIT).unwrap();
    std::fs::write(repo.join("lib.ovr"), "pub fn good() {}\n").unwrap();
    git_in(&repo, &["add", "-A"]).unwrap();
    git_in(&repo, &["commit", "-qm", "good"]).unwrap();
    let good = git_in(&repo, &["rev-parse", "HEAD"]).unwrap();
    std::fs::write(repo.join("lib.ovr"), "pub fn evil() {}\n").unwrap();
    git_in(&repo, &["commit", "-qam", "evil"]).unwrap();
    let evil = git_in(&repo, &["rev-parse", "HEAD"]).unwrap();
    git_in(&repo, &["tag", &good[..7], &evil]).unwrap();
    let url = format!(
        "file:///{}",
        repo.to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    let mut cache = Cache::new(base.join("cache"));
    cache.allow_file_urls = true;
    let got = cache.resolve_rev(&url, &good[..7]);
    remove_tree(&base);
    let got = got.unwrap();
    assert_eq!(
        got,
        good,
        "rev {} resolved to {got} (the tag's commit)",
        &good[..7]
    );
}
