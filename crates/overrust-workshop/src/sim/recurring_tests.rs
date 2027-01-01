//! Tests of what living entities and chases keep evaluating
//! (`recurring.rs`): when, how much, to whom it is counted, and that it
//! changes nothing else.

use super::work::Class;
use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn parse(src: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

fn cfg(ticks: u32) -> Config {
    Config {
        ticks,
        event_period: 0,
        rare_event_period: 0,
        death_period: 0,
        ..Config::from_start()
    }
}

fn run(src: &str, ticks: u32) -> Outcome {
    simulate(&parse(src), &cfg(ticks))
}

fn reeval(o: &Outcome) -> u64 {
    o.cost.work.get(Class::Reevaluation)
}

fn globals(o: &Outcome) -> Vec<String> {
    o.globals.iter().map(|(n, v)| format!("{n}={v}")).collect()
}

fn relied(o: &Outcome) -> Vec<String> {
    o.reliance.items.iter().map(fidelity::Relied::id).collect()
}

const VARS: &str = "variables { global: 0: a 1: b 2: c 3: d }\n";

/// A HUD text whose string changes, made at tick 0 by rule 0; `then` runs
/// after it in the same rule.
fn hud(option: &str, then: &str) -> String {
    format!(
        r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Create HUD Text(All Players(All Teams), Custom String("{{0}}", Global.a), Null, Null, Left, 0, Color(White), Color(White), Color(White), {option}, Default Visibility);
    {then}
}} }}
rule("count") {{ event {{ Ongoing - Global; }} actions {{
    Wait(0.016, Ignore Condition);
    Global.a += 1;
    Loop;
}} }}
"#
    )
}

/// The tick of the first effect whose description starts with `what`.
fn tick_of(o: &Outcome, what: &str) -> u32 {
    o.effects
        .iter()
        .find(|e| e.describe().starts_with(what))
        .unwrap_or_else(|| panic!("no {what}"))
        .tick
}

#[test]
fn an_entity_reevaluates_from_the_tick_after_its_creation_until_destroyed() {
    let o = run(
        &hud(
            "Visible To and String",
            "Wait(0.5, Ignore Condition); Destroy HUD Text(Last Text ID);",
        ),
        120,
    );
    let per_tick = o.cost.peak.get(Class::Reevaluation);
    assert!(per_tick > 0, "{:?}", o.cost.work);
    let made = tick_of(&o, "Create HUD Text");
    let gone = tick_of(&o, "Destroy HUD Text");
    assert!(gone > made + 1);
    // Re-evaluated at the end of each tick after the creation's, up to
    // the tick of the destroy, which runs in the rules, before that tick's
    // pass: so not in that tick.
    assert_eq!(reeval(&o), per_tick * u64::from(gone - made - 1));
    // The string's Custom String is a surcharge each time: once when
    // made, once a tick after.
    assert_eq!(
        o.rules[0].work.get(Class::CustomString),
        1 + u64::from(gone - made - 1)
    );
    // Counted to the rule that made it, not the one running last.
    assert_eq!(o.rules[0].work.get(Class::Reevaluation), reeval(&o));
    assert_eq!(o.rules[1].work.get(Class::Reevaluation), 0);
    assert!(relied(&o).contains(&"entity.reevaluation".to_string()));
}

#[test]
fn an_entity_left_alive_reevaluates_every_tick_to_the_end() {
    let o = run(&hud("Visible To and String", ""), 50);
    let per_tick = o.cost.peak.get(Class::Reevaluation);
    assert_eq!(reeval(&o), per_tick * 49);
}

#[test]
fn created_and_destroyed_in_one_tick_never_reevaluates() {
    let o = run(
        &hud("Visible To and String", "Destroy HUD Text(Last Text ID);"),
        30,
    );
    assert_eq!(reeval(&o), 0);
    assert!(!relied(&o).contains(&"entity.reevaluation".to_string()));
    let o = run(&hud("Visible To and String", "Destroy All HUD Text;"), 30);
    assert_eq!(reeval(&o), 0);
}

