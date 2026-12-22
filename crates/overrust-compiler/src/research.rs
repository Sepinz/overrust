//! Research aid, not part of the compiler's path or the CLI: the work of a
//! program at every mark of one long run in each scenario, which the
//! `size_work` example prints for two builds side by side (the default
//! goal's and the size goal's, say).
//!
//! The size goal keeps no bound on the work it adds (docs/optimisation.md);
//! this is how a build's work over a long run is measured for the record
//! (to 300 s, say, the run an earlier branch, phase3/m3a-subs, checked in
//! its compile path; no compile path here measures work). A
//! program's work at mark `T` is its work units over the first `T`
//! seconds, per second: an action 1, a value outside rule conditions a
//! quarter (`sim::TICK_UNITS`), the counts `sim::Mark` keeps. The values of
//! rule conditions are left out of the marks: the simulator counts them
//! under its condition models at the end of a run only, which each run
//! gives as well (`Run::strict`, the figure `overrust cost` reports).
//!
//! The scenarios are the default set (`Options::scenarios`), and the
//! `bots` world where the program makes dummy bots (Session 2's SA-1): the
//! standard worlds ignore `Create Dummy Bot`, so a bot's each-player rules
//! would go unmeasured.

use overrust_workshop::Program;
use overrust_workshop::ir::Stmt;
use overrust_workshop::sim::scenario::Scenario;
use overrust_workshop::sim::{
    Class, ConditionModel, Mark, TICK, TICK_UNITS, profile_counts_on_change_marked,
};

/// One scenario's run of a program.
#[derive(Clone, Debug)]
pub struct Run {
    pub scenario: &'static str,
    /// Whether a simulator cap clipped the run: its marks after the clip
    /// are not the program's, and [`summed`] leaves it out.
    pub clipped: bool,
    /// Per mark, the simulated seconds and the work units a second over
    /// them.
    pub marks: Vec<(f64, f64)>,
    /// The work units a second over the whole run as `overrust cost`
    /// counts them under its default (on-change-strict) model, the values
    /// of rule conditions included; `None` where the model has no rate.
    pub strict: Option<f64>,
}

/// The scenarios `p` is measured in: the default set, and `bots` where it
/// makes dummy bots.
pub fn scenarios(p: &Program) -> Vec<&'static Scenario> {
    let mut list = crate::Options::default().scenarios.list();
    if makes_bots(p) && !list.iter().any(|s| s.bots) {
        list.extend(overrust_workshop::sim::scenario::by_name("bots"));
    }
    list
}

