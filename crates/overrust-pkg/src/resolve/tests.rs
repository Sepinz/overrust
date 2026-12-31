use super::*;
mod lock_reuse;
use crate::lock::LockedPackage;

fn manifest(name: &str, deps: &[&str]) -> Manifest {
    let body: String = deps.iter().map(|d| format!("{d}\n")).collect();
    Manifest::parse(&format!(
        "[package]\nname = \"{name}\"\n[dependencies]\n{body}"
    ))
    .unwrap_or_else(|e| panic!("{e}\n{body}"))
}

fn git(name: &str, url: &str, how: &str) -> String {
    format!("{name} = {{ git = \"https://h/{url}\", {how} }}")
}

#[derive(Default)]
struct Fake {
    /// url -> version -> dependency lines
    repos: BTreeMap<String, BTreeMap<Version, Vec<String>>>,
    revs: BTreeMap<String, String>,
    versions_calls: usize,
    descending: bool,
}

impl Fake {
    fn add(&mut self, url: &str, ver: &str, deps: &[&str]) {
        let v = Version::parse(ver).unwrap();
        self.repos
            .entry(url::normalize(&format!("https://h/{url}")))
            .or_default()
            .insert(v, deps.iter().map(|d| d.to_string()).collect());
    }
    fn commit(url: &str, v: &Version) -> String {
        c(&format!("{}@{v}", url.rsplit('/').next().unwrap()))
    }
}

/// A readable fake commit as a full 40-digit hash: `kit@1.2.0` hex-encoded and padded.
fn c(name: &str) -> String {
    let hex: String = name.bytes().map(|b| format!("{b:02x}")).collect();
    format!("{hex:0<40}")
}

impl Registry for Fake {
    fn versions(&mut self, url: &str) -> Result<Vec<(Version, String)>, String> {
        self.versions_calls += 1;
        let url = url::normalize(url);
        let repo = self.repos.get(&url).ok_or(format!("no repository {url}"))?;
        let mut v: Vec<_> = repo.keys().map(|v| (*v, Fake::commit(&url, v))).collect();
        if self.descending {
            v.reverse();
        }
        Ok(v)
    }
    fn tag(&mut self, url: &str, tag: &str) -> Result<String, String> {
        let v = Version::parse(tag)?;
        let url = url::normalize(url);
        match self.repos.get(&url) {
            Some(r) if r.contains_key(&v) => Ok(Fake::commit(&url, &v)),
            _ => Err(format!("tag {tag} not found in {url}")),
        }
    }
    fn rev(&mut self, _: &str, rev: &str) -> Result<String, String> {
        self.revs
            .get(rev)
            .cloned()
            .ok_or(format!("unknown rev {rev}"))
    }
    fn manifest(&mut self, url: &str, commit: &str) -> Result<Manifest, String> {
        let url = url::normalize(url);
        let repo = self.repos.get(&url).ok_or("no repo")?;
        let (_, deps) = repo
            .iter()
            .find(|(v, _)| Fake::commit(&url, v) == commit)
            .ok_or("no commit")?;
        let refs: Vec<&str> = deps.iter().map(String::as_str).collect();
        Ok(manifest("pkg", &refs))
    }
}

fn run(root: &[&str], fake: &mut Fake) -> Result<Resolution, Vec<ResolveError>> {
    let m = manifest("koth", root);
    resolve(
        &m,
        Path::new("/w/root"),
        &mut |p| Err(format!("no path package at {}", p.display())),
        fake,
        None,
    )
}

fn pick(r: &Resolution, name: &str) -> String {
    let p = r
        .packages
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("{name} missing in {r:?}"));
    p.version.map(|v| v.to_string()).unwrap_or_default()
}

