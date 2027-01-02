//! Packages (v0.7): names across packages, `pub`, what a dependency costs,
//! and that a program using a package behaves exactly like the same
//! program written in one file.

use overrust_compiler::{Compilation, MemLoader, Options, PackageInfo, compile, compile_str};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::by_name;
use overrust_workshop::sim::{Outcome, simulate};
use std::path::PathBuf;

/// A dependency: its name, the packages it uses, and its files (the first
/// is its entry).
struct Dep<'a> {
    name: &'a str,
    deps: &'a [&'a str],
    files: &'a [(&'a str, &'a str)],
}

fn build(main: &str, root_deps: &[&str], deps: &[Dep]) -> Compilation {
    let mut loader = MemLoader::default();
    for d in deps {
        for (f, src) in d.files {
            loader.files.push((
                PathBuf::from(format!("deps/{}/{f}", d.name)),
                src.to_string(),
            ));
        }
        loader.packages.push(PackageInfo {
            name: d.name.to_string(),
            entry: PathBuf::from(format!("deps/{}/{}", d.name, d.files[0].0)),
            deps: d.deps.iter().map(|s| s.to_string()).collect(),
        });
    }
    loader.root_deps = root_deps.iter().map(|s| s.to_string()).collect();
    let mut sm = SourceMap::new();
    let root = sm.add("main.ovr", main);
    compile(&mut sm, root, &loader, Options::default())
}

fn ok(c: &Compilation) -> &str {
    let errs: Vec<String> = c
        .diags
        .list
        .iter()
        .map(|d| format!("{} {}", d.code, d.message))
        .collect();
    c.output
        .as_deref()
        .unwrap_or_else(|| panic!("did not compile: {errs:#?}"))
}

fn codes(c: &Compilation) -> Vec<&str> {
    c.diags
        .list
        .iter()
        .filter(|d| d.code.starts_with('E'))
        .map(|d| d.code)
        .collect()
}

/// An enum enters the item table after the variables are sorted into plain
/// ones and structs, so an imported struct of its name answered for it.
#[test]
fn an_enum_hides_an_imported_struct_of_its_name() {
    let src = |imports: &str, name: &str| {
        format!(
            "{imports}\nenum {name} {{ A, B }}\nstruct Held {{ it: {name} }}\n\
             global s: {name};\nglobal all: Array<{name}>;\nglobal held: Held;\nplayer mine: {name};\n\
             fn next(x: {name}) -> {name} {{ if x == {name}::A {{ {name}::B }} else {{ {name}::A }} }}\n\
             rule \"r\" {{ s = next(s); all.push(s); held.it = {name}::B; host_player().mine = {name}::B; }}\n"
        )
    };
    for (imports, name) in [
        ("use std::timer::*;", "Cooldown"),
        ("use std::round::*;", "Stage"),
    ] {
        let (with, without) = (src(imports, name), src("", name));
        let of = |x: &str| ok(&compile_str("main.ovr", x, Options::default()).0).to_string();
        assert_eq!(of(&with), of(&without), "{name}");
    }
}

const KIT: &str = r#"
pub global state: Number = 0;
global hidden: Number = 0;
pub player score: Number = 0;
pub enum Mode { Idle, Run }
pub const STEP: Number = 2;

/// Counts up by `STEP`; only `state` is touched.
pub fn bump() {
    state += STEP;
}
pub fn twice(x: Number) -> Number { helper(x) * 2 }
fn helper(x: Number) -> Number { x + hidden }

#[subroutine]
pub fn announce(p: Player) {
    small_message(p, "kit");
}

rule "Tick" {
    loop {
        wait(1);
        hidden += 1;
    }
}
"#;

fn kit() -> Dep<'static> {
    Dep {
        name: "kit",
        deps: &[],
        files: &[("lib.ovr", KIT)],
    }
}

#[test]
fn a_dependency_s_items_are_reached_by_path_or_use_and_keep_their_own_names() {
    let c = build(
        r#"
use kit::{bump, Mode};
global state: Number = 5;
fn helper(x: Number) -> Number { x - 1 }
rule "main" {
    bump();
    kit::bump();
    state = helper(kit::twice(1)) + kit::STEP;
    if kit::state > 3 { state = Mode::Run as Number; }
}
"#,
        &["kit"],
        &[kit()],
    );
    let out = ok(&c);
    // Both `state`s and both `helper`s exist side by side.
    assert!(out.contains("Global.kit_state"), "{out}");
    assert!(out.contains("Global.state = "), "{out}");
    // The program's `helper` subtracts; kit's adds `hidden`.
    assert!(out.contains("- 1"), "{out}");
    // `use kit::...` names the package, so its rule runs, under its name.
    assert!(out.contains("rule(\"kit: Tick\")"), "{out}");
}

