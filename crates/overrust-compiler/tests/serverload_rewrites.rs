//! Targeted tests of the server-load rewrites O3 (`event-filter`), O7
//! (`no-churn`) and O8 (`reevaluation`), and of O4 (`global-rules`)
//! staying a no-op: for each, programs that must be rewritten (the
//! Workshop text has the new form and the simulator sees the same
//! behaviour in every world, including the test world where bots join
//! late, leave, die and change hero and team), and near misses that must
//! not be. Also the simulator models the rewrites rely on: filters checked
//! as conditions, `Move Player To Team`, repeated state actions, and
//! creations compared on what their re-evaluation can change.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::{Options, compile_program};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::SCENARIOS;
use overrust_workshop::sim::{Config, Outcome, simulate};

fn parse(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{text}", d.list);
    p
}

fn build(text: &str, opts: Options) -> String {
    let c = compile_program(parse(text), opts);
    c.output
        .unwrap_or_else(|| panic!("does not compile: {:?}", c.diags.list))
}

/// The default build without `no-churn`, a default pass since Phase II,
/// so that a flag's build differs from it by that pass alone.
fn base() -> Options {
    Options {
        passes: overrust_compiler::passes::Passes::default().without("no-churn"),
        ..Options::default()
    }
}

fn with(flag: &str) -> Options {
    Options {
        experimental: Experimental::only(flag),
        ..base()
    }
}

/// The test world: four players at the start; the program's own driver
/// rule adds, removes, kills and changes them.
fn scripted(players: usize) -> Config {
    let base = Config::default();
    Config {
        ticks: 900,
        scripted: true,
        players: base.players.into_iter().take(players).collect(),
        event_period: 0,
        rare_event_period: 0,
        death_period: 0,
        ..Config::default()
    }
}

fn worlds() -> Vec<(String, Config)> {
    let mut w: Vec<(String, Config)> = SCENARIOS
        .iter()
        .map(|s| (s.name.to_string(), s.config(700)))
        .collect();
    w.push(("scripted".into(), scripted(4)));
    w.push(("scripted, one player".into(), scripted(1)));
    w.push((
        "scripted with events".into(),
        Config {
            scripted: true,
            ticks: 700,
            ..Config::default()
        },
    ));
    w
}

fn outcomes(text: &str) -> Vec<Outcome> {
    let p = parse(text);
    worlds().iter().map(|(_, c)| simulate(&p, c)).collect()
}

/// Asserts the flag's build behaves as the unoptimised reference in every
/// world; returns the flag's build.
fn same_behaviour(src: &str, flag: &str) -> String {
    let reference = build(
        src,
        Options {
            optimize: false,
            ..Options::default()
        },
    );
    let flagged = build(src, with(flag));
    let want = outcomes(&reference);
    assert!(
        want.iter().all(|o| !o.effects.is_empty()),
        "the reference does nothing in some world"
    );
    let got = outcomes(&flagged);
    for (((name, _), a), b) in worlds().iter().zip(&want).zip(&got) {
        if let Some(d) = difference(a, b) {
            panic!("--experimental {flag}, world {name}: {d}\n{flagged}");
        }
    }
    flagged
}

/// Asserts the flag rewrites `src` (its build differs from the default
/// build without the flag) without changing behaviour; returns the flag's build.
fn rewritten(src: &str, flag: &str) -> String {
    let out = same_behaviour(src, flag);
    assert_ne!(
        out,
        build(src, base()),
        "--experimental {flag} changed nothing"
    );
    out
}

/// Asserts the flag leaves `src` as the default build has it.
fn untouched(src: &str, flag: &str) {
    let out = same_behaviour(src, flag);
    assert_eq!(
        out,
        build(src, base()),
        "--experimental {flag} rewrote a near miss"
    );
}

const VARS: &str =
    "variables\n{\n\tglobal:\n\t\t0: g\n\t\t1: h\n\tplayer:\n\t\t0: pv\n\t\t1: pw\n}\n\n";

