//! `players.rows[i][j] = v` goes through a copy of the row, which is the first
//! player's: refused on several players (E0550), warned about where the target
//! may be several (W0116).

use overrust_compiler::{Options, compile_str};

const VARS: &str = "struct Bag { items: [Number], last: Number }
#[packed]
struct Tight { items: [Number], last: Number }
player rows: [[Number]];
player cube: [[[Number]]];
player xs: [Number];
player bags: [Bag];
player bag: Bag;
player tight: Tight;
global who: Any;
global pair: [Player];
";

fn codes(body: &str) -> Vec<&'static str> {
    let src = format!("{VARS}{body}");
    let c = compile_str("t.ovr", &src, Options::default()).0;
    let of_group = |c: &&str| matches!(*c, "E0550" | "W0116");
    let all: Vec<&str> = c.diags.list.iter().map(|d| d.code).collect();
    let other: Vec<_> = all.iter().filter(|c| c.starts_with('E')).collect();
    assert!(
        other.iter().all(|c| **c == "E0550"),
        "{src}{:?}",
        c.diags.list
    );
    all.into_iter().filter(|c| of_group(c)).collect()
}

#[test]
fn several_players_for_sure_is_an_error() {
    for s in [
        "all_players().rows[0][1] = 5;",
        "all_players().rows[0][1] += 5;",
        "all_players().cube[0][1].push(5);",
        "(all_players()).rows[0][1] = 5;",
        "all_players().filter(|p| is_alive(p)).rows[0][1] = 5;",
        "pair.rows[0][1] = 5;",
        "let g = all_players(); g.rows[0][1] = 5;",
    ] {
        assert_eq!(codes(&format!("rule \"r\" {{ {s} }}")), ["E0550"], "{s}");
    }
}

#[test]
fn what_may_be_several_players_is_a_warning() {
    for s in [
        "who.rows[0][1] = 5;",
        "who.bags[0].items[1] = 5;",
        "who.tight.items[1] = 5;",
        "let g: Any = who; g.rows[0][1] = 5;",
    ] {
        assert_eq!(codes(&format!("rule \"r\" {{ {s} }}")), ["W0116"], "{s}");
    }
}

#[test]
fn one_player_or_one_level_is_neither() {
    for s in [
        "host_player().rows[0][1] = 5;",
        "for p in all_players() { p.rows[0][1] = 5; p.bags[0].items[1] = 5; }",
        "let p: Player = pair[0]; p.rows[0][1] = 5;",
        "pair[0].rows[0][1] = 5;",
        "(who as Player).rows[0][1] = 5;",
        "all_players().xs[1] = 5;",
        "all_players().xs.push(5);",
        "all_players().rows[0].push(5);",
        "who.xs[1] = 5;",
        "who.bag.items[1] = 5;",
    ] {
        assert_eq!(codes(&format!("rule \"r\" {{ {s} }}")), [""; 0], "{s}");
    }
    let own = "rule \"r\" on each_player { rows[0][1] = 5; bags[0].items[1] = 5; }";
    assert_eq!(codes(own), [""; 0]);
}

/// The type of a parameter counts, as elsewhere for groups.
#[test]
fn a_parameter_goes_by_its_type() {
    let call = |ty: &str, arg: &str| {
        codes(&format!(
            "fn f(p: {ty}) {{ p.rows[0][1] = 5; }}\nrule \"r\" {{ f({arg}); }}"
        ))
    };
    assert_eq!(call("Player", "host_player()"), [""; 0]);
    for arg in ["host_player()", "who", "all_players()"] {
        assert_eq!(call("Any", arg), ["W0116"], "{arg}");
    }
}
