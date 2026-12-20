//! F2 (M3-a part 2): under `--goal size` a function inlined at several
//! calls becomes one subroutine, its parameters passed through variables,
//! when the program is smaller for it and nothing it means changes. Each
//! case is judged by the shape of the output (is there a rule named after
//! the function) and, where the simulator can see it, by running both
//! builds in every scenario against the unoptimised program.
//! `tests/behaviour/auto_subs.ovr` checks the values in every mode.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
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

/// The unoptimised and the `--goal size` builds act alike in every
/// scenario and in the scripted world.
fn same_behaviour(src: &str) {
    let reference = program(&output(
        src,
        Options {
            optimize: false,
            ..Options::default()
        },
    ));
    let optimised = program(&output(src, size()));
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

/// Whether the output has a subroutine named `name`.
fn has_sub(out: &str, name: &str) -> bool {
    out.contains(&format!("rule(\"{name}\")"))
}

/// The globals, and a rule that works every tick, as in a real mode.
const HEAD: &str = "global n: Number = 0;\nglobal m: Number = 0;\nglobal h: Number = 0;\nglobal e: EntityId = null;\nglobal e2: EntityId = null;\n\
    global busy: Number = 0;\n\
    rule \"busy\" { while true { busy += 1; busy = busy * 2 % 97; busy += 3; busy = busy * 5 % 89; busy += 7; busy = busy * 3 % 83; wait(0.016); } }\n";

/// A body of some size: worth a subroutine when called twice or more.
fn body(arg: &str) -> String {
    (0..4)
        .map(|i| format!("small_message(all_players(), format!(\"{i} {{}}\", {arg}));"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_function_called_with_different_arguments_becomes_one_subroutine() {
    let b = body("k + n");
    let src = format!(
        "{HEAD}fn note(k: Number) {{ n += k; {b} }}\n\
         rule \"a\" {{ wait(0.1); m = 2; note(m); note(m * 3); }}\n\
         rule \"b\" on each_player(team: All, player: All) {{ wait(0.2); note(slot_of(event_player())); }}\n"
    );
    let out = output(&src, size());
    assert!(has_sub(&out, "note"), "{out}");
    assert_eq!(out.matches("Call Subroutine(note)").count(), 3, "{out}");
    // Smaller than inlined, and only under `--goal size`.
    let default = output(&src, Options::default());
    assert!(!has_sub(&default, "note"), "{default}");
    let count = |t: &str| overrust_workshop::count::count(&program(t)).elements;
    assert!(count(&out) < count(&default));
    same_behaviour(&src);
}

#[test]
fn a_method_and_a_statement_bodied_result_may_be_one() {
    let b = body("self.w");
    let src = format!(
        "{HEAD}struct R {{ w: Number, h: Number }}\n\
         impl R {{ fn show(self) {{ n += self.w * self.h; {b} }} }}\n\
         fn sum_to(x: Number) -> Number {{ let mut s = 0; for i in 0..x {{ s += i; }} {} s }}\n\
         rule \"a\" {{ wait(0.1); m = 3; let r = R {{ w: m, h: 2 }}; r.show(); let q = R {{ w: 1, h: m }}; q.show(); \
         h = sum_to(m) + sum_to(m + 2); small_message(all_players(), format!(\"{{}} {{}}\", n, h)); }}\n",
        body("s")
    );
    let out = output(&src, size());
    assert!(has_sub(&out, "R_show"), "{out}");
    assert!(has_sub(&out, "sum_to"), "{out}");
    same_behaviour(&src);
}

#[test]
fn a_parameter_in_an_argument_the_game_keeps_evaluating_stays_inlined() {
    // As a subroutine, the next call would change what the first text
    // shows: the text reads the parameter's variable.
    let b = body("t");
    let src = format!(
        "{HEAD}fn label(t: Number) {{ create_hud_text(all_players(), format!(\"{{}}\", t)); {b} }}\n\
         rule \"a\" {{ wait(0.1); m = 4; label(m); label(m + 1); label(m + 2); }}\n"
    );
    let out = output(&src, size());
    assert!(!has_sub(&out, "label"), "{out}");
}

#[test]
fn a_function_that_waits_stays_inlined() {
    let b = body("k");
    let src = format!(
        "{HEAD}fn slow(k: Number) {{ n += k; wait(0.1); {b} }}\n\
         rule \"a\" {{ wait(0.1); m = 1; slow(m); slow(m + 1); slow(m + 2); }}\n"
    );
    assert!(!has_sub(&output(&src, size()), "slow"));
    // A parameter read after a wait keeps a variable of its own, which
    // keeps the function inlined too; one with no parameter keeps none,
    // and the wait alone keeps it inlined.
    let b = body("n");
    let src = format!(
        "{HEAD}fn slow() {{ {b} wait(0.1); n += 1; }}\n\
         rule \"a\" {{ wait(0.1); slow(); slow(); slow(); }}\n"
    );
    assert!(!has_sub(&output(&src, size()), "slow"), "{src}");
    same_behaviour(&src);
}

#[test]
fn closures_mut_self_and_generics_stay_inlined() {
    let b = body("n");
    let src = format!(
        "{HEAD}struct C {{ v: Number }}\n\
         impl C {{ fn grow(&mut self) {{ self.v += 1; {b} }} }}\n\
         fn each(f: fn(Number)) {{ f(1); f(2); {b} }}\n\
         fn twice<T>(x: T) {{ n += 1; {b} }}\n\
         rule \"a\" {{ wait(0.1); let mut c = C {{ v: 0 }}; c.grow(); c.grow(); c.grow(); \
         each(|x| small_message(all_players(), format!(\"{{}}\", x))); each(|x| small_message(all_players(), format!(\"{{}}\", x * 2))); twice(1); twice(2); twice(3); h = c.v; }}\n"
    );
    let out = output(&src, size());
    for f in ["C_grow", "each", "twice"] {
        assert!(!has_sub(&out, f), "{f}: {out}");
    }
}

#[test]
fn event_values_other_than_the_event_player_stay_inlined() {
    let b = body("event_damage()");
    let src = format!(
        "{HEAD}fn hurt(k: Number) {{ n += event_damage() * k; {b} }}\n\
         rule \"a\" on took_damage(team: All, player: All) {{ hurt(1); hurt(2); hurt(3); }}\n"
    );
    assert!(!has_sub(&output(&src, size()), "hurt"));
}

#[test]
fn a_last_value_that_would_cross_the_call_stays_inlined() {
    // `Create Beam Effect` sets `Last Created Entity`, which no check read
    // across a call: the caller reads what the function made.
    let beam = "create_beam_effect(all_players(), BeamEffect::GoodBeam, vector(0, 0, 0), vector(1, 0, 0), Color::White, EffectReevaluation::None);";
    let b = body("k");
    let src = format!(
        "{HEAD}fn beam(k: Number) {{ {beam} {b} }}\n\
         rule \"a\" {{ wait(0.1); m = 1; beam(m); e = last_created_entity(); beam(m + 1); e2 = last_created_entity(); beam(m + 2); }}\n"
    );
    assert!(!has_sub(&output(&src, size()), "beam"));
    // Read in the function after it made it: the value stays inside.
    let src = format!(
        "{HEAD}global ids: Array<EntityId> = [];\n\
         fn beam(k: Number) {{ {beam} ids = ids.append_to_array(last_created_entity()); {b} }}\n\
         rule \"a\" {{ wait(0.1); m = 1; beam(m); beam(m + 1); beam(m + 2); }}\n"
    );
    assert!(has_sub(&output(&src, size()), "beam"));
}

// ---- Control actions, calls in loops and work (review, 2026-12-17)

/// `fn name(k)` with a body worth a subroutine, `ctl` in an `if`, called
/// three times from one rule (`calls` around each call).
fn with_control(name: &str, ctl: &str, helper: &str) -> String {
    let b = body("k + n");
    format!(
        "{HEAD}{helper}fn {name}(k: Number) {{ n += k; {b} if n > 3 {{ {ctl} }} m += 1; }}\n\
         rule \"a\" {{ wait(0.1); {name}(1); h += 1; {name}(2); h += 10; {name}(3); h += 100; \
         small_message(all_players(), format!(\"{{}} {{}} {{}}\", n, m, h)); }}\n"
    )
}

#[test]
fn a_function_with_a_control_action_of_its_own_stays_inlined() {
    // The control: without one it becomes a subroutine.
    let plain = with_control("guard", "h += 1000;", "");
    assert!(has_sub(&output(&plain, size()), "guard"), "{plain}");
    for ctl in [
        "abort();",
        "abort_if(m > 1);",
        "r#loop();",
        "loop_if(m > 100);",
        "skip(1);",
        "skip_if(m > 1, 1);",
    ] {
        let src = with_control("guard", ctl, "");
        let out = output(&src, size());
        assert!(!has_sub(&out, "guard"), "{ctl}: {out}");
        if !ctl.contains("loop") {
            same_behaviour(&src);
        }
    }
}

#[test]
fn a_counted_jump_in_a_caller_keeps_its_calls_inlined() {
    // A `Skip If` counts the caller's actions: a call made a subroutine
    // there would change how many it jumps over (language.md, "Existing
    // Workshop code"). The jump over the call, onto it, and in a function
    // that inlines the call; the jump's own function is a caller too.
    let b = body("k + n");
    let f = format!("fn f(k: Number) {{ n += k; {b} m += 1; }}\n");
    let tail = "small_message(all_players(), format!(\"end {} {}\", n, m));";
    let plain = format!("{HEAD}{f}rule \"a\" {{ wait(0.1); h = 1; f(1); f(2); f(3); {tail} }}\n");
    assert!(has_sub(&output(&plain, size()), "f"), "{plain}");
    for (helper, rule) in [
        ("", "skip_if(h == 1, 2); f(1); f(2); f(3);"),
        ("", "skip_if(h == 1, 1); f(1); f(2); f(3);"),
        ("", "f(1); skip_if(h == 2, 1); f(2); f(3);"),
        (
            "fn g(x: Number) { skip_if(h == 1, 2); f(x); n += 7; }\n",
            "g(1); f(2); f(3);",
        ),
    ] {
        let src = format!("{HEAD}{f}{helper}rule \"a\" {{ wait(0.1); h = 1; {rule} {tail} }}\n");
        let out = output(&src, size());
        assert!(!has_sub(&out, "f"), "{rule}: {out}");
        same_behaviour(&src);
    }
}

#[test]
fn a_disabled_copy_under_a_jump_keeps_its_actions() {
    // The independent review's `dis.ovr`: a jump counts the disabled
    // actions of a copy too, which as a disabled call would be fewer, and
    // `Skip(3)` would land past `m += 100`.
    let src = "global n: Number = 0;\nglobal m: Number = 0;\nglobal o: Number = 0;\nglobal k1: Number = 0;\n\
        fn bump(k: Number) { n += k * 7 + o * 3; o += k * 11 + n * 5; m += k * 13 + o * 2; n += m * 17 + k; o += n * 19 + m; \
        small_message(all_players(), format!(\"{} {} {}\", n, o, m)); }\n\
        rule \"Jumps\" { wait(1); skip(3); #[disabled] bump(k1); m += 100; small_message(all_players(), format!(\"m {}\", m)); }\n\
        rule \"Other\" { wait(2); bump(k1 + 1); }\n\
        rule \"Third\" { wait(3); bump(k1 + 2); }\n\
        rule \"Fourth\" { wait(4); bump(k1 + 3); }\n";
    let out = output(src, size());
    assert!(!has_sub(&out, "bump"), "{out}");
    same_behaviour(src);
}

#[test]
fn a_control_action_in_a_function_it_inlines_counts_too() {
    let helper = "fn stop_if_big(x: Number) { if x > 5 { abort(); } }\n";
    let src = with_control("guard", "stop_if_big(n);", helper);
    let out = output(&src, size());
    assert!(!has_sub(&out, "guard"), "{out}");
    same_behaviour(&src);
}

#[test]
fn break_and_continue_count_only_outside_the_function_s_own_loops() {
    // Its own loop takes them: a subroutine as well as inlined.
    let own = with_control(
        "guard",
        "let mut i = 0; while i < k { i += 1; if i > 2 { r#break(); } h += i; }",
        "",
    );
    assert!(has_sub(&output(&own, size()), "guard"), "{own}");
    same_behaviour(&own);
    // The caller's loop: stays inlined.
    let b = body("k + n");
    for ctl in ["r#break();", "r#continue();"] {
        let src = format!(
            "{HEAD}fn stopper(k: Number) {{ n += k; {b} if n > 10 {{ {ctl} }} }}\n\
             rule \"a\" {{ wait(0.1); let mut i = 0; while i < 6 {{ i += 1; stopper(i); h += 1; }} \
             i = 0; while i < 6 {{ i += 1; stopper(i * 2); h += 10; }} \
             small_message(all_players(), format!(\"{{}} {{}}\", n, h)); }}\n"
        );
        let out = output(&src, size());
        assert!(!has_sub(&out, "stopper"), "{ctl}: {out}");
        same_behaviour(&src);
    }
}

#[test]
fn a_function_called_in_a_loop_stays_inlined() {
    let b = body("k + n");
    let src = format!(
        "{HEAD}fn note(k: Number) {{ n += k; {b} }}\n\
         rule \"a\" {{ wait(0.1); for i in 0..3 {{ note(i); }} note(m); }}\n"
    );
    assert!(!has_sub(&output(&src, size()), "note"));
    // In a loop of a function it is inlined into: the same.
    let src = format!(
        "{HEAD}fn note(k: Number) {{ n += k; {b} }}\n\
         fn all_three() {{ for i in 0..3 {{ note(i); }} }}\n\
         rule \"a\" {{ wait(0.1); all_three(); note(m); }}\n"
    );
    assert!(!has_sub(&output(&src, size()), "note"));
}

#[test]
fn calls_every_tick_are_made_and_add_work() {
    // Called every tick, beside no other work. The size goal keeps no
    // bound on work: the function is made a subroutine for the elements
    // it saves, and every run pays the calls and the writing of the
    // arguments (docs/optimisation.md, the adverse cases).
    let b = body("k + n");
    let src = format!(
        "global n: Number = 0;\nglobal m: Number = 0;\n\
         fn note(k: Number) {{ n += k; if n > 50 {{ {b} }} }}\n\
         rule \"a\" {{ wait(0.016); m += 1; note(m); note(m * 3); note(m + 7); r#loop(); }}\n"
    );
    assert!(has_sub(&output(&src, size()), "note"));
    same_behaviour(&src);
}

/// The subroutines `b` calls, at any depth of its blocks.
fn callees(p: &Program, b: &[overrust_workshop::ir::Stmt], out: &mut Vec<usize>) {
    use overrust_workshop::ir::{Expr, Stmt};
    let call = overrust_catalog::catalog()
        .action_by_ident("call_subroutine")
        .expect("call_subroutine");
    for s in b {
        match s {
            Stmt::Action { id, args, .. } if *id == call => {
                if let Some(Expr::SubRef(i)) = args.first().map(|a| p.expr(*a)) {
                    out.push(usize::from(i.0));
                }
            }
            Stmt::If {
                then, elifs, els, ..
            } => {
                callees(p, then, out);
                for (_, x) in elifs {
                    callees(p, x, out);
                }
                if let Some(x) = els {
                    callees(p, x, out);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => callees(p, body, out),
            Stmt::Action { .. } => {}
        }
    }
}

/// How deep the chain of calls from subroutine `s` goes, `s` included.
fn sub_depth(p: &Program, s: usize, seen: u32) -> usize {
    use overrust_workshop::ir::EventHeader;
    let body = p
        .rules
        .iter()
        .find(|r| matches!(r.event, EventHeader::Subroutine(i) if usize::from(i.0) == s));
    let below = body.map_or(0, |r| {
        let mut v = Vec::new();
        callees(p, &r.actions, &mut v);
        (v.into_iter())
            .map(|c| {
                if seen > 64 {
                    0
                } else {
                    sub_depth(p, c, seen + 1)
                }
            })
            .max()
            .unwrap_or(0)
    });
    1 + below
}

/// The longest chain of `Call Subroutine`s from a rule that is not a
/// subroutine's.
fn deepest_chain(p: &Program) -> usize {
    use overrust_workshop::ir::EventHeader;
    (p.rules.iter())
        .filter(|r| !matches!(r.event, EventHeader::Subroutine(_)))
        .flat_map(|r| {
            let mut v = Vec::new();
            callees(p, &r.actions, &mut v);
            v
        })
        .map(|s| sub_depth(p, s, 0))
        .max()
        .unwrap_or(0)
}

#[test]
fn no_chain_of_calls_is_deeper_than_outlining_allows() {
    // Each function calls the next twice: made subroutines all, the chain
    // from the rule would be four calls deep.
    let msgs = |t: &str| {
        (0..3)
            .map(|i| format!("small_message(all_players(), format!(\"{t}{i} {{}}\", k));"))
            .collect::<String>()
    };
    let src = format!(
        "global n: Number = 0;\n\
         fn d1(k: Number) {{ n += k; {} d2(k); d2(k + 1); }}\n\
         fn d2(k: Number) {{ n += k; {} d3(k); d3(k + 1); }}\n\
         fn d3(k: Number) {{ n += k; {} d4(k); d4(k + 1); }}\n\
         fn d4(k: Number) {{ n += k; {} }}\n\
         rule \"a\" {{ wait(0.1); d1(1); d1(n); }}\n",
        msgs("a"),
        msgs("b"),
        msgs("c"),
        msgs("d")
    );
    let out = output(&src, size());
    let made = ["d1", "d2", "d3", "d4"]
        .iter()
        .filter(|f| has_sub(&out, f))
        .count();
    assert!(made >= 2, "{out}");
    assert!(deepest_chain(&program(&out)) <= 3, "{out}");
    same_behaviour(&src);
}

#[test]
fn the_event_player_is_read_three_calls_deep_and_no_deeper() {
    // `f` reads `Event Player`. Made a subroutine under `d1` it is two
    // calls deep; under `d2` as well it is three, the level G11 read from
    // each-player rules (2026-12-17, game 2.26.0.1): it is made one. A
    // fourth level was never read: under `d3` too it stays inlined.
    let b = body("k + n");
    let f = format!(
        "global n: Number = 0;\nplayer mine: Number = 0;\n\
         fn f(k: Number) {{ mine += k + slot_of(event_player()); {b} }}\n"
    );
    let rule = "rule \"a\" on each_player(team: All, player: All) { wait(0.1); d1(1); d1(mine); \
        small_message(event_player(), format!(\"{} {}\", n, mine)); }\n";
    let two =
        format!("{f}#[subroutine(player)]\nfn d1(k: Number) {{ n += k; f(k); f(k + 2); }}\n{rule}");
    assert!(has_sub(&output(&two, size()), "f"), "{two}");
    let three = format!(
        "{f}#[subroutine(player)]\nfn d2(k: Number) {{ n += k; f(k); f(k + 1); }}\n\
         #[subroutine(player)]\nfn d1(k: Number) {{ n += k; d2(k); d2(k + 2); }}\n{rule}"
    );
    let out = output(&three, size());
    assert!(has_sub(&out, "d2") && has_sub(&out, "f"), "{out}");
    assert_eq!(deepest_chain(&program(&out)), 3, "{out}");
    same_behaviour(&three);
    let four = format!(
        "{f}#[subroutine(player)]\nfn d3(k: Number) {{ n += k; f(k); f(k + 1); }}\n\
         #[subroutine(player)]\nfn d2(k: Number) {{ n += k; d3(k); d3(k + 1); }}\n\
         #[subroutine(player)]\nfn d1(k: Number) {{ n += k; d2(k); d2(k + 2); }}\n{rule}"
    );
    let out = output(&four, size());
    assert!(has_sub(&out, "d3") && !has_sub(&out, "f"), "{out}");
    same_behaviour(&four);
    // A program whose own chain is four deep already (`d3` calls `d4`):
    // the chain is no deeper with `f` beside `d4`, but `f` reads `Event
    // Player`, and that was never read four calls down.
    let deep = format!(
        "{f}#[subroutine(player)]\nfn d4(k: Number) {{ n += k * 2; }}\n\
         #[subroutine(player)]\nfn d3(k: Number) {{ n += k; f(k); f(k + 1); d4(k); d4(k + 3); }}\n\
         #[subroutine(player)]\nfn d2(k: Number) {{ n += k; d3(k); d3(k + 1); }}\n\
         #[subroutine(player)]\nfn d1(k: Number) {{ n += k; d2(k); d2(k + 2); }}\n{rule}"
    );
    let out = output(&deep, size());
    assert!(has_sub(&out, "d4") && !has_sub(&out, "f"), "{out}");
}

#[test]
fn a_function_whose_subroutine_changes_what_the_analysis_finds_stays_inlined() {
    // Inlined twice, the start creates 140 texts (W0606). Made a
    // subroutine, the finding would not be the same: refused.
    let b = body("k + n");
    let src = format!(
        "global n: Number = 0;\nglobal m: Number = 0;\n\
         fn texts(k: Number) {{ n += k; {b} for i in 0..70 {{ create_hud_text(all_players(), \"x\"); }} }}\n\
         rule \"a\" {{ m = 2; texts(m); texts(m * 3); }}\n"
    );
    let (c, _) = compile_str("t.ovr", &src, size());
    assert!(
        c.diags.list.iter().any(|d| d.code == "W0606"),
        "{:?}",
        c.diags.list
    );
    assert!(!has_sub(&c.output.expect("compiles"), "texts"));
}

// ---- The copies made for `left` rules and initial values (review of
// 6484b152, HIGH-1): each is a subroutine of the function with callers of
// its own, checked as the function's own subroutine is.

/// The unoptimised and the `--goal size` builds act alike in the world
/// where a dummy bot leaves (which fires `left` rules).
fn same_behaviour_with_bots(src: &str) {
    let reference = program(&output(
        src,
        Options {
            optimize: false,
            ..Options::default()
        },
    ));
    let optimised = program(&output(src, size()));
    for s in ScenarioSet::parse("bots").expect("scenarios").list() {
        let cfg = s.config(500);
        let (a, b) = (simulate(&reference, &cfg), simulate(&optimised, &cfg));
        assert!(!a.effects.is_empty(), "the reference does nothing");
        assert_eq!(difference(&a, &b), None, "world {}", s.name);
    }
}

/// A rule that adds a dummy bot and takes it away after a second, which
/// fires the `left` rules.
const BOT_LEAVES: &str = "rule \"Setup\" { one = 1; \
    create_dummy_bot(Hero::Ana, Team::Team2, 5, vector(0, 0, 0), vector(0, 0, 1)); \
    wait(1); destroy_dummy_bot(Team::Team2, 5); }\n";

#[test]
fn a_counted_jump_in_a_left_rule_keeps_the_function_inlined() {
    // The review's `f2_left_copy_skip.ovr`: the `left` rule's calls run
    // `note_left`, a copy of its own; as calls, the jump would pass over
    // the writing of the arguments instead of the copies' actions.
    let src = format!(
        "global one: Number = 0;\nglobal gate: Bool = false;\nglobal seen: Number = 0;\n\
         global trace: Array<Number> = [];\n\
         fn note(k: Number, m: Number) {{ seen += k * m + one; trace = trace.append_to_array(k); \
         small_message(all_players(), format!(\"note {{}} {{}} {{}}\", k, m, seen)); \
         small_message(all_players(), format!(\"note2 {{}} {{}} {{}}\", k + m, m * 2, seen * 2)); }}\n\
         {BOT_LEAVES}\
         rule \"Join\" on each_player(team: All, player: All) {{ wait(0.2); gate = true; \
         note(slot_of(event_player()) + one, 2); note(slot_of(event_player()) + 10, 3); }}\n\
         rule \"Left\" on left(team: All, player: All) {{ skip_if(gate, 2); note(100, one); \
         note(200, one + one); small_message(all_players(), format!(\"LEFT {{}} {{}}\", seen, trace)); }}\n"
    );
    let out = output(&src, size());
    assert!(!has_sub(&out, "note_left"), "{out}");
    same_behaviour_with_bots(&src);
    // Without the jump, the function and its copy are made.
    let plain = src.replace("skip_if(gate, 2); ", "");
    let out = output(&plain, size());
    assert!(has_sub(&out, "note") && has_sub(&out, "note_left"), "{out}");
    same_behaviour_with_bots(&plain);
}

/// `mark` makes an icon and reads `Last Created Entity` itself: a kind
/// the program tracks (it makes icons), which no check read across a call.
const MARK: &str = "global one: Number = 0;\nglobal seen: Number = 0;\n\
    global ids: Array<EntityId> = [];\nglobal got: EntityId = null;\n\
    fn mark(k: Number) -> Number { seen += k + one; \
    create_icon(all_players(), vector(1, 0, 0), Icon::Flag, IconReevaluation::None, Color::White, true); \
    ids = [last_created_entity()]; \
    small_message(all_players(), format!(\"mark {} {} {}\", k, seen, ids)); \
    small_message(all_players(), format!(\"mark2 {} {}\", k * 2, seen * 3)); seen }\n\
    rule \"Clean\" { wait(30); destroy_all_icons(); }\n";

#[test]
fn a_last_value_a_left_rule_reads_after_the_call_keeps_the_function_inlined() {
    let src = format!(
        "{MARK}{BOT_LEAVES}\
         rule \"Join\" on each_player(team: All, player: All) {{ wait(0.2); \
         seen += mark(slot_of(event_player()) + one); seen += mark(slot_of(event_player()) + 10); }}\n\
         rule \"Left\" on left(team: All, player: All) {{ seen += mark(100); got = last_created_entity(); \
         seen += mark(200); small_message(all_players(), format!(\"LEFT {{}} {{}}\", got, ids)); }}\n"
    );
    let out = output(&src, size());
    assert!(!has_sub(&out, "mark_left"), "{out}");
    same_behaviour_with_bots(&src);
    // Not read after the call: made, the copy too.
    let plain = src.replace("got = last_created_entity(); ", "");
    let out = output(&plain, size());
    assert!(has_sub(&out, "mark") && has_sub(&out, "mark_left"), "{out}");
}

#[test]
fn a_last_value_an_initial_value_reads_after_the_call_keeps_the_function_inlined() {
    // The initial values run a copy of their own too (`mark_global`).
    let src = format!(
        "{MARK}global first: Number = mark(1);\nglobal crossed: EntityId = last_created_entity();\n\
         global second: Number = mark(2);\n\
         rule \"Join\" on each_player(team: All, player: All) {{ wait(0.2); \
         seen += mark(slot_of(event_player()) + 10); seen += mark(slot_of(event_player()) + 20); \
         small_message(all_players(), format!(\"J {{}} {{}} {{}}\", crossed, first, second)); }}\n"
    );
    let out = output(&src, size());
    assert!(!has_sub(&out, "mark_global"), "{out}");
    same_behaviour(&src);
    let plain = src
        .replace("global crossed: EntityId = last_created_entity();\n", "")
        .replace("{} {} {}\", crossed, first", "{} {}\", first");
    let out = output(&plain, size());
    assert!(
        has_sub(&out, "mark") && has_sub(&out, "mark_global"),
        "{out}"
    );
}

#[test]
fn a_function_whose_own_subroutine_is_written_in_place_stays_inlined() {
    // One call from the player rule, two from the `left` rule: the calls
    // count three, but `note` has one, and inline-subs writes it in place.
    // The set was judged with `note` a subroutine; without it, it is not
    // the set the checks passed, and the function stays inlined, its copy
    // too (it would save elements: refusing is the cautious choice).
    let src = format!(
        "global one: Number = 0;\nglobal seen: Number = 0;\nglobal trace: Array<Number> = [];\n\
         fn note(k: Number, m: Number) {{ seen += k * m + one; trace = trace.append_to_array(k); \
         small_message(all_players(), format!(\"note {{}} {{}} {{}}\", k, m, seen)); \
         small_message(all_players(), format!(\"note2 {{}} {{}} {{}}\", k + m, m * 2, seen * 2)); }}\n\
         {BOT_LEAVES}\
         rule \"Join\" on each_player(team: All, player: All) {{ wait(0.2); \
         note(slot_of(event_player()) + one, 2); }}\n\
         rule \"Left\" on left(team: All, player: All) {{ note(100, one); \
         note(200, one + one); small_message(all_players(), format!(\"LEFT {{}} {{}}\", seen, trace)); }}\n"
    );
    let out = output(&src, size());
    assert!(
        !has_sub(&out, "note") && !has_sub(&out, "note_left"),
        "{out}"
    );
    same_behaviour_with_bots(&src);
}
