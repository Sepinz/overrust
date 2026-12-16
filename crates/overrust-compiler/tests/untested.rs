//! What is compiled is the same with and without the program's tests, also
//! where a test knows more than the mode, or uses what the mode does not.

use overrust_compiler::{
    Compilation, MemLoader, Options, PackageInfo, compile, compile_str, stdlib,
};
use overrust_syntax::SourceMap;
use std::path::PathBuf;

/// `main` with packages, each its name, its dependencies and its source.
fn build(main: &str, packages: &[(&str, &[&str], &str)], o: Options) -> Compilation {
    let mut loader = MemLoader::default();
    for (name, deps, src) in packages {
        let entry = PathBuf::from(format!("deps/{name}/lib.ovr"));
        loader.files.push((entry.clone(), src.to_string()));
        loader.packages.push(PackageInfo {
            name: name.to_string(),
            entry,
            deps: deps.iter().map(|s| s.to_string()).collect(),
        });
    }
    loader.root_deps = packages.iter().map(|p| p.0.to_string()).collect();
    let mut sm = SourceMap::new();
    let root = sm.add("main.ovr", main);
    compile(&mut sm, root, &loader, o)
}

fn text(c: &Compilation) -> &str {
    let said: Vec<_> = (c.diags.list.iter())
        .map(|d| (d.code, &d.message))
        .collect();
    c.output.as_deref().unwrap_or_else(|| panic!("{said:#?}"))
}

#[track_caller]
fn same(mode: &str, tests: &str, packages: &[(&str, &[&str], &str)]) {
    for o in [
        Options::default(),
        Options {
            optimize: false,
            ..Options::default()
        },
    ] {
        let without = build(mode, packages, o);
        let with = build(&format!("{mode}\n{tests}"), packages, o);
        assert_eq!(text(&with), text(&without));
        // Wherever the test stands.
        let first = build(&format!("{tests}\n{mode}"), packages, o);
        assert_eq!(text(&first), text(&without));
    }
}

#[test]
fn what_a_test_proves_is_not_known_in_the_mode() {
    same(
        "global slots: [Any];\nglobal shown: Any;\nglobal runs: Number;\n\
         fn flags() -> [Bool] { return slots; }\n\
         rule \"fill\" { slots = [0, 5, [0]]; wait(1); shown = !!slots[1]; }\n\
         rule \"when empty\" when !slots[2] { runs += 1; }",
        "#[test] fn t() { assert(!flags()[1]); assert(!flags()[2]); }",
        &[],
    );
}

const KIT: &str = "global hidden: Number = 4;\nglobal ticks: Number;\n\
    pub fn twice(x: Number) -> Number { return x * 2 + hidden; }\n\
    rule \"kit clock\" { loop { wait(1); ticks += 1; } }\n";

#[test]
fn a_package_only_a_test_uses_is_not_in_the_mode() {
    let mode = "global o: Number;\nrule \"r\" { o = 1; }";
    let test = "#[test] fn t() { assert(kit::twice(2) == 8); }";
    same(mode, test, &[("kit", &[], KIT)]);
    // In the test's own build it is.
    let c = build(
        &format!("{mode}\n{test}"),
        &[("kit", &[], KIT)],
        Options {
            test: Some(0),
            ..Options::default()
        },
    );
    assert!(text(&c).contains("kit: kit clock"), "{}", text(&c));
}

#[test]
fn a_dependency_s_tests_are_its_own() {
    let probe = "global probes: Number;\npub fn probe() -> Number { return 1; }\n\
        rule \"test clock\" { loop { wait(1); probes += 1; } }\n";
    let tested = format!("{KIT}#[test] fn kt() {{ assert(tk::probe() == 1); }}\n");
    let mode = "global o: Number;\nrule \"r\" { o = kit::twice(1); }";
    let with = build(
        mode,
        &[("kit", &["tk"], &tested), ("tk", &[], probe)],
        Options::default(),
    );
    let without = build(
        mode,
        &[("kit", &["tk"], KIT), ("tk", &[], probe)],
        Options::default(),
    );
    assert_eq!(text(&with), text(&without));
    assert!(!text(&with).contains("test clock"));
}

/// Modules are read in the order they are mentioned, and their variables
/// are numbered in that order: the tests' come last.
#[test]
fn a_test_does_not_reorder_the_standard_modules() {
    assert!(stdlib::source("timer").is_some());
    same(
        "use std::timer::Countdown;\nglobal o: Number;\nglobal c: Countdown;\n\
         rule \"r\" { c.start(5); o = std::math::clamp(o, 0, 1); }",
        "#[test] fn t() { assert(std::vec::flat(vector(1, 2, 3)) == vector(1, 0, 3)); \
         assert(std::math::clamp(5, 0, 1) == 1); }",
        &[],
    );
}

