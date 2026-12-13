//! `overrust cost --prices fitted-2026-12-13`: the refit, opt-in, and the
//! superseded mark on the table it replaces.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");
const NEW: &str = "fitted-2026-12-13";
const OLD: &str = "fitted-2026-12";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cost(path: &Path, extra: &[&str]) -> String {
    let o = Command::new(EXE)
        .args(["cost", "--seconds", "2", "--scenario", "skirmish"])
        .args(extra)
        .arg(path)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

/// The cost of a program whose one rule runs `actions` every tick.
fn looped(name: &str, actions: &str, extra: &[&str]) -> String {
    let dir = std::env::temp_dir().join(format!("overrust-refit-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ow = dir.join("loop.ow");
    std::fs::write(
        &ow,
        format!(
            "variables {{ global: 0: n }}\nrule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} Wait(0.016, Ignore Condition); Loop; }} }}\n"
        ),
    )
    .unwrap();
    let out = cost(&ow, extra);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// The first number after `key` in a JSON text.
fn number(j: &str, key: &str) -> f64 {
    let at = j.find(key).unwrap_or_else(|| panic!("no {key} in {j}")) + key.len();
    let end = j[at..].find([',', '}']).unwrap() + at;
    j[at..end].parse().unwrap()
}

/// The whole program's load under on-change-strict, in the one scenario.
fn load(j: &str) -> f64 {
    let at = j.find("\"load_estimate\":{\"models\"").unwrap();
    let rest = &j[at..];
    number(
        &rest[rest.find("\"on-change-strict\":").unwrap()..],
        "\"load\":",
    )
}

const EFFECT: &str = "Create Effect(Null, Sphere, Color(White), Vector(0, 0, 0), 1, None);";
const UNDO: &str = "Destroy Effect(Last Created Entity);";
const HUD: &str = "Create HUD Text(Null, Custom String(\"e\"), Null, Null, Right, 99, Color(White), Color(White), Color(White), None, Default Visibility);";
const BAR: &str = "Create Progress Bar HUD Text(Null, 50, Null, Right, 99, Color(White), Color(White), None, Default Visibility);";

#[test]
fn the_new_table_says_it_is_not_validated() {
    let hello = root().join("examples/hello.ovr");
    let t = cost(&hello, &["--prices", NEW]);
    assert!(
        t.contains("NOT VALIDATED on independent data"),
        "missing in\n{t}"
    );
    assert!(!t.contains("SUPERSEDED"), "{t}");
    let j = cost(&hello, &["--json", "--prices", NEW]);
    assert!(
        j.contains("\"load_estimate\":{\"table\":\"fitted-2026-12-13\""),
        "{j}"
    );
    assert!(j.contains("\"validated\":false"), "{j}");
    assert!(j.contains("\"superseded_by\":null"), "{j}");
}

#[test]
fn the_old_table_is_marked_superseded_and_names_what_was_falsified() {
    let hello = root().join("examples/hello.ovr");
    let t = cost(&hello, &["--prices", OLD]);
    assert!(t.contains("SUPERSEDED by fitted-2026-12-13"), "{t}");
    let j = cost(&hello, &["--json", "--prices", OLD]);
    assert!(j.contains("\"superseded_by\":\"fitted-2026-12-13\""), "{j}");
    for out in [t, j] {
        for class in ["effect", "beam", "finds nothing", "Destroy All"] {
            assert!(out.contains(class), "missing `{class}` in\n{out}");
        }
    }
}

#[test]
fn the_old_table_prices_as_it_did() {
    // 9 HUD pairs a tick, as validation predicted before the sitting.
    let j = looped(
        "old",
        &format!("{HUD} Destroy HUD Text(Last Text ID);").repeat(9),
        &["--json", "--prices", OLD],
    );
    assert!((load(&j) - 22.6).abs() < 0.8, "{}", load(&j));
}

#[test]
fn each_kind_has_its_own_pair_price() {
    let new = ["--json", "--prices", NEW];
    let fx = load(&looped("fx", &format!("{EFFECT} {UNDO}").repeat(4), &new));
    let hud = load(&looped(
        "hud",
        &format!("{HUD} Destroy HUD Text(Last Text ID);").repeat(4),
        &new,
    ));
    // Measured in game at 4 pairs a tick: +42.65 and +10.65.
    assert!((fx - 42.65).abs() < 1.5, "{fx}");
    assert!((hud - 10.65).abs() < 1.5, "{hud}");
}

#[test]
fn a_destroy_beyond_the_pair_costs_one_destroy_action() {
    let new = ["--json", "--prices", NEW];
    let one = load(&looped("d1", &format!("{EFFECT} {UNDO}"), &new));
    let eight = load(&looped("d8", &format!("{EFFECT} {}", UNDO.repeat(8)), &new));
    assert!((eight - one - 2.16).abs() < 0.2, "{one} {eight}");
}

#[test]
fn progress_bars_are_counted_and_not_priced() {
    let body = format!("{BAR} Destroy Progress Bar HUD Text(Last Text ID);");
    let j = looped("bar", &body, &["--json", "--prices", NEW]);
    assert!(load(&j) < 0.2, "{}", load(&j));
    assert!(number(&j, "\"progress_bar_create\":") > 50.0, "{j}");
    assert!(number(&j, "\"progress_bar_destroy\":") > 50.0, "{j}");
    let t = looped("bart", &body, &["--prices", NEW]);
    assert!(t.contains("progress_bar_create "), "{t}");
}

#[test]
fn every_entity_label_is_in_the_text() {
    let t = cost(
        &root().join("verify/entities.ovr"),
        &["--seconds", "10", "--prices", NEW],
    );
    for want in [
        "hud_text_pair          measured",
        "in_world_text_pair     measured",
        "icon_pair              measured",
        "effect_pair            measured",
        "beam_pair              measured",
        "progress_bar           unmeasured",
        "raycast                inferred",
        "nearest_walkable       unmeasured",
    ] {
        assert!(t.contains(want), "missing `{want}` in\n{t}");
    }
    assert!(t.contains("not separated"), "{t}");
    assert!(t.contains("EXTRAPOLATED"), "{t}");
    assert!(!t.contains("priced as HUD text"), "{t}");
}

#[test]
fn the_rules_sum_to_the_scenario() {
    let j = looped(
        "sum",
        &format!("{EFFECT} {UNDO} {HUD} Destroy HUD Text(Last Text ID);"),
        &["--json", "--prices", NEW],
    );
    let rules = &j[j.find("\"rules\":[").unwrap()..];
    let rule = number(
        &rules[rules.find("\"load_estimate\":").unwrap()..],
        "\"load\":",
    );
    assert!((rule - load(&j)).abs() < 1e-4, "{rule} {}", load(&j));
}

#[test]
fn the_tables_never_enter_the_default_report() {
    let p = root().join("verify/entities.ovr");
    for json in [&[][..], &["--json"][..]] {
        let plain = cost(&p, json);
        for word in ["fitted", "load_estimate", "effect_pair", "progress_bar"] {
            assert!(!plain.contains(word), "{word}");
        }
    }
}
