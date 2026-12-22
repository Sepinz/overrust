//! What `cmp-ord` writes, and every way its operand may be no number.

use super::*;
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;

const VARS: &str = "variables {\n global: 0: x 1: y 2: z 3: r 4: i\n player: 0: p 1: q\n}\n\
    subroutines { 0: s 1: t }\n";
const PLAYER: &str = "Ongoing - Each Player; All; All;";
const GLOBAL: &str = "Ongoing - Global;";

fn rule(event: &str, actions: &str) -> String {
    format!("rule(\"r\") {{ event {{ {event} }} actions {{ {actions} }} }}\n")
}

/// The program after the pass, and what the pass says of it.
fn run_on(rules: &str) -> (String, Report) {
    let mut d = Diagnostics::new();
    let mut p = parse_workshop(&format!("{VARS}{rules}"), 0, &mut d);
    assert!(!d.has_errors(), "{rules}: {:?}", d.list);
    let report = run(&mut p);
    (overrust_workshop::emit(&p, Default::default()), report)
}

/// `rules` with the comparison of `operand` in a player's rule: whether it
/// was written short, and why not.
fn judged(rules: &str, operand: &str) -> Option<Why> {
    let (text, report) = run_on(&format!(
        "{rules}{}",
        rule(PLAYER, &format!("Global.r = {operand} > 0;"))
    ));
    // As it is emitted: the operand may be in parentheses there.
    let line = text
        .lines()
        .rfind(|l| l.trim_start().starts_with("Global.r = "));
    let line = line.unwrap_or_else(|| panic!("{operand}: {text}"));
    let short = line.ends_with(" > Null;");
    assert!(short || line.ends_with(" > 0;"), "{operand}: {line}");
    assert_eq!(short, report.written == 1, "{operand}: {report:?}");
    let why = report.refused.keys().next().copied();
    assert_eq!(short, why.is_none(), "{operand}: {report:?}");
    why
}

#[track_caller]
fn written(rules: &str, operand: &str) {
    assert_eq!(judged(rules, operand), None, "{rules} {operand}");
}

#[track_caller]
fn kept(rules: &str, operand: &str, why: Why) {
    assert_eq!(judged(rules, operand), Some(why), "{rules} {operand}");
}

/// `actions` in a player's rule.
fn by_player(actions: &str) -> String {
    rule(PLAYER, actions)
}

#[test]
fn every_form_read_outside_a_condition_is_written() {
    for (given, want) in [
        ("Global.x > 0", "Global.x > Null"),
        ("Global.x >= 0", "Global.x >= Null"),
        ("Global.x < 0", "Global.x < Null"),
        ("Global.x <= 0", "Global.x <= Null"),
        ("0 > Global.x", "Null > Global.x"),
        ("0 >= Global.x", "Null >= Global.x"),
        ("0 < Global.x", "Null < Global.x"),
        ("0 <= Global.x", "Null <= Global.x"),
        // Never an equality, a 1 (`True` orders below every number), or
        // another number.
        ("Global.x == 0", "Global.x == 0"),
        ("Global.x != 0", "Global.x != 0"),
        ("Global.x < 1", "Global.x < 1"),
        ("Global.x >= 1", "Global.x >= 1"),
        ("Global.x > 0.5", "Global.x > 0.5"),
        ("Global.x > Global.y", "Global.x > Global.y"),
    ] {
        let (text, _) = run_on(&by_player(&format!("Global.r = {given};")));
        assert!(
            text.contains(&format!("Global.r = {want};")),
            "{given}: {text}"
        );
        // The same where an action or a block tests it.
        let (text, _) = run_on(&by_player(&format!(
            "If({given}); Abort If({given}); End; While({given}); Wait(1, Ignore Condition); End;"
        )));
        for head in ["If", "Abort If", "While"] {
            assert!(
                text.contains(&format!("{head}({want});")),
                "{given}: {text}"
            );
        }
    }
}

