use super::*;
use overrust_compiler::compile_str;
use overrust_compiler::goal::Goal;

const RUN: RunOptions = RunOptions {
    filter: None,
    exact: false,
    seconds: 10.0,
    seed: None,
    ignored: false,
    strict: false,
};

fn results(src: &str, o: RunOptions) -> (String, String, bool) {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    assert!(c.output.is_some(), "{:?}", c.diags.list);
    let ran = run_all(&c, &o, Options::default(), &|opts| {
        Ok(compile_str("t.ovr", src, opts))
    });
    (
        human(&ran, c.tests.len(), o.strict),
        json_lines(&ran, c.tests.len()),
        all_passed(&ran),
    )
}

fn report(src: &str, filter: Option<&str>) -> (String, bool) {
    let (h, _, ok) = results(src, RunOptions { filter, ..RUN });
    (h, ok)
}

/// Asserts that every test of `src` passes.
fn passes(src: &str) {
    let (r, ok) = report(src, None);
    assert!(ok, "{r}");
}

const GAME: &str = "global score: Number = 0;\n\
    fn add(n: Number) { score += n; }\n\
    rule \"doubles\" when score == 3 { score = 6; }\n\
    #[test]\nfn adds() {\n    add(3);\n    wait(0.1);\n    assert_eq(score, 6);\n}\n\
    #[test]\nfn wrong() {\n    add(1);\n    assert(score == 2, \"one is not two\");\n    add(5);\n}\n\
    #[test]\nfn hangs() {\n    wait_until(score > 100, 99999);\n}\n";

#[test]
fn passes_fails_and_names_the_failing_line() {
    let (r, ok) = report(GAME, None);
    assert!(!ok, "{r}");
    assert!(r.starts_with("running 3 tests\n"), "{r}");
    assert!(r.contains("test adds ... ok (1.15 s)"), "{r}");
    assert!(
        r.contains("test wrong ... FAILED\n    t.ovr:13: one is not two\n"),
        "{r}"
    );
    assert!(
        r.contains("test hangs ... FAILED\n    did not end within 10 s"),
        "{r}"
    );
    assert!(r.contains("test result: FAILED. 1 passed; 2 failed"), "{r}");
}

#[test]
fn a_failure_shows_the_last_actions_on_the_game() {
    let src = "#[test]\nfn t() {\n    small_message(all_players(), \"hello\");\n    wait(0.5);\n    assert(false, \"no\");\n}\n";
    let (r, _) = report(src, None);
    assert!(r.contains("last actions on the game:"), "{r}");
    // The test starts once its four players have joined (the host 0.96 s
    // in, the others one tick apart), and one tick after.
    assert!(r.contains("1.02 s  Small Message("), "{r}");
    assert!(r.contains("[t.ovr:3]"), "{r}");
    // The test's own Inspector logs are not listed.
    assert!(!r.contains("Log To Inspector"), "{r}");
}

#[test]
fn assert_eq_shows_both_values() {
    let src = "global x: Number = 4;\n#[test]\nfn t() {\n    assert_eq(x + 1, 6);\n}\n";
    let (r, _) = report(src, None);
    assert!(r.contains("t.ovr:4: x + 1 == 6 (5 != 6)"), "{r}");
    // A comma inside an argument is not the one between them.
    let src = "global x: Number = 4;\n#[test]\nfn t() {\n    assert_eq(max(x, 1), 6);\n}\n";
    let (r, _) = report(src, None);
    assert!(r.contains("t.ovr:4: max(x, 1) == 6 (4 != 6)"), "{r}");
}

#[test]
fn a_filter_picks_tests_by_name() {
    let (r, ok) = report(GAME, Some("add"));
    assert!(ok, "{r}");
    assert!(r.contains("1 passed; 0 failed; 2 filtered out"), "{r}");
}

#[test]
fn an_exact_filter_picks_one_name_only() {
    let src = "#[test]
fn add() {}
#[test]
fn add_more() {
    assert(false);
}
";
    // A substring filter runs both: `add` is part of `add_more`.
    let (r, ok) = report(src, Some("add"));
    assert!(!ok && r.contains("1 passed; 1 failed"), "{r}");
    let exact = |f| {
        results(
            src,
            RunOptions {
                filter: Some(f),
                exact: true,
                ..RUN
            },
        )
    };
    let (r, json, ok) = exact("add");
    assert!(ok, "{r}");
    assert!(r.contains("1 passed; 0 failed; 1 filtered out"), "{r}");
    assert!(
        json.contains("\"name\":\"add\"") && !json.contains("add_more"),
        "{json}"
    );
    let (r, _, ok) = exact("add_more");
    assert!(
        !ok && r.contains("0 passed; 1 failed; 1 filtered out"),
        "{r}"
    );
    // A part of a name matches nothing.
    let (r, _, _) = exact("ad");
    assert!(r.contains("0 passed; 0 failed; 2 filtered out"), "{r}");
}

#[test]
fn ignored_tests_run_only_when_asked() {
    let src = "#[test]\n#[ignore]\nfn slow() {\n    assert(false);\n}\n#[test]\nfn quick() {}\n";
    let (r, ok) = report(src, None);
    assert!(ok, "{r}");
    assert!(r.contains("test slow ... ignored"), "{r}");
    assert!(r.contains("1 passed; 0 failed; 1 ignored"), "{r}");
    // By its exact name, or with `--ignored`, it runs.
    let (r, ok) = report(src, Some("slow"));
    assert!(!ok && r.contains("test slow ... FAILED"), "{r}");
    let (r, _, ok) = results(
        src,
        RunOptions {
            ignored: true,
            ..RUN
        },
    );
    assert!(!ok && r.contains("test slow ... FAILED"), "{r}");
}

#[test]
fn a_test_returning_early_passes() {
    passes(
        "global x: Number = 1;\n#[test]\nfn t() {\n    if x == 1 {\n        return;\n    }\n    assert(false);\n}\n",
    );
}

// ------------------------------------------------------------ the world