/// A global rule that changes the world over time: bots join and leave,
/// players die, change hero and change team.
const DRIVER: &str = r#"
rule("driver")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		Wait(0.5, Ignore Condition);
		Start Forcing Player To Be Hero(Players In Slot(0, Team 1), Hero(Mercy));
		Wait(0.5, Ignore Condition);
		Create Dummy Bot(Hero(Mercy), Team 2, 3, Vector(0, 0, 0), Vector(0, 0, 1));
		Global.g += 1;
		Wait(0.5, Ignore Condition);
		Start Forcing Player To Be Hero(Players In Slot(0, Team 1), Hero(Ana));
		Move Player To Team(Players In Slot(1, Team 1), Team 2, 2);
		Wait(0.5, Ignore Condition);
		Kill(Players In Slot(3, Team 2), Null);
		Start Forcing Player To Be Hero(Players In Slot(1, Team 2), Hero(Mercy));
		Wait(0.5, Ignore Condition);
		Move Player To Team(Players In Slot(2, Team 2), Team 1, 1);
		Destroy Dummy Bot(Team 2, 3);
		Global.g += 1;
		Wait(0.5, Ignore Condition);
		Create Dummy Bot(Hero(Ana), Team 1, 5, Vector(0, 0, 0), Vector(0, 0, 1));
		Start Forcing Player To Be Hero(All Players(All Teams), Hero(Ana));
	}
}
"#;

fn each_player(name: &str, team: &str, player: &str, conds: &[&str], actions: &[&str]) -> String {
    each(name, "Ongoing - Each Player", team, player, conds, actions)
}

fn each(
    name: &str,
    event: &str,
    team: &str,
    player: &str,
    conds: &[&str],
    actions: &[&str],
) -> String {
    let mut s = format!(
        "rule(\"{name}\")\n{{\n\tevent\n\t{{\n\t\t{event};\n\t\t{team};\n\t\t{player};\n\t}}\n"
    );
    if !conds.is_empty() {
        s.push_str("\n\tconditions\n\t{\n");
        for c in conds {
            s.push_str(&format!("\t\t{c};\n"));
        }
        s.push_str("\t}\n");
    }
    s.push_str("\n\tactions\n\t{\n");
    for a in actions {
        s.push_str(&format!("\t\t{a};\n"));
    }
    s.push_str("\t}\n}\n");
    s
}

fn global(name: &str, actions: &[&str]) -> String {
    let mut s = format!(
        "rule(\"{name}\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n"
    );
    for a in actions {
        s.push_str(&format!("\t\t{a};\n"));
    }
    s.push_str("\t}\n}\n");
    s
}

const COUNT: &[&str] = &[
    "Event Player.pv += 1",
    "Small Message(Event Player, Custom String(\"{0} {1}\", Event Player.pv, Slot Of(Event Player)))",
];

fn program(rules: &[String]) -> String {
    format!("{VARS}{DRIVER}{}", rules.concat())
}

/// The event block of the rule called `name` in Workshop text.
fn event_of<'a>(text: &'a str, name: &str) -> &'a str {
    let at = text
        .find(&format!("rule(\"{name}\")"))
        .unwrap_or_else(|| panic!("no rule {name}\n{text}"));
    let rest = &text[at..];
    let end = rest
        .find("}\n\n")
        .or_else(|| rest.find('}'))
        .unwrap_or(rest.len());
    let cond_end = rest.find("actions").unwrap_or(rest.len());
    &rest[..end.max(cond_end)]
}

// ---------------------------------------------------------------------
// The simulator's models.

/// Simulates Workshop text in the test world.
fn run_scripted(text: &str, players: usize) -> Outcome {
    simulate(&parse(text), &scripted(players))
}

