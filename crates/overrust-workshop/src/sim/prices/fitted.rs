//! The fitted price table `fitted-2026-12`: an opt-in alternative to the
//! registered work units, in the harness's load units (`Server Load
//! Average`).
//!
//! The table is a weighted least-squares fit of the in-game load figures
//! recorded up to 2026-12-13 (cost-model audit, `fit.py`): 28 rows from
//! sessions S1 (2026-12-01), S1b, S3 (2026-12-09) and S4 (2026-12-12),
//! unconstrained, with a 12.4% between-session scale term and the
//! covariance inflated by chi2/dof (63.5 / 17 = 3.73). The bar for
//! promoting a prices file is chi2/dof <= 2, so this table is a *draft*:
//! the condition terms do not fit yet, and the table is versioned so that a
//! later fit does not replace it silently.
//!
//! A price is `Server Load Average` per 1000 occurrences a second, as in a
//! prices file (`super`). Three kinds of class are kept apart:
//!
//! * **priced**: a fitted price with its 95% interval and its provenance;
//! * **assumed 0**: the fit cannot tell the class from nothing (an
//!   action's own cost, a call, `Start Rule`, a condition check,
//!   reevaluation); the estimate counts them as 0 and says so;
//! * **not priced**: no class and dose series exist (`Nearest Walkable
//!   Position`, player state re-issues, array copies, bots present): they
//!   are counted, reported, and left out of the estimate, never priced 0.
//!
//! The tick budget (`sched.tick-budget`) is NOT part of this table: the
//! audit found no measured amount of work for any closure, so it stays in
//! the registered units.
//!
//! **Superseded** by `fitted-2026-12-13` (`fitted_1213.rs`): the validation
//! sitting of 2026-12-13 falsified its entity prices ([`FALSIFIED`]). Its
//! figures stay as they were, so that what was quoted can be reproduced.

use super::super::TickWork;
use super::super::work::{CLASSES, Class, Work};

/// The table's name, as `--prices` takes it.
pub const NAME: &str = "fitted-2026-12";

/// What the pre-registered validation of 2026-12-13 falsified in this
/// table (load added, measured against predicted).
pub const FALSIFIED: [(&str, &str); 4] = [
    (
        "effect",
        "priced as a HUD text: measured +42.65, predicted +9.83 (4 create and destroy pairs a tick)",
    ),
    (
        "beam",
        "priced as a HUD text: measured +44.25, predicted +9.88 (4 create and destroy pairs a tick)",
    ),
    (
        "a destroy that finds nothing",
        "priced as half a pair: measured +2.33, predicted +8.48 (7 a tick)",
    ),
    (
        "Destroy All",
        "in place of 8 destroys: measured -2.00, predicted -8.48",
    ),
];

/// The name of today's units (no load estimate): the default.
pub const REGISTERED: &str = "registered";

/// The table's version string.
pub const VERSION: &str = "fitted-2026-12 rev 1 (audit 2026-12-13, chi2/dof 3.73)";

/// Between-session s.d. of the log load scale (6 repeated figures,
/// without O7).
pub const SESSION_SD: f64 = 0.124;

/// Where a price came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Provenance {
    /// The P:/L2:/A: experiments the price rests on.
    pub experiment: &'static str,
    /// The sessions of those figures.
    pub session: &'static str,
}

/// How well a class's price is grounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// A direct `P:*` probe of that operation.
    Measured,
    /// Fitted from rows that mix it with other operations, or derived
    /// (the halves of one pair measurement, a surcharge net of its values).
    Inferred,
    /// The assumed-0 classes and the not-priced classes: no price.
    Unmeasured,
}

impl Basis {
    pub fn name(self) -> &'static str {
        match self {
            Basis::Measured => "measured",
            Basis::Inferred => "inferred",
            Basis::Unmeasured => "unmeasured",
        }
    }
}

/// A fitted price of one class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FittedPrice {
    pub class: Class,
    /// Index into the fit's parameters ([`PARAMS`]).
    pub param: usize,
    /// The class's share of the parameter (an entity pair is half a create
    /// and half a destroy).
    pub share: f64,
    /// Load per 1000 occurrences a second.
    pub price: f64,
    /// 95% interval from the fit's covariance (no session term).
    pub low: f64,
    pub high: f64,
    pub basis: Basis,
    /// Why the class has that basis, in one line.
    pub reason: &'static str,
    pub from: Provenance,
}

