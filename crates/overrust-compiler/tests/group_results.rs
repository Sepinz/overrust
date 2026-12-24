//! A function gives one value: assigned to several players it is the same
//! for all of them, though the game works the value of such an assignment
//! out again for each (E16 and E17, 2026-12-23). What is written directly
//! in the assignment stays there.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_str};

const HEAD: &str = "player n: Number = 0;
player ps: [Number] = [];
struct Pair { left: Number, right: Number }
player pair: Pair;
player pairs: [Pair];
global gs: [Player] = [];
global any: Any = 0;
global one: Player = host_player();
fn roll() -> Number { random_integer(1, 100) }
fn plus(x: Number) -> Number { x + 5 }
fn plusr(x: Number) -> Number { return x + 5; }
fn rollr() -> Number { return random_integer(1, 100); }
fn me() -> Player { one }
fn later(p: Player) -> Number { p.pair.right + 5 }
enum Held { Some1(Any), No }
global held: Held;
global op: Option<Player>;
fn random<T>(xs: [Player], y: T) -> T { y }
#[subroutine] fn deal() { gs.n = theirs(one); }
fn same(x: Number) -> Number { x }
fn theirs(p: Player) -> Number { return p.n * 2; }
fn more(p: Player) -> Number { plus(p.n) }
fn pick(c: Bool) -> Number { if c { roll() } else { 2 } }
fn two() -> Pair { Pair { left: random_integer(1, 100), right: 3 } }
fn lots() -> Number { gs.filter(|p| p.n > 3).len() }
fn big(p: Player) -> Bool { p.n > 3 }
fn fixed() -> Number { 7 }
fn all(f: fn() -> Number) { gs.n = f(); }
impl Pair { fn fill(&mut self) { self.left = roll(); } }
";

fn options() -> Vec<(&'static str, Options)> {
    let goal = |goal| Options {
        goal,
        ..Options::default()
    };
    let plain = Options {
        optimize: false,
        ..Options::default()
    };
    vec![
        ("no-opt", plain),
        ("default", Options::default()),
        ("speed", goal(Goal::Speed)),
        ("size", goal(Goal::Size)),
    ]
}

/// The statements of the rule `body` makes.
fn lines(body: &str, opts: Options) -> Vec<String> {
    let src = format!(
        "{HEAD}rule \"held\" {{ any = gs; }}\nrule \"r\" {{\n    wait(1);\n    {body}\n}}\n"
    );
    let c = compile_str("t.ovr", &src, opts).0;
    let out = c.output.unwrap_or_else(|| panic!("{body}: {:?}", c.diags));
    let at = out.find("rule(\"r\")").expect("the rule");
    out[at..].lines().map(|l| l.trim().to_string()).collect()
}

/// The assignments to a player variable: what they write, and the rest.
fn writes(lines: &[String]) -> Vec<(&str, &str)> {
    let to_player = |t: &str| t.contains(".n") || t.contains(".ps") || t.contains(".pair");
    lines
        .iter()
        .filter_map(|l| {
            let at = l.find(" = ").or_else(|| l.find(" += "));
            at.map(|k| l.split_at(k))
                .or_else(|| l.starts_with("Modify Player").then_some((l.as_str(), l)))
        })
        .filter(|(t, _)| to_player(t) || t.starts_with("Modify Player"))
        .collect()
}

#[test]
fn a_result_is_kept_before_it_is_given_to_several_players() {
    for body in [
        "gs.n = roll();",
        "gs.n = roll() + 1;",
        "gs.n = plus(gs[0].n);",
        "gs.n = plus((gs as Any).n);",
        "gs.n = same(gs[0].n);",
        "gs.n = theirs(one);",
        "gs.n = more(one);",
        "gs.n = plus(random_integer(1, 6));",
        "gs.n = pick(one.is_alive());",
        "gs.n = lots();",
        "gs.n += roll();",
        "gs.n += theirs(one);",
        "all_players().n = roll();",
        "(gs as Any).n = roll();",
        "any.n = roll();",
        "gs.ps[1] = roll();",
        "gs.ps[roll()] = 3;",
        "gs.ps.push(roll());",
        "gs.filter(|p| p.is_alive()).n = theirs(one);",
        "all(|| random_integer(1, 100));",
        "all(|| gs[0].n);",
        "gs.n = plusr(gs[0].n);",
        "gs.n = rollr();",
        "gs.n = plusr(one.n) * 2 + plus(one.n);",
        "if one.n > 3 { gs.n = theirs(one); }",
        "for i in 0..3 { gs.n = plus(one.n) + i; }",
        "(if gs.len() > 3 { any } else { me() }).n = roll();",
        "[any, me()][0].n = roll();",
        "(match held { Held::Some1(one) => one, _ => me() }).n = roll();",
        "let q = me(); (if let Held::Some1(q) = held { q } else { me() }).n = roll();",
        "gs.random(any).n = roll();",
    ] {
        for (what, opts) in options() {
            let l = lines(body, opts);
            let w = writes(&l);
            assert!(!w.is_empty(), "{what}: {body}\n{l:#?}");
            for (target, v) in w {
                let reads = v.contains(".n") || v.contains("Random");
                assert!(
                    !reads && !target.contains("Random"),
                    "{what}: {body}\n{target}{v}"
                );
            }
        }
    }
}

