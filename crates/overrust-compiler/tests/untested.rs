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

/// An initialiser and a test no longer share one copy of a subroutine:
/// the test runs its own, so nothing is shared and nothing is warned.
#[test]
fn a_test_runs_its_own_copy() {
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
    assert!(codes.is_empty(), "{:#?}", c.diags.list);
    let out = c.output.unwrap();
    assert!(out.contains("Call Subroutine(w_test);"), "{out}");
}

/// A test that names every standard module, as a test of any mode could.
const EVERY_MODULE: &str = r#"
#[test]
fn zz_every_std_module() {
    let n = std::array::count_where([1, 2], |x| x > 1);
    std::hud::match_time();
    let c = std::math::clamp(n, 0, 1);
    let m = std::modifiers::Stack::new();
    let e = std::players::living_enemies(all_players(Team::AllTeams)[0]);
    let r = std::round::Round::new();
    let k = std::stats::Streak::new();
    let t = std::timer::Countdown::of(3);
    let h = std::ui::top(|| "x");
    let v = std::vec::flat(vector(1, 2, 3));
    let z = std::zone::Circle::at(v, 3);
    let f = std::entity::Fx::none();
    assert(c + e.len() + r.number() + k.best() + m.percent() + t.remaining() + z.holders(Team::AllTeams) >= 0);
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
        12,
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

/// In the build that runs a test, the mode's rules are the rules `compile`
/// gives, the same text: the test runs what ships.
#[test]
fn a_test_build_holds_the_mode_that_ships() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut stack = vec![root.clone()];
    let mut files = Vec::new();
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !matches!(
                    n.as_str(),
                    "target" | "competitors" | "out" | ".git" | "node_modules"
                ) {
                    stack.push(p);
                }
            } else if n.ends_with(".ovr") {
                files.push(p);
            }
        }
    }
    files.sort();
    let (mut builds, mut bad) = (0, Vec::new());
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        if !src.contains("#[test") {
            continue;
        }
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let Some(mode) = compile_str(&name, &src, Options::default()).0.output else {
            continue;
        };
        for i in 0.. {
            let o = Options {
                test: Some(i),
                ..Options::default()
            };
            let c = compile_str(&name, &src, o).0;
            let Some(out) = c.output else { break };
            builds += 1;
            if let Some(at) = overrust_compiler::mode_differs(&mode, &out) {
                let f = f.strip_prefix(&root).unwrap().display();
                bad.push(format!("{f} test {i}, {at}"));
            }
        }
    }
    assert!(builds > 20, "only {builds} test builds");
    assert!(bad.is_empty(), "{} of {builds} differ: {bad:#?}", bad.len());
}

/// A declared type is no proof that a value is a Bool: an `Any` can be
/// stored under any type, so `!!x` stays (round 5).
#[test]
fn a_declared_bool_is_not_proof() {
    let head = "global slots: [Any];\nglobal shown: Any;\n";
    for body in [
        "fn flags() -> [Bool] { return slots; }\nrule \"r\" { shown = !!flags()[1]; }",
        "fn one() -> Bool { slots[1] }\nrule \"r\" { shown = !!one(); }",
        "fn id(x: Bool) -> Bool { x }\nrule \"r\" { shown = !!id(slots[1]); }",
        "global b: Bool;\nrule \"r\" { b = slots[1]; shown = !!b; }",
        "struct S { f: Bool }\nrule \"r\" { let s = S { f: slots[1] }; shown = !!s.f; }",
        "rule \"r\" { let a: [Bool] = slots; for x in a { shown = !!x; } }",
        "rule \"r\" { let a: Bool = slots[1]; shown = !!a; }",
    ] {
        let c = compile_str("t.ovr", &format!("{head}{body}"), Options::default()).0;
        let out = text(&c);
        assert!(out.contains("Global.shown = !(!"), "{body}\n{out}");
    }
}