#[test]
fn a_condition_is_written_only_in_the_form_read() {
    for (given, want, unread) in [
        ("Global.x > 0", "Global.x > Null", 0),
        ("Global.x >= 0", "Global.x >= 0", 1),
        ("Global.x < 0", "Global.x < 0", 1),
        ("Global.x <= 0", "Global.x <= 0", 1),
        ("0 < Global.x", "0 < Global.x", 1),
        (
            "(Global.x > 0 || Global.y > 0) == True",
            "(Global.x > 0) || (Global.y > 0)",
            2,
        ),
        ("Not(Global.x > 0) == True", "!(Global.x > 0)", 1),
    ] {
        let (text, report) = run_on(&format!(
            "rule(\"r\") {{ event {{ {GLOBAL} }} conditions {{ {given}; }} actions {{ Global.r = 2; }} }}"
        ));
        assert!(text.contains(want), "{given}: {text}");
        assert_eq!(report.unread_condition, unread, "{given}");
        assert_eq!(report.written, u32::from(unread == 0), "{given}");
    }
    // The proof is asked for there too.
    let (text, report) = run_on(&format!(
        "rule(\"r\") {{ event {{ {GLOBAL} }} conditions {{ Global.x > 0; }} actions {{ Global.x = True; }} }}"
    ));
    assert!(text.contains("Global.x > 0;"), "{text}");
    assert_eq!(report.refused[&Why::NotNumber], 1);
}

#[test]
fn what_is_a_number_by_what_it_is() {
    for e in [
        "Global.x + 1",
        "(Global.x - Global.y) * 2",
        "Global.x / Global.y",
        "Global.x % 3",
        "Absolute Value(Global.x)",
        "Min(Global.x, 5)",
        "Round To Integer(Global.x, Down)",
        "Sine From Degrees(Global.x)",
        "Random Real(-1, 1)",
        "If-Then-Else(Event Player, Global.x, 3)",
        "Total Time Elapsed",
        "Server Load",
        "Number Of Players(All Teams)",
        "Number Of Living Players(Team 1)",
        "Count Of(All Players(All Teams))",
        "Count Of(Empty Array)",
        "Count Of(Array(1, Global.x))",
        "Count Of(Filtered Array(All Players(Team 1), Is Alive(Current Array Element)))",
        "Index Of Array Value(Array(1, 2), Global.z)",
    ] {
        written("", e);
    }
}

#[test]
fn what_is_no_number_by_what_it_is() {
    for e in [
        "True",
        "False",
        "Null",
        "(Global.x == 1)",
        "Custom String(\"a\")",
        "Vector(1, 2, 3)",
        "Position Of(Event Player)",
        "Event Player",
        "Empty Array",
        "All Players(All Teams)",
        "Is Alive(Event Player)",
    ] {
        kept("", e, Why::NotNumber);
    }
}

#[test]
fn an_operation_is_a_number_only_of_numbers() {
    // A vector plus a vector is a vector, and Min hands a Bool on.
    for e in [
        "Global.y + 1",
        "1 - Global.y",
        "Global.y * 2",
        "2 / Global.y",
        "Global.y % 2",
        "Min(Global.y, 5)",
        "Max(5, Global.y)",
        "Absolute Value(Global.y)",
        "Round To Integer(Global.y, Up)",
        "Random Integer(Global.y, 5)",
        "If-Then-Else(True, Global.y, 1)",
        "If-Then-Else(True, 1, Global.y)",
        "Random Integer(False, True)",
        "Absolute Value(True)",
    ] {
        kept(&by_player("Global.y = Up;"), e, Why::NotNumber);
    }
    // The condition of an If-Then-Else is not what it gives.
    written(&by_player("Global.y = Up;"), "If-Then-Else(Global.y, 1, 2)");
}

