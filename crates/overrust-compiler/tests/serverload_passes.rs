//! Targeted tests of the v0.9 passes O2, O6, O9 and O10: programs each
//! pass must rewrite (the Workshop text has the new form, and the program
//! does the same as its unoptimised build in every simulated world) and
//! near misses it must leave alone (the same text as without the flag).

use overrust_compiler::experimental::Experimental;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, Outcome, simulate};

fn parse(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{text}", d.list);
    p
}

/// The default build without the default server-load passes, so that a
/// flag's build differs from it by that pass alone.
fn base() -> Options {
    Options {
        passes: Passes::default()
            .without("living-players")
            .without("loop-builtins")
            .without("no-churn"),
        ..Options::default()
    }
}

fn with(flag: &str) -> Options {
    Options {
        experimental: Experimental::only(flag),
        ..base()
    }
}

fn reference() -> Options {
    Options {
        optimize: false,
        isolate_locals: true,
        ..Options::default()
    }
}

/// OverRust source compiled with `opts`, as Workshop text.
fn text(src: &str, opts: Options) -> String {
    compile_str("t.ovr", src, opts)
        .0
        .output
        .unwrap_or_else(|| panic!("does not compile:\n{src}"))
}

/// Workshop text compiled with `opts`, as Workshop text.
fn text_ow(src: &str, opts: Options) -> String {
    compile_program(parse(src), opts)
        .output
        .unwrap_or_else(|| panic!("does not compile:\n{src}"))
}

/// The scenarios and the scripted world (bots join, leave, die).
fn worlds() -> Vec<(String, Config)> {
    let mut w: Vec<(String, Config)> = ScenarioSet::parse("all")
        .expect("scenarios")
        .list()
        .into_iter()
        .map(|s| (s.name.to_string(), s.config(400)))
        .collect();
    w.push((
        "scripted".into(),
        Config {
            ticks: 400,
            scripted: true,
            ..Config::default()
        },
    ));
    w
}

fn run(p: &Program, cfg: &Config) -> Outcome {
    let mut o = simulate(p, cfg);
    o.globals.retain(|(n, _)| !n.starts_with("__"));
    for v in &mut o.players {
        v.retain(|(n, _)| !n.starts_with("__"));
    }
    o
}

/// Panics if `a` and `b` behave differently in any world.
fn same_behaviour(a: &str, b: &str, what: &str) {
    let (pa, pb) = (parse(a), parse(b));
    for (name, cfg) in worlds() {
        let (oa, ob) = (run(&pa, &cfg), run(&pb, &cfg));
        assert!(!oa.effects.is_empty(), "{what}: nothing happens in {name}");
        if let Some(d) = difference(&oa, &ob) {
            panic!("{what}, world {name}: {d}\n--- reference\n{a}\n--- rewritten\n{b}");
        }
    }
}

/// `src` under `flag` has every text of `want` and behaves as its
/// reference build.
fn rewritten(src: &str, flag: &str, want: &[&str], absent: &[&str]) {
    let got = text(src, with(flag));
    for w in want {
        assert!(got.contains(w), "{flag}: no `{w}` in\n{got}");
    }
    for w in absent {
        assert!(!got.contains(w), "{flag}: `{w}` is still in\n{got}");
    }
    same_behaviour(&text(src, reference()), &got, flag);
}

/// `src` under `flag` is exactly as without it.
fn untouched(src: &str, flag: &str) {
    let off = text(src, base());
    let on = text(src, with(flag));
    assert_eq!(off, on, "{flag} changed\n{src}");
}

/// A mode that shows `shown` to everyone every few ticks.
fn shows(globals: &str, body: &str, shown: &str) -> String {
    format!(
        "{globals}\nrule \"r\" {{\n    loop {{\n    wait(0.1);\n{body}\n    small_message(all_players(Team::AllTeams), format!(\"{{}}\", {shown}));\n    }}\n}}\n{DRIVER}"
    )
}

