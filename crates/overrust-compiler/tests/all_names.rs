//! Every name every build writes is a Workshop name (ASCII letters,
//! digits or `_`, not led by a digit, at most 32 of them) and is written
//! once for its kind (subroutines, global variables, player variables):
//! every in-repo program that compiles alone, at the default goal, speed
//! and size, and a program with packages. The in-repo programs include
//! tests/data/names/, whose identifiers are not ASCII or whose names meet
//! (the in-repo programs have none of their own: the third review of the
//! M3-a branch found this test passing on the code it was written
//! against).

use overrust_compiler::goal::Goal;
use overrust_compiler::{FsLoader, MemLoader, Options, PackageInfo, compile};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use std::path::{Path, PathBuf};

const MAX_NAME_LEN: usize = 32;

fn goals() -> [(&'static str, Options); 3] {
    let at = |goal| Options {
        goal,
        ..Options::default()
    };
    [
        ("default", Options::default()),
        ("speed", at(Goal::Speed)),
        ("size", at(Goal::Size)),
    ]
}

fn program(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// What is wrong with the names in `p`: one the Workshop does not take,
/// or one written twice for its kind.
fn name_faults(p: &Program) -> Vec<String> {
    let ok = |n: &str| {
        !n.is_empty()
            && n.len() <= MAX_NAME_LEN
            && !n.as_bytes()[0].is_ascii_digit()
            && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    let mut faults = Vec::new();
    for (kind, names) in [
        ("subroutine", &p.subroutine_names),
        ("global", &p.global_names),
        ("player", &p.player_names),
    ] {
        let names: Vec<&String> = names.iter().flatten().collect();
        for (i, n) in names.iter().enumerate() {
            if !ok(n) {
                faults.push(format!("{kind} `{n}` is not a Workshop name"));
            }
            if names[..i].contains(n) {
                faults.push(format!("{kind} `{n}` is written twice"));
            }
        }
    }
    faults
}

/// Every `.ovr` file of the repository, but builds, the held-out sets
/// and the sets kept for another study.
fn programs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let skip = ["target", "competitors", "out", ".git", "qual", "modequal"];
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !skip.contains(&name.as_str()) && !name.contains("heldout") {
                    stack.push(p);
                }
            } else if name.ends_with(".ovr") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// The output of `f` at each goal it compiles at alone.
fn outputs(f: &Path) -> Vec<(&'static str, Program)> {
    let Ok(src) = std::fs::read_to_string(f) else {
        return Vec::new();
    };
    (goals().into_iter())
        .filter_map(|(goal, opts)| {
            let mut sm = SourceMap::new();
            let root = sm.add(f.to_string_lossy().into_owned(), src.clone());
            let text = compile(&mut sm, root, &FsLoader, opts).output?;
            Some((goal, program(&text)))
        })
        .collect()
}

/// For the files given: how many builds compiled, and the faults of each.
fn faults_of(files: &[PathBuf]) -> (usize, Vec<String>) {
    let mut built = 0;
    let mut faults = Vec::new();
    for f in files {
        for (goal, p) in outputs(f) {
            built += 1;
            for fault in name_faults(&p) {
                faults.push(format!("{} ({goal}): {fault}", f.display()));
            }
        }
    }
    (built, faults)
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/names/{name}.ovr"))
}

#[test]
fn every_name_every_build_writes_is_a_workshop_name_and_written_once() {
    let files = programs();
    for f in ["non_ascii", "clashes"] {
        let at = Path::new("data/names").join(format!("{f}.ovr"));
        assert!(files.iter().any(|p| p.ends_with(&at)), "{f} is not walked");
    }
    let parts = std::thread::available_parallelism().map_or(2, |n| n.get().min(4));
    let chunk = files.len().div_ceil(parts).max(1);
    let (built, faults) = std::thread::scope(|s| {
        let jobs: Vec<_> = (files.chunks(chunk))
            .map(|c| s.spawn(|| faults_of(c)))
            .collect();
        (jobs.into_iter()).fold((0, Vec::new()), |(n, mut all), j| {
            let (k, b) = j.join().expect("no panic");
            all.extend(b);
            (n + k, all)
        })
    });
    assert!(built > 450, "only {built} builds compiled");
    assert!(faults.is_empty(), "{faults:#?}");
}

/// The names of a kind, in order.
fn names(names: &[Option<String>]) -> Vec<&str> {
    names.iter().flatten().map(String::as_str).collect()
}

#[test]
fn the_fixtures_make_the_names_they_are_for() {
    // Not ASCII: F2's subroutines (size), the fields' variables (all).
    for (goal, p) in outputs(&fixture("non_ascii")) {
        assert!(names(&p.global_names).contains(&"box_gre"), "{goal}");
        assert!(names(&p.player_names).contains(&"mine_hhe"), "{goal}");
        if goal == "size" {
            let subs = names(&p.subroutine_names);
            for s in ["caf", "f", "f_1x", "Zhler_add"] {
                assert!(subs.contains(&s), "{subs:?}");
            }
        }
    }
    // Meeting: leaves of both kinds, a method's subroutine and a
    // function's, F2's subroutines (size).
    let built = outputs(&fixture("clashes"));
    assert_eq!(built.len(), 3);
    for (goal, p) in built {
        let (g, pl, subs) = (
            names(&p.global_names),
            names(&p.player_names),
            names(&p.subroutine_names),
        );
        assert!(
            g.contains(&"v_a_b") && g.contains(&"v_a_b_2"),
            "{goal} {g:?}"
        );
        for n in ["w_a_b", "w_a_b_2", "g_gre", "g_gre_2", "g_gre_3"] {
            assert!(pl.contains(&n), "{goal} {pl:?}");
        }
        assert!(
            subs.contains(&"S_m") && subs.contains(&"S_m_2"),
            "{goal} {subs:?}"
        );
        if goal == "size" {
            assert!(subs.contains(&"caf") && subs.contains(&"caf_2"), "{subs:?}");
        }
    }
}

/// `main` with packages, each its name, its dependencies and its source.
fn with_packages(
    main: &str,
    packages: &[(&str, &str)],
    opts: Options,
) -> overrust_compiler::Compilation {
    let mut loader = MemLoader::default();
    for (name, src) in packages {
        let entry = PathBuf::from(format!("deps/{name}/lib.ovr"));
        loader.files.push((entry.clone(), src.to_string()));
        loader.packages.push(PackageInfo {
            name: name.to_string(),
            entry,
            deps: Vec::new(),
        });
    }
    loader.root_deps = packages.iter().map(|p| p.0.to_string()).collect();
    let mut sm = SourceMap::new();
    let root = sm.add("main.ovr", main);
    compile(&mut sm, root, &loader, opts)
}

const LIB: &str = "pub global seen: Number = 0;\n\
    pub struct S { n: Number }\n\
    impl S {\n    #[subroutine]\n    pub fn m(self, k: Number) { seen += self.n * k; }\n}\n\
    #[subroutine]\npub fn tick() { seen += 1; }\n\
    pub fn café(k: Number) { seen += k; small_message(all_players(), format!(\"c {} {}\", k, seen)); \
    small_message(all_players(), format!(\"d {} {}\", k * 2, seen)); }\n\
    pub fn use_s(k: Number) { let s = S { n: 2 }; s.m(k); s.m(k + 1); tick(); tick(); }\n";

const APP: &str = "struct S { n: Number }\n\
    impl S {\n    #[subroutine]\n    fn m(self, k: Number) { lib::seen += self.n * k * 10; }\n}\n\
    #[subroutine]\nfn lib_tick() { lib::seen += 1000; }\n\
    rule \"Join\" on each_player(team: All, player: All) {\n    wait(0.2);\n\
    let z = S { n: 1 };\n    z.m(slot_of(event_player()) + 1);\n    z.m(slot_of(event_player()) + 2);\n\
    lib::use_s(slot_of(event_player()));\n\
    lib::café(slot_of(event_player()) + 3);\n    lib::café(slot_of(event_player()) + 4);\n\
    lib_tick();\n    lib_tick();\n    small_message(all_players(), format!(\"{}\", lib::seen));\n}\n";

#[test]
fn a_program_with_packages_writes_each_subroutine_name_once() {
    // Two structs `S`, of the program and of a package, each with a
    // `#[subroutine]` method `m`: both were `S_m`.
    for (goal, opts) in goals() {
        let c = with_packages(APP, &[("lib", LIB)], opts);
        let text = c
            .output
            .unwrap_or_else(|| panic!("{goal}: {:?}", c.diags.list));
        let p = program(&text);
        assert_eq!(name_faults(&p), Vec::<String>::new(), "{goal}");
        let subs = names(&p.subroutine_names);
        for s in ["lib_tick", "lib_tick_2", "S_m", "S_m_2"] {
            assert!(subs.contains(&s), "{goal} {subs:?}");
        }
        // Each is called by its own name.
        for s in ["S_m", "S_m_2"] {
            assert!(text.contains(&format!("Call Subroutine({s})")), "{goal}");
        }
    }
}

#[test]
fn a_package_s_long_name_that_is_not_ascii_is_refused_not_a_crash() {
    // Named `lib_` and the name, cut to 32 bytes inside `ü`: a panic.
    let lib = "pub global abcdefghijklmnopqrstuvwxyzaü: Number = 0;\n\
        pub fn bump() { abcdefghijklmnopqrstuvwxyzaü += 1; }\n";
    let main = "rule \"R\" { wait(0.1); lib::bump(); }\n";
    // Numbered past the program's own name, cut again for `_2`: inside
    // `ü` as well.
    let lib_taken = "pub global abcdefghijklmnopqrstuvwxyü: Number = 0;\n\
        pub fn bump() { abcdefghijklmnopqrstuvwxyü += 1; }\n";
    let main_taken = "global lib_abcdefghijklmnopqrstuvwxyü: Number = 0;\n\
        rule \"R\" { wait(0.1); lib::bump(); lib_abcdefghijklmnopqrstuvwxyü += 1; }\n";
    for (main, lib, opts) in goals()
        .into_iter()
        .flat_map(|(_, o)| [(main, lib, o), (main_taken, lib_taken, o)])
    {
        let c = with_packages(main, &[("lib", lib)], opts);
        assert!(
            c.diags.list.iter().any(|d| d.code == "E0302"),
            "{:?}",
            c.diags.list
        );
    }
}
