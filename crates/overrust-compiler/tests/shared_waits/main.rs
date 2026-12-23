//! W0109: a waiting subroutine whose parameters or locals a second run
//! overwrites. Each program here is compiled for its warnings and run in
//! the simulator: one that warns must go wrong there (`bad` counts the
//! runs that got another run's value), and one declared safe must not.

mod advice;
mod reread;
mod stack;
mod started;

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::{Diagnostic, Diagnostics};
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

/// What every program declares: `check(got, want)` counts a run, and a
/// wrong one.
const HEAD: &str = "
    global feed: Number = 0;
    global ran: Number = 0;
    global bad: Number = 0;
    player mine: Number = 0;
    fn check(got: Number, want: Number) {
        ran += 1;
        if got != want { bad += 1; }
    }
";

/// Two global rules that run `call` (with `N` the rule's number) half a
/// second apart.
fn two_rules(call: &str) -> String {
    format!(
        "rule \"one\" {{ wait(1); feed = 1; {} }}
        rule \"two\" {{ wait(1.5); feed = 2; {} }}",
        call.replace('N', "1"),
        call.replace('N', "2")
    )
}

const EACH: &str = "on each_player(team: All, player: All)";

struct Seen {
    w0109: Vec<Diagnostic>,
    w0110: Vec<Diagnostic>,
    codes: Vec<&'static str>,
    ran: f64,
    bad: f64,
}

fn run_with(src: &str, opts: Options) -> Seen {
    let cfg = Config {
        ticks: 900,
        bots: true,
        event_period: 0,
        ..Config::default()
    };
    run_in(src, opts, &cfg)
}

/// Runs `src` in a world that heroes, teams and bots can change in.
fn run_scripted(src: &str) -> Seen {
    let cfg = Config {
        ticks: 900,
        scripted: true,
        event_period: 0,
        ..Config::default()
    };
    run_in(src, Options::default(), &cfg)
}

fn run_in(src: &str, opts: Options, cfg: &Config) -> Seen {
    let (c, _) = compile_str("t.ovr", &format!("{HEAD}{src}"), opts);
    assert!(!c.diags.has_errors(), "{:?}\n{src}", c.diags);
    let mut d = Diagnostics::new();
    let p = parse_workshop(&c.output.unwrap(), 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let o = simulate(&p, cfg);
    let value = |name: &str| -> f64 {
        let v = o.globals.iter().find(|(n, _)| n == name);
        let v = v.unwrap_or_else(|| panic!("no global {name}"));
        v.1.to_string().parse().unwrap()
    };
    Seen {
        codes: c.diags.list.iter().map(|d| d.code).collect(),
        w0109: with_code(&c.diags, "W0109"),
        w0110: with_code(&c.diags, "W0110"),
        ran: value("ran"),
        bad: value("bad"),
    }
}

fn with_code(d: &Diagnostics, code: &str) -> Vec<Diagnostic> {
    d.list.iter().filter(|d| d.code == code).cloned().collect()
}

fn run(src: &str) -> Seen {
    run_with(src, Options::default())
}

/// `src` warns once, naming exactly `names`, and goes wrong when run.
#[track_caller]
fn hazard(src: &str, names: &[&str]) -> Diagnostic {
    goes_wrong(run(src), src, names)
}

#[track_caller]
fn goes_wrong(s: Seen, src: &str, names: &[&str]) -> Diagnostic {
    assert!(s.ran >= 2.0, "ran {} times: {src}", s.ran);
    assert!(s.bad > 0.0, "no run went wrong: {src}");
    assert_eq!(s.w0109.len(), 1, "{:?}\n{src}", s.codes);
    let d = s.w0109[0].clone();
    let what = d.message.split(" a wait").next().unwrap();
    let said: Vec<&str> = what.split('`').skip(1).step_by(2).skip(1).collect();
    assert_eq!(said, names, "{}", d.message);
    d
}

/// `src` does not warn, and every run gets its own values.
#[track_caller]
fn safe(src: &str) {
    goes_right(run(src), src);
}

#[track_caller]
fn goes_right(s: Seen, src: &str) {
    assert!(s.ran >= 1.0, "never ran: {src}");
    assert_eq!(s.bad, 0.0, "{} of {} runs went wrong: {src}", s.bad, s.ran);
    assert!(s.w0109.is_empty(), "{:?}\n{src}", s.w0109);
}

fn helps(d: &Diagnostic, what: &str) -> bool {
    d.help.iter().any(|h| h.contains(what))
}

// ------------------------------------------------------------- the locals

#[test]
fn a_let_kept_across_a_wait() {
    let d = hazard(
        &format!(
            "#[subroutine] fn slow() -> Number {{ let kept = feed * 10; wait(1); return kept; }} {}",
            two_rules("check(slow(), N * 10);")
        ),
        &["kept"],
    );
    let notes = d.notes.join("\n");
    assert!(
        notes.contains("\"one\"") && notes.contains("\"two\""),
        "{notes}"
    );
    // Global rules have no player to keep a set on.
    assert!(!helps(&d, "#[subroutine(player)]"), "{:?}", d.help);
    assert!(helps(&d, "before the first wait"), "{:?}", d.help);
}

#[test]
fn one_warning_names_the_parameters_and_the_locals() {
    hazard(
        &format!(
            "#[subroutine] fn slow(n: Number) -> Number {{
                let kept = feed * 10; wait(1); return kept + n;
            }} {}",
            two_rules("check(slow(N), N * 11);")
        ),
        &["n", "kept"],
    );
}

