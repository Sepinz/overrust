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
            ..Config::from_start()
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
            Wait(0.016, Ignore Condition);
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
        ["1: Small Message({Player 0, Player 1, Player 2, Player 3}, 4 and 3.50)"]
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
    assert_eq!(global(&o, "a"), "{0, Player 2, Player 3}");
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
    // Each player's called run, then the started one, right after the turn
    // that started it (`sched.start-rule`; not read for player rules).
    assert_eq!(
        global(&o, "a"),
        "{0, Player 1, Player 1, Player 3, Player 3}"
    );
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
fn a_stop_in_a_resumed_wait_counts_the_tick() {
    // The loop runs after a wait, so it starts in the resume phase
    // (`Order::ResumedFirst`): the stopping tick's actions are its peak.
    let o = run(&prog(
        r#"rule("spin") { event { Ongoing - Global; } actions {
            Wait(0.1, Ignore Condition);
            While(True);
                Global.a += 1;
            End;
        } }"#,
    ));
    assert!(
        matches!(o.stop, Some(Stop::ActionLimit { tick }) if tick > 0),
        "{:?}",
        o.stop
    );
    assert!(o.cost.peak_actions > 100, "{}", o.cost.peak_actions);
}

#[test]
fn a_conditional_wait_checks_its_condition_before_it_resumes() {
    // Both waits end in the same tick; `main`, listed first and ignoring
    // its condition, resumes first and makes `w`'s condition false: `w`
    // (Abort When False) is aborted in its pass, not resumed.
    let src = prog(
        r#"rule("main") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Global.c = 1;
        } }
        rule("w") { event { Ongoing - Global; } conditions { Global.c == 0; } actions {
            Wait(0.5, Abort When False);
            Global.a = 1;
        } }"#,
    );
    assert_eq!(global(&run(&src), "a"), "0");
}

#[test]
fn a_player_out_of_the_filter_does_not_resume() {
    // `p` runs for Zenyatta (from tick 1: the first pass has no player to
    // force). In the tick its waits end, `g` (listed
    // first, its wait ending too) makes the players Ana before they
    // resume: their instances end instead, as when listed (A22c).
    let src = prog(
        r#"rule("g") { event { Ongoing - Global; } actions {
            Wait(0.016, Ignore Condition);
            Start Forcing Player To Be Hero(All Players(All Teams), Hero(Zenyatta));
            Wait(0.5, Ignore Condition);
            Start Forcing Player To Be Hero(All Players(All Teams), Hero(Ana));
        } }
        rule("p") { event { Ongoing - Each Player; All; Zenyatta; } actions {
            Wait(0.5, Ignore Condition);
            Global.a += 1;
        } }"#,
    );
    let cfg = Config {
        ticks: 200,
        scripted: true,
        ..Config::from_start()
    };
    assert_eq!(global(&run_cfg(&src, &cfg), "a"), "0");
    // Without the change of hero, every player's instance resumes.
    let kept = src.replace("Hero(Ana)", "Hero(Zenyatta)");
    assert_eq!(global(&run_cfg(&kept, &cfg), "a"), "4");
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
            ..Config::from_start()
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
            Wait(0.016, Ignore Condition);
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
    // Player 1 is Anran: 250 (heroes.ow, 2026-12-09).
    assert_eq!(global(&o, "a"), "250");
    assert_eq!(global(&o, "b"), "220");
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
        format!(
            r#"rule("r") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.016, Ignore Condition); {body} }} }}"#
        )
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
fn only_declared_state_is_compared_when_a_side_knows_it() {
    use crate::ir::VarScope::{Global, Player};
    let rule = |body: &str| {
        prog(&format!(
            r#"rule("r") {{ event {{ Ongoing - Global; }} actions {{ {body} }} }}"#
        ))
    };
    // `b` is a slot the compiler reuses (a parameter, a pooled slot): the
    // builds leave different values in it; `a` and `p` are declared.
    let x = run(&rule("Global.a = 1; Global.b = 2;"));
    let y = run(&rule("Global.a = 1; Global.b = 3;"));
    let decl = [(Global, "a".to_string()), (Player, "p".to_string())];
    let d = compare::difference_declared(&x, &y, [None, None]).unwrap();
    assert!(d.contains("global `b`"), "{d}");
    // One side's declarations are enough, and both sides' must agree.
    for declared in [
        [Some(&decl[..]), None],
        [None, Some(&decl[..])],
        [Some(&decl[..]); 2],
    ] {
        assert_eq!(compare::difference_declared(&x, &y, declared), None);
    }
    let both_b = [(Global, "b".to_string())];
    assert_eq!(
        compare::difference_declared(&x, &y, [Some(&decl[..]), Some(&both_b[..])]),
        None
    );
    assert!(compare::difference_declared(&x, &y, [Some(&both_b[..]); 2]).is_some());
    // A declared variable still differs, by scope as well as name.
    let z = run(&rule("Global.a = 4; Global.b = 2;"));
    let d = compare::difference_declared(&x, &z, [Some(&decl[..]), None]).unwrap();
    assert!(d.contains("global `a` ends as 1 and 4"), "{d}");
    let player_a = [(Player, "a".to_string())];
    assert_eq!(
        compare::difference_declared(&x, &z, [Some(&player_a[..]), None]),
        None
    );
    // A compiler temporary is left out with or without declarations.
    let t = |v: &str| run(&rule(&format!("Global.a = {v};")));
    let vars = "variables { global: 0: _tmp0 }\n";
    let tmp = |v: &str| {
        run(&format!(
            "{vars}rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Global._tmp0 = {v}; }} }}"
        ))
    };
    assert_eq!(compare::difference(&tmp("1"), &tmp("2")), None);
    assert!(compare::difference(&t("1"), &t("2")).is_some());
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

/// The identifiers of what a run relied on, most doubtful first.
/// What a run relied on, but for the order of player lists: these tests
/// name players by their place in `All Players` (`reliance_tests.rs` tests
/// that entry).
fn relied(o: &Outcome) -> Vec<String> {
    o.reliance
        .items
        .iter()
        .map(fidelity::Relied::id)
        .filter(|id| id != "world.player-order")
        .collect()
}

fn relies_on(o: &Outcome, id: &str) -> bool {
    relied(o).iter().any(|r| r == id)
}

#[test]
fn a_modelled_program_relies_on_nothing() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(0.016, Ignore Condition);
            Global.a = Array(3, 1, 2);
            Global.a[1] = 1 == 2;
            Global.b = Value In Array(Global.a, 2) + 1;
            Wait(0.5, Ignore Condition);
            Global.c = Global.b == 3;
        } }"#,
    ));
    assert_eq!(relied(&o), Vec::<String>::new());
    assert!(!o.reliance.is_doubtful());
    assert_eq!(o.reliance.line(4), None);
}

#[test]
fn near_equal_numbers_rely_on_the_tolerance() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = 1 == 1.0005;
            Global.b = 1 != 1.0005;
            Global.c = 1 == 1.5;
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "False");
    assert_eq!(relied(&o), ["num.eq-tolerance"]);
    assert_eq!(o.reliance.items[0].count, 2);
    assert!(o.reliance.is_doubtful());
}

#[test]
fn equality_holds_check_a16() {
    // Measured in game 2026-12-01 (check A16), from variables so nothing
    // folds: `1 + 0.00001 == 1` is True, though the two are different
    // 32-bit numbers. The others are equal 32-bit numbers.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.c = 0.00001;
            Global.a = Array(0.5 / 0.7 == 0.71428573, 16777216 + 1 == 16777216, 1 + Global.c == 1);
            Global.b = Array(1 + Global.c != 1, 1 == 1.0005);
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{True, True, True}");
    assert_eq!(global(&o, "b"), "{False, False}");
    // Where the band ends is known only to a hair, and only at 1 (num-b.ow
    // Q9): each comparison in it is reported.
    assert_eq!(relied(&o), ["num.eq-tolerance"]);
    assert_eq!(o.reliance.items[0].count, 3);
}

#[test]
fn array_searches_and_vectors_use_the_same_equality() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.c = 0.00001;
            Global.a = Array(Array Contains(Array(3, 1), 1 + Global.c), Index Of Array Value(Array(3, 1), 1 + Global.c));
            Global.b = Array(Vector(1, 0, 0) == Vector(1 + Global.c, 0, 0), Remove From Array(Array(1, 2), 1 + Global.c));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{True, 1}");
    assert_eq!(global(&o, "b"), "{True, {2}}");
    assert_eq!(relied(&o), ["num.eq-tolerance"]);
    assert_eq!(o.reliance.items[0].count, 4);
}

#[test]
fn measured_arithmetic_relies_on_nothing() {
    // Checks I1 (-7 % 3 is -1), A5 (by zero is 0), I3 (sqrt(-4) is 0), A17
    // (a negative base gives 0), X8 (halves round away from zero), A11
    // (True is 1 in arithmetic), I2 (32-bit sums).
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(Modulo(-7, 3), Divide(7, 0), Modulo(7, 0), Square Root(-4), Raise To Power(-2, 2));
            Global.b = Array(Round To Integer(-2.5, To Nearest), Add(True, 1), Add(16777216, 1));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{-1, 0, 0, 0, 0}");
    assert_eq!(global(&o, "b"), "{-3, 2, 16777216}");
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn the_numerics_sitting_is_followed() {
    // numerics.ow, 2026-12-09: N2 0^0 is 0, N9 the absolute value of a
    // vector is its length, N5 a number below the least normal 32-bit one
    // is flushed to 0 (scaled back up it stays 0).
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.c = 0.00000000000000000001;
            Global.a = Array(Raise To Power(0, 0), Absolute Value(Vector(-3, 4, 0)), Absolute Value(-2));
            Global.b = Multiply(Multiply(Multiply(Global.c, Global.c), 10000000000000000000000000000000000000000), 1);
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{0, 5, 2}");
    assert_eq!(global(&o, "b"), "0");
    // One subnormal result was seen; the flush of every other is derived
    // from it, so it stays reported.
    assert_eq!(relied(&o), ["num.subnormal"]);
}

#[test]
fn unmeasured_arithmetic_is_reported() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(Modulo(7, -3), Arcsine In Degrees(2), Raise To Power(10, 39));
            Global.b = Array(Add(Array(5), 1));
        } }"#,
    ));
    // Truncated modulo; an array is its first element (e26.ow N1). The game's arcsine of 2 is 89.99982, shown 90.00 (n-ledger.ow
    // N3, 2026-12-12) and a result beyond the ceiling is M, shown
    // 100000000 (N4); what M is, is not measured (`num.ceiling-value`).
    assert_eq!(global(&o, "a"), "{1, 90.00, 100000000}");
    assert_eq!(global(&o, "b"), "{6}");
    let mut ids = relied(&o);
    ids.sort();
    assert_eq!(
        ids,
        [
            "num.ceiling-value",
            "num.coercion-read",
            "num.modulo-negative-divisor",
            "num.overflow",
            "num.trig-domain"
        ]
    );
}

