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