#[test]
fn a_for_counter() {
    // The second run sets the counter back: the first takes more turns.
    hazard(
        &"global turns: [Number] = [0, 0, 0];
            #[subroutine] fn count() { for i in 0..4 { feed += 1; wait(0.3); } }
            rule \"one\" { wait(1); count(); check(feed, 4); }
            rule \"two\" { wait(1.5); count(); check(feed, 8); }"
            .to_string()
            .replace("global turns: [Number] = [0, 0, 0];", ""),
        &["i"],
    );
}

#[test]
fn a_loop_over_an_array_by_its_element() {
    hazard(
        "#[subroutine] fn add() {
            let xs = [feed, feed, feed];
            for x in xs { wait(0.4); feed += x * 0; ran += 0; seen = x; }
        }
        global seen: Number = 0;
        rule \"one\" { wait(1); feed = 1; add(); check(seen, 1); }
        rule \"two\" { wait(1.5); feed = 2; add(); check(seen, 2); }",
        &["xs", "x"],
    );
}

#[test]
fn a_struct_and_an_enum_local_by_their_own_names() {
    hazard(
        &format!(
            "struct Zone {{ size: Number, twice: Number }}
            #[subroutine] fn slow() -> Number {{
                let z = Zone {{ size: feed, twice: feed * 2 }};
                wait(1);
                return z.size + z.twice;
            }} {}",
            two_rules("check(slow(), N * 3);")
        ),
        &["z"],
    );
    hazard(
        &format!(
            "enum State {{ Idle, Hot(Number) }}
            #[subroutine] fn slow() -> Number {{
                let s = State::Hot(feed);
                wait(1);
                match s {{ State::Hot(n) => n, State::Idle => 0 }}
            }} {}",
            two_rules("check(slow(), N);")
        ),
        &["s"],
    );
}

#[test]
fn a_struct_parameter_by_its_own_name() {
    hazard(
        &format!(
            "struct Zone {{ size: Number, twice: Number }}
            #[subroutine] fn slow(z: Zone) -> Number {{ wait(1); return z.size + z.twice; }} {}",
            two_rules("check(slow(Zone { size: N, twice: N * 2 }), N * 3);")
        ),
        &["z"],
    );
}

/// The condition of `wait_until` is evaluated while it waits.
#[test]
fn a_local_the_condition_of_wait_until_reads() {
    hazard(
        "#[subroutine] fn until() { let goal = feed; wait_until(clock >= goal, 9); }
        global clock: Number = 0;
        rule \"clock\" { loop { wait(0.25); clock += 0.25; } }
        rule \"one\" { wait(0.5); feed = 2; until(); check(round_to_integer(clock, Rounding::ToNearest), 2); }
        rule \"two\" { wait(1); feed = 6; until(); check(round_to_integer(clock, Rounding::ToNearest), 6); }",
        &["goal"],
    );
}

#[test]
fn a_wait_in_a_subroutine_it_calls() {
    hazard(
        &format!(
            "#[subroutine] fn pause() {{ wait(1); }}
            #[subroutine] fn slow() -> Number {{ let kept = feed; pause(); return kept; }} {}",
            two_rules("check(slow(), N);")
        ),
        &["kept"],
    );
}

