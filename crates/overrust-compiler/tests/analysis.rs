//! The static analysis (W06xx): each check's finding with its confidence,
//! and the programs each must stay quiet on.

use overrust_compiler::analysis::Level;
use overrust_compiler::goal::Goal;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_program, compile_str};

/// (code, confidence) of the analysis findings, all levels.
fn findings(src: &str) -> Vec<(&'static str, &'static str)> {
    let opts = Options {
        analysis: Level::All,
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", src, opts);
    assert!(c.output.is_some(), "{:#?}", c.diags);
    c.diags
        .list
        .iter()
        .filter_map(|d| d.confidence.map(|k| (d.code, k)))
        .collect()
}

fn has(src: &str, code: &str, conf: &str) -> bool {
    findings(src).contains(&(code, conf))
}

fn quiet(src: &str, code: &str) {
    let f = findings(src);
    assert!(
        !f.iter().any(|(c, _)| *c == code),
        "unexpected {code}: {f:?}\n{src}"
    );
}

const G: &str = "global x: Number = 0;\nglobal flag: Bool = false;\nglobal n: Number = 0;\n";

fn prog(body: &str) -> String {
    format!("{G}{body}")
}

// ------------------------------------------------------------------ W0601

#[test]
fn a_loop_with_no_wait_and_no_exit_is_proven() {
    let p = prog("rule \"spin\" { loop { x += 1; } }");
    assert!(has(&p, "W0601", "proven"), "{:?}", findings(&p));
}

#[test]
fn a_loop_whose_condition_nothing_inside_changes_is_proven() {
    let p = prog("rule \"spin\" { while flag { x += 1; } }\nrule \"set\" { flag = true; }");
    assert!(has(&p, "W0601", "proven"), "{:?}", findings(&p));
}

#[test]
fn an_exit_inside_the_body_may_be_taken_on_the_first_pass() {
    // Found by review: when `flag` is true the loop ends at once.
    let p = prog(
        "rule \"spin\" { while true { if flag { abort(); } x = 1; } }\nrule \"set\" { flag = true; }",
    );
    let f = findings(&p);
    assert!(f.contains(&("W0601", "possible")), "{f:?}");
    assert!(!f.contains(&("W0601", "proven")), "{f:?}");
}

#[test]
fn a_loop_that_makes_progress_is_only_a_heuristic() {
    let p = prog("rule \"count\" { while x < 10 { x += 1; } }");
    assert!(has(&p, "W0601", "heuristic"), "{:?}", findings(&p));
    // Not reported by default.
    let (c, _) = compile_str("t.ovr", &p, Options::default());
    assert!(!c.diags.list.iter().any(|d| d.code == "W0601"));
}

#[test]
fn bounded_and_waiting_loops_are_quiet() {
    quiet(&prog("rule \"r\" { for i in 0..5 { x += i; } }"), "W0601");
    quiet(&prog("rule \"r\" { loop { x += 1; wait(1); } }"), "W0601");
    quiet(
        &prog("rule \"r\" { loop { if x > 3 { wait(1); } else { wait(0.5); } } }"),
        "W0601",
    );
    // Retired: a bounded loop without a wait used to be W0101.
    let (c, _) = compile_str(
        "t.ovr",
        &prog("rule \"r\" { for i in 0..5 { x += i; } }"),
        Options::default(),
    );
    assert!(!c.diags.list.iter().any(|d| d.code == "W0101"));
}

/// A step written True (`short-numbers`, every goal) is a step of 1: the
/// loop runs and waits, so the loop around it does, and every warning is the
/// one the program gives with its numbers kept.
#[test]
fn a_loop_whose_step_is_written_true_still_waits() {
    let loops = [
        "for i in 0..3 { x += 1; wait(0.25); }",
        "for i in 0..3 { wait(1); }",
        "for i in 3..0 { x += 1; wait(0.25); }",
        "for i in 0..3 { x += 1; }",
        "for i in 0..count_of(all_players()) { wait(1); }",
    ];
    for (k, body) in loops.iter().enumerate() {
        let src = prog(&format!("rule \"r\" {{ while true {{ {body} }} }}"));
        if k < 2 {
            quiet(&src, "W0601");
        }
        for goal in [Goal::Balanced, Goal::Speed, Goal::Size] {
            let build = |passes: Passes| {
                let opts = Options {
                    goal,
                    passes,
                    analysis: Level::All,
                    ..Options::default()
                };
                let (c, _) = compile_str("t.ovr", &src, opts);
                let found = c.diags.list.iter().map(|d| (d.code, d.confidence));
                (found.collect::<Vec<_>>(), c.output.expect("compiles"))
            };
            let (short, out) = build(Passes::default());
            let (long, kept) = build(Passes::default().without("short-numbers"));
            assert!(
                out.contains(", True);") && !kept.contains(", True);"),
                "{out}"
            );
            assert_eq!(short, long, "{goal:?} {body}");
        }
    }
}

/// No `False` or `Null` was read in a `For`, so a loop is not `proven`
/// endless because of one: only a step of `True` is a known number.
#[test]
fn a_step_of_false_or_null_proves_nothing() {
    for (step, conf) in [
        ("False", "heuristic"),
        ("Null", "heuristic"),
        ("0", "proven"),
        ("True", "possible"),
        ("1", "possible"),
    ] {
        let text = format!(
            "variables {{ global: 0: v }}\nrule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ While(True); For Global Variable(v, 3, 0, {step}); Wait(1, Ignore Condition); End; End; }} }}\n"
        );
        let mut d = overrust_syntax::Diagnostics::new();
        let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let opts = Options {
            analysis: Level::All,
            ..Options::default()
        };
        let c = compile_program(p, opts);
        let mut list = c.diags.list.iter();
        let got = list.find(|d| d.code == "W0601").map(|d| d.confidence);
        assert_eq!(got, Some(Some(conf)), "a step of {step}");
    }
}

#[test]
fn a_call_waits_only_if_the_subroutine_does() {
    let waits =
        prog("#[subroutine] fn pause() { wait(1); }\nrule \"r\" { loop { x += 1; pause(); } }");
    quiet(&waits, "W0601");
    let busy = prog("#[subroutine] fn bump() { x += 1; }\nrule \"r\" { loop { bump(); } }");
    assert!(has(&busy, "W0601", "proven"), "{:?}", findings(&busy));
    let sometimes = prog(
        "#[subroutine] fn maybe() { if x > 2 { wait(1); } }\nrule \"r\" { loop { x += 1; maybe(); } }",
    );
    // The subroutine's own branch depends on x, which the loop changes:
    // only a heuristic, not reported by default.
    assert_eq!(
        findings(&sometimes)
            .iter()
            .filter(|f| f.0 == "W0601")
            .collect::<Vec<_>>(),
        [&("W0601", "heuristic")]
    );
}

#[test]
fn a_wait_until_may_not_wait() {
    let p = prog("rule \"r\" { loop { wait_until(flag, 99); } }\nrule \"s\" { flag = true; }");
    assert!(has(&p, "W0601", "possible"), "{:?}", findings(&p));
}

#[test]
fn a_rule_that_loops_without_waiting_is_found_in_workshop_text() {
    let text = "variables { global: 0: x }\nrule(\"spin\") { event { Ongoing - Global; } actions { Global.x += 1; Loop; } }\n";
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let c = compile_program(p, Options::default());
    let got: Vec<_> = c
        .diags
        .list
        .iter()
        .map(|d| (d.code, d.confidence))
        .collect();
    assert!(got.contains(&("W0601", Some("proven"))), "{got:?}");
}

/// A finding in a function is reported once, at the function's line, and
/// names each rule it was found in at that rule's call (the outermost one
/// of a chain); a rule that allows the code is not named.
#[test]
fn a_finding_in_an_inlined_function_names_its_rules() {
    let src = "global n: Number = 0;
fn spin() { while true { n += 1; } }
fn outer() { spin(); }
rule \"first\" { spin(); }
rule \"second\" { outer(); }
#[allow(W0601)]
rule \"third\" { spin(); }
";
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let w: Vec<_> = c.diags.list.iter().filter(|d| d.code == "W0601").collect();
    assert_eq!(w.len(), 1, "{w:#?}");
    let at = |s: &str| src.find(s).expect(s) as u32;
    assert_eq!(w[0].span.lo, at("while true"));
    let labels: Vec<_> = w[0]
        .secondary
        .iter()
        .map(|l| (l.span.lo, l.message.as_str()))
        .collect();
    assert_eq!(
        labels,
        [
            (
                at("spin(); }
rule \"second"),
                "inlined into rule `first` here"
            ),
            (at("outer(); }"), "inlined into rule `second` here"),
        ]
    );
}

/// Past five calls, the rest are counted in a note.
#[test]
fn many_calls_are_counted_past_five() {
    let mut src = String::from("global n: Number = 0;\nfn spin() { while true { n += 1; } }\n");
    for i in 0..7 {
        src.push_str(&format!("rule \"r{i}\" {{ spin(); }}\n"));
    }
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    let w: Vec<_> = c.diags.list.iter().filter(|d| d.code == "W0601").collect();
    assert_eq!(w.len(), 1, "{w:#?}");
    assert_eq!(w[0].secondary.len(), 5);
    assert_eq!(w[0].secondary[4].message, "inlined into rule `r4` here");
    assert!(
        w[0].notes
            .contains(&"also inlined into 2 more calls".to_string()),
        "{:?}",
        w[0].notes
    );
}

/// Findings with no position (Workshop text has none) are each their
/// rule's: the same message in two rules is two diagnostics.
#[test]
fn findings_without_a_position_are_not_merged() {
    let rule = |n: &str| {
        format!(
            "rule(\"{n}\") {{ event {{ Ongoing - Global; }} conditions {{ 0 == 1; }} actions {{ Wait(1, Ignore Condition); }} }}\n"
        )
    };
    let text = format!("{}{}", rule("a"), rule("b"));
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let c = compile_program(p, Options::default());
    let w: Vec<_> = c.diags.list.iter().filter(|d| d.code == "W0609").collect();
    assert_eq!(w.len(), 2, "{w:#?}");
}

/// A finding in a rule's own body names nothing more.
#[test]
fn a_finding_in_a_rule_body_has_no_inlined_label() {
    let (c, _) = compile_str(
        "t.ovr",
        &prog("rule \"spin\" { loop { x += 1; } }"),
        Options::default(),
    );
    let w: Vec<_> = c.diags.list.iter().filter(|d| d.code == "W0601").collect();
    assert_eq!(w.len(), 1);
    assert!(w[0].secondary.is_empty(), "{w:#?}");
}

#[test]
fn allow_silences_a_code_in_its_rule() {
    let p = prog("#[allow(W0601)]\nrule \"spin\" { loop { x += 1; } }");
    quiet(&p, "W0601");
}

// ------------------------------------------------------------------ W0602

#[test]
fn a_huge_bounded_loop_is_a_heavy_tick() {
    let p = prog("rule \"r\" { for i in 0..5000 { x += i; } }");
    assert!(has(&p, "W0602", "heuristic"), "{:?}", findings(&p));
    quiet(&prog("rule \"r\" { for i in 0..50 { x += i; } }"), "W0602");
    // Waiting inside splits the work.
    quiet(
        &prog("rule \"r\" { for i in 0..5000 { x += i; wait(0.016); } }"),
        "W0602",
    );
}

// ------------------------------------------------------------------ W0603

#[test]
fn unconditional_recursion_without_a_wait_is_proven() {
    let p = prog("#[subroutine] fn f() { x += 1; f(); }\nrule \"r\" { f(); }");
    assert!(has(&p, "W0603", "proven"), "{:?}", findings(&p));
    let stops =
        prog("#[subroutine] fn f() { if x > 0 { x -= 1; f(); } }\nrule \"r\" { x = 5; f(); }");
    quiet(&stops, "W0603");
    let waits = prog("#[subroutine] fn f() { wait(1); x += 1; f(); }\nrule \"r\" { f(); }");
    quiet(&waits, "W0603");
}

// ------------------------------------------------------------------ W0605, W0606

#[test]
fn texts_created_forever_and_never_destroyed_are_proven() {
    let p = prog("rule \"r\" { loop { create_hud_text(all_players(), \"hi\"); wait(1); } }");
    assert!(has(&p, "W0605", "proven"), "{:?}", findings(&p));
    let destroyed = prog(
        "rule \"r\" { loop { create_hud_text(all_players(), \"hi\"); wait(1); destroy_hud_text(last_text_id()); } }",
    );
    quiet(&destroyed, "W0605");
    // Created once at the start: fine.
    quiet(
        &prog("rule \"r\" { create_hud_text(all_players(), \"hi\"); }"),
        "W0605",
    );
}

/// The id `let _` throws away is not in the program, so the maker's check
/// of the text count does not look like a condition the loop changes.
#[test]
fn a_text_whose_id_nobody_keeps_is_found_in_a_loop() {
    let of = |keep: &str| {
        prog(&format!(
            "rule \"r\" {{ loop {{ {keep}std::ui::top(|| \"hi\"); wait(1); }} }}"
        ))
    };
    for keep in ["let _ = ", "let id = "] {
        let p = of(keep);
        assert!(has(&p, "W0605", "possible"), "{keep}: {:?}", findings(&p));
    }
}

#[test]
fn effects_created_in_a_repeating_rule_are_possible() {
    let p = prog(
        "rule \"r\" on died(team: All, player: All) { create_effect(all_players(), Effect::Sphere, Color::Red, event_player(), 1); }",
    );
    assert!(has(&p, "W0605", "possible"), "{:?}", findings(&p));
    // A damage over time with a duration ends by itself.
    quiet(
        &prog(
            "rule \"r\" on died(team: All, player: All) { start_damage_over_time(event_player(), null, 3, 10); }",
        ),
        "W0605",
    );
}

#[test]
fn more_texts_at_the_start_than_the_game_shows() {
    let p = prog("rule \"r\" { for i in 0..200 { create_hud_text(all_players(), \"hi\"); } }");
    assert!(has(&p, "W0606", "proven"), "{:?}", findings(&p));
    quiet(
        &prog("rule \"r\" { for i in 0..20 { create_hud_text(all_players(), \"hi\"); } }"),
        "W0606",
    );
    // Twelve texts per player, twelve players.
    let each = prog(
        "rule \"r\" on each_player(team: All, player: All) { for i in 0..12 { create_hud_text(event_player(), \"hi\"); } }",
    );
    assert!(has(&each, "W0606", "possible"), "{:?}", findings(&each));
    // Effects have their own limit, also 128 (N4 to N6): not texts.
    quiet(
        &prog(
            "rule \"r\" { for i in 0..200 { create_effect(all_players(), Effect::Sphere, Color::Red, vector(0, 0, 0), 1); } }",
        ),
        "W0606",
    );
}

#[test]
fn a_loop_left_early_does_not_prove_its_texts() {
    // Found by review: `break` and `abort_if` make the 200 trips one.
    for exit in ["break;", "abort_if(flag);"] {
        let p = prog(&format!(
            "rule \"r\" {{ for i in 0..200 {{ create_hud_text(all_players(), \"hi\"); {exit} }} }}"
        ));
        let f = findings(&p);
        assert!(!f.contains(&("W0606", "proven")), "{exit}: {f:?}");
    }
    // A text after a loop that may never end is not certain either.
    let p = prog(
        "rule \"r\" { while flag { wait(1.0); } for i in 0..200 { create_hud_text(all_players(), \"hi\"); } }",
    );
    assert!(!has(&p, "W0606", "proven"), "{:?}", findings(&p));
}

// ------------------------------------------------------------------ W0607

#[test]
fn an_array_that_only_grows() {
    let a = "global log: Array<Number> = [];\n";
    let p = format!("{a}rule \"r\" {{ loop {{ log.push(1); wait(1); }} }}");
    assert!(has(&p, "W0607", "proven"), "{:?}", findings(&p));
    let ev = format!("{a}rule \"r\" on died(team: All, player: All) {{ log.push(1); }}");
    assert!(has(&ev, "W0607", "possible"), "{:?}", findings(&ev));
    let reset = format!(
        "{a}rule \"r\" {{ loop {{ log.push(1); wait(1); }} }}\nrule \"c\" on died(team: All, player: All) {{ log = []; }}"
    );
    quiet(&reset, "W0607");
}

// ------------------------------------------------------------------ W0608

#[test]
fn a_global_kept_across_a_wait_by_every_player() {
    let p = prog(
        "rule \"p\" on each_player(team: All, player: All) { n = 5; wait(1); small_message(all_players(), format!(\"{n}\")); }",
    );
    assert!(has(&p, "W0608", "possible"), "{:?}", findings(&p));
    // A global rule has one instance: nothing to race with.
    quiet(
        &prog("rule \"g\" { n = 5; wait(1); small_message(all_players(), format!(\"{n}\")); }"),
        "W0608",
    );
    // Read again only after writing again.
    quiet(
        &prog(
            "rule \"p\" on each_player(team: All, player: All) { n = 5; wait(1); n = 6; small_message(all_players(), format!(\"{n}\")); }",
        ),
        "W0608",
    );
    // Compiler locals are the allocator's business.
    quiet(
        &prog(
            "rule \"p\" on each_player(team: All, player: All) { let k = x; wait(1); small_message(all_players(), format!(\"{k}\")); }",
        ),
        "W0608",
    );
}

#[test]
fn a_subroutine_that_writes_before_it_reads_keeps_nothing_across_the_wait() {
    // Each call gives `n` its value before reading it (as a hoisted
    // temporary in a subroutine does): the second call does not read what
    // the first left.
    let own = prog(
        "#[subroutine] fn load() { n = x + 1; small_message(all_players(), format!(\"{n}\")); }\nrule \"p\" on each_player(team: All, player: All) { load(); wait(1); load(); }",
    );
    quiet(&own, "W0608");
    // A subroutine that reads the caller's value still does.
    let shown = prog(
        "#[subroutine] fn show() { small_message(all_players(), format!(\"{n}\")); }\nrule \"p\" on each_player(team: All, player: All) { n = 5; wait(1); show(); }",
    );
    assert!(has(&shown, "W0608", "possible"), "{:?}", findings(&shown));
    // So does one that gives it a value only on some paths.
    let partly = prog(
        "#[subroutine] fn half() { if x > 1 { n = 2; } small_message(all_players(), format!(\"{n}\")); }\nrule \"p\" on each_player(team: All, player: All) { n = 5; wait(1); half(); }",
    );
    assert!(has(&partly, "W0608", "possible"), "{:?}", findings(&partly));
    // And one whose own call reads first.
    let nested = prog(
        "#[subroutine] fn show() { small_message(all_players(), format!(\"{n}\")); }\n#[subroutine] fn outer() { show(); n = 1; }\nrule \"p\" on each_player(team: All, player: All) { n = 5; wait(1); outer(); }",
    );
    assert!(has(&nested, "W0608", "possible"), "{:?}", findings(&nested));
}

#[test]
fn another_rule_writing_the_global_is_a_heuristic() {
    let p = prog(
        "rule \"g\" { n = 5; wait(1); small_message(all_players(), format!(\"{n}\")); }\nrule \"h\" on died(team: All, player: All) { n = 1; }",
    );
    assert!(has(&p, "W0608", "heuristic"), "{:?}", findings(&p));
}

// ------------------------------------------------------------------ W0609

#[test]
fn a_condition_on_a_value_never_given_is_proven() {
    let p = prog(
        "rule \"a\" on died(team: All, player: All) { x = 1; }\nrule \"b\" when x == 3 { small_message(all_players(), \"never\"); }",
    );
    assert!(has(&p, "W0609", "proven"), "{:?}", findings(&p));
    let can = prog(
        "rule \"a\" on died(team: All, player: All) { x = 3; }\nrule \"b\" when x == 3 { small_message(all_players(), \"yes\"); }",
    );
    quiet(&can, "W0609");
    let computed = prog(
        "rule \"a\" on died(team: All, player: All) { x = n + 1; }\nrule \"b\" when x == 3 { small_message(all_players(), \"maybe\"); }",
    );
    quiet(&computed, "W0609");
    // Two conditions that contradict each other's variable values.
    let both = prog(
        "rule \"a\" on died(team: All, player: All) { x = 1; n = 2; }\nrule \"b\" when x == 1 && n == 1 { small_message(all_players(), \"never\"); }",
    );
    assert!(has(&both, "W0609", "proven"), "{:?}", findings(&both));
    // Number against bool compares as bool in game (check A11).
    let truthy = prog(
        "rule \"a\" on died(team: All, player: All) { x = 7; }\nrule \"b\" when x == true { small_message(all_players(), \"yes\"); }",
    );
    let _ = truthy;
}

#[test]
fn absolute_value_of_a_constant_is_constant() {
    // `Absolute Value` is its own operation in the simulator (it takes a
    // vector's length), and a constant one is decided as any other.
    let never = prog(
        "rule \"b\" when abs(x_component_of(vector(-1, 0, 0))) > 2 { small_message(all_players(), \"never\"); }",
    );
    assert!(has(&never, "W0609", "proven"), "{:?}", findings(&never));
}

// ------------------------------------------------------------------ W0604, W0611, W0612

#[test]
fn damage_in_a_damage_rule_feeds_itself() {
    let p = prog(
        "rule \"d\" on took_damage(team: All, player: All) { damage(event_player(), null, 1); }",
    );
    assert!(has(&p, "W0604", "possible"), "{:?}", findings(&p));
    quiet(
        &prog(
            "rule \"d\" on took_damage(team: All, player: All) { heal(event_player(), null, 1); }",
        ),
        "W0604",
    );
}

#[test]
fn a_wait_in_a_damage_rule_drops_events() {
    let p = prog("rule \"d\" on took_damage(team: All, player: All) { wait(1); x += 1; }");
    assert!(has(&p, "W0611", "possible"), "{:?}", findings(&p));
    quiet(
        &prog("rule \"d\" on died(team: All, player: All) { wait(1); x += 1; }"),
        "W0611",
    );
}

// ------------------------------------------------------------------ W0610

#[test]
fn the_attacker_read_after_a_wait_is_a_heuristic() {
    let p = prog("rule \"d\" on died(team: All, player: All) { wait(1); kill(attacker(), null); }");
    assert!(has(&p, "W0610", "heuristic"), "{:?}", findings(&p));
    // Before the wait, or the event player after it: nobody may have left.
    quiet(
        &prog("rule \"d\" on died(team: All, player: All) { kill(attacker(), null); wait(1); }"),
        "W0610",
    );
    quiet(
        &prog(
            "rule \"d\" on died(team: All, player: All) { wait(1); kill(event_player(), null); }",
        ),
        "W0610",
    );
    // Only on a path after the wait.
    quiet(
        &prog(
            "rule \"d\" on died(team: All, player: All) { if x > 0 { kill(attacker(), null); } else { wait(1); } }",
        ),
        "W0610",
    );
}

// ------------------------------------------------------------------ the corpus

/// Every example and behaviour program compiles with no proven finding:
/// they are correct programs, so a proven finding there would be a false
/// positive.
#[test]
fn correct_programs_have_no_proven_findings() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in [
        "examples",
        "crates/overrust-compiler/tests/behaviour",
        "verify",
    ] {
        for e in std::fs::read_dir(root.join(dir)).expect("dir").flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "ovr") {
                files.push(p);
            }
        }
    }
    assert!(files.len() > 5);
    for f in files {
        let src = std::fs::read_to_string(&f).expect("read");
        let mut sm = overrust_syntax::SourceMap::new();
        let root = sm.add(f.to_string_lossy(), src);
        let c = overrust_compiler::compile(
            &mut sm,
            root,
            &overrust_compiler::FsLoader,
            Options::default(),
        );
        let proven: Vec<_> = c
            .diags
            .list
            .iter()
            .filter(|d| d.confidence == Some("proven"))
            .map(|d| (d.code, d.message.clone()))
            .collect();
        assert!(proven.is_empty(), "{}: {proven:?}", f.display());
    }
}

