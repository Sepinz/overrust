use super::*;
use crate::hash::content_hash;
use crate::testutil::TempDir;
use std::fs;
use std::path::PathBuf;

fn have_git() -> bool {
    let ok = Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("note: git is not on PATH; skipping a git fixture test");
    }
    ok
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn file_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

struct Fixture {
    _tmp: TempDir,
    url: String,
    cache_root: PathBuf,
    c100: String,
    c110: String,
    symlink: String,
    submodule: String,
}

const MANIFEST: &str = "[package]\nname = \"kit\"\nversion = \"1.0.0\"\n";

fn commit_all(repo: &Path, msg: &str) -> String {
    git_in(repo, &["-c", "core.autocrlf=false", "add", "-A"]);
    git_in(
        repo,
        &["-c", "core.autocrlf=false", "commit", "-q", "-m", msg],
    );
    git_in(repo, &["rev-parse", "HEAD"])
}

fn fixture() -> Option<Fixture> {
    if !have_git() {
        return None;
    }
    let tmp = TempDir::new("fixture");
    let repo = tmp.0.join("repo");
    fs::create_dir_all(repo.join("sub")).unwrap();
    git_in(&repo, &["init", "-q"]);
    fs::write(repo.join("overrust.toml"), MANIFEST).unwrap();
    fs::write(repo.join("main.ovr"), b"rule \"a\" {\r\n}\r\n").unwrap();
    fs::write(repo.join("README.md"), "not a package file\n").unwrap();
    fs::write(repo.join("sub").join("util.ovr"), b"// util\n").unwrap();
    let c100 = commit_all(&repo, "one");
    git_in(&repo, &["tag", "v1.0.0"]);
    fs::write(repo.join("sub").join("util.ovr"), b"// util 2\r\n").unwrap();
    commit_all(&repo, "two");
    git_in(&repo, &["tag", "-a", "-m", "annotated", "v1.1.0"]);
    let c110 = git_in(&repo, &["rev-parse", "v1.1.0^{commit}"]);
    // a symlink entry and a gitlink entry, made without touching the file system
    let blob = {
        let mut child = Command::new("git")
            .args(["hash-object", "-w", "--stdin"])
            .current_dir(&repo)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"main.ovr").unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout)
            .unwrap()
            .trim()
            .to_string()
    };
    git_in(
        &repo,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("120000,{blob},link"),
        ],
    );
    git_in(&repo, &["commit", "-q", "-m", "symlink"]);
    git_in(&repo, &["tag", "v2.0.0"]);
    let symlink = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["rm", "-q", "--cached", "link"]);
    git_in(
        &repo,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{c100},vendor"),
        ],
    );
    git_in(&repo, &["commit", "-q", "-m", "submodule"]);
    git_in(&repo, &["tag", "v3.0.0"]);
    let submodule = git_in(&repo, &["rev-parse", "HEAD"]);
    // what a Windows user has configured; must not affect anything we read
    git_in(&repo, &["config", "core.autocrlf", "true"]);
    let url = file_url(&repo);
    let cache_root = tmp.0.join("cache");
    Some(Fixture {
        _tmp: tmp,
        url,
        cache_root,
        c100,
        c110,
        symlink,
        submodule,
    })
}

fn cache(f: &Fixture) -> Cache {
    Cache {
        allow_file_urls: true,
        ..Cache::new(&f.cache_root)
    }
}

#[test]
fn lists_versions_peeling_annotated_tags() {
    let Some(f) = fixture() else { return };
    let c = cache(&f);
    let v = GitRegistry(&c).versions(&f.url).unwrap();
    let got: Vec<(String, String)> = v.iter().map(|(v, c)| (v.to_string(), c.clone())).collect();
    assert_eq!(got[0], ("1.0.0".to_string(), f.c100.clone()));
    assert_eq!(
        got[1],
        ("1.1.0".to_string(), f.c110.clone()),
        "annotated tag resolves to the commit"
    );
    assert_eq!(got.len(), 4);
    assert_eq!(GitRegistry(&c).tag(&f.url, "v1.0.0").unwrap(), f.c100);
    assert!(
        GitRegistry(&c)
            .tag(&f.url, "v9.9.9")
            .unwrap_err()
            .contains("no tag `v9.9.9`")
    );
    assert_eq!(GitRegistry(&c).rev(&f.url, &f.c100[..8]).unwrap(), f.c100);
    assert!(GitRegistry(&c).rev(&f.url, "deadbeef").is_err());
}

