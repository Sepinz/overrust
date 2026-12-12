//! Scenarios: the worlds a program is simulated in.
//!
//! How often a rule runs depends on the game: how many players there are,
//! how often they die, deal damage, use abilities. One world would let the
//! optimiser fit its decisions to one game; a decision should pay in every
//! plausible one. Each scenario is a small, deterministic stand-in for a
//! kind of game, and profile-guided decisions take the envelope of the
//! profiles of a set of them (see [`super::envelope`]), charging costs at
//! the most and savings at the least.
//!
//! The set is deliberately broad rather than tuned: a quiet duel, the
//! default skirmish, a full lobby and a full lobby in heavy combat. A mode
//! with its own typical game can pass its own set (`--scenario`).

use super::{Config, SimPlayer};

/// A kind of game.
#[derive(Clone, Copy, Debug)]
pub struct Scenario {
    pub name: &'static str,
    pub about: &'static str,
    /// Players in team 1 and team 2.
    pub teams: (u8, u8),
    /// Ticks between two firings of a player event for one player, on
    /// average (0: never).
    pub event_period: u32,
    /// The same for deaths, eliminations, final blows, joining and leaving
    /// (0: as `event_period`).
    pub rare_event_period: u32,
    /// Ticks between two deaths of one player, on average (0: none).
    pub death_period: u32,
    pub seed: u64,
    /// The bot world (`Config::bots`): dummy bots join as players.
    pub bots: bool,
}

/// Every scenario, the default first.
pub const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "skirmish",
        about: "two against two, an event per player every 0.75 s, a death every 10 s",
        teams: (2, 2),
        event_period: 47,
        rare_event_period: 0,
        death_period: 625,
        seed: 0x5eed,
        bots: false,
    },
    Scenario {
        name: "duel",
        about: "one against one, an event per player every 3 s, a death every 12 s",
        teams: (1, 1),
        event_period: 188,
        rare_event_period: 750,
        death_period: 750,
        seed: 0xd0e1,
        bots: false,
    },
    Scenario {
        name: "full",
        about: "six against six, an event per player every 0.75 s, a death every 15 s",
        teams: (6, 6),
        event_period: 47,
        rare_event_period: 940,
        death_period: 940,
        seed: 0xf011,
        bots: false,
    },
    Scenario {
        name: "brawl",
        about: "six against six in heavy combat, an event per player every 0.13 s, a death every 5 s",
        teams: (6, 6),
        event_period: 8,
        rare_event_period: 313,
        death_period: 313,
        seed: 0xb7a1,
        bots: false,
    },
];

/// Worlds that are only used when named: not in `all`, not in the
/// default set. `bots` is the default skirmish in which `Create Dummy
/// Bot` adds players (`world.bot-behaviour`, assumed): kept apart until
/// what bots do in game is measured and the compiler line has reviewed
/// its effect on profiles.
pub const OPTIONAL: &[Scenario] = &[Scenario {
    name: "bots",
    about: "the default skirmish, in which dummy bots join as players",
    teams: (2, 2),
    event_period: 47,
    rare_event_period: 0,
    death_period: 625,
    seed: 0x5eed,
    bots: true,
}];

/// Every scenario, standard then optional, in `ScenarioSet` bit order.
fn every() -> impl Iterator<Item = &'static Scenario> {
    SCENARIOS.iter().chain(OPTIONAL)
}

/// The scenarios profile-guided decisions must pay in, unless a program
/// names its own.
pub const DEFAULT_SET: &[&str] = &["skirmish", "full", "brawl"];

/// A scenario by name.
pub fn by_name(name: &str) -> Option<&'static Scenario> {
    every().find(|s| s.name.eq_ignore_ascii_case(name))
}

/// A set of scenarios, the default set when empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScenarioSet(u16);