#[test]
fn destroy_all_ends_every_reevaluation() {
    let src = format!(
        r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    For Global Variable(b, 0, 3, 1);
        Create In-World Text(All Players(All Teams), Global.a, Vector(0, 0, 0), 1, Clip Against Surfaces, Visible To Position and String, Color(White), Default Visibility);
    End;
    Wait(0.1, Ignore Condition);
    Destroy All In-World Text;
}} }}
rule("count") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.016, Ignore Condition); Global.a += 1; Loop; }} }}
"#
    );
    let short = run(&src, 40);
    let long = run(&src, 120);
    assert!(reeval(&short) > 0);
    assert_eq!(reeval(&short), reeval(&long));
}

#[test]
fn constant_parts_and_no_option_cost_nothing() {
    // The string is constant and visibility is not re-evaluated.
    let src = format!(
        r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Create HUD Text(All Players(All Teams), Custom String("fixed"), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
    Create HUD Text(All Players(All Teams), Custom String("{{0}}", Global.a), Null, Null, Left, 0, Color(White), Color(White), Color(White), None, Default Visibility);
    Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, None);
}} }}
"#
    );
    let o = run(&src, 60);
    assert_eq!(reeval(&o), 0);
}

#[test]
fn reevaluation_is_not_counted_as_values_and_changes_nothing() {
    // The same program with and without re-evaluation, and the string
    // re-evaluates random values: what the program does, its values, its
    // actions and its tick budget's measure are the same.
    let src = |option: &str| {
        format!(
            r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Create HUD Text(All Players(All Teams), Custom String("{{0}}", Random Integer(0, 1000)), Null, Null, Left, 0, Color(White), Color(White), Color(White), {option}, Default Visibility);
}} }}
rule("draw") {{ event {{ Ongoing - Global; }} actions {{
    Wait(0.016, Ignore Condition);
    Modify Global Variable(c, Append To Array, Random Integer(0, 1000));
    Loop;
}} }}
"#
        )
    };
    let on = run(&src("Visible To and String"), 60);
    let off = run(&src("None"), 60);
    assert!(reeval(&on) > 0);
    assert_eq!(reeval(&off), 0);
    assert_eq!(globals(&on), globals(&off));
    assert_eq!(on.cost.values, off.cost.values);
    assert_eq!(on.cost.actions, off.cost.actions);
    assert_eq!(on.cost.peak_values, off.cost.peak_values);
    assert_eq!(
        on.cost.work.get(Class::Value),
        off.cost.work.get(Class::Value)
    );
    // Without accounting it is not done at all.
    let bare = simulate_unaccounted(&parse(&src("Visible To and String")), &cfg(60));
    assert_eq!(reeval(&bare), 0);
    assert_eq!(globals(&bare), globals(&on));
}

#[test]
fn a_refused_creation_over_the_text_limit_reevaluates_nothing() {
    let src = |n: u32| {
        format!(
            r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    For Global Variable(b, 0, {n}, 1);
        Create HUD Text(All Players(All Teams), Custom String("{{0}}", Global.a), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
    End;
}} }}
"#
        )
    };
    let one = run(&src(1), 10);
    let at_limit = run(&src(128), 10);
    let over = run(&src(140), 10);
    assert_eq!(reeval(&at_limit), 128 * reeval(&one));
    assert_eq!(reeval(&over), reeval(&at_limit));
}

