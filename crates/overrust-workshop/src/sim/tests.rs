use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn run_cfg(src: &str, cfg: &Config) -> Outcome {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, cfg)
}

fn run(src: &str) -> Outcome {
    run_cfg(
        src,
        &Config {
            ticks: 200,
            ..Config::default()
        },
    )
}

/// Effects as `tick: Action(args)` lines.
fn log(o: &Outcome) -> Vec<String> {
    o.effects
        .iter()
        .map(|e| format!("{}: {}", e.tick, e.describe()))
        .collect()
}

fn global(o: &Outcome, name: &str) -> String {
    o.globals
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

const VARS: &str = "variables { global: 0: a 1: b 2: c player: 0: p }\n";

fn prog(rules: &str) -> String {
    format!("{VARS}subroutines {{ 0: sub }}\n{rules}")
}

#[test]
fn arithmetic_arrays_and_strings() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(3, 1, 2);
            Modify Global Variable(a, Append To Array, 7);
            Global.b = Sorted Array(Global.a, Current Array Element);
            Global.c = Custom String("{0} and {1}", Count Of(Global.a), 7 / 2);
            Small Message(All Players(All Teams), Global.c);
            Global.a[5] = 1 / 0;
        } }"#,
    ));
    assert_eq!(global(&o, "b"), "{1, 2, 3, 7}");
    assert_eq!(global(&o, "c"), "4 and 3.50");
    assert_eq!(global(&o, "a"), "{3, 1, 2, 7, 0, 0}");
    assert_eq!(
        log(&o),
        ["0: Small Message({Player 0, Player 1, Player 2, Player 3}, 4 and 3.50)"]
    );
}

#[test]
fn loops_branches_and_skips() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            For Global Variable(a, 0, 10, 1);
                If(Global.a == 2);
                    Continue;
                Else If(Global.a == 5);
                    Break;
                Else;
                    Modify Global Variable(b, Add, Global.a);
                End;
            End;
            Skip(1);
            Global.c = 99;
            While(Global.c < 3);
                Global.c += 1;
            End;
        } }"#,
    ));
    // 0 + 1 + 3 + 4: 2 is skipped, 5 breaks.
    assert_eq!(global(&o, "b"), "8");
    assert_eq!(global(&o, "a"), "5");
    assert_eq!(global(&o, "c"), "3");
}

#[test]
fn waits_take_ticks_and_conditions_trigger_once() {
    let o = run(&prog(
        r#"rule("set") { event { Ongoing - Global; } actions {
            Wait(0.1, Ignore Condition);
            Global.a = 1;
            Wait(0.5, Ignore Condition);
            Global.a = 0;
            Wait(0.5, Ignore Condition);
            Global.a = 1;
        } }
        rule("watch") { event { Ongoing - Global; } conditions { Global.a == 1; } actions {
            Big Message(All Players(All Teams), Custom String("on"));
        } }"#,
    ));
    // 0.1 s is 7 ticks; 0.5 s is 32.
    assert_eq!(
        log(&o),
        [
            "7: Big Message({Player 0, Player 1, Player 2, Player 3}, on)",
            "71: Big Message({Player 0, Player 1, Player 2, Player 3}, on)"
        ]
    );
}

#[test]
fn abort_when_false_stops_a_waiting_rule() {
    let o = run(&prog(
        r#"rule("flip") { event { Ongoing - Global; } actions {
            Global.a = 1;
            Wait(0.2, Ignore Condition);
            Global.a = 0;
        } }
        rule("waits") { event { Ongoing - Global; } conditions { Global.a == 1; } actions {
            Wait(1, Abort When False);
            Global.b = 1;
        } }"#,
    ));
    assert_eq!(global(&o, "b"), "0");
}

#[test]
fn each_player_rules_and_player_variables() {
    let o = run(&prog(
        r#"rule("each") { event { Ongoing - Each Player; Team 2; All; } actions {
            Event Player.p = Slot Of(Event Player) + 10;
            Modify Global Variable(a, Append To Array, Event Player);
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{Player 2, Player 3}");
    let p: Vec<String> = o.players.iter().map(|vars| vars[0].1.to_string()).collect();
    assert_eq!(p, ["0", "0", "10", "11"]);
}

#[test]
fn subroutines_share_the_event_player() {
    let o = run(&prog(
        r#"rule("each") { event { Ongoing - Each Player; All; Slot 1; } actions {
            Call Subroutine(sub);
            Start Rule(sub, Do Nothing);
        } }
        rule("sub") { event { Subroutine; sub; } actions {
            Modify Global Variable(a, Append To Array, Event Player);
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{Player 1, Player 3, Player 1, Player 3}");
}

#[test]
fn a_loop_without_a_wait_stops_the_run() {
    let o = run(&prog(
        r#"rule("spin") { event { Ongoing - Global; } actions {
            While(True);
                Global.a += 1;
            End;
        } }"#,
    ));
    assert_eq!(o.stop, Some(Stop::ActionLimit { tick: 0 }));
}

#[test]
fn loop_restarts_and_costs_are_counted() {
    let o = run(&prog(
        r#"rule("tick") { event { Ongoing - Global; } actions {
            Global.a += 1;
            Wait(0.016, Ignore Condition);
            Loop;
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "200");
    // Three actions per tick, the first tick two (no `Loop` yet).
    assert_eq!(o.cost.actions, 3 * 200 - 1);
    assert_eq!(o.cost.peak_actions, 3);
}

#[test]
fn profiles_count_each_action_list_entry() {
    let src = prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            For Global Variable(a, 0, 3, 1);
                If(Global.a == 1);
                    Global.b += 1;
                Else;
                    Global.c += 1;
                End;
            End;
        } }
        rule("off") { event { Ongoing - Global; } actions { Global.b = 5; } }"#,
    );
    let mut d = Diagnostics::new();
    let mut p = parse_workshop(&src, 0, &mut d);
    p.rules[1].disabled = true;
    let (_, prof) = profile(
        &p,
        &Config {
            ticks: 10,
            ..Config::default()
        },
    );
    // For, If, b += 1, Else, c += 1, End, End.
    // `Else` runs when the `If` branch ends (jumping past `End`).
    assert_eq!(prof.counts[0], [1, 3, 1, 1, 2, 2, 3]);
    assert!(prof.counts[1].is_empty());
    let size: usize = p.rules[0].actions.iter().map(flat_size).sum();
    assert_eq!(size, prof.counts[0].len());
}