#[test]
fn a_filtered_rule_starts_when_its_player_becomes_the_hero() {
    // Player 0 is Ana (variant 0) at the start, becomes Mercy, then Ana.
    let text = program(&[each_player("ana", "All", "Ana", &[], COUNT)]);
    let o = run_scripted(&text, 4);
    let ticks: Vec<u32> = o
        .effects
        .iter()
        .filter(|e| e.describe().starts_with("Small Message"))
        .map(|e| e.tick)
        .collect();
    // At the start, and again when forced back to Ana (1.5 s in), and for
    // the bots and players forced to Ana at the end.
    assert!(ticks.first() == Some(&0), "{ticks:?}");
    assert!(ticks.iter().any(|&t| (90..100).contains(&t)), "{ticks:?}");
    assert!(ticks.len() >= 4, "{ticks:?}");
    // The same with the condition instead of the filter.
    let cond = program(&[each_player(
        "ana",
        "All",
        "All",
        &["Hero Of(Event Player) == Hero(Ana)"],
        COUNT,
    )]);
    assert!(difference(&o, &run_scripted(&cond, 4)).is_none());
}

/// Check A22c, seen in game on 2026-12-01 (twice): when its player stops
/// matching, a hero filter ends a running instance and a hero condition
/// does not (a looping instance ran 0 times against 13). This is why
/// `event-filter` must leave every rule that can still be running when
/// its player changes; the rule here is one, and stays untouched.
#[test]
fn a22c_a_filter_ends_a_running_instance_a_condition_does_not() {
    let looping = [
        "Event Player.pv += 1",
        "Small Message(Event Player, Event Player.pv)",
        "Wait(0.1, Ignore Condition)",
        "Loop",
    ];
    let by_filter = program(&[each_player("ana", "All", "Ana", &[], &looping)]);
    let by_condition = program(&[each_player(
        "ana",
        "All",
        "All",
        &["Hero Of(Event Player) == Hero(Ana)"],
        &looping,
    )]);
    // Player 0 is Ana, becomes Mercy, then Ana again (the driver).
    let filtered = run_scripted(&by_filter, 4);
    let conditioned = run_scripted(&by_condition, 4);
    let messages = |o: &Outcome| {
        o.effects
            .iter()
            .filter(|e| e.describe().starts_with("Small Message"))
            .count()
    };
    assert!(
        messages(&filtered) < messages(&conditioned),
        "filter {} condition {}",
        messages(&filtered),
        messages(&conditioned)
    );
    assert!(difference(&filtered, &conditioned).is_some());
    // So the optimisation must not turn one into the other.
    untouched(&by_condition, "event-filter");
}

#[test]
fn move_player_to_team_changes_team_and_slot() {
    let text = program(&[each_player(
        "t2",
        "Team 2",
        "Slot 2",
        &[],
        &["Small Message(All Players(All Teams), Custom String(\"{0}\", Team Of(Event Player)))"],
    )]);
    let o = run_scripted(&text, 4);
    // Nobody is in slot 2 of team 2 until the driver moves player 1 there.
    let ticks: Vec<u32> = o
        .effects
        .iter()
        .filter(|e| e.describe().starts_with("Small Message"))
        .map(|e| e.tick)
        .collect();
    assert!(
        ticks.first().is_some_and(|t| (90..100).contains(t)),
        "{ticks:?}"
    );
}

#[test]
fn a_state_action_repeated_at_once_is_recorded_once() {
    let scale = "Start Scaling Player(Event Player, 1.5, True)";
    let n = |actions: &[&str]| {
        let text = format!("{VARS}{}", global("g", actions));
        let cfg = scripted(1);
        simulate(&parse(&text), &cfg)
            .effects
            .iter()
            .filter(|e| e.describe().starts_with("Start Scaling"))
            .count()
    };
    assert_eq!(n(&[scale, scale]), 1);
    assert_eq!(n(&[scale, "Global.g = 2", scale]), 1);
    // Later, or after something else acts on the game, it counts again.
    assert_eq!(n(&[scale, "Wait(0.016, Ignore Condition)", scale]), 2);
    assert_eq!(
        n(&[scale, "Small Message(All Players(All Teams), 1)", scale]),
        2
    );
    assert_eq!(
        n(&[scale, "Start Scaling Player(Event Player, 2, True)", scale]),
        3
    );
    // A message is not a state: each one shows.
    let msg = "Small Message(All Players(All Teams), 1)";
    let text = format!("{VARS}{}", global("g", &[msg, msg]));
    assert_eq!(run_scripted(&text, 1).effects.len(), 2);
}

