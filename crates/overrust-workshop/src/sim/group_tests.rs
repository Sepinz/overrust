//! Variables of several players at once: the rows of
//! `e16-group-set-modify.ow` (2026-12-23, game 2.26.0.1 - 156318.1, run
//! twice; `C:/OverRust-durable/evidence/sitting-e15-e16/NOTES.md`). Each
//! row starts from 100 / 200 / 400 on the host and two bots, and shows the
//! three values after one action. Rows of `e17-raw.ow` (the same day and
//! build; `sitting-e17/NOTES.md`) are named where they are used.
//!
//! The rows read through `All Players` there had bot 2 first. Its order is
//! not what they test, so here the group is written out in that order.

use super::*;
use crate::parse_workshop;
use fidelity::Evidence;
use overrust_syntax::Diagnostics;

const GROUP: &str = "Array(Global.c, Global.b, Global.a)";

/// Runs `actions` from the start values: the outcome, and `n` and
/// element 1 of `ps` of the host, bot 1 and bot 2. The bots are made once
/// the host is there: before that `Host Player` is no player.
fn run(actions: &str) -> (Outcome, String, String) {
    let src = format!(
        r#"variables {{ global: 0: a 1: b 2: c 3: g 4: n 5: ps 6: len player: 0: n 1: ps }}
rule("r") {{ event {{ Ongoing - Global; }} actions {{
    Wait(1, Ignore Condition);
    Create Dummy Bot(Hero(Ana), Team Of(Host Player), 1, Vector(3, 0, 0), Vector(0, 0, 1));
    Create Dummy Bot(Hero(Ana), Team Of(Host Player), 3, Vector(5, 0, 0), Vector(0, 0, 1));
    Wait(2, Ignore Condition);
    Global.a = Host Player;
    Global.b = First Of(Players In Slot(1, Team Of(Host Player)));
    Global.c = First Of(Players In Slot(3, Team Of(Host Player)));
    Set Player Variable(Global.a, n, 100);
    Set Player Variable(Global.b, n, 200);
    Set Player Variable(Global.c, n, 400);
    Set Player Variable(Global.a, ps, Array(1, 100, 3));
    Set Player Variable(Global.b, ps, Array(1, 200, 3));
    Set Player Variable(Global.c, ps, Array(1, 400, 3));
    {actions}
    Global.n = Array(Player Variable(Global.a, n), Player Variable(Global.b, n), Player Variable(Global.c, n));
    Global.ps = Array(Value In Array(Player Variable(Global.a, ps), 1), Value In Array(Player Variable(Global.b, ps), 1), Value In Array(Player Variable(Global.c, ps), 1));
    Global.len = Array(Count Of(Player Variable(Global.a, ps)), Count Of(Player Variable(Global.b, ps)), Count Of(Player Variable(Global.c, ps)));
}} }}"#
    )
    .replace("GROUP", GROUP);
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    let o = simulate(
        &p,
        &Config {
            ticks: 300,
            bots: true,
            event_period: 0,
            ..Config::from_start()
        },
    );
    let (n, ps) = (global(&o, "n"), global(&o, "ps"));
    (o, n, ps)
}

fn global(o: &Outcome, name: &str) -> String {
    let v = o.globals.iter().find(|(n, _)| n == name);
    v.map(|(_, v)| v.to_string()).unwrap_or_default()
}

/// `n` after `actions`.
fn n(actions: &str) -> String {
    run(actions).1
}

fn relies_on(o: &Outcome, id: &str) -> bool {
    o.reliance.items.iter().any(|r| r.id() == id)
}

fn evidence_of(id: &str) -> Evidence {
    let b = fidelity::REGISTRY.iter().find(|b| b.id == id);
    b.unwrap_or_else(|| panic!("no ledger entry {id}")).evidence
}