#[test]
fn a_value_that_may_be_missing_is_refused() {
    for (e, why) in [
        ("Health(Event Player)", Why::PlayerValue),
        ("Score Of(Event Player)", Why::PlayerValue),
        ("Slot Of(Event Player)", Why::PlayerValue),
        (
            "Horizontal Angle Towards(Event Player, Vector(1, 2, 3))",
            Why::PlayerValue,
        ),
        ("Match Time", Why::OtherNumber),
        ("Payload Progress Percentage", Why::OtherNumber),
        ("X Component Of(Global.y)", Why::OtherNumber),
        ("Distance Between(Global.y, Global.z)", Why::OtherNumber),
        // A team that is not a constant.
        ("Number Of Players(Team Of(Event Player))", Why::OtherNumber),
        ("Global.y[0]", Why::Element),
        ("Array(1, 2)[0]", Why::Element),
        ("First Of(Array(1, 2))", Why::Element),
        ("Last Of(Array(1, 2))", Why::Element),
        ("Random Value In Array(Array(1, 2))", Why::Element),
        ("Evaluate Once(Global.x)", Why::AnyValue),
        // `Count Of` a value that is no array showed 0, as a Null would.
        ("Count Of(Global.y)", Why::MaybeNoArray),
        ("Count Of(Event Player)", Why::MaybeNoArray),
        (
            "Count Of(Filtered Array(Global.y, True))",
            Why::MaybeNoArray,
        ),
        ("Count Of(Append To Array(Global.y, 1))", Why::MaybeNoArray),
        (
            "Count Of(All Players(Team Of(Event Player)))",
            Why::MaybeNoArray,
        ),
        ("Index Of Array Value(Global.y, 1)", Why::MaybeNoArray),
        ("Current Array Index", Why::OtherNumber),
    ] {
        kept("", e, why);
    }
}

#[test]
fn an_element_inside_a_closure_is_refused_and_its_index_is_not() {
    let list = |c: &str| {
        run_on(&by_player(&format!(
            "Global.r = Filtered Array(Global.y, {c});"
        )))
    };
    let (text, _) = list("Current Array Element > 0");
    assert!(text.contains("Current Array Element > 0"), "{text}");
    let (text, _) = list("Current Array Index > 0");
    assert!(text.contains("Current Array Index > Null"), "{text}");
    // In the array itself the index is of no closure.
    let (text, _) = run_on(&by_player(
        "Global.r = Filtered Array(Array(Current Array Index > 0), True);",
    ));
    assert!(text.contains("Current Array Index > 0"), "{text}");
}

#[test]
fn a_variable_holds_what_is_written_to_it() {
    // Unset is the number 0; numbers keep it one.
    written("", "Global.x");
    written(
        &by_player(
            "Global.x = 5; Global.x = Global.y + 1; Global.x += 2; Global.x -= Global.y;
             Modify Global Variable(x, Max, 3); Global.y = Global.x;",
        ),
        "Global.x",
    );
    for (value, why) in [
        ("True", Why::NotNumber),
        ("False", Why::NotNumber),
        ("Null", Why::NotNumber),
        ("Global.z == 1", Why::NotNumber),
        ("Event Player", Why::NotNumber),
        ("Up", Why::NotNumber),
        ("Custom String(\"a\")", Why::NotNumber),
        ("Empty Array", Why::NotNumber),
        ("Global.z[1]", Why::Element),
        ("Health(Event Player)", Why::PlayerValue),
        ("Evaluate Once(1)", Why::AnyValue),
        ("Global.x + True", Why::NotNumber),
    ] {
        kept(&by_player(&format!("Global.x = {value};")), "Global.x", why);
        kept(
            &by_player(&format!("Global.x = 1; Global.x += {value};")),
            "Global.x",
            why,
        );
        kept(
            &by_player(&format!("Event Player.p = {value};")),
            "Event Player.p",
            why,
        );
        // Through a copy, and a copy of the copy.
        kept(
            &by_player(&format!(
                "Global.x = Global.y; Global.y = Event Player.q; Event Player.q = {value};"
            )),
            "Global.x",
            why,
        );
    }
    // The global and the player variable of one slot are two variables.
    let r = by_player("Global.x = True; Event Player.p = 1;");
    kept(&r, "Global.x", Why::NotNumber);
    written(&r, "Event Player.p");
}