#[test]
fn a_value_with_no_name_of_its_own() {
    let src = format!(
        "#[subroutine] fn later() -> Number {{ wait(1); return 0; }}
        #[subroutine] fn slow() -> Number {{ return feed * 10 + later(); }} {}",
        two_rules("check(slow(), N * 10);")
    );
    let s = run(&src);
    assert!(s.bad > 0.0);
    assert_eq!(s.w0109.len(), 1, "{:?}", s.codes);
    assert!(!s.w0109[0].message.contains("`_"), "{}", s.w0109[0].message);
}

// ---------------------------------------------------------- who else runs it

#[test]
fn through_a_function_and_another_subroutine() {
    hazard(
        &format!(
            "#[subroutine] fn slow() -> Number {{ let kept = feed; wait(1); return kept; }}
            fn plain() -> Number {{ slow() }}
            #[subroutine] fn outer() -> Number {{ return slow(); }}
            {}",
            "rule \"one\" { wait(1); feed = 1; check(plain(), 1); }
            rule \"two\" { wait(1.5); feed = 2; check(outer(), 2); }"
        ),
        &["kept"],
    );
}

/// One caller of `slow` itself, a subroutine two rules run.
#[test]
fn one_caller_that_two_rules_run() {
    let s = run(&format!(
        "#[subroutine] fn slow() -> Number {{ let kept = feed; wait(1); return kept; }}
        #[subroutine] fn outer() -> Number {{ return slow(); }} {}",
        two_rules("check(outer(), N);")
    ));
    assert!(s.bad > 0.0);
    assert_eq!(s.w0109.len(), 1, "{:?}", s.w0109);
}

#[test]
fn start_rule_beside_a_call() {
    let d = hazard(
        "global got: Number = 0;
        #[subroutine] fn slow() { let kept = feed; wait(1); check(kept, feed_of(kept)); got = kept; }
        fn feed_of(k: Number) -> Number { 1 }
        rule \"one\" {
            wait(1); feed = 1; start_rule(slow, StartRuleBehavior::DoNothing);
            wait(0.5); feed = 2; slow();
        }",
        &["kept"],
    );
    assert!(d.notes.join("\n").contains("start_rule"), "{:?}", d.notes);
}

/// `Start Rule` runs one instance for each event player: it is dropped or
/// restarted while that one runs, so it never overlaps itself.
#[test]
fn start_rule_alone_never_overlaps_itself() {
    for how in ["DoNothing", "RestartRule"] {
        safe(&format!(
            "#[subroutine] fn slow() {{ let kept = feed; wait(1); check(kept, feed); }}
            rule \"one\" {{ wait(1); feed = 1; start_rule(slow, StartRuleBehavior::{how}); }}
            rule \"two\" {{ wait(1.5); start_rule(slow, StartRuleBehavior::{how}); }}"
        ));
    }
}

// Different players.

const PLAYERS: &str =
    "{ let kept = slot_of(event_player()) + 1; wait(1); event_player().mine = kept; }";

/// One each-player rule, one global set of locals: every player clashes.
#[test]
fn one_player_rule_with_one_global_set() {
    let d = hazard(
        &format!(
            "#[subroutine(global)] fn slow() {PLAYERS}
            rule \"each\" {EACH} {{ slow(); check(event_player().mine, slot_of(event_player()) + 1); }}"
        ),
        &["kept"],
    );
    assert!(helps(&d, "#[subroutine(player)]"), "{:?}", d.help);
}

/// The same with a parameter.
#[test]
fn one_player_rule_with_one_global_set_of_parameters() {
    let d = hazard(
        &format!(
            "#[subroutine(global)] fn slow(n: Number) {{ wait(1); event_player().mine = n; }}
            rule \"each\" {EACH} {{
                slow(slot_of(event_player()) + 1);
                check(event_player().mine, slot_of(event_player()) + 1);
            }}"
        ),
        &["n"],
    );
    assert!(helps(&d, "#[subroutine(player)]"), "{:?}", d.help);
}

/// A subroutine only player rules run keeps its locals per player, written
/// `(player)` or not.
#[test]
fn one_player_rule_with_a_set_for_each_player() {
    for attr in ["", "(player)"] {
        safe(&format!(
            "#[subroutine{attr}] fn slow() {PLAYERS}
            rule \"each\" {EACH} {{ slow(); check(event_player().mine, slot_of(event_player()) + 1); }}"
        ));
    }
}