#[test]
fn reevaluations_whose_count_varies_are_evaluated_every_tick() {
    // The list the text maps is as long as the condition says: the count
    // follows it (debug builds check every memoised count too).
    let src = format!(
        r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Create HUD Text(All Players(All Teams), Mapped Array(Array Slice(Array(1, 2, 3, 4), 0, If-Then-Else(Global.a > 10, 4, 0)), Current Array Element + Global.a), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
}} }}
rule("count") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.016, Ignore Condition); Global.a += 1; Loop; }} }}
"#
    );
    let o = run(&src, 40);
    // Cheap until a passes 10, dearer after: more than the cheap count
    // times the ticks, less than the dear one times them.
    let peak = o.cost.peak.get(Class::Reevaluation);
    assert!(reeval(&o) < peak * 39, "{} {}", reeval(&o), peak);
    assert!(reeval(&o) > 0);
}

#[test]
fn a_count_that_follows_variables_is_reused_until_one_is_written() {
    // The condition reads only `a`, written once: the count is reused
    // between writes, and redone after (debug builds check every reuse).
    // Writes to `b`, which the text does not read, change nothing.
    let src = |other: &str| {
        format!(
            r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Create HUD Text(All Players(All Teams), Mapped Array(Array Slice(Array(1, 2, 3, 4), 0, If-Then-Else(Global.a > 10, 4, 0)), Current Array Element + Global.a), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
    Wait(0.3, Ignore Condition);
    Global.a = 20;
}} }}
rule("other") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.016, Ignore Condition); {other} Loop; }} }}
"#
        )
    };
    let quiet = run(&src(""), 40);
    let busy = run(&src("Global.b += 1;"), 40);
    assert_eq!(reeval(&quiet), reeval(&busy));
    // Cheap before the write, dear after.
    let peak = quiet.cost.peak.get(Class::Reevaluation);
    assert!(reeval(&quiet) < peak * 39, "{} {}", reeval(&quiet), peak);
    assert!(reeval(&quiet) > 39);
}

#[test]
fn local_player_keeps_its_answer_in_an_entitys_reevaluations() {
    // The oracle answers Local Player anew each tick; a viewer's own does
    // not change, so the choice it makes, and the count, stay the same.
    let src = format!(
        r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Create HUD Text(All Players(All Teams), Custom String("{{0}}", Index Of Array Value(All Players(All Teams), Local Player)), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
}} }}
"#
    );
    let o = run(&src, 40);
    let peak = o.cost.peak.get(Class::Reevaluation);
    assert!(peak > 0);
    assert_eq!(reeval(&o), peak * 39);
}

/// The work of a text made at tick 0, its string `value`, while the players
/// at the start join.
fn joining_run(join: Join, value: &str) -> (u64, u64) {
    let src = format!(
        r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Create HUD Text(All Players(All Teams), {value}, Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
}} }}
"#
    );
    let mut c = cfg(60);
    c.schedule.join = join;
    let o = simulate(&parse(&src), &c);
    (reeval(&o), o.cost.peak.get(Class::Reevaluation))
}

#[test]
fn local_players_answer_is_not_reused_while_players_join() {
    // The oracle names one of the players seated, so its answer changes as
    // they join; a count reused past that fails debug builds' check, and is
    // the cheap one to the end in a release build.
    let text = "Mapped Array(Array Slice(Array(1, 2, 3, 4), 0, If-Then-Else(Local Player == Null, 0, 4)), Current Array Element + Global.a)";
    for join in [Join::NextTick, Join::After(3), Join::After(20)] {
        let (total, peak) = joining_run(join, text);
        // At its first re-evaluation the text is cheap or not yet; from the
        // tick everyone is seated it is dear.
        let dear = u64::from(60 - join.first_tick() - 1);
        assert!(total >= peak * dear, "{join:?}: {total} {peak}");
    }
}