#[test]
fn only_pub_items_can_be_used_from_outside() {
    let c = build("rule \"r\" { let x = kit::helper(1); }", &["kit"], &[kit()]);
    assert_eq!(codes(&c), ["E0512"]);
    let c = build(
        "use kit::hidden;\nrule \"r\" { hidden = 1; }",
        &["kit"],
        &[kit()],
    );
    assert_eq!(codes(&c), ["E0512"]);
    let c = build("rule \"r\" { kit::bumpp(); }", &["kit"], &[kit()]);
    assert_eq!(codes(&c), ["E0513"]);
    assert!(c.diags.list[0].help.iter().any(|h| h.contains("kit::bump")));
}

#[test]
fn a_package_the_program_does_not_depend_on_is_unknown() {
    // `fx` exists, but the program's manifest does not list it.
    let fx = Dep {
        name: "fx",
        deps: &[],
        files: &[("lib.ovr", "pub fn f() -> Number { 1 }")],
    };
    let c = build(
        "rule \"r\" { let x = fx::f(); }\nuse fx::f;",
        &["kit"],
        &[kit(), fx],
    );
    assert_eq!(codes(&c), ["E0510", "E0510"]);
}

#[test]
fn an_item_named_as_a_package_wins_and_a_path_through_it_says_so() {
    // The program's own `kit` wins in paths: an enum's variants and a
    // struct's functions are reached through it.
    let c = build(
        "enum kit { A, B }\nglobal x: Number = 0;\nrule \"r\" { let k = kit::B; if k == kit::A { x += 1; } }",
        &["kit"],
        &[kit()],
    );
    ok(&c);
    let c = build(
        "struct kit { n: Number }\nimpl kit { fn two() -> Number { 2 } }\nglobal x: Number = 0;\nrule \"r\" { x += kit::two(); }",
        &["kit"],
        &[kit()],
    );
    ok(&c);
    // A path to the package's item says that the struct is in the way,
    // not that there is no package `kit`.
    for main in [
        "struct kit { n: Number }\nrule \"r\" { kit::bump(); }",
        "struct kit { n: Number }\nglobal x: Number = 0;\nrule \"r\" { x = kit::STEP; }",
        "struct kit { n: Number }\nuse kit::bump;\nrule \"r\" { bump(); }",
    ] {
        let c = build(main, &["kit"], &[kit()]);
        let said: Vec<(&str, &str)> = c
            .diags
            .list
            .iter()
            .filter(|d| d.code.starts_with('E'))
            .map(|d| (d.code, d.message.as_str()))
            .collect();
        assert_eq!(
            said,
            [(
                "E0510",
                "`kit` here is the struct `kit`, not the package `kit`"
            )],
            "{main}"
        );
    }
    // An enum's path that names no variant: the note says the enum hides
    // the package.
    let c = build(
        "enum kit { A }\nglobal x: Number = 0;\nrule \"r\" { x = kit::STEP; }",
        &["kit"],
        &[kit()],
    );
    assert_eq!(codes(&c), ["E0412"]);
    assert!(
        c.diags.list[0]
            .notes
            .iter()
            .any(|n| n.contains("hides the package `kit`")),
        "{:?}",
        c.diags.list[0]
    );
    let c = build(
        "global kit: Number = 0;\nrule \"r\" { kit::bump(); }",
        &["kit"],
        &[kit()],
    );
    assert_eq!(
        c.diags.list[0].message,
        "`kit` here is the global variable `kit`, not the package `kit`"
    );
}