/// Whether `p` has an enabled `Create Dummy Bot` action.
pub fn makes_bots(p: &Program) -> bool {
    let Some(create) = overrust_catalog::catalog().action_by_ident("create_dummy_bot") else {
        return false;
    };
    fn any(b: &[Stmt], create: overrust_catalog::ActionId) -> bool {
        b.iter().any(|s| match s {
            Stmt::Action { id, disabled, .. } => !*disabled && *id == create,
            Stmt::If {
                then, elifs, els, ..
            } => {
                any(then, create)
                    || elifs.iter().any(|(_, x)| any(x, create))
                    || els.as_deref().is_some_and(|x| any(x, create))
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => any(body, create),
        })
    }
    p.rules.iter().any(|r| any(&r.actions, create))
}

/// Runs `p` for `seconds` in each of `list`, with a mark every
/// `mark_seconds`, one thread per scenario.
pub fn runs(p: &Program, list: &[&'static Scenario], seconds: f64, mark_seconds: f64) -> Vec<Run> {
    let ticks = (seconds / TICK).round() as u32;
    let every = ((mark_seconds / TICK).round() as u32).max(1);
    std::thread::scope(|sc| {
        let hs: Vec<_> = (list.iter())
            .map(|&s| {
                std::thread::Builder::new()
                    .stack_size(crate::STACK_SIZE)
                    .spawn_scoped(sc, move || one(p, s, ticks, every))
                    .map_err(|_| s)
            })
            .collect();
        (hs.into_iter())
            .map(|h| match h {
                Ok(h) => crate::scoped::joined(h),
                Err(s) => one(p, s, ticks, every),
            })
            .collect()
    })
}

fn one(p: &Program, s: &'static Scenario, ticks: u32, every: u32) -> Run {
    let cfg = s.config_for_decisions(ticks);
    let (outcome, profile, marks) = profile_counts_on_change_marked(p, &cfg, every);
    let strict = (outcome.cost.classes(ConditionModel::OnChangeStrict)).map(|w| {
        let units = TICK_UNITS.0 * w.get(Class::Action) as f64
            + TICK_UNITS.1 * (w.get(Class::Value) + w.get(Class::ConditionValue)) as f64;
        units / profile.seconds.max(1e-9)
    });
    Run {
        scenario: s.name,
        clipped: outcome.clip.is_some(),
        marks: marks.iter().map(rate).collect(),
        strict,
    }
}

/// A mark's seconds and work units a second.
fn rate(m: &Mark) -> (f64, f64) {
    let secs = f64::from(m.ticks) * TICK;
    let units = TICK_UNITS.0 * m.actions as f64 + TICK_UNITS.1 * m.values as f64;
    (secs, units / secs.max(1e-9))
}

/// Per mark, the work a second summed over the scenarios that clipped in
/// neither `a` nor `b` (runs of the same scenarios, in order): the seconds,
/// `a`'s, `b`'s.
pub fn summed(a: &[Run], b: &[Run]) -> Vec<(f64, f64, f64)> {
    let both: Vec<(&Run, &Run)> = (a.iter().zip(b))
        .filter(|(x, y)| !x.clipped && !y.clipped)
        .collect();
    let n = both
        .iter()
        .map(|(x, y)| x.marks.len().min(y.marks.len()))
        .min();
    (0..n.unwrap_or(0))
        .map(|k| {
            let t = both[0].0.marks[k].0;
            let sa = both.iter().map(|(x, _)| x.marks[k].1).sum();
            let sb = both.iter().map(|(_, y)| y.marks[k].1).sum();
            (t, sa, sb)
        })
        .collect()
}

/// What `cmp-ord` does with each ordered comparison of `p` with 0: how many
/// it writes with `Null` (`written`), how many it leaves for the form of a
/// rule's condition alone (`unread_condition`), and how many it refuses,
/// by the reason the other operand is not proved a number (`refused_..`).
pub fn ordered_zeros(mut p: Program) -> Vec<(String, u32)> {
    let r = crate::cmpord::run(&mut p);
    let mut out = vec![
        ("written".to_string(), r.written),
        ("unread_condition".to_string(), r.unread_condition),
        ("refused".to_string(), r.refused.values().sum()),
    ];
    out.extend(
        r.refused
            .iter()
            .map(|(why, n)| (format!("refused_{}", why.label()), *n)),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_syntax::Diagnostics;

    fn program(src: &str) -> Program {
        let out = (crate::compile_str("t.ovr", src, crate::Options::default())
            .0
            .output)
            .expect("compiles");
        let mut d = Diagnostics::new();
        overrust_workshop::parse_workshop(&out, 0, &mut d)
    }

    #[test]
    fn a_steady_rule_works_at_one_rate_at_every_mark() {
        // Two actions every tick (a set and the wait), from the first.
        let p =
            program("global n: Number = 0;\nrule \"busy\" { while true { n += 1; wait(0.016); } }");
        let list = scenarios(&p);
        assert!(!list.iter().any(|s| s.bots));
        // 250 ticks, a mark every 63 (1.008 s): three marks.
        let runs = runs(&p, &list, 4.0, 1.0);
        assert_eq!(runs.len(), list.len());
        for r in &runs {
            assert!(!r.clipped);
            assert_eq!(r.marks.len(), 3, "{r:?}");
            let first = r.marks[0].1;
            assert!(first > 0.0);
            for (k, &(t, w)) in r.marks.iter().enumerate() {
                assert!((t - 63.0 * TICK * (k + 1) as f64).abs() < 1e-9, "{t}");
                assert!((w - first).abs() <= 0.05 * first, "{w} against {first}");
            }
        }
        // A build against itself: the same at every mark.
        for (_, a, b) in summed(&runs, &runs) {
            assert_eq!(a, b);
        }
        // The whole run under the condition model counts the marks' work
        // and the conditions' values: never less.
        for r in &runs {
            let end = r.strict.expect("a rate");
            assert!(
                end + 1e-9 >= r.marks[2].1 * 0.95,
                "{end} against {:?}",
                r.marks
            );
        }
    }

    #[test]
    fn a_program_that_makes_bots_is_measured_in_the_bots_world() {
        let p = program(
            "rule \"bot\" { create_dummy_bot(Hero::Ana, Team::Team1, 5, vector(0, 0, 0), vector(0, 0, 1)); }",
        );
        assert!(makes_bots(&p));
        assert!(scenarios(&p).iter().any(|s| s.bots));
        let none = program("global n: Number = 0;\nrule \"r\" { n = 1; }");
        assert!(!makes_bots(&none));
    }

    #[test]
    fn a_clipped_scenario_is_left_out_of_the_sum() {
        let run = |clipped, w| Run {
            scenario: "x",
            clipped,
            marks: vec![(10.0, w)],
            strict: Some(w),
        };
        let a = [run(false, 2.0), run(true, 100.0)];
        let b = [run(false, 3.0), run(false, 1.0)];
        assert_eq!(summed(&a, &b), vec![(10.0, 2.0, 3.0)]);
    }
}
