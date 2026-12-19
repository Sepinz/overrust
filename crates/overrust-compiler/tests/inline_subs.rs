//! `inline-subs` (M3-a): a subroutine with one `Call Subroutine` is written
//! in place of the call under `--goal size` and `--experimental
//! inline-subs`; the default goal keeps every subroutine. Each case is
//! judged by the shape of the output (which subroutines go, what the
//! caller holds) and, where the simulator can see it, by running both
//! builds in every scenario against the unoptimised program.
//!
//! The simulator cannot see what inlining guards against: event values a
//! global rule may not hold (the game refuses the paste, G8), `Last ...`
//! values that would cross a call, the conditions an `Abort If Condition`
//! or a `Wait(..., Abort When False)` tests (G5). Those are held by the
//! shape assertions. `tests/behaviour/inline_subs.ovr` checks the values
//! in every mode.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, simulate};

fn size() -> Options {
    Options {
        goal: Goal::Size,
        ..Options::default()
    }
}

fn flag() -> Options {
    Options {
        experimental: Experimental::only("inline-subs"),
        ..Options::default()
    }
}

fn output(src: &str, opts: Options) -> String {
    let (c, _) = compile_str("t.ovr", src, opts);
    assert!(
        c.diags.list.iter().all(|d| !d.code.starts_with('E')),
        "{:?}",
        c.diags.list
    );
    c.output.expect("compiles")
}

