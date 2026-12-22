//! The fitted price table `fitted-2026-12-13`: `fitted-2026-12` refitted
//! with the rows of the sitting that validated it.
//!
//! **Not validated.** The sitting of 2026-12-13 falsified the earlier
//! table's entity prices, and its rows are fitting data here: no
//! independent data has tested this table. It is experimental and a
//! secondary metric; the registered units stay the default and the
//! official measure.
//!
//! The fit (phase3/bench, `bench/ingame/load/fit/fit_1213.py`) is the
//! earlier one's method on 43 rows: 28 of the cost-model audit and 15 of
//! 2026-12-13. Weighted least squares, a 12.4% session (and paste) term on
//! every row, covariance inflated by chi2/dof (76.4 / 27 = 2.83). The bar
//! for promoting a table is 2, so this one is a *draft* too: the condition
//! rows carry 45% of chi2, the action and literal rows 25%.
//!
//! Revision 2 corrects revision 1 (never released): the session term is
//! taken of the fitted load, iterated, and no longer of the measured one,
//! which gave rows that read low more weight (value 0.0567, condition value
//! 0.192 then). Intervals are 3.18 s.d. ([`T3`]) instead of 1.96: the data
//! are four sittings, not 43 independent rows. With a whole sitting left
//! out, intervals made this way held 24 of its 26 predictable readings.
//!
//! What the data separate, and what they do not:
//!
//! * a create and the removal of what it made enter every row in equal
//!   numbers, so only a **pair** has a price, one per kind. A program that
//!   creates and never destroys is charged the whole pair less one destroy
//!   action: too much by whatever the removal costs;
//! * one destroy **action** has its own price ([`EXTRA_DESTROY`]), from
//!   destroys that find nothing and from one `Destroy All` in place of 8
//!   destroys. That it is the same for every kind, and for a destroy that
//!   removes something, is assumed;
//! * effects, beams, icons and in-world texts were measured at one dose, 4
//!   pairs a tick, HUD texts at 4 and 9. A price through the origin is not
//!   exact even there (the HUD rows differ by 13%), and every other rate is
//!   extrapolated ([`dose_note`]);
//! * effects, beams and icons come from one sitting, so how far their prices
//!   move between sittings is unknown;
//! * progress bars were never measured: counted, not priced;
//! * a condition with `Distance Between` on inputs that do not change is
//!   charged 0, and the game charged for it ([`UNDERESTIMATE`]);
//! * a condition that gives a player as a point is charged every check, not
//!   the registered on-change count, which misses it ([`CORRECTED`]). No row
//!   of the fit has such a condition, so no price depends on it.

use super::super::entity_work::{EntityKind, EntityWork};
use super::super::work::{Class, Work};
use super::fitted::{Basis, LoadEstimate, NOT_PRICED_REASONS as EARLIER, SESSION_SD};
use super::table::{Price, Zero};

/// The table's name, as `--prices` takes it.
pub const NAME: &str = "fitted-2026-12-13";

/// The table's version string.
pub const VERSION: &str =
    "fitted-2026-12-13 rev 2 (refit with the sitting of 2026-12-13, chi2/dof 2.83)";

/// The standing every report prints.
pub const STATUS: &str = "experimental, NOT VALIDATED on independent data: the sitting that falsified fitted-2026-12 is part of this fit";

/// Half an interval in standard deviations: t for 97.5% and the 3 degrees
/// of freedom of four sittings.
pub const T3: f64 = 3.18;

/// What the intervals are worth, as every report prints it.
pub const INTERVAL: &str = "+-3.18 s.d. (t for the four sittings behind the fit) for the PRICED classes only, from the fit's covariance and a 12.4% session term; with a whole sitting left out, intervals made this way held about 90% of its readings (24 of 26)";

/// What this table counts otherwise than the registered units.
pub const CORRECTED: &str = "a condition that gives a player where a point is taken (`Distance Between(Event Player, p)`) and reads nothing else that moves: this table charges every check, as for `Position Of`, where the registered on-change counts, kept as they are for comparability, miss that the player walks";