#[test]
fn ordered_comparisons_take_the_equality_band() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.c = 0.00001;
            Global.a = Array(1 < 1 + Global.c, 1 >= 1 + Global.c, 1000 < 1000 + 100 * Global.c * 10, 1 < 2);
            Global.b = Array(1 + Global.c <= 1, 1 + Global.c > 1);
        } }"#,
    ));
    // numerics.ow N8, 2026-12-09: `1 < 1.00001` False, `1 >= 1.00001`
    // True (measured). Check X9: `1000 < 1000.01` True, as the band is
    // absolute. Within the band the numbers are equal, so the band's size
    // is what the verdicts rest on.
    assert_eq!(global(&o, "a"), "{False, True, True, True}");
    // `<=` and `>` are derived from the two measured, not seen.
    assert_eq!(global(&o, "b"), "{True, False}");
    assert_eq!(relied(&o), ["num.eq-tolerance"]);
}

#[test]
fn the_equality_band_is_absolute() {
    // Check X9, 2026-12-09: `1000 + 0.01 == 1000` False (a band relative
    // to the larger number would hold it), `1 + 0.0001 == 1` False;
    // check A16: `1 + 0.00001 == 1` True.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.c = 0.00001;
            Global.a = Array(1000 == 1000 + 1000 * Global.c, 1 == 1 + 10 * Global.c, 1 == 1 + Global.c, 1000 != 1000 + 1000 * Global.c);
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{False, False, True, True}");
}

#[test]
fn a_fractional_index_rounds_to_the_nearest() {
    // numerics.ow N12, 2026-12-09: index 1.5 read index 2. Halves round away
    // from zero, as Round To Integer; a write is rounded as a read is, not
    // measured.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(10, 20, 30, 40);
            Global.b = Array(Value In Array(Global.a, 1.5), Value In Array(Global.a, 1.4), Value In Array(Global.a, 2.6));
            Global.a[0.5] = 7;
        } }"#,
    ));
    assert_eq!(global(&o, "b"), "{30, 20, 40}");
    assert_eq!(global(&o, "a"), "{10, 7, 30, 40}");
    let mut ids = relied(&o);
    ids.sort();
    assert_eq!(ids, ["array.fractional-index", "array.fractional-write"]);
}

#[test]
fn unmeasured_array_operations_are_reported() {
    // A slice past its bounds, a search of arrays (measured since
    // 2026-12-12: the game flattens), and an array of arrays holding more
    // than 1,000 numbers in fewer than 1,000 rows.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array Slice(Array(10, 20, 30, 40), -1, 2);
            Global.b = Index Of Array Value(Array(Array(1, 2), Array(5, 6)), Array(5, 6));
            Global.c = Mapped Array(Array(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20),
                Array(Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element, Current Array Element, Current Array Element, Current Array Element, Current Array Element,
                      Current Array Element));
        } }"#,
    ));
    // A slice is the part of [start, start + length) inside the array
    // (arrays.ow R5, 2026-12-09, derived for other starts); the simulator's
    // choices: only rows counted against the limit (20 rows of 51 numbers,
    // 1,020 in all, kept). The row [5, 6] is found at 2: `Index Of Array
    // Value` looks for its first element in the flat [1, 2, 5, 6] (n-ledger.ow
    // R4a, `array.index-of-flat`).
    assert_eq!(global(&o, "a"), "{10}");
    assert_eq!(global(&o, "b"), "2");
    let mut ids = relied(&o);
    ids.sort();
    assert_eq!(
        ids,
        [
            "array.index-of-flat",
            "array.nested-cap",
            "array.slice-bounds"
        ]
    );
}

#[test]
fn a_slice_keeps_the_part_inside_the_array() {
    // arrays.ow R5, 2026-12-09: of 4 elements, slice(-1, 2) has 1, slice(2,
    // 10) has 2, slice(1.5, 1) begins at index 2. arrays.ow Q8d,
    // 2026-12-13: a length of 1.5 is 2.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(10, 20, 30, 40);
            Global.b = Array(Count Of(Array Slice(Global.a, -1, 2)), Count Of(Array Slice(Global.a, 2, 10)), First Of(Array Slice(Global.a, 1.5, 1)), Count Of(Array Slice(Global.a, -5, 2)));
            Global.c = Array Slice(Global.a, 1, 1.5);
        } }"#,
    ));
    assert_eq!(global(&o, "b"), "{1, 2, 30, 0}");
    assert_eq!(global(&o, "c"), "{20, 30}");
    let mut ids = relied(&o);
    ids.sort();
    assert_eq!(ids, ["array.slice-bounds", "array.slice-count"]);
}

#[test]
fn measured_array_operations_rely_on_nothing() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array Slice(Array(10, 20, 30, 40), 1, 2);
            Global.b = Index Of Array Value(Array(4, 5, 6), 5);
            Global.c = Array(Array(1, 2), Array(3));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{20, 30}");
    assert!(relied(&o).is_empty(), "{:?}", relied(&o));
}

#[test]
fn unchecked_array_indices_are_reported() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(1);
            Global.a[3] = 2;
            Global.b = Value In Array(Global.a, -1);
            Global.c = Value In Array(Global.a, 0.5);
            Global.a[-2] = 5;
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{1, 0, 0, 2}");
    let mut ids = relied(&o);
    ids.sort();
    assert_eq!(
        ids,
        [
            "array.fractional-index",
            "array.negative-index",
            "array.negative-write-other",
            "array.set-past-end"
        ]
    );
    let neg = o
        .reliance
        .items
        .iter()
        .find(|r| r.id() == "array.negative-index")
        .unwrap();
    // One read (measured: numerics.ow N12); the write has its own entry.
    assert_eq!(neg.count, 1);
}

#[test]
fn a_write_past_the_cap_and_a_runaway_loop_are_assumptions() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions { Global.a[65536] = 1; } }"#,
    ));
    assert!(relies_on(&o, "array.write-cap"), "{:?}", relied(&o));
    let o = run(&prog(
        r#"rule("spin") { event { Ongoing - Global; } actions {
            While(True);
                Global.a += 1;
            End;
        } }"#,
    ));
    assert_eq!(relied(&o), ["sched.action-cap"]);
    // Assumed only: a strict test run accepts it.
    assert!(!o.reliance.is_doubtful());
}

#[test]
fn unmodelled_values_and_ignored_actions_are_reported() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Ultimate Charge Percent(Value In Array(All Players(All Teams), 0));
            Set Status(All Players(All Teams), Null, Frozen, 1);
        } }"#,
    ));
    let ids = relied(&o);
    assert_eq!(ids.len(), 2, "{ids:?}");
    // Ignored actions (contradicted) sort before unmodelled values (unknown).
    assert!(ids[0].starts_with("ignored:"), "{ids:?}");
    assert!(ids[1].starts_with("oracle:"), "{ids:?}");
    let line = o.reliance.line(4).unwrap();
    assert!(line.starts_with("rests on 1 contradicted"), "{line}");
}

#[test]
fn a_kill_relies_on_player_died_only_when_a_rule_listens() {
    let kill = r#"rule("k") { event { Ongoing - Global; } actions {
            Wait(0.1, Ignore Condition);
            Kill(Value In Array(All Players(All Teams), 1), Null);
        } }"#;
    let o = run(&prog(kill));
    assert!(!relies_on(&o, "event.kill-death"), "{:?}", relied(&o));
    let o = run(&prog(&format!(
        r#"{kill}
        rule("d") {{ event {{ Player Died; All; All; }} actions {{
            Modify Global Variable(a, Append To Array, Event Player);
        }} }}"#
    )));
    // The 0 of a variable never set stays in front (E34).
    assert_eq!(global(&o, "a"), "{0, Player 1}");
    assert!(relies_on(&o, "event.kill-death"), "{:?}", relied(&o));
    // The dead player comes back after the assumed respawn time.
    let o = run_cfg(
        &prog(kill),
        &Config {
            ticks: 700,
            ..Config::from_start()
        },
    );
    assert!(relies_on(&o, "world.respawn-time"), "{:?}", relied(&o));
}

#[test]
fn the_join_tick_and_synthetic_events_are_reported() {
    // The global rule's first pass comes before every player rule
    // (measured, `s1-init-order`): nothing to report.
    let o = run(&prog(
        r#"rule("g") { event { Ongoing - Global; } actions { Global.a = 1; } }
        rule("p") { event { Ongoing - Each Player; All; All; } actions { Global.b = Global.a; } }"#,
    ));
    assert_eq!(global(&o, "b"), "1");
    assert_eq!(relied(&o), Vec::<String>::new());
    // Its second pass, in tick 1, writes what the player rule read in the
    // tick the players joined: the join tick decides.
    let o = run(&prog(
        r#"rule("g") { event { Ongoing - Global; } actions { Wait(0.016, Ignore Condition); Global.a = 1; } }
        rule("p") { event { Ongoing - Each Player; All; All; } actions { Global.b = Global.a; } }"#,
    ));
    assert_eq!(relied(&o), ["sched.join-tick"]);
    let o = run(&prog(
        r#"rule("p") { event { Ongoing - Each Player; All; All; } actions { Global.b = 1; } }"#,
    ));
    assert_eq!(relied(&o), Vec::<String>::new());
    let o = run(&prog(
        r#"rule("hit") { event { Player Dealt Damage; All; All; } actions { Global.a += 1; } }"#,
    ));
    assert_eq!(relied(&o), ["event.synthetic"]);
}

