//! A group of players that reaches a write under a name that looks like
//! one player: through a declared `Player`, a field, an element, a copy, a
//! result, a loop. The value kept in a local must be the same for all of
//! them, whatever the goal (`src/groups.rs`; the game was read on
//! 2026-12-23, `e16-group-set-modify.ow`).
//!
//! Written by the qualification of that proof, most of them before its code
//! was read. Each way a variable can come to hold a group has a case; all
//! but two (the loop over `0..2` and `pick(1).n = v`) go wrong in rc.7.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};

const HEAD: &str = "player n: Number = 0;
player ps: [Number] = [];
global gs: [Player] = [];
global one: Player = null;
global seen: [Number] = [];
global q: Player = null;
global q2: Player = null;
global arr: [Player] = [];
global nest: [Any] = [];
global flag: Number = 1;
player mate: Player = null;
struct Pair { who: Player, k: Number }
global pr: Pair = Pair { who: null, k: 0 };
fn put(p: Player, amount: Number) { p.n = amount; }
fn pick(k: Number) -> Player { if k > 0 { return gs as Any; } return one; }
fn same(p: Player) -> Player { return p; }
fn outer(p: Player, amount: Number) { put(p, amount + 1); }
#[subroutine] fn put_sub(p: Player, amount: Number) { let w = one.n + amount; p.n = w; }
";

