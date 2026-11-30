//! The v0.9 server-stability lints: the `Start Rule` restart crash
//! (W0612), costly values in conditions (W0615), texts and effects remade
//! every few ticks (W0616) and heavy ticks in simulated games (W0654).
//! Each with the programs it must stay quiet on.

use overrust_compiler::analysis::Level;
use overrust_compiler::{Options, compile_program, compile_str};

/// (code, confidence, the source the finding points at).
fn findings_at(src: &str, opts: Options) -> Vec<(&'static str, &'static str, String)> {
    let (c, sm) = compile_str("t.ovr", src, opts);
    assert!(c.output.is_some(), "{:#?}", c.diags);
    c.diags
        .list
        .iter()
        .filter_map(|d| {
            d.confidence
                .map(|k| (d.code, k, sm.snippet(d.span).to_string()))
        })
        .collect()
}

fn all(src: &str) -> Vec<(&'static str, &'static str, String)> {
    let opts = Options {
        analysis: Level::All,
        ..Options::default()
    };
    findings_at(src, opts)
}

/// The confidences of `code` at every level.
fn of(src: &str, code: &str) -> Vec<&'static str> {
    all(src)
        .into_iter()
        .filter(|f| f.0 == code)
        .map(|f| f.1)
        .collect()
}

/// The confidences `compile` and `check` report by default.
fn default_of(src: &str, code: &str) -> Vec<&'static str> {
    findings_at(src, Options::default())
        .into_iter()
        .filter(|f| f.0 == code)
        .map(|f| f.1)
        .collect()
}

fn workshop(text: &str) -> Vec<(&'static str, Option<&'static str>)> {
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let c = compile_program(
        p,
        Options {
            analysis: Level::All,
            ..Options::default()
        },
    );
    c.diags
        .list
        .iter()
        .filter(|d| d.confidence.is_some())
        .map(|d| (d.code, d.confidence))
        .collect()
}

const G: &str = "global x: Number = 0;\nglobal flag: Bool = false;\n\
    #[subroutine] fn timer() { wait(1); x += 1; }\n\
    #[subroutine] fn bump() { x += 1; }\n";

fn prog(body: &str) -> String {
    format!("{G}{body}")
}

// ------------------------------------------------------------------ W0612

#[test]
fn a_restart_on_every_pass_of_an_endless_loop_is_proven() {
    let p = prog(
        "rule \"r\" { loop { start_rule(timer, StartRuleBehavior::RestartRule); wait(0.1); } }",
    );
    let f = all(&p);
    let hit = f.iter().find(|f| f.0 == "W0612").expect("W0612");
    assert_eq!(hit.1, "proven", "{f:?}");
    // It points at the user's statement.
    assert!(hit.2.starts_with("start_rule(timer"), "{:?}", hit.2);
    // The default behaviour of `start_rule` is to restart.
    let default = prog("rule \"r\" { loop { start_rule(timer); wait(0.1); } }");
    assert_eq!(default_of(&default, "W0612"), ["proven"]);
}

#[test]
fn a_restart_in_a_loop_that_may_end_is_possible() {
    let p = prog(
        "rule \"r\" { while flag { start_rule(timer); wait(0.05); } }\nrule \"s\" on died(team: All, player: All) { flag = !flag; }",
    );
    assert_eq!(default_of(&p, "W0612"), ["possible"]);
    // On some passes only, in a loop that never ends.
    let some = prog(
        "rule \"r\" { loop { if x > 3 { start_rule(timer); } wait(0.1); } }\nrule \"s\" on died(team: All, player: All) { x += 1; }",
    );
    assert_eq!(of(&some, "W0612"), ["possible"]);
}

