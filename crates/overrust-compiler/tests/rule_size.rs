//! The game's rule-size limit (under 98 KB as Script Diagnostics measures
//! it): the readings in `overrust_workshop::rule_size::{POINTS, PROBES}` are
//! the counts of the pastes kept in `verify/rulesize/`, the estimate agrees
//! with each reading within the fit's residual, and W0503 fires on a rule
//! near or over the limit.
//!
//! Most of these tests are self-referential: the model was fitted to the
//! readings they check (the fit is `evidence/rsize-2026-12-12/fit4.py`).
//! They show that the tables, the pastes and the model agree and what the
//! residuals are; the model's predictions are tested by new readings
//! (`verify/rulesize/k2-*.ow`), not here.

use overrust_compiler::{Options, compile_program};
use overrust_syntax::Diagnostics;
use overrust_workshop::count::{Counter, count};
use overrust_workshop::rule_size::{
    POINTS, PROBES, RULE_LIMIT_KB, Reading, Shape, bound_kb, estimate_kb, may_exceed_limit,
};
use overrust_workshop::{Program, parse_workshop};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verify/rulesize")
}

fn read(rel: &str) -> Program {
    let text = std::fs::read_to_string(dir().join(rel)).unwrap();
    let mut d = Diagnostics::new();
    let p = parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{rel}: {:?}", d.list);
    p
}

/// The shape of the rule of `p` called `name`, and its elements.
fn rule(p: &Program, name: &str) -> (Shape, u32) {
    let r = p.rules.iter().find(|r| r.name == name).unwrap();
    (Shape::of(p, r), Counter::new(p).rule(r).elements)
}

/// The shape of the heaviest rule of `p` by the model.
fn heaviest(p: &Program) -> Shape {
    p.rules
        .iter()
        .map(|r| Shape::of(p, r))
        .max_by(|a, b| estimate_kb(a).total_cmp(&estimate_kb(b)))
        .unwrap()
}

/// (point id, paste, elements of the whole paste as the game counted them;
/// 0 where the game's count was not read).
const PASTES: [(&str, &str, u32); 6] = [
    ("A", "points/a-verify-fdafb58.ow", 2713),
    ("B", "points/b-outline-4506f20.ow", 3339),
    ("C", "points/c-compressed-a368301.ow", 6423),
    ("D", "points/d-compressed-split-739dd15.ow", 6443),
    ("F", "points/f-debug-a368301.ow", 5029),
    ("G", "points/g-promo-o9-5bd6247-en-US.ow", 0),
];

#[test]
fn the_readings_are_the_counts_of_their_pastes() {
    for (id, rel, total) in PASTES {
        let p = read(rel);
        if total > 0 {
            assert_eq!(count(&p).elements, total, "{id}: total elements");
        }
        let pt = POINTS.iter().find(|x| x.id == id).unwrap();
        let (shape, elements) = rule(&p, pt.rule);
        assert_eq!(shape, pt.shape, "{id}");
        assert_eq!(elements, pt.elements, "{id}");
        for r in &p.rules {
            assert!(
                estimate_kb(&Shape::of(&p, r)) <= estimate_kb(&shape),
                "{id}: {} is heavier than {}",
                r.name,
                pt.rule
            );
        }
    }
}

/// verify/widths.ow was imported (2026-12-10) without a reading: none of
/// its rules is estimated over the limit.
#[test]
fn the_widths_paste_that_loaded_is_not_over_the_limit() {
    let mut d = Diagnostics::new();
    let text = std::fs::read_to_string(dir().join("../widths.ow")).unwrap();
    let p = parse_workshop(&text, 0, &mut d);
    for r in &p.rules {
        assert!(estimate_kb(&Shape::of(&p, r)) < RULE_LIMIT_KB, "{}", r.name);
    }
    let e = POINTS.iter().find(|x| x.id == "E").unwrap();
    assert_eq!(e.game, Reading::Accepted);
    let (shape, elements) = rule(&p, e.rule);
    assert_eq!((shape, elements), (e.shape, e.elements));
}

/// Each probe of `PROBES`, read in game 2026-12-12: the estimate is within
/// the residual (3%, at least 1 KB) of the figure and the figure the warning
/// uses is not under it; a probe the game refused is estimated at the limit
/// or more. Self-referential: the probes were fitted.
#[test]
fn the_estimate_agrees_with_each_probe_reading() {
    for (file, reading) in PROBES {
        let s = heaviest(&read(file));
        let e = estimate_kb(&s);
        match *reading {
            Reading::Largest(kb) => {
                let kb = f64::from(kb);
                assert!(
                    (e - kb).abs() <= (0.03 * kb).max(1.0),
                    "{file}: {e:.1} vs {kb}"
                );
                assert!(bound_kb(&s) >= kb, "{file}");
            }
            Reading::Refused => assert!(e >= RULE_LIMIT_KB, "{file}: {e:.1}"),
            Reading::Accepted => assert!(e < RULE_LIMIT_KB, "{file}"),
        }
    }
}

