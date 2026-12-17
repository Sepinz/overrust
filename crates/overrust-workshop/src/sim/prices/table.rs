//! The built-in fitted tables behind one interface, so that a report can
//! print any of them: what each prices, what it assumes to be 0, what it
//! leaves out, and where it stands (superseded, not validated).

use super::super::entity_work::EntityWork;
use super::super::work::Work;
use super::fitted::{self, Basis, LoadEstimate};
use super::fitted_1213;

/// A fitted table `overrust cost --prices` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    /// `fitted-2026-12`: superseded, kept to reproduce old figures.
    Dec2026,
    /// `fitted-2026-12-13`: its refit.
    Dec2026Refit,
}

pub const TABLES: [Table; 2] = [Table::Dec2026, Table::Dec2026Refit];

/// A price as a report shows it, load per 1000 occurrences a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    pub name: &'static str,
    pub price: f64,
    /// Interval from the fit's covariance (no session term): 1.96 s.d. in
    /// `fitted-2026-12`, [`fitted_1213::T3`] in its refit.
    pub low: f64,
    pub high: f64,
    pub basis: Basis,
    pub reason: &'static str,
    /// The experiments and sessions it rests on.
    pub experiment: &'static str,
    pub session: &'static str,
}

/// A class counted as 0, with the fit's bounds for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zero {
    pub name: &'static str,
    pub low: f64,
    pub high: f64,
    /// The fit in values (one action-side value = 1).
    pub fit: &'static str,
    pub basis: Basis,
    pub reason: &'static str,
    pub experiment: &'static str,
    pub session: &'static str,
}

impl Table {
    pub fn parse(name: &str) -> Option<Table> {
        TABLES.into_iter().find(|t| t.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Table::Dec2026 => fitted::NAME,
            Table::Dec2026Refit => fitted_1213::NAME,
        }
    }

    pub fn version(self) -> &'static str {
        match self {
            Table::Dec2026 => fitted::VERSION,
            Table::Dec2026Refit => fitted_1213::VERSION,
        }
    }

    /// The table that replaces this one.
    pub fn superseded_by(self) -> Option<Table> {
        (self == Table::Dec2026).then_some(Table::Dec2026Refit)
    }

    /// What independent data falsified in it: the class, and how.
    pub fn falsified(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Table::Dec2026 => &fitted::FALSIFIED,
            Table::Dec2026Refit => &[],
        }
    }

    pub fn priced(self) -> Vec<Price> {
        match self {
            Table::Dec2026 => fitted::PRICED
                .iter()
                .map(|p| Price {
                    name: p.class.name(),
                    price: p.price,
                    low: p.low,
                    high: p.high,
                    basis: p.basis,
                    reason: p.reason,
                    experiment: p.from.experiment,
                    session: p.from.session,
                })
                .collect(),
            Table::Dec2026Refit => fitted_1213::PRICED.to_vec(),
        }
    }

    pub fn assumed_zero(self) -> Vec<Zero> {
        match self {
            Table::Dec2026 => fitted::ASSUMED_ZERO
                .iter()
                .map(|a| Zero {
                    name: a.class.name(),
                    low: a.low,
                    high: a.high,
                    fit: a.fit,
                    basis: a.basis,
                    reason: a.reason,
                    experiment: a.from.experiment,
                    session: a.from.session,
                })
                .collect(),
            Table::Dec2026Refit => fitted_1213::ASSUMED_ZERO.iter().map(|z| z.1).collect(),
        }
    }

    pub fn not_priced(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Table::Dec2026 => &fitted::NOT_PRICED_REASONS,
            Table::Dec2026Refit => &fitted_1213::NOT_PRICED_REASONS,
        }
    }

    /// The estimate for work done over `seconds`.
    pub fn estimate(self, work: &Work, entities: &EntityWork, seconds: f64) -> LoadEstimate {
        match self {
            Table::Dec2026 => fitted::estimate(work, seconds),
            Table::Dec2026Refit => fitted_1213::estimate(work, entities, seconds),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_only_the_old_table_is_superseded() {
        for t in TABLES {
            assert_eq!(Table::parse(t.name()), Some(t));
            assert!(t.version().starts_with(t.name()));
            assert_eq!(t.falsified().is_empty(), t.superseded_by().is_none());
        }
        assert_eq!(Table::parse("registered"), None);
        assert_eq!(Table::Dec2026.superseded_by(), Some(Table::Dec2026Refit));
    }
}