/// The work of a text whose cost follows `cond`, made once the world is
/// complete, while `change` runs after it; bots can come and go, and every
/// player's `n` is 9 to begin with.
fn churn_run(before: &str, cond: &str, change: &str) -> u64 {
    let src = format!(
        r#"variables {{ global: 0: a 1: who player: 0: n }}
rule("nine") {{ event {{ Ongoing - Each Player; All; All; }} actions {{ Event Player.n = 9; }} }}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Wait(1.5, Ignore Condition);
    {before}
    Create HUD Text(All Players(All Teams), Mapped Array(Array Slice(Array(1, 2, 3, 4), 0, If-Then-Else({cond}, 4, 0)), Current Array Element + Global.a), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
    Wait(0.2, Ignore Condition);
    {change}
}} }}
"#
    );
    let mut c = cfg(400);
    c.bots = true;
    reeval(&simulate(&parse(&src), &c))
}

#[test]
fn a_reused_count_sees_players_and_bots_come_and_go() {
    // Debug builds check every reuse against evaluating anew; each change
    // makes a difference, so none of the checks is empty.
    let bot = |slot: u32| {
        format!(
            "Create Dummy Bot(Hero(Ana), Team 2, {slot}, Vector(0, 0, 0), Vector(0, 0, 1)); Wait(0.2, Ignore Condition);"
        )
    };
    let gone =
        |slot: u32| format!("Destroy Dummy Bot(Team 2, {slot}); Wait(0.2, Ignore Condition);");
    let churn: String = (0..3)
        .flat_map(|_| [3, 4, 5].map(|k| bot(k) + &gone(k)))
        .collect();
    let hold = bot(4) + "Global.who = Players In Slot(4, Team 2);";
    let twice = "Destroy Dummy Bot(Team 2, 4); Create Dummy Bot(Hero(Ana), Team 2, 4, Vector(0, 0, 0), Vector(0, 0, 1));";
    for (before, cond, change) in [
        // The viewer the oracle names is another once there are more players.
        ("", "Slot Of(Local Player) > 1", bot(4) + &bot(5)),
        ("", "Local Player.n > 3", churn),
        // A player held in a variable leaves: their variables are 0.
        (&hold, "Global.who.n > 3", gone(4)),
        (&hold, "Entity Exists(Global.who)", gone(4)),
        // And comes back within the tick: the same roster, other variables.
        (&hold, "Players In Slot(4, Team 2).n > 3", twice.to_string()),
        // The viewer's variable changes, by a group's write and a chase.
        (
            "",
            "Local Player.n > 3",
            "All Players(All Teams).n = 1;".into(),
        ),
        (
            "All Players(All Teams).n = 0;",
            "Local Player.n > 3",
            "Chase Player Variable At Rate(All Players(All Teams), n, 9, 20, None);".into(),
        ),
    ] {
        let (total, steady) = (
            churn_run(before, cond, &change),
            churn_run(before, cond, ""),
        );
        assert!(
            total > 0 && total != steady,
            "{cond}: {change}: {total} {steady}"
        );
    }
}

#[test]
fn a_reused_count_sees_a_player_used_as_a_point_move() {
    // `Distance Between(player, ..)` reads where the player stands: neither
    // a variable nor the roster changes when they are teleported. However
    // the player is named: by the oracle, by a variable, as an element.
    let origin = "Vector(0, 0, 0)";
    let near = "Teleport(All Players(All Teams), Vector(3, 0, 3)); Wait(0.5, Ignore Condition);";
    let far = "Teleport(All Players(All Teams), Vector(90, 0, 3)); Wait(0.5, Ignore Condition);";
    let who = "Players In Slot(0, Team 1)";
    let hold = format!("Global.who = {who};");
    let list = "Global.who = All Players(Team 1);";
    for (before, cond) in [
        ("", format!("Distance Between({who}, {origin}) < 30")),
        ("", format!("Distance Between(Local Player, {origin}) < 30")),
        (
            &*hold,
            format!("Distance Between(Global.who, {origin}) < 30"),
        ),
        (
            list,
            format!("Distance Between(Global.who[0], {origin}) < 30"),
        ),
        (list, format!("Distance Between(Global.who, {origin}) < 30")),
        ("", format!("Magnitude Of({who}) < 30")),
        ("", format!("X Component Of({who} + Vector(1, 0, 0)) < 30")),
        (
            "",
            format!("X Component Of(Vector Towards({who}, Vector(50, 0, 3))) > 0"),
        ),
        (
            "",
            format!(
                "Count Of(Filtered Array(All Players(Team 1), \
                 Distance Between(Current Array Element, {origin}) < 30)) > 0"
            ),
        ),
    ] {
        let before = format!("{before} {far}");
        let run = |change: &str| churn_run(&before, &cond, change);
        let (moved, stays) = (run(near), run(""));
        assert!(stays > 0 && moved > stays, "{cond}: {moved} {stays}");
        // Back again: the count falls back too.
        let back = run(&format!("{near} {far}"));
        assert!(
            stays < back && back < moved,
            "{cond}: {back} {moved} {stays}"
        );
    }
}

