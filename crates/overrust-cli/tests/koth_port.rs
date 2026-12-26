//! `examples/koth-std` (koth on std) against the benchmark's hand-written
//! `bench/modes/koth/koth.ovr`, in games that are actually played.
//!
//! In the simulator's own worlds `Match Time` is a stand-in until a
//! `Set Match Time`, and the probe below does not use koth's own clock
//! (docs/design/simulator-fidelity.md, "Match state"). Both programs get the same probe: a match clock the
//! simulator runs, and players teleported onto and off the hill (a
//! capture, a contest, a second capture, overtime, time up). The two then
//! differ exactly where the port means to (see
//! docs/research/phase3/koth-port-friction.md):
//!
//! 1. the hill moves every 60 s exactly; the original's `wait(1)` loop
//!    drifts, so its 10-second warning comes 25 ticks later;
//! 2. `Circle::holders` counts who stands on the hill; the original counts
//!    players flagged `on_hill`, which nobody is flagged during overtime.
//!
//! With the port counting flags as the original does, they are the same.
//!
//! `compare` stops at the first difference, so the drift of (1) would hide
//! anything after the hill's first move. A second probe moves the hill
//! every 20 s and contests it in overtime, and checks when and where the
//! port's hill moves: the countdown, `spawn_hill` after a move, the wrap
//! back to the first hill, and the clock resumed after overtime.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_overrust");

const PROBE: &str = r#"
fn probe_clock() -> Number {
    100 - total_time_elapsed()
}

rule "Probe: hill traffic" {
    wait(2);
    teleport(players_in_slot(0, Team::Team1), hill_positions[hill_index]);
    wait(16);
    teleport(players_in_slot(0, Team::Team2), hill_positions[hill_index]);
    teleport(players_in_slot(1, Team::Team2), hill_positions[hill_index]);
    wait(6);
    teleport(players_in_slot(0, Team::Team1), vector(200, 0, 200));
    wait(40);
    teleport(players_in_slot(1, Team::Team1), hill_positions[hill_index]);
    teleport(players_in_slot(2, Team::Team1), hill_positions[hill_index]);
    wait(10);
    teleport(players_in_slot(0, Team::Team2), hill_positions[hill_index]);
}
"#;

/// Overtime on a moved hill: the hill moves every 20 s (with `HILL_TIME`
/// 20); both teams stand on it at 72 s, when the clock is under 30 s left,
/// and team 2 leaves at 76 s.
const ROTATION: &str = r#"
fn probe_clock() -> Number {
    100 - total_time_elapsed()
}

rule "Probe: overtime on a moved hill" {
    wait(2);
    teleport(players_in_slot(0, Team::Team1), hill_positions[hill_index]);
    wait(70);
    teleport(players_in_slot(0, Team::Team1), hill_positions[hill_index]);
    teleport(players_in_slot(0, Team::Team2), hill_positions[hill_index]);
    wait(4);
    teleport(players_in_slot(0, Team::Team2), vector(200, 0, 200));
}
"#;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap()
}

/// `src` with `from` replaced by `to`; `from` must be there.
#[track_caller]
fn replace(src: &str, from: &str, to: &str) -> String {
    assert!(src.contains(from), "`{from}` is not in the program");
    src.replace(from, to)
}

/// The probed program: the runnable clock and the hill traffic.
fn probed(src: &str) -> String {
    replace(src, "match_time()", "probe_clock()") + PROBE
}

/// The hill stays where it is (it would move after 1,000 s).
fn still(src: &str) -> String {
    replace(
        src,
        "const HILL_TIME: Number = 60;",
        "const HILL_TIME: Number = 1000;",
    )
}

/// The port counting players flagged `on_hill`, as the original does.
fn flag_counting(src: &str) -> String {
    let mut s = src.to_string();
    for t in ["1", "2"] {
        s = replace(
            &s,
            &format!("count{t} = hill.holders(Team::Team{t});"),
            &format!(
                "count{t} = all_players(Team::Team{t}).filter(|p| p.on_hill && p.is_alive()).len();"
            ),
        );
    }
    s
}

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `overrust compare` of two programs; whether they are the same, and
/// the report's lines before the reliance notes.
fn compare(dir: &Dir, a: &str, b: &str, args: &[&str]) -> (bool, String) {
    let (pa, pb) = (dir.0.join("a.ovr"), dir.0.join("b.ovr"));
    std::fs::write(&pa, a).unwrap();
    std::fs::write(&pb, b).unwrap();
    let out = Command::new(EXE)
        .arg("compare")
        .arg(&pa)
        .arg(&pb)
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let report: Vec<&str> = text.lines().take_while(|l| !l.starts_with('`')).collect();
    (out.status.success(), report.join("\n"))
}