#[test]
fn so_is_one_in_a_field() {
    for body in [
        "(gs as Any).pair.left = roll();",
        "any.pair.left = plus(random_integer(1, 6));",
        "any.pair = two();",
        "any.pair.fill();",
        "any.pairs.push(two());",
        "any.pairs.push(Pair { left: roll(), right: 1 });",
    ] {
        for (what, opts) in options() {
            let l = lines(body, opts);
            let w = writes(&l);
            assert!(!w.is_empty(), "{what}: {body}\n{l:#?}");
            for (target, v) in w {
                assert!(!v.contains("Random"), "{what}: {body}\n{target}{v}");
            }
        }
    }
}

/// Every field counts as written, not only the first.
#[test]
fn a_later_field_that_reads_itself_is_kept() {
    for (what, opts) in options() {
        let l = lines("any.pair.right = later(one);", opts);
        let w = writes(&l);
        assert!(!w.is_empty(), "{what}\n{l:#?}");
        for (target, v) in w {
            assert!(!v.contains(".pair"), "{what}\n{target}{v}");
        }
    }
}

/// Two calls are two draws.
#[test]
fn each_call_is_kept_on_its_own() {
    for (what, opts) in options() {
        let l = lines("gs.n = roll() + roll();", opts);
        let draws: usize = l.iter().map(|x| x.matches("Random Integer").count()).sum();
        assert_eq!(draws, 2, "{what}\n{l:#?}");
    }
}

#[test]
fn what_is_written_directly_stays_in_the_assignment() {
    for (body, value) in [
        ("gs.n = random_integer(1, 100);", "Random Integer(1, 100)"),
        ("gs.n = gs[0].n + 5;", ".n + 5"),
        ("gs.n = (gs as Any).n + 5;", "gs.n + 5"),
        // Not a result: what the closure reads of each element.
        ("gs.n = gs.filter(|p| big(p)).len();", ".n > 3"),
    ] {
        for (what, opts) in options() {
            let l = lines(body, opts);
            let w = writes(&l);
            assert!(
                w.iter().any(|(_, v)| v.contains(value)),
                "{what}: {body}\n{l:#?}"
            );
        }
    }
}

/// One player, or a value that is the same for each: nothing is kept.
#[test]
fn nothing_is_kept_where_it_makes_no_difference() {
    for (body, value) in [
        ("one.n = roll();", "Random Integer(1, 100)"),
        ("host_player().n = roll();", "Random Integer(1, 100)"),
        ("gs[0].n = roll();", "Random Integer(1, 100)"),
        ("gs.first().n = roll();", "Random Integer(1, 100)"),
        ("for p in gs { p.n = roll(); }", "Random Integer(1, 100)"),
        (
            "gs.filter(|p| p.is_alive())[0].n = roll();",
            "Random Integer(1, 100)",
        ),
        (
            "gs.sort_by(|p| p.n).first().n = roll();",
            "Random Integer(1, 100)",
        ),
        ("[one][0].n = roll();", "Random Integer(1, 100)"),
        ("me().n = roll();", "Random Integer(1, 100)"),
        ("op.unwrap_or(one).n = roll();", "Random Integer(1, 100)"),
        (
            "(if gs.len() > 3 { one } else { host_player() }).n = roll();",
            "Random Integer(1, 100)",
        ),
        ("gs.n = fixed();", "7"),
        ("gs.n = plus(any);", "+ 5"),
    ] {
        for (what, opts) in options() {
            let l = lines(body, opts);
            let w = writes(&l);
            assert!(
                w.iter().any(|(_, v)| v.contains(value)),
                "{what}: {body}\n{l:#?}"
            );
        }
    }
}

/// In the rule of a subroutine, and on an event's players.
#[test]
fn also_in_a_subroutine_and_on_an_events_players() {
    let src = format!(
        "{HEAD}rule \"r\" on dealt_damage {{\n    any = gs;\n    deal();\n    attacker.n = roll();\n    victim.n = roll();\n}}\n"
    );
    for (what, opts) in options() {
        let c = compile_str("t.ovr", &src, opts).0;
        let out = c.output.unwrap_or_else(|| panic!("{:?}", c.diags));
        assert!(!out.contains("gs.n = Global.one.n"), "{what}\n{out}");
        for p in ["Attacker", "Victim"] {
            let direct = format!("{p}.n = Random Integer(1, 100);");
            assert!(out.contains(&direct), "{what}\n{out}");
        }
    }
}
