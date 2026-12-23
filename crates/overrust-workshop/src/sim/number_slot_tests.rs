//! A `Number` slot that was read in game with a `True` or a `False` in it
//! (`read_slots::READ`, P1b step 1 of the size study) reads `True` as 1 and
//! `False` and `Null` as 0 before an action records it or a value draws
//! from it (`num.bool-argument`). The sweep holds the simulator to that for
//! every row of the list: a run with the number in the slot and a run with
//! the form the game was given there end alike (effects, variables, stop).
//! Every other slot is left as written and recorded as assumed
//! (`num.bool-argument-other`): the simulator does not say that `Wait(False)`
//! or `Set Status(.., True)` is a number, because nobody read it.

use super::*;
use crate::parse_workshop;
use crate::read_slots;
use overrust_catalog::{BaseTy, Func, Ty, catalog};
use overrust_syntax::Diagnostics;

/// The text of an argument of type `ty` that is none of the slots tried.
fn filler(ty: Ty) -> &'static str {
    if ty.depth > 0 {
        return "Empty Array";
    }
    match ty.base {
        BaseTy::Number | BaseTy::Any => "3",
        BaseTy::Bool => "True",
        BaseTy::String => "Custom String(\"abc\")",
        BaseTy::Vector => "Vector(1, 2, 3)",
        BaseTy::Player => "Host Player",
        BaseTy::Players => "All Players(All Teams)",
        BaseTy::Team => "All Teams",
        BaseTy::Hero => "Hero(Ana)",
        BaseTy::Var => "A",
        _ => "Null",
    }
}

/// The call of `f` with the text `lits[k]` in the parameter named
/// `names[k]`, the catalog's defaults (or a filler) elsewhere.
fn call_text(f: &Func, names: &[&str], lits: &[&str]) -> String {
    let args: Vec<String> = f
        .params
        .iter()
        .map(|p| match names.iter().position(|n| *n == p.name) {
            Some(k) => lits[k].to_string(),
            None => p.default.unwrap_or_else(|| filler(p.ty)).to_string(),
        })
        .collect();
    format!("{}({})", f.wname, args.join(", "))
}

const VARS: &str = "variables { global: 0: A 1: B 2: C player: 0: P }\n";

fn run(body: &str, cfg: &Config) -> Option<String> {
    let src = format!(
        "{VARS}rule(\"t\") {{ event {{ Ongoing - Global; }} actions {{ {body} Global.C = 1; }} }}"
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    if d.has_errors() {
        return None;
    }
    let o = simulate(&p, cfg);
    let fx: Vec<String> = o
        .effects
        .iter()
        .map(|e| format!("{}:{}:{:?}", e.tick, e.action.0, e.args))
        .collect();
    Some(format!(
        "{fx:?} {:?} {:?} {:?}",
        o.globals, o.players, o.stop
    ))
}

/// The text of a value read in game as a number and as the short form
/// the game read; `Null` too for a 0.
fn forms(v: bool) -> &'static [(&'static str, &'static str)] {
    if v {
        &[("1", "True")]
    } else {
        &[("0", "False"), ("0", "Null")]
    }
}

/// `(callee, row, forms)` where the two runs differ, and how many were
/// swept: every row of `read_slots::READ` and `READ_IN_ARITHMETIC`, with each tuple read, a number
/// against the form the game was given.
fn sweep(cfg: &Config) -> (Vec<(String, usize, String)>, usize) {
    let cat = catalog();
    let mut bad = Vec::new();
    let mut swept = 0;
    let rows = read_slots::READ
        .iter()
        .chain(read_slots::READ_IN_ARITHMETIC);
    for (n, row) in rows.enumerate() {
        let (f, wrap): (&Func, Box<dyn Fn(String) -> String>) = if row.ident == "for_global_var" {
            // What the loop counted, as E01 L1 read it.
            let a = cat.action_by_ident(row.ident).expect("in the catalog");
            (
                cat.action(a),
                Box::new(|c| format!("{c}; Global.B = Global.B * 10 + Global.A + 1; End;")),
            )
        } else if let Some(a) = cat.action_by_ident(row.ident) {
            (cat.action(a), Box::new(|c| format!("{c};")))
        } else if let Some(v) = cat.value_by_ident(row.ident) {
            (cat.value(v), Box::new(|c| format!("Global.A = {c};")))
        } else {
            panic!("no callee {}", row.ident)
        };
        for p in row.params {
            assert!(
                f.params.iter().any(|q| q.name == *p && q.ty == Ty::NUMBER),
                "{} has no Number parameter {p}",
                row.ident
            );
        }
        for tuple in row.tuples {
            // Every choice of the forms of each value of the tuple.
            let mut choices: Vec<(Vec<&str>, Vec<&str>)> = vec![(vec![], vec![])];
            for &v in *tuple {
                choices = choices
                    .into_iter()
                    .flat_map(|(a, b)| {
                        forms(v).iter().map(move |(num, short)| {
                            let mut a = a.clone();
                            let mut b = b.clone();
                            a.push(*num);
                            b.push(*short);
                            (a, b)
                        })
                    })
                    .collect();
            }
            for (nums, shorts) in choices {
                let a = run(&wrap(call_text(f, row.params, &nums)), cfg);
                let b = run(&wrap(call_text(f, row.params, &shorts)), cfg);
                let (Some(a), Some(b)) = (a, b) else {
                    panic!("{} does not parse with {nums:?} / {shorts:?}", row.ident)
                };
                swept += 1;
                if a != b {
                    bad.push((row.ident.to_string(), n, format!("{nums:?} {shorts:?}")));
                }
            }
        }
    }
    (bad, swept)
}

