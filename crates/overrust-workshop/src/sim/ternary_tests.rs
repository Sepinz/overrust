//! `If-Then-Else` evaluates both branches (`fidelity::TERNARY_BOTH`); the
//! one not taken decides nothing but the work.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

fn run(actions: &str) -> Outcome {
    let src = format!(
        "variables {{ global: 0: a 1: b 2: c }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ {actions} }} }}"
    );
    let mut d = Diagnostics::new();
    let p = parse_workshop(&src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, &Config::default())
}

fn global(o: &Outcome, name: &str) -> String {
    o.globals
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

fn relied(o: &Outcome) -> Vec<String> {
    let items = o.reliance.items.iter();
    items.map(|r| r.id().to_string()).collect()
}

#[test]
fn the_branch_not_taken_costs_what_it_costs_when_taken() {
    let one = |c: &str| {
        let o = run(&format!(
            "Global.a = If-Then-Else({c}, 1, Count Of(Array(1, 2, 3)));"
        ));
        (global(&o, "a"), o.cost.values)
    };
    let (taken, skipped) = (one("False"), one("True"));
    assert_eq!((taken.0.as_str(), skipped.0.as_str()), ("3", "1"));
    assert_eq!(taken.1, skipped.1);
    let small = run("Global.a = If-Then-Else(True, 1, 3);");
    assert_eq!(skipped.1, small.cost.values + 4);
}

#[test]
fn the_work_classes_of_the_branch_not_taken_count() {
    let sorts = |c: &str| {
        run(&format!(
            "Global.a = If-Then-Else({c}, 1, First Of(Sorted Array(Array(3, 1, 2), Current Array Element)));"
        ))
        .cost
        .work
    };
    assert_eq!(sorts("True"), sorts("False"));
}

#[test]
fn a_nested_choice_counts_every_branch() {
    let v = |c: &str, d: &str| {
        run(&format!(
            "Global.a = If-Then-Else({c}, If-Then-Else({d}, 1, Add(1, 2)), Add(Add(1, 2), 3));"
        ))
        .cost
        .values
    };
    let all = v("True", "True");
    for (c, d) in [("True", "False"), ("False", "True"), ("False", "False")] {
        assert_eq!(v(c, d), all, "{c} {d}");
    }
}

/// Whether the game draws there was not read: the draws that follow stay
/// those of a run without the branch.
#[test]
fn the_branch_not_taken_leaves_the_random_state() {
    let next = |b: &str| {
        let o = run(&format!(
            "Global.a = If-Then-Else(True, 1, {b}); Global.b = Random Real(0, 1000);"
        ));
        global(&o, "b")
    };
    assert_eq!(next("Random Real(0, 1)"), next("2"));
}

#[test]
fn a_run_does_not_rest_on_the_branch_not_taken() {
    // Both compare unlike kinds, which the ledger records.
    let o = |c: &str| {
        run(&format!(
            "Global.c = Array(1); Global.a = If-Then-Else({c}, 1, Global.c == 1);"
        ))
    };
    let new = |c: &str| relied(&o(c)).iter().any(|x| x.starts_with("compare."));
    assert!(new("False"), "{:?}", relied(&o("False")));
    assert!(!new("True"), "{:?}", relied(&o("True")));
}

/// The same in a condition, whose kept result is replayed (`memo.rs`).
#[test]
fn a_replayed_condition_counts_both_branches_and_rests_on_one() {
    let o = |c: &str| {
        let src = format!(
            "variables {{ global: 0: a 1: b 2: c }}\n\
             rule(\"r\") {{ event {{ Ongoing - Global; }} \
             conditions {{ If-Then-Else(Global.b == {c}, 1, First Of(Sorted Array(Array(3, 1), Current Array Element)) == Array(1)) != 99; }} \
             actions {{ Global.a = 1; }} }}"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        simulate(&p, &Config::default())
    };
    let (skipped, taken) = (o("0"), o("5"));
    let sorted = |o: &Outcome| o.cost.work.get(Class::ArrayElement);
    assert!(sorted(&taken) > 0);
    assert_eq!(sorted(&skipped), sorted(&taken));
    assert_eq!(skipped.cost.condition_values, taken.cost.condition_values);
    let unlike = |o: &Outcome| relied(o).iter().any(|x| x.starts_with("compare."));
    assert!(unlike(&taken), "{:?}", relied(&taken));
    assert!(!unlike(&skipped), "{:?}", relied(&skipped));
}