/// The E0510 and E0412 diagnostics: code, message, notes.
fn said(c: &Compilation) -> Vec<(&str, &str, Vec<&str>)> {
    c.diags
        .list
        .iter()
        .filter(|d| d.code.starts_with('E') || d.code == "W0103")
        .map(|d| {
            (
                d.code,
                d.message.as_str(),
                d.notes.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

#[test]
fn an_item_named_as_a_package_the_program_does_not_depend_on_says_so() {
    // `lib` depends on `kit`, the program does not: its `struct kit`
    // hides nothing, and `kit::bump()` is a package it cannot reach.
    let lib = Dep {
        name: "lib",
        deps: &["kit"],
        files: &[("lib.ovr", "pub fn go() { kit::bump(); }")],
    };
    let not_here = "the program does not depend on `kit`; lib does";
    let c = build(
        "struct kit { n: Number }\nrule \"r\" { lib::go(); kit::bump(); }",
        &["lib"],
        &[lib, kit()],
    );
    assert_eq!(
        said(&c),
        [("E0510", "no package named `kit`", vec![not_here])]
    );
    let lib = Dep {
        name: "lib",
        deps: &["kit"],
        files: &[("lib.ovr", "pub fn go() { kit::bump(); }")],
    };
    let c = build(
        "enum kit { A }\nglobal x: Number = 0;\nrule \"r\" { lib::go(); x = kit::STEP; }",
        &["lib"],
        &[lib, kit()],
    );
    assert_eq!(
        said(&c),
        [("E0412", "no variant `STEP` in enum `kit`", vec![not_here])]
    );
}

#[test]
fn an_enum_with_data_named_as_a_package_says_it_hides_it() {
    let hides = "the enum `kit` hides the package `kit` in paths where the enum is declared: rename one, or give the package another name in `overrust.toml`";
    let c = build(
        "enum kit { A(Number), B }\nrule \"r\" { kit::bump(); }",
        &["kit"],
        &[kit()],
    );
    assert_eq!(
        said(&c),
        [(
            "E0510",
            "`kit` here is the enum `kit`, not the package `kit`",
            vec![
                "an item named as a package hides that package in paths (`kit::...`) where the item is declared"
            ]
        )]
    );
    let c = build(
        "enum kit { A(Number), B }\nglobal x: Number = 0;\nrule \"r\" { let k = kit::C; }",
        &["kit"],
        &[kit()],
    );
    assert_eq!(
        said(&c),
        [("E0412", "no variant `C` in enum `kit`", vec![hides])]
    );
    // Without packages, a variant that is not there is as before, and a
    // call to one is no statement without effect (W0103) as well.
    let c = compile_str(
        "main.ovr",
        "enum E { A(Number), B }\nrule \"r\" { E::C(1); }",
        Options::default(),
    )
    .0;
    assert_eq!(said(&c), [("E0412", "no variant `C` in enum `E`", vec![])]);
}

#[test]
fn a_program_without_dependencies_has_no_packages() {
    let c = compile_str(
        "main.ovr",
        "rule \"r\" { kit::bump(); }",
        Options::default(),
    )
    .0;
    assert_eq!(codes(&c), ["E0510"]);
}

#[test]
fn imports_may_not_hide_the_package_s_own_items() {
    let c = build(
        "use kit::bump;\nfn bump() {}\nrule \"r\" { bump(); }",
        &["kit"],
        &[kit()],
    );
    assert_eq!(codes(&c), ["E0514"]);
    let c = build(
        "use kit::bump as go;\nfn bump() {}\nrule \"r\" { go(); bump(); }",
        &["kit"],
        &[kit()],
    );
    ok(&c);
}

#[test]
fn a_dependency_costs_nothing_until_it_is_used() {
    let alone = compile_str(
        "main.ovr",
        "global g: Number = 0;\nrule \"r\" { g = 1; }",
        Options::default(),
    )
    .0;
    let with = build(
        "global g: Number = 0;\nrule \"r\" { g = 1; }",
        &["kit"],
        &[kit()],
    );
    assert_eq!(
        ok(&with),
        ok(&alone),
        "an unused dependency changed the output"
    );
    assert_eq!(with.counts.elements, alone.counts.elements);
}

#[test]
fn only_what_the_program_reaches_is_kept() {
    // `twice` reads `hidden` through `helper`; `state`, `score` and the
    // subroutine are never reached. The rule runs (the package is used).
    let c = build(
        "global g: Number = 0;\nrule \"r\" { g = kit::twice(3); }",
        &["kit"],
        &[kit()],
    );
    let out = ok(&c);
    assert!(out.contains("kit_hidden"), "{out}");
    for gone in ["kit_state", "kit_score", "kit_announce"] {
        assert!(!out.contains(gone), "{gone} was kept:\n{out}");
    }
    // A subroutine is kept once something calls it.
    let c = build(
        "rule \"r\" on joined { kit::announce(event_player()); }",
        &["kit"],
        &[kit()],
    );
    assert!(ok(&c).contains("kit_announce"));
}

#[test]
fn a_dependency_may_not_pin_slots_or_carry_settings() {
    let bad = Dep {
        name: "bad",
        deps: &[],
        files: &[(
            "lib.ovr",
            "#[index(3)] pub global x: Number = 0;\nsettings { }\n",
        )],
    };
    let c = build("use bad::x;\nrule \"r\" { x = 1; }", &["bad"], &[bad]);
    let mut got = codes(&c);
    got.sort();
    assert_eq!(got, ["E0516", "E0517"]);
}

#[test]
fn packages_use_their_own_dependencies_and_files() {
    let base = Dep {
        name: "base",
        deps: &[],
        files: &[("lib.ovr", "pub fn one() -> Number { 1 }")],
    };
    let mid = Dep {
        name: "mid",
        deps: &["base"],
        files: &[
            (
                "lib.ovr",
                "mod more;\npub fn two() -> Number { base::one() + more() }",
            ),
            ("more.ovr", "fn more() -> Number { 1 }"),
        ],
    };
    let c = build(
        "global g: Number = 0;\nrule \"r\" { g = mid::two(); }",
        &["mid"],
        &[base, mid],
    );
    assert!(ok(&c).contains("Global.g = 2"), "{}", ok(&c));
    // The program itself may not reach `base`: it does not depend on it.
    let base = Dep {
        name: "base",
        deps: &[],
        files: &[("lib.ovr", "pub fn one() -> Number { 1 }")],
    };
    let mid = Dep {
        name: "mid",
        deps: &["base"],
        files: &[("lib.ovr", "pub fn two() -> Number { 2 }")],
    };
    let c = build(
        "rule \"r\" { let x = base::one(); }",
        &["mid"],
        &[base, mid],
    );
    assert_eq!(codes(&c), ["E0510"]);
}

#[test]
fn locals_still_shadow_imported_items() {
    let c = build(
        "use kit::STEP;\nglobal g: Number = 0;\nrule \"r\" { let STEP = 7; g = STEP; }",
        &["kit"],
        &[kit()],
    );
    assert!(ok(&c).contains("Global.g = 7"), "{}", ok(&c));
}

fn run(text: &str) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, &by_name("skirmish").unwrap().config(625))
}

/// The same mode as a package and as one file: the game sees the same
/// actions at the same ticks, and the variables end with the same values.
#[test]
fn a_program_with_a_package_behaves_like_the_same_program_in_one_file() {
    let lib = r#"
pub global left: Number = 0;
pub player hits: Number = 0;
pub fn start(seconds: Number) { left = seconds; }
pub fn running() -> Bool { left > 0 }
pub fn hit(p: Player) { p.hits += 1; }
rule "Countdown" {
    loop {
        wait(1);
        if left > 0 { left -= 1; }
    }
}
"#;
    let packaged = build(
        r#"
use timer::{start, running, hit, hits};
global rounds: Number = 0;
rule "Begin" { start(3); }
rule "Each" on joined {
    hit(event_player());
    if running() { rounds += event_player().hits; }
}
"#,
        &["timer"],
        &[Dep {
            name: "timer",
            deps: &[],
            files: &[("lib.ovr", lib)],
        }],
    );
    let flat = compile_str(
        "main.ovr",
        r#"
global timer_left: Number = 0;
player timer_hits: Number = 0;
global rounds: Number = 0;
rule "Begin" { timer_left = 3; }
rule "Each" on joined {
    event_player().timer_hits += 1;
    if timer_left > 0 { rounds += event_player().timer_hits; }
}
rule "timer: Countdown" {
    loop {
        wait(1);
        if timer_left > 0 { timer_left -= 1; }
    }
}
"#,
        Options::default(),
    )
    .0;
    let (a, b) = (run(ok(&packaged)), run(ok(&flat)));
    assert_eq!(a.effects.len(), b.effects.len());
    for (x, y) in a.effects.iter().zip(&b.effects) {
        assert!(x.same(y), "{} against {}", x.describe(), y.describe());
    }
    let mut ga = a.globals.clone();
    let mut gb = b.globals.clone();
    ga.sort_by(|x, y| x.0.cmp(&y.0));
    gb.sort_by(|x, y| x.0.cmp(&y.0));
    assert_eq!(ga.len(), gb.len());
    for ((n, x), (m, y)) in ga.iter().zip(&gb) {
        assert_eq!(n, m);
        assert!(x.same(y), "{n}: {x} against {y}");
    }
    assert_eq!(packaged.counts.elements, flat.counts.elements);
}

/// A package's own rules and initial values call its subroutines too.
#[test]
fn a_package_s_callers_of_a_subroutine_count() {
    let lib = r#"
pub global total: Number = 0;
pub global first: Number = z(7);
#[subroutine] pub fn z(n: Number) -> Number { let a = n * 2; wait(0.1); total += a; return a + n; }
pub fn given(x: Number = z(5)) -> Number { return x; }
rule "Lib" on died(team: All, player: All) { total = z(2); }
"#;
    let main = r#"
use lib::{z, given, total, first};
global a: Number; global b: Number;
rule "Main" { wait(1); a = given() + first * 100; b = z(2); }
rule "Left" on left(team: All, player: All) { total = z(2); }
"#;
    let c = build(
        main,
        &["lib"],
        &[Dep {
            name: "lib",
            deps: &[],
            files: &[("lib.ovr", lib)],
        }],
    );
    let mut d = Diagnostics::new();
    let prog = parse_workshop(ok(&c), 0, &mut d);
    let o = simulate(&prog, &Default::default());
    let of = |n: &str| (o.globals.iter().find(|g| g.0.ends_with(n))).map(|g| g.1.to_string());
    assert_eq!(of("a").as_deref(), Some("2115"), "{}", ok(&c));
    assert_eq!(of("b").as_deref(), Some("6"));
}

/// `use a::*` brought in what `a` keeps to itself as well.
#[test]
fn a_glob_brings_in_only_what_is_pub() {
    let a = || Dep {
        name: "a",
        deps: &[],
        files: &[(
            "lib.ovr",
            "enum Mark { X, Y }\nstruct Inner { v: Number }\ntrait Sized2 { fn size(self) -> Number; }\n\
             global secret: Number = 4;\nplayer kept: Number;\nfn hidden(x: Number) -> Number { x + secret }\n\
             pub fn open(p: Player) -> Number { if Mark::X == Mark::Y { p.kept } else { hidden(2) } }\n",
        )],
    };
    for (code, item, body) in [
        ("E0443", "", "o = hidden(1);"),
        ("E0410", "", "o = secret;"),
        ("E0410", "", "secret = 1;"),
        ("E0413", "", "o = if Mark::X == Mark::X { 1 } else { 2 };"),
        ("E0330", "", "let i = Inner { v: 1 };"),
        ("E0301", "global m: Mark;\n", "o = 1;"),
        (
            "E0542",
            "fn f<T: Sized2>(x: T) -> Number { 1 }\n",
            "o = f(1);",
        ),
        ("E0420", "", "o = host_player().kept;"),
        ("E0477", "", "host_player().kept = 1;"),
        ("E0484", "", "for global secret in 0..3 { }"),
        ("E0440", "", "o = Inner::make(1);"),
    ] {
        let main = format!("use a::*;\nglobal o: Number;\n{item}rule \"r\" {{ {body} }}\n");
        let c = build(&main, &["a"], &[a()]);
        let first = (c.diags.list.first()).unwrap_or_else(|| panic!("accepted: {item}{body}"));
        assert_eq!(first.code, code, "{body}: {}", first.message);
        assert!(
            first.notes.iter().any(|n| n.contains("private to `a`")),
            "{body}: {} {:?}",
            first.message,
            first.notes
        );
    }
    // Nor is one suggested for a misspelt name.
    let main = "use a::*;\nglobal o: Number;\nrule \"r\" { o = hiden(1); }\n";
    let c = build(main, &["a"], &[a()]);
    assert_eq!(codes(&c), ["E0443"]);
    assert!(
        c.diags.list[0].help.is_empty(),
        "{:?}",
        c.diags.list[0].help
    );
    ok(&build(
        "use a::*;\nglobal o: Number;\nrule \"r\" { o = open(host_player()); }\n",
        &["a"],
        &[a()],
    ));
}

/// A name the first package keeps to itself hid the second's public one.
#[test]
fn a_private_item_of_one_glob_does_not_hide_a_pub_one_of_another() {
    let private = "enum Mark { X, Y }\nfn two() -> Number { 1 }\npub fn from_a() -> Number { if Mark::X == Mark::Y { 1 } else { two() } }\n";
    let public = "pub struct Mark { v: Number }\nimpl Mark {\n pub fn of(v: Number) -> Self { Mark { v } }\n pub fn get(&self) -> Number { self.v }\n}\npub fn two() -> Number { 2 }\n";
    let of = |first: &str, second: &str| {
        let main = format!(
            "use {first}::*;\nuse {second}::*;\nglobal m: Mark;\nglobal o: Number;\n\
             rule \"r\" {{ m = Mark::of(3); o = m.get() * 100 + two() * 10 + from_a(); }}\n"
        );
        let deps = [("a", [("lib.ovr", private)]), ("b", [("lib.ovr", public)])];
        let deps = deps.each_ref().map(|(name, files)| Dep {
            name,
            deps: &[],
            files,
        });
        let c = build(&main, &["a", "b"], &deps);
        ok(&c).to_string()
    };
    let (ab, ba) = (of("a", "b"), of("b", "a"));
    assert_eq!(ab, ba);
    let o = run(&ab);
    assert_eq!(
        o.globals
            .iter()
            .find(|(n, _)| n == "o")
            .map(|(_, v)| v.to_string()),
        Some("321".into())
    );
}

/// `use` was read only when the program had a package or named `std`.
#[test]
fn a_use_of_no_package_is_an_error_with_and_without_std() {
    for std in ["", "use std::math::clamp;\n"] {
        for (path, help) in [
            ("zone::two", "remove this `use`"),
            ("zone::nothing", "remove this `use`"),
            ("zone::*", "remove this `use`"),
            ("nowhere::two", "overrust.toml"),
        ] {
            let mut loader = MemLoader::default();
            let two = "pub fn two() -> Number { 2 }\n".to_string();
            loader.files.push((PathBuf::from("zone.ovr"), two));
            let mut sm = SourceMap::new();
            let main = format!(
                "mod zone;\n{std}use {path};\nglobal o: Number;\nrule \"r\" {{ o = two(); }}\n\
                 #[test]\nfn t() {{ assert_eq(two(), 2); }}\n"
            );
            let root = sm.add("main.ovr", main);
            let c = compile(&mut sm, root, &loader, Options::default());
            assert_eq!(codes(&c), ["E0510"], "{std}{path}");
            let d = (c.diags.list.iter().find(|d| d.code == "E0510")).expect("E0510");
            assert!(
                d.help.iter().any(|h| h.contains(help)),
                "{path}: {:?}",
                d.help
            );
        }
    }
}

fn two_kits(main: &str, a: &str, b: &str) -> Compilation {
    let deps = [("a", [("lib.ovr", a)]), ("b", [("lib.ovr", b)])];
    let deps = deps.each_ref().map(|(name, files)| Dep {
        name,
        deps: &[],
        files,
    });
    build(main, &["a", "b"], &deps)
}

/// Two `use p::*` lines with one name: the first was meant without a word,
/// so a name a later version of it gained changed what the program does
/// (1.0 audit, A6-1).
#[test]
fn a_name_two_globs_bring_in_is_refused_where_it_is_used() {
    let item = "pub global g: Number;\npub player pl: Number;\npub const C: Number = 1;\npub enum En { A, B }\n\
                pub enum Pay { Some1(Number), No }\npub struct St { v: Number }\npub struct Ge<T> { v: T }\npub trait Tr { fn q(self) -> Number; }\n\
                pub fn f(x: Number) -> Number { x }\n#[subroutine] pub fn sub() { g = 1; }\npub global sv: St;\n";
    let cases = [
        ("", "o = g;"),
        ("", "g = 1;"),
        ("", "g += 1;"),
        ("", "o = host_player().pl;"),
        ("", "host_player().pl = 1;"),
        ("", "o = C;"),
        ("", "o = f(1);"),
        ("", "o = o.f();"),
        ("", "sub();"),
        ("", "start_rule(sub, RuleRestart::RestartRule);"),
        ("", "o = if En::A == En::B { 1 } else { 2 };"),
        (
            "",
            "let p = Pay::Some1(1); if let Pay::Some1(x) = p { o = x; }",
        ),
        ("", "let s = St { v: 1 }; o = s.v;"),
        ("", "let s = Ge { v: 1 }; o = s.v;"),
        ("", "o = sv.v;"),
        ("", "sv.v = 1;"),
        ("", "for global g in 0..3 { }"),
        ("", "for host_player().pl in 0..3 { }"),
        ("global e: Ge<Number>;\n", "o = 1;"),
        ("global e: [En];\n", "o = 1;"),
        ("", "o = [1].map(|x| f(x))[0];"),
        ("fn u(x: St) -> Number { x.v }\n", "o = u(a::St { v: 1 });"),
        ("impl St { fn w(&self) -> Number { self.v } }\n", "o = 1;"),
        ("", "chase_global_var_over_time(g, 1, 2);"),
        ("global e: En;\n", "o = 1;"),
        ("global e: St;\n", "o = 1;"),
        (
            "impl Tr for Number { fn q(self) -> Number { self } }\n",
            "o = 1;",
        ),
        ("fn t<T: Tr>(x: T) -> Number { 1 }\n", "o = 1;"),
    ];
    let mut silent = Vec::new();
    for (items, body) in cases {
        let main =
            format!("use a::*;\nuse b::*;\nglobal o: Number;\n{items}rule \"r\" {{ {body} }}\n");
        let got = two_kits(&main, item, item);
        if !codes(&got).contains(&"E0551") {
            silent.push((items, body, codes(&got).join(" ")));
        }
    }
    assert!(silent.is_empty(), "{silent:#?}");
    // What says which is meant, or means neither.
    for (uses, body) in [
        ("use a::f;\n", "o = f(1);"),
        ("use b::f;\n", "o = f(1);"),
        ("fn f(x: Number) -> Number { x }\n", "o = f(1);"),
        ("", "o = a::f(1) + b::f(1);"),
        ("", "let g = 1; o = g;"),
        (
            "struct Own { g: Number, C: Number }\n",
            "let s = Own { g: 1, C: 2 }; o = s.g + s.C;",
        ),
        ("", "o = 1;"),
        ("use a::*;\n", "o = 1;"),
    ] {
        let main =
            format!("use a::*;\nuse b::*;\n{uses}global o: Number;\nrule \"r\" {{ {body} }}\n");
        let got = two_kits(&main, item, item);
        assert!(codes(&got).is_empty(), "{uses}{body}: {:?}", codes(&got));
    }
}

/// What the standard library gains must not change a program.
#[test]
fn a_package_wins_over_the_standard_library() {
    let kit = "pub fn clamp(a: Number, b: Number, c: Number) -> Number { 777 }\n";
    for uses in [
        "use std::math::*;\nuse a::*;\n",
        "use a::*;\nuse std::math::*;\n",
    ] {
        let main = format!("{uses}global o: Number;\nrule \"r\" {{ o = clamp(5, 1, 3); }}\n");
        let c = two_kits(&main, kit, "");
        assert!(ok(&c).contains("777"), "{uses}{}", ok(&c));
    }
}

/// So no two standard modules may have one name: `use` of both would then
/// refuse a program it did not refuse before.
#[test]
fn no_two_standard_modules_have_one_name() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let mut seen: std::collections::BTreeMap<String, String> = Default::default();
    for f in std::fs::read_dir(dir).unwrap().flatten() {
        let path = f.path();
        if path.extension().is_none_or(|e| e != "ovr") {
            continue;
        }
        let module = path.file_stem().unwrap().to_string_lossy().to_string();
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            let Some(rest) = line.strip_prefix("pub ") else {
                continue;
            };
            let name = (rest
                .split([' ', '(', '<', ':', '=', '{'])
                .filter(|w| !w.is_empty()))
            .find(|w| {
                !matches!(
                    *w,
                    "fn" | "struct" | "enum" | "trait" | "const" | "global" | "player"
                )
            });
            let name = name.unwrap_or_default().to_string();
            if let Some(other) = seen.insert(name.clone(), module.clone()) {
                panic!("`{name}` is in std::{other} and std::{module}");
            }
        }
    }
    assert!(seen.len() > 30, "{}", seen.len());
}
