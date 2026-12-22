//! The pool's soundness rules, one refusal per hazard, the sharing it does
//! make, and mutants of the analysis that each test must catch.
//!
//! Globals are `a` (slot 0), `b` (1), `c` (2), `d` (3); player variables
//! `t` (0) and `u` (1). In every refusal, `b` is a temporary of another
//! rule that would share `a`'s slot if `a` were let in: a mutant that lets
//! the hazard through shows as `a` and `b` sharing.

use super::*;
use overrust_syntax::Diagnostics;

const MSG_A: &str = "Small Message(All Players(All Teams), Global.a);";
const MSG_B: &str = "Small Message(All Players(All Teams), Global.b);";
/// A rule whose only variable is the temporary `b`.
const B_RULE: &str = "rule(\"b\") { event { Ongoing - Global; } actions { Global.b = 2; Small Message(All Players(All Teams), Global.b); } }\n";

fn program(rules: &str) -> Program {
    let text = format!(
        "variables {{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: c\n\t\t3: d\n\tplayer:\n\t\t0: t\n\t\t1: u\n}}\n\
         subroutines {{\n\t0: s\n\t1: s2\n}}\n{rules}"
    );
    let mut d = Diagnostics::new();
    let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{text}", d.list);
    p
}

fn global(actions: &str) -> String {
    format!("rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}\n")
}

fn each(name: &str, event: &str, actions: &str) -> String {
    format!("rule(\"{name}\") {{ event {{ {event}; All; All; }} actions {{ {actions} }} }}\n")
}

fn sub(name: &str, actions: &str) -> String {
    format!("rule(\"{name}\") {{ event {{ Subroutine; {name}; }} actions {{ {actions} }} }}\n")
}

fn group_of(r: &Report, s: usize, v: u16) -> Option<u16> {
    r.shared[s]
        .iter()
        .find(|g| g.members.iter().any(|m| m.0 == v))
        .map(|g| g.slot)
}

fn share(r: &Report, s: usize, x: u16, y: u16) -> bool {
    group_of(r, s, x).is_some() && group_of(r, s, x) == group_of(r, s, y)
}

fn sound(rules: &str) -> Report {
    plan(&program(rules), Knobs::default())
}

/// The hazards: each program, the scope and slots that must not share,
/// and the mutant that lets the hazard through.
/// A hazard: its name, the program, the scope, the two slots that must not
/// share, and the mutant that lets them.
type Hazard = (&'static str, String, usize, (u16, u16), &'static str);