/// Kills, resurrects and brings bots in and out, so player lists change.
const DRIVER: &str = "rule \"driver\" {\n    loop {\n    wait(0.3);\n    kill(players_in_slot(0, Team::Team1), null);\n    create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(0, 0, 0), vector(0, 0, 1));\n    wait(0.3);\n    resurrect(players_in_slot(0, Team::Team1));\n    kill(players_in_slot(1, Team::Team2), null);\n    wait(0.3);\n    destroy_dummy_bot(Team::Team2, 3);\n    start_forcing_player_to_be_hero(players_in_slot(1, Team::Team1), Hero::Mercy);\n    }\n}\n";

// ------------------------------------------------------------------ O9

#[test]
fn o9_each_predicate_is_rewritten_with_the_same_behaviour() {
    for (pred, list) in [
        ("is_alive(p)", "All Living Players(Team 2)"),
        ("is_dead(p)", "All Dead Players(Team 2)"),
        ("!is_dead(p)", "All Living Players(Team 2)"),
        ("!is_alive(p)", "All Dead Players(Team 2)"),
        ("is_on_objective(p)", "All Players On Objective(Team 2)"),
        (
            "!is_on_objective(p)",
            "All Players Not On Objective(Team 2)",
        ),
        (
            "hero_of(p) == Hero::Mercy",
            "Players On Hero(Hero(Mercy), Team 2)",
        ),
    ] {
        let src = shows(
            "global out: [Player] = [];",
            &format!("    out = all_players(Team::Team2).filter(|p| {pred});"),
            "out",
        );
        rewritten(&src, "living-players", &[list], &["Filtered Array"]);
    }
}

#[test]
fn o9_counts_and_all_teams() {
    for (pred, number) in [
        ("is_alive(p)", "Number Of Living Players(All Teams)"),
        ("is_dead(p)", "Number Of Dead Players(All Teams)"),
        (
            "is_on_objective(p)",
            "Number Of Players On Objective(All Teams)",
        ),
        (
            "hero_of(p) == Hero::Ana",
            "Number Of Heroes(Hero(Ana), All Teams)",
        ),
    ] {
        let src = shows(
            "global n: Number = 0;",
            &format!("    n = all_players(Team::AllTeams).filter(|p| {pred}).len();"),
            "n",
        );
        rewritten(
            &src,
            "living-players",
            &[number],
            &["Filtered Array", "Count Of"],
        );
    }
}

#[test]
fn o9_near_misses() {
    for pred in [
        "is_alive(p) && is_on_ground(p)",
        "health(p) > 100",
        "is_alive(host_player())",
        "hero_of(p) == hero_of(host_player())",
        "is_in_spawn_room(p)",
        "is_dummy_bot(p)",
    ] {
        let src = shows(
            "global out: [Player] = [];",
            &format!("    out = all_players(Team::AllTeams).filter(|p| {pred});"),
            "out",
        );
        untouched(&src, "living-players");
    }
    // Not `All Players`.
    let src = shows(
        "global out: [Player] = [];",
        "    out = all_living_players(Team::AllTeams).filter(|p| is_dead(p));",
        "out",
    );
    untouched(&src, "living-players");
}