/// The work the table is known to charge too little for, after `N rules
/// have a condition with`.
pub const UNDERESTIMATE: &str = "`Distance Between` whose inputs count as unchanged, so this table charges them nothing between changes; in game 50 such rules added 3.1 load, and 5.9 and 6.9 with two distances each (about 1 load per 1000 distances a second if checked every tick; three readings, not a fitted price)";

const N: usize = 11;

/// Index of the destroy action's price in [`PRICED`].
pub const EXTRA_DESTROY: usize = 5;

/// The index in [`PRICED`] of each class with a price of its own.
const BY_CLASS: [(Class, usize); 5] = [
    (Class::Value, 0),
    (Class::ConditionValue, 1),
    (Class::CustomString, 2),
    (Class::Raycast, 3),
    (Class::ArrayElement, 4),
];

/// The index in [`PRICED`] of each measured kind's pair.
const BY_KIND: [(EntityKind, usize); 5] = [
    (EntityKind::HudText, 6),
    (EntityKind::InWorldText, 7),
    (EntityKind::Icon, 8),
    (EntityKind::Effect, 9),
    (EntityKind::Beam, 10),
];

const fn price(
    name: &'static str,
    beta: f64,
    sd: f64,
    basis: Basis,
    reason: &'static str,
    experiment: &'static str,
    session: &'static str,
) -> Price {
    Price {
        name,
        price: beta,
        low: beta - T3 * sd,
        high: beta + T3 * sd,
        basis,
        reason,
        experiment,
        session,
    }
}

/// The prices, load per 1000 occurrences a second, in [`COV`] order.
pub const PRICED: [Price; N] = [
    price(
        "value",
        0.0596519492033,
        0.00377435544974,
        Basis::Measured,
        "P:value is a direct probe, read in five pastes of three sittings; the class also holds literals, which may cost less than a read (a hypothesis for the next validation, not priced apart)",
        "P:value (anchor; every fitted row with values)",
        "S1 2026-12-01, S4 2026-12-12, S5 2026-12-13",
    ),
    price(
        "condition_value",
        0.241920000458,
        0.0219633629782,
        Basis::Inferred,
        "an average of what conditions read: single rows give 0.25 to 0.35 for Total Time Elapsed, 0.17 for changing globals and 0.14 for Position Of; these rows do not fit (residuals up to 3.6 s.d.)",
        "P:condition_value, L2:condition_value_5/21, A19n, S14, P:condition_check",
        "S1 2026-12-01, S3 2026-12-09",
    ),
    price(
        "custom_string",
        0.372503314298,
        0.149331504665,
        Basis::Inferred,
        "a surcharge over the values it carries, from one shared P:custom_string row",
        "P:custom_string (one row)",
        "S1 2026-12-01",
    ),
    price(
        "raycast",
        0.681740253984,
        0.215156549715,
        Basis::Inferred,
        "a surcharge over the values it carries, from one shared P:raycast row",
        "P:raycast (one row)",
        "S1 2026-12-01",
    ),
    price(
        "array_element",
        0.0406866231159,
        0.0251255277885,
        Basis::Inferred,
        "a surcharge net of its values, fitted with the O6 and O9 pattern rows",
        "P:array_element, O6, O9",
        "S1 2026-12-01, S1b",
    ),
    price(
        "extra_destroy",
        4.90077968292,
        1.26327223425,
        Basis::Measured,
        "a destroy action beyond one per create: HUD destroys that find nothing, and one Destroy All In-World Text for 8 destroys; both from one sitting; assumed the same for every kind and whatever it finds",
        "V:hud_dh, V:iwt_dall",
        "S5 2026-12-13",
    ),
    price(
        "hud_text_pair",
        38.5806890384,
        4.92439163339,
        Basis::Measured,
        "create plus destroy at 4 and 9 a tick (42.6 at 4, 37.6 and 40.2 at 9); only the pair is measured, create and removal are not separated",
        "P:entity_pair, V:hud4, V:hud9",
        "S1 2026-12-01, S5 2026-12-13",
    ),
    price(
        "in_world_text_pair",
        36.8119138875,
        8.33450645723,
        Basis::Measured,
        "create plus destroy at 4 a tick, one row of one sitting: its spread between sittings is unknown; only the pair is measured, create and removal are not separated",
        "V:iwt4",
        "S5 2026-12-13",
    ),
    price(
        "icon_pair",
        39.242328897,
        8.73996659447,
        Basis::Measured,
        "create plus destroy at 4 a tick, one row of one sitting: its spread between sittings is unknown; only the pair is measured, create and removal are not separated",
        "V:icon4",
        "S5 2026-12-13",
    ),
    price(
        "effect_pair",
        169.9423289,
        35.6875402995,
        Basis::Measured,
        "create plus destroy at 4 a tick, one row of one sitting: its spread between sittings is unknown; only the pair is measured, create and removal are not separated",
        "V:effect4",
        "S5 2026-12-13",
    ),
    price(
        "beam_pair",
        176.163373049,
        37.0190204734,
        Basis::Measured,
        "create plus destroy at 4 a tick, one row of one sitting: its spread between sittings is unknown; only the pair is measured, create and removal are not separated",
        "V:beam4",
        "S5 2026-12-13",
    ),
];

