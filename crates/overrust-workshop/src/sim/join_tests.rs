//! The join-slot readings of `evidence/join-filter-2026-12-08` (JF): what
//! the game showed in the tick a player joined, and which `Player Left
//! Match` rules a bot that gave way fired
//! (`sched.join-slot-tick`, `sched.join-slot-left`), and `Destroy Dummy
//! Bot`'s own leave (`sched.destroy-left`); and `Match Time` after a `Set Match
//! Time` (`world.match-time`).

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn run_cfg(src: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

fn global(o: &Outcome, name: &str) -> String {
    o.globals
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

fn relied(o: &Outcome) -> Vec<String> {
    o.reliance.items.iter().map(fidelity::Relied::id).collect()
}

/// JF's world: the host (Team 1 slot 0) and two lobby AI (Team 1 slot 1,
/// Team 2 slot 0), the first pass making a bot in each of those three
/// slots; `n` of them present.
fn jf_config(n: usize, scripted: bool) -> Config {
    let players = [(0, 1), (1, 1), (0, 2)]
        .iter()
        .take(n)
        .map(|&(slot, team)| SimPlayer::new(slot, team, 0, [0.0; 3]))
        .collect();
    let base = Config::from_start();
    Config {
        ticks: 300,
        players,
        scripted,
        bots: !scripted,
        event_period: 0,
        schedule: Schedule {
            join: Join::After(JOIN_DELAY_TICKS),
            ..Schedule::from_start()
        },
        ..base
    }
}

const VARS: &str = "variables { global: 0: b0 1: b1 2: b2 3: lall 4: lt1 5: lt2 6: lana 7: lslot1 8: lmercy 9: lt1s0 10: samp 11: codes player: 0: mybot 1: ps }\n";

const FIRST_PASS: &str = r#"rule("first pass") { event { Ongoing - Global; } actions {
    Create Dummy Bot(Hero(Ana), Team 1, 0, Vector(0, 0, 0), Vector(0, 0, 1));
    Global.b0 = Last Created Entity;
    Create Dummy Bot(Hero(Mercy), Team 1, 1, Vector(3, 0, 0), Vector(0, 0, 1));
    Global.b1 = Last Created Entity;
    Create Dummy Bot(Hero(Moira), Team 2, 0, Vector(6, 0, 0), Vector(0, 0, 1));
    Global.b2 = Last Created Entity;
} }"#;

const LEFT_RULES: &str = r#"
rule("left all") { event { Player Left Match; All; All; } actions { Global.lall += 1; } }
rule("left team 1") { event { Player Left Match; Team 1; All; } actions { Global.lt1 += 1; } }
rule("left team 2") { event { Player Left Match; Team 2; All; } actions { Global.lt2 += 1; } }
rule("left ana") { event { Player Left Match; All; Ana; } actions { Global.lana += 1; } }
rule("left slot 1") { event { Player Left Match; All; Slot 1; } actions { Global.lslot1 += 1; } }
rule("left mercy") { event { Player Left Match; All; Mercy; } actions { Global.lmercy += 1; } }
rule("left team 1 slot 0") { event { Player Left Match; Team 1; Slot 0; } actions { Global.lt1s0 += 1; } }"#;

/// JF's sample rule: four samples a tick apart, from the join, of
/// `Entity Exists(bot) + 2 * Is Dummy Bot(Players In Slot) + 10 * Number Of
/// Players(team)`.
const SAMPLE: &str = r#"
rule("joined") { event { Player Joined Match; All; All; } conditions { Is Dummy Bot(Event Player) == False; } actions {
    Event Player.mybot = Array(Global.b0, Global.b1, Global.b2)[(Team Of(Event Player) == Team 2) * 2 + Slot Of(Event Player)];
    Event Player.ps = Empty Array;
    Modify Player Variable(Event Player, ps, Append To Array, Entity Exists(Event Player.mybot) + 2 * Is Dummy Bot(Players In Slot(Slot Of(Event Player), Team Of(Event Player))) + 10 * Number Of Players(Team Of(Event Player)));
    Wait(0.016, Ignore Condition);
    Modify Player Variable(Event Player, ps, Append To Array, Entity Exists(Event Player.mybot) + 2 * Is Dummy Bot(Players In Slot(Slot Of(Event Player), Team Of(Event Player))) + 10 * Number Of Players(Team Of(Event Player)));
    Wait(0.016, Ignore Condition);
    Modify Player Variable(Event Player, ps, Append To Array, Entity Exists(Event Player.mybot) + 2 * Is Dummy Bot(Players In Slot(Slot Of(Event Player), Team Of(Event Player))) + 10 * Number Of Players(Team Of(Event Player)));
    Wait(0.016, Ignore Condition);
    Modify Player Variable(Event Player, ps, Append To Array, Entity Exists(Event Player.mybot) + 2 * Is Dummy Bot(Players In Slot(Slot Of(Event Player), Team Of(Event Player))) + 10 * Number Of Players(Team Of(Event Player)));
    Modify Global Variable(samp, Append To Array, Event Player.ps);
} }"#;

