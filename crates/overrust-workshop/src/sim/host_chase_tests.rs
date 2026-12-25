//! `Host Player` outside test scripts, and the two forms of a chase.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

const VARS: &str = "variables { global: 0: a 1: b 2: i player: 0: p }\n";

fn run(rules: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(&format!("{VARS}{rules}"), 0, &mut d);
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

/// Every world a program is run in without a script.
fn worlds() -> Vec<Config> {
    ["skirmish", "duel", "full", "brawl", "bots"]
        .iter()
        .map(|n| scenario::by_name(n).expect("a scenario").config(200))
        .collect()
}

#[test]
fn the_host_is_one_player_for_the_whole_run() {
    for cfg in worlds() {
        let o = run(
            r#"rule("r") { event { Ongoing - Global; } actions {
                Wait(1.6, Ignore Condition);
                For Global Variable(i, 0, 60, 1);
                    Global.a = Append To Array(Global.a, Slot Of(Host Player));
                    Wait(0.016, Ignore Condition);
                End;
                Global.b = Count Of(Filtered Array(Global.a, Current Array Element != First Of(Global.a)));
            } }"#,
            &cfg,
        );
        assert_eq!(global(&o, "i"), "60");
        assert_eq!(global(&o, "b"), "0", "another host: {}", global(&o, "a"));
        assert!(
            !o.reliance
                .items
                .iter()
                .any(|r| r.id() == "oracle:host_player")
        );
    }
}

#[test]
fn a_rule_for_the_host_starts_once_and_for_one_player() {
    for cfg in worlds() {
        let o = run(
            r#"rule("r") { event { Ongoing - Each Player; All; All; }
                conditions { Event Player == Host Player; }
                actions { Global.a += 1; } }"#,
            &cfg,
        );
        assert_eq!(global(&o, "a"), "1");
    }
}

#[test]
fn before_the_players_join_there_is_no_host() {
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Host Player == Null;
            Wait(3, Ignore Condition);
            Global.b = Host Player == Null;
        } }"#,
        &Config {
            ticks: 300,
            ..Config::default()
        },
    );
    assert_eq!(
        (global(&o, "a"), global(&o, "b")),
        ("True".into(), "False".into())
    );
}

#[test]
fn a_chase_over_time_keeps_pace_with_the_same_chase_at_a_rate() {
    // 16 at 10 a second and 16 over 1.6 seconds: both 0.16 a tick.
    for (ticks, value) in [("1", "16"), ("5", "80"), ("50", "800"), ("101", "1600")] {
        let o = run(
            &format!(
                r#"rule("r") {{ event {{ Ongoing - Global; }} actions {{
                    Chase Global Variable At Rate(a, 16, 10, None);
                    Chase Global Variable Over Time(b, 16, 1.6, None);
                    Wait({ticks} * 0.016, Ignore Condition);
                    Stop Chasing Global Variable(a);
                    Stop Chasing Global Variable(b);
                    Global.a = Round To Integer(Global.a * 100, To Nearest);
                    Global.b = Round To Integer(Global.b * 100, To Nearest);
                }} }}"#
            ),
            &Config {
                ticks: 200,
                ..Config::from_start()
            },
        );
        let got = (global(&o, "a"), global(&o, "b"));
        assert_eq!(got, (value.into(), value.into()), "after {ticks} ticks");
    }
}
