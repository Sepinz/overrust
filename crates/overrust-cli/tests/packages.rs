//! The package commands as a user runs them: the built binary, in a
//! scratch folder, with Git repositories served from local folders. Skips
//! (with a note) when `git` is not installed.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let root = std::env::temp_dir().join(format!("overrust-pkg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Sandbox { root }
    }

    /// `overrust ARGS` in `dir` (relative to the sandbox).
    fn run(&self, dir: &str, args: &[&str]) -> Output {
        Command::new(EXE)
            .args(args)
            .current_dir(self.root.join(dir))
            .env("OVERRUST_HOME", self.root.join("home"))
            .env("OVERRUST_TEST_FILE_URLS", "1")
            .output()
            .unwrap()
    }

    fn ok(&self, dir: &str, args: &[&str]) -> String {
        let o = self.run(dir, args);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(
            o.status.success(),
            "`overrust {}` failed:\n{out}\n{}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr)
        );
        out
    }

    fn fails(&self, dir: &str, args: &[&str]) -> String {
        let o = self.run(dir, args);
        assert!(
            !o.status.success(),
            "`overrust {}` succeeded",
            args.join(" ")
        );
        String::from_utf8_lossy(&o.stderr).into_owned()
    }

    fn path(&self, p: &str) -> PathBuf {
        self.root.join(p)
    }

    fn read(&self, p: &str) -> String {
        std::fs::read_to_string(self.path(p)).unwrap_or_default()
    }

    fn write(&self, p: &str, text: &str) {
        std::fs::write(self.path(p), text).unwrap();
    }

    /// A `file://` URL for a folder of the sandbox.
    fn url(&self, p: &str) -> String {
        let s = self.path(p).to_string_lossy().replace('\\', "/");
        if s.starts_with('/') {
            format!("file://{s}")
        } else {
            format!("file:///{s}")
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // The cache is read-only; make it writable to remove it.
        fn writable(p: &Path) {
            if let Ok(m) = std::fs::symlink_metadata(p) {
                let mut perm = m.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = std::fs::set_permissions(p, perm);
                if m.is_dir()
                    && let Ok(rd) = std::fs::read_dir(p)
                {
                    for e in rd.flatten() {
                        writable(&e.path());
                    }
                }
            }
        }
        writable(&self.root);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

fn have_git() -> bool {
    let ok = Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("note: git is not installed; skipping");
    }
    ok
}

/// `overrust` in a new manifest: the `X.Y` of this build.
fn this_release() -> String {
    let core = env!("CARGO_PKG_VERSION").split(['-', '+']).next().unwrap();
    let mut parts = core.split('.');
    format!("{}.{}", parts.next().unwrap(), parts.next().unwrap())
}

#[test]
fn new_writes_a_project_that_checks_tests_and_builds() {
    let s = Sandbox::new("template");
    let out = s.ok("", &["new", "koth"]);
    assert!(
        out.contains("koth/README.md") && out.contains("koth/.gitignore"),
        "{out}"
    );
    let toml = s.read("koth/overrust.toml");
    assert!(
        toml.contains(&format!("overrust = \"{}\"\n", this_release())),
        "{toml}"
    );
    let main = s.read("koth/main.ovr");
    assert!(main.contains("settings {"), "{main}");
    assert!(
        main.contains("Description: \"koth, made with OverRust.\""),
        "{main}"
    );
    assert!(s.read("koth/README.md").starts_with("# koth\n"));
    assert!(s.read("koth/.gitignore").contains("/mode.txt"));
    // No warnings either: the settings block's names are checked (W0510).
    let o = s.run("koth", &["check"]);
    assert!(o.status.success() && o.stderr.is_empty(), "{o:?}");
    s.ok("koth", &["test"]);
    s.ok("koth", &["compile", "-o", "mode.txt"]);
    let built = s.read("koth/mode.txt");
    assert!(
        built.contains("settings") && built.contains("Skirmish"),
        "{built}"
    );

    s.ok("", &["new", "kit", "--lib"]);
    assert!(s.read("kit/README.md").contains("`kit::item`"));
    assert!(s.read("kit/overrust.toml").contains("entry = \"lib.ovr\""));
    s.ok("kit", &["test"]);
    // An existing folder is refused.
    assert!(s.fails("", &["new", "koth"]).contains("already exists"));
}

/// A library `kit` with versions 1.0.0 (adds 1), 1.1.0 (adds 2) and
/// 2.0.0 (adds 3), each tagged.
fn kit(s: &Sandbox) {
    s.ok("", &["new", "kit", "--lib"]);
    let dir = s.path("kit");
    git(&dir, &["init", "-q"]);
    for (v, n) in [("1.0.0", 1), ("1.1.0", 2), ("2.0.0", 3)] {
        s.write(
            "kit/lib.ovr",
            &format!("pub global state: Number = 0;\npub fn bump() {{ state += {n}; }}\n"),
        );
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", v]);
        git(&dir, &["tag", &format!("v{v}")]);
    }
}

#[test]
fn a_mode_adds_a_library_locks_it_and_builds_offline() {
    if !have_git() {
        return;
    }
    let s = Sandbox::new("flow");
    kit(&s);
    s.ok("", &["new", "koth"]);
    let url = s.url("kit");
    // Without a version, `add` takes the newest tag as the minimum.
    assert!(s.ok("koth", &["add", &url]).contains("version 2.0.0"));
    s.ok("koth", &["remove", "kit"]);
    assert!(
        s.ok("koth", &["add", &url, "--version", "1.0"])
            .contains("added `kit`")
    );
    let lock = s.read("koth/overrust.lock");
    assert!(lock.contains("version = \"1.0.0\""), "{lock}");
    assert!(lock.contains("hash = \"sha256-"), "{lock}");
    let main = s.read("koth/main.ovr") + "rule \"Use\" { kit::bump(); }\n";
    s.write("koth/main.ovr", &main);
    let out = s.ok("koth", &["compile"]);
    assert!(out.contains("Global.kit_state += 1;"), "{out}");
    // Minimal version selection: 1.0 means 1.0.0 even though 1.1.0 exists.
    // The same manifest gives the same lockfile, byte for byte.
    std::fs::remove_file(s.path("koth/overrust.lock")).unwrap();
    s.ok("koth", &["fetch"]);
    assert_eq!(s.read("koth/overrust.lock"), lock);
    // CI: the lockfile must already match, and nothing is fetched.
    s.ok("koth", &["check", "--locked", "--offline"]);
    let tree = s.ok("koth", &["tree"]);
    assert!(
        tree.contains("kit 1.0.0") && tree.contains("1 global"),
        "{tree}"
    );
    // `update` stays within the major version.
    assert!(s.ok("koth", &["update"]).contains("kit 1.0.0 -> 1.1.0"));
    assert!(
        s.ok("koth", &["compile"])
            .contains("Global.kit_state += 2;")
    );
    assert!(s.read("koth/overrust.toml").contains("version = \"1.1.0\""));
    // `--locked` refuses a lockfile that no longer matches the manifest.
    let toml = s.read("koth/overrust.toml").replace("1.1.0", "1.0.0");
    s.write("koth/overrust.toml", &toml);
    assert!(s.fails("koth", &["check", "--locked"]).contains("--locked"));
    s.ok("koth", &["check"]);
    // `remove` takes it out, and the lockfile with it.
    s.ok("koth", &["remove", "kit"]);
    assert!(!s.path("koth/overrust.lock").exists());
    assert!(
        s.fails("koth", &["check"])
            .contains("no package named `kit`")
    );
}

#[test]
fn a_tampered_cache_or_a_moved_tag_is_refused() {
    if !have_git() {
        return;
    }
    let s = Sandbox::new("tamper");
    kit(&s);
    s.ok("", &["new", "koth"]);
    let url = s.url("kit");
    s.ok("koth", &["add", &url, "--tag", "v1.0.0"]);
    // Edit the cached copy: the content hash no longer matches the lockfile.
    let src = std::fs::read_dir(s.path("home/cache/src"))
        .unwrap()
        .flatten()
        .next()
        .unwrap()
        .path();
    let lib = src.join("lib.ovr");
    let mut perm = std::fs::metadata(&lib).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&lib, perm).unwrap();
    std::fs::write(&lib, "pub fn evil() {}").unwrap();
    assert!(s.fails("koth", &["check"]).contains("edited or damaged"));
    // Move the tag to another commit: the lockfile pins the commit, so the
    // locked build does not change.
    let mut perm = std::fs::metadata(&src).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&src, perm).unwrap();
    std::fs::remove_dir_all(&src).unwrap();
    git(&s.path("kit"), &["tag", "-f", "v1.0.0", "v1.1.0"]);
    let main = s.read("koth/main.ovr") + "rule \"Use\" { kit::bump(); }\n";
    s.write("koth/main.ovr", &main);
    assert!(
        s.ok("koth", &["compile", "--locked"])
            .contains("Global.kit_state += 1;")
    );
    // Resolving again from scratch follows the tag, and changes the lock.
    std::fs::remove_file(s.path("koth/overrust.lock")).unwrap();
    assert!(
        s.ok("koth", &["compile"])
            .contains("Global.kit_state += 2;")
    );
}

