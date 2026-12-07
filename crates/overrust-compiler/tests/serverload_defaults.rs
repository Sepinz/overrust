//! The server-load passes that are defaults: `living-players` (O9) and
//! `loop-builtins` (O6) since the v0.9 promotion audit, and `no-churn`
//! (O7) since Phase II.
//!
//! * Each runs in the default build and keeps behaviour.
//! * `--no-opt` and `--no-opt=NAME` turn each off on its own, so a
//!   regression can be bisected to one pass.
//! * The default `loop-builtins` does not assume the first rule runs
//!   before any other in the first tick (not verified in game): a loop
//!   over a global known to be an array only from its initialiser stays a
//!   loop unless `--experimental loop-builtins` is given.
//! * `--experimental living-players`, `--experimental loop-builtins` and
//!   `--experimental no-churn` still work.
//! * The default `no-churn` keeps the repeats the game stacks (`Start
//!   Accelerating`).

use overrust_compiler::experimental::Experimental;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, simulate};

fn text(src: &str, opts: Options) -> String {
    compile_str("t.ovr", src, opts)
        .0
        .output
        .unwrap_or_else(|| panic!("does not compile:\n{src}"))
}

fn without(name: &str) -> Options {
    Options {
        passes: Passes::default().without(name),
        ..Options::default()
    }
}

fn unoptimised() -> Options {
    Options {
        optimize: false,
        ..Options::default()
    }
}