#[test]
fn restart_when_true_does_not_restart_a_waiting_event_rule() {
    // Player 1 dies at 0.1 s while `a` is 1; the death rule waits 1 s. Its
    // condition goes false at 0.3 s and true again at 0.5 s: an event rule
    // is not restarted (schedule.ow Q3, 2026-12-09), so `b` counts one
    // start and `c` one finish.
    let o = run(&prog(
        r#"rule("k") { event { Ongoing - Global; } actions {
            Global.a = 1;
            Wait(0.1, Ignore Condition);
            Kill(Value In Array(All Players(All Teams), 1), Null);
            Wait(0.2, Ignore Condition);
            Global.a = 0;
            Wait(0.2, Ignore Condition);
            Global.a = 1;
        } }
        rule("d") { event { Player Died; All; All; } conditions { Global.a == 1; } actions {
            Modify Global Variable(b, Add, 1);
            Wait(1, Restart When True);
            Modify Global Variable(c, Add, 1);
        } }"#,
    ));
    assert_eq!(global(&o, "b"), "1");
    assert_eq!(global(&o, "c"), "1");
    // Recorded once, for the one rise at 0.5 s, not every tick of the wait.
    let item = o
        .reliance
        .items
        .iter()
        .find(|i| i.id() == "sched.restart-event-rule")
        .unwrap_or_else(|| panic!("{:?}", relied(&o)));
    assert_eq!(item.count, 1);
}

#[test]
fn rule_order_is_reported_only_where_global_and_player_rules_share_a_variable() {
    // Disjoint variables from the first tick on: no order to report.
    let o = run(&prog(
        r#"rule("g") { event { Ongoing - Global; } actions { Global.a = 1; } }
        rule("p") { event { Ongoing - Each Player; All; All; } actions { Global.b = 1; } }"#,
    ));
    assert_eq!(relied(&o), Vec::<String>::new());
    // Both read the same variable: reading commutes.
    let o = run(&prog(
        r#"rule("g") { event { Ongoing - Global; } actions { Global.b = Global.c; } }
        rule("p") { event { Ongoing - Each Player; All; All; } actions { Event Player.p = Global.c; } }"#,
    ));
    assert_eq!(relied(&o), Vec::<String>::new());
    // Later: the global rule writes what a player rule's condition reads,
    // in the same tick.
    let o = run(&prog(
        r#"rule("g") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Global.a = 1;
        } }
        rule("p") { event { Ongoing - Each Player; All; All; } conditions { Global.a == 1; } actions {
            Event Player.p = 1;
        } }"#,
    ));
    assert_eq!(relied(&o), ["sched.order-mixed"]);
    // A player rule writes another player's variable a global rule reads.
    let o = run(&prog(
        r#"rule("g") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Global.b = Value In Array(All Players(All Teams), 0).p;
        } }
        rule("p") { event { Ongoing - Each Player; All; All; } actions {
            Wait(0.5, Ignore Condition);
            Value In Array(All Players(All Teams), 0).p = Slot Of(Event Player);
        } }"#,
    ));
    assert_eq!(relied(&o), ["sched.order-mixed"]);
}

#[test]
fn a_rule_started_by_a_rise_the_game_samples_is_reported() {
    let teleport = r#"rule("g") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Teleport(Value In Array(All Players(All Teams), 0), Vector(100, 0, 0));
        } }"#;
    let watcher = |cond: &str| {
        format!(
            r#"{teleport}
            rule("p") {{ event {{ Ongoing - Each Player; All; All; }} conditions {{ {cond}; }} actions {{
                Event Player.p = 1;
            }} }}"#
        )
    };
    // Rises on Position Of: the game saw 0.24 of them (check A20).
    let o = run(&prog(&watcher(
        "X Component Of(Position Of(Event Player)) > 50",
    )));
    assert_eq!(o.players[0][0].1.to_string(), "1");
    assert_eq!(relied(&o), ["cond.sampled"]);
    // True at the first check: seen when the rule is first checked.
    let o = run(&prog(&watcher(
        "X Component Of(Position Of(Event Player)) > -50",
    )));
    assert_eq!(relied(&o), Vec::<String>::new());
    // Update Every Frame: the game saw 0.99 of the rises.
    let o = run(&prog(&watcher(
        "X Component Of(Update Every Frame(Position Of(Event Player))) > 50",
    )));
    assert_eq!(relied(&o), Vec::<String>::new());
    // Other values that change without an event: not measured.
    let o = run(&prog(
        r#"rule("t") { event { Ongoing - Global; } conditions { Total Time Elapsed > 1; } actions {
            Global.a = 1;
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "1");
    assert_eq!(relied(&o), ["cond.volatile"]);
}

#[test]
fn being_on_the_objective_changes_without_an_event() {
    // Where players stand decides it, every tick: not an on-change value.
    for cond in [
        "Is On Objective(Event Player) == True",
        "Count Of(All Players On Objective(All Teams)) > 0",
        "Count Of(All Players Not On Objective(All Teams)) > 0",
        "Number Of Players On Objective(All Teams) > 0",
    ] {
        let mut d = Diagnostics::new();
        let p = parse_workshop(
            &prog(&format!(
                "rule(\"t\") {{ event {{ Ongoing - Each Player; All; All; }} conditions {{ {cond}; }} actions {{ Global.a = 1; }} }}"
            )),
            0,
            &mut d,
        );
        assert!(!d.has_errors(), "{cond}: {:?}", d.list);
        let s = onchange::Sampling::of(&p, eval::ops(), &p.rules[0].conditions);
        assert!(matches!(s, onchange::Sampling::Unmeasured), "{cond}");
    }
}

#[test]
fn a_player_given_as_a_point_moves_but_the_registered_count_stays() {
    // `Distance Between(Event Player, p)` reads where the player stands, as
    // `Position Of` does, so a run records it as sampled. The on-change
    // counts are the registered measure (T1) and are KNOWN to miss it: they
    // charge the first check only. Do not "fix" them here: that moves
    // registered figures (+7.6% over the corpus). The corrected count is
    // `checked_every_tick`, for the opt-in fitted table only.
    let cfg = Config {
        ticks: 200,
        ..Config::default()
    };
    // `registered`: the checks charged, `None` for every one. Four players
    // join; `Host Player` is looked at again when one does.
    for (cond, sampled, registered, corrected) in [
        (
            "Distance Between(Event Player, Vector(0, 0, 0)) > 5",
            true,
            Some(4),
            true,
        ),
        (
            "Distance Between(Vector(0, 0, 0), Host Player) > 5",
            true,
            Some(10),
            true,
        ),
        // Two points that do not move.
        (
            "Distance Between(Global.b, Vector(0, 0, 0)) > 5",
            false,
            Some(4),
            false,
        ),
        // Counted every tick by the registered measure too.
        (
            "Distance Between(Position Of(Event Player), Global.b) > 5",
            true,
            None,
            false,
        ),
    ] {
        let src = prog(&format!(
            "rule(\"t\") {{ event {{ Ongoing - Each Player; All; All; }} conditions {{ {cond}; }} actions {{ Global.a += 1; }} }}"
        ));
        let mut d = Diagnostics::new();
        let p = parse_workshop(&src, 0, &mut d);
        assert!(!d.has_errors(), "{cond}: {:?}", d.list);
        let s = onchange::Sampling::of(&p, eval::ops(), &p.rules[0].conditions);
        assert_eq!(s != onchange::Sampling::OnChange, sampled, "{cond}");
        assert_eq!(onchange::checked_every_tick(&p), [corrected], "{cond}");
        let mut off = p.clone();
        off.rules[0].disabled = true;
        assert_eq!(onchange::checked_every_tick(&off), [false], "{cond}");
        let (o, _) = profile_on_change(&p, &cfg);
        let w = o.rules[0];
        assert!(w.condition_checks > 100, "{cond}: {w:?}");
        for n in [w.on_change, w.on_change_strict] {
            let checks = n.expect("counted").checks;
            assert_eq!(checks, registered.unwrap_or(w.condition_checks), "{cond}");
        }
    }
}

#[test]
fn a_distance_the_on_change_count_keeps_is_found() {
    // The strict count makes one check of each of the first five and then
    // none; in game such conditions cost load (S12, L2:S12_distance).
    for (cond, want) in [
        ("Distance Between(Global.a, Global.b) == -1", 1),
        (
            "Distance Between(Vector(Global.a, 2, 3), Vector(4, 5, 6)) == -1",
            1,
        ),
        ("(1 + Distance Between(Global.a, Global.b)) > 3", 1),
        (
            "Is Alive(Event Player) == (Distance Between(Global.a, Global.b) > 3)",
            1,
        ),
        // The fitted table charges every check (`checked_every_tick`).
        ("Distance Between(Event Player, Global.a) < 10", 0),
        // Counted every tick already.
        (
            "Distance Between(Position Of(Event Player), Global.a) < 10",
            0,
        ),
        (
            "Distance Between(Global.a, Global.b) < Total Time Elapsed",
            0,
        ),
        // No distance: unchanged sums and vectors cost nothing in game.
        ("Vector(Global.a, 2, 3) == Vector(4, 5, 6)", 0),
    ] {
        for (disabled, want) in [("", want), ("disabled ", 0)] {
            let mut d = Diagnostics::new();
            let p = parse_workshop(
                &prog(&format!(
                    "{disabled}rule(\"t\") {{ event {{ Ongoing - Each Player; All; All; }} conditions {{ {cond}; }} actions {{ Global.a = 1; }} }}"
                )),
                0,
                &mut d,
            );
            assert!(!d.has_errors(), "{cond}: {:?}", d.list);
            assert_eq!(onchange::unchanged_distances(&p), want, "{disabled}{cond}");
        }
    }
}