#[test]
fn path_dependencies_and_errors_name_the_manifest() {
    let s = Sandbox::new("path");
    s.ok("", &["new", "zones", "--lib"]);
    s.ok("", &["new", "koth"]);
    assert!(s.ok("koth", &["add", "../zones"]).contains("path ../zones"));
    let main = s.read("koth/main.ovr") + "rule \"Use\" { let x = zones::bounded(9, 5); }\n";
    s.write("koth/main.ovr", &main);
    s.ok("koth", &["check"]);
    // A path dependency is not hashed: editing it is the point.
    assert!(!s.read("koth/overrust.lock").contains("hash"));
    // Running from a subfolder finds the project.
    std::fs::create_dir(s.path("koth/sub")).unwrap();
    s.ok("koth/sub", &["check"]);
    // A bad manifest names its line.
    s.write(
        "koth/overrust.toml",
        "[package]\nname = \"koth\"\nversoin = \"1\"\n",
    );
    let e = s.fails("koth", &["check"]);
    assert!(e.contains("overrust.toml:3:"), "{e}");
    // Plain http and transport helpers never reach Git.
    s.write("koth/overrust.toml", "[package]\nname = \"koth\"\n");
    assert!(
        s.fails("koth", &["add", "http://example.com/a/b"])
            .contains("https")
    );
    assert!(
        s.fails("koth", &["add", "ext::sh -c x", "--name", "x"])
            .contains("ext::")
    );
}