fn program(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// Runs the unoptimised and the `opts` build in every scenario and in the
/// scripted world: they must act alike and end with the same values.
fn same_behaviour(src: &str, opts: Options) {
    let reference = program(&output(
        src,
        Options {
            optimize: false,
            ..Options::default()
        },
    ));
    let optimised = program(&output(src, opts));
    let mut worlds: Vec<(String, Config)> = ScenarioSet::parse("all")
        .expect("scenarios")
        .list()
        .into_iter()
        .map(|s| (s.name.to_string(), s.config(500)))
        .collect();
    worlds.push((
        "scripted".into(),
        Config {
            ticks: 500,
            scripted: true,
            ..Config::default()
        },
    ));
    for (name, cfg) in &worlds {
        let (a, b) = (simulate(&reference, cfg), simulate(&optimised, cfg));
        assert!(
            !a.effects.is_empty(),
            "the reference does nothing in {name}"
        );
        assert_eq!(difference(&a, &b), None, "world {name}");
    }
}

/// How many `Call Subroutine(name)` the output holds, and whether the
/// subroutine still has its rule.
fn calls(out: &str, name: &str) -> (usize, bool) {
    (
        out.matches(&format!("Call Subroutine({name})")).count(),
        out.contains(&format!("rule(\"{name}\")")),
    )
}

const HEAD: &str = "global n: Number = 0;\nglobal m: Number = 0;\n";

#[test]
fn the_size_goal_and_the_flag_inline_a_single_call_and_the_default_does_not() {
    let src = format!(
        "{HEAD}#[subroutine(global)]\nfn once(k: Number) {{ n += k; small_message(all_players(), format!(\"{{}}\", n)); }}\n\
         rule \"r\" {{ wait(0.1); m = 3; once(m); once_more(); }}\n\
         #[subroutine(global)]\nfn once_more() {{ m += 1; small_message(all_players(), format!(\"{{}}\", m)); }}\n"
    );
    let base = output(&src, Options::default());
    assert_eq!(calls(&base, "once"), (1, true));
    for opts in [size(), flag()] {
        let out = output(&src, opts);
        assert_eq!(calls(&out, "once"), (0, false), "{out}");
        assert_eq!(calls(&out, "once_more"), (0, false), "{out}");
        same_behaviour(&src, opts);
    }
}

#[test]
fn two_calls_a_start_rule_and_recursion_keep_the_subroutine() {
    let two = format!(
        "{HEAD}#[subroutine(global)]\nfn twice() {{ n += 1; small_message(all_players(), format!(\"{{}}\", n)); }}\n\
         rule \"r\" {{ twice(); }}\nrule \"s\" {{ wait(0.2); twice(); }}\n"
    );
    assert_eq!(calls(&output(&two, flag()), "twice"), (2, true));
    let started = format!(
        "{HEAD}#[subroutine(global)]\nfn bg() {{ n += 1; small_message(all_players(), format!(\"{{}}\", n)); }}\n\
         rule \"r\" {{ bg(); }}\nrule \"s\" {{ wait(0.2); start_rule(bg, StartRuleBehavior::RestartRule); }}\n"
    );
    let out = output(&started, flag());
    assert_eq!(calls(&out, "bg"), (1, true), "{out}");
    let recursive = format!(
        "{HEAD}#[subroutine(global)]\nfn down(k: Number) {{ if k <= 0 {{ return; }} n += k; down(k - 1); }}\n\
         rule \"r\" {{ wait(0.1); m = 3; down(m); small_message(all_players(), format!(\"{{}}\", n)); }}\n"
    );
    let out = output(&recursive, flag());
    assert!(out.contains("rule(\"down\")"), "{out}");
    same_behaviour(&recursive, flag());
}

#[test]
fn early_returns_become_else_arms() {
    let src = format!(
        "{HEAD}#[subroutine(global)]\nfn clamp(x: Number) -> Number {{ if x > 10 {{ return 10; }} n += 1; x + 1 }}\n\
         rule \"r\" {{ wait(0.1); m = 4; m = clamp(m); small_message(all_players(), format!(\"{{}} {{}}\", m, n)); \
         m = 40; n = clamp(m); small_message(all_players(), format!(\"{{}}\", n)); }}\n"
    );
    // Two calls: kept. One call (below): inlined with its `return`.
    assert!(output(&src, flag()).contains("rule(\"clamp\")"));
    let one = format!(
        "{HEAD}#[subroutine(global)]\nfn clamp(x: Number) -> Number {{ if x > 10 {{ return 10; }} n += 1; x + 1 }}\n\
         rule \"r\" {{ wait(0.1); m = 40; m = clamp(m); small_message(all_players(), format!(\"{{}} {{}}\", m, n)); }}\n"
    );
    let out = output(&one, flag());
    assert_eq!(calls(&out, "clamp"), (0, false), "{out}");
    assert!(!out.contains("Abort"), "{out}");
    assert!(out.contains("Else;"), "{out}");
    same_behaviour(&one, flag());
}

#[test]
fn a_waiting_subroutine_is_inlined_with_its_wait() {
    let src = format!(
        "{HEAD}#[subroutine(global)]\nfn slow() {{ n += 1; wait(0.25); n += 1; }}\n\
         rule \"r\" {{ wait(0.1); slow(); small_message(all_players(), format!(\"{{}}\", n)); }}\n\
         rule \"s\" {{ wait(0.2); small_message(all_players(), format!(\"{{}}\", n)); }}\n"
    );
    let out = output(&src, flag());
    assert_eq!(calls(&out, "slow"), (0, false), "{out}");
    same_behaviour(&src, flag());
    // A wait that tests the calling rule's conditions stays a subroutine
    // (G5 read one level only).
    let cond = format!(
        "{HEAD}#[subroutine(global)]\nfn slow() {{ n += 1; wait(0.25, WaitBehavior::AbortWhenFalse); n += 1; }}\n\
         rule \"r\" when m == 0 {{ wait(0.1); slow(); }}\n"
    );
    assert_eq!(calls(&output(&cond, flag()), "slow"), (1, true));
}

#[test]
fn the_event_player_and_its_variables_are_the_caller_s() {
    let src = "player mine: Number = 0;\nglobal total: Number = 0;\n\
         #[subroutine(player)]\nfn mark(k: Number) { mine += k + slot_of(event_player()); }\n\
         rule \"p\" on each_player(team: All, player: All) { wait(0.1); mark(10); total += mine; \
         small_message(event_player(), format!(\"{}\", mine)); }\n";
    let out = output(src, flag());
    assert_eq!(calls(&out, "mark"), (0, false), "{out}");
    same_behaviour(src, flag());
}

#[test]
fn damage_values_move_into_a_rule_whose_event_gives_them() {
    let src = "global seen: Number = 0;\n\
         #[subroutine(player)]\nfn note() { seen += event_damage(); small_message(all_players(), format!(\"{}\", victim())); }\n\
         rule \"hurt\" on took_damage(team: All, player: All) { note(); }\n";
    let out = output(src, flag());
    assert_eq!(calls(&out, "note"), (0, false), "{out}");
}

// ---- Workshop text (OverPy's input reaches the pass the same way)

fn ow(src: &str, opts: Options) -> String {
    compile_program(program(src), opts)
        .output
        .expect("compiles")
}

#[test]
fn event_values_never_move_into_a_global_rule() {
    let src = "variables { global: 0: a player: 0: a } subroutines { 0: s }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Call Subroutine(s); } }\n\
        rule(\"s\") { event { Subroutine; s; } actions { Global.a = Event Player; Small Message(All Players(All Teams), Custom String(\"x\")); } }\n";
    let out = ow(src, size());
    assert_eq!(calls(&out, "s"), (1, true), "{out}");
}

#[test]
fn healing_values_stay_in_a_subroutine() {
    // G3 and G7 read `Victim`, `Attacker` and `Event Damage` only.
    let src = "variables { global: 0: a } subroutines { 0: s }\n\
        rule(\"r\") { event { Player Received Healing; All; All; } actions { Call Subroutine(s); } }\n\
        rule(\"s\") { event { Subroutine; s; } actions { Global.a = Event Healing; Small Message(All Players(All Teams), Custom String(\"x\")); } }\n";
    let out = ow(src, size());
    assert_eq!(calls(&out, "s"), (1, true), "{out}");
}

#[test]
fn an_abort_if_condition_keeps_the_subroutine() {
    let src = "variables { global: 0: a } subroutines { 0: s }\n\
        rule(\"r\") { event { Ongoing - Global; } conditions { Global.a == 0; } actions { Call Subroutine(s); Global.a = 2; } }\n\
        rule(\"s\") { event { Subroutine; s; } actions { Abort If Condition Is False; Global.a = 1; } }\n";
    let out = ow(src, size());
    assert_eq!(calls(&out, "s"), (1, true), "{out}");
}

#[test]
fn a_disabled_caller_keeps_its_call() {
    // The author turned the rule off: it stays as written, call included.
    let src = "variables { global: 0: a } subroutines { 0: s }\n\
        disabled rule(\"r\") { event { Ongoing - Global; } actions { Call Subroutine(s); } }\n\
        rule(\"s\") { event { Subroutine; s; } actions { Global.a = 1; Small Message(All Players(All Teams), Custom String(\"x\")); } }\n";
    let out = ow(src, size());
    assert_eq!(calls(&out, "s"), (1, true), "{out}");
}

#[test]
fn a_subroutine_rule_with_conditions_keeps_them() {
    let src = "variables { global: 0: a 1: b } subroutines { 0: s }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Call Subroutine(s); } }\n\
        rule(\"s\") { event { Subroutine; s; } conditions { Global.a == 1; } actions { Global.b = 1; Small Message(All Players(All Teams), Custom String(\"x\")); } }\n";
    let out = ow(src, size());
    assert_eq!(calls(&out, "s"), (1, true), "{out}");
}

#[test]
fn a_body_whose_callee_tests_the_rule_s_conditions_keeps_the_subroutine() {
    // `w`, called twice, waits with `Abort When False`: it tests the
    // conditions of the rule that called it, through `s` (G5 read one
    // level). `s`, called once, stays a subroutine.
    let src = "variables { global: 0: a 1: b } subroutines { 0: s 1: w }\n\
        rule(\"r\") { event { Ongoing - Global; } conditions { Global.a == 0; } actions { Call Subroutine(s); Global.b = 2; } }\n\
        rule(\"q\") { event { Ongoing - Global; } actions { Wait(0.5, Ignore Condition); Call Subroutine(w); } }\n\
        rule(\"s\") { event { Subroutine; s; } actions { Global.b = 1; Call Subroutine(w); } }\n\
        rule(\"w\") { event { Subroutine; w; } actions { Wait(0.1, Abort When False); Global.b += 1; } }\n";
    let out = ow(src, size());
    assert_eq!(calls(&out, "s"), (1, true), "{out}");
}

#[test]
fn a_counted_jump_over_the_call_keeps_the_subroutine() {
    let src = "variables { global: 0: a 1: b } subroutines { 0: s }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Skip If(Global.a == 0, 2); Call Subroutine(s); Global.b = 7; \
        Small Message(All Players(All Teams), Custom String(\"{0} {1}\", Global.a, Global.b)); } }\n\
        rule(\"s\") { event { Subroutine; s; } actions { Global.a += 1; Global.b = 3; Global.b += 1; } }\n";
    // A rule with a counted jump keeps its actions exactly as written
    // (language.md): the call stays, and the jump with it.
    let out = ow(src, size());
    assert_eq!(calls(&out, "s"), (1, true), "{out}");
    assert!(out.contains("Skip If(Global.a == 0, 2);"), "{out}");
    let reference = program(src);
    let inlined = program(&out);
    let cfg = Config {
        ticks: 100,
        ..Config::default()
    };
    let (a, b) = (simulate(&reference, &cfg), simulate(&inlined, &cfg));
    assert!(!a.effects.is_empty());
    assert_eq!(difference(&a, &b), None);
}

// ---- An arm that aborts on some of its paths only (review, 2026-12-17)

/// Runs `prog` unoptimised and compiled with `opts` in the scripted world;
/// they must end alike.
fn same_program_behaviour(prog: &Program, opts: Options) {
    let off = Options {
        optimize: false,
        ..Options::default()
    };
    let a = program(&compile_program(prog.clone(), off).output.expect("compiles"));
    let b = program(
        &compile_program(prog.clone(), opts)
            .output
            .expect("compiles"),
    );
    let cfg = Config {
        ticks: 100,
        scripted: true,
        ..Config::default()
    };
    let (x, y) = (simulate(&a, &cfg), simulate(&b, &cfg));
    assert!(!x.effects.is_empty());
    assert_eq!(difference(&x, &y), None);
}

#[test]
fn code_after_an_if_never_runs_on_a_path_that_returned() {
    // `b += 10` follows the outer `If`: it goes, once, into the one branch
    // that may end normally (the inner `If`'s missing `Else`).
    let src = "global a: Number = 0;\nglobal b: Number = 0;\nglobal d: Number = 0;\n\
        #[subroutine]\nfn s() {\n    if a == 1 {\n        d += 1;\n        if b == 0 { return; }\n    } else {\n        return;\n    }\n    b += 10;\n}\n\
        rule \"r\" {\n    wait(0.1);\n    a = 1;\n    s();\n    small_message(all_players(), format!(\"{} {}\", b, d));\n}\n";
    for opts in [size(), flag()] {
        let out = output(src, opts);
        assert_eq!(calls(&out, "s"), (0, false), "{out}");
        same_behaviour(src, opts);
    }
}

#[test]
fn workshop_text_with_a_partly_aborting_arm_is_written_in_place() {
    let src = "variables { global: 0: a 1: b 2: c 3: d } subroutines { 0: s }\n\
        rule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a = 1; Call Subroutine(s); \
        Small Message(All Players(All Teams), Custom String(\"{0} {1}\", Global.b, Global.d)); } }\n\
        rule(\"s\") { event { Subroutine; s; } actions { If(Global.a == 1); If(Global.b == 0); Global.d += 100; Abort; End; \
        Global.d += 5; Else; Global.d += 9; Abort; End; Global.b += 10; } }\n";
    for opts in [size(), flag()] {
        let out = ow(src, opts);
        assert_eq!(calls(&out, "s"), (0, false), "{out}");
        same_program_behaviour(&program(src), opts);
    }
}

#[test]
fn code_that_would_be_copied_or_an_abort_in_a_loop_keeps_the_subroutine() {
    // Two branches may end normally and code follows: it would be copied.
    let copied = "If(Global.a == 1); Abort If(Global.b == 0); Global.d += 5; Else; Global.d += 9; End;         Global.b += 10;";
    // An `Abort` in a loop.
    let looped = "While(Global.c < 3); Global.c += 1; Abort If(Global.b == 2); End; Global.d += 1;";
    for body in [copied, looped] {
        let src = format!(
            "variables {{ global: 0: a 1: b 2: c 3: d }} subroutines {{ 0: s }}\n\
            rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.1, Ignore Condition); Global.a = 1; \
            Global.b = 2; Call Subroutine(s); \
            Small Message(All Players(All Teams), Custom String(\"{{0}} {{1}}\", Global.b, Global.d)); }} }}\n\
            rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ {body} }} }}\n"
        );
        for opts in [size(), flag()] {
            let out = ow(&src, opts);
            assert_eq!(calls(&out, "s"), (1, true), "{out}");
            same_program_behaviour(&program(&src), opts);
        }
    }
}

#[test]
fn overpy_with_a_partly_aborting_arm_is_written_in_place() {
    let src = "globalvar a\nglobalvar b\nglobalvar d\n\n\
        def s():\n    @Name \"guarded\"\n    if a == 1:\n        if b == 0:\n            d += 100\n            return\n        d += 5\n    else:\n        d += 9\n        return\n    b += 10\n\n\
        rule \"r\":\n    wait(0.1)\n    a = 1\n    s()\n    smallMessage(getAllPlayers(), \"{} {}\".format(b, d))\n";
    let mut sm = overrust_syntax::SourceMap::new();
    let file = sm.add("t.opy", src);
    let mut d = Diagnostics::new();
    let mut load = |_: &std::path::Path| Err::<String, String>("nothing to include".into());
    let prog = overrust_compiler::overpy::compile(
        &mut sm,
        file,
        std::path::Path::new("t.opy"),
        &mut load,
        &mut d,
    );
    assert!(!d.has_errors(), "{:?}", d.list);
    for opts in [size(), flag()] {
        let out = compile_program(prog.clone(), opts)
            .output
            .expect("compiles");
        assert_eq!(out.matches("Call Subroutine(").count(), 0, "{out}");
        same_program_behaviour(&prog, opts);
    }
}