fn src(rules: &[&str]) -> String {
    format!("{VARS}{}", rules.join("\n"))
}

#[test]
fn the_bot_stays_for_the_join_tick_and_the_slot_reads_as_measured() {
    // JF F4 to F6 (runs f1 to f4): the host 33 20 20 20, the AI in Team 1
    // slot 1 31 20 20 20, the AI in Team 2 slot 0 21 10 10 10 (the arrays
    // append flat; the first 0 is `samp` before it is set). The game joined the AI before the host; the simulator
    // joins in world order (`sched.join-order`, contradicted). The AI's
    // samples and the host's first read as in game. The host's second
    // counts the Team 1 AI, who has joined by then while bot 1 is still
    // there: 30, where the game read 20. That is pinned as the known
    // contradiction.
    let o = run_cfg(&src(&[FIRST_PASS, SAMPLE]), &jf_config(3, true));
    assert_eq!(
        global(&o, "samp"),
        "{0, 33, 30, 20, 20, 31, 20, 20, 20, 21, 10, 10, 10}"
    );
    let r = relied(&o);
    assert!(!r.iter().any(|x| x == "sched.join-slot-tick"), "{r:?}");
    assert!(r.iter().any(|x| x == "sched.join-order"), "{r:?}");
    assert!(r.iter().any(|x| x == "sched.join-slot"), "{r:?}");
}

#[test]
fn the_host_alone_reads_the_bot_in_the_join_tick() {
    // JF f1, f2 (host alone): F4 `0: 33 20 20 20`.
    let o = run_cfg(&src(&[FIRST_PASS, SAMPLE]), &jf_config(1, true));
    assert_eq!(global(&o, "samp"), "{0, 33, 20, 20, 20}");
}

#[test]
fn only_unfiltered_leave_rules_fire_for_a_displaced_bot() {
    // JF F1 to F3: with the host alone one leave (ALL 1), with the two AI
    // three; every filtered rule 0.
    for (n, all) in [(1, "1"), (3, "3")] {
        for scripted in [true, false] {
            let o = run_cfg(&src(&[FIRST_PASS, LEFT_RULES]), &jf_config(n, scripted));
            assert_eq!(global(&o, "lall"), all, "{n} {scripted}");
            for filtered in ["lt1", "lt2", "lana", "lslot1", "lmercy", "lt1s0"] {
                assert_eq!(global(&o, filtered), "0", "{filtered} {n} {scripted}");
            }
        }
    }
}

#[test]
fn a_destroyed_bot_fires_player_left_match_in_both_worlds() {
    // events.ovr T8: `Destroy Dummy Bot` fires `Player Left Match` once for
    // a rule with no filter, and the player count drops by one.
    let make = r#"rule("make") { event { Ongoing - Global; } actions {
        Create Dummy Bot(Hero(Ana), Team 1, 5, Vector(0, 0, 0), Vector(0, 0, 1));
        Wait(2, Ignore Condition);
        Global.b0 = Count Of(All Players(All Teams));
        Destroy Dummy Bot(Team 1, 5);
        Wait(2, Ignore Condition);
        Global.b1 = Count Of(All Players(All Teams));
    } }"#;
    for scripted in [true, false] {
        let o = run_cfg(&src(&[make, LEFT_RULES]), &jf_config(1, scripted));
        assert_eq!(global(&o, "lall"), "1", "{scripted}");
        assert_eq!(global(&o, "b0"), "2", "{scripted}");
        assert_eq!(global(&o, "b1"), "1", "{scripted}");
        // A filtered rule is not measured for a destroyed bot: assumed.
        let r = relied(&o);
        assert!(r.iter().any(|x| x == "sched.destroy-left"), "{r:?}");
        let o = run_cfg(&src(&[make]), &jf_config(1, scripted));
        assert!(!relied(&o).iter().any(|x| x == "sched.destroy-left"));
    }
}