#[test]
fn two_rules_of_the_same_player() {
    for attr in ["", "(player)"] {
        let d = hazard(
            &format!(
                "#[subroutine{attr}] fn slow(n: Number) -> Number {{
                    let kept = n * 10; wait(1); return kept;
                }}
                rule \"first\" {EACH} {{ check(slow(1), 10); }}
                rule \"second\" {EACH} {{ wait(0.5); check(slow(2), 20); }}"
            ),
            &["kept"],
        );
        // It is per player already: that is no way out.
        assert!(!helps(&d, "#[subroutine(player)]"), "{:?}", d.help);
        assert!(d.message.contains("same player"), "{}", d.message);
    }
}

/// Rules that never match one player at once have no set in common.
#[test]
fn rules_whose_filters_exclude_each_other() {
    safe(
        "#[subroutine(player)] fn slow(n: Number) -> Number { let kept = n * 10; wait(1); return kept; }
        rule \"first\" on each_player(team: Team1, player: All) { check(slow(1), 10); }
        rule \"second\" on each_player(team: Team2, player: All) { wait(0.5); check(slow(2), 20); }",
    );
}

/// A filter for one slot of one team lets one player in.
#[test]
fn a_rule_for_one_player_with_a_global_set() {
    safe(
        "#[subroutine(global)] fn slow() -> Number { let kept = slot_of(event_player()) + 1; wait(1); return kept; }
        rule \"host\" on each_player(team: Team1, player: Slot0) { check(slow(), 1); }",
    );
}

/// An event rule busy with a wait is not started again for its player.
#[test]
fn an_event_rule_never_overlaps_itself_for_one_player() {
    safe(
        "#[subroutine(player)] fn slow() -> Number { let kept = feed; wait(1); return kept; }
        rule \"hurt\" on took_damage(team: All, player: All) {
            let was = feed; check(slow(), was);
        }
        rule \"hits\" {
            wait(2);
            loop { feed += 1; damage(all_players(), all_players().first(), 1); wait(0.4); }
        }",
    );
}

#[test]
fn a_rule_that_cannot_overlap_itself() {
    safe(
        "#[subroutine] fn slow(n: Number) -> Number { let kept = n * 10; wait(0.2); return kept + n; }
        rule \"one\" { loop { feed += 1; check(slow(feed), feed * 11); check(slow(1), 11); wait(0.1); } }",
    );
}

#[test]
fn a_disabled_rule_is_no_caller() {
    safe(
        "#[subroutine] fn slow(n: Number) -> Number { let kept = n * 10; wait(1); return kept; }
        rule \"one\" { check(slow(1), 10); }
        #[disabled] rule \"two\" { wait(0.5); check(slow(2), 20); }",
    );
}

/// A subroutine no rule runs calls it: that call is never made.
#[test]
fn a_subroutine_nothing_runs_is_no_caller() {
    safe(
        "#[subroutine] fn slow(n: Number) -> Number { let kept = n * 10; wait(1); return kept; }
        #[subroutine] fn unused() { feed = slow(3); }
        rule \"one\" { check(slow(1), 10); }",
    );
}

// ------------------------------------------------------------ what is no use

#[test]
fn written_again_after_the_wait() {
    safe(&format!(
        "#[subroutine] fn slow(n: Number) -> Number {{
            let mut kept = n * 10; feed = kept;
            wait(1);
            kept = feed * 0 + 5; return kept;
        }} {}",
        two_rules("check(slow(N), 5);")
    ));
    // On every path, and in every turn of a loop.
    safe(
        "#[subroutine] fn slow() -> Number {
            let mut kept = 0;
            for global feed in 0..2 { kept = 7 + feed * 0; ran += kept * 0; wait(0.05); }
            if ran > 100 { kept = 5 + ran * 0; } else { kept = 5; }
            return kept;
        }
        rule \"one\" { wait(1); check(slow(), 5); }
        rule \"two\" { wait(1); check(slow(), 5); }",
    );
}

/// On one path only, it is still read.
#[test]
fn written_again_on_one_path_only() {
    hazard(
        &format!(
            "#[subroutine] fn slow() -> Number {{
                let mut kept = feed;
                wait(1);
                if ran > 100 {{ kept = 5; }}
                return kept;
            }} {}",
            two_rules("check(slow(), N);")
        ),
        &["kept"],
    );
}

#[test]
fn a_wait_after_the_last_read() {
    safe(&format!(
        "#[subroutine] fn slow(n: Number) {{
            let kept = n * 10; check(kept, n * 10); wait(kept * 0 + 1);
        }} {}",
        two_rules("slow(N);")
    ));
}

