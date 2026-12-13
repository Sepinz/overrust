//! `std::entity` (unstable): its glue rules are the same text in the docs
//! page, the example mode and the template, so a copy cannot drift; the
//! template compiles cleanly; and the example mode, with its glue rules,
//! does in the simulator what the docs say (cleanup on death, on leave
//! and on reset).

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const DOCS: &str = "docs/std/entity.md";
const EXAMPLE: &str = "examples/entity/main.ovr";
const TEMPLATE: &str = "docs/std/entity-template.ovr";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel))
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
        .replace("\r\n", "\n")
}

/// The glue rules of the docs page: the `rust` blocks of its "Rules you
/// write" section that start with a numbered comment (`// E1: ...`).
fn documented_glue() -> Vec<String> {
    let docs = read(DOCS);
    let section = docs
        .split("\n## Rules you write\n")
        .nth(1)
        .expect("the docs have a \"Rules you write\" section");
    let section = section.split("\n## ").next().unwrap();
    let mut out = Vec::new();
    let mut rest = section;
    while let Some(at) = rest.find("```rust\n") {
        let body = &rest[at + "```rust\n".len()..];
        let end = body.find("```").expect("a closed block");
        let block = &body[..end];
        if block.starts_with("// E") {
            out.push(block.to_string());
        }
        rest = &body[end + 3..];
    }
    out
}

#[test]
fn the_glue_rules_are_the_same_in_the_docs_the_example_and_the_template() {
    let glue = documented_glue();
    let names: Vec<&str> = glue.iter().map(|b| &b[..b.find(':').unwrap()]).collect();
    assert_eq!(names, ["// E1", "// E2", "// E3", "// E4"], "{glue:#?}");
    for file in [EXAMPLE, TEMPLATE] {
        let src = read(file);
        for block in &glue {
            assert!(
                src.contains(block.as_str()),
                "{file} does not contain this glue rule of {DOCS} verbatim:\n{block}"
            );
        }
        // No glue rule in the file that the docs do not show.
        let in_file = src.matches("rule \"entity: ").count();
        let in_docs: usize = glue
            .iter()
            .map(|b| b.matches("rule \"entity: ").count())
            .sum();
        assert_eq!(in_file, in_docs, "{file}");
    }
}

#[test]
fn the_template_and_the_example_compile_without_a_diagnostic() {
    for file in [TEMPLATE, EXAMPLE] {
        let o = Command::new(EXE)
            .arg("check")
            .arg(root().join(file))
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(
            o.status.success() && out.trim().is_empty() && err.trim().is_empty(),
            "{file}:\n{out}\n{err}"
        );
    }
}

/// Played in the simulator: two players and a dummy bot, a death each, a
/// leave, a respawn, a reset, and an overload. The simulator's `Server
/// Load Average` is a stand-in, so E4 reads a load the probe sets
/// (`observe` is what `update` calls with the game's load).
const PROBE: &str = r#"
global probe_load: Number;
#[test(players: 2, seconds: 30)]
fn probe_entity_example() {
    wait(2);
    let a = players_in_slot(0, Team::Team1);
    let b = players_in_slot(0, Team::Team2);
    assert(!hill_ring.is_none());
    assert(!hill_flag.is_none());
    assert(!a.aura.is_none());
    assert(!b.aura.is_none());
    assert(trails.len() >= 4);
    // E1: a dies; its aura and its trail go, b's stay.
    kill(a, b);
    wait(0.1);
    assert(a.aura.is_none());
    assert(!b.aura.is_none());
    trails.release(b);
    assert_eq(trails.len(), 0);
    // The ring, the flag and b's aura.
    assert_eq(entity_count(), 3);
    // E2: b dies too; a bot joins, leaves a trail, and leaves.
    kill(b, a);
    wait(0.1);
    assert_eq(trails.len(), 0);
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(5, 0, 5), vector(0, 0, 1));
    wait(1.2);
    assert(trails.len() >= 2);
    destroy_dummy_bot(Team::Team2, 3);
    wait(0.3);
    assert(!sweep);
    assert_eq(trails.len(), 0);
    assert_eq(entity_count(), 2);
    // E3: back in play, then a reset.
    respawn(a);
    respawn(b);
    wait(2);
    assert(trails.len() >= 4);
    reset_requested = true;
    wait(0.016);
    assert(!reset_requested);
    assert(trails.len() <= 2);
    // E4: overloaded, the trails stop (`load.allows(0)`); calm, they go on.
    wait(1);
    probe_load = 300;
    wait(1);
    assert_eq(load.level(), 2);
    let n = trails.len();
    wait(1.5);
    assert_eq(trails.len(), n);
    probe_load = 0;
    wait(1);
    assert(load.is_calm());
    wait(1.5);
    assert(trails.len() > n);
}
"#;

/// The example with E4 reading the probe's load.
fn probed_example() -> String {
    let src = read(EXAMPLE);
    let from = "load.update(180, 240, 20);";
    assert!(src.contains(from), "E4 has changed: update the probe");
    src.replace(from, "load.observe(probe_load, 180, 240, 20);")
}

#[test]
fn the_example_cleans_up_on_death_leave_and_reset_in_the_simulator() {
    let src = probed_example() + PROBE;
    let p = std::env::temp_dir().join(format!("overrust-std-entity-{}.ovr", std::process::id()));
    std::fs::write(&p, src).unwrap();
    let o = Command::new(EXE).arg("test").arg(&p).output().unwrap();
    let _ = std::fs::remove_file(&p);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success() && out.contains("test result: ok. 1 passed"),
        "{out}\n{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn without_the_sweep_a_leavers_trail_stays_in_the_pool() {
    // The probe's E2 check is not met by the game's own leave: take the
    // sweep away and the bot's entries stay.
    let src = probed_example().replace("    trails.release_gone();\n", "");
    let probe = r#"
global probe_load: Number;
#[test(players: 0)]
fn probe_no_sweep() {
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(5, 0, 5), vector(0, 0, 1));
    wait(1.2);
    let n = trails.len();
    assert(n >= 2);
    destroy_dummy_bot(Team::Team2, 3);
    wait(0.3);
    assert_eq(trails.len(), n);
}
"#;
    let p = std::env::temp_dir().join(format!(
        "overrust-std-entity-nosweep-{}.ovr",
        std::process::id()
    ));
    std::fs::write(&p, src + probe).unwrap();
    let o = Command::new(EXE).arg("test").arg(&p).output().unwrap();
    let _ = std::fs::remove_file(&p);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(
        o.status.success() && out.contains("test result: ok. 1 passed"),
        "{out}\n{}",
        String::from_utf8_lossy(&o.stderr)
    );
}