/// Covariance of [`PRICED`], inflated by chi2/dof.
const COV: [[f64; N]; N] = [
    [
        1.4245759061e-05,
        -3.08634375147e-09,
        -5.6983036244e-05,
        -7.12287953049e-05,
        -2.41820340856e-05,
        -1.23705852002e-05,
        -0.000208023273571,
        -0.000179531755449,
        -0.000151040237327,
        -0.000151040237332,
        -0.00019377751451,
    ],
    [
        -3.08634375147e-09,
        0.00048238931331,
        1.23453750078e-08,
        1.54317187653e-08,
        4.29650453552e-09,
        5.75733747192e-09,
        5.12227437096e-08,
        4.50500475988e-08,
        3.88773682441e-08,
        3.88773801982e-08,
        4.81364041164e-08,
    ],
    [
        -5.6983036244e-05,
        1.23453750078e-08,
        0.0222998982855,
        0.000284915181227,
        9.67281363423e-05,
        4.94823407988e-05,
        -0.0212398730462,
        -0.0213538391188,
        0.000604160949303,
        0.000604160948952,
        0.000775110058038,
    ],
    [
        -7.12287953049e-05,
        1.54317187653e-08,
        0.000284915181227,
        0.0462923408851,
        0.000120910170428,
        6.18529259967e-05,
        0.00104011636785,
        0.000897658777148,
        0.000755201186655,
        0.000755201186656,
        0.000968887572551,
    ],
    [
        -2.41820340856e-05,
        4.29650453552e-09,
        9.67281363423e-05,
        0.000120910170428,
        0.000631292146652,
        1.60630185979e-05,
        0.000343245581417,
        0.000294881513245,
        0.000246517445075,
        0.000246517445084,
        0.000319063547332,
    ],
    [
        -1.23705852002e-05,
        5.75733747192e-09,
        4.94823407988e-05,
        6.18529259967e-05,
        1.60630185979e-05,
        1.59585673784,
        0.000212871437015,
        0.000188130266616,
        0.000163389096299,
        0.000163389115069,
        0.000200500852076,
    ],
    [
        -0.000208023273571,
        5.12227437096e-08,
        -0.0212398730462,
        0.00104011636785,
        0.000343245581417,
        0.000212871437015,
        24.249632959,
        0.0247580339124,
        0.00227002124838,
        0.00227002152082,
        0.00289409107033,
    ],
    [
        -0.000179531755449,
        4.50500475988e-08,
        -0.0213538391188,
        0.000897658777148,
        0.000294881513245,
        0.000188130266616,
        0.0247580339124,
        69.4639978857,
        0.00196794077486,
        0.00196794117842,
        0.00250653604126,
    ],
    [
        -0.000151040237327,
        3.88773682441e-08,
        0.000604160949303,
        0.000755201186655,
        0.000246517445075,
        0.000163389096299,
        0.00227002124838,
        0.00196794077486,
        76.3870160725,
        0.00166586047929,
        0.0021189810105,
    ],
    [
        -0.000151040237332,
        3.88773801982e-08,
        0.000604160948952,
        0.000755201186656,
        0.000246517445084,
        0.000163389115069,
        0.00227002152082,
        0.00196794117842,
        0.00166586047929,
        1273.60053263,
        0.00211898127886,
    ],
    [
        -0.00019377751451,
        4.81364041164e-08,
        0.000775110058038,
        0.000968887572551,
        0.000319063547332,
        0.000200500852076,
        0.00289409107033,
        0.00250653604126,
        0.0021189810105,
        0.00211898127886,
        1370.40787681,
    ],
];