#[test]
fn creations_are_compared_on_what_their_reevaluation_can_change() {
    let hud = |visible: &str, header: &str, option: &str| {
        format!(
            "{VARS}{}",
            global(
                "h",
                &[&format!(
                    "Create HUD Text({visible}, {header}, Null, Null, Left, 0, Color(White), Color(White), Color(White), {option}, Default Visibility)"
                )]
            )
        )
    };
    let all = "All Players(All Teams)";
    let fixed = "Custom String(\"x\")";
    let changing = "Custom String(\"{0}\", Global.g)";
    let same = |a: &str, b: &str| difference(&run_scripted(a, 2), &run_scripted(b, 2)).is_none();
    // A constant header: re-evaluating the string changes nothing.
    assert!(same(
        &hud(all, fixed, "Visible To and String"),
        &hud(all, fixed, "Visible To")
    ));
    // Players join: Visible To of all players can change.
    assert!(!same(
        &hud(all, fixed, "Visible To and String"),
        &hud(all, fixed, "String")
    ));
    assert!(!same(
        &hud(all, changing, "Visible To and String"),
        &hud(all, changing, "Visible To")
    ));
    assert!(same(
        &hud("Null", fixed, "Visible To and String"),
        &hud("Null", fixed, "None")
    ));
    // Adding a constant part changes nothing either.
    assert!(same(
        &hud(all, fixed, "Visible To"),
        &hud(all, fixed, "Visible To String and Color")
    ));
}

// ---------------------------------------------------------------------
// O3 event-filter.

#[test]
fn event_filter_moves_hero_team_and_slot_conditions() {
    let src = program(&[
        each_player(
            "hero",
            "All",
            "All",
            &["Hero Of(Event Player) == Hero(Ana)"],
            COUNT,
        ),
        each_player(
            "hero reversed",
            "All",
            "All",
            &["Global.g >= 0", "Hero(Mercy) == Hero Of(Event Player)"],
            COUNT,
        ),
        each_player(
            "team",
            "All",
            "All",
            &["Team Of(Event Player) == Team 2"],
            COUNT,
        ),
        each_player(
            "team and slot",
            "All",
            "All",
            &[
                "Slot Of(Event Player) == 1",
                "Global.g < 3",
                "Team Of(Event Player) == Team 1",
            ],
            COUNT,
        ),
        each_player(
            "hero and slot",
            "All",
            "All",
            &[
                "Slot Of(Event Player) == 0",
                "Hero Of(Event Player) == Hero(Mercy)",
            ],
            COUNT,
        ),
    ]);
    let out = rewritten(&src, "event-filter");
    let ev = |n| event_of(&out, n);
    assert!(ev("hero").contains("All;\n\t\tAna;"), "{}", ev("hero"));
    assert!(!ev("hero").contains("Hero Of"), "{}", ev("hero"));
    assert!(
        ev("hero reversed").contains("Mercy;"),
        "{}",
        ev("hero reversed")
    );
    assert!(ev("team").contains("Team 2;\n\t\tAll;"), "{}", ev("team"));
    assert!(
        ev("team and slot").contains("Team 1;\n\t\tSlot 1;"),
        "{}",
        ev("team and slot")
    );
    assert!(
        ev("team and slot").contains("Global.g < 3"),
        "{}",
        ev("team and slot")
    );
    // One player filter: the hero goes there, the slot stays a condition.
    assert!(
        ev("hero and slot").contains("Mercy;"),
        "{}",
        ev("hero and slot")
    );
    assert!(
        ev("hero and slot").contains("Slot Of(Event Player) == 0"),
        "{}",
        ev("hero and slot")
    );
}

