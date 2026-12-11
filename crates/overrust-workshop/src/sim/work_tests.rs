//! Tests of the work classes and the on-change condition model.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn parse(src: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

fn run(src: &str, ticks: u32) -> Outcome {
    let cfg = Config {
        ticks,
        event_period: 0,
        ..Config::from_start()
    };
    simulate(&parse(src), &cfg)
}

const VARS: &str = "variables { global: 0: a 1: b 2: never 3: same 4: moving player: 0: p }\nsubroutines { 0: sub }\n";

#[test]
fn each_class_counts_what_it_says() {
    // One tick of work, once the players have joined, then the rule ends
    // (4 players).
    let src = format!(
        r#"{VARS}
rule("work") {{ event {{ Ongoing - Global; }} actions {{
    Wait(0.016, Ignore Condition);
    Global.a = Custom String("{{0}}", Custom String("x"));
    Global.b = Filtered Array(All Players(All Teams), Is Alive(Current Array Element));
    Global.b = Is True For Any(All Players(All Teams), Current Array Element == Players In Slot(0, Team 1));
    Global.b = Array Contains(Array(1, 2, 3), 2);
    Global.b = Index Of Array Value(Array(1, 2, 3), 9);
    Global.b = Remove From Array(Array(1, 2, 3), 2);
    Modify Global Variable(b, Remove From Array By Value, 7);
    Global.a = Ray Cast Hit Position(Vector(0, 0, 0), Vector(1, 0, 0), Null, Null, True);
    Global.a = Ray Cast Hit Player(Vector(0, 0, 0), Vector(1, 0, 0), Null, Null, True);
    Global.a = Nearest Walkable Position(Vector(0, 0, 0));
    Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, Visible To Position and Radius);
    Create HUD Text(All Players(All Teams), Custom String("h"), Null, Null, Left, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility);
    Destroy All Effects;
    Destroy HUD Text(Last Text ID);
    Call Subroutine(sub);
    Start Rule(sub, Do Nothing);
}} }}
rule("sub") {{ event {{ Subroutine; sub; }} actions {{ Global.a = 1; }} }}
"#
    );
    let o = run(&src, 5);
    let w = o.cost.work;
    let want = [
        (Class::CustomString, 3),
        // Filtered: 4; Any: 1 (Player 0 first); Contains: 2; Index Of: 3
        // (not found); Remove: 3; the modification: 0 elements (b is
        // the array {1, 3}: 2).
        (Class::ArrayElement, 4 + 1 + 2 + 3 + 3 + 2),
        (Class::Raycast, 2),
        (Class::NearestWalkable, 1),
        (Class::EntityCreate, 2),
        (Class::EntityDestroy, 2),
        (Class::CallSubroutine, 1),
        (Class::StartRule, 1),
    ];
    for (c, n) in want {
        assert_eq!(w.get(c), n, "{}: {:?}", c.name(), w);
        assert_eq!(o.cost.peak.get(c), n, "peak {}", c.name());
        assert_eq!(o.rules[0].work.get(c), n, "rule 0 {}", c.name());
    }
    assert_eq!(w.get(Class::Action), o.cost.actions);
    assert_eq!(
        w.get(Class::Value) + w.get(Class::ConditionValue),
        o.cost.values
    );
    assert_eq!(o.cost.peak.get(Class::Action), o.cost.peak_actions);
}

#[test]
fn the_busiest_tick_is_per_class() {
    let src = format!(
        r#"{VARS}
rule("tick") {{ event {{ Ongoing - Global; }} actions {{
    Global.a = Custom String("x");
    Wait(0.016, Ignore Condition);
    Loop;
}} }}
"#
    );
    let o = run(&src, 50);
    assert_eq!(o.cost.work.get(Class::CustomString), 50);
    assert_eq!(o.cost.peak.get(Class::CustomString), 1);
    assert_eq!(o.cost.peak.get(Class::Action), 3);
}

fn rule_named(p: &Program, name: &str) -> usize {
    p.rules.iter().position(|r| r.name == name).unwrap()
}