#[test]
fn the_alternative_rule_order_runs_player_rules_first() {
    // A later tick: in the first, the global rules' first pass comes before
    // any player rule in either schedule (measured, `s1-init-order`).
    let src = prog(
        r#"rule("g") { event { Ongoing - Global; } actions { Wait(0.5, Ignore Condition); Global.b = Global.a; } }
        rule("p") { event { Ongoing - Each Player; All; All; } actions { Wait(0.5, Ignore Condition); Global.a = 5; } }"#,
    );
    let o = run(&src);
    assert_eq!(global(&o, "b"), "0");
    let o = run_cfg(
        &src,
        &Config {
            ticks: 200,
            schedule: Schedule {
                order: Order::PlayersFirst,
                ..Schedule::from_start()
            },
            ..Config::from_start()
        },
    );
    assert_eq!(global(&o, "b"), "5");
}

#[test]
fn a_write_after_a_wait_starts_global_rules_before_player_rules() {
    // schedule.ow Q2 (2026-12-09, 2026-12-10): the main rule, listed last,
    // writes after a wait; the rules it starts, listed global, player,
    // global, ran global, global, player. Listed order runs them as listed,
    // the tick after the write.
    let src = prog(
        r#"rule("g1") { event { Ongoing - Global; } conditions { Global.a == 1; } actions {
            Modify Global Variable(c, Append To Array, 1);
        } }
        rule("p") { event { Ongoing - Each Player; All; All; } conditions { Global.a == 1; } actions {
            Modify Global Variable(c, Append To Array, 100);
        } }
        rule("g2") { event { Ongoing - Global; } conditions { Global.a == 1; } actions {
            Modify Global Variable(c, Append To Array, 2);
        } }
        rule("main") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Global.a = 1;
        } }"#,
    );
    assert_eq!(global(&run(&src), "c"), "{0, 1, 2, 100, 100, 100, 100}");
    let listed = Config {
        ticks: 200,
        schedule: Schedule {
            order: Order::Listed,
            ..Schedule::from_start()
        },
        ..Config::from_start()
    };
    assert_eq!(
        global(&run_cfg(&src, &listed), "c"),
        "{0, 1, 100, 100, 100, 100, 2}"
    );
}

#[test]
fn late_sampling_misses_a_rise_shorter_than_its_period() {
    // Every player is at x > 50 for one tick only.
    let src = prog(
        r#"rule("g") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Teleport(All Players(All Teams), Vector(100, 0, 0));
            Wait(0.016, Ignore Condition);
            Teleport(All Players(All Teams), Vector(0, 0, 0));
        } }
        rule("p") { event { Ongoing - Each Player; All; All; } conditions {
            X Component Of(Position Of(Event Player)) > 50;
        } actions {
            Event Player.p = 1;
        } }"#,
    );
    let saw = |o: &Outcome| {
        o.players
            .iter()
            .filter(|v| v[0].1.to_string() == "1")
            .count()
    };
    assert_eq!(saw(&run(&src)), 4);
    let late = Config {
        ticks: 200,
        schedule: Schedule {
            sample_every: LATE_SAMPLING_TICKS,
            ..Schedule::from_start()
        },
        ..Config::from_start()
    };
    // Each instance is re-checked at its own phase: one in four sees it.
    assert_eq!(saw(&run_cfg(&src, &late)), 1);
}

#[test]
fn count_of_a_value_that_is_not_an_array_is_0() {
    // nesting/t9 (2026-12-10): `Count Of(Host Player)` showed 0, not the 1
    // of an array of one; render.ow V7: `Count Of` of 7 and of Null showed
    // 0. `First Of` of a value is still the value: t7 (a number, 5) and t8
    // (a boolean, True) agreed with that.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(2, Ignore Condition);
            Global.a = Array(Count Of(Host Player), Count Of(7), Count Of(Null));
            Global.b = Array(5, 5, 5, 5, 5);
            Global.c = Array(First Of(Count Of(Global.b)), First Of(Count Of(Global.b) > 1));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{0, 0, 0}");
    assert_eq!(global(&o, "c"), "{5, True}");
    assert!(!relies_on(&o, "array.count-non-array"), "{:?}", relied(&o));
    // Other kinds are not measured: taken the same way, and reported.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Count Of(True);
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "0");
    assert!(relies_on(&o, "array.count-non-array"), "{:?}", relied(&o));
}

#[test]
fn indexing_a_value_that_is_not_an_array_is_reported() {
    // 0 is the empty array; any other value an array of itself (the launch
    // article's one-element rule). Neither is checked in game for indexing.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(Value In Array(0, 1), Value In Array(7, 0), Value In Array(7, 1));
            Global.b = 0;
            Global.b[2] = 5;
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "{0, 7, 0}");
    assert_eq!(global(&o, "b"), "{0, 0, 5}");
    assert!(relies_on(&o, "array.index-non-array"), "{:?}", relied(&o));
    // An array, indexed in range: nothing to report.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.b = Array(1, 2);
            Global.a = Value In Array(Global.b, 1);
            Global.b[0] = 5;
        } }"#,
    ));
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn a_profile_under_the_on_change_model_weighs_only_the_checks_made() {
    // `watch` reads `a`, written once at 0.5 s: under the on-change model
    // its conditions are checked at its first check and after that write,
    // not every tick; every tick they are checked 60 times.
    let src = prog(
        r#"rule("set") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Global.a = 1;
        } }
        rule("watch") { event { Ongoing - Global; }
            conditions { Global.a == 1; Global.b == 0; }
            actions { Global.c += 1; } }"#,
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    let cfg = Config {
        ticks: 60,
        ..Config::from_start()
    };
    let (every, all) = profile(&p, &cfg);
    let (on, changed) = profile_model(&p, &cfg, ConditionModel::OnChange);
    assert_eq!(log(&every), log(&on));
    assert_eq!(all.counts, changed.counts);
    assert_eq!(all.conditions[1][0].checks, 60);
    assert_eq!(changed.conditions[1][0].checks, 2);
    // The patterns: once `a == 1` false, once both true.
    let pats: Vec<(u32, u64)> = changed.patterns[1].iter().map(|(&k, &n)| (k, n)).collect();
    assert_eq!(pats, [(0b10, 1), (0b11, 1)]);
    assert_eq!(all.patterns[1].values().sum::<u64>(), 60);
}

#[test]
fn the_counts_on_change_are_the_profile_s() {
    // `--goal size` measures its budget with the lean profile: the same
    // outcome, cost under every condition model and counts.
    let src = prog(
        r#"rule("set") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Global.a = 1;
            Wait(0.25, Ignore Condition);
            Global.b = 2;
        } }
        rule("watch") { event { Ongoing - Global; }
            conditions { Global.a == 1; Global.b != 0; }
            actions { Global.c += 1; Global.d = Global.c * 2; } }
        rule("each") { event { Ongoing - Each Player; All; All; }
            conditions { Global.c > 0; }
            actions { Event Player.e += Global.d; } }"#,
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    let cfg = Config {
        ticks: 120,
        ..Config::from_start()
    };
    let (full, fp) = profile_on_change(&p, &cfg);
    let (lean, lp) = profile_counts_on_change(&p, &cfg);
    assert_eq!(log(&full), log(&lean));
    for m in [
        ConditionModel::EveryTick,
        ConditionModel::OnChange,
        ConditionModel::OnChangeStrict,
    ] {
        assert_eq!(full.cost.classes(m), lean.cost.classes(m), "{m:?}");
    }
    assert!(full.cost.classes(ConditionModel::OnChangeStrict).is_some());
    assert_eq!(fp.counts, lp.counts);
    assert!(lp.counts.iter().flatten().any(|&n| n > 0));
    assert_eq!(fp.seconds, lp.seconds);
    assert!(lp.patterns.is_empty() && lp.conditions.is_empty());
}

#[test]
fn a_marked_run_is_the_lean_profile_with_its_marks() {
    let src = prog(
        r#"rule("busy") { event { Ongoing - Global; } actions {
            Global.a += 1;
            Global.b = Global.a * 2;
            Wait(0.016, Ignore Condition);
            Loop;
        } }"#,
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    let cfg = Config {
        ticks: 600,
        ..Config::from_start()
    };
    let (lean, lp) = profile_counts_on_change(&p, &cfg);
    let (all, ap, marks) = profile_counts_on_change_marked(&p, &cfg, 10);
    assert_eq!(log(&all), log(&lean));
    assert_eq!(
        all.cost.classes(ConditionModel::OnChangeStrict),
        lean.cost.classes(ConditionModel::OnChangeStrict)
    );
    assert_eq!(ap.counts, lp.counts);
    // A mark every 10 ticks, what was done so far, which only grows.
    assert_eq!(marks.len(), 60);
    assert!(
        marks
            .iter()
            .enumerate()
            .all(|(i, m)| m.ticks == 10 * (i as u32 + 1))
    );
    assert!(
        marks
            .windows(2)
            .all(|w| w[0].actions < w[1].actions && w[0].values < w[1].values)
    );
    let last = marks.last().expect("marks");
    assert_eq!(last.actions, lean.cost.actions);
    assert_eq!(last.counts, lp.counts);
}