#[test]
fn damage_fires_both_events_with_their_values() {
    passes(
        "global took: Number = 0;\nglobal dealt: Number = 0;\nglobal ok: Number = 0;\n\
         rule \"took\" on took_damage { took = event_damage(); if attacker() == players_in_slot(0, Team::Team2) && victim() == event_player() { ok += 1; } }\n\
         rule \"dealt\" on dealt_damage { dealt = event_damage(); if victim() == players_in_slot(0, Team::Team1) && attacker() == event_player() { ok += 1; } }\n\
         #[test]\nfn hit() {\n    damage(players_in_slot(0, Team::Team1), players_in_slot(0, Team::Team2), 30);\n    wait(0.1);\n    assert_eq(took, 30);\n    assert_eq(dealt, 30);\n    assert_eq(ok, 2);\n    assert_eq(health(players_in_slot(0, Team::Team1)), max_health(players_in_slot(0, Team::Team1)) - 30);\n}\n",
    );
}

#[test]
fn damage_past_zero_counts_what_was_left_and_kills() {
    passes(
        "global took: Number = 0;\nglobal died_by = null;\nglobal blows: Number = 0;\nglobal elims: Number = 0;\n\
         rule \"took\" on took_damage { took = event_damage(); }\n\
         rule \"died\" on died { died_by = attacker(); }\n\
         rule \"blow\" on final_blow { blows += 1; }\n\
         rule \"elim\" on elimination { elims += 1; }\n\
         #[test]\nfn overkill() {\n    let a = players_in_slot(0, Team::Team2);\n    let left = health(players_in_slot(0, Team::Team1));\n    damage(players_in_slot(0, Team::Team1), a, 900);\n    wait(0.1);\n    assert_eq(took, left);\n    assert(died_by == a);\n    assert_eq(blows, 1);\n    assert_eq(elims, 1);\n    assert(is_dead(players_in_slot(0, Team::Team1)));\n}\n",
    );
}

#[test]
fn damage_and_healing_without_a_source_fire_no_event() {
    // As in the game (verify.ovr, 2026-11-28): health changes, no event.
    passes(
        "global n: Number = 0;\n\
         rule \"took\" on took_damage { n += 1; }\n\
         rule \"got\" on received_healing { n += 1; }\n\
         #[test]\nfn sourceless() {\n    let p = players_in_slot(0, Team::Team1);\n    damage(p, null, 50);\n    heal(p, null, 20);\n    wait(0.1);\n    assert_eq(n, 0);\n    assert_eq(health(p), max_health(p) - 30);\n}\n",
    );
}

#[test]
fn kill_without_a_killer_credits_nobody() {
    passes(
        "global deaths: Number = 0;\nglobal blows: Number = 0;\nglobal by = null;\n\
         rule \"died\" on died { deaths += 1; by = attacker(); }\n\
         rule \"blow\" on final_blow { blows += 1; }\n\
         #[test]\nfn falls() {\n    kill(all_players());\n    wait(0.1);\n    assert_eq(deaths, 4);\n    assert(by != null, \"the game gives an attacker\");\n    assert_eq(blows, 0);\n    assert_eq(number_of_dead_players(), 4);\n}\n",
    );
}

#[test]
fn healing_fires_events_only_when_it_heals() {
    passes(
        "global got: Number = 0;\nglobal n: Number = 0;\nglobal healer_ok: Number = 0;\n\
         rule \"got\" on received_healing { got = event_healing(); n += 1; if healer() == players_in_slot(1, Team::Team1) { healer_ok = 1; } }\n\
         #[test]\nfn heals() {\n    let p = players_in_slot(0, Team::Team1);\n    heal(p, null, 50);\n    wait(0.1);\n    assert_eq(n, 0, \"full health: nothing healed\");\n    damage(p, null, 80);\n    heal(p, players_in_slot(1, Team::Team1), 50);\n    wait(0.1);\n    assert_eq(got, 50);\n    assert_eq(healer_ok, 1);\n    assert_eq(health(p), max_health(p) - 30);\n}\n",
    );
}

#[test]
fn every_player_joins_and_bots_join_and_leave() {
    passes(
        "global joined: Number = 0;\nglobal left: Number = 0;\nglobal bot_joined: Number = 0;\n\
         rule \"join\" on joined { joined += 1; if is_dummy_bot(event_player()) { bot_joined += 1; } }\n\
         rule \"leave\" on left { left += 1; }\n\
         #[test(players: 2)]\nfn bots() {\n    wait(0.1);\n    assert_eq(joined, 2);\n    create_dummy_bot(Hero::Reinhardt, Team::Team2, 3, vector(0, 0, 0), vector(0, 0, 1));\n    wait(0.1);\n    assert_eq(bot_joined, 1);\n    assert_eq(number_of_players(), 3);\n    assert(hero_of(players_in_slot(3, Team::Team2)) == Hero::Reinhardt);\n    destroy_dummy_bot(Team::Team2, 3);\n    wait(0.1);\n    assert_eq(left, 1);\n    assert_eq(number_of_players(), 2);\n}\n",
    );
}

#[test]
fn a_bot_runs_the_rules_of_each_player() {
    passes(
        "global ran: Number = 0;\n\
         rule \"each\" on each_player when is_dummy_bot(event_player()) { ran += 1; }\n\
         #[test]\nfn bot_rules() {\n    create_dummy_bot(Hero::Ana, Team::Team1, -1, vector(0, 0, 0), vector(0, 0, 1));\n    wait(0.1);\n    assert_eq(ran, 1);\n}\n",
    );
}

#[test]
fn buttons_are_what_actions_press_and_hold() {
    passes(
        "global presses: Number = 0;\n\
         rule \"interact\" on each_player when is_button_held(event_player(), Button::Interact) { presses += 1; }\n\
         #[test]\nfn press() {\n    let p = players_in_slot(0, Team::Team1);\n    assert(!is_button_held(p, Button::Interact));\n    press_button(p, Button::Interact);\n    wait(0.1);\n    assert_eq(presses, 0, \"a press is not a hold\");\n    assert(!is_button_held(p, Button::Interact));\n    start_holding_button(p, Button::Jump);\n    wait(0.5);\n    assert(is_button_held(p, Button::Jump));\n    stop_holding_button(p, Button::Jump);\n    assert(!is_button_held(p, Button::Jump));\n}\n",
    );
}

#[test]
fn heroes_and_scores_are_what_actions_set() {
    passes(
        "#[test]\nfn set() {\n    let p = players_in_slot(0, Team::Team2);\n    start_forcing_player_to_be_hero(p, Hero::Mercy);\n    assert(hero_of(p) == Hero::Mercy);\n    set_player_score(p, 5);\n    modify_player_score(p, 2);\n    assert_eq(score_of(p), 7);\n    modify_team_score(Team::Team1, 3);\n    set_team_score(Team::Team2, 9);\n    assert_eq(team_score(Team::Team1), 3);\n    assert_eq(team_score(Team::Team2), 9);\n}\n",
    );
}