/// Panics if the two Workshop texts behave differently in any scenario or
/// in the scripted world.
fn same_behaviour(a: &str, b: &str) {
    let parse = |t: &str| {
        let mut d = Diagnostics::new();
        let p = parse_workshop(t, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        p
    };
    let (pa, pb) = (parse(a), parse(b));
    let mut worlds: Vec<Config> = ScenarioSet::parse("all")
        .expect("scenarios")
        .list()
        .into_iter()
        .map(|s| s.config(400))
        .collect();
    worlds.push(Config {
        ticks: 400,
        scripted: true,
        ..Config::default()
    });
    for cfg in worlds {
        let (oa, ob) = (simulate(&pa, &cfg), simulate(&pb, &cfg));
        assert!(!oa.effects.is_empty(), "nothing happens");
        if let Some(d) = difference(&oa, &ob) {
            panic!("{d}\n--- a\n{a}\n--- b\n{b}");
        }
    }
}

const DRIVER: &str = "rule \"driver\" {\n    loop {\n    wait(0.3);\n    kill(players_in_slot(0, Team::Team1), null);\n    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(0, 0, 0), vector(0, 0, 1));\n    wait(0.3);\n    resurrect(players_in_slot(0, Team::Team1));\n    destroy_dummy_bot(Team::Team2, 3);\n    }\n}\n";

/// A mode with one rule of each kind: an O9 list, an O6 loop over a
/// built-in list, and an O6 loop over an initialised global array.
fn mode() -> String {
    format!(
        "global nums: [Number] = [3, 1, 4, 1, 5];\nglobal living: [Player] = [];\nglobal n: Number = 0;\nglobal m: Number = 0;\nglobal k: Number = 0;\n\
         rule \"r\" {{\n    loop {{\n    wait(0.1);\n    k += 1;\n\
         \x20   living = all_players(Team::AllTeams).filter(|p| is_alive(p));\n\
         \x20   n = 0;\n    for p in all_players(Team::AllTeams) {{ if health(p) > k {{ n += 1; }} }}\n\
         \x20   m = 0;\n    for x in nums {{ if x > k % 5 {{ m += 1; }} }}\n\
         \x20   small_message(all_players(Team::AllTeams), format!(\"{{}} {{}} {{}}\", living, n, m));\n    }}\n}}\n{DRIVER}"
    )
}

const LIVING: &str = "All Living Players(All Teams)";
const OVER_PLAYERS: &str = "Global.n = Count Of(Filtered Array(";
const OVER_GLOBAL: &str = "Global.m = Count Of(Filtered Array(Global.nums";

#[test]
fn both_run_by_default_and_keep_behaviour() {
    let src = mode();
    let out = text(&src, Options::default());
    assert!(out.contains(LIVING), "{out}");
    assert!(out.contains(OVER_PLAYERS), "{out}");
    same_behaviour(&text(&src, unoptimised()), &out);
}

#[test]
fn the_default_loop_pass_leaves_loops_over_initialised_globals() {
    let src = mode();
    let out = text(&src, Options::default());
    assert!(!out.contains(OVER_GLOBAL), "{out}");
    // The loop over `nums` is still a loop; the one over the players is not.
    assert_eq!(out.matches("For Global Variable(").count(), 1, "{out}");
    // `--experimental loop-builtins` takes it too, keeping behaviour.
    let full = text(
        &src,
        Options {
            experimental: Experimental::only("loop-builtins"),
            ..Options::default()
        },
    );
    assert!(full.contains(OVER_GLOBAL), "{full}");
    assert_eq!(full.matches("For Global Variable(").count(), 0, "{full}");
    same_behaviour(&text(&src, unoptimised()), &full);
}

#[test]
fn each_can_be_turned_off_alone() {
    let src = mode();
    let no_living = text(&src, without("living-players"));
    assert!(!no_living.contains(LIVING), "{no_living}");
    assert!(no_living.contains(OVER_PLAYERS), "{no_living}");
    let no_loops = text(&src, without("loop-builtins"));
    assert!(no_loops.contains(LIVING), "{no_loops}");
    assert!(!no_loops.contains("Count Of(Filtered Array("), "{no_loops}");
    assert_eq!(
        no_loops.matches("For Global Variable(").count(),
        2,
        "{no_loops}"
    );
    let neither = text(
        &src,
        Options {
            passes: Passes::default()
                .without("living-players")
                .without("loop-builtins"),
            ..Options::default()
        },
    );
    assert!(!neither.contains(LIVING) && !neither.contains("Count Of(Filtered Array("));
    for o in [&no_living, &no_loops, &neither] {
        same_behaviour(&text(&src, unoptimised()), o);
    }
}

#[test]
fn no_opt_turns_both_off() {
    let src = mode();
    let out = text(&src, unoptimised());
    assert!(!out.contains(LIVING), "{out}");
    assert!(!out.contains("Count Of(Filtered Array("), "{out}");
}

#[test]
fn their_experimental_flags_still_work() {
    let src = mode();
    // With the default pass off, the flag turns the pass on again.
    let o = Options {
        experimental: Experimental::only("living-players"),
        ..without("living-players")
    };
    assert!(text(&src, o).contains(LIVING));
    let o = Options {
        experimental: Experimental::only("loop-builtins"),
        ..without("loop-builtins")
    };
    assert!(text(&src, o).contains(OVER_GLOBAL));
}

#[test]
fn workshop_input_gets_the_default_list_rewrite() {
    let ow = "variables { global: 0: a }\nrule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a = Filtered Array(All Players(Team 1), Is Alive(Current Array Element)); Small Message(All Players(All Teams), Global.a); Loop; } }\n";
    let parse = |t: &str| {
        let mut d = Diagnostics::new();
        parse_workshop(t, 0, &mut d)
    };
    let on = compile_program(parse(ow), Options::default())
        .output
        .expect("compiles");
    assert!(on.contains("All Living Players(Team 1)"), "{on}");
    let off = compile_program(parse(ow), without("living-players"))
        .output
        .expect("compiles");
    assert!(!off.contains("All Living Players"), "{off}");
}

/// O7: a repeated `Start Scaling Player` the default build issues once,
/// beside a repeated `Start Accelerating` that stacks in game and stays.
const CHURN: &str = "variables { global: 0: a }\nrule(\"r\") { event { Ongoing - Each Player; All; All; } actions { Start Scaling Player(Event Player, 1.5, True); Start Scaling Player(Event Player, 1.5, True); Start Accelerating(Event Player, Up, 10, 20, To World, Direction Rate and Max Speed); Start Accelerating(Event Player, Up, 10, 20, To World, Direction Rate and Max Speed); Wait(0.5, Ignore Condition); Global.a += 1; Small Message(All Players(All Teams), Global.a); } }\n";

fn churn(opts: Options) -> String {
    let mut d = Diagnostics::new();
    let p = parse_workshop(CHURN, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    compile_program(p, opts).output.expect("compiles")
}

fn scales(out: &str) -> (usize, usize) {
    (
        out.matches("Start Scaling Player(").count(),
        out.matches("Start Accelerating(").count(),
    )
}

#[test]
fn no_churn_runs_by_default_and_keeps_behaviour() {
    let on = churn(Options::default());
    assert_eq!(scales(&on), (1, 2), "{on}");
    let unopt = churn(unoptimised());
    assert_eq!(scales(&unopt), (2, 2), "{unopt}");
    same_behaviour(&unopt, &on);
}

#[test]
fn no_churn_turns_off_alone_and_its_flag_turns_it_back_on() {
    let off = churn(without("no-churn"));
    assert_eq!(scales(&off), (2, 2), "{off}");
    let flag = churn(Options {
        experimental: Experimental::only("no-churn"),
        ..without("no-churn")
    });
    assert_eq!(scales(&flag), (1, 2), "{flag}");
}