#[test]
fn files_are_exactly_what_was_committed() {
    let Some(f) = fixture() else { return };
    let c = cache(&f);
    let files = c.files(&f.url, &f.c110).unwrap();
    let names: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(names, ["main.ovr", "overrust.toml", "sub/util.ovr"]);
    assert_eq!(
        files[0].1, b"rule \"a\" {\r\n}\r\n",
        "CRLF is preserved despite core.autocrlf=true"
    );
    assert_eq!(files[2].1, b"// util 2\r\n");
    let h = content_hash(&files);
    assert_eq!(c.package_hash(&f.url, &f.c110).unwrap(), h);
    assert_ne!(c.package_hash(&f.url, &f.c100).unwrap(), h);
    let m = c.manifest(&f.url, &f.c110).unwrap();
    assert_eq!(
        (m.name.as_str(), m.version),
        ("kit", Some(Version::new(1, 0, 0)))
    );
}

#[test]
fn symlinks_and_submodules_are_refused() {
    let Some(f) = fixture() else { return };
    let c = cache(&f);
    assert!(
        c.files(&f.url, &f.symlink)
            .unwrap_err()
            .contains("symbolic link (`link`)")
    );
    assert!(
        c.files(&f.url, &f.submodule)
            .unwrap_err()
            .contains("submodule (`vendor`)")
    );
    assert!(
        c.extract("kit", &f.url, &f.symlink, None)
            .unwrap_err()
            .contains("package `kit`")
    );
}

#[test]
fn extract_is_atomic_verified_and_idempotent() {
    let Some(f) = fixture() else { return };
    let c = cache(&f);
    let hash = c.package_hash(&f.url, &f.c110).unwrap();
    let dir = c.extract("kit", &f.url, &f.c110, Some(&hash)).unwrap();
    assert_eq!(dir, c.src_dir("kit", &f.c110));
    assert_eq!(
        fs::read(dir.join("sub").join("util.ovr")).unwrap(),
        b"// util 2\r\n"
    );
    assert!(!dir.join("README.md").exists());
    assert!(
        fs::metadata(dir.join("main.ovr"))
            .unwrap()
            .permissions()
            .readonly()
    );
    assert_eq!(c.extract("kit", &f.url, &f.c110, Some(&hash)).unwrap(), dir);
    let leftovers = fs::read_dir(c.root.join("src"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".tmp"))
        .count();
    assert_eq!(leftovers, 0);
    // a wrong hash on a fresh extraction says what to do
    let e = c
        .extract("kit", &f.url, &f.c100, Some("sha256-00"))
        .unwrap_err();
    assert!(
        e.contains("tag may have been moved") && e.contains("overrust update kit"),
        "{e}"
    );
    assert!(!c.src_dir("kit", &f.c100).exists());
    // editing the cache is detected
    let mut perm = fs::metadata(dir.join("main.ovr")).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    fs::set_permissions(dir.join("main.ovr"), perm).unwrap();
    fs::write(dir.join("main.ovr"), "edited").unwrap();
    assert!(
        c.extract("kit", &f.url, &f.c110, Some(&hash))
            .unwrap_err()
            .contains("edited or damaged")
    );
    assert!(c.extract("../x", &f.url, &f.c110, None).is_err());
}

#[test]
fn offline_uses_the_cache_and_names_what_is_missing() {
    let Some(f) = fixture() else { return };
    let offline = Cache {
        offline: true,
        ..cache(&f)
    };
    let e = GitRegistry(&offline).versions(&f.url).unwrap_err();
    assert!(e.contains("offline mode") && e.contains(&f.url), "{e}");
    assert!(
        offline
            .extract("kit", &f.url, &f.c110, None)
            .unwrap_err()
            .contains("package `kit`: offline mode")
    );
    cache(&f).files(&f.url, &f.c110).unwrap();
    assert!(
        offline.files(&f.url, &f.c110).is_ok(),
        "cached commits need no network"
    );
    assert!(offline.extract("kit", &f.url, &f.c110, None).is_ok());
    assert!(
        offline.files(&f.url, &f.c100).is_err(),
        "another commit is not cached"
    );
}

#[test]
fn policy_and_errors() {
    let c = Cache::new(std::env::temp_dir().join("overrust-pkg-unused"));
    for bad in [
        "file:///tmp/x",
        "http://h/x",
        "--upload-pack=x",
        "ext::sh -c id",
    ] {
        assert!(GitRegistry(&c).versions(bad).is_err(), "{bad}");
    }
    assert!(
        c.files("https://h/x", "not-a-commit")
            .unwrap_err()
            .contains("40-digit")
    );
    let missing = Cache {
        git: PathBuf::from("overrust-no-such-git-binary"),
        ..c
    };
    let e = GitRegistry(&missing).versions("https://h/x").unwrap_err();
    assert_eq!(
        e,
        "git was not found: install Git (https://git-scm.com) or use a path dependency"
    );
}

#[test]
fn path_checks() {
    for ok in ["a.ovr", "a/b/c.ovr", "a b.ovr"] {
        assert!(check_path(ok).is_ok(), "{ok}");
    }
    for bad in [
        "", "/a", "../a", "a/../b", "a\\b", "a//b", "./a", "a/.", "a\0b",
    ] {
        assert!(check_path(bad).is_err(), "{bad:?}");
    }
}