#[test]
fn a_tick_stops_on_work_before_the_action_cap_and_the_cap_stays_behind_it() {
    // Each turn of the loop is one action with many values: the
    // provisional budget stops the tick long before 50,000 actions.
    let src = prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Array(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
            While(True);
                Global.b = Count Of(Filtered Array(Global.a, Current Array Element > 3));
            End;
        } }"#,
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    let o = simulate(&p, &Config::from_start());
    assert!(
        matches!(o.stop, Some(Stop::WorkLimit { tick: 0 })),
        "{:?}",
        o.stop
    );
    assert!(o.cost.actions < 50_000, "{}", o.cost.actions);
    assert!(
        o.reliance
            .items
            .iter()
            .any(|r| r.id() == "sched.tick-budget"),
        "{:?}",
        o.reliance
    );
    // Without a budget, the cap stops it in the same tick.
    let capped = simulate(
        &p,
        &Config {
            tick_budget: None,
            ..Config::from_start()
        },
    );
    assert!(
        matches!(capped.stop, Some(Stop::ActionLimit { tick: 0 })),
        "{:?}",
        capped.stop
    );
}

#[test]
fn resurrecting_clears_the_pending_respawn() {
    // Respawns take 2 s here. Killed at 0.16 s, resurrected at 0.32 s,
    // killed again at 0.96 s: the respawn the first death scheduled (about
    // 2.2 s) must not bring the player back; the second death's comes at
    // about 3 s.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Set Respawn Max Time(Value In Array(All Players(All Teams), 1), 1);
            Wait(0.16, Ignore Condition);
            Kill(Value In Array(All Players(All Teams), 1), Null);
            Wait(0.16, Ignore Condition);
            Resurrect(Value In Array(All Players(All Teams), 1));
            Wait(0.64, Ignore Condition);
            Kill(Value In Array(All Players(All Teams), 1), Null);
            Wait(1.44, Ignore Condition);
            Global.a = Is Alive(Value In Array(All Players(All Teams), 1));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "False");
}

#[test]
fn teleporting_to_a_player_moves_to_their_position() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(0.016, Ignore Condition);
            Teleport(Value In Array(All Players(All Teams), 2), Vector(7, 0, 1));
            Teleport(Value In Array(All Players(All Teams), 1), Value In Array(All Players(All Teams), 2));
            Global.a = Distance Between(Value In Array(All Players(All Teams), 1), Vector(7, 0, 1));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "0");
    assert!(
        o.reliance
            .items
            .iter()
            .all(|r| r.id() != "world.teleport-player")
    );
}

#[test]
fn set_player_health_sets_health_within_the_pool() {
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(0.016, Ignore Condition);
            Set Player Health(Value In Array(All Players(All Teams), 1), 50);
            Global.a = Health(Value In Array(All Players(All Teams), 1));
            Set Player Health(Value In Array(All Players(All Teams), 1), 900);
            Global.b = Health(Value In Array(All Players(All Teams), 1));
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "50");
    assert_eq!(global(&o, "b"), "250");
    let ids: Vec<String> = o.reliance.items.iter().map(fidelity::Relied::id).collect();
    assert!(ids.iter().any(|i| i == "world.set-health"), "{ids:?}");
    assert!(ids.iter().any(|i| i == "world.hero-health"), "{ids:?}");
}

#[test]
fn a_respawn_max_time_shortens_the_respawn() {
    // Killed at 0.16 s with a 0.5 s maximum: alive again 2 s later, where
    // the 10 s of the test world would leave the player dead.
    let o = run_cfg(
        &prog(
            r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(0.016, Ignore Condition);
            Set Respawn Max Time(Value In Array(All Players(All Teams), 1), 0.5);
            Wait(0.16, Ignore Condition);
            Kill(Value In Array(All Players(All Teams), 1), Null);
            Wait(1.9, Ignore Condition);
            Global.b = Is Alive(Value In Array(All Players(All Teams), 1));
            Wait(0.2, Ignore Condition);
            Global.a = Is Alive(Value In Array(All Players(All Teams), 1));
        } }"#,
        ),
        &Config {
            ticks: 200,
            scripted: true,
            ..Config::from_start()
        },
    );
    assert_eq!(global(&o, "b"), "False");
    assert_eq!(global(&o, "a"), "True");
    let ids: Vec<String> = o.reliance.items.iter().map(fidelity::Relied::id).collect();
    assert!(ids.iter().any(|i| i == "world.respawn-settings"), "{ids:?}");
}

#[test]
fn disabled_respawning_keeps_a_player_dead_until_enabled() {
    let o = run_cfg(
        &prog(
            r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(0.016, Ignore Condition);
            Set Respawn Max Time(Value In Array(All Players(All Teams), 1), 1);
            Disable Built-In Game Mode Respawning(Value In Array(All Players(All Teams), 1));
            Kill(Value In Array(All Players(All Teams), 1), Null);
            Wait(3, Ignore Condition);
            Global.a = Is Alive(Value In Array(All Players(All Teams), 1));
            Enable Built-In Game Mode Respawning(Value In Array(All Players(All Teams), 1));
            Wait(2.2, Ignore Condition);
            Global.b = Is Alive(Value In Array(All Players(All Teams), 1));
        } }"#,
        ),
        &Config {
            ticks: 400,
            ..Config::from_start()
        },
    );
    assert_eq!(global(&o, "a"), "False");
    assert_eq!(global(&o, "b"), "True");
}

#[test]
fn damage_and_healing_follow_the_modifiers() {
    // Player 2 deals 50% damage, player 1 receives 200%: 30 damage from
    // player 2 takes 30 health. Healing received at 50% halves a heal, and
    // player 2, of the other team, has just hurt player 1: 0.7 of that.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Wait(0.016, Ignore Condition);
            Set Damage Dealt(Value In Array(All Players(All Teams), 2), 50);
            Set Damage Received(Value In Array(All Players(All Teams), 1), 200);
            Damage(Value In Array(All Players(All Teams), 1), Value In Array(All Players(All Teams), 2), 30);
            Global.a = Health(Value In Array(All Players(All Teams), 1));
            Set Healing Received(Value In Array(All Players(All Teams), 1), 50);
            Heal(Value In Array(All Players(All Teams), 1), Null, 40);
            Global.b = Health(Value In Array(All Players(All Teams), 1));
            Damage(Value In Array(All Players(All Teams), 0), Null, 30);
            Global.c = Health(Value In Array(All Players(All Teams), 0));
        } }"#,
    ));
    // Every default player's hero has 250 (heroes.ow).
    assert_eq!(global(&o, "a"), "220");
    assert_eq!(global(&o, "b"), "234");
    assert_eq!(global(&o, "c"), "220");
    let ids: Vec<String> = o.reliance.items.iter().map(fidelity::Relied::id).collect();
    assert!(ids.iter().any(|i| i == "world.damage-modifiers"), "{ids:?}");
    assert!(
        ids.iter().any(|i| i == "world.healing-modifiers"),
        "{ids:?}"
    );
}

#[test]
fn a_cut_by_the_cap_and_by_the_budget_in_one_tick_is_no_difference() {
    // Two programs whose tick work splits differently between actions
    // and values can be cut in the same tick by different limits.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions { Global.a = 1; } }"#,
    ));
    let with = |stop| Outcome {
        series: Vec::new(),
        stop: Some(stop),
        ..o.clone()
    };
    let (cap, budget) = (
        with(Stop::ActionLimit { tick: 5 }),
        with(Stop::WorkLimit { tick: 5 }),
    );
    assert_eq!(compare::difference(&cap, &budget), None);
    let later = with(Stop::WorkLimit { tick: 6 });
    assert!(compare::difference(&cap, &later).is_some());
}

fn bot_world() -> Config {
    Config {
        ticks: 200,
        bots: true,
        ..Config::from_start()
    }
}

// Slot 5, which no starting player holds: a bot made in the first pass in
// a player's slot gives way when the player joins.
const BOTS: &str = r#"rule("make") { event { Ongoing - Global; } actions {
        Create Dummy Bot(Hero(Ana), Team 1, 5, Vector(0, 0, 0), Vector(0, 0, 1));
        Wait(0.16, Ignore Condition);
        Global.a = Count Of(All Players(All Teams));
        Destroy All Dummy Bots;
        Wait(0.16, Ignore Condition);
        Global.c = Count Of(All Players(All Teams));
    } }
    rule("bot rule") { event { Ongoing - Each Player; All; All; }
        conditions { Is Dummy Bot(Event Player) == True; }
        actions { Global.b = 1; } }"#;

#[test]
fn in_the_bot_world_a_dummy_bot_joins_runs_its_rules_and_leaves() {
    let o = run_cfg(&prog(BOTS), &bot_world());
    assert_eq!(global(&o, "a"), "5");
    assert_eq!(global(&o, "b"), "1");
    assert_eq!(global(&o, "c"), "4");
    let ids: Vec<String> = o.reliance.items.iter().map(fidelity::Relied::id).collect();
    assert!(ids.iter().any(|i| i == "world.bot-behaviour"), "{ids:?}");
    assert!(
        !ids.iter().any(|i| i == "ignored:create_dummy_bot"),
        "{ids:?}"
    );
}

/// Every death counts twice: once by its `Player Died` rule (`d`) and
/// once by a rule on `Is Dead` (`e`). The bot (slot 4 of team 2, free at
/// the start) is killed twice, long after its respawn.
const BOT_DEATHS: &str = r#"variables { global: 0: bot player: 0: d 1: e }
    rule("make") { event { Ongoing - Global; } actions {
        Create Dummy Bot(Hero(Ana), Team 2, 4, Vector(0, 0, 0), Vector(0, 0, 1));
        Wait(10, Ignore Condition);
        Global.bot = Players In Slot(4, Team 2);
        Kill(Global.bot, Null);
        Wait(12, Ignore Condition);
        Kill(Global.bot, Null);
    } }
    rule("died") { event { Player Died; All; All; } actions {
        Modify Player Variable(Event Player, d, Add, 1);
    } }
    rule("dead") { event { Ongoing - Each Player; All; All; }
        conditions { Is Dead(Event Player) == True; }
        actions { Modify Player Variable(Event Player, e, Add, 1); } }"#;

