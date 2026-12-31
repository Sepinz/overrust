//! The proposed counts (`proposed.rs`): counted per tick in a series only,
//! once per occurrence, and never in the work vector.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

const VARS: &str = "variables { global: 0: a 1: b 2: c 3: bots player: 0: p }\n";

fn run(rules: &str, cfg: &Config) -> Outcome {
    let src = format!("{VARS}subroutines {{ 0: sub }}\n{rules}");
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

fn recorded(ticks: u32) -> Config {
    Config {
        ticks,
        bots: true,
        series: Some(Vec::new()),
        ..Config::from_start()
    }
}

fn total(o: &Outcome) -> proposed::Proposed {
    o.series
        .iter()
        .fold(proposed::Proposed::default(), |a, t| proposed::Proposed {
            state_issue: a.state_issue + t.proposed.state_issue,
            array_length: a.array_length + t.proposed.array_length,
            bots_present: 0,
        })
}

// Slots no starting player holds: a bot made in the first pass in a
// player's slot gives way when the player joins.
const MAKE_TWO: &str = r#"rule("make") { event { Ongoing - Global; } actions {
        Create Dummy Bot(Hero(Ana), Team 2, 4, Vector(0, 0, 0), Vector(0, 0, 1));
        Modify Global Variable(bots, Append To Array, Last Created Entity);
        Create Dummy Bot(Hero(Ana), Team 2, 5, Vector(0, 0, 0), Vector(0, 0, 1));
        Modify Global Variable(bots, Append To Array, Last Created Entity);
    } }"#;

#[test]
fn a_state_issue_counts_once_per_player_it_reaches() {
    // Two bots; each tick for 10 ticks the state is issued to both, and
    // once more to one: 3 a tick, first issue and repeats alike.
    let o = run(
        &format!(
            r#"{MAKE_TWO}
            rule("issue") {{ event {{ Ongoing - Global; }} actions {{
                Wait(0.016, Ignore Condition);
                For Global Variable(a, 0, 10, 1);
                    Start Scaling Player(Global.bots, 1, True);
                    Start Accelerating(Global.bots[0], Vector(0, 0, 0), 0, 0, To World, Direction Rate and Max Speed);
                    Wait(0.016, Ignore Condition);
                End;
            }} }}"#
        ),
        &recorded(40),
    );
    assert_eq!(total(&o).state_issue, 30);
    // The appends that build the list saw 0 elements, then 2: the 0 it
    // started as and the first bot.
    assert_eq!(total(&o).array_length, 2);
}

#[test]
fn array_length_counts_appends_and_removals_by_index_not_by_value() {
    let o = run(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(1, 2, 3, 4, 5);
            Modify Global Variable(a, Append To Array, 6);
            Modify Global Variable(a, Remove From Array By Index, 0);
            Modify Global Variable(a, Remove From Array By Value, 6);
        } }"#,
        &recorded(5),
    );
    // 5 before the append, 6 before the removal by index; the removal by
    // value is array_element's (5 compared), not array_length's.
    assert_eq!(total(&o).array_length, 11);
    assert_eq!(o.cost.work.get(work::Class::ArrayElement), 5);
}

#[test]
fn bots_present_is_the_count_at_each_ticks_end() {
    let o = run(
        &format!(
            r#"{MAKE_TWO}
            rule("go") {{ event {{ Ongoing - Global; }} actions {{
                Wait(0.16, Ignore Condition);
                Destroy All Dummy Bots;
            }} }}"#
        ),
        &recorded(30),
    );
    assert_eq!(o.series[0].proposed.bots_present, 2);
    assert_eq!(o.series[29].proposed.bots_present, 0);
}

#[test]
fn proposed_counts_need_a_series_and_leave_the_work_alone() {
    let rules = format!(
        r#"{MAKE_TWO}
        rule("issue") {{ event {{ Ongoing - Global; }} actions {{
            Start Scaling Player(Global.bots, 1, True);
            Wait(0.016, Ignore Condition);
            Loop;
        }} }}"#
    );
    let with = run(&rules, &recorded(20));
    let without = run(
        &rules,
        &Config {
            series: None,
            ..recorded(20)
        },
    );
    assert!(total(&with).state_issue > 0);
    assert!(without.series.is_empty());
    assert_eq!(with.cost, without.cost);
}

#[test]
fn array_counts_leave_cost_work_and_values_alone() {
    // The array paths count inside `modify`: with the series on or off,
    // under either counting, the run's cost (work vector included) and
    // its globals are the same.
    let rules = r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(1, 2, 3, 4, 5, 6, 7, 8);
            For Global Variable(b, 0, 20, 1);
                Modify Global Variable(a, Append To Array, Global.b);
                Modify Global Variable(a, Remove From Array By Index, 0);
                Modify Global Variable(a, Remove From Array By Value, 7);
                Modify Global Variable(a, Append To Array, 7);
            End;
            Wait(0.016, Ignore Condition);
            Loop;
        } }"#;
    let src = format!("{VARS}subroutines {{ 0: sub }}\n{rules}");
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    for sim in [simulate, simulate_on_change] {
        let with = sim(&p, &recorded(30));
        let without = sim(
            &p,
            &Config {
                series: None,
                ..recorded(30)
            },
        );
        assert!(total(&with).array_length > 0);
        assert!(without.series.is_empty());
        assert_eq!(with.cost, without.cost);
        assert_eq!(with.cost.work, without.cost.work);
        assert_eq!(
            format!("{:?}", with.globals),
            format!("{:?}", without.globals)
        );
    }
}