#[test]
fn a_retry_loop_depends_on_what_ends_it() {
    // It sets what its condition tests: it goes round until that holds.
    let ends = prog(
        "rule \"r\" on each_player(team: All, player: All) when x == 0 { start_rule(timer); x = 1; wait(0.016); loop_if_condition_is_true(); }",
    );
    assert_eq!(of(&ends, "W0612"), ["heuristic"]);
    // It goes round for as long as the world says: every 0.05 s meanwhile.
    let world = prog(
        "rule \"r\" on each_player(team: All, player: All) when is_alive(event_player()) == false { start_rule(timer); wait(0.05); loop_if_condition_is_true(); }",
    );
    assert_eq!(of(&world, "W0612"), ["possible"]);
}

#[test]
fn a_restart_each_time_a_rule_runs_is_only_a_heuristic() {
    let p = prog("rule \"r\" on died(team: All, player: All) { start_rule(timer); }");
    assert_eq!(of(&p, "W0612"), ["heuristic"]);
    assert!(default_of(&p, "W0612").is_empty());
    // A loop that starts it only until a flag it sets says it runs.
    let guarded =
        prog("rule \"r\" { loop { if !flag { start_rule(timer); flag = true; } wait(0.1); } }");
    assert_eq!(of(&guarded, "W0612"), ["heuristic"]);
}

#[test]
fn restarts_that_cannot_crash_are_quiet() {
    // The subroutine never waits.
    let no_wait = prog("rule \"r\" { loop { start_rule(bump); wait(0.1); } }");
    assert!(of(&no_wait, "W0612").is_empty());
    // `Do Nothing` leaves a running instance alone.
    let nothing =
        prog("rule \"r\" { loop { start_rule(timer, StartRuleBehavior::DoNothing); wait(0.1); } }");
    assert!(of(&nothing, "W0612").is_empty());
    // Started once, at the start.
    let once = prog("rule \"r\" { start_rule(timer); }");
    assert!(of(&once, "W0612").is_empty());
}

#[test]
fn a_restart_loop_is_found_in_workshop_text() {
    let text = "variables { global: 0: x }\nsubroutines { 0: timer }\n\
        rule(\"t\") { event { Subroutine; timer; } actions { Wait(1, Ignore Condition); Global.x += 1; } }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Start Rule(timer, Restart Rule); Wait(0.1, Ignore Condition); Loop; } }\n";
    assert!(
        workshop(text).contains(&("W0612", Some("proven"))),
        "{:?}",
        workshop(text)
    );
}

#[test]
fn allow_silences_the_restart_crash() {
    let p = prog("#[allow(W0612)]\nrule \"r\" { loop { start_rule(timer); wait(0.1); } }");
    assert!(of(&p, "W0612").is_empty());
}

// ------------------------------------------------------------------ W0615

const RAY: &str = "ray_cast_hit_position(eye_position(event_player()), eye_position(event_player()) + facing_direction_of(event_player()) * 10, all_players(), event_player(), true)";

#[test]
fn a_ray_cast_in_an_ongoing_condition_is_possible() {
    let p = prog(&format!(
        "rule \"r\" on ongoing_each_player(team: All, player: All) when distance_between(eye_position(event_player()), {RAY}) < 2 {{ x += 1; }}"
    ));
    let f = all(&p);
    let hit = f.iter().find(|f| f.0 == "W0615").expect("W0615");
    assert_eq!(hit.1, "possible", "{f:?}");
    // Conditions carry no place of their own: it points at the rule.
    assert!(hit.2.starts_with("rule \"r\""), "{:?}", hit.2);
    assert_eq!(default_of(&p, "W0615"), ["possible"]);
    let walk = prog(
        "rule \"r\" on ongoing_each_player(team: All, player: All) when distance_between(nearest_walkable_position(position_of(event_player())), position_of(event_player())) > 1 { x += 1; }",
    );
    assert_eq!(of(&walk, "W0615"), ["possible"]);
    let global = prog(
        "rule \"r\" when ray_cast_hit_player(vector(0, 0, 0), position_of(host_player()), all_players(), null, true) != null { x += 1; }",
    );
    assert_eq!(of(&global, "W0615"), ["possible"]);
}