/// Read by the wait itself, whose duration is taken as it begins.
#[test]
fn a_parameter_the_wait_itself_reads() {
    safe(&format!(
        "#[subroutine] fn pause(t: Number) {{ wait(t); }} {}",
        "rule \"one\" { wait(1); feed = 1; pause(1); check(1, 1); }
        rule \"two\" { wait(1.5); pause(3); }"
    ));
}

#[test]
fn a_wait_in_an_arm_that_returns() {
    safe(&format!(
        "#[subroutine] fn slow(n: Number) -> Number {{
            let kept = n * 10;
            if feed > 100 {{ wait(1); return 0; }}
            return kept;
        }} {}",
        two_rules("check(slow(N), N * 10);")
    ));
}

#[test]
fn constants() {
    // One every run sets alike, though kept in a variable.
    safe(&format!(
        "#[subroutine] fn slow(names: [Number]) -> Number {{
            let k = 5;
            let at = vector(1, 2, 3);
            wait(1);
            return k + x_component_of(at) + names[1];
        }} {}",
        two_rules("check(slow([1, 2]), 8);")
    ));
}

/// Every set of a per-player subroutine holds its own event player.
#[test]
fn the_event_player_in_a_set_for_each_player() {
    safe(&format!(
        "#[subroutine] fn slow(p: Player) -> Number {{ wait(1); return slot_of(p); }}
        rule \"first\" {EACH} {{ check(slow(event_player()), slot_of(event_player())); }}
        rule \"second\" {EACH} {{ wait(0.5); check(slow(event_player()), slot_of(event_player())); }}"
    ));
}

#[test]
fn an_inlined_function_has_locals_for_each_call() {
    safe(&format!(
        "fn slow(n: Number) -> Number {{ let kept = n * 10 + feed * 0; wait(1); kept }} {}",
        two_rules("check(slow(N), N * 10);")
    ));
}

/// `--goal size` makes subroutines of functions, but of none that waits.
#[test]
fn functions_made_subroutines() {
    let body = (0..12).map(|i| format!("feed += kept * {i} + n;"));
    let src = format!(
        "fn work(n: Number) {{ let kept = n * 10 + feed * 0; wait(1); {} check(kept, n * 10); }} {}",
        body.collect::<String>(),
        two_rules("work(N); work(N);")
    );
    let opts = Options {
        goal: Goal::Size,
        ..Options::default()
    };
    let s = run_with(&src, opts);
    assert_eq!((s.ran, s.bad), (4.0, 0.0));
    assert!(s.w0109.is_empty(), "{:?}", s.w0109);
}

/// The ways out the help names.
#[test]
fn the_ways_out() {
    // Reading before the wait.
    safe(&format!(
        "#[subroutine] fn slow() {{ let kept = feed; check(kept, feed); wait(1); }} {}",
        two_rules("slow();")
    ));
    // Taking turns: right when run, though the compiler cannot tell.
    let turns = |allow: &str| {
        format!(
            "global busy: Bool = false;
            {allow} #[subroutine] fn slow(n: Number) -> Number {{ let kept = n * 10; wait(1); return kept; }}
            {}",
            two_rules("wait_until(!busy, 99); busy = true; check(slow(N), N * 10); busy = false;")
        )
    };
    let s = run(&turns(""));
    assert_eq!((s.ran, s.bad, s.w0109.len()), (2.0, 0.0, 1));
    safe(&turns("#[allow(W0109)]"));
}

/// Player and global rules: W0106 says it, once, and says it all.
#[test]
fn w0106_is_not_said_twice() {
    let s = run(&format!(
        "#[subroutine] fn slow(n: Number) -> Number {{ let kept = n * 10; wait(1); return kept; }}
        rule \"g\" {{ check(slow(1), 10); }}
        rule \"p\" {EACH} {{ check(slow(2), 20); }}"
    ));
    assert!(s.bad > 0.0);
    assert!(s.codes.contains(&"W0106"), "{:?}", s.codes);
    assert!(s.w0109.is_empty(), "{:?}", s.codes);
}

/// What the runs are, and the text of a warning in full.
#[test]
fn the_text() {
    let d = hazard(
        &format!(
            "#[subroutine(global)] fn slow() {PLAYERS}
            rule \"each\" {EACH} {{ slow(); check(event_player().mine, slot_of(event_player()) + 1); }}
            rule \"more\" {EACH} {{ start_rule(slow, StartRuleBehavior::DoNothing); }}"
        ),
        &["kept"],
    );
    assert_eq!(
        d.message,
        "`slow` reads `kept` after a wait, and 2 runs of it can overlap: one that starts during the wait overwrites it"
    );
    assert_eq!(
        d.notes[1],
        "run by rule \"each\" and `start_rule(slow, ..)` in rule \"more\""
    );
    assert!(
        d.help[0].contains("two rules of the same player"),
        "{:?}",
        d.help
    );
}

