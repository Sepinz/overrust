//! Rule condition ordering (experimental `condition-order`).
//!
//! A rule's conditions are checked again and again, and in most game
//! modes checking them is most of the server's work (see `overrust cost`).
//! If the game stops at the first false condition, as most evaluators do,
//! the order matters: a cheap condition that is usually false should come
//! first. Conditions are pure values, so any order gives the same result;
//! only the work changes. The one exception is randomness: a rule whose
//! conditions draw random values keeps its order.
//!
//! The profile records, for each rule, how often each combination of
//! condition results came up, and each condition's average cost (every
//! condition is evaluated at every check while profiling, so the data does
//! not depend on the current order). From those the work of any order
//! follows exactly, correlations between conditions included. A rule's
//! order changes only when the new order is cheaper in the sum over the
//! scenarios and no more expensive in any one of them: a decision fitted
//! to one scenario cannot make another worse.
//!
//! Experimental because the benefit rests on the game stopping at the first
//! false condition (runtime calibration S12); the behaviour is the same
//! either way.

use crate::hoist::is_random;
use overrust_workshop::Program;
use overrust_workshop::sim::scenario::Scenario;
use overrust_workshop::sim::{ConditionModel, Profile};

/// Rules with more conditions are ordered greedily rather than exactly.
const EXACT_UP_TO: usize = 6;

/// Smallest saving worth a change, as a fraction of the rule's condition
/// work: below it the order is noise.
const MIN_GAIN: f64 = 0.02;

/// A better order for a rule's conditions: `order[k]` is the index of the
/// condition to check `k`-th, and `before` and `after` the values the
/// conditions cost over all the profiles, in the current order and in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reorder {
    pub rule: usize,
    pub order: Vec<usize>,
    pub before: f64,
    pub after: f64,
}

/// Every rule whose conditions every profile agrees are cheaper in another
/// order.
pub fn suggestions(p: &Program, profiles: &[Profile]) -> Vec<Reorder> {
    (0..p.rules.len())
        .filter_map(|ri| {
            if !reorderable(p, ri) {
                return None;
            }
            let n = p.rules[ri].conditions.len();
            let order = best_order(ri, n, profiles)?;
            let cost = costs(ri, n, profiles)?;
            let total =
                |o: &[usize]| -> f64 { profiles.iter().map(|pr| work(o, &cost, pr, ri)).sum() };
            let original: Vec<usize> = (0..n).collect();
            Some(Reorder {
                rule: ri,
                before: total(&original),
                after: total(&order),
                order,
            })
        })
        .collect()
}

/// Whether rule `ri`'s conditions may be put in another order: two to 32
/// of them (a pattern has a bit for each), none drawing random values, in
/// a rule that is not disabled. Only these rules' profiles are read.
pub fn reorderable(p: &Program, ri: usize) -> bool {
    let r = &p.rules[ri];
    (2..=32).contains(&r.conditions.len())
        && !r.disabled
        && !r.conditions.iter().any(|&c| is_random(p, c))
}

