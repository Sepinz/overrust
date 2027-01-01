//! The order of rules in a tick, against the reference model in
//! `verify/rule-order`: `cases.txt` holds what the game showed and random
//! programs with the order the model gives. If a case fails, find out why
//! before changing either side (`verify/rule-order/README.md`).

use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, SimPlayer, Value, simulate};
use std::fmt::Write;
use std::path::Path;

/// Three seconds before the first entry, then nine for the program.
const TICKS: u32 = 750;
const TICK: f64 = 0.016;

#[derive(Default)]
struct Case {
    name: String,
    players: u8,
    /// `(kind, variable, name, actions)`, see `model.py`.
    rules: Vec<[String; 4]>,
    /// `(tick, by players, codes)` of each pass that logged.
    want: Vec<(i64, bool, Vec<i64>)>,
}

fn cases() -> Vec<Case> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify/rule-order/cases.txt");
    let text = std::fs::read_to_string(path).unwrap();
    let mut out: Vec<Case> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (word, rest) = line.split_once(' ').unwrap();
        if word == "case" {
            out.push(Case {
                name: rest.into(),
                ..Case::default()
            });
            continue;
        }
        let case = out.last_mut().unwrap();
        match word {
            "players" => case.players = rest.parse().unwrap(),
            "rule" => {
                let (head, actions) = rest.split_once(": ").unwrap();
                let head: Vec<&str> = head.split(' ').collect();
                let [kind, var, name] = head[..] else {
                    panic!("{line}")
                };
                case.rules.push([kind, var, name, actions].map(Into::into));
            }
            "want" => {
                let mut words = rest.split(' ');
                let tick = words.next().unwrap().parse().unwrap();
                let players = words.next() == Some("P");
                let codes = words.map(|c| c.parse().unwrap()).collect();
                case.want.push((tick, players, codes));
            }
            _ => panic!("{line}"),
        }
    }
    out
}

fn action(text: &str) -> String {
    let (op, x) = text.split_once(' ').unwrap();
    match op {
        "log" => format!(
            "Modify Global Variable(log, Append To Array, {x}); Modify Global Variable(at, Append To Array, Total Time Elapsed);"
        ),
        "set" => format!("Set Global Variable(v{x}, 1);"),
        "start" => format!("Start Rule({x}, Do Nothing);"),
        "call" => format!("Call Subroutine({x});"),
        // Half a tick less, so that no rounding of time moves the end.
        "wait" => format!(
            "Wait({:.3}, Ignore Condition);",
            TICK * (x.parse::<f64>().unwrap() - 0.5)
        ),
        _ => panic!("{text}"),
    }
}

fn workshop(case: &Case) -> String {
    let mut text = String::from("variables { global: 0: log 1: at ");
    for v in 0..8 {
        write!(text, "{}: v{v} ", v + 2).unwrap();
    }
    text += "}\n";
    let is_sub = |kind: &str| matches!(kind, "S" | "C");
    let subs = case.rules.iter().filter(|r| is_sub(&r[0]));
    let list: Vec<String> = (subs.enumerate())
        .map(|(i, r)| format!("{i}: {}", r[2]))
        .collect();
    if !list.is_empty() {
        writeln!(text, "subroutines {{ {} }}", list.join(" ")).unwrap();
    }
    for [kind, var, name, actions] in &case.rules {
        let event = match kind.as_str() {
            "G" => "Ongoing - Global;".into(),
            "P" => "Ongoing - Each Player; All; All;".into(),
            _ => format!("Subroutine; {name};"),
        };
        write!(text, "rule(\"{name}\") {{ event {{ {event} }} ").unwrap();
        if var != "-" {
            write!(text, "conditions {{ Global.v{var} == 1; }} ").unwrap();
        }
        text += "actions { ";
        if name == "main" {
            text +=
                "Global.log = Empty Array; Global.at = Empty Array; Wait(3, Ignore Condition); ";
        }
        for a in actions.split("; ") {
            text += &action(a);
        }
        text += " } }\n";
    }
    text
}

/// The tick, from the first entry, and the code of each entry.
fn played(case: &Case) -> Vec<(i64, i64)> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(&workshop(case), 0, &mut d);
    assert!(!d.has_errors(), "{}: {:?}", case.name, d.list);
    let cfg = Config {
        ticks: TICKS,
        players: (0..case.players)
            .map(|k| SimPlayer::new(k, 1 + k % 2, 0, [f64::from(k), 0.0, 0.0]))
            .collect(),
        scripted: true,
        event_period: 0,
        death_period: 0,
        ..Config::default()
    };
    let out = simulate(&p, &cfg);
    let numbers = |name: &str| -> Vec<f64> {
        match out.globals.iter().find(|(n, _)| n == name) {
            Some((_, Value::Array(a))) => a.iter().map(Value::to_num).collect(),
            other => panic!("{}: {name} is {other:?}", case.name),
        }
    };
    let (log, at) = (numbers("log"), numbers("at"));
    assert_eq!(log.len(), at.len(), "{}", case.name);
    (at.iter().zip(&log))
        .map(|(t, c)| (((t - at[0]) / TICK).round() as i64, c.round() as i64))
        .collect()
}

/// Where the run leaves the expected order, if it does. The entries of a
/// pass over the player rules are compared as a set.
fn difference(ran: &[(i64, i64)], want: &[(i64, bool, Vec<i64>)]) -> Option<String> {
    let mut rest = ran;
    for (tick, players, codes) in want {
        let now = &rest[..codes.len().min(rest.len())];
        let mut got: Vec<i64> = now.iter().map(|x| x.1).collect();
        if *players {
            got.sort_unstable();
        }
        if got != *codes || now.iter().any(|x| x.0 != *tick) {
            return Some(format!("tick {tick}: {codes:?} expected, {now:?} ran"));
        }
        rest = &rest[now.len()..];
    }
    (!rest.is_empty()).then(|| format!("ran besides: {rest:?}"))
}

#[test]
fn rules_run_in_the_order_of_the_reference_model() {
    let cases = cases();
    let of = |kind: &str| cases.iter().filter(|c| c.name.starts_with(kind)).count();
    assert_eq!((of("game "), of("read ") + of("inferred ")), (11, 120));
    let wrong: Vec<String> = (cases.iter())
        .filter_map(|c| {
            assert!(!c.want.is_empty(), "{}", c.name);
            difference(&played(c), &c.want).map(|d| format!("{}: {d}", c.name))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} cases:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}
