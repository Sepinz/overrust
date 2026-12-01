//! The lock is reused only when it was made for exactly the current requirements.

use super::*;

/// A registry that must not be asked for tag lists.
struct NoVersions(Fake);

impl Registry for NoVersions {
    fn versions(&mut self, url: &str) -> Result<Vec<(Version, String)>, String> {
        panic!("versions({url}) was called; the lock should have been reused");
    }
    fn tag(&mut self, url: &str, tag: &str) -> Result<String, String> {
        self.0.tag(url, tag)
    }
    fn rev(&mut self, url: &str, rev: &str) -> Result<String, String> {
        self.0.rev(url, rev)
    }
    fn manifest(&mut self, url: &str, commit: &str) -> Result<Manifest, String> {
        self.0.manifest(url, commit)
    }
}

/// Resolve, write the lock, and read it back (so the text form is what gets tested).
fn lock_of(r: &Resolution) -> Lockfile {
    let lock = Lockfile::from_resolution(r, Path::new("/w/root"), &mut |_, c| {
        Ok(format!("sha256-{c}"))
    })
    .unwrap();
    Lockfile::parse(&lock.to_string()).unwrap()
}

fn solve(m: &Manifest, reg: &mut dyn Registry, lock: Option<&Lockfile>) -> Resolution {
    resolve(
        m,
        Path::new("/w/root"),
        &mut |_| Err("no".into()),
        reg,
        lock,
    )
    .unwrap()
}

fn kit(f: &mut Fake, versions: &[&str]) {
    for v in versions {
        f.add("kit", v, &[]);
    }
}

fn want_kit(how: &str) -> Manifest {
    manifest("koth", &[&git("kit", "kit", how)])
}

#[test]
fn lowering_a_requirement_resolves_fresh() {
    let mut f = Fake::default();
    kit(&mut f, &["1.0.0", "1.1.0"]);
    let lock = lock_of(&solve(&want_kit("version = \"1.1.0\""), &mut f, None));
    assert_eq!(
        lock.find("kit").unwrap().version,
        Some(Version::new(1, 1, 0))
    );
    let low = want_kit("version = \"1.0.0\"");
    f.versions_calls = 0;
    let r = solve(&low, &mut f, Some(&lock));
    assert!(
        f.versions_calls > 0,
        "a changed minimum must not reuse the lock"
    );
    assert_eq!(pick(&r, "kit"), "1.0.0");
    assert_eq!(r, solve(&low, &mut f, None), "same as having no lock");
    // raising resolves fresh too
    f.add("kit", "1.2.0", &[]);
    let up = solve(&want_kit("version = \"1.2.0\""), &mut f, Some(&lock));
    assert_eq!(pick(&up, "kit"), "1.2.0");
}

#[test]
fn an_unchanged_manifest_reuses_the_lock_offline() {
    let mut f = Fake::default();
    kit(&mut f, &["1.0.0", "1.1.0"]);
    f.add("a", "1.0.0", &[&git("kit", "kit", "version = \"1.1\"")]);
    let m = manifest(
        "koth",
        &[
            &git("a", "a", "version = \"1\""),
            &git("kit", "kit", "version = \"1\""),
        ],
    );
    let first = solve(&m, &mut f, None);
    let lock = lock_of(&first);
    assert_eq!(
        lock.find("kit").unwrap().minimum,
        Some(Version::new(1, 1, 0)),
        "the highest minimum over all requirers"
    );
    assert_eq!(solve(&m, &mut NoVersions(f), Some(&lock)), first);
}

#[test]
fn a_minimum_that_is_not_a_tag_still_reuses() {
    let mut f = Fake::default();
    kit(&mut f, &["1.0.3", "1.0.5"]);
    let m = want_kit("version = \"1.0\"");
    let first = solve(&m, &mut f, None);
    assert_eq!(pick(&first, "kit"), "1.0.3");
    let lock = lock_of(&first);
    assert_eq!(
        lock.find("kit").unwrap().minimum,
        Some(Version::new(1, 0, 0))
    );
    assert_eq!(solve(&m, &mut NoVersions(f), Some(&lock)), first);
}

#[test]
fn old_locks_and_changed_pins_are_not_reused() {
    let mut f = Fake::default();
    kit(&mut f, &["1.0.0", "1.1.0"]);
    let by_version = want_kit("version = \"1\"");
    let mut lock = lock_of(&solve(&by_version, &mut f, None));
    lock.packages[0].minimum = None;
    f.versions_calls = 0;
    solve(&by_version, &mut f, Some(&lock));
    assert!(
        f.versions_calls > 0,
        "a lock without `minimum` resolves fresh"
    );
    // from a version requirement to a tag pin
    let lock = lock_of(&solve(&by_version, &mut f, None));
    let pinned = want_kit("tag = \"v1.0.0\"");
    assert_eq!(pick(&solve(&pinned, &mut f, Some(&lock)), "kit"), "1.0.0");
    // a pure pin records no minimum and does reuse its lock
    let pin_lock = lock_of(&solve(&pinned, &mut f, None));
    assert_eq!(pin_lock.find("kit").unwrap().minimum, None);
    let r = solve(&pinned, &mut NoVersions(f), Some(&pin_lock));
    assert_eq!(pick(&r, "kit"), "1.0.0");
}