fn hazards() -> Vec<Hazard> {
    let hud = "Create HUD Text(All Players(All Teams), Global.a, Null, Null, Top, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility);";
    let effect = "Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), Global.a, Visible To Position and Radius);";
    let player_b = each(
        "u",
        "Ongoing - Each Player",
        "Event Player.u = 2; Small Message(Event Player, Event Player.u);",
    );
    vec![
        (
            "read across a wait",
            global(&format!(
                "Global.a = 1; Wait(0.016, Ignore Condition); {MSG_A}"
            )) + B_RULE,
            G,
            (0, 1),
            "ignore_waits",
        ),
        (
            "read across a wait of 0",
            global(&format!("Global.a = 1; Wait(0, Ignore Condition); {MSG_A}")) + B_RULE,
            G,
            (0, 1),
            "ignore_waits",
        ),
        (
            "read across a loop back-edge",
            global(&format!(
                "Global.a = 1; While(True); {MSG_A} Global.b = 2; {MSG_B} Wait(1, Ignore Condition); End;"
            )),
            G,
            (0, 1),
            "ignore_back_edges",
        ),
        (
            "live across an action that may set off another rule",
            global(&format!(
                "Global.a = 1; Resurrect(All Players(All Teams)); {MSG_A}"
            )) + B_RULE,
            G,
            (0, 1),
            "trust_unread",
        ),
        (
            "in a loop that may not wait",
            global(&format!(
                "While(Global.c < 3); Global.a = 1; {MSG_A} Global.b = 2; {MSG_B} Global.c = Global.c + 1; End;"
            )),
            G,
            (0, 1),
            "trust_loops",
        ),
        (
            "live across Move Player To Team (E04 I11 inconclusive)",
            global(&format!(
                "Global.a = 1; Move Player to Team(All Players(All Teams), Team 2, -1); {MSG_A}"
            )) + B_RULE,
            G,
            (0, 1),
            "trust_unread",
        ),
        (
            "live across Create Beam Effect (not read)",
            global(&format!(
                "Global.a = 1; Create Beam Effect(All Players(All Teams), Grapple Beam, Vector(0, 0, 0), Vector(1, 0, 0), Color(White), None); {MSG_A}"
            )) + B_RULE,
            G,
            (0, 1),
            "trust_unread",
        ),
        (
            "read by a condition",
            global(&format!("Global.a = 1; {MSG_A}"))
                + "rule(\"c\") { event { Ongoing - Global; } conditions { Global.a == 1; } actions { Small Message(All Players(All Teams), 1); } }\n"
                + B_RULE,
            G,
            (0, 1),
            "ignore_reevaluation",
        ),
        (
            "read by Wait Until",
            global("Global.a = 1; Wait Until(Global.a == 2, 5);") + B_RULE,
            G,
            (0, 1),
            "ignore_reevaluation",
        ),
        (
            "read by a re-evaluated HUD",
            global(&format!("Global.a = 1; {hud}")) + B_RULE,
            G,
            (0, 1),
            "ignore_reevaluation",
        ),
        (
            "read by a re-evaluated effect",
            global(&format!("Global.a = 1; {effect}")) + B_RULE,
            G,
            (0, 1),
            "ignore_reevaluation",
        ),
        (
            "read in another rule",
            global("Global.a = 1;") + &global(MSG_A) + B_RULE,
            G,
            (0, 1),
            "ignore_other_rules",
        ),
        (
            "read in a subroutine",
            global("Global.a = 1; Call Subroutine(s);") + &sub("s", MSG_A) + B_RULE,
            G,
            (0, 1),
            "ignore_other_rules",
        ),
        (
            "read before it is written",
            global(&format!("{MSG_A} Global.a = 1;")) + B_RULE,
            G,
            (0, 1),
            "ignore_other_rules",
        ),
        (
            "an Event Player variable two rules use on one player",
            each("w", "Ongoing - Each Player", "Event Player.t = 1;")
                + &each(
                    "r",
                    "Player Died",
                    "Small Message(Event Player, Event Player.t);",
                )
                + &player_b,
            P,
            (0, 1),
            "ignore_other_rules",
        ),
        (
            "a player variable of another player",
            each(
                "r",
                "Player Died",
                "Event Player.t = 1; Small Message(All Players(All Teams), Victim.t);",
            ) + &player_b,
            P,
            (0, 1),
            "event_player_global",
        ),
        (
            "a player variable in a global rule",
            global("Event Player.t = 1; Small Message(All Players(All Teams), Event Player.t);")
                + &player_b,
            P,
            (0, 1),
            "event_player_global",
        ),
        (
            "read by a Start Rule target",
            global("Global.a = 1; Start Rule(s, Do Nothing);") + &sub("s", MSG_A) + B_RULE,
            G,
            (0, 1),
            "ignore_other_rules",
        ),
        (
            "read after a call that writes it",
            global(&format!("Call Subroutine(s); {MSG_A}")) + &sub("s", "Global.a = 5;") + B_RULE,
            G,
            (0, 1),
            "ignore_other_rules",
        ),
        (
            "live across a call",
            global(&format!("Global.a = 1; Call Subroutine(s2); {MSG_A}"))
                + &sub("s2", &format!("Global.b = 2; {MSG_B}")),
            G,
            (0, 1),
            "ignore_other_rules",
        ),
    ]
}

fn mutant(name: &str) -> Knobs {
    let mut k = Knobs::default();
    match name {
        "ignore_waits" => k.ignore_waits = true,
        "ignore_back_edges" => k.ignore_back_edges = true,
        "ignore_reevaluation" => k.ignore_reevaluation = true,
        "ignore_other_rules" => k.ignore_other_rules = true,
        "event_player_global" => k.event_player_global = true,
        "trust_unread" => k.trust_unread = true,
        "trust_loops" => k.trust_loops = true,
        _ => panic!("no mutant {name}"),
    }
    k
}

#[test]
fn every_hazard_is_refused() {
    for (what, rules, s, (x, y), _) in hazards() {
        let r = sound(&rules);
        assert!(!share(&r, s, x, y), "{what}: {r:?}\n{rules}");
    }
}

