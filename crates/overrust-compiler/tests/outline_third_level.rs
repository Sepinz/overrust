//! The third level of calls under `--goal size` (outlining and automatic
//! subroutines): only what a sitting read there, and only from the events
//! it read it from.
//!
//! * G9 (2026-12-12): a `Player Took Damage` rule reading `Event Player`,
//!   `Victim`, `Event Damage` and `Last Text ID` three calls down;
//! * G11a to G11c (2026-12-17, game 2.26.0.1, `g11-depth3.ow`): `Event
//!   Player` three calls down from `Ongoing - Each Player` callers;
//! * G11d (same paste): `Last Created Entity` three calls down, made with
//!   `Create Effect`, from an `Ongoing - Global` rule.
//!
//! Evidence: `C:/OverRust-durable/evidence/sitting-2026-12-17/NOTES.md`
//! row 5 and `pastes/g11-depth3.ow`. A sequence at the third level in a
//! subroutine's rule is judged by the rules whose chains of calls reach it
//! (review of phase3/m3-size2 at 3b51e34a, MEDIUM 1 and LOW 4).

mod called_twice;
use called_twice::called_twice;
use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;

fn size() -> Options {
    Options {
        goal: Goal::Size,
        ..Options::default()
    }
}

fn output(src: &str) -> String {
    let (c, _) = compile_str("t.ovr", src, size());
    assert!(
        c.diags.list.iter().all(|d| !d.code.starts_with('E')),
        "{:?}",
        c.diags.list
    );
    c.output.expect("compiles")
}

fn ow_output(src: &str) -> String {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    compile_program(p, size()).output.expect("compiles")
}

/// The rules the pass generated, as text: from `rule("_outline` to the
/// next rule.
fn outlined_rules(out: &str) -> Vec<&str> {
    out.split("rule(\"")
        .skip(1)
        .filter(|r| r.starts_with("_outline"))
        .collect()
}

const TAIL3: &str = " Small Message(All Players(All Teams), Custom String(\"b\"));\n \
    Small Message(All Players(All Teams), Custom String(\"c\"));\n \
    Small Message(All Players(All Teams), Custom String(\"d\"));\n";

/// A Workshop probe of the third level: rules `x` and `y` of `event` call
/// `a`, which calls `b`, then run `seq`; moving `Call Subroutine(a)` and
/// `seq` into a subroutine puts what `seq` reads three calls down.
fn third_level(event: &str, seq: &str) -> String {
    let src = format!(
        "variables {{ global: 0: n 1: h player: 0: m }}\nsubroutines {{ 0: a 1: b }}\n\
         rule(\"a\") {{ event {{ Subroutine; a; }} actions {{\n Call Subroutine(b);\n Global.n += 2;\n}} }}\n\
         rule(\"b\") {{ event {{ Subroutine; b; }} actions {{\n Global.n += 1;\n}} }}\n\
         rule(\"x\") {{ event {{ {event} }} actions {{\n Call Subroutine(a);\n{seq}}} }}\n\
         rule(\"y\") {{ event {{ {event} }} actions {{\n Call Subroutine(a);\n{seq}}} }}\n"
    );
    ow_output(&called_twice(&src))
}

/// Whether `seq` (whose last message is "d") went into a subroutine with
/// the calls of `a` before it.
fn moved_a(out: &str) -> bool {
    outlined_rules(out)
        .iter()
        .any(|r| r.contains("Call Subroutine(a)") && r.contains("Custom String(\"d\")"))
}

const EACH: &str = "Ongoing - Each Player; All; All;";
const TEXT: &str = " Create HUD Text(All Players(All Teams), Custom String(\"t\"), Null, Null, Left, 0, \
    Color(White), Color(White), Color(White), Visible To and String, Default Visibility);\n \
    Global.h = Last Text ID;\n";