fn match_time_run(rules: &str) -> Outcome {
    let cfg = Config {
        ticks: 120,
        event_period: 0,
        ..Config::from_start()
    };
    run_cfg(
        &format!("variables {{ global: 0: m1 1: m2 2: m3 3: m0 }}\n{rules}"),
        &cfg,
    )
}

const MATCH_TIME_PROBE: &str = r#"rule("probe") { event { Ongoing - Global; } actions {
    Set Match Time(30);
    Global.m0 = Match Time;
    Pause Match Time;
    Wait(0.25, Ignore Condition);
    Global.m1 = Match Time;
    Set Match Time(True);
    Wait(0.25, Ignore Condition);
    Global.m2 = Match Time;
} }"#;

#[test]
fn match_time_follows_set_match_time_and_counts_down() {
    // F4j: 30 read 29.75 after `Wait(0.25)`, True set 1 second (0.75 after
    // the same wait). The simulator's ticks are 0.016 s, so 16 of them
    // read 29.744 and 0.744: 0.006 s under the game, as the entry says.
    let o = match_time_run(MATCH_TIME_PROBE);
    let num = |n: &str| global(&o, n).parse::<f64>().unwrap();
    assert_eq!(num("m0"), 30.0);
    assert_eq!(global(&o, "m1"), "29.74");
    assert_eq!(global(&o, "m2"), "0.74");
    let r = relied(&o);
    assert!(
        !r.iter()
            .any(|x| x.contains("match_time") && x.starts_with("oracle")),
        "{r:?}"
    );
    // The pause is not followed, and says so.
    assert!(r.iter().any(|x| x == "ignored:pause_match_time"), "{r:?}");
}

#[test]
fn match_time_before_any_set_is_still_the_oracle() {
    let o = match_time_run(
        r#"rule("r") { event { Ongoing - Global; } actions { Global.m1 = Match Time; } }"#,
    );
    let r = relied(&o);
    assert!(r.iter().any(|x| x == "oracle:match_time"), "{r:?}");
}

#[test]
fn match_time_holds_at_zero_and_says_it_is_unknown() {
    let o = match_time_run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Set Match Time(0.5);
            Wait(1, Ignore Condition);
            Global.m1 = Match Time;
        } }"#,
    );
    assert_eq!(global(&o, "m1"), "0");
    assert!(relied(&o).iter().any(|x| x == "world.match-time-end"));
}

#[test]
fn a_host_alone_does_not_rely_on_the_join_order() {
    let o = run_cfg(&src(&[FIRST_PASS, SAMPLE]), &jf_config(1, true));
    assert!(!relied(&o).iter().any(|x| x == "sched.join-order"));
}

#[test]
fn a_bot_destroyed_in_the_tick_it_gave_way_fires_one_leave() {
    // Destroy Dummy Bot on a bot the host's join displaced, in the join
    // tick: one `Player Left Match`, not two (`sched.destroy-left`).
    let rules = r#"rule("first") { event { Ongoing - Global; } actions {
        Create Dummy Bot(Hero(Ana), Team 1, 0, Vector(0, 0, 0), Vector(0, 0, 1));
    } }
    rule("joined") { event { Player Joined Match; All; All; } conditions { Is Dummy Bot(Event Player) == False; } actions {
        Destroy Dummy Bot(Team 1, 0);
    } }"#;
    for scripted in [true, false] {
        let o = run_cfg(&src(&[rules, LEFT_RULES]), &jf_config(1, scripted));
        assert_eq!(global(&o, "lall"), "1", "{scripted}");
        assert_eq!(global(&o, "lt1"), "0", "{scripted}");
        assert!(relied(&o).iter().any(|x| x == "sched.destroy-left"));
    }
}

#[test]
fn match_time_is_counted_in_simulator_ticks_and_a_negative_set_is_zero() {
    let o = match_time_run(MATCH_TIME_PROBE);
    assert!(relied(&o).iter().any(|x| x == "world.match-time-tick"));
    let o = match_time_run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Set Match Time(-5);
            Global.m1 = Match Time;
        } }"#,
    );
    assert_eq!(global(&o, "m1"), "0");
    assert!(relied(&o).iter().any(|x| x == "world.match-time-negative"));
}