fn pvar(o: &Outcome, k: usize, name: &str) -> f64 {
    let (_, v) = o.players[k].iter().find(|(n, _)| n == name).unwrap();
    v.to_string().parse().unwrap()
}

/// F2 (entity qualification, 2026-12-13): the stand-in world's random
/// deaths killed a dummy bot the program had made, and no `Player Died`
/// rule fired for it. Only actions kill a bot (`world.bot-behaviour`),
/// and every death in the bot world fires `Player Died`.
#[test]
fn in_the_bot_world_only_actions_kill_a_bot_and_every_death_fires_player_died() {
    let cfg = Config {
        ticks: 2000,
        death_period: 200,
        ..bot_world()
    };
    let o = run_cfg(BOT_DEATHS, &cfg);
    assert_eq!(o.players.len(), 5);
    for k in 0..o.players.len() {
        let (d, e) = (pvar(&o, k, "d"), pvar(&o, k, "e"));
        assert_eq!(d, e, "player {k}: died {d}, deaths seen {e}");
        if k < 4 {
            assert!(d > 0.0, "the world never killed player {k}");
        }
    }
    assert_eq!(pvar(&o, 4, "d"), 2.0, "the bot dies by its two kills only");
}

/// Row 2j D4 and D9 (2026-12-07): a player's `Player Joined Match` rules
/// run before its `Ongoing - Each Player` rules, wherever they are in the
/// list. In game an init on `Ongoing - Each Player` listed first wiped
/// what the join rule had set (D4 `0 0 0 0`), for the host at the start
/// and for a dummy bot.
const JOIN_THEN_EACH: &str = r#"rule("init") { event { Ongoing - Each Player; All; All; } actions {
        Event Player.p = Empty Array;
    } }
    rule("joined") { event { Player Joined Match; All; All; } actions {
        Event Player.p = Array(5, 7, 7, 6);
    } }"#;

fn host_p(o: &Outcome) -> String {
    o.players[0][0].1.to_string()
}

#[test]
fn each_player_rules_run_after_the_join_rules_at_the_start() {
    let o = run(&prog(JOIN_THEN_EACH));
    assert_eq!(host_p(&o), "{}");
    let scripted = Config {
        ticks: 200,
        scripted: true,
        ..Config::from_start()
    };
    let o = run_cfg(&prog(JOIN_THEN_EACH), &scripted);
    assert_eq!(host_p(&o), "{}");
    let o = run_cfg(&prog(JOIN_THEN_EACH), &bot_world());
    assert_eq!(host_p(&o), "{}");
}

#[test]
fn every_world_fires_player_joined_match_once_at_the_start() {
    // The join rule alone: it runs once for every player, at tick 0, in
    // every world, with or without random events.
    let src = prog(
        r#"rule("joined") { event { Player Joined Match; All; All; } actions {
            Event Player.p = Round To Integer(Total Time Elapsed / 0.016, To Nearest);
            Modify Global Variable(a, Add, 1);
        } }"#,
    );
    let worlds = [
        Config {
            ticks: 200,
            ..Config::from_start()
        },
        Config {
            ticks: 200,
            event_period: 0,
            ..Config::from_start()
        },
        Config {
            ticks: 200,
            event_period: 3,
            rare_event_period: 3,
            ..Config::from_start()
        },
        Config {
            ticks: 200,
            scripted: true,
            ..Config::from_start()
        },
        Config {
            ticks: 200,
            scripted: true,
            event_period: 3,
            rare_event_period: 3,
            ..Config::from_start()
        },
        bot_world(),
        Config {
            ticks: 200,
            bots: true,
            event_period: 0,
            ..Config::from_start()
        },
    ];
    for (i, cfg) in worlds.iter().enumerate() {
        let o = run_cfg(&src, cfg);
        assert_eq!(global(&o, "a"), o.players.len().to_string(), "world {i}");
        let at: Vec<String> = o.players.iter().map(|v| v[0].1.to_string()).collect();
        assert!(at.iter().all(|t| t == "0"), "world {i}: {at:?}");
    }
}

#[test]
fn each_player_rules_run_after_the_join_rules_for_a_dummy_bot() {
    let src = format!(
        r#"{JOIN_THEN_EACH}
        rule("make") {{ event {{ Ongoing - Global; }} actions {{
            Wait(0.1, Ignore Condition);
            Create Dummy Bot(Hero(Ana), Team 2, -1, Vector(0, 0, 0), Vector(0, 0, 1));
            Wait(0.2, Ignore Condition);
            Global.a = Last Of(All Players(All Teams)).p;
        }} }}"#
    );
    let scripted = Config {
        ticks: 200,
        scripted: true,
        ..Config::from_start()
    };
    let o = run_cfg(&prog(&src), &scripted);
    assert_eq!(global(&o, "a"), "{}");
    let o = run_cfg(&prog(&src), &bot_world());
    assert_eq!(global(&o, "a"), "{}");
    // The bot's join rule runs in the bot world too (D9: `1 5 4`).
    let joined_only = src.replace("Event Player.p = Empty Array;", "");
    let o = run_cfg(&prog(&joined_only), &bot_world());
    assert_eq!(global(&o, "a"), "{5, 7, 7, 6}");
}

/// Measured in game 2026-12-07 (Session 1's `s1-init-order`, host alone):
/// the first pass of the global rules ran with no player present
/// (`O2 GLOBAL SAW: 0 -1`); the host's join rule then saw the globals'
/// first pass (`O1 HOST HP: 10`) and one player (`O3 HOST N: 1`); a dummy
/// bot made later joined with two (`O4 BOT: 10 2`).
const S1_INIT_ORDER: &str = r#"variables {
    global: 0: base 1: saw_count 2: saw_level 3: host 4: bot 5: o1 6: o3 7: o4hp 8: o4n
    player: 0: hp 1: level 2: n
}
rule("OverRust: initialize globals") { event { Ongoing - Global; } actions {
    Global.base = 5;
    Global.saw_count = -1;
    Global.saw_level = -1;
} }
rule("OverRust: initialize player variables") { event { Player Joined Match; All; All; } actions {
    Event Player.hp = Global.base * 2;
    Event Player.level = 3;
    Event Player.n = Number Of Players(All Teams);
} }
rule("Saw") { event { Ongoing - Global; } actions {
    Global.saw_count = Number Of Players(All Teams);
    If(Number Of Players(All Teams) > 0);
        Global.saw_level = Host Player.level;
    End;
} }
rule("Report") { event { Ongoing - Global; } actions {
    Wait(2, Ignore Condition);
    Global.host = Host Player;
    Create Dummy Bot(Hero(Ana), Opposite Team Of(Team Of(Global.host)), 4, Position Of(Global.host) + Vector(3, 0, 0), Vector(0, 0, 1));
    Wait(2, Ignore Condition);
    Global.bot = Players In Slot(4, Opposite Team Of(Team Of(Global.host)));
    Global.o1 = Global.host.hp;
    Global.o3 = Global.host.n;
    Global.o4hp = Global.bot.hp;
    Global.o4n = Global.bot.n;
} }"#;

/// The host alone, in a world that adds dummy bots, joining at `join`.
fn host_alone(scripted: bool, join: Join) -> Config {
    let base = Config::from_start();
    Config {
        ticks: 300,
        players: base.players[..1].to_vec(),
        scripted,
        bots: !scripted,
        schedule: Schedule {
            join,
            ..Schedule::from_start()
        },
        ..base
    }
}

/// Every way the players can join: the game's delay, then the two
/// explicit options.
const JOINS: [Join; 3] = [
    Join::After(JOIN_DELAY_TICKS),
    Join::SameTick,
    Join::NextTick,
];

#[test]
fn the_s1_init_order_readings_are_reproduced() {
    for scripted in [false, true] {
        for join in JOINS {
            let o = run_cfg(S1_INIT_ORDER, &host_alone(scripted, join));
            let got: Vec<String> = ["o1", "saw_count", "saw_level", "o3", "o4hp", "o4n"]
                .iter()
                .map(|v| global(&o, v))
                .collect();
            assert_eq!(
                got,
                ["10", "0", "-1", "1", "10", "2"],
                "scripted {scripted}, {join:?}"
            );
        }
    }
}

#[test]
fn the_first_global_pass_runs_before_any_player_is_present() {
    // What a global rule's first pass sees of the players, in every world
    // and under both join timings: nobody.
    let src = prog(
        r#"rule("saw") { event { Ongoing - Global; } actions {
            Global.a = Count Of(All Players(All Teams));
            Global.b = Number Of Players(All Teams);
            Global.c = Host Player;
            Wait(1.5, Ignore Condition);
            Global.c = Count Of(All Players(All Teams));
        } }"#,
    );
    let worlds = |join: Join| {
        let schedule = Schedule {
            join,
            ..Schedule::from_start()
        };
        [
            Config::from_start(),
            Config {
                event_period: 0,
                ..Config::from_start()
            },
            Config {
                scripted: true,
                ..Config::from_start()
            },
            bot_world(),
        ]
        .map(|c| Config {
            ticks: 150,
            schedule,
            ..c
        })
    };
    for join in JOINS {
        for (i, cfg) in worlds(join).iter().enumerate() {
            let o = run_cfg(&src, cfg);
            assert_eq!(global(&o, "a"), "0", "world {i}, {join:?}");
            assert_eq!(global(&o, "b"), "0", "world {i}, {join:?}");
            // Later, everyone is present.
            assert_eq!(global(&o, "c"), "4", "world {i}, {join:?}");
        }
    }
}