/// Each mutant must make at least one hazard share, and the hazard named
/// for it must be one.
#[test]
fn every_mutant_is_caught() {
    let names = [
        "ignore_waits",
        "ignore_back_edges",
        "ignore_reevaluation",
        "ignore_other_rules",
        "event_player_global",
        "trust_unread",
        "trust_loops",
    ];
    for name in names {
        let mut caught = Vec::new();
        for (what, rules, s, (x, y), by) in hazards() {
            let r = plan(&program(&rules), mutant(name));
            if share(&r, s, x, y) {
                caught.push(what);
            }
            if by == name {
                assert!(share(&r, s, x, y), "mutant {name} passes `{what}`");
            }
        }
        assert!(!caught.is_empty(), "mutant {name} is not caught");
    }
}

#[test]
fn temporaries_in_different_stretches_share() {
    // One rule, a wait between.
    let r = sound(&global(&format!(
        "Global.a = 1; {MSG_A} Wait(1, Ignore Condition); Global.b = 2; {MSG_B}"
    )));
    assert!(share(&r, G, 0, 1), "{r:?}");
    // Two rules.
    let r = sound(&(global(&format!("Global.a = 1; {MSG_A}")) + B_RULE));
    assert!(share(&r, G, 0, 1), "{r:?}");
    // A subroutine's temporary and its caller's, none live over the call.
    let r = sound(
        &(global(&format!("Global.a = 1; {MSG_A} Call Subroutine(s);"))
            + &sub("s", &format!("Global.b = 2; {MSG_B}"))),
    );
    assert!(share(&r, G, 0, 1), "{r:?}");
    // Player temporaries of two rules on the same player.
    let r = sound(
        &(each(
            "w",
            "Ongoing - Each Player",
            "Event Player.t = 1; Small Message(Event Player, Event Player.t);",
        ) + &each(
            "u",
            "Player Died",
            "Event Player.u = 2; Small Message(Event Player, Event Player.u);",
        )),
    );
    assert!(share(&r, P, 0, 1), "{r:?}");
    // A value written in a loop's pass and read in the same pass.
    let r = sound(&global(&format!(
        "While(True); Global.a = 1; {MSG_A} Global.b = 2; {MSG_B} Wait(1, Ignore Condition); End;"
    )));
    assert!(share(&r, G, 0, 1), "{r:?}");
}

#[test]
fn values_live_together_do_not_share() {
    let r = sound(&global(
        "Global.a = 1; Global.b = 2; Small Message(All Players(All Teams), Global.a + Global.b);",
    ));
    assert_eq!(r.candidates[G], 2);
    assert!(!share(&r, G, 0, 1), "{r:?}");
    // A write that clobbers: `b` is written while `a` is live, even though
    // `b` is never read.
    let r = sound(&global(&format!("Global.a = 1; Global.b = 2; {MSG_A}")));
    assert!(!share(&r, G, 0, 1), "{r:?}");
    // Each branch: `a` is live in the `else` while `b` is written in it.
    let r = sound(&global(&format!(
        "Global.a = 1; If(Global.c == 0); Global.b = 2; {MSG_B} Else; Global.b = 3; {MSG_A} End;"
    )));
    assert!(!share(&r, G, 0, 1), "{r:?}");
}

#[test]
fn other_refusals() {
    // A `left` rule's variables.
    let r = sound(&(each("l", "Player Left Match", &format!("Global.a = 1; {MSG_A}")) + B_RULE));
    assert!(!share(&r, G, 0, 1), "left: {r:?}");
    // A pinned slot.
    let mut p = program(&(global(&format!("Global.a = 1; {MSG_A}")) + B_RULE));
    p.pinned[G].push(0);
    assert!(!share(&plan(&p, Knobs::default()), G, 0, 1), "pinned");
    // `Skip If`: the jumps are not followed.
    let r = sound(&(global(&format!("Global.a = 1; Skip If(Global.c == 1, 1); {MSG_A}")) + B_RULE));
    assert!(!share(&r, G, 0, 1), "skip: {r:?}");
    // A `For` counter.
    let r = sound(
        &(global(
            "For Global Variable(a, 0, 3, 1); Small Message(All Players(All Teams), Global.a); End;",
        ) + B_RULE),
    );
    assert!(!share(&r, G, 0, 1), "for: {r:?}");
    // A variable name passed bare (Chase).
    let r = sound(
        &(global(
            "Global.a = 1; Chase Global Variable Over Time(a, 10, 3, Destination and Duration);",
        ) + B_RULE),
    );
    assert!(!share(&r, G, 0, 1), "chase: {r:?}");
    // A disabled rule.
    let r = sound(
        &(format!(
            "disabled rule(\"x\") {{ event {{ Ongoing - Global; }} actions {{ Global.a = 1; {MSG_A} }} }}\n"
        ) + B_RULE),
    );
    assert!(!share(&r, G, 0, 1), "disabled: {r:?}");
}