#[test]
fn ray_casts_the_game_does_not_keep_evaluating_are_quiet() {
    // In the actions, not a condition.
    let action = prog(&format!(
        "rule \"r\" on ongoing_each_player(team: All, player: All) {{ loop {{ x = distance_between(eye_position(event_player()), {RAY}); wait(0.1); }} }}"
    ));
    assert!(of(&action, "W0615").is_empty());
    // An event rule checks its conditions when its event comes.
    let event = prog(&format!(
        "rule \"r\" on died(team: All, player: All) when distance_between(eye_position(event_player()), {RAY}) < 2 {{ x += 1; }}"
    ));
    assert!(of(&event, "W0615").is_empty());
    // Other values of the world in a condition are not ray casts.
    let plain = prog(
        "rule \"r\" on ongoing_each_player(team: All, player: All) when distance_between(position_of(event_player()), vector(0, 0, 0)) < 2 { x += 1; }",
    );
    assert!(of(&plain, "W0615").is_empty());
}

#[test]
fn a_ray_cast_between_fixed_points_is_only_a_heuristic() {
    let p = prog(
        "global a: Vector = vector(0, 0, 0);\nrule \"r\" when ray_cast_hit_position(a, vector(0, 10, 0), null, null, false) != a { x += 1; }",
    );
    assert_eq!(of(&p, "W0615"), ["heuristic"]);
    assert!(default_of(&p, "W0615").is_empty());
}

#[test]
fn a_ray_cast_condition_is_found_in_workshop_text() {
    let text = "variables { global: 0: x }\n\
        rule(\"r\") { event { Ongoing - Each Player; All; All; } conditions { Distance Between(Eye Position(Event Player), Ray Cast Hit Position(Eye Position(Event Player), Eye Position(Event Player) + Facing Direction Of(Event Player) * 10, All Players(All Teams), Event Player, True)) < 2; } actions { Global.x += 1; } }\n";
    assert!(
        workshop(text).contains(&("W0615", Some("possible"))),
        "{:?}",
        workshop(text)
    );
}

// ------------------------------------------------------------------ W0616

const HUD: &str =
    "global h: TextId = null;\nglobal g: TextId = null;\nglobal fx: EntityId = null;\n";

fn hud(body: &str) -> String {
    format!("{G}{HUD}{body}")
}

#[test]
fn a_text_remade_every_pass_of_an_endless_loop_is_proven() {
    let p = hud(
        "rule \"r\" { loop { destroy_hud_text(h); create_hud_text(all_players(), \"hi\"); h = last_text_id(); wait(0.1); } }",
    );
    let f = all(&p);
    let hit = f.iter().find(|f| f.0 == "W0616").expect("W0616");
    assert_eq!(hit.1, "proven", "{f:?}");
    assert!(hit.2.starts_with("create_hud_text("), "{:?}", hit.2);
    // Destroy all, then create.
    let every = hud(
        "rule \"r\" { loop { destroy_all_effects(); create_effect(all_players(), Effect::Sphere, Color::Red, vector(0, 0, 0), 1); wait(0.25); } }",
    );
    assert_eq!(of(&every, "W0616"), ["proven"]);
    // Created, then destroyed through `last_text_id()` at the end of a pass:
    // the next pass makes it again at once.
    let last = hud(
        "rule \"r\" { loop { create_in_world_text(all_players(), \"hi\", vector(0, 0, 0)); wait(0.5); destroy_in_world_text(last_text_id()); } }",
    );
    assert_eq!(of(&last, "W0616"), ["proven"]);
}

#[test]
fn a_text_remade_on_some_passes_is_possible() {
    let p = hud(
        "rule \"r\" { loop { if x > 2 { destroy_hud_text(h); create_hud_text(all_players(), \"hi\"); h = last_text_id(); } wait(0.1); } }\nrule \"s\" on died(team: All, player: All) { x += 1; }",
    );
    assert_eq!(default_of(&p, "W0616"), ["possible"]);
}