impl ScenarioSet {
    /// A comma-separated list of names, or `all`.
    pub fn parse(list: &str) -> Result<ScenarioSet, String> {
        let mut bits = 0u16;
        for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            if name.eq_ignore_ascii_case("all") {
                bits |= (1 << SCENARIOS.len()) - 1;
                continue;
            }
            let i = every()
                .position(|s| s.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| {
                    let known: Vec<&str> = every().map(|s| s.name).collect();
                    format!("unknown scenario `{name}` (known: {})", known.join(", "))
                })?;
            bits |= 1 << i;
        }
        Ok(ScenarioSet(bits))
    }

    /// Whether no scenario was named (the set is the default set).
    pub fn is_default(self) -> bool {
        self.0 == 0
    }

    /// The scenarios of the set.
    pub fn list(self) -> Vec<&'static Scenario> {
        if self.0 == 0 {
            return DEFAULT_SET.iter().filter_map(|n| by_name(n)).collect();
        }
        every()
            .enumerate()
            .filter(|(i, _)| self.0 & (1 << i) != 0)
            .map(|(_, s)| s)
            .collect()
    }
}

/// Number of heroes to spread players over (variants of the Hero enum).
const HEROES: u16 = 12;

impl Scenario {
    /// The world of this scenario, run for `ticks` ticks.
    pub fn config(&self, ticks: u32) -> Config {
        let mut players = Vec::new();
        for (team, n) in [(1u8, self.teams.0), (2, self.teams.1)] {
            for slot in 0..n {
                let k = players.len() as u16;
                players.push(SimPlayer::new(
                    slot,
                    team,
                    k % HEROES,
                    [
                        10.0 * f64::from(team) + 3.0 * f64::from(slot),
                        0.0,
                        5.0 * f64::from(slot) - 7.0,
                    ],
                ));
            }
        }
        Config {
            ticks,
            players,
            seed: self.seed,
            event_period: self.event_period,
            rare_event_period: self.rare_event_period,
            death_period: self.death_period,
            bots: self.bots,
            ..Config::default()
        }
    }

    /// The world of this scenario for the simulator's decision aids:
    /// profile-guided compile, `overrust cost`, `overrust compare` and
    /// `--analyze`. They judge steady-state behaviour, so the players are
    /// present from the first tick (`Join::SameTick`); `simulate`, `test`
    /// and the debugger get the measured join delay ([`Scenario::config`]).
    ///
    /// The pin stays until a reviewed change moves these aids to the
    /// measured join (2026-12-07, `p2s/join-delay`): unpinned, 24 of the
    /// 435 compile inputs at `816ae18` compiled differently by default and
    /// 19 with `--goal speed`.
    pub fn config_for_decisions(&self, ticks: u32) -> Config {
        let base = self.config(ticks);
        Config {
            schedule: super::Schedule {
                join: super::Join::SameTick,
                ..base.schedule
            },
            ..base
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bot_world_is_named_only() {
        let all: Vec<&str> = ScenarioSet::parse("all")
            .unwrap()
            .list()
            .iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(all, ["skirmish", "duel", "full", "brawl"]);
        let bots = ScenarioSet::parse("skirmish,bots").unwrap().list();
        assert_eq!(bots.len(), 2);
        assert!(bots[1].config(10).bots && !bots[0].config(10).bots);
        assert!(!DEFAULT_SET.contains(&"bots"));
    }

    #[test]
    fn the_default_scenario_is_the_default_world() {
        let a = SCENARIOS[0].config(625);
        let b = Config::default();
        assert_eq!(a.players, b.players);
        assert_eq!(
            (a.ticks, a.seed, a.event_period),
            (b.ticks, b.seed, b.event_period)
        );
        for n in DEFAULT_SET {
            assert!(by_name(n).is_some());
        }
        let set = ScenarioSet::parse("duel, Brawl").expect("known");
        let names: Vec<&str> = set.list().iter().map(|s| s.name).collect();
        assert_eq!(names, ["duel", "brawl"]);
        assert_eq!(ScenarioSet::default().list().len(), DEFAULT_SET.len());
        assert!(ScenarioSet::parse("moon").is_err());
        assert_eq!(by_name("Full").map(|s| s.config(1).players.len()), Some(12));
    }
}