#[test]
fn players_join_a_second_after_the_first_global_pass_one_tick_apart() {
    // J (evidence/join-tick-2026-12-07): the host joined 49 to 84 ticks
    // after the global rules' first pass, lobby AI over the ticks after.
    // The simulator: the host after JOIN_DELAY_TICKS, each further player
    // one tick later; no global rule sees a player before.
    let src = prog(
        r#"rule("g") { event { Ongoing - Global; } actions {
            Wait(0.5, Ignore Condition);
            Global.early = Count Of(All Players(All Teams));
        } }
        rule("joined") { event { Player Joined Match; All; All; } actions {
            Event Player.p = Round To Integer(Total Time Elapsed / 0.016, To Nearest);
        } }"#,
    );
    for scripted in [false, true] {
        let o = run_cfg(
            &src,
            &Config {
                ticks: 200,
                scripted,
                ..Config::default()
            },
        );
        assert_eq!(global(&o, "early"), "0", "scripted {scripted}");
        // The tick each player joined in, in world order.
        let at = |k: usize| {
            o.players[k]
                .iter()
                .find(|(n, _)| n == "p")
                .map(|(_, v)| v.to_string())
                .unwrap_or_default()
        };
        for k in 0..4u32 {
            let want = (JOIN_DELAY_TICKS + k).to_string();
            assert_eq!(at(k as usize), want, "scripted {scripted}, player {k}");
        }
    }
}

#[test]
fn players_join_after_the_first_global_pass_in_that_tick_or_the_next() {
    // The join rule records when it ran; the global rule's second pass
    // (tick 1) reads what the join rule wrote.
    let src = prog(
        r#"rule("g") { event { Ongoing - Global; } actions {
            Wait(0.016, Ignore Condition);
            Global.b = First Of(All Players(All Teams)).p;
        } }
        rule("joined") { event { Player Joined Match; All; All; } actions {
            Event Player.p = 1 + Total Time Elapsed;
            Modify Global Variable(a, Add, 1);
        } }"#,
    );
    for scripted in [false, true] {
        let cfg = |join| Config {
            ticks: 100,
            scripted,
            schedule: Schedule {
                join,
                ..Schedule::from_start()
            },
            ..Config::from_start()
        };
        // Same tick (an explicit option): the players join in tick 0,
        // after the global rules' first pass, before their second.
        let o = run_cfg(&src, &cfg(Join::SameTick));
        assert_eq!(global(&o, "a"), "4", "scripted {scripted}");
        assert_eq!(host_p(&o), "1", "scripted {scripted}");
        assert_eq!(global(&o, "b"), "1", "scripted {scripted}");
        assert!(relies_on(&o, "sched.join-tick"), "{:?}", relied(&o));
        // Next tick (the other option): they join in tick 1, after the
        // global rules' second pass.
        let o = run_cfg(&src, &cfg(Join::NextTick));
        assert_eq!(global(&o, "a"), "4", "scripted {scripted}");
        assert_eq!(host_p(&o), "1.02", "scripted {scripted}");
        assert_eq!(global(&o, "b"), "0", "scripted {scripted}");
    }
}

#[test]
fn a_global_first_pass_before_the_join_rules_relies_on_nothing() {
    // The globals' first pass runs before any player rule, whichever tick
    // the players join in (measured, `O1 HOST HP: 10`).
    let o = run(&prog(
        r#"rule("p") { event { Player Joined Match; All; All; } actions { Event Player.p = Global.a; } }
        rule("g") { event { Ongoing - Global; } actions { Global.a = 5; } }"#,
    ));
    assert_eq!(host_p(&o), "5");
    assert_eq!(relied(&o), Vec::<String>::new());
}

#[test]
fn a_bot_in_a_players_slot_gives_way_when_they_join() {
    // S (evidence/join-tick-2026-12-07): a dummy bot made in the first pass
    // in the host's slot (Team 1 slot 0) is gone once the host joins, and
    // the host holds that slot; a bot in another slot stays.
    let src = prog(
        r#"rule("fill") { event { Ongoing - Global; } actions {
            Global.tries = 0;
            While(Players In Slot(0, Team 1) == Null && Global.tries < 50);
                Create Dummy Bot(Hero(Ana), Team 1, 0, Vector(0, 0, 0), Vector(0, 0, 1));
                Global.tries += 1;
            End;
            Global.bot = Last Created Entity;
            Create Dummy Bot(Hero(Ana), Team 1, 1, Vector(0, 0, 0), Vector(0, 0, 1));
            Global.other = Last Created Entity;
            Wait(2, Ignore Condition);
            Global.host_slot = Slot Of(Host Player);
            Global.in_slot = Players In Slot(0, Team 1) == Host Player;
            Global.bot_exists = Entity Exists(Global.bot);
            Global.other_exists = Entity Exists(Global.other);
            Global.n = Count Of(All Players(Team 1));
        } }"#,
    );
    for scripted in [false, true] {
        for join in JOINS {
            let o = run_cfg(&src, &host_alone(scripted, join));
            let got: Vec<String> = [
                "tries",
                "host_slot",
                "in_slot",
                "bot_exists",
                "other_exists",
                "n",
            ]
            .iter()
            .map(|v| global(&o, v))
            .collect();
            let want = ["1", "0", "True", "False", "True", "2"];
            assert_eq!(got, want, "scripted {scripted}, {join:?}");
            assert!(
                relied(&o).iter().any(|r| r == "sched.join-slot"),
                "{:?}",
                relied(&o)
            );
        }
    }
}

#[test]
fn a_bot_in_another_players_slot_gives_way() {
    // O measured that a bot in player 1's slot (Team 1 slot 1) or in a
    // Team 2 slot gives way as the host's does (`sched.join-slot-other`),
    // and that it fires `Player Left Match` (`sched.join-slot-left`) with
    // an `Event Player` that is already a missing entity. The game keeps
    // it for the join tick; it is gone after (`sched.join-slot-tick`, JF).
    let make = r#"rule("fill") { event { Ongoing - Global; } actions {
            Create Dummy Bot(Hero(Ana), Team 1, 1, Vector(0, 0, 0), Vector(0, 0, 1));
            Global.a = Last Created Entity;
            Create Dummy Bot(Hero(Ana), Team 2, 0, Vector(0, 0, 0), Vector(0, 0, 1));
            Global.b = Last Created Entity;
            Wait(2, Ignore Condition);
            Global.a_exists = Entity Exists(Global.a);
            Global.b_exists = Entity Exists(Global.b);
            Global.n1 = Count Of(All Players(Team 1));
            Global.n2 = Count Of(All Players(Team 2));
        } }"#;
    let left = r#"rule("left") { event { Player Left Match; All; All; } actions {
            Global.left += 1;
            Global.seen = Custom String("{0}|{1}", Global.seen, Custom String("{0} {1} {2}", Hero Of(Event Player), Team Of(Event Player), Slot Of(Event Player)));
            Global.zero += (Hero Of(Event Player) == 0) + (Slot Of(Event Player) == 0) + (Team Of(Event Player) == All Teams) + (Is Dummy Bot(Event Player) == False);
        } }"#;
    for handled in [false, true] {
        let src = if handled {
            prog(&format!("{make}\n{left}"))
        } else {
            prog(make)
        };
        for join in JOINS {
            let cfg = Config {
                ticks: 300,
                scripted: true,
                // No synthetic events: only the bots leave.
                event_period: 0,
                schedule: Schedule {
                    join,
                    ..Schedule::from_start()
                },
                ..Config::from_start()
            };
            let o = run_cfg(&src, &cfg);
            let got: Vec<String> = ["a_exists", "b_exists", "n1", "n2"]
                .iter()
                .map(|v| global(&o, v))
                .collect();
            assert_eq!(got, ["False", "False", "2", "2"], "{join:?}");
            let r = relied(&o);
            assert!(r.iter().any(|x| x == "sched.join-slot-other"), "{r:?}");
            assert!(!r.iter().any(|x| x == "sched.join-slot"), "{r:?}");
            assert_eq!(
                r.iter().any(|x| x == "sched.join-slot-left"),
                handled,
                "{join:?}: {r:?}"
            );
            assert!(!r.iter().any(|x| x == "sched.join-slot-tick"), "{r:?}");
            if handled {
                assert_eq!(global(&o, "left"), "2", "{join:?}");
                // Each of the two events reads a missing entity.
                assert_eq!(
                    global(&o, "seen"),
                    "0|0 All Teams 0|0 All Teams 0",
                    "{join:?}"
                );
                assert_eq!(global(&o, "zero"), "8", "{join:?}");
            }
        }
    }
}

#[test]
fn the_oracle_names_only_the_seated_players_while_they_join() {
    // At the default delay the host joins alone (tick 60), the others one
    // tick apart: in the host's join rule an unmodelled list of players
    // can name the host, and no one else yet.
    let src = prog(
        r#"rule("p") { event { Player Joined Match; All; All; } actions {
            Abort If(Global.done == 1);
            Global.done = 1;
            Global.seen = Players In View Angle(Event Player, All Teams, 180);
            Global.n = Count Of(Global.seen);
            Global.other = Count Of(Filtered Array(Global.seen, Current Array Element != Event Player));
        } }"#,
    );
    let mut named = 0;
    for seed in 0..32 {
        let cfg = Config {
            ticks: 120,
            seed,
            event_period: 0,
            ..Config::default()
        };
        let o = run_cfg(&src, &cfg);
        assert_eq!(global(&o, "other"), "0", "seed {seed}");
        named += global(&o, "n").parse::<u32>().unwrap();
    }
    assert!(named > 0, "the host is never named");
}

#[test]
fn nothing_reaches_a_player_before_they_join() {
    // The world's own deaths start once a player is seated: with a death
    // every tick, no player has died before their join rule runs, at
    // any join tick. (Scripted events and chases cannot reach them
    // either: none is queued or started before tick 0.)
    let src = prog(
        r#"rule("p") { event { Player Joined Match; All; All; } actions {
            Event Player.p = Is Alive(Event Player) ? 1 : 0;
        } }"#,
    );
    for join in JOINS {
        let cfg = Config {
            death_period: 1,
            ..host_alone(false, join)
        };
        let o = run_cfg(&src, &cfg);
        assert_eq!(host_p(&o), "1", "{join:?}");
    }
}