#[test]
fn o9_on_workshop_input() {
    let ow = "variables { global: 0: a }\nrule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a = Filtered Array(All Players(Team 1), Is Alive(Current Array Element)); Small Message(All Players(All Teams), Global.a); Loop; } }\n";
    let got = text_ow(ow, with("living-players"));
    assert!(got.contains("All Living Players(Team 1)"), "{got}");
    same_behaviour(
        &text_ow(
            ow,
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
        &got,
        "O9 workshop",
    );
}

/// `Count Of` of a built-in list written directly becomes the matching
/// `Number Of` value, including on-objective, which the promotion audit
/// checked in game (verify/promo-o9.ovr: Control and Escort, 0 differences
/// with players on the objective, and in the tick of Kill, Resurrect,
/// Create, Destroy and a forced hero).
#[test]
fn o9_counts_of_lists_written_directly() {
    let ow = "variables { global: 0: a 1: b }\nrule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a = Count Of(All Players On Objective(Team 1)); Global.b = Count Of(All Living Players(All Teams)); Small Message(All Players(All Teams), Custom String(\"{0} {1}\", Global.a, Global.b)); Loop; } }\n";
    let got = text_ow(ow, with("living-players"));
    assert!(
        got.contains("Number Of Players On Objective(Team 1)"),
        "{got}"
    );
    assert!(got.contains("Number Of Living Players(All Teams)"), "{got}");
    assert!(!got.contains("Count Of"), "{got}");
    same_behaviour(
        &text_ow(
            ow,
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
        &got,
        "O9 counts",
    );
}

/// The simulator's model behind the on-objective rewrites: the four
/// values agree on who is on the objective, and it changes over time.
#[test]
fn o9_the_simulator_models_on_objective_consistently() {
    let ow = "rule(\"r\") { event { Ongoing - Global; } actions { Small Message(All Players(All Teams), Custom String(\"{0}|{1}|{2}\", Filtered Array(All Players(All Teams), Is On Objective(Current Array Element)), All Players On Objective(All Teams), Count Of(Filtered Array(All Players(All Teams), Not(Is On Objective(Current Array Element)))))); Small Message(All Players(All Teams), Custom String(\"{0}|{1}\", Number of Players On Objective(All Teams), Count Of(All Players Not On Objective(All Teams)))); Wait(0.016, Ignore Condition); Loop; } }\n";
    let p = parse(ow);
    let o = simulate(
        &p,
        &Config {
            ticks: 200,
            ..Config::default()
        },
    );
    let mut seen = std::collections::BTreeSet::new();
    for pair in o.effects.chunks(2) {
        let a = pair[0].args[1].to_string();
        let parts: Vec<&str> = a.split('|').collect();
        // `{list}|{list}|{count}`: the lists print alike.
        let (filtered, builtin) = (parts[0], parts[1]);
        assert_eq!(filtered, builtin, "{a}");
        let b = pair[1].args[1].to_string();
        let nums: Vec<f64> = b.split('|').map(|x| x.parse().expect("number")).collect();
        let off: f64 = parts[2].parse().expect("count");
        assert_eq!(nums[1], off, "{b} / {a}");
        seen.insert(nums[0] as u32);
    }
    assert!(seen.len() > 1, "on-objective never changes: {seen:?}");
}

// ----------------------------------------------------------------- O10

#[test]
fn o10_adds_the_action_without_changing_behaviour() {
    let src = shows("global g: Number = 0;", "    g += 1;", "g");
    rewritten(
        &src,
        "inspector-off",
        &["Disable Inspector Recording;"],
        &[],
    );
    // A first rule with a condition gets a rule before it.
    let src = format!(
        "global g: Number = 0;\nrule \"first\" when g == 0 {{\n    g = 1;\n    small_message(all_players(Team::AllTeams), \"x\");\n}}\n{DRIVER}"
    );
    let got = text(&src, with("inspector-off"));
    assert!(
        got.find("OverRust: disable Inspector recording").unwrap()
            < got.find("rule(\"first\")").unwrap(),
        "{got}"
    );
    same_behaviour(&text(&src, reference()), &got, "O10 new rule");
}

#[test]
fn o10_near_misses() {
    for body in [
        "    log_to_inspector(\"x\");",
        "    enable_inspector_recording();",
        "    disable_inspector_recording();",
    ] {
        let src = shows("global g: Number = 0;", body, "g");
        untouched(&src, "inspector-off");
    }
}

#[test]
fn o10_debug_builds_get_the_same_output() {
    // Debug info never changes the output (see `debug_neutral.rs`).
    let src = shows("global g: Number = 0;", "    g += 1;", "g");
    let dbg = Options {
        debug_info: true,
        ..with("inspector-off")
    };
    let got = text(&src, dbg);
    assert!(got.contains("Disable Inspector Recording"), "{got}");
    assert_eq!(got, text(&src, with("inspector-off")));
}

#[test]
fn o10_a_rule_with_a_loop_does_not_take_it() {
    // The first rule loops: it would disable the recording on every pass.
    let ow = "rule(\"r\") { event { Ongoing - Global; } actions { Small Message(All Players(All Teams), 1); Wait(1, Ignore Condition); Loop; } }\n";
    let got = text_ow(ow, with("inspector-off"));
    assert!(
        got.contains("OverRust: disable Inspector recording"),
        "{got}"
    );
    same_behaviour(
        &text_ow(
            ow,
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
        &got,
        "O10 loop",
    );
}

// ------------------------------------------------------------------ O6

const LOOP_GLOBALS: &str = "global nums: [Number] = [3, 1, 4, 1, 5, 9, 2, 6];\nglobal acc: [Number] = [];\nglobal pacc: [Player] = [];\nglobal n: Number = 0;\nglobal found: Bool = false;\nglobal k: Number = 2;";

#[test]
fn o6_each_shape_is_rewritten_with_the_same_behaviour() {
    for (body, shown, want) in [
        (
            "    acc = [];\n    for x in nums { if x > k { acc.push(x); } }",
            "acc",
            "Filtered Array(Global.nums",
        ),
        (
            "    acc = [];\n    for x in nums { acc.push(x * 2 + k); }",
            "acc",
            "Mapped Array(Global.nums",
        ),
        (
            "    n = 0;\n    for x in nums { if x > k { n += 1; } }",
            "n",
            "Count Of(Filtered Array(Global.nums",
        ),
        (
            "    found = false;\n    for x in nums { if x == k + 7 { found = true; } }",
            "found",
            "Is True For Any(Global.nums",
        ),
        (
            "    found = false;\n    for x in nums { if x == k + 7 { found = true; break; } }",
            "found",
            "Is True For Any(Global.nums",
        ),
        (
            "    found = true;\n    for x in nums { if x < k + 8 { found = false; } }",
            "found",
            "Is True For All(Global.nums",
        ),
        (
            "    found = true;\n    for x in nums { if !(x < k + 8) { found = false; break; } }",
            "found",
            "Is True For All(Global.nums",
        ),
        (
            "    pacc = [];\n    for p in all_players(Team::AllTeams) { if health(p) > 100 { pacc.push(p); } }",
            "pacc",
            "Filtered Array(",
        ),
        (
            "    n = 0;\n    for p in all_players(Team::Team1).filter(|q| is_alive(q)) { if health(p) > 100 { n += 1; } }",
            "n",
            "Count Of(Filtered Array(",
        ),
        (
            "    k += 1;\n    acc = [];\n    for i in 0..nums.len() { if nums[i] % k == 0 { acc.push(nums[i]); } }",
            "acc",
            "Filtered Array(Global.nums",
        ),
    ] {
        let src = shows(LOOP_GLOBALS, body, shown);
        rewritten(&src, "loop-builtins", &[want], &["For Global Variable"]);
    }
}

#[test]
fn o6_player_variable_loops() {
    let src = format!(
        "player mine: [Player] = [];\nplayer cnt: Number = 0;\nrule \"each\" on each_player(team: All, player: All) {{\n    loop {{\n    wait(0.2);\n    mine = [];\n    for p in all_players(Team::AllTeams) {{\n        if distance_between(position_of(p), position_of(event_player())) < 10 {{\n            mine.push(p);\n        }}\n    }}\n    cnt = 0;\n    for p in all_players(Team::AllTeams) {{ if is_dead(p) {{ cnt += 1; }} }}\n    small_message(event_player(), format!(\"{{}} {{}}\", mine, cnt));\n    }}\n}}\n{DRIVER}"
    );
    rewritten(
        &src,
        "loop-builtins",
        &["Filtered Array(", "Count Of(Filtered Array("],
        &["For Player Variable"],
    );
}

#[test]
fn o6_a_named_loop_variable_keeps_its_final_value() {
    // `for global i` counts in a declared global: its last value stays.
    let src = shows(
        &format!("{LOOP_GLOBALS}\nglobal i: Number = 0;"),
        "    n = 0;\n    for global i in 0..nums.len() { if nums[i] > k { n += 1; } }\n    small_message(all_players(Team::AllTeams), format!(\"i {}\", i));",
        "n",
    );
    rewritten(
        &src,
        "loop-builtins",
        &[
            "Count Of(Filtered Array(",
            "Global.i = Count Of(Global.nums)",
        ],
        &["For Global Variable"],
    );
    // With a break, where it stopped is not reproduced: kept.
    let src = shows(
        &format!("{LOOP_GLOBALS}\nglobal i: Number = 0;"),
        "    found = false;\n    for global i in 0..nums.len() { if nums[i] > k { found = true; break; } }\n    small_message(all_players(Team::AllTeams), format!(\"i {}\", i));",
        "found",
    );
    untouched(&src, "loop-builtins");
}

#[test]
fn o6_near_misses() {
    for body in [
        // A wait in the loop.
        "    n = 0;\n    for x in nums { if x > k { n += 1; } wait(0.016); }",
        // The array changes in the loop.
        "    acc = [];\n    for x in nums { if x > 1 { acc.push(x); nums.push(x - 1); } if nums.len() > 12 { break; } }",
        // A random condition or mapping.
        "    n = 0;\n    for x in nums { if random_integer(0, 1) == 1 { n += 1; } }",
        "    acc = [];\n    for x in nums { acc.push(x + random_real(0, 1)); }",
        // The condition reads what the loop builds.
        "    acc = [];\n    for x in nums { if !acc.contains(x) { acc.push(x); } }",
        "    n = 0;\n    for x in nums { if x > n { n += 1; } }",
        // No fresh start value just before the loop.
        "    for x in nums { if x > k { acc.push(x); } }",
        "    n = 1;\n    for x in nums { if x > k { n += 1; } }",
        "    acc = [];\n    small_message(all_players(Team::AllTeams), \"between\");\n    for x in nums { if x > k { acc.push(x); } }",
        // More in the body.
        "    n = 0;\n    for x in nums { if x > k { n += 1; small_message(all_players(Team::AllTeams), \"x\"); } }",
        "    n = 0;\n    for x in nums { if x > k { n += 2; } }",
        "    n = 0;\n    for x in nums { if x > k { n += 1; } else { n -= 1; } }",
        // A search that keeps the index.
        "    n = -1;\n    for i in 0..nums.len() { if nums[i] == 4 { n = i; break; } }",
        // The loop index used other than to read the element.
        "    acc = [];\n    for i in 0..nums.len() { if nums[i] > i { acc.push(nums[i]); } }",
        // Counting down, or not from 0.
        "    acc = [];\n    for i in 1..nums.len() { if nums[i] > k { acc.push(nums[i]); } }",
        // A lambda in the condition.
        "    n = 0;\n    for x in nums { if all_players(Team::AllTeams).any(|p| health(p) > x) { n += 1; } }",
    ] {
        let src = shows(LOOP_GLOBALS, body, "n");
        untouched(&src, "loop-builtins");
    }
}

#[test]
fn o6_arrays_whose_elements_may_be_arrays_are_not_rewritten() {
    // Rows: O6 leaves arrays whose elements may be arrays alone.
    let src = shows(
        "global grid: [[Number]] = [[1, 2], [3]];\nglobal acc: [[Number]] = [];",
        "    acc = [];\n    for row in grid { if row.len() > 1 { acc.push(row); } }",
        "acc",
    );
    untouched(&src, "loop-builtins");
    // A variable that may hold anything (set to a number elsewhere).
    let src = shows(
        "global nums: [Number] = [1, 2];\nglobal acc: [Number] = [];\nglobal flip: Number = 0;",
        "    acc = [];\n    for x in nums { if x > 1 { acc.push(x); } }",
        "acc",
    )
    .replace(
        "rule \"driver\" {",
        "rule \"poison\" {\n    wait(5);\n    flip = nums[0];\n}\nrule \"driver\" {",
    );
    // `flip` is a number: `nums` itself stays an array of numbers.
    rewritten(&src, "loop-builtins", &["Filtered Array(Global.nums"], &[]);
    // A mapping that may give an array is not a `Mapped Array`.
    let src = shows(
        "global nums: [Number] = [1, 2];\nglobal acc: [[Number]] = [];\nglobal other: [Number] = [];",
        "    acc = [];\n    for x in nums { acc.push(other); }",
        "acc",
    );
    untouched(&src, "loop-builtins");
}

#[test]
fn o6_on_workshop_input() {
    // A loop over a value of known type, as OverPy writes it.
    let ow = "variables { global: 0: a 1: i 2: n }\nrule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.n = 0; For Global Variable(i, 0, Count Of(All Players(All Teams)), 1); If(Is Alive(Value In Array(All Players(All Teams), Global.i))); Global.n += 1; End; End; Small Message(All Players(All Teams), Global.n); Loop; } }\n";
    let got = text_ow(ow, with("loop-builtins"));
    assert!(
        got.contains("Count Of(Filtered Array(All Players(All Teams)"),
        "{got}"
    );
    // `i` is a named variable: it ends as the loop left it.
    assert!(got.contains("Global.i = "), "{got}");
    same_behaviour(
        &text_ow(
            ow,
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
        &got,
        "O6 workshop",
    );
    // The same over a variable of unknown type: kept.
    let ow2 = ow
        .replace("Count Of(All Players(All Teams))", "Count Of(Global.a)")
        .replace(
            "Value In Array(All Players(All Teams), Global.i)",
            "Value In Array(Global.a, Global.i)",
        );
    let off = text_ow(&ow2, Options::default());
    assert_eq!(off, text_ow(&ow2, with("loop-builtins")));
}

#[test]
fn o6_values_that_can_be_null_are_not_appended() {
    // `Player Closest To Reticle` is Null with no player to return. The loop
    // appends it with `Append To Array`; `Mapped Array` keeps a Null element.
    // Whether the two agree is A27, so such loops are left alone.
    let ow = "variables { global: 0: t 1: i 2: a }
rule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.t = Empty Array; For Global Variable(i, 0, Count Of(All Players(All Teams)), 1); Modify Global Variable(t, Append To Array, Player Closest To Reticle(Value In Array(All Players(All Teams), Global.i), Team 2)); End; Small Message(All Players(All Teams), Count Of(Global.t)); Loop; } }
";
    assert_eq!(
        text_ow(ow, Options::default()),
        text_ow(ow, with("loop-builtins"))
    );
    // An array that holds such a value, filtered.
    let ow = "variables { global: 0: t 1: i 2: a }
rule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a = Array(Host Player, Player Closest To Reticle(Host Player, Team 2), Host Player); Global.t = Empty Array; For Global Variable(i, 0, Count Of(Global.a), 1); If(Is Dead(Value In Array(Global.a, Global.i))); Modify Global Variable(t, Append To Array, Value In Array(Global.a, Global.i)); End; End; Small Message(All Players(All Teams), Count Of(Global.t)); Loop; } }
";
    assert_eq!(
        text_ow(ow, Options::default()),
        text_ow(ow, with("loop-builtins"))
    );
}

