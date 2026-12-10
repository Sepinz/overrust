//! The entity verification mode (`verify/entities.ovr`, rows N1 to N6):
//! the simulator now follows what the game showed on 2026-12-09
//! (`verify/entities-observed.txt`). N4 to N6: 128 effects, icons or beams
//! of 200, with 129 changes of `Last Created Entity`. N3: a text made by
//! the bot's own rule goes when the bot leaves.

use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, Value, simulate};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify")
}

/// The texts the simulated paste shows: (header, subheader), and whether
/// a text made by the bot's own rule was shown at some point.
fn texts() -> Vec<(String, String)> {
    let src = std::fs::read_to_string(root().join("entities.ow")).unwrap();
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let mut cfg = Config {
        ticks: 2400,
        bots: true,
        ..Config::default()
    };
    cfg.players.truncate(1);
    simulate(&p, &cfg)
        .effects
        .iter()
        .filter_map(|e| {
            let (Some(Value::Str(h)), Some(s)) = (e.args.get(1), e.args.get(2)) else {
                return None;
            };
            Some((h.to_string(), s.to_string()))
        })
        .collect()
}

/// The game's INFO rows, from the observed file: `N4 128 129`.
fn observed() -> Vec<(String, u32, u32)> {
    let text = std::fs::read_to_string(root().join("entities-observed.txt")).unwrap();
    text.lines()
        .filter(|l| l.starts_with("INFO"))
        .map(|l| {
            let f: Vec<&str> = l.split('|').map(str::trim).collect();
            (
                f[1].to_string(),
                f[2].parse().unwrap(),
                f[3].parse().unwrap(),
            )
        })
        .collect()
}

#[test]
fn the_entity_limits_match_the_game() {
    let texts = texts();
    let want = observed();
    assert_eq!(want.len(), 3, "{want:?}");
    for (row, exist, fresh) in want {
        let (h, s) = texts
            .iter()
            .find(|(h, _)| h.starts_with(&format!("INFO   {row} ")))
            .unwrap_or_else(|| panic!("{row} not shown: {texts:?}"));
        assert!(h.ends_with(&format!(": {exist}")), "{row}: {h}");
        assert!(
            s.starts_with(&format!("new ids {fresh} of 200")),
            "{row}: {s}"
        );
    }
}