// G0, G0b, C1: the controls.
#[test]
fn the_controls_hold() {
    let (_, n0, ps0) = run("");
    assert_eq!((&*n0, &*ps0), ("{100, 200, 400}", "{100, 200, 400}"));
    let (o, n1, _) = run("Set Player Variable(GROUP, n, 7);");
    assert_eq!(n1, "{7, 7, 7}");
    assert!(
        !o.reliance
            .items
            .iter()
            .any(|r| r.id().starts_with("group."))
    );
}

// G1, G3, G6m, G7m, G9m.
#[test]
fn a_modify_changes_each_players_own_value() {
    let own = "{105, 205, 405}";
    assert_eq!(n("Modify Player Variable(GROUP, n, Add, 5);"), own);
    assert_eq!(
        n("Modify Player Variable(All Players(All Teams), n, Add, 5);"),
        own
    );
    assert_eq!(
        n("Modify Player Variable(Array(Global.b, Global.c, Global.a), n, Add, 5);"),
        own
    );
    let (_, _, ps) = run("Modify Player Variable At Index(GROUP, ps, 1, Add, 5);");
    assert_eq!(ps, own);
    assert_eq!(
        n("Modify Player Variable(Array(Global.a), n, Add, 5);"),
        "{105, 200, 400}"
    );
    let (o, _, ps) = run("Modify Player Variable(GROUP, ps, Append To Array, 5);");
    assert_eq!(
        (&*ps, &*global(&o, "len")),
        ("{100, 200, 400}", "{4, 4, 4}")
    );
}

// G2, G4, G6, G9s: neither each player's own nor one value for all.
#[test]
fn a_set_that_reads_its_own_variable_is_worked_out_for_each_player() {
    let (o, v, _) = run("Set Player Variable(GROUP, n, Add(Player Variable(GROUP, n), 5));");
    assert_eq!(v, "{410, 410, 405}");
    assert!(relies_on(&o, "group.set-rereads"));
    assert!(!relies_on(&o, "group.set-unread"));
    assert_eq!(evidence_of("group.set-rereads"), Evidence::Derived);

    let (_, _, ps) = run(
        "Set Player Variable At Index(GROUP, ps, 1, Add(Value In Array(Player Variable(GROUP, ps), 1), 5));",
    );
    assert_eq!(ps, "{410, 410, 405}");

    let g6 = "Array(Global.b, Global.c, Global.a)";
    assert_eq!(
        n(&format!(
            "Set Player Variable({g6}, n, Add(Player Variable({g6}, n), 5));"
        )),
        "{210, 205, 210}"
    );

    let (o, _, ps) =
        run("Set Player Variable(GROUP, ps, Append To Array(Player Variable(GROUP, ps), 5));");
    assert_eq!(
        (&*ps, &*global(&o, "len")),
        ("{400, 400, 400}", "{5, 5, 4}")
    );
}

// G2 as it was read, through `All Players`: whoever is first (here given
// 50) gets their own + 5, everyone else that + 5.
#[test]
fn a_set_through_all_players_is_worked_out_the_same_way() {
    let all = "All Players(All Teams)";
    let (o, ..) = run(&format!(
        "Set Player Variable(First Of({all}), n, 50);
         Set Player Variable({all}, n, Add(Player Variable({all}, n), 5));
         Global.g = Mapped Array({all}, Current Array Element.n);"
    ));
    let got = global(&o, "g");
    let mut each = got.trim_matches(['{', '}']).split(", ");
    assert_eq!(each.next(), Some("55"), "{got}");
    let rest: Vec<&str> = each.collect();
    assert!(rest.len() >= 2 && rest.iter().all(|v| *v == "60"), "{got}");
    assert!(relies_on(&o, "group.set-rereads") && !relies_on(&o, "group.set-unread"));
}

/// No loop on a group was read: the variable reads 0, as it did.
#[test]
fn a_for_on_a_group_is_reported_unknown() {
    let (o, ..) = run(
        "For Player Variable(GROUP, n, 0, 3, 1); Global.g += 1; If(Global.g == 5); Break; End; End;",
    );
    assert_eq!(global(&o, "g"), "5");
    assert!(relies_on(&o, "group.for"));
    assert!(!relies_on(&o, "group.read-first"));
    assert_eq!(evidence_of("group.for"), Evidence::Unknown);
}