#[test]
fn a_slot_read_in_game_reads_true_false_and_null_as_1_and_0() {
    let (bad, swept) = sweep(&Config {
        ticks: 30,
        ..Config::from_start()
    });
    assert!(swept >= 20, "the sweep reached only {swept} readings");
    assert!(bad.is_empty(), "{} of {swept}: {bad:?}", bad.len());
}

#[test]
fn the_sweep_holds_in_the_scripted_world_too() {
    let (bad, swept) = sweep(&Config {
        ticks: 30,
        scripted: true,
        ..Config::from_start()
    });
    assert!(swept >= 20, "the sweep reached only {swept} readings");
    assert!(bad.is_empty(), "{} of {swept}: {bad:?}", bad.len());
}

#[test]
fn a_slot_not_read_is_left_as_written_and_recorded_as_assumed() {
    // `Set Damage Dealt` was not read: the effect keeps the Bool, and the
    // run says it rests on an assumption.
    let o = outcome("Set Damage Dealt(All Players(All Teams), False);");
    let args = format!(
        "{:?}",
        o.effects.iter().map(|e| &e.args).collect::<Vec<_>>()
    );
    assert!(args.contains("Bool"), "{args}");
    assert!(relies_on(&o, "num.bool-argument-other"));
    // A slot of a callee that has read ones, but not this one: an action.
    // (`Set Match Time(True)` was read, `(False)` was not).
    let o = outcome("Set Match Time(False);");
    assert!(relies_on(&o, "num.bool-argument-other"));
    assert!(!relies_on(&o, "num.bool-argument"));
    // The three that compare the number do not coerce.
    for body in [
        "Global.A = Players Within Radius(Vector(0, 0, 0), True, All Teams, Off);",
        "Global.A = Is In View Angle(Host Player, Vector(1, 0, 0), True);",
        "Wait Until(False, True);",
    ] {
        let o = outcome(body);
        assert!(!relies_on(&o, "num.bool-argument"), "{body}");
    }
}

// E01 L1: `For Global Variable(i, 0, 4, True)`. The start as False (L2) and
// the player form are not taken as read (`read_slots`).
#[test]
fn a_for_with_a_short_step_says_what_it_rests_on() {
    let run = |head: &str| {
        outcome(&format!(
            "Global.C = True; For {head}; Global.B = Global.B * 10 + 1; End;"
        ))
    };
    let o = run("Global Variable(A, 0, 4, True)");
    assert_eq!(global(&o, "B"), "1111");
    assert!(relies_on(&o, "num.bool-argument"));
    assert!(!relies_on(&o, "num.bool-argument-other"));
    let o = run("Global Variable(A, 0, 4, 1)");
    assert!(!relies_on(&o, "num.bool-argument"));
    for head in [
        "Global Variable(A, False, 4, 1)",
        "Global Variable(A, False, 4, True)",
        "Global Variable(A, 0, False, True)",
        "Player Variable(Host Player, P, 0, 4, True)",
        // A variable that holds the Bool.
        "Global Variable(A, 0, Global.C, True)",
        "Global Variable(A, Global.C, 4, True)",
    ] {
        let o = run(head);
        assert!(relies_on(&o, "num.bool-argument-other"), "{head}");
        // Once the `True` has been added, the variable holds a number.
        let then = head.contains("4, True)") && !head.starts_with("Player");
        assert_eq!(relies_on(&o, "num.bool-argument"), then, "{head}");
    }
    // The body turns the variable into a Bool, which the step is added to.
    for step in ["1", "True"] {
        let o = outcome(&format!(
            "For Global Variable(A, 0, 4, {step}); Global.B += 1; Global.A = Global.B > 9; \
             If(Global.B > 5); Break; End; End;"
        ));
        assert!(relies_on(&o, "num.bool-argument-other"), "{step}");
    }
}