#[test]
fn every_kind_of_write_counts() {
    for (w, why) in [
        ("Global.x[0] = 1;", Why::IndexWrite),
        ("Global.x[0] += 1;", Why::IndexWrite),
        (
            "Modify Global Variable(x, Append To Array, 1);",
            Why::ArrayWrite,
        ),
        (
            "Modify Global Variable(x, Remove From Array By Value, 1);",
            Why::ArrayWrite,
        ),
        (
            "Chase Global Variable At Rate(x, Up, 1, Destination and Rate);",
            Why::NotNumber,
        ),
        (
            "Chase Global Variable Over Time(x, Up, 1, Destination and Duration);",
            Why::NotNumber,
        ),
        (
            "Chase Global Variable At Rate(x, 5, Global.y[0], Destination and Rate);",
            Why::Element,
        ),
        // Evaluated again as it goes, when the player may have left.
        (
            "Chase Global Variable At Rate(x, Event Player.p, 1, Destination and Rate);",
            Why::MaybeNoPlayer,
        ),
        ("For Global Variable(x, False, 4, 1); End;", Why::NotNumber),
        ("For Global Variable(x, Up, 4, 1); End;", Why::NotNumber),
        ("For Global Variable(x, 0, 4, Up); End;", Why::NotNumber),
        ("For Global Variable(x, 0, 4, True); End;", Why::ShortStep),
    ] {
        kept(&by_player(w), "Global.x", why);
    }
    for (w, why) in [
        ("Event Player.p[0] = 1;", Why::IndexWrite),
        ("Event Player.p[0] += 1;", Why::IndexWrite),
        (
            "Modify Player Variable(Event Player, p, Append To Array, 1);",
            Why::ArrayWrite,
        ),
        (
            "Chase Player Variable At Rate(Event Player, p, Up, 1, Destination and Rate);",
            Why::NotNumber,
        ),
        (
            "Chase Player Variable Over Time(Event Player, p, Up, 1, Destination and Duration);",
            Why::NotNumber,
        ),
        (
            "For Player Variable(Event Player, p, Up, 4, 1); End;",
            Why::NotNumber,
        ),
        // Of any player.
        (
            "Set Player Variable(All Players(All Teams), p, True);",
            Why::NotNumber,
        ),
        ("Set Player Variable(Host Player, p, True);", Why::NotNumber),
    ] {
        kept(&by_player(w), "Event Player.p", why);
    }
    written(
        &by_player(
            "Chase Global Variable At Rate(x, 5, Global.y, Destination and Rate);
             Stop Chasing Global Variable(x);
             For Global Variable(x, 1, Global.z[0], 2); End;",
        ),
        "Global.x",
    );
}

#[test]
fn a_write_anywhere_in_the_program_counts() {
    let bad = "Global.x = True;";
    for rules in [
        rule(GLOBAL, bad),
        rule("Subroutine; s;", bad),
        rule("Player Died; All; All;", bad),
        by_player(&format!("disabled {bad}")),
        format!("disabled {}", by_player(bad)),
        by_player(&format!("If(Global.i); {bad} End;")),
        by_player(&format!("If(Global.i); Else If(Global.i); {bad} End;")),
        by_player(&format!("If(Global.i); Else; {bad} End;")),
        by_player(&format!("While(Global.i); {bad} End;")),
        by_player(&format!("For Global Variable(i, 0, 3, 1); {bad} End;")),
    ] {
        kept(&rules, "Global.x", Why::NotNumber);
        // After the comparison as well.
        let (text, report) = run_on(&format!("{}{rules}", by_player("Global.r = Global.x > 0;")));
        assert!(text.contains("Global.x > 0;"), "{text}");
        assert_eq!(report.written, 0);
    }
}