#[test]
fn run_rewrites_the_slots_and_drops_the_names() {
    let mut p = program(&(global(&format!("Global.a = 1; {MSG_A}")) + B_RULE));
    let r = run(&mut p);
    assert_eq!(r.merged(G), 1);
    assert_eq!(r.shared[G][0].slot, 0);
    assert_eq!(
        r.shared[G][0].members,
        vec![(0, Some("a".into())), (1, Some("b".into()))]
    );
    assert_eq!(r.shared[G][0].name, "_pool0");
    assert_eq!(p.global_names[0].as_deref(), Some("_pool0"));
    assert_eq!(p.global_names[1], None);
    let (g, _) = overrust_workshop::written::used_slots(&p);
    assert_eq!(g.into_iter().collect::<Vec<_>>(), vec![0]);
    let text = overrust_workshop::emit(&p, Default::default());
    assert!(!text.contains("Global.b"), "{text}");
    assert!(text.contains("Global._pool0 = 2"), "{text}");
    // A name the program already has is not taken.
    let mut p = program(&(global(&format!("Global.a = 1; {MSG_A}")) + B_RULE));
    p.global_names[2] = Some("_pool0".into());
    let r = run(&mut p);
    assert_eq!(r.shared[G][0].name, "_pool1");
}

/// Measured actions are no yield: a `Kill` between the write and the read
/// keeps the pair a temporary.
#[test]
fn measured_actions_are_no_yield() {
    for action in [
        "Kill(All Players(All Teams), Null)",
        "Damage(All Players(All Teams), Host Player, 10)",
        "Heal(All Players(All Teams), Host Player, 10)",
        "Teleport(All Players(All Teams), Vector(0, 0, 0))",
        "Respawn(All Players(All Teams))",
        "Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, None)",
        "Set Status(All Players(All Teams), Null, Hacked, 1)",
    ] {
        let r = sound(&(global(&format!("Global.a = 1; {action}; {MSG_A}")) + B_RULE));
        assert!(share(&r, G, 0, 1), "{action}: {r:?}");
    }
}

#[test]
fn the_allow_lists_name_catalog_actions_and_nothing_else_is_trusted() {
    for name in CONTROL.iter().chain(NO_YIELD.iter().map(|(n, _)| n)) {
        assert!(catalog().action_by_ident(name).is_some(), "{name}");
    }
    // A new action is a yield until it is read: the lists change only
    // with a reading, and this count with them.
    assert_eq!(CONTROL.len() + NO_YIELD.len(), 23 + 15);
    for (_, group) in STUDY_GROUPS {
        for name in *group {
            assert!(catalog().action_by_ident(name).is_some(), "{name}");
            assert!(yields(name), "{name}");
        }
    }
    for unread in [
        "resurrect",
        "move_player_to_team",
        "create_beam_effect",
        "apply_impulse",
        "set_player_score",
        "start_damage_over_time",
        "destroy_all_dummy_bots",
        "wait",
        "call_subroutine",
        "some_action_added_later",
        "create_in_world_text",
        "destroy_hud_text",
    ] {
        assert!(yields(unread), "{unread}");
    }
}

/// The policy that leaves the source's variables alone.
#[test]
fn temps_only_leaves_declared_variables() {
    let mut p = program(&(global(&format!("Global.a = 1; {MSG_A}")) + B_RULE));
    p.declared[G] = vec![0];
    let k = Knobs {
        temps_only: true,
        ..Knobs::default()
    };
    assert!(!share(&plan(&p, k), G, 0, 1));
    assert!(share(&plan(&p, Knobs::default()), G, 0, 1));
    let r = run_studied(&mut p);
    let st = r.study.expect("studied");
    assert_eq!(st.temps_only, [0, 0]);
    assert_eq!(st.trusting_unread, [1, 0]);
    assert_eq!(st.trusting_loops, [1, 0]);
    assert_eq!(st.trusting_group, vec![[1, 0]; STUDY_GROUPS.len()]);
}