/// A class counted as 0, with why.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AssumedZero {
    pub class: Class,
    /// The fit's 95% interval for the class, load per 1000 occurrences a
    /// second (the estimate counts the class as 0 inside it).
    pub low: f64,
    pub high: f64,
    /// The fit's value in `values` (one action-side value = 1) and its
    /// 95% interval, as the audit prints it.
    pub fit: &'static str,
    /// Always [`Basis::Unmeasured`].
    pub basis: Basis,
    pub reason: &'static str,
    pub from: Provenance,
}

/// The fit's parameters that carry a price, in [`COV`] order.
pub const PARAMS: [&str; 6] = [
    "value",
    "condition_value",
    "custom_string",
    "raycast",
    "array_element",
    "entity_pair",
];

const V: usize = 0;
const U: usize = 1;
const CS: usize = 2;
const RC: usize = 3;
const AE: usize = 4;
const EP: usize = 5;

/// Covariance of [`PARAMS`], inflated by chi2/dof, in (load per 1000 a
/// second)^2: the fit's `cov * chi2/dof`.
pub const COV: [[f64; 6]; 6] = [
    [
        4.356748542124792e-05,
        -6.02357525567934e-09,
        -0.00017426994168499168,
        -0.00021783742710623986,
        -8.450919733883614e-05,
        -0.0005793488693628428,
    ],
    [
        -6.02357525567934e-09,
        0.0004762134325767085,
        2.4094301017936903e-08,
        3.0117876256608604e-08,
        6.290524474239935e-10,
        1.6037078437805668e-07,
    ],
    [
        -0.00017426994168499128,
        2.4094301022148258e-08,
        0.029928473844076074,
        0.0008713497084249664,
        0.00033803678935533966,
        -0.026913998599884484,
    ],
    [
        -0.00021783742710623986,
        3.0117876279929095e-08,
        0.0008713497084249904,
        0.06198250112549906,
        0.00042254598669418103,
        0.0028967443467983497,
    ],
    [
        -8.450919733883612e-05,
        6.290524475732794e-10,
        0.00033803678935533493,
        0.00042254598669418103,
        0.0010154866088209085,
        0.0010466679618696551,
    ],
    [
        -0.0005793488693629015,
        1.6037078667539365e-07,
        -0.026913998599883793,
        0.0028967443468141878,
        0.001046667961869777,
        94.92764452362265,
    ],
];

#[allow(clippy::too_many_arguments)]
const fn price(
    class: Class,
    param: usize,
    share: f64,
    beta: f64,
    sd: f64,
    basis: Basis,
    reason: &'static str,
    experiment: &'static str,
    session: &'static str,
) -> FittedPrice {
    FittedPrice {
        class,
        param,
        share,
        price: share * beta,
        low: share * (beta - 1.96 * sd),
        high: share * (beta + 1.96 * sd),
        basis,
        reason,
        from: Provenance {
            experiment,
            session,
        },
    }
}