/// A name of a function written in place of its call says whose it is.
#[test]
fn a_local_of_an_inlined_function() {
    let s = run(&format!(
        "fn pause(t: Number) -> Number {{ let was = t * 10; wait(1); was }}
        #[subroutine] fn slow() -> Number {{ return pause(feed); }} {}",
        two_rules("check(slow(), N * 10);")
    ));
    assert!(s.bad > 0.0);
    assert!(
        s.w0109[0].message.contains("`was` of `pause`"),
        "{:?}",
        s.w0109
    );
}

/// The examples of docs/language.md ("Waits") and docs/diagnostics.md warn
/// as they say.
#[test]
fn the_examples_in_the_docs() {
    let fences = |doc: &str, from: &str| -> Vec<String> {
        let doc = doc.replace("\r\n", "\n");
        let at = &doc[doc.find(from).expect("the section")..];
        let end = at[1..].find("\n* **").map_or(at.len(), |i| i + 1);
        (at[..end].split("```rust\n").skip(1))
            .map(|x| x.split("```").next().unwrap().to_string())
            .collect()
    };
    let warned = |src: &str| {
        let (c, _) = compile_str(
            "t.ovr",
            &format!("player coins: Number = 0;\n{src}"),
            Options::default(),
        );
        assert!(!c.diags.has_errors(), "{:?}\n{src}", c.diags);
        (c.diags.list.iter()).filter(|d| d.code == "W0109").count()
    };
    let guide = fences(include_str!("../../../../docs/language.md"), "* **Waits.**");
    assert_eq!(guide.len(), 2);
    assert_eq!((warned(&guide[0]), warned(&guide[1])), (1, 1));
    assert_eq!(warned(&guide[0].replace("(global)", "(player)")), 0);
    let codes = fences(
        include_str!("../../../../docs/diagnostics.md"),
        "* **W0109**:",
    );
    assert_eq!(codes.len(), 1);
    assert_eq!(warned(&codes[0]), 2);
}

/// A recursive call reads the parameters it was given, `n` here, which was
/// kept across the wait. Its result is written as it returns, with no wait
/// before it is read, so it is not named.
#[test]
fn a_recursive_subroutine() {
    hazard(
        &format!(
            "#[subroutine] fn slow(n: Number) -> Number {{
                if n < 1 {{ return 0; }}
                wait(0.4);
                slow(n - 1) + 1
            }} {}",
            two_rules("check(slow(N + 2), N + 2);")
        ),
        &["n"],
    );
}

/// A call in a subroutine that nothing runs passes nothing.
#[test]
fn a_constant_with_another_value_in_code_that_never_runs() {
    safe(&format!(
        "#[subroutine] fn slow(n: Number) {{ wait(1); check(n, 7); }}
        #[subroutine] fn unused() {{ slow(3); }} {}",
        two_rules("slow(7);")
    ));
}

/// W0112 looks at the order of the text, so it does not see a parameter
/// read again when `loop_if` starts the body over: W0109 says it then.
#[test]
fn a_loop_action_in_a_left_rules_subroutine() {
    let (c, _) = compile_str(
        "t.ovr",
        "global feed: Number = 0;
        #[subroutine] fn f(n: Number) { feed += n; wait(1); loop_if(feed < 10); }
        rule \"L\" on player_left_match(team: All, player: All) { f(slot_of(event_player())); }",
        Options::default(),
    );
    assert!(!c.diags.has_errors(), "{:?}", c.diags);
    let codes: Vec<_> = c.diags.list.iter().map(|d| d.code).collect();
    assert!(
        codes.contains(&"W0109") || codes.contains(&"W0112"),
        "{codes:?}"
    );
}

/// A skip of a written count lands on one action: what it jumps over does
/// not read the local.
#[test]
fn a_read_that_a_written_skip_jumps_over() {
    let body = |count: &str, want: &str| {
        format!(
            "global seen: Number = 0;
            #[subroutine] fn slow() {{
                let kept = feed * 10; wait(1); skip({count}); seen = kept;
            }} {}",
            two_rules(&format!("slow(); check(seen, {want});"))
        )
    };
    safe(&body("1", "0"));
    hazard(&body("0", "N * 10"), &["kept"]);
}