#[test]
fn the_third_level_is_g11s_and_no_more() {
    let ep = format!(" Event Player.m += 1;\n{TAIL3}");
    // G11a-c: `Event Player` alone from an each-player rule.
    assert!(moved_a(&third_level(EACH, &ep)));
    // From a global rule: not what G11 read.
    assert!(!moved_a(&third_level("Ongoing - Global;", &ep)));
    // `Event Player` with a `Last ...` value beside it.
    assert!(!moved_a(&third_level(EACH, &format!("{ep}{TEXT}"))));
    // `Last Text ID` alone, outside a rule for damage taken (G9's).
    assert!(!moved_a(&third_level(
        "Ongoing - Global;",
        &format!("{TEXT}{TAIL3}")
    )));
    // G11d: `Last Created Entity` alone, made with `Create Effect`.
    let fx = " Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, Visible To);\n \
              Global.h = Last Created Entity;\n";
    assert!(moved_a(&third_level(
        "Ongoing - Global;",
        &format!("{fx}{TAIL3}")
    )));
    // ... not when the program also makes it with another action.
    let beam = " Create Beam Effect(All Players(All Teams), Good Beam, Vector(0, 0, 0), Vector(1, 1, 1), \
                Color(White), Visible To Position and Radius);\n";
    assert!(!moved_a(&third_level(
        "Ongoing - Global;",
        &format!("{fx}{beam}{TAIL3}")
    )));
}

const DIED: &str = "Player Died; All; All;";
const DAMAGE: &str = "Player Took Damage; All; All;";

#[test]
fn event_player_takes_the_third_level_from_the_events_g11_and_g9_read() {
    let ep = format!(" Event Player.m += 1;\n{TAIL3}");
    assert!(moved_a(&third_level(EACH, &ep)));
    assert!(moved_a(&third_level(DAMAGE, &ep)));
    // No sitting read `Event Player` three calls down from a death.
    assert!(!moved_a(&third_level(DIED, &ep)));
    // G11d's `Last Created Entity` was read from a global rule only.
    let fx = " Create Effect(All Players(All Teams), Sphere, Color(White), Vector(0, 0, 0), 1, Visible To);\n \
              Global.h = Last Created Entity;\n";
    assert!(!moved_a(&third_level(EACH, &format!("{fx}{TAIL3}"))));
}

/// The review's probe (`probes/g11_global_only.ovr`): `c` reads `Event
/// Player` twice over, and every chain to it starts at rule `root`.
fn reached_from(root: &str) -> String {
    format!(
        "global g0: Number = 0;\nglobal g1: Number = 0;\n\
         player pv: Number = 0;\nplayer pw: Number = 0;\n\
         #[subroutine(player)]\nfn c() {{ {SEQ} {SEQ} g1 += 1; }}\n\
         #[subroutine(player)]\nfn a() {{ c(); pv += 3; }}\n\
         #[subroutine(player)]\nfn b() {{ c(); pw += 1; }}\n\
         rule \"root\"{root} {{ g0 += 1; a(); b(); wait(1); loop_if_condition_is_true(); }}\n"
    )
}

const SEQ: &str = "pv += 1; pw = pv * 2; \
                   small_message(event_player(), format!(\"{} {}\", pv, pw));";

const EACH_SRC: &str = " on each_player(team: All, player: All)";

#[test]
fn a_subroutine_a_global_rule_reaches_keeps_event_player_at_two() {
    // From an each-player rule, `c`'s sequence goes three calls down.
    assert!(!outlined_rules(&output(&reached_from(EACH_SRC))).is_empty());
    // From a global rule it stays where it is.
    let out = output(&reached_from(""));
    assert!(outlined_rules(&out).is_empty(), "{out}");
    // Nor when an each-player rule reaches `c` too
    // (`probes/g11_global_depth.ovr`): every chain must start at one.
    let both = format!(
        "{}rule \"player\"{EACH_SRC} {{ {SEQ} {SEQ} a(); wait(1); loop_if_condition_is_true(); }}\n",
        reached_from("")
    );
    let out = output(&both);
    for r in outlined_rules(&out) {
        assert!(!r.contains("Call Subroutine"), "{r}");
    }
    assert!(
        !subroutine_rule(&out, "c").contains("Call Subroutine(_outline"),
        "{out}"
    );
}