/// The priced classes. Values are `beta` and its s.d. from the fit
/// (`fit.py`, session s.d. 0.124).
pub const PRICED: [FittedPrice; 7] = [
    price(
        Class::Value,
        V,
        1.0,
        0.06393984251998087,
        0.0066005670530074854,
        Basis::Measured,
        "P:value is a direct probe of one action-side value, repeated in S1 and S4",
        "P:value (anchor; every fitted row)",
        "S1 2026-12-01, S4 2026-12-12 (all fitted rows: S1, S1b, S3)",
    ),
    price(
        Class::ConditionValue,
        U,
        1.0,
        0.1916723720421742,
        0.021822315014147983,
        Basis::Inferred,
        "fitted jointly with checks and Total Time Elapsed reads in rows that mix them (P:condition_value, L2, A19n, S14)",
        "P:condition_value, L2:condition_value_5/21, A19n, S14, P:condition_check",
        "S1 2026-12-01, S3 2026-12-09",
    ),
    price(
        Class::CustomString,
        CS,
        1.0,
        0.3553517410311889,
        0.17299847931145543,
        Basis::Inferred,
        "a surcharge over the values it carries, from one shared P:custom_string row",
        "P:custom_string (one row)",
        "S1 2026-12-01",
    ),
    price(
        Class::Raycast,
        RC,
        1.0,
        0.6603007874000819,
        0.24896285089446388,
        Basis::Inferred,
        "a surcharge over the values it carries, from one shared P:raycast row",
        "P:raycast (one row)",
        "S1 2026-12-01",
    ),
    price(
        Class::ArrayElement,
        AE,
        1.0,
        0.031092280261868263,
        0.03186670062653033,
        Basis::Inferred,
        "a surcharge net of its values, fitted with the O6 and O9 pattern rows",
        "P:array_element, O6, O9",
        "S1 2026-12-01, S1b",
    ),
    // An entity pair (create plus destroy of a HUD text) at n=9 a tick;
    // the fit does not tell the two halves apart, so each class gets half.
    price(
        Class::EntityCreate,
        EP,
        0.5,
        38.62709281703064,
        9.743081880166185,
        Basis::Inferred,
        "half of one create-plus-destroy pair measurement (P:entity_pair, n=9, HUD text); the halves are not separated",
        "P:entity_pair at n=9 (one row; half a pair; HUD text only)",
        "S1 2026-12-01",
    ),
    price(
        Class::EntityDestroy,
        EP,
        0.5,
        38.62709281703064,
        9.743081880166185,
        Basis::Inferred,
        "half of one create-plus-destroy pair measurement (P:entity_pair, n=9, HUD text); the halves are not separated",
        "P:entity_pair at n=9 (one row; half a pair; HUD text only)",
        "S1 2026-12-01",
    ),
];

const fn zero(
    class: Class,
    beta: f64,
    sd: f64,
    fit: &'static str,
    reason: &'static str,
    experiment: &'static str,
    session: &'static str,
) -> AssumedZero {
    AssumedZero {
        class,
        low: beta - 1.96 * sd,
        high: beta + 1.96 * sd,
        fit,
        basis: Basis::Unmeasured,
        reason,
        from: Provenance {
            experiment,
            session,
        },
    }
}

/// Classes the estimate counts as 0: the fit cannot tell them from 0.
pub const ASSUMED_ZERO: [AssumedZero; 5] = [
    zero(
        Class::Action,
        -0.009761894082013884,
        0.013097359573340262,
        "-0.15 values [-0.54, +0.24]; upper bound 0.25",
        "the fit cannot separate an action from its literals and reads; it is 0 within the bounds",
        "P:action, L2:action_value",
        "S1, S3",
    ),
    zero(
        Class::ConditionCheck,
        0.06888203862437782,
        0.11754360569435245,
        "+1.1 values [-2.5, +4.7]: not identified",
        "never measured alone; confounded with condition values",
        "P:condition_check, L2:checks_values (confounded with condition values)",
        "S1, S3",
    ),
    zero(
        Class::CallSubroutine,
        0.022261894082013567,
        0.02285171891453977,
        "+0.35 values [-0.34, +1.03]; upper bound 1",
        "the one probe is consistent with 0; one session",
        "P:call_subroutine",
        "S1",
    ),
    zero(
        Class::StartRule,
        -0.06917794843796725,
        0.03899360001069923,
        "-1.1 values [-2.3, +0.1]",
        "the one probe is consistent with 0 (negative); one session",
        "P:start_rule",
        "S1",
    ),
    zero(
        Class::Reevaluation,
        -0.004113103708172129,
        0.00403027853622006,
        "-0.06 values [-0.19, +0.06]; upper bound 0.07",
        "one session, an upper bound only",
        "P:reevaluation (one session)",
        "S3",
    ),
];

/// Why a class or count has no price (`Nearest Walkable Position` is a
/// class; the others are counted from `proposed.rs`).
pub const NOT_PRICED_REASONS: [(&str, &str); 4] = [
    (
        "nearest_walkable",
        "probes show only a saturated tick: no dose series, no price",
    ),
    (
        "player_state_issue",
        "the re-issue dose series flattens at 8 and has no per-action class",
    ),
    (
        "array_length",
        "L2:append_long shows no length cost and no copy model is fitted",
    ),
    (
        "bots_present",
        "base load, not work: sublinear in the bot count",
    ),
];

/// Classes of [`Work`] the table leaves unpriced: counted, reported, left
/// out of the estimate.
pub const UNPRICED: [Class; 1] = [Class::NearestWalkable];

/// What the table says about a class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Priced(FittedPrice),
    AssumedZero,
    NotPriced,
}

