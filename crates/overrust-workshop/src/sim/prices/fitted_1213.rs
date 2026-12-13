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
//! every row, covariance inflated by chi2/dof (87.6 / 27 = 3.24). The bar
//! for promoting a table is 2, so this one is a *draft* too: the condition
//! rows still do not fit.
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
//!   exact even there (the HUD rows reject it), and every other rate is
//!   extrapolated ([`dose_note`]);
//! * progress bars were never measured: counted, not priced.

use super::super::entity_work::{EntityKind, EntityWork};
use super::super::work::{Class, Work};
use super::fitted::{Basis, LoadEstimate, NOT_PRICED_REASONS as EARLIER, SESSION_SD};
use super::table::{Price, Zero};

/// The table's name, as `--prices` takes it.
pub const NAME: &str = "fitted-2026-12-13";

/// The table's version string.
pub const VERSION: &str =
    "fitted-2026-12-13 rev 1 (refit with the sitting of 2026-12-13, chi2/dof 3.24)";

/// The standing every report prints.
pub const STATUS: &str = "experimental, NOT VALIDATED on independent data: the sitting that falsified fitted-2026-12 is part of this fit";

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
        low: beta - 1.96 * sd,
        high: beta + 1.96 * sd,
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
        0.0566579516713,
        0.00397624998984,
        Basis::Measured,
        "P:value is a direct probe, read in five pastes of three sittings; the class also holds literals, which the action rows put at about 0.6 of a read",
        "P:value (anchor; every fitted row with values)",
        "S1 2026-12-01, S4 2026-12-12, S5 2026-12-13",
    ),
    price(
        "condition_value",
        0.191672180134,
        0.0202960064757,
        Basis::Inferred,
        "fitted jointly with checks and Total Time Elapsed reads in rows that mix them, and these rows do not fit (residuals up to 3.6 s.d.)",
        "P:condition_value, L2:condition_value_5/21, A19n, S14, P:condition_check",
        "S1 2026-12-01, S3 2026-12-09",
    ),
    price(
        "custom_string",
        0.384479304426,
        0.159876403484,
        Basis::Inferred,
        "a surcharge over the values it carries, from one shared P:custom_string row",
        "P:custom_string (one row)",
        "S1 2026-12-01",
    ),
    price(
        "raycast",
        0.696710241643,
        0.230358953613,
        Basis::Inferred,
        "a surcharge over the values it carries, from one shared P:raycast row",
        "P:raycast (one row)",
        "S1 2026-12-01",
    ),
    price(
        "array_element",
        0.0457425399283,
        0.0279206223961,
        Basis::Inferred,
        "a surcharge net of its values, fitted with the O6 and O9 pattern rows",
        "P:array_element, O6, O9",
        "S1 2026-12-01, S1b",
    ),
    price(
        "extra_destroy",
        4.88750372167,
        1.35429384749,
        Basis::Measured,
        "a destroy action beyond one per create: HUD destroys that find nothing, and one Destroy All In-World Text for 8 destroys; assumed the same for every kind and whatever it finds",
        "V:hud_dh, V:iwt_dall",
        "S5 2026-12-13",
    ),
    price(
        "hud_text_pair",
        38.4373311368,
        5.24854376053,
        Basis::Measured,
        "create plus destroy at 4 and 9 a tick, not linear even there (42.6 at 4, 37.6 and 40.2 at 9); only the pair is measured, create and removal are not separated",
        "P:entity_pair, V:hud4, V:hud9",
        "S1 2026-12-01, S5 2026-12-13",
    ),
    price(
        "in_world_text_pair",
        36.8557756026,
        8.92449170844,
        Basis::Measured,
        "create plus destroy at 4 a tick, one row; only the pair is measured, create and removal are not separated",
        "V:iwt4",
        "S5 2026-12-13",
    ),
    price(
        "icon_pair",
        39.280202617,
        9.35865656108,
        Basis::Measured,
        "create plus destroy at 4 a tick, one row; only the pair is measured, create and removal are not separated",
        "V:icon4",
        "S5 2026-12-13",
    ),
    price(
        "effect_pair",
        169.980202617,
        38.2138388909,
        Basis::Measured,
        "create plus destroy at 4 a tick, one row; only the pair is measured, create and removal are not separated",
        "V:effect4",
        "S5 2026-12-13",
    ),
    price(
        "beam_pair",
        176.210228762,
        39.639573121,
        Basis::Measured,
        "create plus destroy at 4 a tick, one row; only the pair is measured, create and removal are not separated",
        "V:beam4",
        "S5 2026-12-13",
    ),
];