fn err_text(r: Result<Resolution, Vec<ResolveError>>) -> String {
    r.expect_err("expected an error")
        .iter()
        .map(|e| e.message.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn simple_picks_smallest_tag_at_least_the_minimum() {
    let mut f = Fake::default();
    for v in ["1.0.0", "1.2.0", "1.3.0", "2.0.0"] {
        f.add("kit", v, &[]);
    }
    let r = run(&[&git("kit", "kit", "version = \"1.1\"")], &mut f).unwrap();
    assert_eq!(pick(&r, "kit"), "1.2.0");
    assert_eq!(r.root_deps, ["kit"]);
    assert_eq!(
        r.packages[0].source,
        Source::Git {
            url: "https://h/kit".into(),
            commit: c("kit@1.2.0")
        }
    );
}

#[test]
fn diamond_takes_the_higher_minimum() {
    let mut f = Fake::default();
    for v in ["1.0.0", "1.1.0", "1.3.0", "1.4.0"] {
        f.add("fx", v, &[]);
    }
    f.add("a", "1.0.0", &[&git("fx", "fx", "version = \"1.1\"")]);
    f.add("b", "1.0.0", &[&git("fx", "fx", "version = \"1.3\"")]);
    let r = run(
        &[
            &git("a", "a", "version = \"1\""),
            &git("b", "b", "version = \"1\""),
        ],
        &mut f,
    )
    .unwrap();
    assert_eq!(pick(&r, "fx"), "1.3.0");
    assert_eq!(
        r.packages.iter().find(|p| p.name == "a").unwrap().deps,
        ["fx"]
    );
}

#[test]
fn transitive_upgrade_reads_the_new_manifest_and_drops_the_old_one() {
    let mut f = Fake::default();
    f.add("kit", "1.0.0", &[&git("old", "old", "version = \"1\"")]);
    f.add("kit", "1.2.0", &[&git("fx", "fx", "version = \"1\"")]);
    f.add("old", "1.0.0", &[]);
    f.add("fx", "1.0.0", &[]);
    f.add("zones", "1.0.0", &[&git("kit", "kit", "version = \"1.2\"")]);
    let r = run(
        &[
            &git("kit", "kit", "version = \"1.0\""),
            &git("zones", "zones", "version = \"1\""),
        ],
        &mut f,
    )
    .unwrap();
    assert_eq!(pick(&r, "kit"), "1.2.0");
    let names: Vec<_> = r.packages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        ["fx", "kit", "zones"],
        "`old` was only needed by kit 1.0.0"
    );
}

#[test]
fn major_conflict_names_both_requirers() {
    let mut f = Fake::default();
    for v in ["1.0.0", "2.1.0"] {
        f.add("fx", v, &[]);
    }
    f.add("kit", "1.2.0", &[&git("fx", "fx", "version = \"1.0\"")]);
    f.add("zones", "1.0.0", &[&git("fx", "fx", "version = \"2.1\"")]);
    let e = err_text(run(
        &[
            &git("kit", "kit", "version = \"1.2\""),
            &git("zones", "zones", "version = \"1\""),
        ],
        &mut f,
    ));
    assert!(
        e.contains("`fx` is needed in two incompatible versions"),
        "{e}"
    );
    assert!(
        e.contains("koth → kit 1.2.0 requires fx ^1.0, but koth → zones 1.0.0 requires fx ^2.1"),
        "{e}"
    );
}

#[test]
fn pin_conflicts_and_agreement() {
    let mut f = Fake::default();
    for v in ["1.0.0", "1.1.0"] {
        f.add("fx", v, &[]);
    }
    f.add("a", "1.0.0", &[&git("fx", "fx", "tag = \"v1.1.0\"")]);
    f.revs.insert("abcdef1".into(), c("fx@1.0.0"));
    let e = err_text(run(
        &[
            &git("a", "a", "version = \"1\""),
            &git("fx", "fx", "rev = \"abcdef1\""),
        ],
        &mut f,
    ));
    assert!(e.contains("pinned to two different commits"), "{e}");
    assert!(
        e.contains("koth → a 1.0.0 requires fx tag v1.1.0, but koth requires fx rev abcdef1"),
        "{e}"
    );
    f.revs.insert("abcdef1".into(), c("fx@1.1.0"));
    let r = run(
        &[
            &git("a", "a", "version = \"1\""),
            &git("fx", "fx", "rev = \"abcdef1\""),
        ],
        &mut f,
    )
    .unwrap();
    assert_eq!(pick(&r, "fx"), "1.1.0");
}

#[test]
fn pin_wins_only_inside_the_requirement_range() {
    let mut f = Fake::default();
    for v in ["1.0.0", "1.1.0", "2.0.0"] {
        f.add("fx", v, &[]);
    }
    f.add("a", "1.0.0", &[&git("fx", "fx", "tag = \"v1.1.0\"")]);
    f.add("b", "1.0.0", &[&git("fx", "fx", "version = \"1\"")]);
    let r = run(
        &[
            &git("a", "a", "version = \"1\""),
            &git("b", "b", "version = \"1\""),
        ],
        &mut f,
    )
    .unwrap();
    assert_eq!(pick(&r, "fx"), "1.1.0");
    f.add("c", "1.0.0", &[&git("fx", "fx", "version = \"2\"")]);
    let e = err_text(run(
        &[
            &git("a", "a", "version = \"1\""),
            &git("c", "c", "version = \"1\""),
        ],
        &mut f,
    ));
    assert!(e.contains("not a version that satisfies ^2"), "{e}");
    // a rev pin is checked against the tags
    f.add("d", "1.0.0", &[&git("fx", "fx", "version = \"1.1\"")]);
    f.revs.insert("1234567".into(), c("fx@1.1.0"));
    let r = run(
        &[
            &git("fx", "fx", "rev = \"1234567\""),
            &git("d", "d", "version = \"1\""),
        ],
        &mut f,
    );
    assert!(r.is_ok(), "{r:?}");
    f.revs.insert("1234567".into(), c("fx@1.0.0"));
    let e = err_text(run(
        &[
            &git("fx", "fx", "rev = \"1234567\""),
            &git("d", "d", "version = \"1\""),
        ],
        &mut f,
    ));
    assert!(e.contains("not a version that satisfies ^1.1"), "{e}");
}

#[test]
fn same_url_under_two_names_and_same_name_two_urls() {
    let mut f = Fake::default();
    f.add("fx", "1.0.0", &[]);
    f.add("gx", "1.0.0", &[]);
    let e = err_text(run(
        &[
            &git("fx", "fx", "version = \"1\""),
            &git("fy", "fx.git", "version = \"1\""),
        ],
        &mut f,
    ));
    assert!(
        e.contains("is required under two names, `fx`") && e.contains("`fy`"),
        "{e}"
    );
    f.add("a", "1.0.0", &[&git("fx", "gx", "version = \"1\"")]);
    let e = err_text(run(
        &[
            &git("fx", "fx", "version = \"1\""),
            &git("a", "a", "version = \"1\""),
        ],
        &mut f,
    ));
    assert!(
        e.contains("the name `fx` is used for two different packages"),
        "{e}"
    );
}

#[test]
fn cycles_are_reported_with_the_cycle() {
    let mut f = Fake::default();
    f.add("a", "1.0.0", &[&git("b", "b", "version = \"1\"")]);
    f.add("b", "1.0.0", &[&git("a", "a", "version = \"1\"")]);
    let e = err_text(run(&[&git("a", "a", "version = \"1\"")], &mut f));
    assert!(e.contains("dependency cycle: a → b → a"), "{e}");
}

#[test]
fn path_dependencies_are_relative_to_the_requiring_package() {
    let mut f = Fake::default();
    f.add("kit", "1.0.0", &[]);
    let mut pm = |p: &Path| -> Result<Manifest, String> {
        match path_key(p).as_str() {
            "/w/zones" => Ok(manifest(
                "zones",
                &[
                    "util = { path = \"../util\" }",
                    &git("kit", "kit", "version = \"1\""),
                ],
            )),
            "/w/util" => Ok(manifest("util", &[])),
            other => Err(format!("unexpected {other}")),
        }
    };
    let m = manifest("koth", &["zones = { path = \"../zones\" }"]);
    let r = resolve(&m, Path::new("/w/root"), &mut pm, &mut f, None).unwrap();
    let util = r.packages.iter().find(|p| p.name == "util").unwrap();
    assert_eq!(util.source, Source::Path(PathBuf::from("/w/util")));
    assert_eq!(
        r.packages.iter().find(|p| p.name == "zones").unwrap().deps,
        ["kit", "util"]
    );
    // a path package cycling back to the root
    let mut back = |_: &Path| Ok(manifest("zones", &["koth = { path = \"../root\" }"]));
    let e = err_text(resolve(&m, Path::new("/w/root"), &mut back, &mut f, None));
    assert!(e.contains("dependency cycle: koth → zones → koth"), "{e}");
    // a missing path package says where
    let mut none = |p: &Path| Err(format!("no manifest in {}", p.display()));
    assert!(
        err_text(resolve(&m, Path::new("/w/root"), &mut none, &mut f, None))
            .contains("cannot read package `zones`")
    );
}

#[test]
fn git_packages_cannot_use_paths() {
    let mut f = Fake::default();
    f.add("kit", "1.0.0", &["z = { path = \"../z\" }"]);
    let e = err_text(run(&[&git("kit", "kit", "version = \"1\"")], &mut f));
    assert!(e.contains("cannot use path dependencies"), "{e}");
}

fn locked(name: &str, url: &str, ver: &str, minimum: Option<&str>, commit: &str) -> LockedPackage {
    LockedPackage {
        name: name.into(),
        version: Some(Version::parse(ver).unwrap()),
        minimum: minimum.map(|m| Version::parse(m).unwrap()),
        source: format!("git+https://h/{url}"),
        commit: Some(commit.into()),
        hash: None,
        tags: vec![],
        dependencies: vec![],
    }
}

#[test]
fn lock_is_reused_without_asking_for_versions() {
    let mut f = Fake::default();
    for v in ["1.2.0", "1.3.0"] {
        f.add("kit", v, &[]);
    }
    let lock = Lockfile {
        version: 1,
        packages: vec![locked(
            "kit",
            "kit",
            "1.3.0",
            Some("1.2.0"),
            &c("kit@1.3.0"),
        )],
    };
    let m = manifest("koth", &[&git("kit", "kit.git", "version = \"1.2\"")]);
    let r = resolve(
        &m,
        Path::new("/w/root"),
        &mut |_| Err("no".into()),
        &mut f,
        Some(&lock),
    )
    .unwrap();
    assert_eq!(f.versions_calls, 0);
    assert_eq!(
        pick(&r, "kit"),
        "1.3.0",
        "the lock beats the fresh choice of 1.2.0"
    );
}

#[test]
fn lock_is_ignored_when_a_requirement_changed() {
    let mut f = Fake::default();
    for v in ["1.2.0", "1.3.0", "1.4.0"] {
        f.add("kit", v, &[]);
    }
    let lock = Lockfile {
        version: 1,
        packages: vec![locked(
            "kit",
            "kit",
            "1.2.0",
            Some("1.2.0"),
            &c("kit@1.2.0"),
        )],
    };
    let m = manifest("koth", &[&git("kit", "kit", "version = \"1.4\"")]);
    let r = resolve(
        &m,
        Path::new("/w/root"),
        &mut |_| Err("no".into()),
        &mut f,
        Some(&lock),
    )
    .unwrap();
    assert!(f.versions_calls > 0);
    assert_eq!(pick(&r, "kit"), "1.4.0");
    // a package missing from the lock also resolves fresh
    let m = manifest("koth", &[&git("kit", "kit", "version = \"1.2\"")]);
    let r = resolve(
        &m,
        Path::new("/w/root"),
        &mut |_| Err("no".into()),
        &mut f,
        Some(&Lockfile {
            version: 1,
            packages: vec![],
        }),
    )
    .unwrap();
    assert_eq!(pick(&r, "kit"), "1.2.0");
}

#[test]
fn lock_checks_tags() {
    let mut f = Fake::default();
    f.add("kit", "1.2.0", &[]);
    let lock = Lockfile {
        version: 1,
        packages: vec![locked("kit", "kit", "1.2.0", None, &c("kit@1.2.0"))],
    };
    let mut at = |how: &str| {
        let m = manifest("koth", &[&git("kit", "kit", how)]);
        resolve(
            &m,
            Path::new("/w/root"),
            &mut |_| Err("no".into()),
            &mut f,
            Some(&lock),
        )
    };
    assert!(at("tag = \"v1.2.0\"").is_ok());
    assert!(err_text(at("tag = \"v1.3.0\"")).contains("tag v1.3.0 not found"));
    assert_eq!(f.versions_calls, 0);
}

/// A tag that names no version (`beta`) is reused from the lock that records it, without
/// asking upstream; a lock without it, or with another tag, does not say whose its commit is.
#[test]
fn lock_records_tags_that_name_no_version() {
    let old = c("kit@1.2.0");
    let entry = |tags: &[&str]| LockedPackage {
        version: None,
        tags: tags.iter().map(|t| t.to_string()).collect(),
        ..locked("kit", "kit", "1.2.0", None, &old)
    };
    let at = |tags: &[&str], how: &str| {
        let mut f = Fake::default();
        f.add("kit", "1.2.0", &[]);
        let lock = Lockfile {
            version: 2,
            packages: vec![entry(tags)],
        };
        resolve(
            &manifest("koth", &[&git("kit", "kit", how)]),
            Path::new("/w/root"),
            &mut |_| Err("no".into()),
            &mut f,
            Some(&lock),
        )
    };
    // `Fake` has no such tags: only the lock can answer.
    let r = at(&["beta"], "tag = \"beta\"").unwrap();
    assert_eq!(r.packages[0].tags, ["beta"]);
    assert_eq!(r.packages[0].version, None);
    for (tags, how) in [
        (&[][..], "tag = \"beta\""),
        (&["beta"][..], "tag = \"gamma\""),
        (&["beta"][..], "tag = \"v1.0.0-rc.1\""),
    ] {
        assert!(at(tags, how).is_err(), "{tags:?} {how}");
    }
    // A version was asked for instead: chosen fresh, with no tag left.
    let r = at(&["beta"], "version = \"1.2\"").unwrap();
    assert_eq!(pick(&r, "kit"), "1.2.0");
    assert!(r.packages[0].tags.is_empty());
}

/// Two packages ask for `kit` by two tags that were one commit. They no longer are, and
/// another package was added: `kit` stays, as nothing about it was asked to change.
#[test]
fn a_good_lock_answers_where_upstream_no_longer_does() {
    let mut f = Fake::default();
    f.add("kit", "1.2.0", &[]);
    f.add("fx", "1.0.0", &[&git("kit", "kit", "tag = \"rc\"")]);
    f.add("two", "1.0.0", &[]);
    let kit = c("kit@1.2.0");
    let lock = Lockfile {
        version: 2,
        packages: vec![
            LockedPackage {
                version: None,
                tags: vec!["beta".into(), "rc".into()],
                ..locked("kit", "kit", "1.2.0", None, &kit)
            },
            locked("fx", "fx", "1.0.0", Some("1.0.0"), &c("fx@1.0.0")),
        ],
    };
    let fx = git("fx", "fx", "version = \"1.0\"");
    let two = git("two", "two", "version = \"1.0\"");
    let mut with = |tag: &str, more: &[&str]| {
        let kit = git("kit", "kit", &format!("tag = \"{tag}\""));
        let deps: Vec<&str> = [kit.as_str(), fx.as_str()]
            .into_iter()
            .chain(more.iter().copied())
            .collect();
        resolve(
            &manifest("koth", &deps),
            Path::new("/w/root"),
            &mut |_| Err("no".into()),
            &mut f,
            Some(&lock),
        )
    };
    for more in [&[][..], &[two.as_str()]] {
        let r = with("beta", more).unwrap();
        let p = r.packages.iter().find(|p| p.name == "kit").unwrap();
        assert_eq!(p.tags, ["beta", "rc"]);
        assert!(matches!(&p.source, Source::Git { commit, .. } if *commit == kit));
    }
    // Another tag was asked for: upstream has to answer.
    assert!(with("gamma", &[]).is_err());
}

/// A `rev` beside a version whose tag has moved off that commit is refused, with a lock that
/// knows the commit's version as without one: deleting a good lock breaks no project.
#[test]
fn the_lock_does_not_answer_for_a_rev() {
    let mut f = Fake::default();
    f.add("kit", "1.2.0", &[]);
    let old = "ab".repeat(20);
    f.revs.insert("abababab".into(), old.clone());
    f.add("fx", "1.0.0", &[&git("kit", "kit", "rev = \"abababab\"")]);
    let lock = Lockfile {
        version: 1,
        packages: vec![locked("kit", "kit", "1.2.0", Some("1.2.0"), &old)],
    };
    let m = manifest(
        "koth",
        &[
            &git("kit", "kit", "version = \"1.2\""),
            &git("fx", "fx", "version = \"1.0\""),
        ],
    );
    for lock in [None, Some(&lock)] {
        let e = err_text(resolve(
            &m,
            Path::new("/w/root"),
            &mut |_| Err("no".into()),
            &mut f,
            lock,
        ));
        assert!(e.contains("is not a version that satisfies"), "{e}");
    }
}

/// `kit`'s tag has moved since the lock was made, and another package was added: `kit` keeps
/// its commit, and an error over that commit says why it is asked for.
#[test]
fn a_moved_tag_moves_no_package_when_another_is_added() {
    let mut f = Fake::default();
    f.add("kit", "1.2.0", &[]);
    f.add("kit", "1.4.0", &[]);
    f.add("two", "1.0.0", &[]);
    let old = "ab".repeat(20);
    let lock = Lockfile {
        version: 1,
        packages: vec![locked("kit", "kit", "1.2.0", Some("1.2.0"), &old)],
    };
    let two = git("two", "two", "version = \"1.0\"");
    let mut with = |how: &str| {
        let m = manifest("koth", &[&git("kit", "kit", how), &two]);
        resolve(
            &m,
            Path::new("/w/root"),
            &mut |_| Err("no".into()),
            &mut f,
            Some(&lock),
        )
    };
    for how in ["version = \"1.2\"", "tag = \"v1.2.0\""] {
        let e = err_text(with(how));
        assert!(
            e.contains("ababababab") && e.contains("its tag has moved"),
            "{e}"
        );
    }
    // Another version was asked for: the lock's commit is not that one's.
    let r = with("version = \"1.4\"").unwrap();
    let kit = r.packages.iter().find(|p| p.name == "kit").unwrap();
    assert!(
        matches!(&kit.source, Source::Git { commit, .. } if *commit == c("kit@1.4.0")),
        "{kit:?}"
    );
}

#[test]
fn output_does_not_depend_on_order() {
    let build = |descending: bool| {
        let mut f = Fake {
            descending,
            ..Fake::default()
        };
        for v in ["1.0.0", "1.1.0", "1.5.0"] {
            f.add("fx", v, &[]);
        }
        f.add(
            "a",
            "1.0.0",
            &[
                &git("fx", "fx", "version = \"1.1\""),
                &git("b", "b", "version = \"1\""),
            ],
        );
        f.add("b", "1.0.0", &[&git("fx", "fx", "version = \"1.5\"")]);
        f.add("c", "1.0.0", &[&git("fx", "fx", "version = \"1\"")]);
        f
    };
    let deps = [
        git("a", "a", "version = \"1\""),
        git("b", "b", "version = \"1\""),
        git("c", "c", "version = \"1\""),
    ];
    let mut want: Option<Resolution> = None;
    for descending in [false, true] {
        for rot in 0..3 {
            for rev in [false, true] {
                let mut order: Vec<&str> = deps.iter().map(String::as_str).collect();
                order.rotate_left(rot);
                if rev {
                    order.reverse();
                }
                let mut m = manifest("koth", &order);
                m.dependencies.reverse();
                let r = resolve(
                    &m,
                    Path::new("/w/root"),
                    &mut |_| Err("no".into()),
                    &mut build(descending),
                    None,
                )
                .unwrap();
                assert_eq!(pick(&r, "fx"), "1.5.0");
                assert_eq!(*want.get_or_insert_with(|| r.clone()), r);
            }
        }
    }
}
