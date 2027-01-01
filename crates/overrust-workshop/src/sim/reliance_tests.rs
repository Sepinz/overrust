//! Choices of the simulator that no run recorded (the second audit of the
//! ledger, 2026-12-13). Each test runs the choice and asks that the run
//! names it, and that the measured case beside it does not.

use super::*;
use crate::parse_workshop;
use fidelity::Evidence;
use overrust_syntax::Diagnostics;

const VARS: &str =
    "variables { global: 0: a 1: b 2: c 3: d 4: e 5: f player: 0: p }\nsubroutines { 0: sub }\n";

fn run_cfg(rules: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(&format!("{VARS}{rules}"), 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

fn world(scripted: bool) -> Config {
    Config {
        ticks: 60,
        scripted,
        event_period: 0,
        ..Config::from_start()
    }
}

fn global_rule(actions: &str) -> String {
    format!("rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}")
}

/// One global rule in the world the commands use.
fn row(actions: &str) -> Outcome {
    run_cfg(&global_rule(actions), &world(false))
}

/// The same in the scripted world.
fn scripted(actions: &str) -> Outcome {
    run_cfg(&global_rule(actions), &world(true))
}

fn relies(o: &Outcome, id: &str) -> bool {
    o.reliance.items.iter().any(|r| r.id() == id)
}

fn global(o: &Outcome, name: &str) -> String {
    o.globals
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

fn evidence_of(id: &str) -> Evidence {
    fidelity::REGISTRY
        .iter()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("no ledger entry {id}"))
        .evidence
}

/// Each entry: what relies on it, and the neighbour that does not. A run
/// records a measured entry it used as it does an assumed one.
fn check(id: &str, evidence: Evidence, uses: &[&str], not: &[&str]) {
    assert_eq!(evidence_of(id), evidence, "{id}");
    for a in uses {
        assert!(relies(&row(a), id), "{id}: {a}");
    }
    for a in not {
        assert!(!relies(&row(a), id), "{id}, not: {a}");
    }
}

#[test]
fn a_modify_at_index_minus_one_adds_to_element_0() {
    // e06-assumptions.ow A1; arrays.ow Q8a read a Set.
    check(
        "array.negative-modify",
        Evidence::Measured,
        &["Global.a = Array(1, 2); Modify Global Variable At Index(a, -1, Add, 5);"],
        &["Global.a = Array(1, 2); Global.a[-1] = 5;"],
    );
    let o = row("Global.a = Array(1, 2); Modify Global Variable At Index(a, -1, Add, 5);");
    assert_eq!(global(&o, "a"), "{6, 2}");
}

#[test]
fn removing_by_an_odd_index_is_recorded() {
    check(
        "array.remove-index",
        Evidence::Assumed,
        &[
            "Global.a = Array(1, 2); Modify Global Variable(a, Remove From Array By Index, -1);",
            "Global.a = Array(1, 2); Modify Global Variable(a, Remove From Array By Index, 0.5);",
            "Global.a = Array(1, 2); Modify Global Variable(a, Remove From Array By Index, 2);",
        ],
        &["Global.a = Array(1, 2); Modify Global Variable(a, Remove From Array By Index, 1);"],
    );
}

#[test]
fn equal_ranks_of_a_sort_are_recorded() {
    check(
        "array.sort-ties",
        Evidence::Assumed,
        &["Global.a = Sorted Array(Array(3, 4, 1), 0);"],
        &["Global.a = Sorted Array(Array(3, 4, 1), Current Array Element);"],
    );
}

#[test]
fn a_for_with_a_stop_that_is_no_constant_is_recorded() {
    let body = "Global.b += 1; End;";
    check(
        "sched.for-reevaluates",
        Evidence::Measured,
        &[&format!(
            "Global.c = 3; For Global Variable(a, 0, Global.c, 1); {body}"
        )],
        &[&format!("For Global Variable(a, 0, 3, 1); {body}")],
    );
}

#[test]
fn a_for_reads_its_stop_before_every_turn() {
    // e06-assumptions.ow F1, F2 (2026-12-21): a stop the body changes on
    // the first turn gave 6 turns raised from 3 to 6, and 3 lowered from 6.
    for (from, to, turns) in [(3, 6, "6"), (6, 3, "3")] {
        let o = row(&format!(
            "Global.c = {from}; For Global Variable(a, 0, Global.c, 1); Global.b += 1; Global.c = {to}; End;"
        ));
        assert_eq!(global(&o, "b"), turns, "stop from {from} to {to}");
    }
}

#[test]
fn a_for_with_a_step_that_is_no_constant_is_recorded() {
    let body = "Global.b += 1; End;";
    check(
        "sched.for-step",
        Evidence::Assumed,
        &[&format!(
            "Global.c = 1; For Global Variable(a, 0, 3, Global.c); {body}"
        )],
        &[&format!(
            "Global.c = 3; For Global Variable(a, 0, Global.c, 1); {body}"
        )],
    );
}

#[test]
fn wait_until_is_recorded_and_the_length_of_a_wait_is_not() {
    // Nearly every run waits, so the page has the entry and no run names it.
    assert_eq!(evidence_of("sched.wait-length"), Evidence::Assumed);
    assert!(
        row("Wait(0.25, Ignore Condition);")
            .reliance
            .items
            .is_empty()
    );
    check(
        "sched.wait-until",
        Evidence::Derived,
        &["Wait Until(Global.a == 1, 0.1);"],
        &[
            "Wait Until(Global.a == 0, 0.1);",
            // As a `#[test]` waits for its players.
            "Wait Until(Number Of Players(All Teams) >= 9, 0.1);",
        ],
    );
}

#[test]
fn start_rule_and_odd_skips_are_recorded() {
    let sub = "rule(\"s\") { event { Subroutine; sub; } actions { Global.b = 1; } }";
    let start = run_cfg(
        &format!("{} {sub}", global_rule("Start Rule(sub, Restart Rule);")),
        &world(false),
    );
    assert!(relies(&start, "sched.start-rule"));
    let call = run_cfg(
        &format!("{} {sub}", global_rule("Call Subroutine(sub);")),
        &world(false),
    );
    assert!(!relies(&call, "sched.start-rule"));
    check(
        "exec.skip-count",
        Evidence::Assumed,
        &["Skip(0.5); Global.a = 1;", "Skip(-1); Global.a = 1;"],
        &["Skip(1); Global.a = 1; Global.b = 1;"],
    );
}

#[test]
fn chases_are_recorded_whether_they_reevaluate_or_not() {
    check(
        "chase.step",
        Evidence::Assumed,
        &["Chase Global Variable At Rate(a, 10, 1, None);"],
        &["Global.a = 10;"],
    );
}

#[test]
fn texts_at_the_edge_of_two_decimals_are_recorded() {
    check(
        "text.number-edge",
        Evidence::Assumed,
        &[
            "Global.a = Custom String(\"{0}\", -0.001);",
            "Global.a = Custom String(\"{0}\", 0.125);",
            "Global.a = Custom String(\"{0}\", Vector(0, 0.125, 0));",
        ],
        &[
            "Global.a = Custom String(\"{0}\", 0.5);",
            "Global.a = Custom String(\"{0}\", 89.9998);",
            "Global.a = Custom String(\"{0}\", -7);",
        ],
    );
}

#[test]
fn comparing_values_of_different_kinds_is_recorded() {
    check(
        "compare.array-number",
        Evidence::Derived,
        &["Global.a = Array(5, 6); Global.b = Global.a == 5;"],
        &[
            "Global.a = Empty Array; Global.b = Global.a == 5;",
            "Global.a = Array(5, 6); Global.b = Global.a == True;",
        ],
    );
    check(
        "compare.number-other",
        Evidence::Derived,
        &[
            "Global.a = Vector(3, 4, 5); Global.b = Global.a == 3;",
            "Global.a = Custom String(\"5\"); Global.b = 5 == Global.a;",
        ],
        &["Global.a = 5; Global.b = Global.a == 5;"],
    );
    // The forms read in game, and their neighbours.
    let forms = [
        ("Vector(1, 0, 0)", "True"),
        ("Custom String(\"5\")", "True"),
        ("Hero(Ana)", "True"),
        ("Team 1", "True"),
        ("Array(1, 2)", "True"),
        ("Empty Array", "False"),
    ]
    .map(|(v, b)| format!("Global.a = {v}; Global.b = {b} == Global.a;"));
    let other = [
        ("Vector(1, 0, 0)", "False"),
        ("Vector(0, 0, 0)", "True"),
        ("Array(0, 7)", "True"),
        ("Empty Array", "True"),
        ("Button(Jump)", "True"),
    ]
    .map(|(v, b)| format!("Global.a = {v}; Global.b = {b} == Global.a;"));
    let refs = |v: &[String]| {
        v.iter()
            .map(|s| s.clone().leak() as &str)
            .collect::<Vec<_>>()
    };
    let (forms, other) = (refs(&forms), refs(&other));
    check("compare.bool-other", Evidence::Derived, &forms, &other);
    check(
        "compare.bool-other-unread",
        Evidence::Assumed,
        &other,
        &forms,
    );
    check(
        "compare.kinds",
        Evidence::Assumed,
        &["Global.a = Vector(1, 0, 0); Global.b = Global.a == Custom String(\"x\");"],
        &[
            "Global.a = Vector(0, 0, 0); Global.b = Global.a == Null;",
            "Global.b = Global.a == True;",
            "Global.a = Vector(1, 0, 0); Global.b = Global.a == True;",
        ],
    );
}

#[test]
fn conditions_on_values_that_are_no_bool_or_number_are_recorded() {
    let read = [
        "Global.a = Vector(1, 0, 0); If(Global.a); Global.b = 1; End;",
        "Global.a = Array(0); Global.b = Not(Global.a);",
    ];
    let unread = [
        "Global.a = Button(Jump); Global.b = Not(Global.a);",
        "Global.a = Array(Array(1), 2); Global.b = Not(Global.a);",
    ];
    let numbers = "If(Global.a); Global.b = 1; End; Global.c = Not(3);";
    check(
        "logic.truthiness-read",
        Evidence::Derived,
        &read,
        &[unread[0], unread[1], numbers],
    );
    check(
        "logic.truthiness",
        Evidence::Assumed,
        &unread,
        &[read[0], read[1], numbers],
    );
}

#[test]
fn a_number_where_a_vector_is_expected_is_recorded() {
    let distance = "Global.a = 3; Global.b = Distance Between(Global.a, Vector(0, 0, 0));";
    let second = "Global.a = 3; Global.b = Distance Between(Vector(1, 0, 0), Global.a);";
    let towards = "Global.a = 3; Global.b = Vector Towards(Vector(1, 0, 0), Global.a);";
    let x = "Global.a = 3; Global.b = X Component Of(Global.a);";
    let vectors = "Global.b = Distance Between(Vector(1, 0, 0), Vector(0, 0, 0)); \
        Global.b = Vector Towards(Vector(1, 0, 0), Vector(0, 0, 0));";
    check(
        "num.vector-argument",
        Evidence::Unknown,
        &[
            "Global.a = 3; Global.b = Z Component Of(Global.a);",
            "Global.a = 3; Global.b = Direction Towards(Vector(1, 0, 0), Global.a);",
        ],
        &[distance, second, towards, x, vectors],
    );
    check(
        "num.distance-from-number",
        Evidence::Derived,
        &[distance, second],
        &[towards, vectors],
    );
    check(
        "num.towards-number",
        Evidence::Derived,
        &[towards],
        &[second, vectors],
    );
    check(
        "num.component-of-number",
        Evidence::Derived,
        &[x],
        &["Global.b = X Component Of(Vector(3, 4, 5));"],
    );
}

#[test]
fn powers_of_negative_bases_other_than_those_read_are_derived() {
    assert_eq!(evidence_of("num.power-negative-other"), Evidence::Derived);
    let o = row("Global.a = -3; Global.b = Raise To Power(Global.a, 2);");
    assert_eq!(global(&o, "b"), "0");
}

#[test]
fn the_order_of_a_player_list_is_recorded_where_one_is_picked() {
    let late = |a: &str| {
        run_cfg(
            &global_rule(&format!("Wait(0.9, Ignore Condition); {a}")),
            &Config {
                ticks: 120,
                ..world(false)
            },
        )
    };
    for a in [
        "Global.a = First Of(All Players(All Teams));",
        "Global.a = All Players(All Teams)[1];",
        "Global.a = Last Of(All Players(All Teams));",
    ] {
        assert!(relies(&late(a), "world.player-order"), "{a}");
    }
    let o = late("Global.a = Count Of(All Players(All Teams));");
    assert!(!relies(&o, "world.player-order"));
    assert_eq!(evidence_of("world.player-order"), Evidence::Assumed);
}

#[test]
fn damage_by_nobody_hurts_and_raises_no_event() {
    // verify.ovr A1 (2026-11-28): health 250 to 220, no event.
    assert_eq!(evidence_of("event.damage-null"), Evidence::Derived);
    let rules = format!(
        "{} rule(\"took\") {{ event {{ Player Took Damage; All; All; }} actions {{ Global.b += 1; }} }}",
        global_rule(
            "Wait(0.2, Ignore Condition); Damage(Players In Slot(0, Team 1), Null, 30); Wait(0.1, Ignore Condition); Global.a = Health(Players In Slot(0, Team 1)) < Max Health(Players In Slot(0, Team 1));"
        )
    );
    let o = run_cfg(&rules, &world(true));
    assert_eq!(global(&o, "a"), "True");
    assert_eq!(global(&o, "b"), "0");
}

#[test]
fn bots_teams_and_scores_of_the_scripted_world_are_recorded() {
    let bot = |team: &str, slot: &str| {
        scripted(&format!(
            "Create Dummy Bot(Hero(Ana), {team}, {slot}, Vector(0, 0, 0), Forward);"
        ))
    };
    assert!(relies(&bot("All Teams", "3"), "world.bot-slot"));
    assert!(relies(&bot("Team 2", "-1"), "world.bot-slot"));
    assert!(!relies(&bot("Team 2", "3"), "world.bot-slot"));
    assert!(relies(
        &scripted("Set Team Score(Team 1, 5);"),
        "world.team-score-actions"
    ));
    assert!(relies(
        &scripted(
            "Wait(0.2, Ignore Condition); Move Player To Team(Players In Slot(0, Team 1), Team 2, -1);"
        ),
        "world.move-to-team"
    ));
    assert!(relies(
        &scripted(
            "Wait(0.2, Ignore Condition); Global.a = Is In Spawn Room(Players In Slot(0, Team 1));"
        ),
        "world.hero-select"
    ));
}

#[test]
fn a_team_filter_that_ends_a_running_rule_is_recorded() {
    // Check A22c read a hero filter.
    let looping = |filter: &str, change: &str| {
        run_cfg(
            &format!(
                "rule(\"loop\") {{ event {{ Ongoing - Each Player; {filter}; }} actions {{ Wait(0.05, Ignore Condition); Loop; }} }} {}",
                global_rule(&format!("Wait(0.3, Ignore Condition); {change}"))
            ),
            &world(true),
        )
    };
    let host = "Players In Slot(0, Team 1)";
    let team = looping(
        "Team 1; All",
        &format!("Move Player To Team({host}, Team 2, 5);"),
    );
    assert!(relies(&team, "sched.filter-ends-other"));
    let all = looping(
        "All; All",
        &format!("Move Player To Team({host}, Team 2, 5);"),
    );
    assert!(!relies(&all, "sched.filter-ends-other"));
}

#[test]
fn several_events_of_a_kind_in_one_tick_are_recorded() {
    let hits = |n: usize| {
        let d = "Damage(Players In Slot(0, Team 1), Players In Slot(0, Team 1), 1); ".repeat(n);
        scripted(&format!("Wait(0.2, Ignore Condition); {d}"))
    };
    assert!(relies(&hits(2), "event.several-in-one-tick"));
    assert!(!relies(&hits(1), "event.several-in-one-tick"));
    // One rule on the events, or none, rests on no order between rules.
    assert!(!relies(&hits(2), "event.several-rules-order"));
}

#[test]
fn several_rules_on_the_same_several_events_are_recorded() {
    let took = |name: &str, event: &str| {
        format!(
            "rule(\"{name}\") {{ event {{ {event}; All; All; }} actions {{ Global.b += 1; }} }} "
        )
    };
    let run = |n: usize, second: &str| {
        let d = "Damage(Players In Slot(0, Team 1), Players In Slot(0, Team 2), 1); ".repeat(n);
        let src = format!(
            "{VARS}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.2, Ignore Condition); {d} }} }} {}{}",
            took("one", "Player Took Damage"),
            took("two", second),
        );
        run_cfg(&src, &world(true))
    };
    let order = "event.several-rules-order";
    let both = run(2, "Player Took Damage");
    assert_eq!(global(&both, "b"), "4");
    assert!(relies(&both, order));
    // One event each, or events of two kinds: no order between the runs of
    // one rule and another's on the same events.
    assert!(!relies(&run(1, "Player Took Damage"), order));
    assert!(!relies(&run(2, "Player Dealt Damage"), order));
}

#[test]
fn the_rules_whose_event_never_happened_are_found() {
    let src = format!(
        "{VARS}{} \
         rule(\"left\") {{ event {{ Player Left Match; All; All; }} actions {{ Global.b = 1; }} }} \
         rule(\"joined\") {{ event {{ Player Joined Match; All; All; }} actions {{ Global.c = 1; }} }} \
         rule(\"each\") {{ event {{ Ongoing - Each Player; All; All; }} actions {{ Global.d = 1; }} }} \
         rule(\"nobody\") {{ event {{ Ongoing - Each Player; Team 2; Slot 5; }} actions {{ Global.e = 1; }} }} \
         disabled rule(\"off\") {{ event {{ Player Left Match; All; All; }} actions {{ Global.f = 1; }} }}",
        global_rule("Global.a = 1;")
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 300,
        ..Config::default()
    };
    let o = simulate(&p, &cfg);
    let names: Vec<String> = never_ran::never_ran(&p, &[&o])
        .into_iter()
        .map(|u| u.rule)
        .collect();
    assert_eq!(names, ["left", "nobody"]);
    let worlds = [scenario::by_name("skirmish").expect("a world")];
    let c = compare::compare_relying(&p, &p, &worlds, 300);
    assert!(c.difference.is_none());
    assert!(c.never_ran[0].iter().any(|u| u.rule == "left"));
    assert_eq!(c.never_ran[0], c.never_ran[1]);
}

#[test]
fn the_unchanged_condition_count_has_an_entry_that_no_run_names() {
    // It is about the work counts: no result of a run rests on it.
    assert_eq!(evidence_of("cond.unchanged"), Evidence::Contradicted);
}