fn outcome(body: &str) -> Outcome {
    let src = format!("{VARS}rule(\"t\") {{ event {{ Ongoing - Global; }} actions {{ {body} }} }}");
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(
        &p,
        &Config {
            ticks: 30,
            ..Config::from_start()
        },
    )
}

fn relies_on(o: &Outcome, id: &str) -> bool {
    o.reliance.items.iter().any(|r| r.id() == id)
}

fn global(o: &Outcome, name: &str) -> String {
    o.globals
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

#[test]
fn an_effect_records_the_number_a_slot_read_not_the_form_written() {
    let a = outcome("Set Move Speed(Host Player, True); Set Move Speed(Host Player, False);");
    let b = outcome("Set Move Speed(Host Player, 1); Set Move Speed(Host Player, 0);");
    let args = |o: &Outcome| {
        format!(
            "{:?}",
            o.effects.iter().map(|e| &e.args).collect::<Vec<_>>()
        )
    };
    assert_eq!(args(&a), args(&b));
    assert!(!args(&a).contains("Bool"), "{}", args(&a));
}

#[test]
fn the_slots_read_in_game_and_the_others_are_told_apart_in_the_ledger() {
    use fidelity::Evidence::{Assumed, Measured};
    let read = outcome("Set Move Speed(Host Player, True);");
    assert!(relies_on(&read, "num.bool-argument"));
    assert!(!relies_on(&read, "num.bool-argument-other"));
    let other = outcome("Set Damage Dealt(All Players(All Teams), False);");
    assert!(relies_on(&other, "num.bool-argument-other"));
    assert!(!relies_on(&other, "num.bool-argument"));
    // A number there needs neither.
    let plain = outcome("Set Damage Dealt(All Players(All Teams), 0);");
    assert!(!relies_on(&plain, "num.bool-argument-other"));
    let ev = |id: &str| {
        fidelity::REGISTRY
            .iter()
            .find(|b| b.id == id)
            .unwrap_or_else(|| panic!("no ledger entry {id}"))
            .evidence
    };
    assert_eq!(ev("num.bool-argument"), Measured);
    assert_eq!(ev("num.bool-argument-other"), Assumed);
    assert_eq!(ev("num.bool-operand"), Measured);
    assert_eq!(ev("text.split-literal"), Measured);
}

// f1h.ow F1h, F1i (2026-12-12): with x = 5, `x + True` 6, `x - True` 4,
// `x * True` 5, `x / True` 5, `x += True` 6, `x -= True` 4.
#[test]
fn a_bool_operand_is_1_and_false_and_null_are_0() {
    let o = outcome(
        "Global.A = 5; Global.B = Array(Global.A + True, Global.A - True, Global.A * True,
            Global.A / True, Global.A + False, Global.A - Null);
         Global.C = Global.A; Global.C += True;
         Global.A = Global.C; Global.A -= True;",
    );
    assert_eq!(global(&o, "B"), "{6, 4, 5, 5, 5, 5}");
    assert_eq!(global(&o, "C"), "6");
    assert_eq!(global(&o, "A"), "5");
}

// f2-split.ow F2a to F2h (2026-12-12): the pieces of a split on 0 are the
// literals, case and spaces included; `==` on texts tells letter case.
#[test]
fn string_split_gives_the_literals_back_and_equality_tells_case() {
    let o = outcome(
        "Global.A = String Split(Custom String(\"AB CD0lower0UPPER0TWO  SPACES0 LEAD0TRAIL 0 BOTH \"), 0);
         Global.B = Array(Count Of(Global.A),
            Global.A[0] == Custom String(\"AB CD\"),
            Global.A[1] == Custom String(\"lower\"),
            Global.A[1] == Custom String(\"LOWER\"),
            Global.A[2] == Custom String(\"UPPER\"),
            Global.A[3] == Custom String(\"TWO  SPACES\"),
            Global.A[4] == Custom String(\" LEAD\"),
            Global.A[5] == Custom String(\"TRAIL \"),
            Global.A[6] == Custom String(\" BOTH \"));",
    );
    assert_eq!(
        global(&o, "B"),
        "{7, True, True, False, True, True, True, True, True}"
    );
}
