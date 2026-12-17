//! Hoisted temporaries are a pool of global variables: a temporary is
//! free again after its last read, the pass leaves a slot of the 128 free,
//! and what it hoists still behaves as the program does without it.

use overrust_compiler::passes::Passes;
use overrust_compiler::{Compilation, Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::simulate;

const TICKS: u32 = 120;

fn build(src: &str, hoist: bool) -> Compilation {
    let opts = Options {
        passes: if hoist {
            Passes::default()
        } else {
            Passes::default().without("hoist")
        },
        ..Options::default()
    };
    let (c, _) = compile_str("pool.ovr", src, opts);
    assert!(c.output.is_some(), "does not compile: {:?}", c.diags.list);
    c
}

fn text(c: &Compilation) -> &str {
    c.output.as_deref().unwrap()
}

fn parse(ow: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    p
}

/// What the program shows in every default scenario: its messages.
fn messages(ow: &str) -> Vec<Vec<String>> {
    let p = parse(ow);
    ScenarioSet::default()
        .list()
        .into_iter()
        .map(|s| {
            simulate(&p, &s.config(TICKS))
                .effects
                .iter()
                .map(|e| {
                    e.args
                        .iter()
                        .map(|a| a.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .collect()
        })
        .collect()
}

fn globals(n: usize) -> String {
    (0..n)
        .map(|i| format!("global g{i}: Number = 0;\n"))
        .collect()
}

/// Two different expressions, each read twice, one pair after the other:
/// the second takes the first's temporary.
const SEQUENTIAL: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "p" on each_player {
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 11 + b * 13 + 17);
    small_message(event_player(), a * 11 + b * 13 + 17);
}
"#;

/// Both expressions read at once: two temporaries are live together.
const OVERLAPPING: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "p" on each_player {
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 11 + b * 13 + 17);
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 11 + b * 13 + 17);
}
"#;

/// The first pair is read before `a` changes, the second after: the same
/// text is two moves, and each must see its own value.
const CHANGES_BETWEEN: &str = r#"
global a: Number = 3;
global b: Number = 4;
rule "p" on each_player {
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 3 + b * 5 + 7);
    a = a + 1;
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 3 + b * 5 + 7);
    small_message(event_player(), a * 11 + b * 13 + 17);
    small_message(event_player(), a * 11 + b * 13 + 17);
}
"#;

#[test]
fn temporaries_are_reused_when_lifetimes_do_not_overlap() {
    let c = build(SEQUENTIAL, true);
    assert_eq!(c.alloc.hoisted_global, 1, "{}", text(&c));
    // `a` and `b` are slots 0 and 1: the temporary is slot 2, set twice.
    assert_eq!(
        text(&c).matches("Global._hoist2 =").count(),
        2,
        "{}",
        text(&c)
    );
    assert!(!text(&c).contains("_hoist3"), "{}", text(&c));
    assert!(c.counts.elements < build(SEQUENTIAL, false).counts.elements);
}

#[test]
fn overlapping_lifetimes_keep_separate_temporaries() {
    let c = build(OVERLAPPING, true);
    assert_eq!(c.alloc.hoisted_global, 2, "{}", text(&c));
    assert!(text(&c).contains("_hoist2") && text(&c).contains("_hoist3"));
}

#[test]
fn a_reused_temporary_holds_the_value_of_its_own_range() {
    for src in [SEQUENTIAL, OVERLAPPING, CHANGES_BETWEEN] {
        let with = messages(text(&build(src, true)));
        let without = messages(text(&build(src, false)));
        assert!(with.iter().any(|m| !m.is_empty()));
        assert_eq!(with, without, "{src}");
    }
}

/// The pass leaves a slot free: with one free, nothing is hoisted, and with
/// two, one temporary.
#[test]
fn nothing_is_hoisted_near_the_variable_limit() {
    let src = |n: usize| format!("{}{}", globals(n), SEQUENTIAL_BODY);
    let c = build(&src(127), true);
    assert_eq!(c.alloc.hoisted_global, 0, "{}", text(&c));
    assert!(!text(&c).contains("_hoist"));
    for n in 100..=126 {
        let c = build(&src(n), true);
        assert_eq!(c.alloc.hoisted_global, 1, "{n}");
        assert!(
            c.alloc.declared_global <= 127,
            "{n}: {}",
            c.alloc.declared_global
        );
    }
}

const SEQUENTIAL_BODY: &str = r#"
rule "p" on each_player {
    small_message(event_player(), g0 * 3 + g1 * 5 + 7);
    small_message(event_player(), g0 * 3 + g1 * 5 + 7);
    small_message(event_player(), g0 * 11 + g1 * 13 + 17);
    small_message(event_player(), g0 * 11 + g1 * 13 + 17);
}
"#;