/// The classes the estimate counts as 0, with the fit's bounds ([`T3`]).
pub const ASSUMED_ZERO: [(Class, Zero); 5] = [
    (
        Class::Action,
        Zero {
            name: "action",
            low: -0.0122368705342,
            high: 0.0137365323332,
            fit: "+0.01 values [-0.21, +0.23]",
            basis: Basis::Inferred,
            reason: "about 0 beyond its values in all four action experiments of 2026-12-13, where the registered units weigh it 4 values; its literals and reads are not separated",
            experiment: "P:action, L2:action_value, V:act_vm, V:act_rm, V:act_lit1000, V:act_lit3000",
            session: "S1, S3, S5",
        },
    ),
    (
        Class::ConditionCheck,
        Zero {
            name: "condition_check",
            low: -0.28063267088,
            high: 0.36174059396,
            fit: "+0.68 values [-4.70, +6.06]",
            basis: Basis::Unmeasured,
            reason: "never measured alone; confounded with condition values",
            experiment: "P:condition_check, L2:checks_values (confounded with condition values)",
            session: "S1, S3",
        },
    ),
    (
        Class::CallSubroutine,
        Zero {
            name: "call_subroutine",
            low: -0.0416957857399,
            high: 0.0651961239409,
            fit: "+0.20 values [-0.70, +1.09]",
            basis: Basis::Unmeasured,
            reason: "the one probe is consistent with 0; one session",
            experiment: "P:call_subroutine",
            session: "S1",
        },
    ),
    (
        Class::StartRule,
        Zero {
            name: "start_rule",
            low: -0.179472380344,
            high: 0.0286688201388,
            fit: "-1.26 values [-3.01, +0.48]",
            basis: Basis::Unmeasured,
            reason: "the one probe's fit is negative, which is a misfit (nothing costs less than 0); one session",
            experiment: "P:start_rule",
            session: "S1",
        },
    ),
    (
        Class::Reevaluation,
        Zero {
            name: "reevaluation",
            low: -0.0154939431549,
            high: 0.00673999502261,
            fit: "-0.07 values [-0.26, +0.11]",
            basis: Basis::Unmeasured,
            reason: "one session, an upper bound only",
            experiment: "P:reevaluation (one session)",
            session: "S3",
        },
    ),
];

/// The estimate for work done over `seconds`.
pub fn estimate(work: &Work, entities: &EntityWork, seconds: f64) -> LoadEstimate {
    let per = 1.0 / seconds.max(1e-9) / 1000.0;
    let mut e = LoadEstimate::default();
    let mut g = [0.0f64; N];
    for (c, i) in BY_CLASS {
        g[i] = work.get(c) as f64 * per;
    }
    for (k, i) in BY_KIND {
        let (made, gone) = (entities.creates(k) as f64, entities.destroys(k) as f64);
        g[i] = made * per;
        // Summed over the kinds: Destroy Effect destroys beams too.
        g[EXTRA_DESTROY] += (gone - made) * per;
    }
    e.load = g.iter().zip(&PRICED).map(|(k, p)| k * p.price).sum();
    let (mut widen_lo, mut widen_hi) = (0.0f64, 0.0f64);
    for (c, z) in ASSUMED_ZERO {
        let n = work.get(c);
        widen_lo += n as f64 * per * z.low.min(0.0);
        widen_hi += n as f64 * per * z.high.max(0.0);
        e.assumed_zero.push((z.name, n));
    }
    let bars = EntityKind::ProgressBar;
    e.not_priced = vec![
        ("nearest_walkable", work.get(Class::NearestWalkable)),
        ("progress_bar_create", entities.creates(bars)),
        ("progress_bar_destroy", entities.destroys(bars)),
    ];
    let mut var = 0.0;
    for i in 0..N {
        for j in 0..N {
            var += g[i] * g[j] * COV[i][j];
        }
    }
    e.intervals(var, SESSION_SD, T3, (widen_lo, widen_hi));
    e
}