pub fn kind(c: Class) -> Kind {
    if let Some(p) = PRICED.iter().find(|p| p.class == c) {
        return Kind::Priced(*p);
    }
    if ASSUMED_ZERO.iter().any(|a| a.class == c) {
        return Kind::AssumedZero;
    }
    Kind::NotPriced
}

/// Counted but unpriced work of the proposed classes (`proposed.rs`), over
/// a whole run: the audit's player state re-issues, array copies and bots
/// present.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// Players a state action was issued to.
    pub state_issue: u64,
    /// Elements of the arrays appended to or removed from by index.
    pub array_length: u64,
    /// Bots present, summed over the ticks.
    pub bot_ticks: u64,
    pub ticks: u64,
}

impl Extras {
    /// The sums of a run's per-tick series (`Config::series`).
    pub fn of_series(series: &[TickWork]) -> Extras {
        let mut e = Extras {
            ticks: series.len() as u64,
            ..Extras::default()
        };
        for t in series {
            e.state_issue += t.proposed.state_issue;
            e.array_length += t.proposed.array_length;
            e.bot_ticks += t.proposed.bots_present;
        }
        e
    }

    /// Bots present on average.
    pub fn bots(&self) -> f64 {
        if self.ticks == 0 {
            0.0
        } else {
            self.bot_ticks as f64 / self.ticks as f64
        }
    }
}