/// Whether `Event Player.p > 0` is written short in `actions` of a rule of
/// `event`, beside `rules`.
fn live(rules: &str, event: &str, actions: &str) -> bool {
    let (text, report) = run_on(&format!("{rules}{}", rule(event, actions)));
    assert_eq!(report.refused.is_empty(), report.written == 1, "{text}");
    assert_eq!(
        report.written == 1,
        text.contains("Event Player.p > Null"),
        "{text}"
    );
    report.written == 1
}

#[test]
fn a_player_s_variable_needs_the_player_there() {
    let set = "Global.r = Event Player.p > 0;";
    assert!(live("", PLAYER, set));
    for event in [
        "Player Left Match; All; All;",
        "Player Died; All; All;",
        "Player Joined Match; All; All;",
    ] {
        assert!(!live("", event, set), "{event}");
    }
    // Another player may be anyone, or no one.
    for who in [
        "Host Player",
        "Global.y",
        "Victim",
        "First Of(All Players(All Teams))",
    ] {
        kept("", &format!("{who}.p"), Why::MaybeNoPlayer);
    }
    // Evaluated again later.
    for a in [
        "Create HUD Text(All Players(All Teams), Custom String(\"{0}\", Event Player.p > 0), Null, Null, Left, 5, Color(White), Color(White), Color(White), Visible To and String, Default Visibility);",
        "Wait Until(Event Player.p > 0, 5);",
        "Chase Global Variable At Rate(z, Event Player.p > 0, 1, Destination and Rate);",
    ] {
        assert!(!live("", PLAYER, a), "{a}");
    }
    // A rule can destroy its own player, a bot.
    for a in [
        "Destroy Dummy Bot(All Teams, 3);",
        "Destroy All Dummy Bots;",
    ] {
        assert!(!live(&rule(GLOBAL, a), PLAYER, set), "{a}");
    }
    // A global's value is what it is wherever it is evaluated.
    let (text, _) = run_on(&rule(GLOBAL, "Wait Until(Global.x > 0, 5);"));
    assert!(text.contains("Wait Until(Global.x > Null, 5)"), "{text}");
}

#[test]
fn a_subroutine_has_the_player_of_every_caller() {
    let set = "Global.r = Event Player.p > 0;";
    let sub = "Subroutine; s;";
    let call = "Call Subroutine(s);";
    assert!(live(&by_player(call), sub, set));
    // Through another subroutine.
    let via = format!(
        "{}{}",
        rule("Subroutine; t;", call),
        by_player("Call Subroutine(t);")
    );
    assert!(live(&via, sub, set));
    for (event, a) in [
        (GLOBAL, call),
        ("Player Left Match; All; All;", call),
        // A rule of its own, which outlasts the caller.
        (PLAYER, "Start Rule(s, Restart Rule);"),
        (GLOBAL, "If(Global.i); Call Subroutine(s); End;"),
    ] {
        let rules = format!("{}{}", by_player(call), rule(event, a));
        assert!(!live(&rules, sub, set), "{event} {a}");
    }
    let via = format!(
        "{}{}",
        rule("Subroutine; t;", call),
        rule(GLOBAL, "Call Subroutine(t);")
    );
    assert!(!live(&format!("{}{via}", by_player(call)), sub, set));
}

#[test]
fn a_setting_s_arguments_stay_literals() {
    let (text, _) = run_on(&rule(
        GLOBAL,
        "Global.x = Workshop Setting Integer(Custom String(\"c\"), Custom String(\"n\"), 0, 0, 9, 0); \
         Global.r = Global.x > 0;",
    ));
    assert!(text.contains(", 0, 0, 9, 0)"), "{text}");
    assert!(text.contains("Global.r = Global.x > Null;"), "{text}");
}