// ------------------------------------------------------------------ simulated

fn simulated(src: &str) -> Vec<(&'static str, &'static str)> {
    let opts = Options {
        simulate: Some(overrust_workshop::analysis::Simulate {
            ticks: 3750,
            scenarios: overrust_workshop::sim::scenario::ScenarioSet::parse("skirmish").unwrap(),
        }),
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", src, opts);
    assert!(c.output.is_some(), "{:#?}", c.diags);
    c.diags
        .list
        .iter()
        .filter_map(|d| {
            d.confidence
                .filter(|&k| k == "simulated")
                .map(|k| (d.code, k))
        })
        .collect()
}

#[test]
fn simulated_games_show_texts_past_the_limit_and_growth() {
    let texts = prog("rule \"t\" { loop { create_hud_text(all_players(), \"hi\"); wait(0.1); } }");
    assert_eq!(simulated(&texts), [("W0651", "simulated")]);
    let fx = prog(
        "rule \"fx\" on each_player(team: All, player: All) { loop { create_effect(all_players(), Effect::Sphere, Color::Red, event_player(), 1); wait(0.5); } }",
    );
    assert_eq!(simulated(&fx), [("W0651", "simulated")]);
    // Destroyed again: no growth.
    let kept = prog(
        "rule \"t\" { loop { create_hud_text(all_players(), \"hi\"); wait(0.1); destroy_hud_text(last_text_id()); } }",
    );
    assert_eq!(simulated(&kept), []);
    let swap = prog(
        "rule \"fx\" on each_player(team: All, player: All) { loop { destroy_all_effects(); create_effect(all_players(), Effect::Sphere, Color::Red, event_player(), 1); wait(0.5); } }",
    );
    assert_eq!(simulated(&swap), []);
}

#[test]
fn simulated_games_show_long_arrays_endless_ticks_and_deep_calls() {
    let arr = "global log: Array<Number> = [];\nrule \"g\" { loop { log.push(1); wait(0.02); } }";
    assert_eq!(simulated(arr), [("W0652", "simulated")]);
    let short = "global log: Array<Number> = [];\nrule \"g\" { loop { log.push(1); if log.len() > 50 { log = []; } wait(0.02); } }";
    assert_eq!(simulated(short), []);
    let spin = prog(
        "rule \"s\" when n > 20 { while n > 0 { n += 1; } }\nrule \"t\" { loop { n += 1; wait(0.1); } }",
    );
    assert_eq!(simulated(&spin), [("W0650", "simulated")]);
    let deep = prog(
        "#[subroutine] fn d() { x += 1; d(); }\nrule \"r\" when n > 3 { d(); }\nrule \"t\" { loop { n += 1; wait(0.1); } }",
    );
    assert_eq!(simulated(&deep), [("W0653", "simulated")]);
}

// ------------------------------------------------------------------ W0602

/// A loop over an array of players runs at most once per player: its
/// stretch is priced, not unbounded; a loop over another array is not.
#[test]
fn a_loop_over_players_is_bounded_by_the_player_count() {
    let stretch = |body: &str| {
        let src = format!(
            "global arr: Array<Number> = [];\nrule \"r\" {{ {body} wait(1); loop_if_condition_is_true(); }}"
        );
        let opts = Options {
            stretches: true,
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", &src, opts);
        assert!(c.output.is_some(), "{:?}", c.diags);
        c.analysis.stretches[0].1
    };
    let players = stretch("for p in all_players().filter(|p| p.is_alive()) { heal(p, null, 1); }");
    assert!(players.is_finite() && players > 12.0, "{players}");
    assert!(stretch("for a in arr { arr.push(a); }").is_infinite());
}

/// Found by review: another rule's `For` reusing the loop's temporary
/// variable made the loop over players unbounded.
#[test]
fn another_rule_reusing_a_temporary_keeps_the_player_bound() {
    let src = "global x: Number = 0;\nrule \"heavy\" { for p in all_players() { kill(p, null); } wait(1); }\nrule \"unrelated\" { for i in 0..3 { x += i; } }";
    let opts = Options {
        stretches: true,
        ..Options::default()
    };
    let (c, _) = compile_str("t.ovr", src, opts);
    assert!(c.output.is_some(), "{:?}", c.diags);
    let heavy = c
        .analysis
        .stretches
        .iter()
        .find(|s| s.0 == "heavy")
        .unwrap();
    assert!(heavy.1.is_finite(), "{:?}", c.analysis.stretches);
}

// ------------------------------------------------------------------ review

/// Programs the adversarial review wrote: each was a false or a missed
/// finding.
#[test]
fn a_creation_or_append_behind_a_guard_is_not_proven() {
    let src = "global made: Bool = false;\nglobal recent: Array<Number> = [];\n\
        rule \"hud\" { loop { if !made { create_hud_text(all_players(), \"score\"); made = true; } wait(1); } }\n\
        rule \"ten\" { loop { if recent.len() < 10 { recent.push(total_time_elapsed()); } wait(1); } }";
    let f = findings(src);
    for code in ["W0605", "W0607"] {
        assert!(f.contains(&(code, "heuristic")), "{code}: {f:?}");
        assert!(!f.contains(&(code, "proven")), "{code}: {f:?}");
        assert!(!f.contains(&(code, "possible")), "{code}: {f:?}");
    }
    // Unguarded, it is still proven.
    let p = prog("rule \"hud\" { loop { create_hud_text(all_players(), \"s\"); wait(1); } }");
    assert!(has(&p, "W0605", "proven"), "{:?}", findings(&p));
}

#[test]
fn an_allowed_loop_does_not_hide_another() {
    let p = prog(
        "#[allow(W0601)]\nfn deliberate() { loop { x += 1; } }\nrule \"two\" { if flag { deliberate(); } else { loop { n += 1; } } }",
    );
    let f = findings(&p);
    assert_eq!(f.iter().filter(|c| c.0 == "W0601").count(), 1, "{f:?}");
}

#[test]
fn allow_on_a_rule_covers_what_is_inlined_into_it() {
    let p = prog(
        "fn banner() { create_hud_text(all_players(), \"b\"); }\n#[allow(W0605)]\nrule \"r\" on died(team: All, player: All) { banner(); }",
    );
    quiet(&p, "W0605");
}

fn workshop_findings(text: &str) -> Vec<(&'static str, Option<&'static str>)> {
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let c = compile_program(p, Options::default());
    c.diags
        .list
        .iter()
        .filter(|d| d.confidence.is_some())
        .map(|d| (d.code, d.confidence))
        .collect()
}

#[test]
fn a_huge_skip_and_an_unmet_loop_if_false_are_no_loops() {
    let skip = "variables { global: 0: x }\nrule(\"s\") { event { Ongoing - Global; } actions { Skip(99999999999999999999999); Global.x += 1; } }\n";
    assert_eq!(workshop_findings(skip), []);
    let lif = "variables { global: 0: x }\nrule(\"a\") { event { Ongoing - Global; } actions { Global.x += 1; Loop If Condition Is False; } }\n\
        rule(\"b\") { event { Ongoing - Global; } conditions { Global.x > 0; } actions { Small Message(All Players(All Teams), Custom String(\"hi\")); Loop If Condition Is False; } }\n";
    assert_eq!(workshop_findings(lif), []);
    // Loop If Condition Is True with conditions nothing changes: forever.
    let lit = "variables { global: 0: x }\nrule(\"c\") { event { Ongoing - Global; } actions { Global.x += 1; Loop If Condition Is True; } }\n";
    assert!(workshop_findings(lit).contains(&("W0601", Some("proven"))));
}

/// `--goal size` merges what two rules repeat into one subroutine, with
/// one place in the source: the finding in each rule is still reported,
/// and `#[allow]` on one does not silence the other's.
#[test]
fn outlining_hides_no_finding() {
    let rule = |name: &str, wait: u32| {
        format!(
            "rule \"{name}\" {{ while true {{ wait({wait}); n += 1;
            small_message(all_players(Team::AllTeams), format!(\"tick {{}}\", n));
            create_hud_text(visible_to: all_players(Team::AllTeams), header: format!(\"Round {{}} of {{}}\", n, n + 5), location: HudLocation::Left); }} }}\n"
        )
    };
    let leaks = |src: &str, goal: Goal| {
        let opts = Options {
            goal,
            ..Options::default()
        };
        let (c, _) = compile_str("t.ovr", src, opts);
        let out = c.output.expect("compiles");
        let n = (c.diags.list.iter()).filter(|d| d.code == "W0605").count();
        (n, out.contains("_outline"))
    };
    let (a, b) = (rule("a", 1), rule("b", 2));
    for (src, want) in [
        (format!("global n: Number;\n{a}{b}"), 2),
        (format!("global n: Number;\n#[allow(W0605)]\n{a}{b}"), 1),
        (format!("global n: Number;\n{a}#[allow(W0605)]\n{b}"), 1),
    ] {
        assert_eq!(leaks(&src, Goal::default()), (want, false), "{src}");
        assert_eq!(leaks(&src, Goal::Size), (want, true), "{src}");
    }
}