/// Runs, in the scripted world, a text whose cost follows the choice
/// `cond` makes about the roster, while `change` runs once at about tick
/// 20; returns the reevaluation work and its peak per tick.
fn roster_run(cond: &str, change: &str) -> (u64, u64) {
    let src = format!(
        r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Wait(0.1, Ignore Condition);
    Global.a = Players In Slot(0, Team 1);
    Create HUD Text(All Players(All Teams), Mapped Array(Array Slice(Array(1, 2, 3, 4), 0, If-Then-Else({cond}, 4, 0)), Current Array Element + Global.b), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
    Wait(0.3, Ignore Condition);
    {change}
}} }}
"#
    );
    let o = simulate(
        &parse(&src),
        &Config {
            scripted: true,
            ..cfg(60)
        },
    );
    (reeval(&o), o.cost.peak.get(Class::Reevaluation))
}

#[test]
fn a_roster_change_redoes_a_reused_reevaluation() {
    // Each change flips the condition: the count changes with it, and a
    // count reused past the change would fail debug builds' check.
    for (cond, change) in [
        // A bot joins (the world has four players).
        (
            "Number Of Players(All Teams) > 4",
            "Create Dummy Bot(Hero(Ana), Team 2, 5, Vector(0, 0, 0), Vector(0, 0, 1));",
        ),
        // A bot joins, then leaves.
        (
            "Number Of Players(All Teams) > 4",
            "Create Dummy Bot(Hero(Ana), Team 2, 5, Vector(0, 0, 0), Vector(0, 0, 1)); Wait(0.2, Ignore Condition); Destroy Dummy Bot(Team 2, 5);",
        ),
        (
            "Team Of(Global.a) == Team 1",
            "Move Player to Team(Global.a, Team 2, -1);",
        ),
        (
            "Hero Of(Global.a) == Hero(Reinhardt)",
            "Start Forcing Player To Be Hero(Global.a, Hero(Reinhardt));",
        ),
        ("Is Alive(Global.a)", "Kill(Global.a, Null);"),
    ] {
        let (total, peak) = roster_run(cond, change);
        let (steady, _) = roster_run(cond, "");
        assert_ne!(total, steady, "{cond}: the change made no difference");
        assert!(total < peak * 53 && total > 0, "{cond}: {total} {peak}");
    }
}

#[test]
fn being_on_the_objective_is_never_reused() {
    // Where players stand changes without a variable or the roster
    // changing: such a text is evaluated every tick (debug builds would
    // fail a reuse that missed a change).
    let (total, peak) = roster_run("Is On Objective(Global.a)", "");
    assert!(total > 0 && peak > 0);
}