/// `--experimental condition-order`, decided over the time `overrust cost`
/// measures (`late::LONGEST` ticks, 60 s). Over the first seconds only, a
/// rule that a phase of the mode starts or ends looks otherwise than it
/// is: h11_arena's "Lobby" (`state == 0` holds only before the first round)
/// was ordered for its first 5 s and cost 14.9 % more over 60.
///
/// Only the checks the game makes cost anything: under the strict
/// on-change model (the simulator's default, check A19s), a rule whose
/// inputs keep their values is not checked again.
///
/// The profile is not handed on: hoisting decides as it does without the
/// flag. Given this profile it took its profile-guided path even where no
/// condition moved, and `streaks` had an element more.
///
/// Two outcomes change nothing, and say nothing (no pass reports what it
/// declined; `overrust explain` shows the flag saving nothing, and
/// docs/optimisation.md says why):
///
/// - a program too large to simulate for 60 s (the late profile's cap,
///   `late::MAX_RULE_TICKS`: about 266 rules that are not disabled) keeps
///   its order;
/// - a scenario whose run the simulator stops (on its tick budget, say) is
///   left out, as every profile-guided decision leaves it: the order must
///   pay in the others. With every run stopped, nothing moves.
pub(crate) fn run(prog: &mut Program, worlds: &[&'static Scenario]) {
    #[cfg(test)]
    if tests::FULL_PROFILE.load(std::sync::atomic::Ordering::SeqCst) {
        return run_on_full_profile(prog, worlds);
    }
    // Only the rules that may be reordered are profiled; with none, the
    // profile could change nothing.
    let read: Vec<bool> = (0..prog.rules.len())
        .map(|ri| reorderable(prog, ri))
        .collect();
    if !read.contains(&true) || !crate::late::whole_affordable(prog) {
        return;
    }
    let ps = crate::condition_profiles(prog, worlds, ConditionModel::OnChangeStrict, &read);
    order_conditions(prog, &ps);
}

/// [`run`] as it was before its profile was cut to what it reads: every
/// rule profiled with everything the simulator counts. The reference the
/// tests hold the cheaper profile to.
#[cfg(test)]
fn run_on_full_profile(prog: &mut Program, worlds: &[&'static Scenario]) {
    if !crate::late::whole_affordable(prog) {
        return;
    }
    let model = Some(ConditionModel::OnChangeStrict);
    let ps = crate::profile_scenarios(prog, worlds, true, model, false, crate::late::LONGEST);
    order_conditions(prog, &ps);
}

/// Reorders rule conditions where every profile agrees it saves work.
/// Returns how many rules changed.
pub fn order_conditions(p: &mut Program, profiles: &[Profile]) -> usize {
    let s = suggestions(p, profiles);
    for r in &s {
        let conds = p.rules[r.rule].conditions.clone();
        p.rules[r.rule].conditions = r.order.iter().map(|&i| conds[i]).collect();
    }
    s.len()
}

/// Average values per evaluation of each condition, pooled over profiles.
fn costs(ri: usize, n: usize, profiles: &[Profile]) -> Option<Vec<f64>> {
    let mut checks = vec![0u64; n];
    let mut values = vec![0u64; n];
    for pr in profiles {
        let st = pr.conditions.get(ri)?;
        for (i, s) in st.iter().enumerate().take(n) {
            checks[i] += s.checks;
            values[i] += s.values;
        }
    }
    if checks.contains(&0) {
        return None;
    }
    Some(
        checks
            .iter()
            .zip(&values)
            .map(|(&c, &v)| v as f64 / c as f64)
            .collect(),
    )
}

/// Work of an order over one profile's result patterns: each check costs
/// the conditions up to and including the first false one.
fn work(order: &[usize], cost: &[f64], pr: &Profile, ri: usize) -> f64 {
    let Some(pats) = pr.patterns.get(ri) else {
        return 0.0;
    };
    pats.iter()
        .map(|(&mask, &count)| {
            let mut w = 0.0;
            for &i in order {
                w += cost[i];
                if mask & (1 << i) == 0 {
                    break;
                }
            }
            w * count as f64
        })
        .sum()
}

fn best_order(ri: usize, n: usize, profiles: &[Profile]) -> Option<Vec<usize>> {
    let cost = costs(ri, n, profiles)?;
    let original: Vec<usize> = (0..n).collect();
    let total = |o: &[usize]| -> f64 { profiles.iter().map(|pr| work(o, &cost, pr, ri)).sum() };
    let base = total(&original);
    if base <= 0.0 {
        return None;
    }
    let candidate = if n <= EXACT_UP_TO {
        let mut best = (base, original.clone());
        permutations(n, &mut |o| {
            let t = total(o);
            if t < best.0 - 1e-9 {
                best = (t, o.to_vec());
            }
        });
        best.1
    } else {
        greedy(ri, n, &cost, profiles)
    };
    let gain = base - total(&candidate);
    let no_worse = profiles
        .iter()
        .all(|pr| work(&candidate, &cost, pr, ri) <= work(&original, &cost, pr, ri) + 1e-9);
    (candidate != original && gain > MIN_GAIN * base && no_worse).then_some(candidate)
}

/// Cheapest-per-falsehood first: the optimal order when conditions are
/// independent.
fn greedy(ri: usize, n: usize, cost: &[f64], profiles: &[Profile]) -> Vec<usize> {
    let mut falses = vec![0u64; n];
    let mut checks = vec![0u64; n];
    for pr in profiles {
        if let Some(st) = pr.conditions.get(ri) {
            for (i, s) in st.iter().enumerate().take(n) {
                falses[i] += s.falses;
                checks[i] += s.checks;
            }
        }
    }
    let key = |i: usize| {
        let q = falses[i] as f64 / checks[i].max(1) as f64;
        if q == 0.0 { f64::INFINITY } else { cost[i] / q }
    };
    let mut o: Vec<usize> = (0..n).collect();
    o.sort_by(|&a, &b| key(a).total_cmp(&key(b)).then(a.cmp(&b)));
    o
}

/// Calls `f` with every permutation of `0..n`, in lexicographic order.
fn permutations(n: usize, f: &mut dyn FnMut(&[usize])) {
    let mut o: Vec<usize> = (0..n).collect();
    loop {
        f(&o);
        // Next permutation.
        let Some(i) = (0..n.saturating_sub(1)).rev().find(|&i| o[i] < o[i + 1]) else {
            return;
        };
        let j = (i + 1..n).rev().find(|&j| o[j] > o[i]).unwrap_or(i);
        o.swap(i, j);
        o[i + 1..].reverse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Options, compile_str};
    use overrust_syntax::Diagnostics;
    use overrust_workshop::sim::scenario::ScenarioSet;
    use overrust_workshop::sim::{CondStat, scenario::SCENARIOS};
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Makes [`run`] take the full profile ([`run_on_full_profile`]).
    pub(super) static FULL_PROFILE: AtomicBool = AtomicBool::new(false);

    fn prof(stats: &[(u64, u64, u64)], pats: &[(u32, u64)]) -> Profile {
        Profile {
            conditions: vec![
                stats
                    .iter()
                    .map(|&(checks, values, falses)| CondStat {
                        checks,
                        values,
                        falses,
                    })
                    .collect(),
            ],
            patterns: vec![pats.iter().copied().collect::<BTreeMap<_, _>>()],
            ..Profile::default()
        }
    }

    #[test]
    fn a_cheap_condition_that_is_usually_false_goes_first() {
        // Condition 0 costs 20 values and is always true; condition 1 costs
        // 2 and is false 9 times in 10.
        let p = prof(&[(10, 200, 0), (10, 20, 9)], &[(0b01, 9), (0b11, 1)]);
        assert_eq!(best_order(0, 2, &[p]), Some(vec![1, 0]));
    }

    #[test]
    fn an_order_that_is_worse_in_one_scenario_is_kept() {
        // Scenario A: condition 1 usually false. Scenario B: condition 0
        // usually false, and both cost the same. Either order loses in one.
        let a = prof(&[(10, 50, 0), (10, 50, 9)], &[(0b01, 9), (0b11, 1)]);
        let b = prof(&[(10, 50, 9), (10, 50, 0)], &[(0b10, 9), (0b11, 1)]);
        assert_eq!(best_order(0, 2, &[a, b]), None);
    }

    #[test]
    fn permutations_are_all_visited() {
        let mut n = 0;
        permutations(4, &mut |_| n += 1);
        assert_eq!(n, 24);
    }

    /// Whether the condition-order build of the "busy" rule, after `rules`
    /// rules of filler, checks `gate == 1` first.
    fn gate_first(rules: usize) -> bool {
        // The player count is never above 100 but costs more than the
        // flag, which is always 0: the flag goes first.
        let mut src = String::from(
            r#"
            global gate: Number = 0;
            global cnt: Number = 0;
            rule "busy" on each_player(team: All, player: All)
                when count_of(all_players(Team::AllTeams)) * 2 > 100 + gate && gate == 1 {
                small_message(all_players(Team::AllTeams), "x");
            }
        "#,
        );
        for i in 0..rules {
            src.push_str(&format!("rule \"f{i}\" {{ cnt += {i}; }}\n"));
        }
        let opts = Options {
            experimental: crate::experimental::Experimental {
                condition_order: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let out = compile_str("t.ovr", &src, opts).0.output.expect("compiles");
        let conds = &out[out.find("conditions").expect("conditions")..];
        let gate = conds.find("== 1").expect("gate");
        // `Count Of(All Players)` is written `Number Of Players` (A12; the game's spelling, sitting 2026-12-06 row 2h).
        let count = conds.find("Number Of Players").expect("count");
        gate < count
    }

    #[test]
    fn the_compiler_reorders_where_the_profile_says_so() {
        assert!(gate_first(0));
        assert!(!SCENARIOS.is_empty());
    }

    #[test]
    fn a_program_too_large_to_simulate_for_60_s_keeps_its_order() {
        // 270 rules are over the late profile's cap (266 that run).
        assert!(gate_first(260));
        assert!(!gate_first(270));
    }

    /// condition-order takes its profiles under the strict on-change model;
    /// the counts and values (all hoisting and outlining read) must be the
    /// ones a plain profile gives.
    #[test]
    fn a_condition_model_changes_only_the_condition_statistics() {
        let mut fewer = Vec::new();
        for (name, src) in [
            ("streaks.ovr", include_str!("../../../examples/streaks.ovr")),
            ("v09.ovr", include_str!("../../../verify/v09.ovr")),
            (
                "koth.ovr",
                include_str!("../../../bench/modes/koth/koth.ovr"),
            ),
        ] {
            let c = compile_str(name, src, Options::default()).0;
            let mut d = Diagnostics::new();
            let p = overrust_workshop::parse_workshop(&c.output.unwrap(), 0, &mut d);
            let worlds = ScenarioSet::default().list();
            let plain = crate::profile_all(&p, &worlds, false, None);
            let strict =
                crate::profile_all(&p, &worlds, false, Some(ConditionModel::OnChangeStrict));
            for (a, b) in plain.iter().zip(&strict) {
                assert_eq!(a.counts, b.counts, "{name}");
                assert_eq!(a.low, b.low, "{name}");
                assert_eq!(a.values, b.values, "{name}");
                assert_eq!(a.seconds, b.seconds, "{name}");
                let checks =
                    |x: &Profile| -> u64 { x.conditions.iter().flatten().map(|c| c.checks).sum() };
                assert!(checks(b) <= checks(a), "{name}");
                if checks(b) < checks(a) {
                    fewer.push(name);
                }
            }
        }
        // The test would pass vacuously if the model changed nothing.
        assert!(!fewer.is_empty(), "the strict model skipped no check");
    }

    /// The output of `--experimental condition-order` is the same whether
    /// it decides from the full profile or from the condition profile it
    /// takes (`sim::profile_conditions`), on the in-repo programs; and the
    /// flag moves some condition, so the comparison is not vacuous.
    #[test]
    fn the_condition_profile_decides_as_the_full_profile() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        for dir in ["../../examples", "../../verify", "../../bench/modes/koth"] {
            let rd = std::fs::read_dir(root.join(dir)).expect("in-repo programs");
            files.extend(
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|e| e == "ovr")),
            );
        }
        files.sort();
        let flag = || Options {
            experimental: crate::experimental::Experimental {
                condition_order: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let (mut compared, mut moved, mut bad) = (0, 0, Vec::new());
        for f in &files {
            let src = std::fs::read_to_string(f).unwrap().replace("\r\n", "\n");
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            let Some(cheap) = compile_str(&name, &src, flag()).0.output else {
                continue;
            };
            FULL_PROFILE.store(true, Ordering::SeqCst);
            let full = compile_str(&name, &src, flag()).0.output;
            FULL_PROFILE.store(false, Ordering::SeqCst);
            let plain = compile_str(&name, &src, Options::default()).0.output;
            compared += 1;
            if full.as_deref() != Some(cheap.as_str()) {
                bad.push(name.clone());
            }
            if plain.as_deref() != Some(cheap.as_str()) {
                moved += 1;
            }
        }
        assert!(compared >= 10, "only {compared} programs compiled");
        assert!(moved > 0, "the flag changed no program");
        assert!(bad.is_empty(), "the profiles decide otherwise: {bad:?}");
    }
}