/// Covariance of [`PRICED`], inflated by chi2/dof.
const COV: [[f64; N]; N] = [
    [
        1.58105639817e-05,
        -4.68750554637e-09,
        -6.32422559267e-05,
        -7.90528199084e-05,
        -2.82842255536e-05,
        -1.21929433915e-05,
        -0.000227686411536,
        -0.000196065283573,
        -0.000164444155609,
        -0.000164444155609,
        -0.000211875847554,
    ],
    [
        -4.68750554637e-09,
        0.000411927878862,
        1.87500221862e-08,
        2.34375277234e-08,
        7.1127251253e-09,
        8.24400976705e-09,
        7.67624227061e-08,
        6.73874109275e-08,
        5.80124023731e-08,
        5.80123898175e-08,
        7.20749066286e-08,
    ],
    [
        -6.32422559267e-05,
        1.87500221862e-08,
        0.0255604643909,
        0.000316211279634,
        0.000113136902214,
        4.87717735653e-05,
        -0.0243967497211,
        -0.0245232342329,
        0.000657776622438,
        0.000657776622411,
        0.000847503390212,
    ],
    [
        -7.90528199084e-05,
        2.34375277234e-08,
        0.000316211279634,
        0.0530652475098,
        0.000141421127768,
        6.09647169545e-05,
        0.00113843205768,
        0.000980326417948,
        0.000822220778049,
        0.000822220778045,
        0.00105937923777,
    ],
    [
        -2.82842255536e-05,
        7.1127251253e-09,
        0.000113136902214,
        0.000141421127768,
        0.000779561154985,
        1.73738429742e-05,
        0.000398441093972,
        0.000341872642865,
        0.000285304191757,
        0.000285304191757,
        0.000370156868418,
    ],
    [
        -1.21929433915e-05,
        8.24400976705e-09,
        4.87717735653e-05,
        6.09647169545e-05,
        1.73738429742e-05,
        1.83411182536,
        0.00020787123491,
        0.000183485348854,
        0.000159099461441,
        0.000159099462072,
        0.000195678291836,
    ],
    [
        -0.000227686411536,
        7.67624227061e-08,
        -0.0243967497211,
        0.00113843205768,
        0.000398441093972,
        0.00020787123491,
        27.5472116062,
        0.0281955763578,
        0.00243270813121,
        0.00243270816316,
        0.00311576737041,
    ],
    [
        -0.000196065283573,
        6.73874109275e-08,
        -0.0245232342329,
        0.000980326417948,
        0.000341872642865,
        0.000183485348854,
        0.0281955763578,
        79.6465522541,
        0.00210381981935,
        0.00210381980443,
        0.00269201567364,
    ],
    [
        -0.000164444155609,
        5.80124023731e-08,
        0.000657776622438,
        0.000822220778049,
        0.000285304191757,
        0.000159099461441,
        0.00243270813121,
        0.00210381981935,
        87.5844526282,
        0.00177493142936,
        0.00226826397735,
    ],
    [
        -0.000164444155609,
        5.80123898175e-08,
        0.000657776622411,
        0.000822220778045,
        0.000285304191757,
        0.000159099462072,
        0.00243270816316,
        0.00210381980443,
        0.00177493142936,
        1460.29748278,
        0.00226826399601,
    ],
    [
        -0.000211875847554,
        7.20749066286e-08,
        0.000847503390212,
        0.00105937923777,
        0.000370156868418,
        0.000195678291836,
        0.00311576737041,
        0.00269201567364,
        0.00226826397735,
        0.00226826399601,
        1571.29575722,
    ],
];

/// The classes the estimate counts as 0, with the fit's bounds.
pub const ASSUMED_ZERO: [(Class, Zero); 5] = [
    (
        Class::Action,
        Zero {
            name: "action",
            low: -0.00993325701711,
            high: 0.0064931716131,
            fit: "-0.03 values [-0.18, +0.11]",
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
            low: -0.145858156828,
            high: 0.283514923106,
            fit: "+1.21 values [-2.57, +5.00]",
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
            low: -0.0209681735743,
            high: 0.0494082589783,
            fit: "+0.25 values [-0.37, +0.87]",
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
            low: -0.138480974669,
            high: -0.00139484326957,
            fit: "-1.23 values [-2.44, -0.02]",
            basis: Basis::Unmeasured,
            reason: "the one probe is consistent with 0 (negative); one session",
            experiment: "P:start_rule",
            session: "S1",
        },
    ),
    (
        Class::Reevaluation,
        Zero {
            name: "reevaluation",
            low: -0.011897716314,
            high: 0.00277527617781,
            fit: "-0.08 values [-0.21, +0.05]",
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
    e.intervals(var, SESSION_SD, (widen_lo, widen_hi));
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
            (text(3200, 0), EntityWork::default(), 11.33),
            (text(76, 4), pairs(EntityKind::HudText, 4), 9.97),
            (text(171, 9), pairs(EntityKind::HudText, 9), 22.44),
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
            let want = 1.96 * COV[i][i].sqrt();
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