#[test]
fn adding_a_package_keeps_the_commit_of_one_whose_tag_moved() {
    if !have_git() {
        return;
    }
    let s = Sandbox::new("moved");
    kit(&s);
    s.ok("", &["new", "two", "--lib"]);
    let two = s.path("two");
    git(&two, &["init", "-q"]);
    git(&two, &["add", "-A"]);
    git(&two, &["commit", "-qm", "1"]);
    git(&two, &["tag", "v1.0.0"]);
    s.ok("", &["new", "koth"]);
    s.ok("koth", &["add", &s.url("kit"), "--version", "1.0"]);
    let commit = |lock: &str| {
        let kit = lock.split("[[package]]").find(|p| p.contains("\"kit\""));
        kit.and_then(|p| p.lines().find(|l| l.starts_with("commit")))
            .map(str::to_string)
            .expect("kit has a commit")
    };
    let before = commit(&s.read("koth/overrust.lock"));
    git(&s.path("kit"), &["tag", "-f", "v1.0.0", "v1.1.0"]);
    s.ok("koth", &["add", &s.url("two")]);
    let lock = s.read("koth/overrust.lock");
    assert!(lock.contains("\"two\""), "{lock}");
    assert_eq!(commit(&lock), before);
    let main = s.read("koth/main.ovr") + "rule \"Use\" { kit::bump(); }\n";
    s.write("koth/main.ovr", &main);
    let out = s.ok("koth", &["compile", "--locked"]);
    assert!(out.contains("Global.kit_state += 1;"), "{out}");
}

/// `--tag beta`: the lockfile records the tag, so a build neither asks
/// upstream nor follows the tag when it moves. One from before tags were
/// recorded still does for `--locked`, and says once if the tag had moved.
#[test]
fn a_tag_that_is_no_version_is_pinned_too() {
    if !have_git() {
        return;
    }
    let s = Sandbox::new("beta");
    kit(&s);
    let dir = s.path("kit");
    git(&dir, &["tag", "beta", "v1.0.0"]);
    s.ok("", &["new", "koth"]);
    let main = s.read("koth/main.ovr") + "rule \"Use\" { kit::bump(); }\n";
    s.write("koth/main.ovr", &main);
    let url = s.url("kit");
    s.ok("koth", &["add", &url, "--tag", "beta"]);
    let lock = s.read("koth/overrust.lock");
    assert!(
        lock.contains("version = 2\n") && lock.contains("tags = [\"beta\"]"),
        "{lock}"
    );
    let old = lock
        .replace("version = 2\n", "version = 1\n")
        .replace("tags = [\"beta\"]\n", "");
    s.ok("koth", &["check", "--offline", "--locked"]);
    // The old form, with nothing moved: good for `--locked`, which leaves it.
    s.write("koth/overrust.lock", &old);
    s.ok("koth", &["check", "--locked"]);
    assert_eq!(s.read("koth/overrust.lock"), old);
    let o = s.run("koth", &["check"]);
    assert!(
        !String::from_utf8_lossy(&o.stderr).contains("is now at"),
        "{o:?}"
    );
    assert_eq!(s.read("koth/overrust.lock"), lock);

    git(&dir, &["tag", "-f", "beta", "v1.1.0"]);
    let out = s.ok("koth", &["compile"]);
    assert!(out.contains("Global.kit_state += 1;"), "{out}");
    s.ok("koth", &["check", "--offline"]);
    assert_eq!(s.read("koth/overrust.lock"), lock);
    // The old form, with the tag moved: `--locked` refuses, a build says so.
    s.write("koth/overrust.lock", &old);
    assert!(s.fails("koth", &["check", "--locked"]).contains("--locked"));
    let o = s.run("koth", &["compile"]);
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    assert!(out.contains("Global.kit_state += 2;"), "{out}{err}");
    assert!(err.contains("note: `kit` is now at commit"), "{err}");
    let o = s.run("koth", &["check"]);
    assert!(!String::from_utf8_lossy(&o.stderr).contains("is now at"));

    // `update` follows the tag, and only when it moved.
    let up = s.ok("koth", &["update"]);
    assert!(up.contains("newest"), "{up}");
    git(&dir, &["tag", "-f", "beta", "v1.0.0"]);
    let before = s.read("koth/overrust.lock");
    assert!(
        s.fails("koth", &["update", "--locked"])
            .contains("--locked")
    );
    assert_eq!(s.read("koth/overrust.lock"), before);
    let up = s.ok("koth", &["update", "kit"]);
    assert!(up.contains("updated kit (tag beta) "), "{up}");
    assert_eq!(s.read("koth/overrust.lock"), lock);
}