#[test]
fn effects_beams_and_icons_stop_at_128() {
    // entities.ow N4 to N6 (2026-12-09): 128 of 200 exist, and `Last
    // Created Entity` changes once at the first refusal (to null here).
    let src = |n: u32, icon: &str| {
        format!(
            r#"variables {{ global: 0: a 1: b 2: c 3: d 4: e }}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Global.e = 0;
    For Global Variable(b, 0, {n}, 1);
        Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, None);
        If(Last Created Entity != Global.c);
            Global.e += 1;
        End;
        Global.c = Last Created Entity;
    End;
    {icon}
    Global.d = Entity Count;
}} }}
"#
        )
    };
    let few = run(&src(128, ""), 5);
    let many = run(&src(200, ""), 5);
    let shared = run(
        &src(
            128,
            "Create Icon(All Players(All Teams), Vector(0, 0, 0), Flag, None, Color(White), True);",
        ),
        5,
    );
    let global = |o: &Outcome, name: &str| {
        o.globals
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.to_string())
    };
    assert!(!relied(&few).contains(&"entity.cap".to_string()));
    assert!(relied(&many).contains(&"entity.cap".to_string()));
    assert_eq!(global(&few, "d").as_deref(), Some("128"));
    assert_eq!(global(&many, "d").as_deref(), Some("128"));
    assert_eq!(global(&many, "e").as_deref(), Some("129"));
    assert_eq!(global(&many, "c").as_deref(), Some("null"));
    // The 129th entity of another kind is refused too: the limit is shared.
    assert_eq!(global(&shared, "d").as_deref(), Some("128"));
    assert!(relied(&shared).contains(&"entity.cap".to_string()));
}

#[test]
fn unmodelled_ongoing_reevaluation_is_recorded() {
    let src = |option: &str| {
        format!(
            r#"{VARS}
rule("p") {{ event {{ Ongoing - Each Player; All; All; }} actions {{
    Start Damage Modification(All Players(All Teams), Event Player, 50, {option});
}} }}
"#
        )
    };
    let on = run(&src("Receivers Damagers and Damage Percent"), 5);
    let off = run(&src("None"), 5);
    assert!(relied(&on).contains(&"entity.ongoing-reevaluation".to_string()));
    assert!(!relied(&off).contains(&"entity.ongoing-reevaluation".to_string()));
    assert_eq!(reeval(&on), 0);
}

#[test]
fn a_chase_counts_its_reevaluations_apart_for_the_rule_that_started_it() {
    let src = |option: &str| {
        format!(
            r#"{VARS}
rule("idle") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.016, Ignore Condition); Global.c += 1; Loop; }} }}
rule("chase") {{ event {{ Ongoing - Global; }} actions {{
    Chase Global Variable At Rate(a, Global.b + 100, 10, {option});
}} }}
"#
        )
    };
    let on = run(&src("Destination and Rate"), 60);
    let off = run(&src("None"), 60);
    // Both evaluate the destination and rate once when the chase starts,
    // as the action's values; only the re-evaluating chase goes on.
    assert_eq!(on.cost.values, off.cost.values);
    assert_eq!(reeval(&off), 0);
    let per_tick = on.cost.peak.get(Class::Reevaluation);
    assert!(per_tick > 0);
    assert_eq!(on.rules[1].work.get(Class::Reevaluation), reeval(&on));
    assert_eq!(on.rules[0].work.get(Class::Reevaluation), 0);
    // The destination does not move: both reach the same value.
    assert_eq!(globals(&on), globals(&off));
    // The chase's schedule is assumed; one that does not re-evaluate has
    // none to assume.
    assert!(relied(&on).contains(&"chase.reevaluation".to_string()));
    assert!(!relied(&off).contains(&"chase.reevaluation".to_string()));
}