/// A condition that reads a group's variable is checked again when the
/// first player's changes.
#[test]
fn a_condition_sees_the_first_players_value_change() {
    let mut d = Diagnostics::new();
    let p = parse_workshop(
        r#"variables { global: 0: hits player: 0: n }
rule("w") { event { Ongoing - Global; } actions { Wait(1, Ignore Condition); Set Player Variable(First Of(All Players(All Teams)), n, 7); } }
rule("c") { event { Ongoing - Global; } conditions { Player Variable(All Players(All Teams), n) == 7; } actions { Global.hits += 1; } }"#,
        0,
        &mut d,
    );
    assert!(!d.has_errors(), "{:?}", d.list);
    let o = simulate(
        &p,
        &Config {
            ticks: 200,
            event_period: 0,
            ..Config::from_start()
        },
    );
    assert_eq!(global(&o, "hits"), "1");
}

// G7s, G8s: one player, in an array or alone.
#[test]
fn on_one_player_a_set_and_a_modify_agree() {
    for p in ["Array(Global.a)", "Global.a"] {
        let (o, v, _) = run(&format!(
            "Set Player Variable({p}, n, Add(Player Variable({p}, n), 5));"
        ));
        assert_eq!(v, "{105, 200, 400}");
        assert!(!relies_on(&o, "group.set-rereads"));
    }
}

// G5, and G6 for the order.
#[test]
fn a_groups_variable_reads_as_the_first_players() {
    let (o, ..) = run("Global.g = Player Variable(GROUP, n);");
    assert_eq!(global(&o, "g"), "400");
    assert!(relies_on(&o, "group.read-first"));
    assert_eq!(evidence_of("group.read-first"), Evidence::Measured);
}

/// The defect E16 exposed: `let v = (gs as Any).n + 5; gs.n = v;` gives one
/// value to all; with `v` put into the Set it does not.
#[test]
fn a_value_held_in_a_variable_first_is_one_value_for_all() {
    let held =
        n("Global.g = Add(Player Variable(GROUP, n), 5); Set Player Variable(GROUP, n, Global.g);");
    assert_eq!(held, "{405, 405, 405}");
    let inlined = n("Set Player Variable(GROUP, n, Add(Player Variable(GROUP, n), 5));");
    assert_ne!(held, inlined);
}

/// `e17-raw.ow` D6 and D7 (2026-12-23, run twice): a value that names one
/// player of the group is worked out again for each too. D8: one that reads
/// another variable is the same for all.
#[test]
fn a_set_that_reads_one_players_variable_is_worked_out_for_each_player() {
    let (o, v, _) = run("Set Player Variable(GROUP, n, Add(Player Variable(Global.c, n), 5));");
    assert_eq!(v, "{410, 410, 405}");
    assert!(relies_on(&o, "group.set-rereads"));
    assert!(!relies_on(&o, "group.set-unread"));
    let second = n("Set Player Variable(GROUP, n, Add(Player Variable(Global.b, n), 5));");
    assert_eq!(second, "{210, 205, 205}");
    let (o, v, _) =
        run("Set Player Variable(GROUP, n, Value In Array(Player Variable(Global.a, ps), 0));");
    assert_eq!(v, "{1, 1, 1}");
    assert!(
        !o.reliance
            .items
            .iter()
            .any(|r| r.id().starts_with("group."))
    );
}