#[test]
fn unmodelled_values_are_deterministic_but_change_over_time() {
    let src = prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Ultimate Charge Percent(Value In Array(All Players(All Teams), 0));
            Global.b = Ultimate Charge Percent(Value In Array(All Players(All Teams), 0));
            Wait(1, Ignore Condition);
            Global.c = Ultimate Charge Percent(Value In Array(All Players(All Teams), 0));
        } }"#,
    );
    let (x, y) = (run(&src), run(&src));
    assert_eq!(global(&x, "a"), global(&x, "b"));
    assert_eq!(global(&x, "a"), global(&y, "a"));
    assert_ne!(global(&x, "a"), global(&x, "c"));
}

#[test]
fn actions_change_the_world() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Health(Value In Array(All Players(All Teams), 1));
            Damage(Value In Array(All Players(All Teams), 1), Null, 30);
            Teleport(Value In Array(All Players(All Teams), 1), Vector(3, 4, 0));
            Global.b = Health(Value In Array(All Players(All Teams), 1));
            Global.c = Distance Between(Value In Array(All Players(All Teams), 1), Vector(0, 0, 0));
            Kill(Value In Array(All Players(All Teams), 1), Null);
            Global.d = Count Of(All Living Players(All Teams));
            Resurrect(Value In Array(All Players(All Teams), 1));
            Heal(Value In Array(All Players(All Teams), 1), Null, 500);
            Global.e = Normalized Health(Value In Array(All Players(All Teams), 1));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "200");
    assert_eq!(global(&o, "b"), "170");
    assert_eq!(global(&o, "c"), "5");
    assert_eq!(global(&o, "d"), "3");
    assert_eq!(global(&o, "e"), "1");
}

fn differ(a: &str, b: &str) -> Option<String> {
    compare::difference(&run(&prog(a)), &run(&prog(b)))
}

#[test]
fn string_functions_are_computed() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = String Split(Custom String("x0y0z"), First Of(Null));
            Global.b = String Slice(Custom String("hello"), 1, 3);
            Global.c = Custom String("{0}{1}", Char In String(Empty Array, False), Index Of String Char(Custom String("abc"), Custom String("c")));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{x, y, z}");
    assert_eq!(global(&o, "b"), "ell");
    assert_eq!(global(&o, "c"), "2");
}

#[test]
fn comparison_ignores_what_the_game_cannot_see() {
    let rule = |body: &str| {
        format!(r#"rule("r") {{ event {{ Ongoing - Global; }} actions {{ {body} }} }}"#)
    };
    // A variable ending as 0 or null.
    assert_eq!(
        differ(&rule("Global.a = 0;"), &rule("Global.a = Null;")),
        None
    );
    // A hidden outline's colour; one player or the list of just them.
    let outline = |c: &str| {
        rule(&format!(
            "Start Forcing Player Outlines(All Players(All Teams), All Players(All Teams), False, {c}, Default);"
        ))
    };
    assert_eq!(differ(&outline("Color(White)"), &outline("Null")), None);
    let text = |to: &str| {
        rule(&format!(
            "Create In-World Text({to}, Custom String(\"a\"), Vector(0, 0, 0), 1, Do Not Clip, Visible To Position and String, Color(White), Default Visibility);"
        ))
    };
    assert_eq!(
        differ(&text("Host Player"), &text("Array(Host Player)")),
        None
    );
    // But a shown outline's colour, and a different text, are seen.
    let shown = rule(
        "Start Forcing Player Outlines(All Players(All Teams), All Players(All Teams), True, Color(White), Default);",
    );
    let shown_null = rule(
        "Start Forcing Player Outlines(All Players(All Teams), All Players(All Teams), True, Null, Default);",
    );
    assert!(differ(&shown, &shown_null).is_some());
    let msg = |t: &str| {
        rule(&format!(
            "Small Message(All Players(All Teams), Custom String(\"{t}\"));"
        ))
    };
    let d = differ(&msg("a"), &msg("b")).unwrap();
    assert!(d.contains("argument 1"), "{d}");
}

#[test]
fn runs_cut_off_in_the_same_tick_compare_up_to_it() {
    // Both loop forever in tick 0; one spends an extra action per turn.
    let a = r#"rule("r") { event { Ongoing - Global; } actions {
        While(True); Small Message(All Players(All Teams), 1); End; } }"#;
    let b = r#"rule("r") { event { Ongoing - Global; } actions {
        While(True); Global.c = 1; Small Message(All Players(All Teams), 1); End; } }"#;
    assert_eq!(differ(a, b), None);
}

#[test]
fn abort_in_a_subroutine_returns_to_the_caller() {
    // Check Q3, in game: the caller goes on after the call (q3 = 11).
    let o = run(&prog(
        r#"rule("caller") { event { Ongoing - Global; } actions {
            Call Subroutine(sub);
            Global.a += 10;
        } }
        rule("sub") { event { Subroutine; sub; } actions {
            Global.a = 1;
            Abort;
            Global.a = 2;
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "11");
}