/// One package that cannot move holds up the others only when all are asked for.
#[test]
fn a_failed_update_of_several_says_how_to_update_one() {
    if !have_git() {
        return;
    }
    let s = Sandbox::new("several");
    kit(&s);
    let dir = s.path("kit");
    git(&dir, &["tag", "beta", "v1.0.0"]);
    git(&dir, &["tag", "rc", "v1.0.0"]);
    s.ok("", &["new", "two", "--lib"]);
    let two = s.path("two");
    git(&two, &["init", "-q"]);
    git(&two, &["add", "-A"]);
    git(&two, &["commit", "-qm", "1"]);
    git(&two, &["tag", "v1.0.0"]);
    git(&two, &["tag", "v1.1.0"]);
    s.ok("", &["new", "fx", "--lib"]);
    s.ok("fx", &["add", &s.url("kit"), "--tag", "rc"]);
    s.ok("", &["new", "koth"]);
    s.ok("koth", &["add", &s.url("kit"), "--tag", "beta"]);
    s.ok("koth", &["add", "../fx"]);
    s.ok("koth", &["add", &s.url("two"), "--version", "1.0"]);
    git(&dir, &["tag", "-f", "beta", "v1.1.0"]);
    let before = s.read("koth/overrust.lock");
    let e = s.fails("koth", &["update"]);
    assert!(e.contains("two different commits"), "{e}");
    assert!(e.contains("`overrust update NAME`"), "{e}");
    assert_eq!(s.read("koth/overrust.lock"), before);
    assert!(!s.fails("koth", &["update", "kit"]).contains("NAME"));
    assert!(s.ok("koth", &["update", "two"]).contains("1.0.0 -> 1.1.0"));
}