/// Pairs a second the prices were measured at: 4 a tick, and for HUD
/// texts up to 9.
fn measured_range(k: EntityKind) -> (f64, f64) {
    let top = if k == EntityKind::HudText { 9.0 } else { 4.0 };
    (4.0 * 62.5, top * 62.5)
}

/// The kinds a run creates, each with its rate, and whether that rate is
/// outside the measured one; `None` without a priced entity.
pub fn dose_note(entities: &EntityWork, seconds: f64) -> Option<String> {
    let notes: Vec<String> = BY_KIND
        .iter()
        .filter(|(k, _)| entities.creates(*k) > 0)
        .map(|&(k, i)| {
            let rate = entities.creates(k) as f64 / seconds.max(1e-9);
            let (lo, hi) = measured_range(k);
            // A loop's first and last tick leave the rate a little off.
            let flag = if rate >= 0.9 * lo && rate <= 1.1 * hi {
                String::new()
            } else if lo == hi {
                format!(" EXTRAPOLATED (measured at {lo:.0}/s only)")
            } else {
                format!(" EXTRAPOLATED (measured at {lo:.0} to {hi:.0}/s)")
            };
            format!("{} {rate:.1}/s{flag}", PRICED[i].name)
        })
        .collect();
    let gone: u64 = BY_KIND.iter().map(|&(k, _)| entities.destroys(k)).sum();
    let gone = gone as f64 / seconds.max(1e-9);
    (!notes.is_empty()).then(|| format!("{}; destroy actions {gone:.1}/s", notes.join(", ")))
}

/// Why a class or count has no price.
pub const NOT_PRICED_REASONS: [(&str, &str); 5] = [
    EARLIER[0],
    (
        "progress_bar",
        "never measured: creates and destroys are counted, only their values are priced",
    ),
    EARLIER[1],
    EARLIER[2],
    EARLIER[3],
];

#[cfg(test)]
mod tests {
    use super::super::super::entity_work::ENTITY_KINDS;
    use super::super::super::work::CLASSES;
    use super::*;

    /// The estimate for a tick's work.
    fn per_tick(work: &[(Class, u64)], entities: EntityWork) -> LoadEstimate {
        let mut w = Work::default();
        for &(c, n) in work {
            w.set(c, n);
        }
        estimate(&w, &entities, 1.0 / 62.5)
    }

    fn pairs(k: EntityKind, n: u64) -> EntityWork {
        EntityWork::default().with(k, n, n)
    }

    #[test]
    fn the_table_reproduces_the_fit() {
        // fit_1213.py's fitted values of its rows.
        let text = |v, n| vec![(Class::Value, v), (Class::CustomString, n)];
        for (work, entities, want) in [
            (text(3200, 0), EntityWork::default(), 11.93),
            (text(76, 4), pairs(EntityKind::HudText, 4), 10.02),
            (text(171, 9), pairs(EntityKind::HudText, 9), 22.55),
            (text(68, 4), pairs(EntityKind::InWorldText, 4), 9.55),
            (text(44, 0), pairs(EntityKind::Icon, 4), 9.97),
            (text(44, 0), pairs(EntityKind::Effect, 4), 42.65),
            (text(56, 0), pairs(EntityKind::Beam, 4), 44.25),
        ] {
            let e = per_tick(&work, entities);
            assert!((e.load - want).abs() < 0.011, "{} for {want}", e.load);
        }
    }

