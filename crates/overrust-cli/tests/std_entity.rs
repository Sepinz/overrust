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
        // A copy inside `/* */` is text, not a rule: compare against the
        // code only.
        let src = without_block_comments(&read(file));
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

/// `src` without its `/* */` comments (nested ones too). Line comments
/// stay: the glue rules' own comments are part of the text compared.
fn without_block_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut depth = 0usize;
    let mut rest = src;
    while !rest.is_empty() {
        if rest.starts_with("/*") {
            depth += 1;
            rest = &rest[2..];
        } else if depth > 0 && rest.starts_with("*/") {
            depth -= 1;
            rest = &rest[2..];
        } else {
            let c = rest.chars().next().unwrap();
            if depth == 0 {
                out.push(c);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// The names of the rules a file compiles to (`rule("...")` in the
/// Workshop text).
fn compiled_rule_names(file: &str) -> Vec<String> {
    let o = Command::new(EXE)
        .arg("compile")
        .arg(root().join(file))
        .output()
        .unwrap();
    assert!(o.status.success(), "{file} does not compile");
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| l.strip_prefix("rule(\"")?.strip_suffix("\")"))
        .map(str::to_string)
        .collect()
}

#[test]
fn every_documented_glue_rule_is_compiled_in_the_example_and_the_template() {
    let names: Vec<String> = documented_glue()
        .iter()
        .flat_map(|b| {
            b.lines()
                .filter_map(|l| l.strip_prefix("rule \"")?.split('"').next())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(names.len(), 5, "{names:?}");
    for file in [EXAMPLE, TEMPLATE] {
        let compiled = compiled_rule_names(file);
        for n in &names {
            assert!(
                compiled.contains(n),
                "{file} compiles to no rule \"{n}\": {compiled:?}"
            );
        }
    }
}

#[test]
fn a_glue_rule_inside_a_block_comment_is_not_counted() {
    let glue = documented_glue();
    let e1 = &glue[0];
    let hidden = format!("/* {e1} */\n");
    assert!(!without_block_comments(&hidden).contains(e1.as_str()));
    let nested = format!("/* /* x */ {e1} */\n");
    assert!(!without_block_comments(&nested).contains(e1.as_str()));
    assert!(without_block_comments(e1).contains(e1.as_str()));
}

/// Rule `name` of `src`, with the comment and attribute lines just above it.
fn rule_block(src: &str, name: &str) -> String {
    let at = src
        .find(&format!("rule \"{name}\""))
        .unwrap_or_else(|| panic!("no rule \"{name}\""));
    let mut start = at;
    for line in src[..at].lines().rev() {
        if line.starts_with("#[") || line.starts_with("//") {
            start -= line.len() + 1;
        } else {
            break;
        }
    }
    let end = at + src[at..].find("\n}\n").expect("a closed rule") + 3;
    src[start..end].to_string()
}

#[test]
fn the_template_has_the_examples_aura_and_trail_rules() {
    // Authors copy the template: its rules that make what the glue rules
    // clean up must be the tested ones, not a looser copy.
    let (example, template) = (read(EXAMPLE), read(TEMPLATE));
    for name in ["Aura", "Trail"] {
        assert_eq!(
            rule_block(&template, name),
            rule_block(&example, name),
            "rule \"{name}\""
        );
    }
}

#[test]
fn destroy_and_discard_issue_no_destroy_of_a_none_handle() {
    // A destroy of Null is not measured (RFC 0001 question 5): every
    // destroy the library issues for a handle is behind `!= Null`.
    let src = "use std::entity::{Fx, Marker, Hud, Handle, discard};\n\
               global r: Fx;\nglobal m: Marker;\nglobal h: Hud;\n\
               rule \"x\" {\n    r.destroy();\n    m.destroy();\n    h.destroy();\n    \
               r = discard(r);\n}\n";
    let p = std::env::temp_dir().join(format!(
        "overrust-std-entity-guard-{}.ovr",
        std::process::id()
    ));
    std::fs::write(&p, src).unwrap();
    let o = Command::new(EXE).arg("compile").arg(&p).output().unwrap();
    let _ = std::fs::remove_file(&p);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{out}");
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    let destroys: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].starts_with("Destroy "))
        .collect();
    assert_eq!(destroys.len(), 4, "{out}");
    for i in destroys {
        assert!(
            lines[i - 1].starts_with("If(") && lines[i - 1].ends_with("!= Null);"),
            "unguarded: {}\n{out}",
            lines[i]
        );
    }
}

/// Runs `overrust check` on `src`: whether it passed, and the output.
fn check_src(tag: &str, src: &str) -> (bool, String) {
    let p = std::env::temp_dir().join(format!(
        "overrust-std-entity-check-{tag}-{}.ovr",
        std::process::id()
    ));
    std::fs::write(&p, src).unwrap();
    let o = Command::new(EXE).arg("check").arg(&p).output().unwrap();
    let _ = std::fs::remove_file(&p);
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.success(), out)
}

#[test]
fn a_wrong_option_type_in_a_shape_helper_is_refused() {
    // The helpers type their option arguments `Any` (E0301); the constant
    // must still be of the option type the creating action wants.
    let head = "use std::entity::{Fx, Marker};\nglobal f: Fx;\nglobal m: Marker;\n";
    let cases = [
        (
            "f = Fx::follow(BeamEffect::GoodBeam, || host_player(), 1, Color::Red);",
            "found `BeamEffect`",
        ),
        (
            "f = Fx::at(Icon::Flag, || vector(0, 0, 0), 1, Color::Red);",
            "found `Icon`",
        ),
        (
            "m = Marker::over(Effect::Ring, || vector(0, 0, 0), Color::Red);",
            "found `Effect`",
        ),
        (
            "f = Fx::beam(Effect::Ring, || vector(0, 0, 0), || vector(0, 1, 0), Color::Red);",
            "found `Effect`",
        ),
        (
            "f = Fx::effect(|| all_players(), Effect::Ring, Color::Red, || vector(0, 0, 0), \
             || 1, IconReevaluation::VisibleToAndPosition);",
            "found `IconReevaluation`",
        ),
        (
            "f = Fx::follow_live(BeamEffect::GoodBeam, || host_player(), || 1, || Color::Red);",
            "found `BeamEffect`",
        ),
        (
            "f = Fx::beam_live(Effect::Ring, || vector(0, 0, 0), || vector(0, 1, 0), || Color::Red);",
            "found `Effect`",
        ),
        (
            "m = Marker::over_live(Effect::Ring, || vector(0, 0, 0), || Color::Red);",
            "found `Effect`",
        ),
        (
            "f = Fx::follow(Effect::GoodAura, || host_player(), 1, Color::Red);",
            "",
        ),
    ];
    for (i, (call, want)) in cases.iter().enumerate() {
        let src = format!("{head}rule \"x\" {{\n    {call}\n}}\n");
        let (ok, out) = check_src(&format!("option-{i}"), &src);
        if want.is_empty() {
            assert!(ok, "{call}\n{out}");
        } else {
            assert!(
                !ok && out.contains("E0451") && out.contains(want),
                "{call}\n{out}"
            );
        }
    }
}

/// The `_live` helpers read the colour (and the radius) again: the closure's
/// text stands in the action, no variable holds it, and the reevaluation
/// includes the colour.
#[test]
fn a_live_shape_helper_keeps_its_colour_expression_in_the_action() {
    let src = "use std::entity::{Fx, Marker};\n\
               global owner: Number;\nglobal size: Number = 4;\nglobal spot: Vector;\n\
               global r: Fx;\nglobal b: Fx;\nglobal m: Marker;\n\
               fn tint() -> Color {\n    if owner == 1 { Color::Red } else { Color::Blue }\n}\n\
               rule \"x\" {\n    \
               r = Fx::follow_live(Effect::Ring, || spot, || size, || tint());\n    \
               b = Fx::beam_live(BeamEffect::GoodBeam, || spot, || vector(0, 5, 0), || tint());\n    \
               m = Marker::over_live(Icon::Flag, || spot, || tint());\n}\n";
    let p = std::env::temp_dir().join(format!(
        "overrust-std-entity-live-{}.ovr",
        std::process::id()
    ));
    std::fs::write(&p, src).unwrap();
    let o = Command::new(EXE).arg("compile").arg(&p).output().unwrap();
    let _ = std::fs::remove_file(&p);
    let out = String::from_utf8_lossy(&o.stdout);
    let tint = "(Global.owner == 1) ? Color(Red) : Color(Blue)";
    for want in [
        format!(
            "Create Effect(All Players(All Teams), Ring, {tint}, Global.spot, Global.size, Visible To Position Radius and Color);"
        ),
        format!(
            "Create Beam Effect(All Players(All Teams), Good Beam, Global.spot, Vector(0, 5, 0), {tint}, Visible To Position Radius and Color);"
        ),
        format!(
            "Create Icon(All Players(All Teams), Global.spot, Flag, Visible To Position and Color, {tint}, True);"
        ),
    ] {
        assert!(out.contains(&want), "no `{want}` in:\n{out}");
    }
    assert!(!out.contains("_tmp"), "{out}");
}

#[test]
fn a_text_create_closure_must_be_one_creating_action() {
    // `checked_text` runs the closure between a `Text Count` read and the
    // check: a wait, a second text or an action that can run another rule
    // there is refused; a pure argument is not.
    let head = "use std::entity::{Hud, checked_text};\n\
                global h: Hud;\nglobal t: TextId;\nglobal n: Number;\n\
                fn slow() -> String {\n    wait(1);\n    \"x\"\n}\n\
                fn pure() -> Number {\n    n + 1\n}\n\
                fn two() {\n    create_hud_text(visible_to: all_players(), header: \"a\");\n    \
                create_hud_text(visible_to: all_players(), header: \"b\");\n}\n\
                fn doubled(k: Number) {\n    let m = k * 2;\n    \
                if m > 0 {\n        \
                create_hud_text(visible_to: all_players(), header: format!(\"{}\", m));\n    \
                }\n}\n";
    let cases = [
        // A local and an `if` are allowed around the one creation.
        ("h = Hud::create(|| doubled(n));", ""),
        (
            "h = Hud::create(|| create_hud_text(visible_to: all_players(), header: \"a\"));",
            "",
        ),
        (
            "h = Hud::create(|| create_hud_text(visible_to: all_players(), \
             header: format!(\"{}\", pure())));",
            "",
        ),
        (
            "t = checked_text(|| create_hud_text(visible_to: all_players(), header: \"b\"));",
            "",
        ),
        (
            "h = Hud::create(|| create_hud_text(visible_to: all_players(), header: slow()));",
            "also runs `Wait`",
        ),
        ("h = Hud::create(|| two());", "creates 2 texts"),
        (
            "h = Hud::create(|| kill(host_player(), null));",
            "also runs `Kill`",
        ),
        (
            "h = Hud::create(|| create_effect(visible_to: all_players(), type: Effect::Ring, \
             color: Color::Red, position: vector(0, 0, 0), radius: 1, \
             reevaluation: EffectReevaluation::None));",
            "also runs `Create Effect`",
        ),
    ];
    for (i, (call, want)) in cases.iter().enumerate() {
        let src = format!("{head}rule \"x\" {{\n    {call}\n}}\n");
        let (ok, out) = check_src(&format!("window-{i}"), &src);
        if want.is_empty() {
            assert!(ok, "{call}\n{out}");
        } else {
            assert!(
                !ok && out.contains("E0530") && out.contains(want),
                "{call}\n{out}"
            );
        }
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
    assert(auras.holds(a));
    assert(auras.holds(b));
    assert_eq(auras.len(), 2);
    assert(trails.len() >= 4);
    // E1: a dies; its aura and its trail go, b's stay.
    kill(a, b);
    wait(0.1);
    assert(!auras.holds(a));
    assert(auras.holds(b));
    trails.release(b);
    assert_eq(trails.len(), 0);
    // The ring, the flag and b's aura.
    assert_eq(entity_count(), 3);
    // E2: b dies too; a bot joins, leaves an aura and a trail, and leaves.
    kill(b, a);
    wait(0.1);
    assert_eq(auras.len(), 0);
    assert_eq(trails.len(), 0);
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(5, 0, 5), vector(0, 0, 1));
    wait(1.2);
    assert(trails.len() >= 2);
    assert_eq(auras.len(), 1);
    destroy_dummy_bot(Team::Team2, 3);
    // The sweep waits a second (F5e) before it looks.
    wait(0.5);
    assert(trails.len() >= 2);
    wait(0.7);
    assert(!sweep);
    // a and b have respawned meanwhile and have auras and trails again:
    // only the bot's entries had to go.
    auras.release(a);
    auras.release(b);
    assert_eq(auras.len(), 0);
    trails.release(a);
    trails.release(b);
    assert_eq(trails.len(), 0);
    // E3: back in play, then a reset.
    respawn(a);
    respawn(b);
    wait(2);
    assert(trails.len() >= 4);
    assert_eq(auras.len(), 2);
    entity_reset = true;
    wait(0.016);
    assert(!entity_reset);
    wait(0.1);
    // The reset destroyed both pools, and the Aura rule made each living
    // player's aura again: what exists is the ring, the flag, the new
    // auras and the trails made since, and nothing else.
    assert_eq(auras.len(), 2);
    assert(trails.len() <= 2);
    assert_eq(entity_count(), 2 + auras.len() + trails.len());
    // E4: overloaded, the trails stop (`load.allows(CALM)`); calm, they go on.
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

/// Runs `overrust test` on `src`; whether its one test passed, and the output.
fn run_probe(tag: &str, src: &str) -> (bool, String) {
    let p = std::env::temp_dir().join(format!(
        "overrust-std-entity-{tag}-{}.ovr",
        std::process::id()
    ));
    std::fs::write(&p, src).unwrap();
    let o = Command::new(EXE).arg("test").arg(&p).output().unwrap();
    let _ = std::fs::remove_file(&p);
    let out = format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (
        o.status.success() && out.contains("test result: ok. 1 passed"),
        out,
    )
}

#[test]
fn the_example_cleans_up_on_death_leave_and_reset_in_the_simulator() {
    let (ok, out) = run_probe("main", &(probed_example() + PROBE));
    assert!(ok, "{out}");
}

/// Two bots leave half a second apart, the second during the sweep's
/// wait for the first. The sweep must not look before a second has passed
/// (F5e measured the leaver gone one second after, nothing sooner), and
/// must sweep again for the second leaver.
const TWO_LEAVES: &str = r#"
global probe_load: Number;
#[test(players: 0, seconds: 20)]
fn probe_two_leaves() {
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(5, 0, 5), vector(0, 0, 1));
    create_dummy_bot(Hero::Ana, Team::Team2, 4, vector(9, 0, 5), vector(0, 0, 1));
    wait(1.2);
    let n = trails.len();
    assert(n >= 4);
    destroy_dummy_bot(Team::Team2, 3);
    wait(0.5);
    destroy_dummy_bot(Team::Team2, 4);
    // Half a second after the first leave: nothing is swept yet.
    wait(0.4);
    assert(trails.len() >= n);
    // The first sweep ran at one second; the second leave raised the flag
    // during its wait, so the rule went round again and lowered it.
    wait(0.3);
    assert(!sweep);
    // The second sweep, a second after the second leave.
    wait(1.0);
    assert(!sweep);
    assert_eq(trails.len(), 0);
}
"#;

#[test]
fn two_leaves_during_the_sweeps_wait_are_both_swept() {
    let (ok, out) = run_probe("two", &(probed_example() + TWO_LEAVES));
    assert!(ok, "{out}");
}

#[test]
fn without_the_wait_or_the_loop_the_two_leaves_probe_fails() {
    // Mutations of E2: each must be caught by the probe above.
    for (what, from, to) in [
        (
            "the wait",
            "    wait(1);\n    auras.release_gone();",
            "    auras.release_gone();",
        ),
        (
            "a shorter wait",
            "    wait(1);\n    auras.release_gone();",
            "    wait(0.016);\n    auras.release_gone();",
        ),
        (
            "the loop",
            "    loop_if_condition_is_true();\n}\n\n// E3",
            "}\n\n// E3",
        ),
    ] {
        let src = probed_example();
        assert!(
            src.contains(from),
            "E2 has changed: update the mutation of {what}"
        );
        let (ok, out) = run_probe("mutant", &(src.replace(from, to) + TWO_LEAVES));
        assert!(!ok, "the probe passed without {what}:\n{out}");
    }
}

#[test]
fn without_the_sweep_a_leavers_trail_stays_in_the_pool() {
    // The probe's E2 check is not met by the game's own leave: take the
    // sweep away and the bot's entries stay.
    let src = probed_example()
        .replace("    auras.release_gone();\n", "")
        .replace("    trails.release_gone();\n", "");
    let probe = r#"
global probe_load: Number;
#[test(players: 0)]
fn probe_no_sweep() {
    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(5, 0, 5), vector(0, 0, 1));
    wait(1.2);
    let n = trails.len();
    assert(n >= 2);
    destroy_dummy_bot(Team::Team2, 3);
    wait(1.3);
    assert_eq(trails.len(), n);
}
"#;
    let (ok, out) = run_probe("nosweep", &(src + probe));
    assert!(ok, "{out}");
}
