//! The readings of the sitting of 2027-01-01 (e35 to e37, each equal in
//! both its runs).

use super::*;
use crate::parse::parse_workshop;

/// `Global.res` after `actions`, run a second after the start, with one
/// player standing at (28, 0, 1).
fn result_of(actions: &str) -> String {
    let text = format!(
        "variables {{ global: 0: res 1: x 2: y 3: who }}
        rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Wait(2, Ignore Condition); Global.who = Value In Array(All Players(All Teams), 0); {actions} }} }}"
    );
    let mut d = overrust_syntax::Diagnostics::new();
    let p = parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{actions}: {:?}", d.list);
    let cfg = Config {
        ticks: 200,
        players: vec![SimPlayer::new(0, 1, 0, [28.0, 0.0, 1.0])],
        death_period: 0,
        scripted: true,
        event_period: 0,
        ..Config::from_start()
    };
    let o = simulate(&p, &cfg);
    (o.globals.iter())
        .find(|(n, _)| n == "res")
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

#[test]
fn a_number_beside_a_position() {
    // e37.ow A1 to A9 (`Distance Between`), B0 to B6 (`Vector Towards`).
    let p34 = "Vector(3, 4, 0)";
    for (row, x, y, distance, towards) in [
        ("A0, B0", "Vector(0, 0, 0)", p34, "5", "(3, 4, 0)"),
        ("A1", "5", "Vector(0, 0, 0)", "5", "-5"),
        ("A2, B3", p34, "0", "0", "0"),
        ("A3, B4", p34, "7", "7", "7"),
        ("A4", "0", "0", "0", "0"),
        ("A5, B5", "5", "7", "2", "2"),
        ("A6", "-5", p34, "5", "5"),
        ("B1", "0", p34, "0", "0"),
        ("B2", "5", p34, "5", "-5"),
        ("A8, B6", "Global.who", "0", "0", "0"),
        ("A9", "0", "Global.who", "0", "0"),
    ] {
        let set = format!("Global.x = {x}; Global.y = {y};");
        let of = |f: &str| result_of(&format!("{set} Global.res = {f}(Global.x, Global.y);"));
        assert_eq!(of("Distance Between"), distance, "{row}");
        assert_eq!(of("Vector Towards"), towards, "{row}");
    }
}

#[test]
fn a_teleport_to_a_number_goes_to_the_origin() {
    // e37.ow C1 to C3.
    for to in ["Vector(0, 0, 0)", "0", "5"] {
        let got = result_of(&format!(
            "Global.x = {to}; Teleport(Global.who, Global.x); Wait(0.1, Ignore Condition); Global.res = Position Of(Global.who);"
        ));
        assert_eq!(got, "(0, 0, 0)", "{to}");
    }
}

/// Three players, whose rule `[p]` notes as one entry each.
fn three() -> Vec<SimPlayer> {
    (0..3)
        .map(|k| SimPlayer::new(k, 1, 0, [f64::from(k), 0.0, 0.0]))
        .collect()
}

/// What the rules noted, `|` where a tick ends. Each rule is one letter of
/// `listing`, a digit notes itself: X starts S after a wait and writes `go`
/// (1 before the start, 2 after), C and Y do so begun by their condition; D
/// writes after a wait what begins C, T what begins Y; 6 and 8 are waits
/// that end in the tick of X, D and T, as does the player rule E's (5); `go`
/// makes 0, 3, 9 and the player rule P (5) true, and 3 makes 4; S is the
/// started rule (7).
fn noted(listing: &str) -> String {
    let global = |cond: &str, actions: &str| {
        let cond = if cond.is_empty() {
            String::new()
        } else {
            format!("conditions {{ {cond} == True; }} ")
        };
        format!("rule(\"g\") {{ event {{ Ongoing - Global; }} {cond}actions {{ {actions} }} }}\n")
    };
    let wait = "Wait(2, Ignore Condition);";
    let turn = "[1] Global.go = True; Start Rule(sub, Restart Rule); [2]";
    let mut text = String::from(
        "variables { global: 0: log 1: go 2: begin 3: chain } subroutines { 0: sub }\n",
    );
    for c in listing.chars() {
        text += &match c {
            'X' => global("", &format!("{wait} {turn}")),
            'D' => global("", &format!("{wait} Global.go = True;")),
            'C' => global("Global.go", turn),
            'T' => global("", &format!("{wait} Global.begin = True;")),
            'Y' => global("Global.begin", turn),
            '6' | '8' => global("", &format!("{wait} [{c}]")),
            '3' => global("Global.go", "[3] Global.chain = True;"),
            '4' => global("Global.chain", "[4]"),
            '0' | '9' => global("Global.go", &format!("[{c}]")),
            'S' => "rule(\"s\") { event { Subroutine; sub; } actions { [7] } }\n".into(),
            'P' => "rule(\"p\") { event { Ongoing - Each Player; All; All; } conditions { Global.go == True; } actions { [5] } }\n".into(),
            'E' => "rule(\"e\") { event { Ongoing - Each Player; All; All; } actions { Wait(0.5, Ignore Condition); Wait Until(Total Time Elapsed >= 2, 99); [5] } }\n".into(),
            _ => unreachable!("{c}"),
        };
    }
    run_noted(text)
}