#[test]
fn remakes_that_are_slow_or_may_stop_are_heuristics() {
    // Every 2 s: not often enough to report by default.
    let slow = hud(
        "rule \"r\" { loop { destroy_hud_text(h); create_hud_text(all_players(), \"hi\"); h = last_text_id(); wait(2); } }",
    );
    assert_eq!(of(&slow, "W0616"), ["heuristic"]);
    assert!(default_of(&slow, "W0616").is_empty());
    // A retry loop that runs while a condition holds.
    let retry = hud(
        "rule \"r\" on ongoing_each_player(team: All, player: All) when is_alive(event_player()) == false { destroy_effect(fx); create_effect(all_players(), Effect::Sphere, Color::Red, event_player(), 1); fx = last_created_entity(); wait(0.5); loop_if_condition_is_true(); }",
    );
    assert_eq!(of(&retry, "W0616"), ["heuristic"]);
    // A wait of unknown length between them.
    let unknown = hud(
        "rule \"r\" { loop { destroy_hud_text(h); create_hud_text(all_players(), \"hi\"); h = last_text_id(); wait(x); } }",
    );
    assert!(default_of(&unknown, "W0616").is_empty());
}

#[test]
fn creates_and_destroys_that_are_not_a_remake_are_quiet() {
    // A destroy of another kind of entity.
    let kinds = hud(
        "rule \"r\" { loop { destroy_hud_text(h); create_effect(all_players(), Effect::Sphere, Color::Red, vector(0, 0, 0), 1); fx = last_created_entity(); wait(0.1); } }",
    );
    assert!(of(&kinds, "W0616").is_empty());
    // A destroy of another text: the one kept in `g`, not the one made.
    let other = hud(
        "rule \"s\" { create_hud_text(all_players(), \"g\"); g = last_text_id(); }\nrule \"r\" { loop { destroy_hud_text(g); create_hud_text(all_players(), \"hi\"); h = last_text_id(); wait(0.1); } }",
    );
    assert!(of(&other, "W0616").is_empty());
    // A create with no destroy (W0605's business, not a remake).
    let leak = hud("rule \"r\" { loop { create_hud_text(all_players(), \"hi\"); wait(0.1); } }");
    assert!(of(&leak, "W0616").is_empty());
    // Gone for half a second, then back: a blink, not a remake.
    let blink = hud(
        "rule \"r\" { loop { destroy_hud_text(h); wait(0.5); create_hud_text(all_players(), \"hi\"); h = last_text_id(); wait(0.5); } }",
    );
    assert!(of(&blink, "W0616").is_empty());
    // Not in a loop: each event replaces the text once.
    let event = hud(
        "rule \"r\" on died(team: All, player: All) { destroy_hud_text(h); create_hud_text(all_players(), \"hi\"); h = last_text_id(); }",
    );
    assert!(of(&event, "W0616").is_empty());
}

#[test]
fn a_remake_loop_is_found_in_workshop_text() {
    let text = "variables { global: 0: h }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Destroy HUD Text(Global.h); Create HUD Text(All Players(All Teams), Custom String(\"hi\"), Null, Null, Left, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility); Global.h = Last Text ID; Wait(0.1, Ignore Condition); Loop; } }\n";
    assert!(
        workshop(text).contains(&("W0616", Some("proven"))),
        "{:?}",
        workshop(text)
    );
}

// ------------------------------------------------------------------ W0654

fn simulated(src: &str) -> Vec<(&'static str, String)> {
    let opts = Options {
        simulate: Some(overrust_workshop::analysis::Simulate {
            ticks: 250,
            scenarios: overrust_workshop::sim::scenario::ScenarioSet::parse("skirmish").unwrap(),
        }),
        ..Options::default()
    };
    findings_at(src, opts)
        .into_iter()
        .filter(|f| f.1 == "simulated")
        .map(|f| (f.0, f.2))
        .collect()
}