/// `e17-raw.ow` D9: each player got a number of their own.
#[test]
fn a_random_value_in_a_set_is_drawn_for_each_player() {
    let three = "Global.g = And(Player Variable(Global.a, n) != Player Variable(Global.b, n), \
                 Player Variable(Global.b, n) != Player Variable(Global.c, n));";
    let (o, ..) = run(&format!(
        "Set Player Variable(GROUP, n, Random Integer(1, 1000000)); {three}"
    ));
    assert_eq!(global(&o, "g"), "True");
    assert!(relies_on(&o, "group.set-random"));
    assert_eq!(evidence_of("group.set-random"), Evidence::Measured);
    // Kept in a variable first, it is one number.
    let (o, ..) = run(&format!(
        "Global.g = Random Integer(1, 1000000); Set Player Variable(GROUP, n, Global.g); {three}"
    ));
    assert_eq!(global(&o, "g"), "False");
    // Of one player there is one draw, and nothing to rest on.
    let (o, ..) = run("Set Player Variable(Global.a, n, Random Integer(1, 1000000));");
    assert!(!relies_on(&o, "group.set-random"));
}

/// `e17-raw.ow` D10: every player got the first one's 400 added.
#[test]
fn a_modifys_operand_does_not_see_its_writes() {
    let (o, v, _) = run("Modify Player Variable(GROUP, n, Add, Player Variable(GROUP, n));");
    assert_eq!(v, "{500, 600, 800}");
    assert!(relies_on(&o, "group.modify-operand"));
    assert!(!relies_on(&o, "group.modify-unread"));
    assert_eq!(evidence_of("group.modify-operand"), Evidence::Measured);
}

/// `e17-raw.ow` D11.
#[test]
fn a_group_that_does_not_begin_with_a_player_reads_0() {
    for (who, want) in [
        ("Empty Array", "0"),
        ("Array(3, Global.a)", "0"),
        ("Array(Global.a)", "100"),
    ] {
        let (o, ..) = run(&format!("Global.g = Player Variable({who}, n);"));
        assert_eq!(global(&o, "g"), want, "{who}");
        assert_eq!(relies_on(&o, "group.read-other"), want == "0", "{who}");
        assert_eq!(relies_on(&o, "group.read-first"), want != "0", "{who}");
    }
    assert_eq!(evidence_of("group.read-other"), Evidence::Measured);
}

/// What neither experiment read is said to be unread: other random values,
/// an index that is worked out again, a Modify's operand that is random or
/// names another player.
#[test]
fn forms_nobody_read_are_reported_unknown() {
    assert_eq!(evidence_of("group.set-unread"), Evidence::Unknown);
    assert_eq!(evidence_of("group.modify-unread"), Evidence::Unknown);
    for a in [
        "Set Player Variable(GROUP, n, Random Real(1, 100));",
        "Set Player Variable(GROUP, n, Random Value In Array(Array(1, 2)));",
        "Set Player Variable At Index(GROUP, ps, Value In Array(Player Variable(GROUP, ps), 0), 7);",
        "Set Player Variable At Index(GROUP, ps, Random Integer(0, 2), 7);",
        "Set Player Variable At Index(GROUP, ps, 1, Random Integer(1, 1000000));",
    ] {
        let (o, ..) = run(a);
        assert!(relies_on(&o, "group.set-unread"), "{a}");
        assert!(!relies_on(&o, "group.set-random"), "{a}");
    }
    for a in [
        "Modify Player Variable(GROUP, n, Add, Random Integer(1, 100));",
        "Modify Player Variable(GROUP, n, Add, Player Variable(Global.b, n));",
        // Not the Add of a whole variable that D10 read.
        "Modify Player Variable(GROUP, n, Subtract, Player Variable(GROUP, n));",
        "Modify Player Variable At Index(GROUP, ps, 1, Add, Value In Array(Player Variable(GROUP, ps), 1));",
        "Modify Player Variable At Index(GROUP, ps, Value In Array(Player Variable(GROUP, ps), 0), Add, 5);",
    ] {
        let (o, ..) = run(a);
        assert!(relies_on(&o, "group.modify-unread"), "{a}");
        assert!(!relies_on(&o, "group.modify-operand"), "{a}");
    }
    let (o, ..) = run("Global.g = Player Variable(Array(Null, Global.a), n);");
    assert_eq!(global(&o, "g"), "0");
    assert!(relies_on(&o, "group.read-unread"));
    assert!(!relies_on(&o, "group.read-other"));
}