/// Declarations of its own, and what the rule does.
const CASES: &[(&str, &str)] = &[
    ("", "q = gs as Any; let v = one.n + 5; q.n = v;"),
    (
        "",
        "q = one; let v = one.n + 5; q.n = v; q = gs as Any; let w = one.n + 6; q.n = w;",
    ),
    (
        "",
        "q = one; if flag > 0 { q = gs as Any; } let v = one.n + 5; q.n = v;",
    ),
    ("", "q = gs as Any; q2 = q; let v = one.n + 5; q2.n = v;"),
    (
        "",
        "q2 = q; q = gs as Any; q2 = q; let v = one.n + 5; q2.n = v;",
    ),
    (
        "",
        "for i in 0..2 { let v = one.n + 5; if i > 0 { q.n = v; } q = gs as Any; }",
    ),
    ("", "let p: Player = gs as Any; let v = one.n + 5; p.n = v;"),
    ("", "put(gs as Any, one.n + 5);"),
    ("", "outer(gs as Any, one.n + 5);"),
    ("", "put(one, 7); put(gs as Any, one.n + 5);"),
    ("", "put_sub(gs as Any, 5); put_sub(gs as Any, 6);"),
    ("", "let v = one.n + 5; pick(1).n = v;"),
    ("", "let v = one.n + 5; same(gs as Any).n = v;"),
    (
        "",
        "let v = one.n + 5; (if flag > 0 { gs as Any } else { one } as Player).n = v;",
    ),
    (
        "",
        "one.mate = gs as Any; let v = one.n + 5; one.mate.n = v;",
    ),
    (
        "",
        "gs.mate = gs as Any; let v = one.n + 5; one.mate.n = v;",
    ),
    (
        "",
        "pr = Pair { who: gs as Any, k: 1 }; let v = one.n + 5; pr.who.n = v;",
    ),
    ("", "pr.who = gs as Any; let v = one.n + 5; pr.who.n = v;"),
    (
        "",
        "arr = [one, one]; arr[1] = gs as Any; let v = one.n + 5; arr[1].n = v;",
    ),
    (
        "",
        "arr = [gs as Any, one]; let v = one.n + 5; arr[0].n = v;",
    ),
    (
        "",
        "nest = [gs, gs]; let v = one.n + 5; (nest[1] as Player).n = v;",
    ),
    (
        "",
        "arr = [gs as Any, one]; let v = one.n + 5; (arr.first() as Player).n = v;",
    ),
    (
        "",
        "nest = [1, 2].map(|k| gs); let v = one.n + 5; (nest[0] as Player).n = v;",
    ),
    (
        "",
        "nest = [gs, gs]; for g in nest { let v = one.n + 5; (g as Player).n = v; }",
    ),
    (
        "",
        "nest = [gs, gs]; let v = one.n + 5; (random_value_in_array(nest) as Player).n = v;",
    ),
    (
        "",
        "let p = players_in_slot(0); let v = one.n + 5; p.n = v;",
    ),
    ("", "q = [] as Any; let v = one.n + 5; q.n = v;"),
    ("", "q = gs as Any; let v = one.ps[1] + 5; q.ps[1] = v;"),
    ("", "q = gs as Any; let v = one.n; q.n += v;"),
    (
        "",
        "q = gs as Any; let v = gs.filter(|p| p.n >= 200).len() * 100; q.n = v;",
    ),
    (
        "",
        "nest = [gs, gs]; let v = one.n + 5; (nest.filter(|e| 1 > 0)[0] as Player).n = v;",
    ),
    (
        "",
        "nest = [1].map(|k| [gs, gs].map(|e| e)[0]); let v = one.n + 5; (nest[0] as Player).n = v;",
    ),
    (
        "",
        "nest = []; nest.push([gs, gs] as Any); let v = one.n + 5; (nest[0] as Player).n = v;",
    ),
    (
        "global prs: [Pair] = [];",
        "prs = [Pair { who: gs as Any, k: 1 }]; let v = one.n + 5; prs[0].who.n = v;",
    ),
    (
        "player list: [Any] = [];",
        "one.list = [gs, gs]; let v = one.n + 5; (one.list[1] as Player).n = v;",
    ),
    (
        "",
        "let i = 0; q = one; while i < 2 { let v = one.n + 5; q.n = v; q = gs as Any; i += 1; }",
    ),
    (
        "#[subroutine] fn widen() { q = gs as Any; }",
        "q = one; widen(); let v = one.n + 5; q.n = v;",
    ),
    (
        "",
        "arr = [one]; q = arr[0]; arr[0] = gs as Any; q = arr[0]; let v = one.n + 5; q.n = v;",
    ),
    (
        "",
        "nest = []; nest[0].push(gs as Any); let v = one.n + 5; (nest[0] as Player).n = v;",
    ),
    (
        "",
        "q = if flag > 1 { one } else { gs as Any }; let v = one.n + 5; q.n = v;",
    ),
    (
        "",
        "nest = append_to_array([], [gs, gs]); let v = one.n + 5; (nest[0] as Player).n = v;",
    ),
    (
        "",
        "nest = [gs, gs]; q = [one].map(|p| nest.map(|e| e)[0])[0] as Any; let v = one.n + 5; q.n = v;",
    ),
    (
        "",
        "nest = []; nest[0].push(gs[0]); nest[0].push(gs[1]); nest[0].push(gs[2]); nest[0].push(gs[3]); let v = one.n + 5; (nest[0] as Player).n = v;",
    ),
    (
        "",
        "nest = [gs, gs]; q = [one, gs[2]].map(|p| if p == gs[3] { one } else { nest.map(|e| if flag > 0 { e } else { 0 })[0] })[0] as Any; let v = one.n + 5; q.n = v;",
    ),
    (
        "",
        "q = evaluate_once(gs) as Any; let v = one.n + 5; q.n = v;",
    ),
];

fn compiled(decls: &str, body: &str, opts: Options) -> String {
    let src = format!(
        "{HEAD}{decls}\nrule \"r\" {{
    wait(1);
    gs = all_players();
    for i in 0..gs.len() {{ gs[i].n = (i + 1) * 100; gs[i].ps = [1, (i + 1) * 100, 3]; }}
    one = gs[0];
    wait(1);
    {body}
    wait(1);
    seen = gs.map(|p| p.n * 1000 + p.ps[1]);\n}}\n"
    );
    let c = compile_str("t.ovr", &src, opts).0;
    c.output.unwrap_or_else(|| panic!("{body}: {:?}", c.diags))
}

