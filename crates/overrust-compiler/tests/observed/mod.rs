//! What a verification mode's game record (`verify/<name>-observed.txt`)
//! must say against the simulator.

use std::path::Path;

/// A row the game showed as FAIL while the simulator shows PASS: the
/// row's id (the first word of its label) and the simulator's detail for
/// it now. The game's answer stays recorded and visible until the
/// simulator is corrected; the correction then moves the row to agreeing,
/// together with its regression test.
pub type Contradiction = (&'static str, &'static str);

/// Checks every row recorded in `verify/<file>` against the simulated
/// `rows` (`(status, label, detail)`). A row listed in `contradictions`
/// must be recorded as FAIL, and the simulator must still show it as PASS
/// with exactly the pinned detail, so a change on either side fails here
/// loudly. Every other row must have the simulator's status. A row whose
/// detail ends in `[judged]` (the game's values judged against a corrected
/// prediction, until the paste is run again) must also have the
/// simulator's detail exactly. Every listed contradiction must be recorded.
pub fn check(file: &str, rows: &[(String, String, String)], contradictions: &[Contradiction]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify");
    let text = std::fs::read_to_string(root.join(file)).unwrap();
    let mut seen = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.splitn(3, '|').map(str::trim).collect();
        let [status, label, recorded] = parts[..] else {
            panic!("malformed line in {file}: {line}");
        };
        let sim = rows.iter().find(|r| r.1 == label);
        let id = label.split_whitespace().next().unwrap_or_default();
        match contradictions.iter().find(|c| c.0 == id) {
            Some((_, detail)) => {
                assert_eq!(
                    status, "FAIL",
                    "{file}: {label} is listed as a contradiction, so the game's FAIL must be recorded"
                );
                let sim = sim.unwrap_or_else(|| panic!("{file}: {label} is not shown"));
                assert_eq!(
                    (sim.0.as_str(), sim.2.as_str()),
                    ("PASS", *detail),
                    "{file}: {label}: the simulator changed; if it now agrees with the game, \
                     move the row to agreeing with its regression test"
                );
                seen.push(id);
            }
            None => {
                assert_eq!(sim.map(|r| r.0.as_str()), Some(status), "{file}: {label}");
                if let (Some(values), Some(sim)) = (recorded.strip_suffix("[judged]"), sim) {
                    assert_eq!(
                        sim.2.as_str(),
                        values.trim_end(),
                        "{file}: {label}: the game's values, judged, must be what the simulator shows"
                    );
                }
            }
        }
    }
    for (id, _) in contradictions {
        assert!(
            seen.contains(id),
            "{file}: contradiction {id} is not recorded"
        );
    }
}
