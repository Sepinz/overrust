//! What the source declares `Player` can hold several players, when it comes
//! from an `Any` or a cast. Where the program itself puts several there, an
//! assignment that is right for one player only is warned about (W0116).

use overrust_compiler::{Options, compile_str};

const HEAD: &str = "player k: Number = 0;
player rows: [[Number]];
global n: Number = 0;
global z: Any = 0;
global q: Player = null;
struct S { p: Player, v: Number }
fn f(x: Number) -> Number { n += 1; return n + x; }
fn own(p: Player) -> Number { return p.k * 2 + 1; }
fn add(p: Player) { p.k = p.k + 5; }
#[subroutine]
fn sub(p: Player) { p.k = p.k + 5; }
fn same<T>(x: T) -> T { return x; }
fn roll() -> Number { return random_integer(1, 6); }
";

/// The codes of `body` in a player rule, and the output.
fn compile(items: &str, body: &str) -> (Vec<&'static str>, String) {
    let src = format!("{HEAD}{items}\nrule \"r\" on each_player {{ wait(1.0);\n{body}\n}}\n");
    let c = compile_str("t.ovr", &src, Options::default()).0;
    let codes: Vec<&str> = c.diags.list.iter().map(|d| d.code).collect();
    assert!(
        !codes.iter().any(|c| c.starts_with('E')),
        "{src}{:?}",
        c.diags.list
    );
    let ours = codes.into_iter().filter(|c| *c == "W0116").collect();
    (ours, c.output.unwrap_or_default())
}

fn warned(items: &str, body: &str) -> usize {
    compile(items, body).0.len()
}

#[test]
fn several_players_called_one_are_warned_about() {
    for body in [
        "(all_players() as Player).k = (all_players() as Player).k + 5;",
        "let p = all_players() as Player; p.k = p.k + 5;",
        "let a: Any = all_players(); let p: Player = a; p.k = p.k + 5;",
        "let a: Any = all_players(); add(a);",
        "let a: Any = all_players(); sub(a);",
        "let a: Any = all_players(); let s = S { p: a, v: 1 }; s.p.k = s.p.k + 5;",
        "let xs: [Player] = [event_player(), all_players() as Any]; xs[1].k = xs[1].k + 5;",
        "z = all_players(); q = z; q.k = q.k + 5;",
        "let p = all_players().filter(|o| o.k > 1) as Player; p.rows[1][2] = 4;",
        "let p = all_players() as Player; p.k = own(p);",
        "let p = all_players() as Player; p.k = roll();",
        "let p = same(all_players() as Player); p.k = p.k + 5;",
        // What is read of the group is one player's, for all.
        "let p = all_players() as Player; p.k = p.k * 2 + 1;",
        "let p = all_players() as Player; p.k = p.slot() + 1;",
        "let p = all_players() as Player; p.k += p.slot() + 1;",
        "let p = all_players() as Player; p.k = n - p.k;",
        "(all_players() as Player).k = (all_players() as Player).slot();",
        "let p = players_in_slot(0, Team::AllTeams) as Player; p.k = p.k + 5;",
        "let p = (if n > 1 { all_players() as Any } else { event_player() as Any }) as Player; p.k = p.k + 5;",
    ] {
        assert_eq!(warned("", body), 1, "{body}");
    }
    let items = "fn g() -> Player { return z; }\nrule \"w\" { z = all_players(); }";
    assert_eq!(warned(items, "g().k = g().k + 5;"), 1);
}

#[test]
fn one_player_is_not_warned_about() {
    for body in [
        "let p = all_players()[0] as Player; p.k = p.k + 5; p.rows[1][2] = 4;",
        "let p = all_players().first(); p.k = own(p);",
        "for p in all_players() { p.k = p.k + 5; p.k = own(p); p.rows[1][2] = 4; sub(p); }",
        "let p = players_in_slot(0, Team::Team1) as Player; p.k = p.k + 5;",
        "let p = last_created_entity() as Player; p.k = p.k + 5;",
        "z = event_player(); q = z; q.k = q.k + 5;",
        "let p = z as Player; p.k = p.k + 5;",
        "let xs: [Player] = all_players(); xs[1].k = xs[1].k + 5;",
        "let a = [] as Player; a.k = a.k + 1;",
        "k = k + 5; k = own(event_player());",
        "add(event_player()); sub(attacker());",
    ] {
        assert_eq!(warned("", body), 0, "{body}");
    }
}

/// What does the same to one player and to several needs no warning.
#[test]
fn what_is_right_for_several_too_is_not_warned_about() {
    for body in [
        "let p = all_players() as Player; p.k += 5;",
        "let p = all_players() as Player; p.k = 0;",
        "let p = all_players() as Player; n = p.k;",
        "let p = all_players() as Player; p.k = n * 2;",
        // An argument is drawn once.
        "let p = all_players() as Player; p.k = same(random_integer(1, 6));",
    ] {
        assert_eq!(warned("", body), 0, "{body}");
    }
}

#[test]
fn allow_silences_it_and_the_output_is_the_same() {
    let body = "let p = all_players() as Player; p.k = p.k + 5; p.rows[1][2] = 4;";
    let src = |a: &str| {
        format!("{HEAD}{a}rule \"r\" on each_player {{ wait(1.0); {body} z.rows[1][2] = 4; }}\n")
    };
    let run = |a: &str| {
        let c = compile_str("t.ovr", &src(a), Options::default()).0;
        (
            c.diags.list.iter().filter(|d| d.code == "W0116").count(),
            c.output,
        )
    };
    let (loud, out) = run("");
    assert_eq!(loud, 3);
    let (quiet, same) = run("#[allow(W0116)]\n");
    assert_eq!((quiet, same.is_some()), (0, true));
    assert_eq!(out, same);
}