#[test]
fn outside_the_bot_world_dummy_bots_stay_ignored() {
    let o = run(&prog(BOTS));
    assert_eq!(global(&o, "a"), "4");
    let ids: Vec<String> = o.reliance.items.iter().map(fidelity::Relied::id).collect();
    assert!(
        ids.iter().any(|i| i == "ignored:create_dummy_bot"),
        "{ids:?}"
    );
}

#[test]
fn with_no_bots_in_the_world_no_player_is_a_dummy_bot() {
    // The standard worlds ignore Create Dummy Bot, so no player is one.
    let o = run(&prog(
        r#"rule("r") { event { Ongoing - Global; } actions {
            Global.a = Is True For Any(All Players(All Teams), Is Dummy Bot(Current Array Element));
            Global.b = Is Dummy Bot(Null);
        } }"#,
    ));
    assert_eq!(global(&o, "a"), "False");
    assert_eq!(global(&o, "b"), "False");
    let ids: Vec<String> = o.reliance.items.iter().map(fidelity::Relied::id).collect();
    assert!(!ids.iter().any(|i| i == "oracle:is_dummy_bot"), "{ids:?}");
}

#[test]
fn in_the_bot_world_last_created_entity_is_the_new_bot() {
    let o = run_cfg(
        &prog(
            r#"rule("r") { event { Ongoing - Global; } actions {
            Create Dummy Bot(Hero(Ana), Team 1, -1, Vector(0, 0, 0), Vector(0, 0, 1));
            Global.a = Last Created Entity;
            Global.b = Is Dummy Bot(Global.a);
            Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, Visible To Position and Radius);
            Global.c = Is Dummy Bot(Last Created Entity);
        } }"#,
        ),
        &bot_world(),
    );
    assert_eq!(global(&o, "b"), "True");
    assert_eq!(global(&o, "c"), "False");
    let ids: Vec<String> = o.reliance.items.iter().map(fidelity::Relied::id).collect();
    assert!(ids.iter().any(|i| i == "world.bot-entity"), "{ids:?}");
}

#[test]
fn in_the_standard_worlds_damage_with_a_source_fires_its_events() {
    // No random events: only what the actions cause fires. Damage from
    // player 2 fires Took Damage for player 1 and Dealt Damage for player
    // 2 with its values (rows T1, T2); damage with no source fires none.
    let cfg = Config {
        ticks: 60,
        event_period: 0,
        rare_event_period: 0,
        death_period: 0,
        ..Config::from_start()
    };
    let o = run_cfg(
        r#"rule("hit") { event { Ongoing - Global; } actions {
            Wait(0.1, Ignore Condition);
            Damage(Value In Array(All Players(All Teams), 1), Value In Array(All Players(All Teams), 2), 30);
            Wait(0.1, Ignore Condition);
            Damage(Value In Array(All Players(All Teams), 1), Null, 30);
        } }
        rule("took") { event { Player Took Damage; All; All; } actions {
            Global.n += 1;
            Global.amount = Event Damage;
            Global.by_two = Attacker == Value In Array(All Players(All Teams), 2);
        } }
        rule("dealt") { event { Player Dealt Damage; All; All; } actions {
            Global.dealt += 1;
            Global.victim_one = Victim == Value In Array(All Players(All Teams), 1);
        } }"#,
        &cfg,
    );
    assert_eq!(global(&o, "n"), "1");
    assert_eq!(global(&o, "amount"), "30");
    assert_eq!(global(&o, "by_two"), "True");
    assert_eq!(global(&o, "dealt"), "1");
    assert_eq!(global(&o, "victim_one"), "True");
}

#[test]
fn the_work_series_adds_up_to_the_runs_work() {
    let src = prog(
        r#"rule("t") { event { Ongoing - Global; } actions {
            Global.a += 1;
            Global.b = Custom String("{0}", Global.a);
            Wait(0.016, Ignore Condition);
            Loop;
        } }"#,
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    let cfg = Config {
        ticks: 50,
        series: Some(vec!["a".into(), "nope".into()]),
        ..Config::from_start()
    };
    let o = simulate(&p, &cfg);
    assert_eq!(o.series.len(), 50);
    let mut sum = work::Work::default();
    for t in &o.series {
        for (s, n) in sum.0.iter_mut().zip(t.work.0) {
            *s += n;
        }
    }
    assert_eq!(sum, o.cost.work);
    // The globals at each tick's end; an unknown name is null.
    assert_eq!(o.series[0].globals[0].to_string(), "1");
    assert_eq!(o.series[9].globals[0].to_string(), "10");
    assert!(matches!(o.series[9].globals[1], Value::Null));
    // Not asked for: no record.
    let o = simulate(
        &p,
        &Config {
            ticks: 50,
            ..Config::from_start()
        },
    );
    assert!(o.series.is_empty());
}

#[test]
fn recording_the_work_series_changes_nothing_else() {
    let src = prog(
        r#"rule("t") { event { Ongoing - Global; } actions {
            Global.a += 1;
            Global.b = Custom String("{0}", Global.a);
            Wait(0.016, Ignore Condition);
            Loop;
        } }
        rule("c") { event { Ongoing - Global; } conditions { Global.a > 10; } actions {
            Global.c += 1;
        } }"#,
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    let plain = Config {
        ticks: 80,
        ..Config::from_start()
    };
    let recorded = Config {
        series: Some(vec!["a".into()]),
        ..plain.clone()
    };
    for run in [simulate, simulate_on_change] {
        let (a, b) = (run(&p, &plain), run(&p, &recorded));
        assert_eq!(a.cost, b.cost);
        assert_eq!(format!("{:?}", a.globals), format!("{:?}", b.globals));
        assert_eq!(a.effects.len(), b.effects.len());
        assert!(a.series.is_empty());
        assert_eq!(b.series.len(), 80);
    }
}

#[test]
fn the_work_series_counts_conditions_under_on_change_strict() {
    // One condition re-checked every tick (`a` changes), one never (`z` is
    // never written): the strict counts follow only the first.
    let src = prog(
        r#"rule("t") { event { Ongoing - Global; } actions {
            Global.a += 1;
            Wait(0.016, Ignore Condition);
            Loop;
        } }
        rule("c") { event { Ongoing - Global; } conditions { Global.a > 1000; } }
        rule("z") { event { Ongoing - Global; } conditions { Global.z == 5; } }"#,
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    let cfg = Config {
        ticks: 50,
        series: Some(Vec::new()),
        ..Config::from_start()
    };
    let o = simulate_on_change(&p, &cfg);
    let strict = o.cost.on_change_strict.expect("counted");
    let (checks, values) = o.series.iter().fold((0, 0), |(c, v), t| {
        (c + t.strict.checks, v + t.strict.values)
    });
    assert_eq!((checks, values), (strict.checks, strict.values));
    let every: u64 = o
        .series
        .iter()
        .map(|t| t.work.get(work::Class::ConditionCheck))
        .sum();
    assert!(checks < every, "{checks} of {every}");
    // Without the on-change count every check counts.
    let o = simulate(&p, &cfg);
    for t in &o.series {
        assert_eq!(t.strict.checks, t.work.get(work::Class::ConditionCheck));
    }
}

#[test]
fn a_rule_started_by_drawing_a_random_value_again_is_reported_as_contradicted() {
    // e06-assumptions.ow D2: beside a global nothing writes, the game
    // started such a rule 0 times.
    let rule = |cond: &str| {
        run(&prog(&format!(
            r#"rule("t") {{ event {{ Ongoing - Global; }} conditions {{ {cond}; }} actions {{
                Global.a += 1;
            }} }}"#
        )))
    };
    for cond in [
        "Random Integer(0, 1) + Global.c * 0 == 1",
        "Random Real(0, 1) + Global.c * 0 > 0.500",
        "Random Value In Array(Array(0, 1)) == 1",
        "First Of(Randomized Array(Array(0, 1))) == 1",
        // The worst of a rule's values decides.
        "Random Integer(0, 1) + Total Time Elapsed * 0 == 1",
    ] {
        let o = rule(cond);
        assert_ne!(global(&o, "a"), "0", "{cond}");
        assert!(relies_on(&o, "cond.random"), "{cond}: {:?}", relied(&o));
        assert!(!relies_on(&o, "cond.volatile"), "{cond}");
    }
}

#[test]
fn appending_to_what_is_no_array_keeps_it_as_the_first_element() {
    // E34, J2 and e14-modify-at-index.ow Q2, read in game: a variable never
    // set, one set to 0, and an element past the end, by a Set and a Modify.
    let o = |body: &str| {
        run(&prog(&format!(
            r#"rule("r") {{ event {{ Ongoing - Global; }} actions {{
                Global.a = Array(10, 20, 30);
                {body}
            }} }}"#
        )))
    };
    for (body, var, want) in [
        (
            "Modify Global Variable(c, Append To Array, 5);",
            "c",
            "{0, 5}",
        ),
        (
            "Global.c = 0; Modify Global Variable(c, Append To Array, 5);",
            "c",
            "{0, 5}",
        ),
        (
            "Global.c = 7; Modify Global Variable(c, Append To Array, 5);",
            "c",
            "{7, 5}",
        ),
        (
            "Global.c = Empty Array; Modify Global Variable(c, Append To Array, 5);",
            "c",
            "{5}",
        ),
        ("Global.b = Append To Array(Global.a[3], 7);", "b", "{0, 7}"),
        (
            "Modify Global Variable At Index(a, 3, Append To Array, 7);",
            "a",
            "{10, 20, 30, {0, 7}}",
        ),
    ] {
        let o = o(body);
        assert_eq!(global(&o, var), want, "{body}");
        assert!(!relies_on(&o, "array.append-non-array"), "{body}");
    }
    let o = o("Global.c = Up; Modify Global Variable(c, Append To Array, 5);");
    assert!(relies_on(&o, "array.append-non-array"), "{:?}", relied(&o));
}