/// A load estimate from the fitted table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadEstimate {
    /// Load added, `Server Load Average`.
    pub load: f64,
    /// 95% interval from the fit's covariance alone.
    pub fit_low: f64,
    pub fit_high: f64,
    /// 95% interval with the between-session term (quadrature): what a
    /// reading in another session should fall in.
    pub low: f64,
    pub high: f64,
    /// The same interval widened by the fit's own bounds for the classes
    /// assumed 0 (action, condition check, call, `Start Rule`,
    /// reevaluation), each added linearly (no cancelling between them):
    /// the interval to quote if "assumed 0" may be wrong.
    pub bound_low: f64,
    pub bound_high: f64,
    /// Counts (over the run) of work no price covers: `Nearest Walkable
    /// Position`. Left out of the estimate.
    pub not_priced: Vec<(&'static str, u64)>,
    /// Counts of work assumed to cost 0.
    pub assumed_zero: Vec<(&'static str, u64)>,
}

/// The estimate for work done over `seconds`.
pub fn estimate(work: &Work, seconds: f64) -> LoadEstimate {
    let secs = seconds.max(1e-9);
    let mut e = LoadEstimate::default();
    let mut g = [0.0f64; 6];
    let (mut widen_lo, mut widen_hi) = (0.0f64, 0.0f64);
    for c in CLASSES {
        let n = work.get(c);
        match kind(c) {
            Kind::Priced(p) => {
                let k = n as f64 / secs / 1000.0;
                e.load += k * p.price;
                g[p.param] += k * p.share;
            }
            Kind::AssumedZero => {
                let a = ASSUMED_ZERO.iter().find(|a| a.class == c);
                if let Some(a) = a {
                    let k = n as f64 / secs / 1000.0;
                    widen_lo += k * a.low.min(0.0);
                    widen_hi += k * a.high.max(0.0);
                }
                e.assumed_zero.push((c.name(), n));
            }
            Kind::NotPriced => e.not_priced.push((c.name(), n)),
        }
    }
    let mut var = 0.0;
    for i in 0..6 {
        for j in 0..6 {
            var += g[i] * g[j] * COV[i][j];
        }
    }
    e.intervals(var, SESSION_SD, 1.96, (widen_lo, widen_hi));
    e
}

impl LoadEstimate {
    /// Fills the intervals around `load` from the fit's variance, the
    /// session term and what the assumed-0 classes may add; `k` standard
    /// deviations each way.
    pub(super) fn intervals(&mut self, var: f64, session_sd: f64, k: f64, widen: (f64, f64)) {
        let var = var.max(0.0);
        let sd_fit = var.sqrt();
        let sd_all = (var + (session_sd * self.load).powi(2)).sqrt();
        self.fit_low = (self.load - k * sd_fit).max(0.0);
        self.fit_high = self.load + k * sd_fit;
        self.low = (self.load - k * sd_all).max(0.0);
        self.high = self.load + k * sd_all;
        self.bound_low = (self.low + widen.0).max(0.0);
        self.bound_high = self.high + widen.1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_is_priced_assumed_zero_or_not_priced_once() {
        let mut n = 0;
        for c in CLASSES {
            match kind(c) {
                Kind::Priced(_) => n += 1,
                Kind::AssumedZero => n += 1,
                Kind::NotPriced => {
                    assert!(UNPRICED.contains(&c), "{}", c.name());
                    n += 1;
                }
            }
        }
        assert_eq!(n, CLASSES.len());
        assert_eq!(
            PRICED.len() + ASSUMED_ZERO.len() + UNPRICED.len(),
            CLASSES.len()
        );
        assert_eq!(kind(Class::NearestWalkable), Kind::NotPriced);
    }

    #[test]
    fn the_table_reproduces_the_audit() {
        let p = |c| match kind(c) {
            Kind::Priced(p) => p,
            _ => panic!("{} is not priced", c.name()),
        };
        // Load per 1000 a second, and the ratio to one value.
        let v = p(Class::Value);
        assert!((v.price - 0.0639).abs() < 5e-5);
        assert!((v.low - 0.0510).abs() < 5e-4 && (v.high - 0.0769).abs() < 5e-4);
        let r = |c| p(c).price / v.price;
        assert!((r(Class::ConditionValue) - 3.00).abs() < 0.01);
        assert!((r(Class::CustomString) - 5.56).abs() < 0.01);
        assert!((r(Class::Raycast) - 10.33).abs() < 0.01);
        assert!((r(Class::ArrayElement) - 0.49).abs() < 0.01);
        let pair = p(Class::EntityCreate).price + p(Class::EntityDestroy).price;
        assert!((pair / v.price - 604.12).abs() < 0.1);
    }

    #[test]
    fn intervals_are_the_covariance_diagonal() {
        for (class, i) in [
            (Class::Value, V),
            (Class::ConditionValue, U),
            (Class::CustomString, CS),
            (Class::Raycast, RC),
            (Class::ArrayElement, AE),
            (Class::EntityCreate, EP),
        ] {
            let Kind::Priced(p) = kind(class) else {
                panic!()
            };
            let half = (p.high - p.low) / 2.0;
            let want = 1.96 * COV[i][i].sqrt() * p.share;
            assert!(
                (half - want).abs() < 1e-9 * want.max(1.0),
                "{}",
                class.name()
            );
            assert!(!p.from.experiment.is_empty() && !p.from.session.is_empty());
        }
        for a in ASSUMED_ZERO {
            assert!(!a.from.experiment.is_empty() && !a.from.session.is_empty());
        }
        for i in 0..6 {
            for j in 0..6 {
                assert!(
                    (COV[i][j] - COV[j][i]).abs() < 1e-12 * COV[i][i].max(1.0),
                    "{i} {j}"
                );
            }
        }
    }

    #[test]
    fn one_thousand_values_a_second_is_the_value_price() {
        let mut w = Work::default();
        w.set(Class::Value, 20_000); // 1000/s over 20 s
        let e = estimate(&w, 20.0);
        assert!((e.load - 0.06393984251998087).abs() < 1e-12, "{e:?}");
        // Covariance alone: 1.96 sd of the value price.
        assert!((e.fit_high - e.load - 1.96 * COV[V][V].sqrt()).abs() < 1e-9);
        // The session term widens it: sd^2 = cov + (0.124 load)^2.
        let sd = (COV[V][V] + (0.124 * e.load).powi(2)).sqrt();
        assert!((e.high - (e.load + 1.96 * sd)).abs() < 1e-9);
        assert!(e.low <= e.fit_low && e.high >= e.fit_high);
        assert!(e.not_priced.iter().all(|&(_, n)| n == 0));
    }

    #[test]
    fn actions_are_assumed_zero_and_nearest_walkable_is_not_priced() {
        let mut w = Work::default();
        w.set(Class::Action, 5000);
        w.set(Class::ConditionCheck, 100);
        w.set(Class::NearestWalkable, 7);
        let e = estimate(&w, 1.0);
        assert_eq!(e.load, 0.0);
        assert!(e.assumed_zero.contains(&("action", 5000)));
        assert!(e.assumed_zero.contains(&("condition_check", 100)));
        assert_eq!(e.not_priced, vec![("nearest_walkable", 7)]);
    }

    #[test]
    fn an_entity_pair_costs_both_halves_and_the_halves_share_a_variance() {
        let mut w = Work::default();
        w.set(Class::EntityCreate, 9000);
        w.set(Class::EntityDestroy, 9000); // 9 pairs a second
        let e = estimate(&w, 1.0);
        assert!((e.load - 9.0 * 38.62709281703064).abs() < 1e-6, "{e:?}");
        // Perfectly correlated halves: sd is that of 9 pairs, not of two
        // independent half-pairs.
        let want = 9.0 * COV[EP][EP].sqrt();
        assert!((e.fit_high - e.load - 1.96 * want).abs() < 1e-6);
    }

    #[test]
    fn the_estimate_is_linear_in_the_rate_and_stays_non_negative() {
        let mut w = Work::default();
        w.set(Class::Value, 1000);
        w.set(Class::ConditionValue, 300);
        let a = estimate(&w, 1.0);
        let b = estimate(&w, 2.0);
        assert!((a.load - 2.0 * b.load).abs() < 1e-12);
        let mut z = Work::default();
        z.set(Class::ArrayElement, 10); // price interval spans 0
        assert!(estimate(&z, 1.0).fit_low >= 0.0);
    }

    #[test]
    fn the_off_diagonal_covariance_counts() {
        // Custom strings and entities are strongly anti-correlated in the
        // fit (-0.027): dropping the cross terms changes the interval.
        let mut w = Work::default();
        w.set(Class::CustomString, 1_000_000); // k = 1000
        w.set(Class::EntityCreate, 20_000);
        w.set(Class::EntityDestroy, 20_000); // 20 pairs a second
        let e = estimate(&w, 1.0);
        let (gc, ge) = (1000.0, 20.0);
        let full = gc * gc * COV[CS][CS] + ge * ge * COV[EP][EP] + 2.0 * gc * ge * COV[CS][EP];
        let diag = gc * gc * COV[CS][CS] + ge * ge * COV[EP][EP];
        assert!((e.fit_high - e.load - 1.96 * full.sqrt()).abs() < 1e-6);
        assert!((full - diag).abs() > 0.005 * diag, "{full} {diag}");
        assert!((e.fit_high - e.load - 1.96 * diag.sqrt()).abs() > 1e-3);
    }

    #[test]
    fn assumed_zero_classes_widen_the_bound_interval() {
        let mut w = Work::default();
        w.set(Class::Value, 10_000);
        w.set(Class::ConditionCheck, 100_000); // k = 100
        let e = estimate(&w, 1.0);
        let cc = ASSUMED_ZERO
            .iter()
            .find(|a| a.class == Class::ConditionCheck)
            .unwrap();
        assert!((cc.low + 0.1615).abs() < 1e-3 && (cc.high - 0.2993).abs() < 1e-3);
        assert!((e.bound_high - e.high - 100.0 * cc.high).abs() < 1e-9);
        assert!(e.bound_low <= e.low && e.bound_high > e.high);
        // No assumed-zero work: nothing to widen with.
        let mut v = Work::default();
        v.set(Class::Value, 10_000);
        let f = estimate(&v, 1.0);
        assert_eq!((f.bound_low, f.bound_high), (f.low, f.high));
    }

    #[test]
    fn every_class_has_a_basis_and_a_reason() {
        for p in PRICED {
            assert!(!p.reason.is_empty(), "{}", p.class.name());
            assert_ne!(p.basis, Basis::Unmeasured, "{}", p.class.name());
        }
        for a in ASSUMED_ZERO {
            assert_eq!(a.basis, Basis::Unmeasured);
            assert!(!a.reason.is_empty());
        }
        let b = |c| match kind(c) {
            Kind::Priced(p) => p.basis,
            _ => Basis::Unmeasured,
        };
        assert_eq!(b(Class::Value), Basis::Measured);
        assert_eq!(b(Class::EntityCreate), Basis::Inferred);
        assert_eq!(b(Class::Raycast), Basis::Inferred);
        assert_eq!(b(Class::Action), Basis::Unmeasured);
        assert_eq!(b(Class::NearestWalkable), Basis::Unmeasured);
        assert!(NOT_PRICED_REASONS.iter().all(|(_, r)| !r.is_empty()));
        assert_eq!(Basis::Inferred.name(), "inferred");
    }
}