    #[test]
    fn the_covariance_gives_the_intervals() {
        for (i, p) in PRICED.iter().enumerate() {
            let half = (p.high - p.low) / 2.0;
            let want = T3 * COV[i][i].sqrt();
            assert!((half - want).abs() < 1e-6 * want, "{}", p.name);
            assert!(!p.reason.is_empty() && !p.experiment.is_empty());
            for j in 0..N {
                assert_eq!(COV[i][j], COV[j][i], "{i} {j}");
            }
        }
    }

    #[test]
    fn every_class_is_priced_assumed_zero_not_priced_or_split_by_kind() {
        for c in CLASSES {
            let priced = BY_CLASS.iter().any(|(b, _)| *b == c);
            let zero = ASSUMED_ZERO.iter().any(|(z, _)| *z == c);
            let other = matches!(
                c,
                Class::NearestWalkable | Class::EntityCreate | Class::EntityDestroy
            );
            let n = [priced, zero, other].iter().filter(|x| **x).count();
            assert_eq!(n, 1, "{}", c.name());
        }
        for (c, z) in ASSUMED_ZERO {
            assert_eq!(c.name(), z.name);
        }
        for (c, i) in BY_CLASS {
            assert_eq!(c.name(), PRICED[i].name);
        }
        for k in ENTITY_KINDS {
            let priced = BY_KIND.iter().any(|(b, _)| *b == k);
            assert_eq!(priced, k != EntityKind::ProgressBar);
        }
    }

    #[test]
    fn a_destroy_costs_the_same_beyond_or_short_of_the_pairs() {
        let hud = |made, gone| {
            let e = EntityWork::default().with(EntityKind::HudText, made, gone);
            per_tick(&[], e).load
        };
        let d = PRICED[EXTRA_DESTROY].price * 62.5 / 1000.0;
        // V:hud_dh: 7 more destroys. V:iwt_dall: one for 8.
        assert!((hud(1, 8) - hud(1, 1) - 7.0 * d).abs() < 1e-9);
        assert!((hud(8, 8) - hud(8, 1) - 7.0 * d).abs() < 1e-9);
    }

    #[test]
    fn beams_are_destroyed_by_destroy_effect() {
        let e = EntityWork::default()
            .with(EntityKind::Beam, 4, 0)
            .with(EntityKind::Effect, 0, 4);
        let want = 4.0 * PRICED[10].price * 62.5 / 1000.0;
        assert!((per_tick(&[], e).load - want).abs() < 1e-9);
    }

    #[test]
    fn progress_bars_are_counted_and_not_priced() {
        let e = per_tick(&[], pairs(EntityKind::ProgressBar, 4));
        assert_eq!(e.load, 0.0);
        assert!(e.not_priced.contains(&("progress_bar_create", 4)));
        assert!(e.not_priced.contains(&("progress_bar_destroy", 4)));
    }

    #[test]
    fn the_second_interval_adds_the_assumed_zero_bounds() {
        let e = per_tick(
            &[(Class::Value, 3200), (Class::Action, 1000)],
            EntityWork::default(),
        );
        assert!(e.low < e.fit_low && e.fit_high < e.high);
        let z = ASSUMED_ZERO[0].1;
        assert!((e.bound_high - e.high - 62.5 * z.high).abs() < 1e-9);
        assert!((e.low - e.bound_low + 62.5 * z.low).abs() < 1e-9);
    }

    #[test]
    fn a_rate_outside_the_measured_doses_is_named() {
        assert_eq!(dose_note(&EntityWork::default(), 1.0), None);
        let at = |k, n| dose_note(&pairs(k, n), 1.0).unwrap();
        assert!(!at(EntityKind::HudText, 500).contains("EXTRAPOLATED"));
        assert!(at(EntityKind::HudText, 10).contains("EXTRAPOLATED"));
        assert!(at(EntityKind::Effect, 500).contains("EXTRAPOLATED"));
        assert!(!at(EntityKind::Effect, 250).contains("EXTRAPOLATED"));
    }
}