#[test]
fn on_change_counts_checks_whose_inputs_may_have_changed() {
    let src = format!(
        r#"{VARS}
rule("writer") {{ event {{ Ongoing - Global; }} actions {{
    Global.same = 0;
    Global.moving += 1;
    Wait(0.016, Ignore Condition);
    Loop;
}} }}
rule("never written") {{ event {{ Ongoing - Global; }} conditions {{ Global.never == 1; }} actions {{ }} }}
rule("written, same value") {{ event {{ Ongoing - Global; }} conditions {{ Global.same == 1; }} actions {{ }} }}
rule("changing") {{ event {{ Ongoing - Global; }} conditions {{ Global.moving < 0; }} actions {{ }} }}
rule("volatile") {{ event {{ Ongoing - Global; }} conditions {{ Global.never == 1; X Component Of(Position Of(Host Player)) > 1000; }} actions {{ }} }}
rule("event-driven") {{ event {{ Ongoing - Global; }} conditions {{ Number Of Living Players(All Teams) == 0; }} actions {{ }} }}
rule("mine") {{ event {{ Ongoing - Each Player; All; All; }} conditions {{ Event Player.p == 9; }} actions {{ }} }}
rule("set p of player 0") {{ event {{ Ongoing - Global; }} actions {{
    Set Player Variable(Players In Slot(0, Team 1), p, Total Time Elapsed + 1);
    Wait(0.016, Ignore Condition);
    Loop;
}} }}
"#
    );
    let p = parse(&src);
    let ticks = 100;
    let cfg = Config {
        ticks,
        event_period: 0,
        ..Config::from_start()
    };
    let o = simulate_on_change(&p, &cfg);
    assert_eq!(simulate(&p, &cfg).cost.on_change, None);
    let r = |name: &str| o.rules[rule_named(&p, name)];
    let t = u64::from(ticks);
    for name in [
        "never written",
        "written, same value",
        "changing",
        "volatile",
        "event-driven",
    ] {
        assert_eq!(r(name).condition_checks, t, "{name}");
    }
    let oc = |name: &str| {
        let w = r(name);
        (
            w.on_change.unwrap().checks,
            w.on_change_strict.unwrap().checks,
        )
    };
    assert_eq!(oc("never written"), (1, 1));
    // Written every tick (before the check, from the tick after the
    // first), never changed.
    assert_eq!(oc("written, same value"), (t, 1));
    assert_eq!(oc("changing"), (t, t));
    assert_eq!(oc("volatile"), (t, t));
    // Nobody dies: the first check, and the one after the players join
    // (the first pass saw nobody, so no living player).
    assert_eq!(oc("event-driven"), (2, 2));
    // Four instances; only player 0's variable is written, each tick from
    // tick 1 (the writer's first pass saw no player). Its wait resumes
    // before the check (`Order::ResumedFirst`); in list order the write
    // comes after the check, and one check fewer sees it changed.
    assert_eq!(r("mine").condition_checks, 4 * t);
    assert_eq!(oc("mine"), (t + 3, t + 3));
    let listed = Config {
        schedule: Schedule {
            order: Order::Listed,
            ..cfg.schedule
        },
        ..cfg.clone()
    };
    let l = simulate_on_change(&p, &listed).rules[rule_named(&p, "mine")];
    assert_eq!(
        (
            l.on_change.unwrap().checks,
            l.on_change_strict.unwrap().checks
        ),
        (t + 2, t + 2)
    );
    // Values follow the checks counted.
    let n = r("volatile");
    assert_eq!(n.on_change.unwrap().values, n.condition_values);
    let w = r("never written");
    assert_eq!(w.on_change.unwrap().values * t, w.condition_values);
    // Totals are the rules' sums.
    let sum: u64 = o.rules.iter().map(|w| w.on_change.unwrap().checks).sum();
    assert_eq!(o.cost.on_change.unwrap().checks, sum);
    let classes = o.cost.classes(ConditionModel::OnChange).unwrap();
    assert_eq!(classes.get(Class::ConditionCheck), sum);
}

#[test]
fn deaths_are_changes_for_event_driven_conditions() {
    let src = format!(
        r#"{VARS}
rule("event-driven") {{ event {{ Ongoing - Global; }} conditions {{ Number Of Living Players(All Teams) == 0; }} actions {{ }} }}
"#
    );
    let p = parse(&src);
    let cfg = Config {
        ticks: 400,
        event_period: 0,
        death_period: 50,
        ..Config::from_start()
    };
    let o = simulate_on_change(&p, &cfg);
    let w = o.rules[0];
    let n = w.on_change.unwrap().checks;
    assert!(n > 2 && n < w.condition_checks / 4, "{w:?}");
}

#[test]
fn accounting_changes_nothing_but_the_counts() {
    let src = format!(
        r#"{VARS}
rule("r") {{ event {{ Ongoing - Each Player; All; All; }} conditions {{ Event Player.p < 50; }} actions {{
    Event Player.p += Random Integer(0, 3);
    Global.a = Filtered Array(All Players(All Teams), Current Array Element.p > Random Real(0, 40));
    Small Message(Event Player, Custom String("{{0}}", Count Of(Global.a)));
    Wait(0.1, Abort When False);
    Loop;
}} }}
"#
    );
    let p = parse(&src);
    for cfg in [
        Config::from_start(),
        Config {
            scripted: true,
            event_period: 20,
            death_period: 60,
            ..Config::from_start()
        },
    ] {
        let a = simulate_on_change(&p, &cfg);
        let b = simulate_unaccounted(&p, &cfg);
        assert_eq!(a.effects.len(), b.effects.len());
        assert!(a.effects.iter().zip(&b.effects).all(|(x, y)| x.same(y)));
        assert_eq!(format!("{:?}", a.globals), format!("{:?}", b.globals));
        assert_eq!(format!("{:?}", a.players), format!("{:?}", b.players));
        assert_eq!(a.stop, b.stop);
        assert_eq!(
            (a.cost.actions, a.cost.values, a.cost.condition_checks),
            (b.cost.actions, b.cost.values, b.cost.condition_checks)
        );
        assert!(a.cost.work.get(Class::CustomString) > 0);
        assert_eq!(b.cost.work.get(Class::CustomString), 0);
        assert!(a.cost.on_change.is_some());
        assert_eq!(b.cost.on_change, None);
    }
}