// ------------------------------------------------------------------ O2

#[test]
fn o2_the_cheaper_operand_goes_first() {
    for cond in [
        "all_players(Team::AllTeams).any(|p| is_alive(p)) && k == 1",
        "all_players(Team::AllTeams).any(|p| health(p) > 50) || k > 3",
        "(distance_between(vector(k, 0, 0), vector(1, 0, 0)) < 3 && k > 0) && k < 9",
    ] {
        let src = shows(
            "global k: Number = 0;\nglobal b: Bool = false;",
            &format!("    k += 1;\n    b = {cond};"),
            "b",
        );
        let got = text(&src, with("operand-order"));
        let line = got
            .lines()
            .find(|l| l.contains("Global.b =") && l.contains("Global.k"))
            .expect("b");
        let first_k = line.find("Global.k").expect("k");
        let heavy = line
            .find("Is True For Any")
            .or_else(|| line.find("Distance Between"))
            .expect("heavy");
        assert!(first_k < heavy, "{cond}: {line}");
        same_behaviour(&text(&src, reference()), &got, "O2");
    }
}

#[test]
fn o2_rule_condition_sub_expressions() {
    let src = format!(
        "global k: Number = 0;\nrule \"c\" when all_players(Team::AllTeams).any(|p| is_alive(p)) || k > 5 {{\n    k += 1;\n    small_message(all_players(Team::AllTeams), format!(\"{{}}\", k));\n    wait(0.2);\n}}\n{DRIVER}"
    );
    let got = text(&src, with("operand-order"));
    let cond = &got[got.find("conditions").expect("conditions")..];
    assert!(
        cond.find("Global.k > 5").unwrap() < cond.find("Is True For Any").unwrap(),
        "{cond}"
    );
    same_behaviour(&text(&src, reference()), &got, "O2 condition");
}