#[test]
fn nothing_happens_unless_an_action_makes_it() {
    passes(
        "global hurt: Number = 0;\n\
         rule \"hurt\" on took_damage { hurt += 1; }\n\
         rule \"died\" on died { hurt += 1; }\n\
         #[test(seconds: 20)]\nfn quiet() {\n    wait(15);\n    assert_eq(hurt, 0);\n    assert_eq(number_of_living_players(), 4);\n}\n",
    );
}

#[test]
fn random_events_can_be_asked_for() {
    passes(
        "global hurt: Number = 0;\n\
         rule \"hurt\" on took_damage { hurt += 1; }\n\
         #[test(events: 20, seconds: 20)]\nfn noisy() {\n    wait(5);\n    assert(hurt > 0);\n}\n",
    );
}

#[test]
fn players_and_seed_shape_the_world() {
    passes(
        "#[test(players: 7)]\nfn seven() {\n    assert_eq(number_of_players(), 7);\n    assert_eq(number_of_players(Team::Team1), 4);\n}\n",
    );
    passes("#[test(players: 0)]\nfn empty() {\n    assert_eq(number_of_players(), 0);\n}\n");
    // The same seed gives the same random values; another seed others.
    let src = "global r: Number = 0;\n#[test(seed: 1)]\nfn a() {\n    r = random_integer(0, 1000000);\n    assert_eq(r, -1);\n}\n";
    let value = |seed: Option<u64>| {
        let (r, _, _) = results(src, RunOptions { seed, ..RUN });
        r.lines()
            .find(|l| l.contains("!= -1"))
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(value(None), value(None));
    assert_eq!(value(None), value(Some(1)));
    assert_ne!(value(None), value(Some(2)));
}

#[test]
fn deaths_actions_cause_fire_player_died_rules() {
    passes(
        "global deaths: Number = 0;\n\
         rule \"count\" on player_died { deaths += 1; }\n\
         #[test]\nfn kill_counts() {\n    kill(all_players());\n    wait(0.1);\n    assert_eq(deaths, 4);\n}\n",
    );
}

// ------------------------------------------------------------ builds

#[test]
fn tests_are_left_out_of_a_normal_build() {
    let (c, _) = compile_str("t.ovr", GAME, Options::default());
    let out = c.output.unwrap();
    assert!(!out.contains("[test]") && !out.contains("test: "), "{out}");
    assert_eq!(c.tests.len(), 3);
}

#[test]
fn a_test_build_ends_with_the_test_rule_and_its_inspector_logs() {
    let opts = Options {
        test: Some(1),
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", GAME, opts);
    let out = c.output.unwrap();
    let last = out.rfind("rule(").unwrap();
    let rule = &out[last..];
    assert!(rule.starts_with("rule(\"test: wrong\")"), "{rule}");
    assert!(rule.contains("Ongoing - Global"), "{rule}");
    assert!(
        rule.contains("Log To Inspector(Custom String(\"[test] failed: one is not two\"))"),
        "{rule}"
    );
    assert!(rule.contains("[test] passed"), "{rule}");
    assert!(!out.contains("test: adds"), "{out}");
}

/// The test rule's opening actions, up to its first call.
fn test_start(src: &str) -> String {
    let opts = Options {
        test: Some(0),
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", src, opts);
    let out = c.output.unwrap();
    let rule = &out[out.rfind("rule(").unwrap()..];
    let actions = &rule[rule.find("actions").unwrap()..];
    let lines: Vec<&str> = actions.lines().skip(2).take(2).map(str::trim).collect();
    lines.join("\n")
}

#[test]
fn a_test_waits_for_its_players_to_join() {
    let wait = "Wait(0.016, Ignore Condition);";
    let until = |n: u8| format!("Wait Until(Number Of Players(All Teams) >= {n}, 5);\n{wait}");
    let body = "fn t() {\n    assert(true);\n}\n";
    assert_eq!(test_start(&format!("#[test]\n{body}")), until(4));
    assert_eq!(
        test_start(&format!("#[test(players: 2)]\n{body}")),
        until(2)
    );
    let none = test_start(&format!("#[test(players: 0)]\n{body}"));
    assert!(
        none.starts_with(wait) && !none.contains("Wait Until"),
        "{none}"
    );
}

#[test]
fn a_test_starts_after_its_players_join_rules() {
    let src = "global joined: Number = 0;\n\
         rule \"join\" on joined { joined += 1; }\n\
         #[test(players: 3)]\nfn t() {\n    assert_eq(joined, 3);\n}\n";
    // Whatever tick the test world seats the players in. While they are
    // seated within the first tick, a one-tick wait passes too; this
    // guards the wait once the world joins them later, as the game does.
    passes(src);
    let (r, ok) = strict(src);
    assert!(ok, "{r}");
}

fn codes(src: &str) -> Vec<&'static str> {
    let (c, _) = compile_str("t.ovr", src, Options::default());
    c.diags.list.iter().map(|d| d.code).collect()
}

#[test]
fn errors_in_tests_are_reported_by_every_build() {
    // A type error inside a test, though no test is being run.
    assert!(
        codes("global x: Number = 0;\n#[test]\nfn t() {\n    x = true;\n}\n").contains(&"E0313")
    );
    assert!(codes("#[test]\nfn t() {\n    nope();\n}\n").contains(&"E0443"));
    assert!(codes("#[test]\nfn t(n: Number) {\n}\n").contains(&"E0477"));
    assert!(codes("rule \"r\" { assert(true); }\n").contains(&"E0474"));
}

#[test]
fn test_settings_are_checked() {
    assert!(codes("#[test(sed: 1)]\nfn t() {}\n").contains(&"E0478"));
    assert!(codes("#[test(players: 99)]\nfn t() {}\n").contains(&"E0478"));
    assert!(codes("#[test(seconds: 0)]\nfn t() {}\n").contains(&"E0478"));
    assert!(codes("#[test(7)]\nfn t() {}\n").contains(&"E0478"));
    assert!(codes("#[ignore]\nfn t() {}\n").contains(&"E0478"));
    assert!(codes("#[test(seed: 1, seed: 2)]\nfn t() {}\n").contains(&"E0478"));
    assert!(
        codes("#[test(seed: 3, players: 2, seconds: 5, events: 40)]\n#[ignore]\nfn t() {}\n")
            .is_empty()
    );
    let (c, _) = compile_str(
        "t.ovr",
        "#[test(seed: 3, players: 2, seconds: 5)]\nfn t() {}\n",
        Options::default(),
    );
    let t = &c.tests[0];
    assert_eq!(
        (t.seed, t.players, t.seconds),
        (Some(3), Some(2), Some(5.0))
    );
}

// ------------------------------------------------------------ reports

#[test]
fn json_lines_report_each_test_and_the_totals() {
    let (_, j, _) = results(GAME, RUN);
    let lines: Vec<&str> = j.lines().collect();
    assert_eq!(lines.len(), 4, "{j}");
    assert!(
        lines[0].starts_with(
            "{\"type\":\"test\",\"name\":\"adds\",\"result\":\"passed\",\"seconds\":1.152"
        ),
        "{j}"
    );
    assert!(
        lines[1].starts_with("{\"type\":\"test\",\"name\":\"wrong\",\"result\":\"failed\",\"message\":\"one is not two\",\"file\":\"t.ovr\",\"line\":13,\"location\":\"t.ovr:13\",\"trace\":["),
        "{j}"
    );
    assert_eq!(
        lines[3],
        "{\"type\":\"summary\",\"passed\":1,\"failed\":2,\"ignored\":0,\"filtered\":0}"
    );
}

#[test]
fn junit_report_has_a_case_per_test() {
    let (c, _) = compile_str("t.ovr", GAME, Options::default());
    let ran = run_all(&c, &RUN, Options::default(), &|opts| {
        Ok(compile_str("t.ovr", GAME, opts))
    });
    let x = junit(&ran, "t.ovr");
    assert!(x.starts_with("<?xml"), "{x}");
    assert!(
        x.contains(
            "<testsuite name=\"t.ovr\" tests=\"3\" failures=\"2\" errors=\"0\" skipped=\"0\""
        ),
        "{x}"
    );
    assert!(
        x.contains("<testcase name=\"adds\" classname=\"t.ovr\""),
        "{x}"
    );
    assert!(
        x.contains("<failure message=\"t.ovr:13: one is not two\">"),
        "{x}"
    );
    assert_eq!(x.matches("<testcase").count(), 3);
}

#[test]
fn the_streaks_example_passes_its_tests() {
    let src = include_str!("../../../../examples/streaks.ovr");
    let (r, ok) = report(src, None);
    assert!(ok, "{r}");
    assert!(r.contains("2 passed; 0 failed"), "{r}");
}

#[test]
fn several_events_of_one_kind_each_run_the_rule() {
    // One kill action, three final blows for the same killer: a rule
    // that does not wait runs for each, all in the next tick.
    passes(
        "global blows: Number = 0;\nglobal first_at: Number = 0;\nglobal last_at: Number = 0;\n\
         rule \"blow\" on final_blow { blows += 1; last_at = total_time_elapsed(); if blows == 1 { first_at = last_at; } }\n\
         #[test]\nfn three() {\n    let a = players_in_slot(0, Team::Team1);\n    kill(remove_from_array(all_players(), a), a);\n    wait(0.2);\n    assert_eq(blows, 3);\n    assert_eq(first_at, last_at);\n}\n",
    );
}

#[test]
fn a_kill_with_no_killer_has_the_victim_as_attacker() {
    passes(
        "global by_self: Number = 0;\n\
         rule \"died\" on died when attacker() == event_player() { by_self += 1; }\n\
         #[test]\nfn dies() {\n    let p = players_in_slot(0, Team::Team1);\n    kill(p, null);\n    wait(0.1);\n    assert_eq(by_self, 1);\n}\n",
    );
}

#[test]
fn a_bot_that_left_runs_no_more_rules() {
    passes(
        "global ticks: Number = 0;\n\
         rule \"hurt\" on took_damage when is_dummy_bot(event_player()) { while true { ticks += 1; wait(0.1); } }\n\
         #[test]\nfn leaves() {\n    create_dummy_bot(Hero::Ana, Team::Team1, 5, vector(0, 0, 0), vector(0, 0, 1));\n    wait(0.1);\n    damage(players_in_slot(5, Team::Team1), players_in_slot(0, Team::Team2), 10);\n    wait(0.5);\n    destroy_dummy_bot(Team::Team1, 5);\n    wait(0.1);\n    let n = ticks;\n    assert(n > 0);\n    wait(1);\n    assert_eq(ticks, n, \"the loop stopped with the bot\");\n}\n",
    );
}

#[test]
fn a_documented_statement_keeps_its_line() {
    let src = "#[test]\nfn t() {\n    /// Says hi.\n    small_message(all_players(), \"hi\");\n    assert(false, \"stop\");\n}\n";
    let (r, _) = report(src, None);
    assert!(
        r.contains("Small Message(") && r.contains("[t.ovr:4]"),
        "{r}"
    );
}

#[test]
fn tests_count_the_entities_alive() {
    passes(
        "global hud: Any = null;\n\
         fn show() { create_hud_text(all_players(), \"hi\"); hud = last_text_id(); }\n\
         #[test]\nfn texts_are_counted_and_destroyed() {\n\
             assert_eq(text_count(), 0);\n\
             show();\n    show();\n\
             assert_eq(text_count(), 2);\n\
             destroy_hud_text(hud);\n\
             assert_eq(text_count(), 1);\n\
             destroy_all_hud_text();\n\
             assert_eq(text_count(), 0);\n\
         }\n\
         #[test]\nfn effects_and_icons_are_entities() {\n\
             create_effect(all_players(), Effect::Sphere, Color::Red, vector(0, 0, 0), 1);\n\
             create_icon(all_players(), vector(0, 0, 0), Icon::Flag, IconReevaluation::None, Color::Red, true);\n\
             assert_eq(entity_count(), 2);\n\
             assert_eq(text_count(), 0);\n\
             destroy_icon(last_created_entity());\n\
             assert_eq(entity_count(), 1);\n\
             destroy_all_effects();\n\
             assert_eq(entity_count(), 0);\n\
         }\n",
    );
}

/// What texts and effects show: the parts the option re-evaluates follow
/// the variables, the others keep the creation's values; `Evaluate Once`
/// keeps its creation value; `Local Player` is the viewer asked about;
/// viewers who do not see a text read null.
const SHOWN: &str = "global score: Number = 0;\n\
    global i: Number = 0;\n\
    global live: Any;\n\
    global frozen: Any;\n\
    global ring: Any;\n\
    global mine: Array<Any>;\n\
    global own: Any;\n\
    player points: Number;\n\
    rule \"make\" when number_of_players() == 2 {\n\
        create_hud_text(all_players(), format!(\"Score {}\", score), \"sub\", null, HudLocation::Top, 3, Color::Red, Color::Blue, Color::White, HudReevaluation::VisibleToAndString);\n\
        live = last_text_id();\n\
        create_hud_text(all_players(), format!(\"Score {}\", score), null, null, HudLocation::Top, 4, Color::Green, Color::White, Color::White, HudReevaluation::VisibleTo);\n\
        frozen = last_text_id();\n\
        create_effect(all_players(), Effect::Ring, Color::Red, vector(score, 0, 0), score + 1, EffectReevaluation::VisibleToPositionAndRadius);\n\
        ring = last_created_entity();\n\
        for i in 0..2 {\n\
            create_progress_bar_hud_text(evaluate_once(players_in_slot(0, if i == 0 { Team::Team1 } else { Team::Team2 })), evaluate_once(i) * 10 + score, \"bar\", HudLocation::Left, 9, Color::Yellow, Color::White, ProgressBarHudReevaluation::VisibleToAndValues);\n\
            mine.push(last_text_id());\n\
        }\n\
        create_in_world_text(all_players(), format!(\"{} pts\", local_player().points), vector(1, 2, 3), 1, Clipping::DoNotClip, InWorldTextReevaluation::VisibleToPositionAndString, Color::White);\n\
        own = last_text_id();\n\
    }\n\
    #[test(players: 2)]\nfn reads_what_is_shown() {\n\
        wait(0.1);\n\
        let p = players_in_slot(0, Team::Team1);\n\
        let q = players_in_slot(0, Team::Team2);\n\
        assert_eq(shown_string(live, p), \"Score 0\\nsub\");\n\
        assert_eq(shown_color(live, p), Color::Red);\n\
        assert_eq(shown_sort_order(live), 3);\n\
        score = 5;\n\
        assert_eq(shown_string(live, q), \"Score 5\\nsub\", \"re-evaluated\");\n\
        assert_eq(shown_string(frozen, q), \"Score 0\", \"kept from the creation\");\n\
        assert_eq(shown_position(ring), vector(5, 0, 0));\n\
        assert_eq(shown_radius(ring), 6);\n\
        assert_eq(shown_color(ring, p), Color::Red);\n\
        assert_eq(shown_sort_order(ring), null);\n\
        assert(shown_to(mine[0], p));\n\
        assert(!shown_to(mine[0], q), \"evaluate_once keeps the loop's player\");\n\
        assert(shown_to(mine[1], q));\n\
        assert_eq(shown_value(mine[1]), 15, \"evaluate_once keeps the loop's index\");\n\
        assert_eq(shown_string(mine[0], q), null, \"a viewer who does not see it reads null\");\n\
        p.points = 4;\n\
        q.points = 9;\n\
        assert_eq(shown_string(own, p), \"4 pts\");\n\
        assert_eq(shown_string(own, q), \"9 pts\", \"local_player is the viewer\");\n\
        assert_eq(shown_position(own), vector(1, 2, 3));\n\
        destroy_hud_text(live);\n\
        assert(!shown_to(live, p));\n\
        assert_eq(shown_string(live, p), null);\n\
    }\n";

#[test]
fn tests_read_what_texts_and_effects_show() {
    passes(SHOWN);
}

/// The branch not taken asks for the text it is in: evaluated for its work,
/// it would ask again without end.
#[test]
fn a_text_may_ask_for_itself_in_a_branch_not_taken() {
    passes(
        "global own: Any;\nglobal go: Bool;\n\
         #[test(players: 1)]\nfn asks() {\n\
             create_hud_text(all_players(), if go { shown_string(own, host_player()) } else { \"off\" }, null, null, HudLocation::Left, 0, Color::White, Color::White, Color::White, HudReevaluation::VisibleToAndString);\n\
             own = last_text_id();\n\
             wait(0.1);\n\
             assert_eq(shown_string(own, host_player()), \"off\");\n\
         }\n",
    );
}

#[test]
fn a_shown_value_is_for_tests_only() {
    let src =
        "global x: Any;\nrule \"r\" {\n    x = shown_string(last_text_id(), host_player());\n}\n";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    assert!(
        c.diags
            .list
            .iter()
            .any(|d| d.code == "E0474" && d.message.contains("shown_string")),
        "{:?}",
        c.diags.list
    );
}

/// Passes only because the simulator's `==` has no tolerance (the game's
/// has one, check A16).
const NEAR: &str = "global x: Number = 1.0005;\n\
    #[test]\nfn differs() {\n    assert(x != 1, \"x is not 1\");\n}\n\
    #[test]\nfn plain() {\n    assert_eq(x * 2, 2.001);\n}\n";

#[test]
fn a_test_says_what_it_rests_on() {
    let (h, j, ok) = results(NEAR, RUN);
    assert!(ok, "{h}");
    assert!(
        h.contains("test differs ... ok (1.04 s)\n    rests on 1 unknown (num.eq-tolerance)\n"),
        "{h}"
    );
    assert!(!h.contains("test plain ... ok (1.04 s)\n    rests"), "{h}");
    assert!(
        h.contains("1 test relies on behaviour the simulator does not know"),
        "{h}"
    );
    assert!(
        j.contains("\"assumptions\":[{\"id\":\"num.eq-tolerance\",\"evidence\":\"unknown\",\"count\":1,\"first_tick\":64,"),
        "{j}"
    );
    assert_eq!(j.matches("\"assumptions\"").count(), 1, "{j}");
}

#[test]
fn strict_fidelity_fails_a_test_that_rests_on_the_unknown() {
    let (h, _, ok) = results(
        NEAR,
        RunOptions {
            strict: true,
            ..RUN
        },
    );
    assert!(!ok, "{h}");
    assert!(
        h.contains("test differs ... FAILED\n    t.ovr:4: passes only by relying on behaviour the simulator does not know (num.eq-tolerance)"),
        "{h}"
    );
    assert!(h.contains("test plain ... ok"), "{h}");
}

/// A global and a player rule started together by `go`: the global rule
/// copies what the player rule writes in the same tick.
const ORDER: &str = "global go: Number = 0;\nglobal a: Number = 0;\nglobal b: Number = 0;\n\
    rule \"g\" when go == 1 { b = a; }\n\
    rule \"p\" on each_player(team: All, player: All) when go == 1 { a = 5; }\n";

fn strict(src: &str) -> (String, bool) {
    let (h, _, ok) = results(
        src,
        RunOptions {
            strict: true,
            ..RUN
        },
    );
    (h, ok)
}

#[test]
fn a_plain_run_says_that_strict_may_fail_only_what_it_can_settle() {
    // The order of the two rules is doubtful, and changes no verdict here.
    let order = format!(
        "{ORDER}#[test]\nfn either() {{\n    wait(0.1);\n    go = 1;\n    wait(0.1);\n    assert_eq(a, 5);\n}}\n"
    );
    let (r, ok) = report(&order, None);
    assert!(ok && r.contains("sched.order-mixed"), "{r}");
    assert!(
        r.contains("`overrust test --fidelity strict` may fail it"),
        "{r}"
    );
    // Strict passes it, and does not say that it fails.
    let (r, ok) = strict(&order);
    assert!(ok, "{r}");
    assert!(!r.contains("--fidelity strict"), "{r}");
    // No alternative schedule settles this one.
    let (r, _) = report(NEAR, None);
    assert!(
        r.contains("`overrust test --fidelity strict` fails it"),
        "{r}"
    );
}

#[test]
fn strict_fails_a_test_whose_verdict_changes_with_the_rule_order() {
    let src = format!(
        "{ORDER}#[test]\nfn listed() {{\n    wait(0.1);\n    go = 1;\n    wait(0.1);\n    assert_eq(b, 0);\n}}\n"
    );
    passes(&src);
    let (r, ok) = strict(&src);
    assert!(!ok, "{r}");
    assert!(
        r.contains("fails when player rules run before global rules"),
        "{r}"
    );
}

#[test]
fn strict_passes_a_test_that_holds_in_either_rule_order() {
    let src = format!(
        "{ORDER}#[test]\nfn either() {{\n    wait(0.1);\n    go = 1;\n    wait(0.1);\n    assert(b == 0 || b == 5);\n}}\n"
    );
    let (r, ok) = strict(&src);
    assert!(ok, "{r}");
    // It still says what it relied on.
    let (_, json, _) = results(&src, RUN);
    assert!(json.contains("sched.order-mixed"), "{json}");
}

/// Each player's join rule stamps the time (the last of the four joins at
/// 1.008 s by default, 0.832 s at the earliest measured delay, 1.392 s at
/// the latest); the test reads it after, long after the join window
/// `sched.join-tick` watches.
const STAMP: &str = "global joined_at: Number = -1;\n\
    rule \"stamp\" on joined { joined_at = total_time_elapsed(); }\n";

#[test]
fn strict_fails_a_test_that_needs_the_players_early() {
    let src =
        format!("{STAMP}#[test]\nfn first() {{\n    wait(1);\n    assert(joined_at < 1.01);\n}}\n");
    passes(&src);
    // The detector does not see it...
    let (_, json, _) = results(&src, RUN);
    assert!(!json.contains("sched.join-tick"), "{json}");
    // ...strict runs the measured extremes anyway, and names the one
    // that fails.
    let (r, ok) = strict(&src);
    assert!(!ok, "{r}");
    assert!(
        r.contains("fails when the players join at the latest measured delay (84 ticks"),
        "{r}"
    );
}

#[test]
fn strict_fails_a_test_that_needs_the_players_late() {
    let src =
        format!("{STAMP}#[test]\nfn late() {{\n    wait(1);\n    assert(joined_at > 0.9);\n}}\n");
    passes(&src);
    let (r, ok) = strict(&src);
    assert!(!ok, "{r}");
    assert!(
        r.contains("fails when the players join at the earliest measured delay (49 ticks"),
        "{r}"
    );
}

#[test]
fn strict_passes_a_test_that_holds_at_either_join_tick() {
    let src =
        format!("{STAMP}#[test]\nfn either() {{\n    wait(1);\n    assert(joined_at < 1.5);\n}}\n");
    let (r, ok) = strict(&src);
    assert!(ok, "{r}");
}

/// The test runs a copy of `w` of its own: the initial value's call and
/// the test's share nothing, and the test passes.
#[test]
fn a_test_shares_nothing_with_the_mode() {
    let src = "global o: Number;\nglobal gi: Number = w(3);\n\
         #[subroutine]\nfn w(n: Number) -> Number { wait(2); o += 1; return n; }\n\
         #[test(seconds: 20)]\nfn t() { let x = w(4); assert_eq(x, 4); wait(3); assert_eq(gi, 3); }\n";
    let (r, ok) = report(src, None);
    assert!(ok, "{r}");
    assert!(!r.contains("in this test's build"), "{r}");
}

/// Round 5: a function declared `-> [Bool]` over an `[Any]` made the
/// test's build fold `!slots[2]` in the mode, and the test passed against
/// a mode that is not the one shipped. A list counts as true by its first
/// element (e25.ow T4), so `runs` stays 0; a folded `!!slots[1]` would be 5,
/// where the mode that ships has True, 1 as a number.
#[test]
fn a_test_sees_the_mode_that_ships() {
    let src = "global slots: [Any];\nglobal shown: Any;\nglobal runs: Number;\n\
        fn flags() -> [Bool] { return slots; }\n\
        rule \"fill\" { slots = [0, 5, [5]]; wait(1); shown = !!slots[1]; }\n\
        rule \"when empty\" when !slots[2] { runs += 1; }\n\
        #[test(seconds: 5)] fn t() { let _q = !flags()[2]; let _p = !!flags()[1]; wait(3); assert_eq(runs, 0); \
        assert_eq((shown as Number) + 0, 1); }\n";
    passes(src);
}

/// A build whose rules of the mode are not those `compile` gives is not
/// run: the test fails, naming the rule.
#[test]
fn a_build_that_changes_the_mode_is_not_run() {
    let (c, _) = compile_str("t.ovr", GAME, Options::default());
    let ran = run_all(&c, &RUN, Options::default(), &|opts| {
        let (mut b, sm) = compile_str("t.ovr", GAME, opts);
        let out = b.output.take().unwrap();
        b.output = Some(out.replace("Global.score = 6;", "Global.score = 7;"));
        Ok((b, sm))
    });
    let h = human(&ran, c.tests.len(), false);
    assert!(!all_passed(&ran), "{h}");
    assert!(
        h.contains("not run: in this test's build, rule 1 of the mode"),
        "{h}"
    );
}

/// Asserts that every test of `src` passes when compiled with `opts`.
fn passes_with(src: &str, opts: Options) {
    let (c, _) = compile_str("t.ovr", src, opts);
    assert!(c.output.is_some(), "{:?}", c.diags.list);
    let ran = run_all(&c, &RUN, opts, &|o| Ok(compile_str("t.ovr", src, o)));
    assert!(all_passed(&ran), "{}", human(&ran, c.tests.len(), false));
}

/// Round 6 (R6-1): a test's build keeps the Inspector on, so with
/// `inspector-off` (alone, or in `all`) its mode is compared with the
/// mode compiled the same way, not reported as "not run".
#[test]
fn inspector_off_does_not_stop_tests() {
    let src = "global o: Number;\nrule \"d\" { o = 1; }\n#[test] fn t() { assert_eq(o, 1); }\n";
    let x = overrust_compiler::experimental::Experimental {
        inspector_off: true,
        ..Default::default()
    };
    passes_with(
        src,
        Options {
            experimental: x,
            ..Options::default()
        },
    );
    let all = overrust_compiler::experimental::Experimental::all();
    passes_with(
        src,
        Options {
            experimental: all,
            ..Options::default()
        },
    );
}

/// Round 6: at `--goal size` the mode's repeated code is outlined as
/// `compile` outlines it; the test's own code, which repeats it, takes no
/// part, so the test runs the mode that ships.
#[test]
fn outlining_leaves_the_test_out() {
    let seq = "a += 1; b += a; a *= 2; b -= 3; a += b; b *= 2;";
    let src = format!(
        "global a: Number;\nglobal b: Number;\n\
         rule \"one\" {{ {seq} }}\nrule \"two\" {{ wait(0.5); {seq} }}\n\
         #[test] fn t() {{ wait(1); {seq} {seq} assert(b != 0.5); }}\n"
    );
    let size = Options {
        goal: overrust_compiler::goal::Goal::parse("size").unwrap(),
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", &src, size);
    assert!(c.output.as_deref().unwrap().contains("_outline0"));
    passes_with(&src, size);
}

/// Round 6 (R6-2): a test's own copy of a method subroutine keeps `Self`
/// for its body when it makes the copy of another (`Self::f1` before
/// `Self::f2`, here in code after a `return`).
#[test]
fn a_test_copy_keeps_self() {
    let src = "struct S { v: Number }\nimpl S {\n\
        #[subroutine] fn f1(n: Number) -> Number { return n; }\n\
        #[subroutine] fn f2(n: Number) -> Number { return 3; let w = Self::f1(n); let a = Self::f2(w); return a; }\n}\n\
        #[test] fn t() { assert_eq(S::f2(5), 3); }\n";
    passes(src);
}

/// A test that does not fit on the mode says so plainly, where `check`
/// would not (here: the test's copies are more subroutines than the mode
/// leaves).
#[test]
fn a_build_that_does_not_fit_says_why() {
    let mut src = String::from("global o: Number;\n");
    let calls: String = (0..126).map(|i| format!("s{i}(); ")).collect();
    for i in 0..126 {
        src.push_str(&format!("#[subroutine] fn s{i}() {{ o += {i}; }}\n"));
    }
    src.push_str(&format!(
        "rule \"r\" {{ {calls}}}\n#[test] fn t() {{ {calls}}}\n"
    ));
    let (h, ok) = report(&src, None);
    assert!(!ok);
    assert!(
        h.contains("it needs 126 subroutines of its own, and the mode leaves 2")
            && !h.contains("not run"),
        "{h}"
    );
}

fn goal(g: &str) -> Options {
    Options {
        goal: overrust_compiler::goal::Goal::parse(g).unwrap(),
        ..Options::default()
    }
}

/// Round 7 (R7-3): the test sets a global the mode only reads. Hoisting
/// decides on a simulation of the mode alone, as `compile` does, so the
/// test's write does not change what it moves out of the mode's loop.
#[test]
fn hoisting_leaves_the_test_out() {
    passes_with(include_str!("cases/r7_3.ovr"), Options::default());
}

/// Round 7 (R7-2): two outlining candidates that save the same go by
/// where they are first met, not by hash order, which the test's copies
/// (more subroutines) change.
#[test]
fn outlining_ties_do_not_follow_the_test() {
    passes_with(include_str!("cases/r7_2.ovr"), goal("size"));
    // Two that start at the same place go by where they end.
    passes_with(include_str!("cases/r7_4.ovr"), goal("size"));
}

/// Round 7 (R7-1): with constant tables, a test's own arrays are not put
/// in the mode's table of initial values.
#[test]
fn constant_tables_leave_the_test_out() {
    let x = overrust_compiler::experimental::Experimental {
        const_tables: true,
        ..Default::default()
    };
    let opts = Options {
        experimental: x,
        ..Options::default()
    };
    passes_with(include_str!("cases/r7_1.ovr"), opts);
}

/// Round 9: on the frozen mode, only declared variables are shared by
/// name. A user global named like a compiler temporary (`_tmp0`) is the
/// mode's; the test's own temporaries and its copy's parameters get slots
/// of their own; a mode player variable and a mode subroutine are reached
/// by name. With every flag set the build must stay the same.
#[test]
fn only_declared_names_are_shared_with_the_mode() {
    let src = include_str!("cases/r9_names.ovr");
    passes_with(src, Options::default());
    passes_with(src, goal("size"));
    let x = overrust_compiler::experimental::Experimental::all();
    passes_with(
        src,
        Options {
            experimental: x,
            ..Options::default()
        },
    );
}

/// Round 9 (LOW 1): "does not fit" is reported at the test function, so
/// editors and `--message-format json` can point at it.
#[test]
fn does_not_fit_is_at_the_test() {
    let mut src = String::from("global o: Number;\n");
    let calls: String = (0..126).map(|i| format!("s{i}(); ")).collect();
    for i in 0..126 {
        src.push_str(&format!("#[subroutine] fn s{i}() {{ o += {i}; }}\n"));
    }
    src.push_str(&format!("rule \"r\" {{ {calls}}}\n"));
    let at = src.len();
    src.push_str(&format!("#[test] fn t() {{ {calls}}}\n"));
    let opts = Options {
        test: Some(0),
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", &src, opts);
    let d = (c.diags.list.iter().find(|d| d.code == "E0476")).expect("E0476");
    let start = usize::try_from(d.span.lo).unwrap();
    assert!(start >= at && start < src.len(), "{d:?}");
}

#[test]
fn strict_fails_a_rule_started_by_drawing_a_random_value_again() {
    // The game started such a rule 0 times (e06-assumptions.ow D2).
    let src = "global c: Number = 0;\nglobal ran: Number = 0;\n\
        rule \"r\" when random_integer(0, 1) + c * 0 == 1 { ran += 1; }\n\
        #[test]\nfn runs() {\n    wait(2);\n    assert(ran > 0);\n}\n";
    passes(src);
    let (r, ok) = strict(src);
    assert!(!ok, "{r}");
    assert!(r.contains("does not know (cond.random)"), "{r}");
}

#[test]
fn strict_still_settles_a_condition_on_time() {
    let src = "global ran: Number = 0;\n\
        rule \"r\" when total_time_elapsed() > 1 { ran += 1; }\n\
        #[test]\nfn runs() {\n    wait(2);\n    assert(ran > 0);\n}\n";
    let (r, ok) = strict(src);
    assert!(ok, "{r}");
    let (_, json, _) = results(src, RUN);
    assert!(json.contains("cond.volatile"), "{json}");
}

#[test]
fn strict_fails_a_test_that_moves_a_player_to_another_team() {
    let src = "#[test]\nfn moves() {\n    wait(1);\n    let p = host_player();\n    \
        move_player_to_team(p, Team::Team2, 3);\n    wait(0.1);\n    \
        assert(p.team() == Team::Team2);\n}\n";
    passes(src);
    let (r, ok) = strict(src);
    assert!(!ok, "{r}");
    assert!(r.contains("(world.move-to-team)"), "{r}");
}

/// Statements the size goal shares between places are told of the place
/// that ran, not of the first.
#[test]
fn a_failure_names_the_place_that_ran_shared_statements() {
    let body = "    hits += 1;
    hits = hits * 3 + b;
    b = hits + a * 7;
    big_message(all_players(), format!(\"hits {} and {}\", hits, b));
    a = 0;
}
";
    let src = format!(
        "global hits: Number = 0;
global b: Number = 0;
global a: Number = 0;
rule \"First\" when (a == 1) {{
{body}rule \"Second\" when (b == 1) {{
    wait(0.1);
{body}#[test]
fn second() {{
    b = 1;
    wait(1);
    assert(hits == 0);
}}
#[test]
fn first() {{
    a = 1;
    wait(1);
    assert(hits == 0);
}}
"
    );
    let line = |nth: usize| {
        let at = src.match_indices("big_message").nth(nth).unwrap().0;
        src[..at].matches('\n').count() + 1
    };
    for goal in [Goal::Balanced, Goal::Size] {
        let opts = Options {
            goal,
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", &src, opts);
        let text = c.output.as_deref().unwrap();
        assert_eq!(text.contains("rule(\"_outline"), goal == Goal::Size);
        let ran = run_all(&c, &RUN, opts, &|o| Ok(compile_str("t.ovr", &src, o)));
        for (t, nth) in [("second", 1), ("first", 0)] {
            let r = ran.iter().find(|r| r.test.name == t).unwrap();
            let Verdict::Failed { trace, .. } = &r.verdict else {
                panic!("{t} passed");
            };
            let want = format!("[t.ovr:{}]", line(nth));
            assert!(
                trace.last().unwrap().ends_with(&want),
                "{t}: {trace:?}, {want}"
            );
        }
    }
}

/// So is the place where the run stops.
#[test]
fn a_stop_in_shared_statements_names_the_place_that_ran() {
    let body = "    hits += 1;
    n = hits * 3 + b;
    while n < 1000000000 {
        n += hits * 0;
        hits = hits + n * 0;
        b = b + n * 0 + hits * 0;
    }
    a = 0;
}
";
    let src = format!(
        "global hits: Number = 0;
global b: Number = 0;
global a: Number = 0;
global n: Number = 0;
rule \"First\" when (a == 1) {{
{body}rule \"Second\" when (b == 1) {{
    wait(0.1);
{body}#[test]
fn second() {{
    b = 1;
    wait(1);
}}
#[test]
fn first() {{
    a = 1;
    wait(1);
}}
"
    );
    let second = src[..src.find("rule \"Second\"").unwrap()].lines().count() as u32;
    let opts = Options {
        goal: Goal::Size,
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", &src, opts);
    assert!(c.output.as_deref().unwrap().contains("rule(\"_outline"));
    let ran = run_all(&c, &RUN, opts, &|o| Ok(compile_str("t.ovr", &src, o)));
    for r in &ran {
        let Verdict::Failed { at: Some(at), .. } = &r.verdict else {
            panic!("{:?}", r.verdict);
        };
        assert_eq!(at.line > second, r.test.name == "second", "{at:?}");
    }
}

/// So where the size goal makes a function a subroutine, whose body is
/// then a place of its own: a build with debug information does not.
#[test]
fn a_failure_in_a_function_made_a_subroutine_names_the_place_that_ran() {
    let show = "    big_message(all_players(), format!(\"b1 {}\", h));\n";
    let src = format!(
        "global g: Number = 0;
global h: Number = 0;
global go: Number = 0;
fn help() {{
{show}}}
rule \"r1\" when go == 1 {{
    if g > 3 {{
    }}
    help();
{show}}}
rule \"r5\" when go == 5 {{
    help();
}}
#[test]
fn five() {{
    go = 5;
    wait(0.2);
    assert(g < -5);
}}
"
    );
    let opts = Options {
        goal: Goal::Size,
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", &src, opts);
    let ran = run_all(&c, &RUN, opts, &|o| Ok(compile_str("t.ovr", &src, o)));
    let Verdict::Failed { trace, .. } = &ran[0].verdict else {
        panic!("passed");
    };
    let last = trace.last().unwrap();
    assert!(last.contains("[t.ovr:5"), "{last}");
}