/// How many assignments to a variable of players have a value, or an
/// index, that reads a variable of players: in the rule `r`, and in the
/// subroutine `put_sub` if `body` calls it (else its player is one).
fn reread(out: &str, body: &str) -> usize {
    let reads = |t: &str| t.contains(".n") || t.contains(".ps");
    let rule = &out[out.find("rule(\"r\")").expect("the rule")..];
    let end = rule[1..].find("\nrule(").map_or(rule.len(), |i| i + 1);
    let rule = if body.contains("put_sub") {
        rule
    } else {
        &rule[..end]
    };
    let writes = rule.lines().filter_map(|l| {
        let (target, value) = l.trim().split_once("= ")?;
        let (_, at) = target.split_once(".ps[").unwrap_or(("", ""));
        (reads(target) && !target.starts_with("If(")).then_some(reads(value) || reads(at))
    });
    writes.filter(|&again| again).count()
}

fn goals() -> Vec<(&'static str, Options)> {
    [
        ("default", Goal::default()),
        ("speed", Goal::Speed),
        ("size", Goal::Size),
    ]
    .map(|(what, goal)| {
        (
            what,
            Options {
                goal,
                ..Options::default()
            },
        )
    })
    .into()
}

/// The game works a value in such an assignment out again for each player,
/// so no goal may have one the source does not have. (This release's
/// simulator gives all of them one value, so the text is checked.)
#[test]
fn a_group_under_another_name_gets_the_value_that_was_kept() {
    let mut wrong = Vec::new();
    for (decls, body) in CASES {
        let off = Options {
            optimize: false,
            ..Options::default()
        };
        let written = reread(&compiled(decls, body, off), body);
        for (what, opts) in goals() {
            let got = reread(&compiled(decls, body, opts), body);
            if got > written {
                wrong.push(format!("{what}: {body}: {got}, not {written}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Where a variable's group cannot be seen in the players' values: it is
/// written before anyone has joined.
#[test]
fn an_initial_value_and_a_later_rule_count_as_writes() {
    for (decls, body) in [
        ("global z: Player = all_players() as Any;", "z.n = v;"),
        ("player zz: Player = all_players() as Any;", "one.zz.n = v;"),
        (
            "global za: [Player] = [all_players() as Any];",
            "za[0].n = v;",
        ),
        ("rule \"late\" { q = gs as Any; }", "q.n = v;"),
    ] {
        for (what, opts) in goals() {
            let out = compiled(decls, &format!("let v = one.n + 5; {body}"), opts);
            assert!(
                out.lines()
                    .any(|l| l.trim().ends_with("= Global.one.n + 5;") && !l.contains(".n = ")),
                "{what} {decls}\n{out}"
            );
        }
    }
}

#[test]
fn one_player_for_certain_still_takes_the_value() {
    for body in [
        "q = gs[0]; let v = one.n + 5; q.n = v;",
        "let v = one.n + 5; host_player().n = v;",
        // An append adds the players one by one.
        "arr = []; arr.push(gs as Any); let v = one.n + 5; arr[0].n = v;",
    ] {
        for (what, opts) in goals() {
            let out = compiled("", body, opts);
            assert!(
                out.contains(".n = Global.one.n + 5;"),
                "{what} {body}\n{out}"
            );
        }
    }
}

/// More copies, each made before the one it copies, than the proof follows:
/// it must then prove nothing, not what it has so far.
#[test]
fn a_long_chain_of_copies_proves_nothing() {
    let decls: String = (0..13)
        .map(|i| format!("global c{i}: Player = null;\n"))
        .collect();
    let copies: String = (1..13)
        .rev()
        .map(|i| format!("c{i} = c{}; ", i - 1))
        .collect();
    let body =
        format!("for k in 0..14 {{ {copies} c0 = gs as Any; }} let v = one.n + 5; c12.n = v;");
    for (what, opts) in goals() {
        let out = compiled(&decls, &body, opts);
        assert!(!out.contains(".n = Global.one.n + 5;"), "{what}\n{out}");
    }
}
