//! A `Number` parameter is read as a number whatever the argument is
//! (P1b step 1, the size study): `True` is 1, `False` and `Null` are 0 in
//! every action and value the catalog gives a `Number` slot. Measured in
//! game on 2026-12-12 and 2026-12-13 for `Wait`, `Vector`, `Random
//! Integer`, array indexes, `Skip` and `Skip If`, `Set Global Variable At
//! Index`, `Modify ... At Index`, `String Slice`, `Absolute Value`, `Round
//! To Integer`, `Set Match Time`, `Set Move Speed`, `Players In Slot`,
//! `Array Slice` and the arithmetic operators (`num.bool-argument`); the
//! simulator takes the rest of the slots the same way, and this sweep holds
//! it to that: for every callee with a `Number` slot, a run with `1`, `0`
//! in the slot and a run with `True`, `False` or `Null` there end alike
//! (effects, variables, stop).

use super::*;
use crate::parse_workshop;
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

/// The call of `f` with `lit` in slot `at`, the catalog's defaults (or a
/// filler) elsewhere.
fn call_text(f: &Func, at: usize, lit: &str) -> String {
    let args: Vec<String> = f
        .params
        .iter()
        .enumerate()
        .map(|(j, p)| {
            if j == at {
                lit.to_string()
            } else {
                p.default.unwrap_or_else(|| filler(p.ty)).to_string()
            }
        })
        .collect();
    format!("{}({})", f.wname, args.join(", "))
}

const VARS: &str = "variables { global: 0: A 1: B 2: C }\n";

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

/// Pairs of a number and the short forms the game reads as it.
const PAIRS: &[(&str, &str)] = &[("1", "True"), ("0", "False"), ("0", "Null")];

/// Callees left out of the sweep, each with its reason. The catalog's
/// `[literal]` values (Workshop settings) are left out by their tag: the
/// game takes only a literal there, and what the lobby shows is the default
/// as written.
const SKIP: &[(&str, &str)] = &[(
    "number",
    "`Number(x)` is its argument (the game takes only a literal in it), so \
     what it is given is what it is",
)];

/// `(callee, slot, number, short)` where the two runs differ, and how many
/// slots were swept.
fn sweep(cfg: &Config) -> (Vec<(String, usize, &'static str, &'static str)>, usize) {
    let cat = catalog();
    let mut bad = Vec::new();
    let mut swept = 0;
    let mut check = |name: &str, f: &Func, wrap: &dyn Fn(String) -> String| {
        for (at, p) in f.params.iter().enumerate() {
            let skipped =
                SKIP.iter().any(|(n, _)| *n == name) || f.tags.has(overrust_catalog::Tags::LITERAL);
            if p.ty != Ty::NUMBER || skipped {
                continue;
            }
            for &(n, short) in PAIRS {
                let a = run(&wrap(call_text(f, at, n)), cfg);
                let b = run(&wrap(call_text(f, at, short)), cfg);
                let (Some(a), Some(b)) = (a, b) else { continue };
                swept += 1;
                if a != b {
                    bad.push((name.to_string(), at, n, short));
                }
            }
        }
    };
    for f in &cat.actions {
        check(f.ident, f, &|c| format!("{c};"));
    }
    for f in &cat.values {
        check(f.ident, f, &|c| format!("Global.A = {c};"));
    }
    (bad, swept)
}

#[test]
fn a_number_slot_reads_true_false_and_null_as_1_and_0_everywhere() {
    let (bad, swept) = sweep(&Config {
        ticks: 30,
        ..Config::from_start()
    });
    assert!(swept > 400, "the sweep reached only {swept} slots");
    assert!(bad.is_empty(), "{} of {swept}: {bad:?}", bad.len());
}

#[test]
fn the_sweep_holds_in_the_scripted_world_too() {
    let (bad, swept) = sweep(&Config {
        ticks: 30,
        scripted: true,
        ..Config::from_start()
    });
    assert!(swept > 400, "the sweep reached only {swept} slots");
    assert!(bad.is_empty(), "{} of {swept}: {bad:?}", bad.len());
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
    use fidelity::Evidence::{Derived, Measured};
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
    assert_eq!(ev("num.bool-argument-other"), Derived);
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