/// `mode_differs` is exact: every planted difference between the mode and
/// a test's build is caught, and the mode with a test's rules and
/// variables added after it is not (round 9; the cases of the round 7
/// review). Nothing real reaches the guard now that a test's build is put
/// together on the frozen mode, so this is what keeps it working.
#[test]
fn mode_differs_catches_every_planted_difference() {
    use overrust_compiler::mode_differs;
    fn rule(name: &str, body: &str) -> String {
        format!(
            "rule(\"{name}\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n{body}\n\t}}\n}}\n"
        )
    }
    fn vars(globals: &[&str], subs: &[&str]) -> String {
        let g: String = (globals.iter().enumerate())
            .map(|(i, n)| format!("\t\t{i}: {n}\n"))
            .collect();
        let s: String = (subs.iter().enumerate())
            .map(|(i, n)| format!("\t{i}: {n}\n"))
            .collect();
        format!("variables\n{{\n\tglobal:\n{g}}}\n\nsubroutines\n{{\n{s}}}\n\n")
    }
    let test = rule("test: t", "\t\tGlobal.t = 1;");
    let rules = [
        rule(
            "a",
            "\t\tGlobal._tmp0 = 1;\n\t\tGlobal._tmp1 = 2;\n\t\tCall Subroutine(_outline0);",
        ),
        rule("b", "\t\tGlobal.x = Global._tmp0;\n\t\tGlobal._score1 = 5;"),
        rule("_outline0", "\t\tGlobal.x = 1;"),
        rule("_outline1", "\t\tGlobal.x = 2;"),
    ];
    let globals = ["_tmp0", "_tmp1", "x", "_score1"];
    let subs = ["_outline0", "_outline1"];
    let mode = format!("{}{}", vars(&globals, &subs), rules.join("\n"));
    // The test's build: the mode, then the test's variables and rule.
    let mut more = globals.to_vec();
    more.push("t");
    let mut more_subs = subs.to_vec();
    more_subs.push("copy");
    let same = format!("{}{}\n{test}", vars(&more, &more_subs), rules.join("\n"));
    assert_eq!(mode_differs(&mode, &same), None);
    let planted = |what: &str, build: String| {
        assert!(
            mode_differs(&mode, &build).is_some(),
            "not caught: {what}\n{build}"
        );
    };
    planted(
        "a changed constant",
        same.replacen("Global.x = 1;", "Global.x = 3;", 1),
    );
    let mut swapped = rules.clone();
    swapped.swap(2, 3);
    planted(
        "another rule order",
        format!("{}{}\n{test}", vars(&more, &more_subs), swapped.join("\n")),
    );
    planted(
        "another outline called",
        same.replacen(
            "Call Subroutine(_outline0);",
            "Call Subroutine(_outline1);",
            1,
        ),
    );
    planted(
        "another temporary read",
        same.replacen("Global.x = Global._tmp0;", "Global.x = Global._tmp1;", 1),
    );
    planted(
        "another user global",
        same.replacen("Global._score1 = 5;", "Global._score2 = 5;", 1),
    );
    planted(
        "a changed variables block",
        same.replacen("\t\t3: _score1\n", "\t\t3: _score2\n", 1),
    );
    planted(
        "a changed subroutines block",
        same.replacen("\t1: _outline1\n", "\t1: _outline2\n", 1),
    );
    planted(
        "a variable moved",
        same.replacen(
            "\t\t0: _tmp0\n\t\t1: _tmp1\n",
            "\t\t0: _tmp1\n\t\t1: _tmp0\n",
            1,
        ),
    );
    planted(
        "no test rule",
        format!("{}{}", vars(&more, &more_subs), rules.join("\n")),
    );
    planted(
        "a test rule before the mode's",
        format!("{}{test}\n{}", vars(&more, &more_subs), rules.join("\n")),
    );
}

/// A `let` written in a nested block of its own body (a loop, an `if`, a
/// `while`, after a closure read it) stays a variable: "its body" is the
/// whole rule or function, not the innermost block.
#[test]
fn a_let_written_in_a_nested_block_stays_a_variable() {
    let head = "global o: Any;\nglobal arr: [Number] = [1, 2];\n";
    // In the cases marked `true`, `copy-coalesce` writes `o` in the
    // variable's place, or `tmp-forward` the value: seen without the two.
    for (body, alone) in [
        (
            "rule \"r\" { let v = 3; for x in arr { v += x; } o = v; }",
            false,
        ),
        (
            "rule \"r\" { let v = 3; if arr.len() > 1 { v = 7; } o = v; }",
            true,
        ),
        (
            "rule \"r\" { let v = 3; while arr.len() > 5 { if true { v = 9; } } o = v; }",
            false,
        ),
        (
            "rule \"r\" { let v = 3; o = arr.map(|x| x + v); v = 4; o = v; }",
            true,
        ),
        (
            "fn f() -> Number { let v = 3; for x in arr { if x > 1 { v = x; } } v }\nrule \"r\" { o = f(); }",
            false,
        ),
    ] {
        let mut opts = Options::default();
        if alone {
            let passes = opts.passes.without("copy-coalesce");
            opts.passes = passes.without("tmp-forward");
        }
        let c = compile_str("t.ovr", &format!("{head}{body}"), opts).0;
        let out = text(&c);
        assert!(
            !out.contains("Global.o = 3;") && !out.contains("+ 3)"),
            "{body}\n{out}"
        );
        assert!(out.contains("Global.o = Global._tmp"), "{body}\n{out}");
    }
}