/// The outline probe's largest rule: 29 KB of text (the README's figure),
/// 72 KB in game (2026-12-12). Self-referential: point B was fitted.
#[test]
fn the_outline_rule_is_estimated_at_the_games_72_kb_not_its_text() {
    let p = read("points/b-outline-4506f20.ow");
    let (c, _) = rule(&p, "OverRust outline verification");
    assert!(
        (estimate_kb(&c) - 72.0).abs() <= 1.5,
        "{:.1}",
        estimate_kb(&c)
    );
    assert!(bound_kb(&c) >= 72.0);
    assert!(!may_exceed_limit(&c));
}

fn warned(p: Program) -> Vec<String> {
    let opts = Options {
        optimize: false,
        ..Options::default()
    };
    compile_program(p, opts)
        .diags
        .list
        .iter()
        .filter(|d| d.code == "W0503")
        .map(|d| format!("{} {}", d.message, d.help.join(" ")))
        .collect()
}

/// Self-referential: A to G are what the model was fitted to. The rule the
/// game refused (C) is warned; G (`promo-o9`, 95 KB, loaded) is flagged as
/// near the limit; the rules that loaded far from it are quiet.
#[test]
fn a_rule_the_game_refused_is_warned_and_one_it_loaded_far_from_the_limit_is_not() {
    let w = warned(read("points/c-compressed-a368301.ow"));
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].contains("\"Rows\""), "{}", w[0]);
    assert!(w[0].contains("98 KB"), "{}", w[0]);
    assert!(w[0].contains("CUSTOM GAME SETTINGS TOO LARGE"));
    let g = warned(read("points/g-promo-o9-5bd6247-en-US.ow"));
    assert_eq!(g.len(), 1, "{g:?}");
    assert!(g[0].contains("near or over"), "{}", g[0]);
    for rel in [
        "points/a-verify-fdafb58.ow",
        "points/b-outline-4506f20.ow",
        "points/d-compressed-split-739dd15.ow",
        "points/f-debug-a368301.ow",
    ] {
        assert!(warned(read(rel)).is_empty(), "{rel}");
    }
}

/// The warning is worded as an estimate that is provisional, and promises
/// no bound.
#[test]
fn the_warning_is_worded_as_provisional() {
    let w = warned(read("points/c-compressed-a368301.ow"));
    assert!(w[0].contains("estimate"), "{}", w[0]);
    assert!(w[0].contains("provisional"), "{}", w[0]);
    assert!(!w[0].contains("at most"), "{}", w[0]);
}

/// Every paste of `verify/rulesize` parses, and the compile path warns
/// exactly when the model says so (a consistency check, not a reading).
#[test]
fn every_probe_parses_and_warns_as_the_model_says() {
    let mut n = 0;
    for e in std::fs::read_dir(dir()).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".ow") && (name.starts_with("k") || name.starts_with('r')) {
            let p = read(&name);
            let flagged = p.rules.iter().any(|r| may_exceed_limit(&Shape::of(&p, r)));
            assert_eq!(!warned(p).is_empty(), flagged, "{name}");
            n += 1;
        }
    }
    assert!(n >= 37, "{n} probes");
}

fn w0503_of(src: &str) -> (Vec<String>, Vec<String>) {
    let (c, _) = overrust_compiler::compile_str(
        "promo-o9.ovr",
        src,
        Options {
            optimize: false,
            ..Options::default()
        },
    );
    let w = c
        .diags
        .list
        .iter()
        .filter(|d| d.code == "W0503")
        .map(|d| d.message.clone())
        .collect();
    let e = c
        .diags
        .list
        .iter()
        .filter(|d| d.severity == overrust_syntax::Severity::Error)
        .map(|d| format!("{} {}", d.code, d.message))
        .collect();
    (w, e)
}

/// `#[allow(W0503)]` on a rule silences W0503 for that rule only: the
/// large rule of `verify/promo-o9.ovr` (95 KB in game) carries it; without
/// it the rule is flagged; on another rule it does not silence the large
/// one; and `#[allow]` still takes no other W05xx code.
#[test]
fn allow_w0503_silences_only_the_rule_it_is_on() {
    let src = std::fs::read_to_string(dir().join("../promo-o9.ovr")).unwrap();
    let allow = "#[allow(W0503)]";
    assert!(src.contains(allow) && src.contains("95 KB"));
    let (w, e) = w0503_of(&src);
    assert!(w.is_empty() && e.is_empty(), "{w:?} {e:?}");

    let without = src.replace(allow, "");
    let (w, e) = w0503_of(&without);
    assert!(e.is_empty(), "{e:?}");
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].contains("promotion audit O9"), "{}", w[0]);

    // On the small rule instead: the large rule is still flagged.
    let moved = without.replace(
        "rule \"O9 sampler\"",
        &format!("{allow}\nrule \"O9 sampler\""),
    );
    let (w, e) = w0503_of(&moved);
    assert!(e.is_empty(), "{e:?}");
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].contains("promotion audit O9"), "{}", w[0]);

    // No other W05xx code is accepted.
    let bad = without.replace(
        "rule \"O9 sampler\"",
        "#[allow(W0502)]\nrule \"O9 sampler\"",
    );
    let (_, e) = w0503_of(&bad);
    assert!(e.iter().any(|m| m.starts_with("E0117")), "{e:?}");
}