/// A long chain is ordered once, from its root: 3,000 operands compile in
/// well under a second (it was quadratic: 4,000 took 14 s and 319 MB).
#[test]
fn o2_a_long_chain_is_ordered_quickly() {
    // The front end recurses over the chain: like the command line, run
    // on a thread with the stack the library asks for (a debug build
    // overflows the test thread's 2 MiB).
    std::thread::Builder::new()
        .stack_size(overrust_compiler::STACK_SIZE)
        .spawn(long_chain)
        .unwrap()
        .join()
        .unwrap();
}

fn long_chain() {
    let n = 3000;
    let ops: Vec<String> = (0..n)
        .map(|i| {
            if i % 2 == 0 {
                // Distinct, so none is hoisted into a variable.
                format!(
                    "Is In Line Of Sight(Host Player, Vector({i}, 0, 0), Barriers Do Not Block LOS)"
                )
            } else {
                format!("Global.a == {i}")
            }
        })
        .collect();
    let ow = format!(
        "variables {{ global: 0: a 1: b }}
rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Global.b = {}; Wait(1, Ignore Condition); Loop; }} }}
",
        ops.join(" || ")
    );
    let t = std::time::Instant::now();
    let got = text_ow(&ow, with("operand-order"));
    assert!(t.elapsed().as_secs() < 20, "took {:?}", t.elapsed());
    // Every cheap comparison comes before the first line-of-sight test.
    let line = got.lines().find(|l| l.contains("Global.b =")).expect("b");
    let los = line.find("Is In Line of Sight").expect("los");
    assert_eq!(
        line[..los].matches("Global.a ==").count(),
        n / 2,
        "{}",
        &line[..300]
    );
}

#[test]
fn o2_near_misses() {
    for cond in [
        // Random operands keep their order.
        "all_players(Team::AllTeams).any(|p| is_alive(p)) && random_integer(0, 3) == 1",
        "random_value_in_array([true, false]) || all_players(Team::AllTeams).any(|p| is_alive(p))",
        // Equal costs.
        "k == 1 && k == 2",
        // Already cheapest first.
        "k == 1 || all_players(Team::AllTeams).any(|p| is_alive(p))",
    ] {
        let src = shows(
            "global k: Number = 0;\nglobal b: Bool = false;",
            &format!("    k += 1;\n    b = {cond};"),
            "b",
        );
        untouched(&src, "operand-order");
    }
}

#[test]
fn o2_operands_of_unknown_type_keep_their_order() {
    // Workshop input: `And` of a number and a Bool may give back an
    // operand in game (check B5), so the order is kept.
    let ow = "variables { global: 0: a 1: b }\nrule(\"r\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.b = And(Is True For Any(All Players(All Teams), Is Alive(Current Array Element)), Global.a); Small Message(All Players(All Teams), Global.b); Global.a += 1; Loop; } }\n";
    let off = text_ow(ow, Options::default());
    assert_eq!(off, text_ow(ow, with("operand-order")));
}
