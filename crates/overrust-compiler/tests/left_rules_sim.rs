//! `left` rules, run in the simulator: what the compiler emits for one
//! works on a player who left, and what it emitted before 24d0f416 (loop
//! counters, locals and temporaries in the Event Player's variables) does
//! not. `left_rules.rs` reads the compiled text; this runs it.
//!
//! The simulator follows the game's readings of 2026-12-13 (P8, P9:
//! `var.leaver`, `var.leaver-for`): in a Player Left Match rule the
//! leaver's variables read 0, writes to them are lost, and a For Player
//! Variable on the leaver runs no turn.

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

/// Loops, locals, temporaries and a subroutine, each with one result.
/// `turns` stops a loop that would not end.
const BODY: &str = "
    for i in 0..scores.len() { for_turns += 1; }
    let mut n = scores.len();
    while n > 0 && turns < 20 { n -= 1; turns += 1; }
    let a = scores[1] + base;
    local = a * a + a;
    twice = add(base);
    ran += 1;";

const RESULTS: [(&str, &str); 5] = [
    ("for_turns", "3"),
    ("turns", "3"),
    ("local", "56"),
    ("twice", "110"),
    ("ran", "1"),
];

/// A bot joins slot 2 and leaves; `BODY` runs in a rule on `event`.
fn source(event: &str) -> String {
    format!(
        "global scores: [Number] = [1, 2, 3];
        global base: Number = 5;
        global for_turns: Number;
        global turns: Number;
        global local: Number;
        global twice: Number;
        global ran: Number;
        #[subroutine] fn add(n: Number) -> Number {{
            let sum = n + base;
            return sum * sum + sum;
        }}
        rule \"body\" on {event}(team: Team2, player: Slot2) {{ {BODY} }}
        rule \"bot\" {{
            wait(1);
            create_dummy_bot(Hero::Ana, Team::Team2, 2, vector(0, 0, 0), vector(0, 0, 1));
            wait(2);
            destroy_dummy_bot(Team::Team2, 2);
        }}"
    )
}

fn compile(event: &str) -> String {
    let (c, _) = compile_str("t.ovr", &source(event), Options::default());
    assert!(!c.diags.has_errors(), "{:?}", c.diags);
    c.output.unwrap()
}

/// What the compiler emits for `BODY` in a player rule that is not a
/// `left` rule, its counters on the Event Player, on `event` instead: for
/// Player Left Match, the code it emitted there before the fix.
fn per_player(event: &str) -> String {
    let out = compile("died");
    assert!(out.contains("For Player Variable(Event Player"), "{out}");
    assert_eq!(out.matches("Player Died;").count(), 1, "{out}");
    out.replace("Player Died;", event)
}

fn results(paste: &str) -> Vec<(&'static str, String)> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(paste, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let o = simulate(
        &p,
        &Config {
            ticks: 400,
            bots: true,
            event_period: 0,
            ..Config::default()
        },
    );
    let value = |name: &str| {
        let v = o.globals.iter().find(|(n, _)| n == name);
        v.unwrap_or_else(|| panic!("no global {name}"))
            .1
            .to_string()
    };
    RESULTS.iter().map(|&(n, _)| (n, value(n))).collect()
}

fn expected() -> Vec<(&'static str, String)> {
    RESULTS.iter().map(|&(n, v)| (n, v.to_string())).collect()
}

#[test]
fn a_left_rule_computes_what_it_says() {
    let out = compile("left");
    assert!(out.contains("Player Left Match;"), "{out}");
    assert_eq!(results(&out), expected(), "{out}");
}

#[test]
fn the_same_rule_with_its_counters_on_the_leaver_does_not() {
    // The control: the same actions in a joined rule are right, so what
    // goes wrong below comes of the player having left.
    assert_eq!(results(&per_player("Player Joined Match;")), expected());
    let old = results(&per_player("Player Left Match;"));
    for ((name, got), (_, right)) in old.iter().zip(RESULTS) {
        if *name == "ran" {
            assert_eq!(got, right, "the rule ran to its end");
        } else {
            assert_ne!(got, right, "{name} should be wrong: {old:?}");
        }
    }
    // As read in game (P9): the For runs no turn, the While does not end
    // by its counter.
    assert_eq!(old[0].1, "0");
}

/// `bots` bots join, then leave in one tick. Each leaver's `left` rule adds
/// its three turns and a local to the totals, with `wait` in the loop body.
fn leavers(bots: u32, wait: &str) -> (Vec<(&'static str, String)>, Vec<&'static str>) {
    let each = |f: &dyn Fn(u32) -> String| (2..2 + bots).map(f).collect::<String>();
    let join = each(&|slot| {
        format!(
            "create_dummy_bot(Hero::Ana, Team::Team2, {slot}, vector({slot}, 0, 0), vector(0, 0, 1));\n"
        )
    });
    let leave = each(&|slot| format!("destroy_dummy_bot(Team::Team2, {slot});\n"));
    let src = format!(
        "global scores: [Number] = [1, 2, 3];
        global turns: Number;
        global total: Number;
        global ran: Number;
        rule \"l\" on left(team: Team2, player: All) {{
            let mut sum = 0;
            for i in 0..scores.len() {{ turns += 1; sum += scores[i]; {wait} }}
            total += sum * sum + sum;
            ran += 1;
        }}
        rule \"bots\" {{ wait(1); {join} wait(2); {leave} }}"
    );
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    assert!(!c.diags.has_errors(), "{:?}", c.diags);
    let codes = c.diags.list.iter().map(|d| d.code).collect();
    let paste = c.output.unwrap();
    assert!(!paste.contains("Event Player."), "{paste}");
    let mut d = Diagnostics::new();
    let p = parse_workshop(&paste, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let o = simulate(
        &p,
        &Config {
            ticks: 600,
            bots: true,
            event_period: 0,
            ..Config::default()
        },
    );
    let value = |name: &str| {
        let v = o.globals.iter().find(|(n, _)| n == name);
        v.unwrap_or_else(|| panic!("no global {name}"))
            .1
            .to_string()
    };
    let shown = ["turns", "total", "ran"].map(|n| (n, value(n))).to_vec();
    (shown, codes)
}

const WAIT: &str = "wait(0.25);";

fn totals(turns: &str, total: &str, ran: &str) -> Vec<(&'static str, String)> {
    vec![
        ("turns", turns.to_string()),
        ("total", total.to_string()),
        ("ran", ran.to_string()),
    ]
}

#[test]
fn two_leavers_in_one_tick_without_a_wait_each_get_their_total() {
    let (shown, codes) = leavers(2, "");
    assert_eq!(shown, totals("6", "84", "2"));
    assert!(!codes.contains(&"W0112"), "{codes:?}");
}

#[test]
fn one_leaver_with_a_wait_in_the_loop_gets_its_total() {
    let (shown, _) = leavers(1, WAIT);
    assert_eq!(shown, totals("3", "42", "1"));
}

/// A known limit, not a wanted result: the two rules share the counter and
/// the local, so across the wait each goes on with the other's. W0112 warns
/// of it and the compiler does not refuse it. Not checked in game. Here they
/// run 4 turns between them, not 3 each. The total is right by luck: the
/// second rule sets the sum back to 0, they add up one pass together, and
/// both then read the whole of it.
#[test]
fn two_leavers_in_one_tick_with_a_wait_share_the_counter() {
    let (shown, codes) = leavers(2, WAIT);
    assert_eq!(shown, totals("4", "84", "2"));
    assert!(codes.contains(&"W0112"), "{codes:?}");
}