#[test]
fn event_filter_leaves_near_misses() {
    let sub = "rule(\"sub\")\n{\n\tevent\n\t{\n\t\tSubroutine;\n\t\tslow;\n\t}\n\n\tactions\n\t{\n\t\tWait(0.25, Ignore Condition);\n\t\tSmall Message(Event Player, 7);\n\t}\n}\n";
    let mut waits: Vec<&str> = COUNT.to_vec();
    waits.push("Wait(0.5, Ignore Condition)");
    waits.push("Small Message(Event Player, Custom String(\"late\"))");
    let mover = "rule(\"mover\")
{
	event
	{
		Subroutine;
		mover;
	}

	actions
	{
		Move Player To Team(Event Player, Team 1, -1);
	}
}
";
    let src = format!(
        "{}{sub}{mover}",
        program(&[
            // Can be running when the hero changes.
            each_player(
                "wait",
                "All",
                "All",
                &["Hero Of(Event Player) == Hero(Ana)"],
                &waits
            ),
            each_player(
                "calls a wait",
                "All",
                "All",
                &["Hero Of(Event Player) == Hero(Ana)"],
                &["Call Subroutine(slow)", COUNT[1]]
            ),
            // Reads its own conditions.
            each_player(
                "abort",
                "All",
                "All",
                &["Team Of(Event Player) == Team 1"],
                &["Abort If Condition Is False", COUNT[0], COUNT[1]],
            ),
            // Its filters are taken.
            each_player(
                "filtered",
                "Team 1",
                "All",
                &["Hero Of(Event Player) == Hero(Ana)"],
                COUNT
            ),
            // Two of a kind.
            each_player(
                "two heroes",
                "All",
                "All",
                &[
                    "Hero Of(Event Player) == Hero(Ana)",
                    "Hero Of(Event Player) != Hero(Mercy)",
                    "Hero Of(Event Player) == Hero(Mercy)"
                ],
                COUNT,
            ),
            // Not the event player, not equality, not a constant.
            each_player(
                "other player",
                "All",
                "All",
                &["Hero Of(Host Player) == Hero(Ana)"],
                COUNT
            ),
            each_player(
                "not equal",
                "All",
                "All",
                &["Team Of(Event Player) != Team 1"],
                COUNT
            ),
            each_player(
                "all teams",
                "All",
                "All",
                &["Team Of(Event Player) == All Teams"],
                COUNT
            ),
            each_player(
                "slot 12",
                "All",
                "All",
                &["Slot Of(Event Player) == 12"],
                COUNT
            ),
            each_player(
                "slot var",
                "All",
                "All",
                &["Slot Of(Event Player) == Global.h"],
                COUNT
            ),
            // A random value before it.
            each_player(
                "random",
                "All",
                "All",
                &[
                    "Random Integer(0, 3) != 2",
                    "Hero Of(Event Player) == Hero(Ana)"
                ],
                COUNT,
            ),
            // Changes its own player's hero, team or slot: with a filter
            // the game may end the instance before the rest runs (A22).
            each_player(
                "forces a hero",
                "All",
                "All",
                &["Hero Of(Event Player) == Hero(Ana)"],
                &[
                    "Start Forcing Player To Be Hero(Event Player, Hero(Mercy))",
                    COUNT[0],
                    COUNT[1]
                ],
            ),
            each_player(
                "allowed heroes",
                "All",
                "All",
                &["Hero Of(Event Player) == Hero(Ana)"],
                &[
                    "Set Player Allowed Heroes(Event Player, Hero(Mercy))",
                    COUNT[0],
                    COUNT[1]
                ],
            ),
            each_player(
                "moves team",
                "All",
                "All",
                &["Team Of(Event Player) == Team 1"],
                &["Move Player To Team(Event Player, Team 2, -1)", COUNT[0]],
            ),
            each_player(
                "calls a move",
                "All",
                "All",
                &["Team Of(Event Player) == Team 2"],
                &["Call Subroutine(mover)", COUNT[0]],
            ),
            // Another event.
            each(
                "died",
                "Player Died",
                "All",
                "All",
                &["Hero Of(Event Player) == Hero(Ana)"],
                COUNT
            ),
        ])
    );
    untouched(&src, "event-filter");
}

// ---------------------------------------------------------------------
// O4 global-rules: a documented no-op.

#[test]
fn global_rules_changes_nothing() {
    let src = program(&[
        each_player(
            "idempotent",
            "All",
            "All",
            &["Global.g >= 1"],
            &["Global.h = 10"],
        ),
        each_player(
            "counter",
            "All",
            "All",
            &["Global.g >= 1"],
            &[
                "Global.h += 1",
                "Small Message(All Players(All Teams), Global.h)",
            ],
        ),
    ]);
    untouched(&src, "global-rules");
}