/// A new package may ask for a commit that another one has to move to.
#[test]
fn a_package_that_has_to_move_is_named() {
    if !have_git() {
        return;
    }
    let s = Sandbox::new("named");
    kit(&s);
    let dir = s.path("kit");
    git(&dir, &["tag", "beta", "v1.0.0"]);
    let url = s.url("kit");
    s.ok("", &["new", "koth"]);
    s.ok("koth", &["add", &url, "--tag", "beta"]);
    git(&dir, &["tag", "-f", "beta", "v1.1.0"]);
    git(&dir, &["tag", "rc", "v1.1.0"]);
    s.ok("", &["new", "fx", "--lib"]);
    s.ok("fx", &["add", &url, "--tag", "rc"]);
    let o = s.run("koth", &["add", "../fx"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    assert!(err.contains("note: `kit` is now at commit"), "{err}");
}

/// Git for Windows checks files out with CRLF by default.
#[test]
fn a_lockfile_with_crlf_is_the_same_lockfile() {
    let s = Sandbox::new("crlf");
    s.ok("", &["new", "zones", "--lib"]);
    s.ok("", &["new", "koth"]);
    s.ok("koth", &["add", "../zones"]);
    let crlf = s.read("koth/overrust.lock").replace('\n', "\r\n");
    s.write("koth/overrust.lock", &crlf);
    s.ok("koth", &["check", "--locked"]);
    s.ok("koth", &["check"]);
    assert_eq!(s.read("koth/overrust.lock"), crlf, "nothing to rewrite");
    // Another difference still counts.
    s.write("koth/overrust.lock", &crlf.replace("zones", "zonez"));
    assert!(s.fails("koth", &["check", "--locked"]).contains("--locked"));
}

/// An editor and a terminal may both be first to need a package. And a
/// repository that a stopped run left unfinished is finished.
#[test]
fn several_runs_fetch_one_new_package_at_once() {
    if !have_git() {
        return;
    }
    let s = Sandbox::new("atonce");
    kit(&s);
    s.ok("", &["new", "koth"]);
    s.ok("koth", &["add", &s.url("kit"), "--version", "1.0"]);
    let home = s.path("home2");
    let check = || {
        let mut c = Command::new(EXE);
        c.args(["check", "--locked"])
            .current_dir(s.path("koth"))
            .env("OVERRUST_HOME", &home)
            .env("OVERRUST_TEST_FILE_URLS", "1")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        c.spawn().unwrap()
    };
    let runs: Vec<_> = (0..8).map(|_| check()).collect();
    for run in runs {
        let o = run.wait_with_output().unwrap();
        assert!(o.status.success(), "{o:?}");
    }
    let repos = || -> Vec<PathBuf> {
        std::fs::read_dir(home.join("cache/git"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect()
    };
    let made = repos();
    assert_eq!(made.len(), 1, "{made:?}");
    std::fs::remove_file(made[0].join("HEAD")).unwrap();
    std::fs::rename(home.join("cache/src"), home.join("moved")).unwrap();
    let o = check().wait_with_output().unwrap();
    assert!(o.status.success(), "{o:?}");
    assert_eq!(repos(), made);
}

/// A lockfile that is there and cannot be read is not a missing one: it
/// would be written anew, and the versions it holds could move.
#[test]
fn an_unreadable_lockfile_is_an_error_and_stays() {
    let s = Sandbox::new("badlock");
    s.ok("", &["new", "zones", "--lib"]);
    s.ok("", &["new", "koth"]);
    s.ok("koth", &["add", "../zones"]);
    let manifest = s.read("koth/overrust.toml");
    let bad = b"version = 1\n\xff\xfe\n";
    std::fs::write(s.path("koth/overrust.lock"), bad).unwrap();
    for args in [
        &["check"][..],
        &["check", "--locked"],
        &["remove", "zones"],
        &["fetch"],
    ] {
        let e = s.fails("koth", args);
        assert!(
            e.contains("cannot read") && e.contains("overrust.lock"),
            "{e}"
        );
        assert_eq!(std::fs::read(s.path("koth/overrust.lock")).unwrap(), bad);
        assert_eq!(s.read("koth/overrust.toml"), manifest);
    }
    // Deleted, as the message says, it is written again.
    std::fs::remove_file(s.path("koth/overrust.lock")).unwrap();
    s.ok("koth", &["check"]);
    assert!(s.read("koth/overrust.lock").contains("zones"));
}

#[test]
fn a_failed_add_leaves_the_manifest_and_the_lockfile() {
    let s = Sandbox::new("failedadd");
    s.ok("", &["new", "zones", "--lib"]);
    s.ok("", &["new", "broken", "--lib"]);
    s.write(
        "broken/overrust.toml",
        "[package]\nname = \"broken\"\n\n[dependencies]\ngone = { path = \"../gone\" }\n",
    );
    s.ok("", &["new", "koth"]);
    // With no lockfile yet, none is left behind.
    let before = s.read("koth/overrust.toml");
    let e = s.fails("koth", &["add", "../broken"]);
    assert!(e.contains("overrust.toml was left as it was"), "{e}");
    assert_eq!(s.read("koth/overrust.toml"), before);
    assert!(!s.path("koth/overrust.lock").exists());
    s.ok("koth", &["add", "../zones"]);
    let (manifest, lock) = (s.read("koth/overrust.toml"), s.read("koth/overrust.lock"));
    s.fails("koth", &["add", "../broken"]);
    assert_eq!(s.read("koth/overrust.toml"), manifest);
    assert_eq!(s.read("koth/overrust.lock"), lock);
    // No temporary file is left.
    let names: Vec<String> = std::fs::read_dir(s.path("koth"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !names.iter().any(|n| n.contains("overrust-new")),
        "{names:?}"
    );
}

/// A newer OverRust's lockfile stays as it is, also where `remove` takes the
/// last dependency out and would delete the file (review of the 1.0 plan, M2).
#[test]
fn a_lockfile_of_a_newer_version_is_never_changed() {
    let s = Sandbox::new("newerlock");
    s.ok("", &["new", "zones", "--lib"]);
    s.ok("", &["new", "other", "--lib"]);
    s.ok("", &["new", "koth"]);
    s.ok("koth", &["add", "../zones"]);
    let manifest = s.read("koth/overrust.toml");
    let newer = s
        .read("koth/overrust.lock")
        .replace("version = 1\n", "version = 3\n");
    s.write("koth/overrust.lock", &newer);
    for args in [
        &["remove", "zones"][..],
        &["add", "../other"],
        &["update"],
        &["fetch"],
        &["check"],
        &["check", "--locked"],
    ] {
        let e = s.fails("koth", args);
        assert!(e.contains("update OverRust"), "{args:?}: {e}");
        assert_eq!(s.read("koth/overrust.toml"), manifest, "{args:?}");
        assert_eq!(s.read("koth/overrust.lock"), newer, "{args:?}");
    }
}

/// A package only tests use (helpers): its globals' and player variables'
/// initial values, its subroutine and its rule are in the test's build,
/// on the mode as `compile` gives it (rc.5 review, round 8). A mode that
/// leaves too little room says how much the test needs.
#[test]
fn a_test_only_helper_package_runs_on_the_mode() {
    let s = Sandbox::new("helper");
    std::fs::create_dir_all(s.path("tk")).unwrap();
    std::fs::create_dir_all(s.path("m")).unwrap();
    let toml = |name: &str, entry: &str, deps: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\n\
             entry = \"{entry}\"\n\n[dependencies]\n{deps}"
        )
    };
    s.write("tk/overrust.toml", &toml("tk", "lib.ovr", ""));
    s.write(
        "tk/lib.ovr",
        "global tcfg: Number = 10;\nplayer tp: Number = 7;\nglobal ticks: Number;\n\
         #[subroutine] pub fn twice(n: Number) -> Number { wait(0.1); return n * 2 + tcfg; }\n\
         pub fn cfg() -> Number { return tcfg; }\n\
         pub fn tp_of(p: Player) -> Number { return p.tp; }\n\
         pub fn ticked() -> Number { return ticks; }\n\
         rule \"tk ticks\" { wait(0.3); ticks = 1; }\n",
    );
    s.write(
        "m/overrust.toml",
        &toml("m", "main.ovr", "tk = { path = \"../tk\" }\n"),
    );
    let test = "#[test(players: 2)]\nfn helper() {\n    wait(1);\n    assert_eq(tk::cfg(), 10);\n\
                assert_eq(tk::twice(3), 16);\n\
                assert_eq(tk::tp_of(all_players(Team::AllTeams)[0]), 7);\n\
                assert_eq(tk::ticked(), 1);\n    assert_eq(o, 3);\n}\n";
    s.write(
        "m/main.ovr",
        &format!("global o: Number;\nrule \"r\" {{ wait(0.5); o = 3; }}\n{test}"),
    );
    let out = s.ok("m", &["test"]);
    assert!(out.contains("1 passed"), "{out}");
    // Near the limit: the mode leaves two globals (the helper's three count
    // when it is declared).
    let globals: String = (0..122)
        .map(|i| format!("global g{i}: Number = {i};\n"))
        .collect();
    let reads: String = (0..122).map(|i| format!("o += g{i}; ")).collect();
    s.write(
        "m/main.ovr",
        &format!("global o: Number;\n{globals}rule \"r\" {{ wait(0.5); {reads}}}\n{test}"),
    );
    s.ok("m", &["compile", "-q", "--offline", "-o", "out.ow"]);
    let o = s.run("m", &["test"]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(!o.status.success());
    assert!(
        out.contains("does not fit on the mode") && !out.contains("not run"),
        "{out}"
    );
}

/// N7: a package only tests use does not count against the mode's limits
/// in `compile`; a test that does not fit in what the mode leaves says so.
#[test]
fn a_test_only_package_does_not_count_against_the_mode() {
    let s = Sandbox::new("n7");
    std::fs::create_dir_all(s.path("tk")).unwrap();
    std::fs::create_dir_all(s.path("app")).unwrap();
    s.write(
        "tk/overrust.toml",
        "[package]\nname = \"tk\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\nentry = \"lib.ovr\"\n",
    );
    s.write(
        "tk/lib.ovr",
        "global tkticks: Number;\npub fn tkf(n: Number) -> Number { tkticks += 1; return n + 1; }\n",
    );
    s.write(
        "app/overrust.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\nentry = \"main.ovr\"\n\n\
         [dependencies]\ntk = { path = \"../tk\" }\n",
    );
    let globals: String = (0..128)
        .map(|i| format!("global g{i}: Number;\n"))
        .collect();
    let sets: String = (0..128).map(|i| format!("g{i} = {i}; ")).collect();
    s.write(
        "app/main.ovr",
        &format!(
            "{globals}rule \"r\" {{ {sets}}}\n#[test]\nfn t() {{ assert_eq(tk::tkf(2), 3); }}\n"
        ),
    );
    s.ok("app", &["compile", "-q", "--offline", "-o", "out.ow"]);
    let o = s.run("app", &["test"]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(!o.status.success());
    assert!(
        out.contains("it needs 1 global variable of its own, and the mode leaves 0"),
        "{out}"
    );
}

/// N8: a dependency the mode does not use (declared only, or used only by
/// a test) does not change how the mode compiles, here through a method of
/// the same name as one of the mode's.
#[test]
fn an_unused_dependency_leaves_the_mode_as_it_is() {
    let s = Sandbox::new("n8");
    std::fs::create_dir_all(s.path("tk")).unwrap();
    std::fs::create_dir_all(s.path("app")).unwrap();
    s.write(
        "tk/overrust.toml",
        "[package]\nname = \"tk\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\nentry = \"lib.ovr\"\n",
    );
    s.write(
        "tk/lib.ovr",
        "pub struct TkC { n: Number }\n\
         impl TkC { pub fn get(&mut self) -> Number { self.n += 1; return self.n; } }\n\
         pub fn mk() -> Number { let mut c = TkC { n: 1 }; return c.get(); }\n",
    );
    let mode = "global o: Number;\nstruct S { n: Number }\n\
                impl S { fn get(self) -> Number { return self.n * 2; } }\n\
                rule \"r\" { let a = S { n: 3 }; o = a.get() + a.n; }\n";
    let manifest = |deps: &str| {
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\n\
             entry = \"main.ovr\"\n\n[dependencies]\n{deps}"
        )
    };
    let build = |deps: &str, src: &str| {
        s.write("app/overrust.toml", &manifest(deps));
        s.write("app/main.ovr", src);
        s.ok("app", &["compile", "-q", "--offline", "-o", "out.ow"]);
        s.read("app/out.ow")
    };
    let alone = build("", mode);
    let dep = "tk = { path = \"../tk\" }\n";
    assert_eq!(build(dep, mode), alone, "declared, used by nothing");
    let tested = format!("{mode}#[test]\nfn t() {{ assert_eq(tk::mk(), 2); }}\n");
    assert_eq!(build(dep, &tested), alone, "used by a test only");
    assert!(s.ok("app", &["test"]).contains("1 passed"));
}

/// Dropping a package the build does not use (N8) keeps every way a mode
/// can reach one (rc.5 review, round 9): each of these compiles and its
/// test passes.
#[test]
fn every_way_to_reach_a_package_keeps_it() {
    let tk_toml =
        "[package]\nname = \"tk\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\nentry = \"lib.ovr\"\n";
    let dbl = "pub trait Dbl { fn dbl(self) -> Number; }\n\
               impl Dbl for Number { fn dbl(self) -> Number { return self * 2; } }\n";
    let fg = "pub fn f() -> Number { return 7; }\npub fn g() -> Number { return 1; }\n";
    let cases: [(&str, &str, &str); 9] = [
        (
            "trait impl, imported",
            dbl,
            "use tk::Dbl;\nglobal o: Number;\nrule \"r\" { o = (4).dbl(); }\n#[test] fn t() { wait(0.1); assert_eq(o, 8); }\n",
        ),
        (
            "trait impl for Number, not named",
            dbl,
            "global o: Number;\nrule \"r\" { o = (4).dbl(); }\n#[test] fn t() { wait(0.1); assert_eq(o, 8); }\n",
        ),
        (
            "package trait, mode impl",
            "pub trait Area { fn area(self) -> Number; }\n",
            "use tk::Area;\nstruct Sq { s: Number }\nimpl Area for Sq { fn area(self) -> Number { return self.s * self.s; } }\nglobal o: Number;\nrule \"r\" { let q = Sq { s: 3 }; o = q.area(); }\n#[test] fn t() { wait(0.1); assert_eq(o, 9); }\n",
        ),
        (
            "use tk::f",
            fg,
            "use tk::f;\nglobal o: Number;\nrule \"r\" { o = f(); }\n#[test] fn t() { wait(0.1); assert_eq(o, 7); }\n",
        ),
        (
            "use tk::*",
            fg,
            "use tk::*;\nglobal o: Number;\nrule \"r\" { o = f() + g(); }\n#[test] fn t() { wait(0.1); assert_eq(o, 8); }\n",
        ),
        (
            "a type in a field only",
            "pub struct P { x: Number }\n",
            "use tk::P;\nstruct Holder { p: P }\nfn take(h: Holder) -> Number { return 2; }\nglobal o: Number;\nrule \"r\" { o = 2; }\n#[test] fn t() { wait(0.1); assert_eq(o, 2); }\n",
        ),
        (
            "through another package",
            "pub fn f() -> Number { return inner::h() + 1; }\n",
            "global o: Number;\nrule \"r\" { o = tk::f(); }\n#[test] fn t() { wait(0.1); assert_eq(o, 6); }\n",
        ),
        (
            "a default argument",
            "global dflt: Number = 4;\n#[subroutine] pub fn bump() { wait(0.1); dflt += 1; }\npub fn f(n: Number = dflt) -> Number { return n + 1; }\n",
            "global o: Number;\nrule \"r\" { o = tk::f(); }\n#[test] fn t() { wait(0.1); assert_eq(o, 5); }\n",
        ),
        (
            "std modules",
            fg,
            "use std::math::clamp;\nuse std::vec::*;\nglobal o: Number;\nrule \"r\" { o = clamp(15, 0, 10) + flat_distance(vector(0, 0, 0), vector(3, 9, 4)); }\n#[test] fn t() { wait(0.1); assert_eq(o, 15); }\n",
        ),
    ];
    for (k, (what, lib, main)) in cases.iter().enumerate() {
        let s = Sandbox::new(&format!("reach{k}"));
        for d in ["tk", "inner", "app"] {
            std::fs::create_dir_all(s.path(d)).unwrap();
        }
        s.write(
            "tk/overrust.toml",
            &format!("{tk_toml}\n[dependencies]\ninner = {{ path = \"../inner\" }}\n"),
        );
        s.write("tk/lib.ovr", lib);
        s.write(
            "inner/overrust.toml",
            &tk_toml.replace("\"tk\"", "\"inner\""),
        );
        s.write(
            "inner/lib.ovr",
            "global hv: Number = 5;\npub fn h() -> Number { return hv; }\n",
        );
        s.write(
            "app/overrust.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\nentry = \"main.ovr\"\n\n\
             [dependencies]\ntk = { path = \"../tk\" }\n",
        );
        s.write("app/main.ovr", main);
        let o = s.run("app", &["test"]);
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(
            o.status.success() && out.contains("1 passed"),
            "{what}:\n{out}\n{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
}

/// Round 9 (I1): an unused package's `impl Trait for T` of a foreign type
/// stays visible, but nothing of the package it names ships: no global,
/// player variable, subroutine or initial value; a mode at 128 globals
/// still compiles.
#[test]
fn a_visible_impl_ships_nothing_of_an_unused_package() {
    let s = Sandbox::new("visible");
    for d in ["kit", "tk", "m"] {
        std::fs::create_dir_all(s.path(d)).unwrap();
    }
    let toml = |name: &str, deps: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\n\
             entry = \"lib.ovr\"\n\n[dependencies]\n{deps}"
        )
    };
    s.write("kit/overrust.toml", &toml("kit", ""));
    s.write("kit/lib.ovr", "pub trait KT { fn kv(self) -> Number; }\n");
    s.write(
        "tk/overrust.toml",
        &toml("tk", "kit = { path = \"../kit\" }\n"),
    );
    let manifest = |deps: &str| toml("m", deps).replace("lib.ovr", "main.ovr");
    let compile = |deps: &str, main: &str| -> Option<String> {
        s.write("m/overrust.toml", &manifest(deps));
        s.write("m/main.ovr", main);
        let o = s.run("m", &["compile", "-q", "--offline", "-o", "out.ow"]);
        o.status.success().then(|| s.read("m/out.ow"))
    };
    let deps = "kit = { path = \"../kit\" }\ntk = { path = \"../tk\" }\n";
    let small = "global o: Number;\nrule \"r\" { wait(0.5); o = 1; }\n";
    let globals: String = (0..128)
        .map(|i| format!("global g{i}: Number;\n"))
        .collect();
    let sets: String = (0..128).map(|i| format!("g{i} = {i}; ")).collect();
    let full = format!("{globals}rule \"r\" {{ {sets}}}\n");
    for lib in [
        "use kit::KT;\nglobal tg: Number = 5;\nimpl KT for Vector { fn kv(self) -> Number { self.x + tg } }\n",
        "use kit::KT;\nglobal tg: Number = 5;\n#[subroutine] fn ts() { wait(0.1); tg += 1; }\n\
         impl KT for Vector { fn kv(self) -> Number { ts(); return self.x + tg; } }\n",
        "use kit::KT;\nplayer tp: Number = 5;\n\
         impl KT for Vector { fn kv(self) -> Number { return self.x + event_player().tp; } }\n",
    ] {
        s.write("tk/lib.ovr", lib);
        for main in [small, full.as_str()] {
            let alone = compile("", main).expect("compiles alone");
            assert_eq!(
                compile(deps, main).as_deref(),
                Some(alone.as_str()),
                "{lib}"
            );
        }
    }
}

/// Round 10: an unused package's `impl Trait for T`, where another
/// package declares `T`, keeps `T` with it, so the build still compiles,
/// and ships nothing: the output is the mode's alone, as in 1.0.0-rc.4.
#[test]
fn a_visible_impl_for_another_package_s_struct_compiles() {
    let s = Sandbox::new("visible-foreign");
    for d in ["kit", "mid", "tk", "m"] {
        std::fs::create_dir_all(s.path(d)).unwrap();
    }
    let toml = |name: &str, entry: &str, deps: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\noverrust = \"1.0\"\n\
             entry = \"{entry}\"\n\n[dependencies]\n{deps}"
        )
    };
    let dep = |n: &str| format!("{n} = {{ path = \"../{n}\" }}\n");
    s.write("kit/overrust.toml", &toml("kit", "lib.ovr", ""));
    s.write(
        "kit/lib.ovr",
        "use std::round::Round;\npub struct KitS { n: Number }\n\
         pub fn kmk() -> Number { return 1; }\n\
         pub fn kr() -> Number { let r = Round::new(); return r.number(); }\n",
    );
    std::fs::create_dir_all(s.path("other")).unwrap();
    s.write("other/overrust.toml", &toml("other", "lib.ovr", ""));
    s.write(
        "other/lib.ovr",
        "pub struct KitS { n: Number }\n\
         impl KitS { pub fn zz(self) -> Number { return self.n * 2; } }\n",
    );
    s.write("mid/overrust.toml", &toml("mid", "lib.ovr", &dep("kit")));
    s.write(
        "mid/lib.ovr",
        "use kit::KitS;\npub struct MidS { k: KitS }\n",
    );
    let compile = |deps: &str, main: &str| -> Result<String, String> {
        s.write("m/overrust.toml", &toml("m", "main.ovr", deps));
        s.write("m/main.ovr", main);
        let o = s.run("m", &["compile", "-q", "--offline", "-o", "out.ow"]);
        if o.status.success() {
            Ok(s.read("m/out.ow"))
        } else {
            Err(String::from_utf8_lossy(&o.stderr).into_owned())
        }
    };
    let plain = "global o: Number;\nrule \"r\" { o = 9; }\n";
    let uses_kit = "global o: Number;\nrule \"r\" { o = kit::kmk(); }\n";
    let tk_kit = |body: &str| {
        format!(
            "use kit::KitS;\npub trait KT {{ fn zz({body}) -> Number; }}\n\
                 impl KT for KitS {{ fn zz({body}) -> Number {{ return 1; }} }}\n"
        )
    };
    let round = "use std::round::Round;\npub trait KT { fn zz(self) -> Number; }\n\
                 impl KT for Round { fn zz(self) -> Number { return 1; } }\n"
        .to_string();
    let uses_round = "use std::round::Round;\nglobal o: Number;\n\
                      rule \"r\" { let r = Round::new(); o = r.number(); }\n";
    let own_kits = "global o: Number;\nstruct KitS { n: Number }\n\
                    impl KitS { fn zz(self) -> Number { return self.n * 2; } }\n\
                    rule \"r\" { let a = KitS { n: 3 }; o = a.zz() + a.n; }\n";
    let other_kits = "use other::KitS;\nglobal o: Number;\n\
                      rule \"r\" { let a = KitS { n: 3 }; o = a.zz() + a.n; }\n";
    let uses_kr = "global o: Number;\nrule \"r\" { o = kit::kr(); }\n";
    let cases: Vec<(String, String, String, &str)> = vec![
        // (tk's deps, tk's source, the mode's other deps, the mode)
        (dep("kit"), tk_kit("self"), String::new(), plain),
        (
            dep("kit"),
            tk_kit("self").replace("zz", "kv"),
            String::new(),
            plain,
        ),
        (dep("kit"), tk_kit("&mut self"), String::new(), plain),
        (
            dep("mid"),
            "use mid::MidS;\npub trait KT { fn zz(self) -> Number; }\n\
             impl KT for MidS { fn zz(self) -> Number { return 2; } }\n"
                .to_string(),
            String::new(),
            plain,
        ),
        (dep("kit"), tk_kit("self"), dep("kit"), uses_kit),
        // The mode, or a package it uses, declares a `KitS` of its own
        // (with a `zz` of its own): tk's impl is for kit's, which is unused.
        (dep("kit"), tk_kit("self"), String::new(), own_kits),
        (dep("kit"), tk_kit("&mut self"), String::new(), own_kits),
        (dep("kit"), tk_kit("self"), dep("other"), other_kits),
        (dep("kit"), tk_kit("&mut self"), dep("other"), other_kits),
        // A std type: of a module nothing uses, of one the mode uses, and
        // of one only a used package uses; then a built-in type.
        (String::new(), round.clone(), String::new(), plain),
        (String::new(), round.clone(), String::new(), uses_round),
        (String::new(), round, dep("kit"), uses_kr),
        (
            String::new(),
            "pub trait KT { fn zz(self) -> Number; }\n\
             impl KT for Vector { fn zz(self) -> Number { return self.x; } }\n"
                .to_string(),
            String::new(),
            plain,
        ),
    ];
    for (tk_deps, tk, other, main) in cases {
        s.write("tk/overrust.toml", &toml("tk", "lib.ovr", &tk_deps));
        s.write("tk/lib.ovr", &tk);
        let alone = compile(&other, main).expect("compiles without tk");
        let with = compile(&format!("{other}{}", dep("tk")), main);
        assert_eq!(with.as_deref(), Ok(alone.as_str()), "{tk}");
    }
}