/// What the rules of `text` noted: `[n]` in a rule notes n.
fn run_noted(mut text: String) -> String {
    for n in 0..10 {
        let note = format!(
            "Modify Global Variable(log, Append To Array, {n} + 10 * Round To Integer(Total Time Elapsed / 0.016, To Nearest));"
        );
        text = text.replace(&format!("[{n}]"), &note);
    }
    let mut d = overrust_syntax::Diagnostics::new();
    let p = parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let cfg = Config {
        ticks: 200,
        players: three(),
        death_period: 0,
        scripted: true,
        event_period: 0,
        ..Config::from_start()
    };
    let o = simulate(&p, &cfg);
    let log = o.globals.iter().find(|(n, _)| n == "log").unwrap();
    let Value::Array(log) = &log.1 else {
        panic!("{:?}", log.1)
    };
    let mut out = String::new();
    let mut last = None;
    // The first entry is the 0 of a variable never set.
    for x in log.iter().skip(1).map(Value::to_num) {
        let tick = (x / 10.0).floor();
        if last.is_some_and(|l| l != tick) {
            out.push('|');
        }
        last = Some(tick);
        out += &(x % 10.0).to_string();
    }
    out
}

#[test]
fn a_player_rule_runs_before_a_global_rule_whose_wait_ends_with_its() {
    // e35.ow, whichever is listed first.
    assert_eq!(noted("6E"), "5556");
    assert_eq!(noted("E6"), "5556");
}

#[test]
fn a_started_rule_runs_at_its_own_place_in_the_list() {
    // e36.ow cases 1 to 5: waits that end and conditions that became true
    // run in one pass with it, and the player rule a tick later.
    for (listing, want) in [
        ("6XS08P", "612708|555"),
        ("6X08SP", "612087|555"),
        ("S6X0P8", "61208|5557"),
        ("D83C0SP", "831207|555"),
        ("PD8S3C0", "83120|5557"),
    ] {
        assert_eq!(noted(listing), want, "{listing}");
    }
}

#[test]
fn a_rule_before_the_writer_runs_a_tick_later() {
    // e38.ow cases 1 to 4.
    for (listing, want) in [
        ("3P9X", "12|55539"),
        ("3P9SX0", "120|555397"),
        ("T3P9SY0", "120|555397"),
        ("43PX", "12|5553|4"),
    ] {
        assert_eq!(noted(listing), want, "{listing}");
    }
}

#[test]
fn a_started_rule_begun_again_costs_no_waiting_one_its_turn() {
    // `sub`, `two` and `three` wait side by side. `two`, going on, starts
    // `sub` again, which stands before it: its turn is in the next tick.
    // `three` and the global rule after it have theirs in this one.
    let sub = |name: &str, actions: &str| {
        format!("rule(\"{name}\") {{ event {{ Subroutine; {name}; }} actions {{ {actions} }} }}\n")
    };
    let text = "variables { global: 0: log 1: go } subroutines { 0: sub 1: two 2: three }
        rule(\"main\") { event { Ongoing - Global; } actions { Wait(1, Ignore Condition);
            Start Rule(three, Do Nothing); Start Rule(two, Do Nothing); Start Rule(sub, Do Nothing); } }\n"
        .to_string()
        + &sub("sub", "[6] Abort If(Global.go); Wait(1, Ignore Condition); [7]")
        + &sub(
            "two",
            "[5] Wait(0.1, Ignore Condition); Global.go = True; Start Rule(sub, Restart Rule); [8]",
        )
        + &sub("three", "[2] Wait(0.1, Ignore Condition); [3]")
        + "rule(\"g\") { event { Ongoing - Global; } conditions { Global.go == True; } actions { [4] } }";
    assert_eq!(run_noted(text), "652|834|6");
}