fn dir(name: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("overrust-koth-port-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

#[test]
fn the_port_differs_from_koth_only_where_it_means_to() {
    let orig = read("bench/modes/koth/koth.ovr");
    let port = read("examples/koth-std/main.ovr");
    let d = dir("played");

    // Unprobed, in the simulator's worlds (koth sets its clock, which the simulator now follows).
    let (same, text) = compare(&d, &orig, &port, &["--scenario", "all"]);
    assert!(same, "{text}");

    // 1. The exact countdown: the warning at tick 3125, not 3150.
    let (same, text) = compare(&d, &probed(&orig), &probed(&port), &["--seconds", "130"]);
    assert!(!same);
    assert_eq!(
        text,
        "different in `skirmish`: effect 575 differs:\n    \
         Small Message({Player 0, Player 1, Player 2, Player 3}, The hill moves in 10 seconds) at tick 3150\n    \
         Small Message({Player 0, Player 1, Player 2, Player 3}, The hill moves in 10 seconds) at tick 3125\n\
         clipping: none"
    );

    // 2. With the hill still: who counts during overtime.
    let (o, p) = (still(&probed(&orig)), still(&probed(&port)));
    let (same, text) = compare(&d, &o, &p, &["--seconds", "130"]);
    assert!(!same);
    assert_eq!(
        text,
        "different in `skirmish`: effect 1140 differs:\n    \
         Small Message(Player 1, You are on the hill) at tick 6048\n    \
         Small Message({Player 0, Player 1, Player 2, Player 3}, Player 0 is on a 18 kill streak!) at tick 6049\n    \
         argument 0: Player(1) and Array([Player(0), Player(1), Player(2), Player(3)])\n\
         clipping: none"
    );

    // Counting flags as the original does, nothing else differs, in every
    // world including the one with bots.
    let (same, text) = compare(
        &d,
        &o,
        &flag_counting(&p),
        &["--seconds", "300", "--scenario", "all,bots"],
    );
    assert!(same, "{text}");
    assert_eq!(
        text,
        "same behaviour in skirmish, duel, full, brawl, bots (300 s each)\nclipping: none"
    );
}

/// The ticks at which `src` moves the hill (`2/4` for "The hill has moved!
/// (2 / 4)") or starts overtime (`OT`), in one world, from `simulate --json`.
fn hill_events(dir: &Dir, src: &str, world: &str) -> Vec<(u32, String)> {
    let p = dir.0.join(format!("{world}.ovr"));
    std::fs::write(&p, src).unwrap();
    let out = Command::new(EXE)
        .arg("simulate")
        .arg(&p)
        .args(["--json", "--seconds", "110", "--scenario", world])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut events = Vec::new();
    for effect in json.split("{\"tick\":").skip(1) {
        let tick: u32 = effect[..effect.find(',').unwrap()].parse().unwrap();
        if let Some(at) = effect.find("\"The hill has moved! (") {
            let rest = &effect[at + 22..];
            let n = &rest[..rest.find(')').unwrap()];
            events.push((tick, n.replace(" / ", "/")));
        } else if effect.contains("\"OVERTIME\"") {
            events.push((tick, "OT".to_string()));
        }
    }
    events
}

#[test]
fn the_port_moves_the_hill_on_time_through_overtime() {
    let port = replace(
        &replace(
            &read("examples/koth-std/main.ovr"),
            "match_time()",
            "probe_clock()",
        ),
        "const HILL_TIME: Number = 60;",
        "const HILL_TIME: Number = 20;",
    ) + ROTATION;
    let d = dir("rotation");
    let ev = |v: &[(u32, &str)]| -> Vec<(u32, String)> {
        v.iter().map(|&(t, s)| (t, s.to_string())).collect()
    };
    // Every 1,250 ticks (20 s) exactly, through all four hills.
    let moves = [(0, "1/4"), (1250, "2/4"), (2500, "3/4"), (3750, "4/4")];
    // Overtime at 72.2 s pauses the clock with 7.8 s left, and it goes on
    // from there, so the wrap back to the first hill comes after 80 s by
    // as long as the overtime lasted.
    let contested = [(4512, "OT"), (4704, "OT"), (5097, "1/4")];
    let once = [(4512, "OT"), (5240, "1/4")];
    // In brawl the contest never forms: no overtime, and the hill keeps
    // its 20 s.
    let brawl = [(5000, "1/4"), (6250, "2/4")];
    for (world, after) in [
        ("skirmish", &contested[..]),
        ("bots", &contested[..]),
        ("duel", &once[..]),
        ("full", &once[..]),
        ("brawl", &brawl[..]),
    ] {
        let want = ev(&[&moves[..], after].concat());
        assert_eq!(hill_events(&d, &port, world), want, "in `{world}`");
    }
}

/// Team 1 reaches the winning score a second into overtime. The overtime
/// rule is still waiting then, and must not put the match back into play.
#[test]
fn a_match_won_in_overtime_stays_won() {
    let port = replace(
        &read("examples/koth-std/main.ovr"),
        "match_time()",
        "probe_clock()",
    ) + ROTATION
        + r#"
rule "Probe: a win in overtime" when stage.in_overtime() {
    wait(1);
    score1 = WIN_SCORE;
}
"#;
    let d = dir("won");
    let p = d.0.join("won.ovr");
    std::fs::write(&p, port).unwrap();
    let out = Command::new(EXE)
        .arg("simulate")
        .arg(&p)
        .args(["--json", "--seconds", "110"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"OVERTIME\""), "overtime began");
    // Back in play, the match would be won a second time.
    let wins = json.matches("\"Declare Team Victory\"").count();
    assert_eq!(wins, 1);
}