// ---------------------------------------------------------------------
// O7 no-churn.

#[test]
fn no_churn_drops_an_immediate_repeat() {
    let scale = "Start Scaling Player(Event Player, 1.5, True)";
    let room = "Start Forcing Spawn Room(Team 1, 2)";
    let throttle = "Start Forcing Throttle(Event Player, 0, 1, 0, 1, 0, Global.g)";
    let src = program(&[
        each_player(
            "scale",
            "All",
            "All",
            &[],
            &[scale, scale, COUNT[0], COUNT[1]],
        ),
        each_player(
            "room",
            "All",
            "All",
            &["Global.g >= 1"],
            &[room, "Event Player.pw = 3", room, room, COUNT[1]],
        ),
        each_player(
            "throttle",
            "All",
            "All",
            &["Global.g >= 1"],
            &[throttle, "Global.h += 1", throttle, COUNT[1]],
        ),
        each_player(
            "nested",
            "All",
            "All",
            &["Global.g >= 1"],
            &[
                "If(Event Player.pv > 0)",
                "Start Facing(Event Player, Up, Event Player.pv * 2, To World, Direction and Turn Rate)",
                "Start Facing(Event Player, Up, Event Player.pv * 2, To World, Direction and Turn Rate)",
                "End",
                "Small Message(All Players(All Teams), Global.g)",
            ],
        ),
    ]);
    let out = rewritten(&src, "no-churn");
    assert_eq!(out.matches("Start Scaling Player(").count(), 1, "{out}");
    assert_eq!(out.matches("Start Forcing Spawn Room(").count(), 1, "{out}");
    assert_eq!(out.matches("Start Forcing Throttle(").count(), 1, "{out}");
    assert_eq!(out.matches("Start Facing(").count(), 1, "{out}");
}

/// Two actions the promotion audit of 2026-12-01 found the game does not
/// treat as idempotent within one tick: `Start Accelerating` issued twice
/// stacks (the host rose 3.85 m instead of 1.33 m in 0.5 s, and one `Stop
/// Accelerating` left it rising, four trials alike), and `Set Status`
/// twice with a long duration then one `Clear Status` left a different
/// set of statuses than once in one of two sittings. `no-churn` keeps both
/// repeats.
#[test]
fn no_churn_keeps_actions_the_game_stacks() {
    let accelerate =
        "Start Accelerating(Event Player, Up, 10, 20, To World, Direction Rate and Max Speed)";
    let status = "Set Status(Event Player, Null, Burning, 9999)";
    let src = program(&[
        each_player(
            "accelerate",
            "All",
            "All",
            &[],
            &[accelerate, accelerate, COUNT[1]],
        ),
        each_player(
            "status",
            "All",
            "All",
            &["Global.g >= 1"],
            &[status, status, COUNT[1]],
        ),
    ]);
    untouched(&src, "no-churn");
}