#[test]
fn an_entity_made_by_a_leaving_players_rule_goes_with_them() {
    // A bot's own rule makes a text; the bot leaves; the text goes with
    // it and stops re-evaluating (entities.ow N3, 2026-12-09). A text made
    // by a global rule stays (L6).
    let src = |leave: &str| {
        format!(
            r#"{VARS}
rule("bot") {{ event {{ Ongoing - Global; }} actions {{
    Create Dummy Bot(Hero(Ana), Team 2, 5, Vector(0, 0, 0), Vector(0, 0, 1));
    Wait(0.3, Ignore Condition);
    {leave}
}} }}
rule("text") {{ event {{ Ongoing - Each Player; All; All; }} conditions {{ Is Dummy Bot(Event Player) == True; }} actions {{
    Create HUD Text(All Players(All Teams), Custom String("{{0}}", Global.a), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
}} }}
rule("count") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.016, Ignore Condition); Global.a += 1; Global.b = Text Count; Loop; }} }}
"#
        )
    };
    let config = Config {
        scripted: true,
        ..cfg(60)
    };
    let stays = simulate(&parse(&src("")), &config);
    let left = simulate(&parse(&src("Destroy Dummy Bot(Team 2, 5);")), &config);
    assert!(reeval(&stays) > 0);
    assert!(reeval(&left) < reeval(&stays));
    let texts = |o: &Outcome| {
        o.globals
            .iter()
            .find(|(n, _)| n == "b")
            .map(|(_, v)| v.to_string())
    };
    assert_eq!(texts(&stays).as_deref(), Some("1"));
    assert_eq!(texts(&left).as_deref(), Some("0"));
    assert!(relied(&left).contains(&"entity.after-leave".to_string()));
    assert!(!relied(&stays).contains(&"entity.after-leave".to_string()));
}

#[test]
fn a_search_in_a_reevaluated_argument_counts_its_elements_every_tick() {
    // Array Contains stops at a match: its elements depend on the data,
    // so this entity is evaluated every tick, not reused.
    let src = format!(
        r#"{VARS}
rule("make") {{ event {{ Ongoing - Global; }} actions {{
    Global.c = Array(1, 2, 3, 4);
    Create HUD Text(All Players(All Teams), Custom String("{{0}}", Array Contains(Global.c, 4)), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
}} }}
"#
    );
    let o = run(&src, 11);
    // 4 elements when made, and in each of the 10 ticks after.
    assert_eq!(o.rules[0].work.get(Class::ArrayElement), 4 * 11);
}

#[test]
fn an_entity_keeps_the_event_values_of_the_run_that_made_it() {
    // A text a bot's damage made re-evaluates with that event's values:
    // its Event Damage stays the damage on later ticks (entities.ow N2,
    // 2026-12-11: "made for Ana, damage 30" until the bot left, not 0).
    // What a re-evaluation shows is not kept, so this reads it through the
    // work: the list it maps is long exactly when the damage is still
    // there. (A damage with no source fires no
    // event, check A1: the world's first player deals it.)
    let src = |cond: &str| {
        format!(
            r#"{VARS}
rule("bot") {{ event {{ Ongoing - Global; }} actions {{
    Create Dummy Bot(Hero(Ana), Team 2, 5, Vector(0, 0, 0), Vector(0, 0, 1));
    Wait(0.1, Ignore Condition);
    Damage(Players In Slot(5, Team 2), Players In Slot(0, Team 1), 30);
}} }}
rule("text") {{ event {{ Player Took Damage; All; All; }} actions {{
    Create HUD Text(All Players(All Teams), Custom String("{{0}}", Mapped Array(Array Slice(Array(1, 2, 3, 4), 0, If-Then-Else({cond}, 4, 0)), Current Array Element + Global.a)), Null, Null, Left, 0, Color(White), Color(White), Color(White), String, Default Visibility);
}} }}
"#
        )
    };
    let config = Config {
        scripted: true,
        ..cfg(40)
    };
    let work = |cond: &str| reeval(&simulate(&parse(&src(cond)), &config));
    // Controls of the same size: Global.d is 0 throughout.
    let kept = work("Event Damage == 30");
    assert!(kept > 0);
    assert_eq!(kept, work("Global.d == 0"));
    assert_eq!(work("Event Damage == 0"), work("Global.d == 1"));
    assert!(work("Global.d == 1") < kept);
}
