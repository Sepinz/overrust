//! The temporaries passes (`src/temps/`): `dead-temp`, `copy-coalesce` and
//! `tmp-forward`, which every goal runs. Each case checks the shape of the
//! output, that `--no-opt=<pass>` leaves it as it was, and runs each
//! goal's program in the simulator against the unoptimised build. The guards are tested where a source can reach
//! them; those of `tmp-forward`'s scan, on Workshop text, in
//! `src/temps/tests.rs`.

use overrust_compiler::goal::Goal;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, simulate};

fn options(goal: Goal) -> Options {
    Options {
        goal,
        ..Options::default()
    }
}

fn size_without(pass: &str) -> Options {
    Options {
        goal: Goal::Size,
        passes: Passes::default().without(pass),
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

fn elements(out: &str) -> u32 {
    overrust_workshop::count::count(&program(out)).elements
}

/// Each goal's build does in every world what the unoptimised one does.
fn same_behaviour(src: &str) {
    let reference = program(&output(
        src,
        Options {
            optimize: false,
            ..Options::default()
        },
    ));
    let optimised =
        [Goal::Balanced, Goal::Speed, Goal::Size].map(|g| (g, program(&output(src, options(g)))));
    let mut worlds: Vec<(String, Config)> = ScenarioSet::parse("all,bots")
        .expect("scenarios")
        .list()
        .into_iter()
        .map(|s| (s.name.to_string(), s.config(600)))
        .collect();
    worlds.push((
        "scripted".into(),
        Config {
            ticks: 600,
            scripted: true,
            ..Config::default()
        },
    ));
    for (name, cfg) in &worlds {
        let want = simulate(&reference, cfg);
        assert!(
            !want.effects.is_empty(),
            "the reference does nothing in {name}"
        );
        for (goal, p) in &optimised {
            let got = simulate(p, cfg);
            assert_eq!(difference(&want, &got), None, "{goal:?}, world {name}");
        }
    }
}

/// `pass` takes `gone` away at every goal, and `--no-opt=pass` keeps it;
/// with the pass the output is smaller.
fn every_goal_runs(src: &str, pass: &str, gone: &str) {
    for goal in [Goal::Balanced, Goal::Speed, Goal::Size, Goal::Rate(5.0)] {
        let with = output(src, options(goal));
        assert!(!with.contains(gone), "{goal:?} has `{gone}`: {with}");
        let off = Options {
            passes: Passes::default().without(pass),
            ..options(goal)
        };
        let off = output(src, off);
        assert!(off.contains(gone), "{goal:?} --no-opt={pass}: {off}");
        assert!(elements(&with) < elements(&off), "{goal:?}: {with}");
    }
}

/// A text maker that holds the id in a local it sets twice: what these
/// passes are for. `std::entity::checked_text` was written so until
/// 2026-12-26.
const TEXTS: &str = "use std::entity::Hud;\n\
     fn top(line: fn() -> Any) -> Hud { let before = text_count(); let mut id: Any = null; \
     if before < 128 { create_hud_text(visible_to: all_players(), header: line()); \
     if text_count() == before + 1 { id = last_text_id(); } } Hud { id: id } }\n";

#[test]
fn dead_temp_drops_the_id_nobody_keeps() {
    let src = format!(
        "{TEXTS}global k: Number = 0;\n\
         rule \"show\" {{ if k < 20 {{ let _ = top(|| format!(\"line {{}}\", k)); }} k += 1; \
         wait(0.25); loop_if_condition_is_true(); }}\n"
    );
    let out = output(&src, options(Goal::Size));
    assert!(!out.contains("Last Text ID"), "{out}");
    assert!(out.contains("Create HUD Text"), "{out}");
    every_goal_runs(&src, "dead-temp", "Last Text ID");
    assert!(elements(&out) < elements(&output(&src, size_without("dead-temp"))));
    same_behaviour(&src);
}

#[test]
fn dead_temp_keeps_a_local_read_on_any_path() {
    // Read only after an `Else` wrote it, and after a loop's `Break`:
    // the local is read, so nothing of it goes.
    let src = "global a: Number = 0;\nglobal b: Number = 0;\nglobal c: Number = 0;\n\
         rule \"r\" { let mut x = a * 3; if a > 2 { c += 1; } else { x = a + 7; b = x; } \
         let mut y = a * 5; while c < 40 { y = c * 2; c += 1; if c == 30 { break; } } \
         b = b + y; a += 1; small_message(all_players(), format!(\"{} {}\", a, b)); wait(0.25); loop_if_condition_is_true(); }\n";
    let out = output(src, options(Goal::Size));
    assert!(out.contains("Global.a + 7"), "{out}");
    assert!(out.contains("Global.c * 2"), "{out}");
    same_behaviour(src);
}

#[test]
fn dead_temp_keeps_a_random_draw_and_a_loop_variable() {
    // Never read, but one assignment draws a random value: removing it
    // would move every later draw. A `For` variable is not an assignment.
    let src = "global a: Number = 0;\nglobal b: Number = 0;\n\
         rule \"r\" { let mut r = random_integer(1, 6); if a > 1 { r = 2; } \
         for i in 0..3 { b += 1; } b += random_integer(1, 6); a += 1; small_message(all_players(), format!(\"{} {}\", a, b)); wait(0.25); \
         loop_if_condition_is_true(); }\n";
    let out = output(src, options(Goal::Size));
    assert_eq!(out.matches("Random Integer").count(), 2, "{out}");
    assert!(out.contains("For Global Variable"), "{out}");
    same_behaviour(src);
    // Assigned in the body and read by nothing but the `For` itself,
    // which ends the loop by it: the assignment stays.
    let exit = "global b: Number = 0;\n\
         rule \"r\" { for i in 0..10 { b += 1; i = 20; } \
         small_message(all_players(), format!(\"{}\", b)); wait(0.25); \
         loop_if_condition_is_true(); }\n";
    let out = output(exit, options(Goal::Size));
    assert!(out.contains("= 20;"), "{out}");
    same_behaviour(exit);
}

#[test]
fn copy_coalesce_writes_the_destination_directly() {
    let src = format!(
        "{TEXTS}global line: Hud;\nglobal k: Number = 0;\n\
         rule \"remake\" {{ line.destroy(); k += 1; line = top(|| format!(\"pass {{}}\", k)); \
         wait(0.25); loop_if_condition_is_true(); }}\n"
    );
    let out = output(&src, options(Goal::Size));
    assert!(out.contains("Global.line_id = Last Text ID"), "{out}");
    assert!(!out.contains("Global.line_id = Global._tmp"), "{out}");
    every_goal_runs(&src, "copy-coalesce", "Global.line_id = Global._tmp");
    assert!(elements(&out) < elements(&output(&src, size_without("copy-coalesce"))));
    same_behaviour(&src);
}

#[test]
fn copy_coalesce_through_an_else_writes_both_branches() {
    let src = "global a: Number = 0;\nglobal b: Number = 0;\n\
         rule \"r\" { let mut x = 0; if a > 3 { x = a * 2; } else { x = a + 5; } b = x; \
         a += 1; small_message(all_players(), format!(\"{} {}\", a, b)); wait(0.25); loop_if_condition_is_true(); }\n";
    let out = output(src, options(Goal::Size));
    assert!(out.contains("Global.b = Global.a * 2"), "{out}");
    assert!(out.contains("Global.b = Global.a + 5"), "{out}");
    same_behaviour(src);
}

#[test]
fn copy_coalesce_refuses_a_region_that_reads_or_waits_or_calls() {
    // The destination read in the region: it would see its new value.
    let reads = "global a: Number = 0;\nglobal b: Number = 1;\n\
         rule \"r\" { let mut x = 0; if a > 3 { x = b * 2; } else { x = a + 5; } b = x; \
         a += 1; small_message(all_players(), format!(\"{} {}\", a, b)); wait(0.25); loop_if_condition_is_true(); }\n";
    let out = output(reads, options(Goal::Size));
    assert!(out.contains("Global.b = Global._tmp"), "{out}");
    same_behaviour(reads);
    // A call in the region: the callee could read the destination.
    let calls = "global a: Number = 0;\nglobal b: Number = 1;\nglobal seen: Number = 0;\n\
         #[subroutine(global)]\nfn look() { seen = b; }\n\
         rule \"r\" { let mut x = 0; if a > 3 { x = 4; look(); } else { x = a + 5; } b = x; \
         look(); a += 1; small_message(all_players(), format!(\"{} {}\", a, b)); wait(0.25); loop_if_condition_is_true(); }\n";
    let out = output(calls, options(Goal::Size));
    assert!(out.contains("Global.b = Global._tmp"), "{out}");
    same_behaviour(calls);
    // A loop in the region.
    let loops = "global a: Number = 0;\nglobal b: Number = 1;\n\
         rule \"r\" { let mut x = 0; while x < a { x += 2; } b = x; \
         a += 1; small_message(all_players(), format!(\"{} {}\", a, b)); wait(0.25); loop_if_condition_is_true(); }\n";
    let out = output(loops, options(Goal::Size));
    assert!(out.contains("Global.b = Global._tmp"), "{out}");
    same_behaviour(loops);
}

#[test]
fn copy_coalesce_leaves_subroutines_and_other_scopes() {
    // In a subroutine's rule.
    let sub = "global a: Number = 0;\nglobal b: Number = 1;\n\
         #[subroutine(global)]\nfn pick() { let mut x = 0; if a > 3 { x = a * 2; } else { x = a + 5; } b = x; }\n\
         rule \"r\" { pick(); a += 1; pick(); small_message(all_players(), format!(\"{} {}\", a, b)); \
         wait(0.25); loop_if_condition_is_true(); }\n";
    let out = output(sub, options(Goal::Size));
    assert!(out.contains("Global.b = Global."), "{out}");
    assert!(!out.contains("Global.b = Global.a * 2"), "{out}");
    same_behaviour(sub);
    // A player variable from a global local: not the same scope.
    let scope = "global a: Number = 0;\nplayer mine: Number = 0;\n\
         rule \"r\" on each_player(team: All, player: All) { let mut x = 0; \
         if a > 3 { x = a * 2; } else { x = a + 5; } mine = x; a += 1; small_message(all_players(), format!(\"{} {}\", a, mine)); wait(0.25); \
         loop_if_condition_is_true(); }\n";
    same_behaviour(scope);
}

#[test]
fn tmp_forward_writes_the_value_where_hoisting_read_it() {
    let src = "const LEVELS: Number = 8;\nglobal level_speed: Array<Number>;\n\
         player level: Number;\nplayer kills_here: Number;\n\
         fn promote(p: Player) { p.level += 1; p.kills_here = 0; \
         set_move_speed(p, level_speed[p.level]); small_message(p, format!(\"Level {}\", p.level)); }\n\
         rule \"Tables\" { level_speed = [100, 105, 110, 115, 120, 125, 130, 135]; }\n\
         rule \"Final blow promotes\" on final_blow { if attacker().level < LEVELS - 1 { promote(attacker()); } }\n";
    let out = output(src, options(Goal::Size));
    let without = output(src, size_without("tmp-forward"));
    assert!(
        without.contains("Event Player._tmp0 = Attacker;"),
        "{without}"
    );
    assert!(!out.contains("Event Player._tmp0 = Attacker;"), "{out}");
    assert!(out.contains("= Attacker;"), "{out}");
    assert!(elements(&out) < elements(&without));
    every_goal_runs(src, "tmp-forward", "Event Player._tmp0 = Attacker;");
}

#[test]
fn tmp_forward_in_a_loop_whose_body_writes_first() {
    // `Pool::release` walks its arrays backwards: the index is a temporary
    // written at the top of each pass and read once by the hoisted copy.
    let src = "use std::entity::{Fx, Pool};\nglobal auras: Pool<Fx> = Pool::empty();\n\
         rule \"join\" on each_player(team: All, player: All) { \
         auras.keep(Fx::follow(Effect::GoodAura, || evaluate_once(event_player()), 1, Color::Red), \
         event_player(), 8); \
         wait(2); auras.release(event_player()); wait(1); \
         small_message(all_players(), format!(\"{}\", auras.len())); }\n";
    let out = output(src, options(Goal::Size));
    let without = output(src, size_without("tmp-forward"));
    assert!(elements(&out) < elements(&without), "{out}");
    same_behaviour(src);
}

#[test]
fn a_rule_that_jumps_by_counting_keeps_its_temporaries() {
    let src = format!(
        "{TEXTS}global line: Hud;\nglobal k: Number = 0;\n\
         rule \"show\" {{ skip_if(k > 5, 1); k += 1; let _ = top(|| format!(\"a {{}}\", k)); \
         line.destroy(); line = top(|| format!(\"b {{}}\", k)); wait(0.25); \
         loop_if_condition_is_true(); }}\n"
    );
    let out = output(&src, options(Goal::Size));
    assert_eq!(out.matches("= Last Text ID").count(), 2, "{out}");
    assert!(out.contains("Global.line_id = Global._tmp"), "{out}");
    same_behaviour(&src);
}

#[test]
fn dead_temp_keeps_an_if_whose_condition_draws() {
    let src = "global a: Number = 0;\nglobal b: Number = 0;\n\
         rule \"r\" { let mut x = 0; if random_integer(0, 1) == 0 { x = 1; } \
         b += random_integer(1, 6); a += 1; small_message(all_players(), format!(\"{} {}\", a, b)); \
         wait(0.25); loop_if_condition_is_true(); }\n";
    let out = output(src, options(Goal::Size));
    assert_eq!(out.matches("Random Integer").count(), 2, "{out}");
    same_behaviour(src);
    // The draw in an `else if` (review of 3b51e34a, MEDIUM 2,
    // `probes/d_elif_random.ovr`): `emptied_if` keeps it, or the later
    // draw would take its value.
    let src = "global g0: Number = 0;\nglobal g1: Number = 0;\n\
         rule \"r\" { let mut x = 0; if g0 > 5 { x = 1; } else if random_integer(0, 1) == 0 { x = 2; } \
         g1 += random_integer(1, 6); g0 += 1; small_message(all_players(), format!(\"{} {}\", g0, g1)); \
         wait(0.25); loop_if_condition_is_true(); }\n";
    let out = output(src, options(Goal::Size));
    assert_eq!(out.matches("Random Integer").count(), 2, "{out}");
    same_behaviour(src);
}

/// Programs `copy-coalesce` must leave as they are: each is run in every
/// world against the unoptimised build, and the copy must stay.
#[test]
fn copy_coalesce_refuses_what_would_change_a_value() {
    let head = "global a: Number = 0;\nglobal b: Number = 1;\nglobal c: Number = 0;\n\
                player mine: Number = 0;\n";
    let show = "small_message(all_players(), format!(\"{} {} {}\", a, b, c)); wait(0.25); \
                loop_if_condition_is_true();";
    for (what, body) in [
        // `x` read again after the copy, which `b` no longer equals.
        (
            "two reads",
            "let mut x = 0; if a > 3 { x = a * 2; } else { x = a + 5; } b = x; b += 10; c = x + 1;",
        ),
        // A `Modify` of `x` in the region.
        (
            "modify",
            "let mut x = a; if a > 3 { x = a * 2; } else { x += 5; } b = x;",
        ),
        // A write of `x` after the copy.
        (
            "write after",
            "let mut x = 0; if a > 3 { x = a * 2; } else { x = a + 5; } b = x; x = 7; c = b;",
        ),
    ] {
        let src = format!("{head}rule \"r\" {{ {body} a += 1; {show} }}\n");
        let out = output(&src, options(Goal::Size));
        assert!(out.contains("Global.b = Global._tmp"), "{what}: {out}");
        same_behaviour(&src);
    }
    // A loop with a wait in the region: another rule sees `b` meanwhile.
    let src = format!(
        "{head}rule \"r\" {{ let mut x = 0; while c < 3 {{ x = c * 10; c += 1; wait(0.1); }} \
         b = x; c = 0; a += 1; {show} }}\n\
         rule \"watch\" {{ small_message(all_players(), format!(\"{{}}\", b)); wait(0.05); \
         loop_if_condition_is_true(); }}\n"
    );
    let out = output(&src, options(Goal::Size));
    assert!(!out.contains("Global.b = Global.c * 10"), "loop: {out}");
    same_behaviour(&src);
    // Another player's variable: the region writes the event player's.
    let src = format!(
        "{head}rule \"r\" on each_player(team: All, player: All) {{ let mut x = 0; \
         if a > 3 {{ x = a * 2; }} else {{ x = a + 5; }} first_of(all_players()).mine = x; \
         a += 1; small_message(all_players(), format!(\"{{}} {{}}\", mine, a)); wait(0.25); \
         loop_if_condition_is_true(); }}\n"
    );
    let out = output(&src, options(Goal::Size));
    assert!(out.contains(".mine = Event Player._tmp"), "player: {out}");
    same_behaviour(&src);
}

/// A rule condition or a `Wait Until` watches the variable: written twice,
/// it would change and change back, so the local stays.
#[test]
fn copy_coalesce_leaves_a_watched_variable_alone() {
    let body = "let mut val = 0; if ga > 3 { val = ga * 2; } gb = val; ga += 1; \
                small_message(all_players(), format!(\"{}\", gb)); wait(0.25); \
                loop_if_condition_is_true();";
    let src = |watcher: &str| {
        format!(
            "global ga: Number = 0;\nglobal gb: Number = 7;\nglobal hits: Number = 0;\n\
             rule \"r\" {{ {body} }}\n{watcher}\n"
        )
    };
    let kept = "Global.gb = Global._tmp0;";
    for (watcher, watched) in [
        ("rule \"w\" when gb == 8 { hits += 1; }", true),
        ("rule \"w\" { wait_until(gb == 8, 99); hits += 1; }", true),
        ("rule \"w\" when global_var(gb) == 8 { hits += 1; }", true),
        (
            "rule \"w\" { wait_until(global_var(gb) == 8, 99); hits += 1; }",
            true,
        ),
        ("rule \"w\" when ga == 8 { hits += gb; }", false),
    ] {
        let src = src(watcher);
        for goal in [Goal::Balanced, Goal::Speed, Goal::Size] {
            let out = output(&src, options(goal));
            assert_eq!(out.contains(kept), watched, "{goal:?}, {watcher}: {out}");
        }
        same_behaviour(&src);
    }
}

/// Written once, a watched variable is still not written before another
/// watched one: `gb == gc` would be true for a moment.
#[test]
fn copy_coalesce_keeps_the_order_of_watched_writes() {
    for (between, cond, kept) in [
        ("gc = 1;", "gb == gc", true),
        ("if ga > 0 { gc = 1; }", "gb == gc", true),
        ("create_hud_text(all_players(), \"x\");", "gb == 0", true),
        ("gc = 1;", "gb == 0", false),
        ("gc = 1;", "gc == 1", false),
    ] {
        let src = format!(
            "global ga: Number = 0;\nglobal gb: Number = 5;\nglobal gc: Number = 0;\n\
             global hits: Number = 0;\n\
             rule \"r\" {{ wait(0.5); let val = gc; {between} gb = val; \
             small_message(all_players(), format!(\"{{}}\", gb)); }}\n\
             rule \"w\" when {cond} {{ hits += 1; }}\n"
        );
        for goal in [Goal::Balanced, Goal::Speed, Goal::Size] {
            let out = output(&src, options(goal));
            let copied =
                out.contains("Global.gb = Global._tmp") || out.contains("Global.gb = Global.val");
            assert_eq!(copied, kept, "{goal:?}, {between} {cond}: {out}");
        }
        same_behaviour(&src);
    }
}