#[test]
fn the_pool_never_fills_the_last_free_slot() {
    // Many independent expressions at once want many temporaries.
    let mut body = String::from("rule \"p\" on each_player {\n");
    for k in 0..6 {
        body.push_str(&format!(
            "    small_message(event_player(), g0 * {a} + g1 * {b} + {c});\n",
            a = 3 + k,
            b = 20 + k,
            c = 40 + k
        ));
    }
    for k in 0..6 {
        body.push_str(&format!(
            "    small_message(event_player(), g0 * {a} + g1 * {b} + {c});\n",
            a = 3 + k,
            b = 20 + k,
            c = 40 + k
        ));
    }
    body.push_str("}\n");
    for n in 116..=127 {
        let src = format!("{}{}", globals(n), body);
        let c = build(&src, true);
        assert!(
            c.alloc.declared_global <= 127,
            "{n}: {}",
            c.alloc.declared_global
        );
        // Room for at least one temporary: something is hoisted, and the
        // program does something to compare.
        if n <= 126 {
            assert!(c.alloc.hoisted_global >= 1, "{n}: nothing hoisted");
        }
        let with = messages(text(&c));
        assert!(with.iter().any(|m| !m.is_empty()), "{n}: no messages");
        assert_eq!(with, messages(text(&build(&src, false))), "{n}");
    }
}

const E1: &str = "a * 3 + b * 5 + 7";
const E2: &str = "a * 3 + b * 5 + 7 + c * 13 + a * 17 + b * 19 + c * 23 + a * 29 + b * 31";

fn rule_with(body: &str) -> String {
    format!(
        "global a: Number = 3;\nglobal b: Number = 4;\nglobal c: Number = 5;\n\
         global xs: Array<Number> = [1, 20, 40, 60, 80];\n\
         rule \"p\" on each_player {{\n{body}\n}}\n"
    )
}

fn same_behaviour(src: &str) -> Compilation {
    let c = build(src, true);
    let with = messages(text(&c));
    assert!(with.iter().any(|m| !m.is_empty()), "{src}");
    assert_eq!(with, messages(text(&build(src, false))), "{src}");
    c
}

/// The smaller expression is moved after the larger one it sits in, and
/// is read before it: it ends in the larger one's assignment, which
/// takes its slot.
#[test]
fn a_smaller_expression_moved_later_shares_the_slot_of_the_larger() {
    let src = rule_with(&format!(
        "small_message(event_player(), {E1} + 100);\n\
         small_message(event_player(), {E1} + 200);\n\
         small_message(event_player(), {E2});\n\
         small_message(event_player(), {E2});"
    ));
    let c = same_behaviour(&src);
    // The two moves share one temporary: `a`, `b`, `c` and `xs` are slots
    // 0 to 3, so it is slot 4.
    assert_eq!(c.alloc.hoisted_global, 1, "{}", text(&c));
    assert_eq!(
        text(&c).matches("Global._hoist4 =").count(),
        2,
        "{}",
        text(&c)
    );
}

/// A temporary read in a loop, then a second one after the loop in its
/// slot.
#[test]
fn a_loop_invariant_temporary_is_reused_after_the_loop() {
    let src = rule_with(&format!(
        "for i in 0..3 {{\n\
           small_message(event_player(), {E1} + i);\n\
           small_message(event_player(), {E1} * i);\n\
         }}\n\
         small_message(event_player(), {E2});\n\
         small_message(event_player(), {E2});"
    ));
    let c = same_behaviour(&src);
    // Two temporaries serve before the loop; a slot is assigned again
    // after it.
    assert!(c.alloc.hoisted_global <= 2, "{}", text(&c));
    assert!(
        text(&c).matches("Global._hoist4 =").count() >= 2,
        "{}",
        text(&c)
    );
}

/// A lambda body is left alone: the expression stays where the filter
/// evaluates it per element, and what is hoisted around it keeps its
/// value.
#[test]
fn a_filter_closure_keeps_its_reads() {
    let src = rule_with(&format!(
        "small_message(event_player(), count_of(xs.filter(|x| x > {E1})));\n\
         small_message(event_player(), {E1} + 1);\n\
         small_message(event_player(), {E1} + 2);\n\
         a = a + 20;\n\
         small_message(event_player(), count_of(xs.filter(|x| x > {E1})));\n\
         small_message(event_player(), {E2});\n\
         small_message(event_player(), {E2});"
    ));
    same_behaviour(&src);
}