#[test]
fn no_churn_leaves_near_misses() {
    let scale = "Start Scaling Player(Event Player, 1.5, True)";
    let src = program(&[
        // Something acts on the game in between.
        each_player(
            "message",
            "All",
            "All",
            &[],
            &[scale, "Small Message(Event Player, 1)", scale],
        ),
        each_player(
            "other scale",
            "All",
            "All",
            &[],
            &[scale, "Start Scaling Player(Event Player, 2, True)", scale],
        ),
        // Time passes.
        each_player(
            "wait",
            "All",
            "All",
            &[],
            &[scale, "Wait(0.25, Ignore Condition)", scale, COUNT[1]],
        ),
        // The arguments change in between.
        each_player(
            "argument",
            "All",
            "All",
            &[],
            &[
                "Start Scaling Player(Event Player, Event Player.pv, True)",
                "Event Player.pv += 1",
                "Start Scaling Player(Event Player, Event Player.pv, True)",
            ],
        ),
        // The arguments read the world or a random value.
        each_player(
            "random",
            "All",
            "All",
            &[],
            &[
                "Set Status(Event Player, Null, Burning, Random Integer(1, 3))",
                "Set Status(Event Player, Null, Burning, Random Integer(1, 3))",
            ],
        ),
        each_player(
            "world",
            "All",
            "All",
            &[],
            &[
                "Start Forcing Player Position(Event Player, Position Of(Event Player), False)",
                "Start Forcing Player Position(Event Player, Position Of(Event Player), False)",
            ],
        ),
        // Another player.
        each_player(
            "players",
            "All",
            "All",
            &[],
            &[
                scale,
                "Start Scaling Player(Players In Slot(0, Team 1), 1.5, True)",
                COUNT[1],
            ],
        ),
        // A counted jump.
        each_player(
            "skip",
            "All",
            "All",
            &[],
            &["Skip If(Global.g > 5, 1)", scale, scale, COUNT[1]],
        ),
        // Not a state.
        each_player(
            "hero",
            "All",
            "All",
            &[],
            &[
                "Start Forcing Player To Be Hero(Event Player, Hero(Ana))",
                "Start Forcing Player To Be Hero(Event Player, Hero(Ana))",
                COUNT[1],
            ],
        ),
    ]);
    untouched(&src, "no-churn");
}

// ---------------------------------------------------------------------
// O8 reevaluation.

#[test]
fn reevaluation_drops_constant_parts() {
    let src = program(&[global(
        "huds",
        &[
            "Create HUD Text(All Players(All Teams), Custom String(\"title\"), Null, Null, Right, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility)",
            "Create HUD Text(Null, Custom String(\"none\"), Null, Null, Right, 1, Color(Red), Color(White), Color(White), Visible To Sort Order String and Color, Default Visibility)",
            "Create Effect(All Players(All Teams), Sphere, Color(Red), Vector(1, 2, 3), 2, Visible To Position Radius and Color)",
            "Create In-World Text(All Players(All Teams), Custom String(\"here\"), Players In Slot(0, Team 1), 1, Clip Against Surfaces, Visible To Position and String, Color(White), Default Visibility)",
            "Create Icon(Null, Vector(0, 0, 0), Arrow: Down, Visible To and Position, Color(White), True)",
            "Create Beam Effect(All Players(All Teams), Good Beam, Vector(0, 0, 0), Vector(1, 1, 1), Color(Blue), Visible To Position and Radius)",
            "Create Progress Bar HUD Text(All Players(All Teams), Global.g, Custom String(\"bar\"), Top, 0, Color(White), Color(White), Visible To Values and Color, Default Visibility)",
            "Small Message(All Players(All Teams), Last Text ID)",
        ],
    )]);
    let out = rewritten(&src, "reevaluation");
    for want in [
        "Color(White), Visible To, Default Visibility)",
        "Color(White), None, Default Visibility)",
        "Vector(1, 2, 3), 2, Visible To)",
        "Clip Against Surfaces, Visible To and Position, Color(White)",
        "Arrow: Down, None, Color(White)",
        "Color(Blue), Visible To)",
        "Color(White), Visible To and Values, Default Visibility)",
    ] {
        assert!(out.contains(want), "missing {want}\n{out}");
    }
}

#[test]
fn reevaluation_keeps_parts_that_can_change() {
    let src = program(&[global(
        "huds",
        &[
            "Create HUD Text(All Players(All Teams), Custom String(\"{0}\", Global.g), Null, Null, Right, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility)",
            "Create HUD Text(Players In Slot(0, Team 1), Custom String(\"{0}\", Event Player), Null, Null, Right, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility)",
            "Create Effect(All Players(All Teams), Sphere, Color(Red), Position Of(Players In Slot(0, Team 1)), Global.g, Visible To Position and Radius)",
            "Create Icon(All Players(All Teams), Players In Slot(1, Team 1), Arrow: Down, Visible To and Position, Color(White), True)",
            "Create HUD Text(Null, Custom String(\"fixed\"), Null, Null, Right, 0, Color(White), Color(White), Color(White), None, Default Visibility)",
            "Small Message(All Players(All Teams), Global.g)",
        ],
    )]);
    untouched(&src, "reevaluation");
}