#[test]
fn a_started_rule_starts_one_listed_before_or_after_it() {
    // `a` starts `b` (after it) and, through `b`, `c` (before both).
    let text = "variables { global: 0: log } subroutines { 0: a 1: b 2: c }
        rule(\"main\") { event { Ongoing - Global; } actions { Wait(1, Ignore Condition); Start Rule(a, Do Nothing); [1] } }
        rule(\"c\") { event { Subroutine; c; } actions { [4] } }
        rule(\"a\") { event { Subroutine; a; } actions { Start Rule(b, Do Nothing); [2] } }
        rule(\"b\") { event { Subroutine; b; } actions { Start Rule(c, Do Nothing); [3] } }";
    assert_eq!(run_noted(text.into()), "123|4");
}

/// The rules of a program for `run_noted`, each `(event and conditions,
/// actions)`, after a global rule that runs `main` after a second.
fn program(main: &str, rules: &[(&str, &str)]) -> String {
    let mut text = format!(
        "variables {{ global: 0: log 1: go 2: n player: 0: k }} subroutines {{ 0: sub 1: two }}
        rule(\"main\") {{ event {{ Ongoing - Global; }} actions {{ Wait(2, Ignore Condition); {main} }} }}\n"
    );
    for (head, actions) in rules {
        text += &format!("rule(\"r\") {{ {head} actions {{ {actions} }} }}\n");
    }
    text
}

const EACH: &str = "event { Ongoing - Each Player; All; All; }";

#[test]
fn two_starts_before_its_turn_run_a_rule_once() {
    // Not read: two rules, or one rule twice, start one subroutine in a tick.
    let sub = ("event { Subroutine; sub; }", "[7]");
    let go = "event { Ongoing - Global; } conditions { Global.go == True; }";
    let main = "Global.go = True; Start Rule(sub, Do Nothing); Start Rule(sub, Do Nothing); [1]";
    let text = program(main, &[(go, "[3] Start Rule(sub, Restart Rule);"), sub]);
    assert_eq!(run_noted(text), "137");
    // One listed between them has had its turn: the second start is the
    // next tick's.
    let text = program(main, &[sub, (go, "[3] Start Rule(sub, Restart Rule);")]);
    assert_eq!(run_noted(text), "173|7");
}

#[test]
fn a_started_rule_that_waits_goes_on_at_its_place() {
    let text = program(
        "Start Rule(sub, Do Nothing); [1] Wait(0.1, Ignore Condition); [2] Wait(0.1, Ignore Condition); [3]",
        &[
            (
                "event { Subroutine; sub; }",
                "[7] Wait(0.1, Ignore Condition); [8] Wait(0.1, Ignore Condition); [9]",
            ),
            (
                "event { Ongoing - Global; }",
                "Wait(2.1, Ignore Condition); [5]",
            ),
        ],
    );
    // The three waits that end together go on as listed: the starter, the
    // started rule, the rule after both (as e36.ow's `7 0 8`).
    assert_eq!(run_noted(text), "17|285|39");
}

#[test]
fn a_rule_a_player_rule_starts_runs_among_the_player_rules() {
    // Not read (`sched.start-rule-player`). Listed after, in the same tick
    // and before the global rules; listed before, a tick later.
    let cond = format!("{EACH} conditions {{ Global.go == True; }}");
    let start = (cond.as_str(), "[5] Start Rule(sub, Do Nothing);");
    let sub = ("event { Subroutine; sub; }", "[7]");
    let global = (
        "event { Ongoing - Global; } conditions { Global.n == 1; }",
        "[4]",
    );
    let main = "Global.go = True; [1] Wait(0.016, Ignore Condition); Global.n = 1;";
    let text = program(main, &[start, sub, global]);
    assert_eq!(run_noted(text), "1|5557774");
    let text = program(main, &[sub, start, global]);
    assert_eq!(run_noted(text), "1|5554|777");
}

#[test]
fn a_bot_a_global_rule_makes_runs_its_rules_in_the_next_tick() {
    // Not read: the simulator's choice. The bot counts at once for the
    // global rules after its maker; its join rule runs in the next tick's
    // pass over the player rules, then a player rule listed after that.
    let bot = "Create Dummy Bot(Hero(Ana), Team 1, -1, Vector(0, 0, 0), Vector(0, 0, 0));";
    let joined = (
        "event { Player Joined Match; All; All; } conditions { Global.go == True; }",
        "[6] Event Player.k = 1;",
    );
    let each = format!("{EACH} conditions {{ Global.go == True; Event Player.k == 1; }}");
    let count = (
        "event { Ongoing - Global; } conditions { Global.go == True; Number Of Players(All Teams) == 4; }",
        "[4]",
    );
    let text = program(
        &format!("Global.go = True; {bot}"),
        &[count, joined, (each.as_str(), "[5]")],
    );
    assert_eq!(run_noted(text), "4|65");
}

#[test]
fn a_run_is_the_same_each_time() {
    for listing in ["S6X0P8E", "4T3P9SY0E6"] {
        assert_eq!(noted(listing), noted(listing), "{listing}");
    }
}