/// The text of the rule of subroutine `name`.
fn subroutine_rule<'a>(out: &'a str, name: &str) -> &'a str {
    out.split("rule(\"")
        .skip(1)
        .find(|r| r.contains(&format!("Subroutine;\n\t\t{name};")))
        .unwrap_or_else(|| panic!("no rule for {name}: {out}"))
}

/// Rules for damage taken call `s1`, which calls `s2`, whose body holds
/// `seq` twice: moving it out of `s2` puts it three calls down, in a
/// subroutine's rule.
fn in_a_subroutine(seq: &str) -> String {
    let src = format!(
        "variables {{ global: 0: n player: 0: m }}\nsubroutines {{ 0: s1 1: s2 }}\n\
         rule(\"s1\") {{ event {{ Subroutine; s1; }} actions {{\n Call Subroutine(s2);\n Global.n += 1;\n}} }}\n\
         rule(\"s2\") {{ event {{ Subroutine; s2; }} actions {{\n{seq} Global.n += 2;\n{seq}}} }}\n\
         rule(\"x\") {{ event {{ {DAMAGE} }} actions {{\n Call Subroutine(s1);\n}} }}\n\
         rule(\"y\") {{ event {{ {DAMAGE} }} actions {{\n Call Subroutine(s1);\n}} }}\n"
    );
    ow_output(&called_twice(&src))
}

#[test]
fn event_player_goes_three_calls_down_alone() {
    // From rules for damage taken, `Event Player` alone moves out of the
    // subroutine's rule; with `Victim` beside it, it does not: G9 read
    // those in such a rule, not in a subroutine it reaches.
    let ep = format!(" Event Player.m += 1;\n{TAIL3}");
    assert!(!outlined_rules(&in_a_subroutine(&ep)).is_empty());
    let victim = format!(" Event Player.m += 1;\n Victim.m += 1;\n{TAIL3}");
    let out = in_a_subroutine(&victim);
    for r in outlined_rules(&out) {
        assert!(!r.contains("Victim"), "{r}");
    }
}

/// The review's Start Rule probes (of 9f7bde61, `probes/e_asym_startrule.ovr`
/// and `probes/e_each_startrule.ovr`): an each-player rule runs `each`, a
/// global rule runs `global`; `c` reads `Event Player` twice over and `a`
/// and `b` call it.
fn started(each: &str, global: &str) -> String {
    format!(
        "global g0: Number = 0;\nglobal g1: Number = 0;\n\
         player pv: Number = 0;\nplayer pw: Number = 0;\n\
         #[subroutine(player)]\nfn c() {{ {SEQ} {SEQ} g1 += 1; }}\n\
         #[subroutine(player)]\nfn a() {{ c(); pv += 3; }}\n\
         #[subroutine(player)]\nfn b() {{ c(); pw += 1; }}\n\
         rule \"Re\"{EACH_SRC} {{ {each} wait(1); loop_if_condition_is_true(); }}\n\
         rule \"Rs\" {{ g0 += 1; {global} }}\n"
    )
}

fn c_lifted(src: &str) -> bool {
    subroutine_rule(&output(src), "c").contains("Call Subroutine(_outline")
}

#[test]
fn a_subroutine_any_start_reaches_keeps_event_player_at_two() {
    // Only each-player chains of calls reach `c`: it goes three calls
    // down.
    assert!(c_lifted(&started("a(); a(); b(); b();", "")));
    // A global rule starts `b`, which calls `c` (e_asym_startrule).
    assert!(!c_lifted(&started(
        "a(); a();",
        "start_rule(b, DoNothing);"
    )));
    // A global rule starts `a`, which the each-player rule also calls
    // (e_each_startrule).
    assert!(!c_lifted(&started(
        "a(); a(); b(); b();",
        "start_rule(a, DoNothing);"
    )));
    // An each-player rule starts `a` and `b`: the sitting read the third
    // level through calls only, not through a start, from any event.
    assert!(!c_lifted(&started(
        "start_rule(a, DoNothing); start_rule(b, DoNothing); a(); a();",
        ""
    )));
}