#[test]
fn more_than_twenty_heavy_actions_in_one_tick_of_one_rule() {
    let p = prog("rule \"r\" { for i in 0..30 { create_hud_text(all_players(), \"hi\"); } }");
    let f = simulated(&p);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].0, "W0654");
    assert!(f[0].1.starts_with("create_hud_text("), "{:?}", f[0].1);
    // Destroys count too, and so do subroutines the rule calls.
    let mixed = prog(
        "global ids: Array<EntityId> = [];\n#[subroutine] fn make() { for i in 0..12 { create_effect(all_players(), Effect::Sphere, Color::Red, vector(0, 0, 0), 1); ids.push(last_created_entity()); } }\n\
         rule \"r\" { make(); destroy_all_effects(); make(); }",
    );
    assert!(
        simulated(&mixed).iter().any(|f| f.0 == "W0654"),
        "{:?}",
        simulated(&mixed)
    );
}

#[test]
fn heavy_actions_spread_or_shared_out_are_quiet() {
    // A wait in the loop spreads them over ticks.
    let spread = prog(
        "rule \"r\" { for i in 0..30 { create_hud_text(all_players(), \"hi\"); wait(0.016); } }",
    );
    assert!(!simulated(&spread).iter().any(|f| f.0 == "W0654"));
    // Twenty is the limit, not over it.
    let twenty = prog("rule \"r\" { for i in 0..20 { create_hud_text(all_players(), \"hi\"); } }");
    assert!(!simulated(&twenty).iter().any(|f| f.0 == "W0654"));
    // Five per player: sixty in the tick, but each rule instance does five.
    let each = prog(
        "rule \"r\" on each_player(team: All, player: All) { for i in 0..5 { create_effect(all_players(), Effect::Sphere, Color::Red, event_player(), 1); } }",
    );
    assert!(!simulated(&each).iter().any(|f| f.0 == "W0654"));
    // Actions that are not heavy.
    let light =
        prog("rule \"r\" { for i in 0..40 { small_message(all_players(), \"hi\"); x += 1; } }");
    assert!(!simulated(&light).iter().any(|f| f.0 == "W0654"));
}

#[test]
fn a_tick_that_never_ends_is_w0650_not_w0654() {
    let spin = prog("rule \"r\" { loop { destroy_all_hud_text(); } }");
    let f = simulated(&spin);
    assert!(f.iter().any(|f| f.0 == "W0650"), "{f:?}");
    assert!(!f.iter().any(|f| f.0 == "W0654"), "{f:?}");
}

/// A loop of many creates and many destroys a second apart: no churn,
/// and the analysis stays fast (it was cubic in the pairs: 300 pairs
/// took half a minute).
#[test]
fn many_creates_and_destroys_are_analysed_quickly() {
    let n = 300;
    let mut acts = String::new();
    for _ in 0..n {
        acts.push_str("Create HUD Text(All Players(All Teams), Custom String(\"a\"), Null, Null, Left, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility); Global.h = Last Text ID; ");
    }
    acts.push_str("Wait(1, Ignore Condition); ");
    for _ in 0..n {
        acts.push_str("Destroy HUD Text(Global.h); ");
    }
    acts.push_str("Wait(1, Ignore Condition); Loop;");
    let text = format!(
        "variables {{ global: 0: h }}
rule(\"churn\") {{ event {{ Ongoing - Global; }} actions {{ {acts} }} }}
"
    );
    let t = std::time::Instant::now();
    let found = workshop(&text);
    assert!(!found.iter().any(|f| f.0 == "W0616"), "{found:?}");
    // Generous: a regression to the cubic search takes tens of seconds.
    assert!(t.elapsed().as_secs() < 20, "took {:?}", t.elapsed());
}