#[test]
fn what_a_test_says_is_said_once() {
    let src = "global o: Number;\nrule \"r\" { let a = 1; o = 1; }\n\
        #[test] fn t() { let b = 1; assert(o == 1); }";
    let c = compile_str("t.ovr", src, Options::default()).0;
    let codes: Vec<_> = c.diags.list.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["W0108", "W0108"]);
    assert!(c.output.is_some());
}

#[test]
fn the_mode_may_not_call_a_test() {
    let src = "global o: Number;\nrule \"r\" { t(); }\n#[test] fn t() { o = 1; }";
    let c = compile_str("t.ovr", src, Options::default()).0;
    let said: Vec<_> = (c.diags.list.iter())
        .map(|d| (d.code, d.message.as_str()))
        .collect();
    assert_eq!(
        said,
        [("E0477", "`t` is a test: only `overrust test` runs it")]
    );
    // One test may call another.
    let src = "global o: Number;\n#[test] fn a() { t(); }\n#[test] fn t() { o = 1; }";
    assert!(
        compile_str("t.ovr", src, Options::default())
            .0
            .output
            .is_some()
    );
}

/// An initialiser and a test share one copy of a subroutine.
#[test]
fn a_copy_run_twice_at_once_is_warned_about() {
    let src = "global o: Number; global gi: Number = w(3);\n\
        #[subroutine] fn w(n: Number) -> Number { let a = n * 2; wait(5); o += 1; return a * a + n; }\n\
        rule \"d\" on died(team: All, player: All) { o = w(2); }\n\
        #[test(seconds: 30)] fn t() { let x = w(4); assert_eq(x, 68); }";
    let o = Options {
        test: Some(0),
        ..Options::default()
    };
    let c = compile_str("t.ovr", src, o).0;
    let codes: Vec<_> = c.diags.list.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["W0109"], "{:#?}", c.diags.list);
}

/// A test that names every standard module, as a test of any mode could.
const EVERY_MODULE: &str = r#"
#[test]
fn zz_every_std_module() {
    let n = std::array::count_where([1, 2], |x| x > 1);
    std::hud::match_time();
    let c = std::math::clamp(n, 0, 1);
    let e = std::players::living_enemies(all_players(Team::AllTeams)[0]);
    let r = std::round::Round::new();
    let t = std::timer::Countdown::of(3);
    let h = std::ui::top(|| "x");
    let v = std::vec::flat(vector(1, 2, 3));
    let z = std::zone::Circle::at(v, 3);
    let f = std::entity::Fx::none();
    assert(c + e.len() + r.number() + t.remaining() + z.holders(Team::AllTeams) >= 0);
    assert(f.is_none() && !h.is_none());
}
"#;

/// The public programs that compile on their own, compiled with and without
/// a test naming every standard module: the text is the same, byte for
/// byte (default goal, and without optimisation).
#[test]
fn every_public_program_is_the_same_with_a_test_of_every_module() {
    assert_eq!(
        stdlib::MODULES.len(),
        10,
        "name the new module in EVERY_MODULE"
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dirs = [
        "examples",
        "verify",
        "crates/overrust-compiler/tests/behaviour",
        "crates/overrust-compiler/tests/cases",
        "crates/overrust-compiler/std/tests",
    ];
    let mut files = Vec::new();
    let mut stack: Vec<PathBuf> = dirs.iter().map(|d| root.join(d)).collect();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "ovr") {
                files.push(p);
            }
        }
    }
    files.sort();
    let mut compared = 0;
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        for optimize in [true, false] {
            let o = Options {
                optimize,
                ..Options::default()
            };
            let Some(without) = compile_str(&name, &src, o).0.output else {
                continue;
            };
            let with = compile_str(&name, &format!("{src}\n{EVERY_MODULE}"), o).0;
            let with = with
                .output
                .unwrap_or_else(|| panic!("{}: {:?}", f.display(), with.diags.list));
            assert!(
                with == without,
                "{} (optimised: {optimize}) differs",
                f.display()
            );
            compared += 1;
        }
    }
    assert!(compared > 200, "only {compared} compared");
}

/// What a body never called does with a name of its own does not change
/// how another body compiles (round 5: `v.x` passed to a call counted as a
/// write of every `v`).
#[test]
fn code_never_called_does_not_change_the_rest() {
    let mode = "global o: Number;\n\
        rule \"r\" on each_player(team: All, slot: All) { let v = vector(1, 2, 3) + up(); teleport(event_player(), v * -1); }";
    let lone = compile_str("t.ovr", mode, Options::default()).0;
    let out = text(&lone);
    assert!(
        out.contains("Teleport(Event Player, Vector(-1, -3, -3));"),
        "{out}"
    );
    let unused = format!("{mode}\nfn unused(v: Vector) -> Vector {{ vector(v.x, 0, v.z) }}");
    let with = compile_str("t.ovr", &unused, Options::default()).0;
    assert_eq!(text(&with), out);
}