/// An action that keeps re-evaluating its arguments (HUD text) never
/// reads a temporary: another rule or a later move may have reused it.
#[test]
fn a_reevaluating_action_never_reads_a_temporary() {
    let src = rule_with(&format!(
        "small_message(event_player(), {E1} + 1);\n\
         small_message(event_player(), {E1} + 2);\n\
         create_hud_text(visible_to: all_players(), header: {E1});\n\
         small_message(event_player(), {E2});\n\
         small_message(event_player(), {E2});"
    ));
    let c = same_behaviour(&src);
    let hud: Vec<&str> = text(&c)
        .lines()
        .filter(|l| l.contains("Create HUD Text"))
        .collect();
    assert_eq!(hud.len(), 1, "{}", text(&c));
    assert!(!hud[0].contains("_hoist"), "{}", hud[0]);
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A small expression over `a`, `b`, `c`, drawn from a few shapes so that
/// the same text recurs, sometimes inside a larger one.
fn expr(r: &mut Rng, vars: &[&str]) -> String {
    let base = |k: u64| match k {
        0 => "a * 3 + b * 5 + 7".to_string(),
        1 => "b * 11 + c * 13 + 17".to_string(),
        2 => "a * 2 + c * 9 + 1".to_string(),
        _ => "a * 4 + b * 6 + c * 8".to_string(),
    };
    let k = r.below(4);
    let mut e = base(k);
    match r.below(5) {
        0 => e = format!("({e}) * ({e}) + c"),
        1 => e = format!("({e}) + ({})", base(r.below(4))),
        2 if !vars.is_empty() => {
            e = format!("({e}) + {}", vars[r.below(vars.len() as u64) as usize])
        }
        _ => {}
    }
    e
}

fn block(r: &mut Rng, depth: u32, vars: &[&str], out: &mut String) {
    for _ in 0..2 + r.below(5) {
        match r.below(10) {
            0..=3 => out.push_str(&format!(
                "small_message(event_player(), {});\n",
                expr(r, vars)
            )),
            4 => out.push_str(&format!("a = ({}) % 11;\n", expr(r, vars))),
            5 => out.push_str(&format!("c = ({}) % 7;\n", expr(r, vars))),
            6 => out.push_str(&format!(
                "small_message(event_player(), count_of(xs.filter(|x| x > {})));\n",
                expr(r, vars)
            )),
            7 if depth < 2 => {
                out.push_str(&format!("if {} > {} {{\n", expr(r, vars), r.below(60)));
                block(r, depth + 1, vars, out);
                out.push_str("}\n");
            }
            8 if depth < 2 => {
                out.push_str(&format!("for i in 0..{} {{\n", 1 + r.below(3)));
                block(r, depth + 1, &["i"], out);
                out.push_str("}\n");
            }
            _ => out.push_str(&format!("b = ({}) % 13;\n", expr(r, vars))),
        }
    }
}

/// Random small programs, simulated with and without the hoisting pass:
/// the same effects (with their ticks), the same final variables, the
/// same stop. A run the work limit stopped is skipped.
#[test]
fn hoisting_keeps_the_behaviour_of_random_programs() {
    let scenarios = ScenarioSet::default().list();
    let (mut compared, mut hoisted) = (0, 0);
    for seed in 1..=150u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut body = String::new();
        block(&mut r, 0, &[], &mut body);
        let src = rule_with(&body);
        let (on, off) = (build(&src, true), build(&src, false));
        hoisted += usize::from(on.alloc.hoisted_global > 0);
        let (on, off) = (parse(text(&on)), parse(text(&off)));
        for s in &scenarios {
            let cfg = s.config(TICKS);
            let (x, y) = (simulate(&on, &cfg), simulate(&off, &cfg));
            if x.stop.is_some() || y.stop.is_some() {
                continue;
            }
            compared += 1;
            let shown = |o: &overrust_workshop::sim::Outcome| {
                let eff: Vec<String> = o
                    .effects
                    .iter()
                    .map(|e| format!("{} {}", e.tick, e.describe()))
                    .collect();
                let vars = |v: &[(String, overrust_workshop::sim::Value)]| -> Vec<String> {
                    v.iter()
                        .filter(|(n, _)| !n.starts_with("_hoist"))
                        .map(|(n, x)| format!("{n}={x}"))
                        .collect()
                };
                let players: Vec<Vec<String>> = o.players.iter().map(|p| vars(p)).collect();
                (eff, vars(&o.globals), players)
            };
            assert_eq!(shown(&x), shown(&y), "seed {seed} in {}:\n{src}", s.name);
        }
    }
    assert!(compared > 100, "only {compared} runs compared");
    assert!(hoisted > 10, "only {hoisted} programs hoisted anything");
}
