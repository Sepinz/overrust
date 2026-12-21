//! The variable pool (`--experimental var-pool`, F1a) from source: what it
//! shares, that it leaves test and debugger builds alone, and that the
//! examples behave the same with it in every scenario at every goal.
//! The soundness rules themselves are the unit tests of `varpool`.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
use overrust_compiler::{Compilation, FsLoader, Options, compile, compile_str};
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::ir::Program;
use overrust_workshop::sim::compare::compare;
use overrust_workshop::sim::scenario::ScenarioSet;
use std::path::{Path, PathBuf};

fn on(goal: Goal) -> Options {
    Options {
        goal,
        experimental: Experimental::only("var-pool"),
        ..Options::default()
    }
}

fn off(goal: Goal) -> Options {
    Options {
        goal,
        ..Options::default()
    }
}

fn read(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

fn file(path: &Path, opts: Options) -> Compilation {
    let src = std::fs::read_to_string(path).unwrap();
    let mut sm = SourceMap::new();
    let root = sm.add(path.to_string_lossy().into_owned(), src);
    compile(&mut sm, root, &FsLoader, opts)
}

fn examples() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut out = Vec::new();
    for e in std::fs::read_dir(root).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.push(p.join("main.ovr"));
        } else if p.extension().is_some_and(|x| x == "ovr") {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// Two globals used only as temporaries, in two rules, and one that a HUD
/// shows.
const TEMPS: &str = r#"
global first: Number = 0;
global second: Number = 0;
global shown: Number = 0;

rule "one" {
    wait(1);
    first = random_integer(1, 9);
    small_message(all_players(), format!("{}", first));
}

rule "two" {
    wait(2);
    second = random_integer(1, 9);
    small_message(all_players(), format!("{}", second * 2));
    shown = second;
    create_hud_text(visible_to: all_players(), header: format!("{shown}"));
}
"#;

#[test]
fn source_temporaries_share_and_stats_say_so() {
    let (c, _) = compile_str("t.ovr", TEMPS, on(Goal::Balanced));
    let out = c
        .output
        .clone()
        .unwrap_or_else(|| panic!("{:?}", c.diags.list));
    let p = c.pool.as_ref().expect("the pool ran");
    assert!(p.merged(0) >= 1, "{p:?}\n{out}");
    assert!(out.contains("_pool0"), "{out}");
    // `shown` is read by a HUD: never pooled.
    assert!(
        p.shared[0]
            .iter()
            .all(|s| s.members.iter().all(|m| m.1.as_deref() != Some("shown"))),
        "{p:?}"
    );
    assert!(out.contains("Global.shown"), "{out}");
    // Off: no report, no pooled slot.
    let (c0, _) = compile_str("t.ovr", TEMPS, off(Goal::Balanced));
    assert!(c0.pool.is_none());
    assert!(!c0.output.unwrap().contains("_pool"));
}

/// A test's build and the debugger's build are the same with the flag.
#[test]
fn test_and_debug_builds_are_left_alone() {
    let flagship = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/flagship/main.ovr");
    for (what, f) in [
        (
            "test",
            (|o: Options| Options { test: Some(0), ..o }) as fn(Options) -> Options,
        ),
        ("debug", |o: Options| Options {
            debug_info: true,
            ..o
        }),
    ] {
        let a = file(&flagship, f(off(Goal::Balanced)));
        let b = file(&flagship, f(on(Goal::Balanced)));
        assert!(b.pool.is_none(), "{what}");
        assert!(a.output.is_some(), "{what}: {:?}", a.diags.list);
        assert_eq!(a.output, b.output, "{what}");
    }
}

/// Every example, at every goal, with the pool and without: the same
/// effects at the same ticks in every scenario.
#[test]
fn examples_behave_the_same_with_the_pool() {
    let mut worlds = ScenarioSet::parse("all").unwrap().list();
    for name in ["ffa", "solo", "bots"] {
        if let Some(s) = overrust_workshop::sim::scenario::by_name(name)
            && !worlds.iter().any(|w| w.name == s.name)
        {
            worlds.push(s);
        }
    }
    let mut pooled = 0;
    for path in examples() {
        for goal in [Goal::Balanced, Goal::Speed, Goal::Size] {
            let a = file(&path, off(goal));
            let b = file(&path, on(goal));
            let (Some(x), Some(y)) = (&a.output, &b.output) else {
                panic!("{}: {:?} {:?}", path.display(), a.diags.list, b.diags.list);
            };
            let r = b.pool.as_ref().expect("the pool ran");
            pooled += r.merged(0) + r.merged(1);
            if let Some((w, d)) = compare(&read(x), &read(y), &worlds, 900) {
                panic!("{} at {goal:?}, in {w}: {d}", path.display());
            }
            // The off build is what it was: no pooled slot.
            assert!(!x.contains("_pool"), "{}", path.display());
        }
    }
    assert!(pooled > 0, "the examples gave the pool nothing to share");
}
