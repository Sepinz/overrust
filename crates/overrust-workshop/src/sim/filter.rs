//! A player rule's team and player filters (`Team 1`, `Slot 3`, `Ana`).
//!
//! An `Ongoing - Each Player` rule with a filter has an instance for every
//! player, and the filter is checked before the conditions at every check,
//! exactly as a condition would be: a player who becomes the filtered hero
//! (or moves to the filtered team or slot) starts the rule as a condition
//! turning true would. One who stops matching ends a running instance at
//! once, where a false condition lets it go on: seen in game (check A22c,
//! 2026-12-01: a looping instance ran 0 times under a filter, 13 times
//! under a condition, in the 1.5 s its bot was another hero). The
//! `event-filter` optimisation (O3) therefore rewrites only rules that
//! cannot be running when a player changes (see `docs/optimisation.md`).
//! Other player events keep the instances of the players matching at the
//! start (or when they join).

use super::SimPlayer;
use overrust_catalog::Enum;

/// A parsed team and player filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Filter {
    /// `Team 1` or `Team 2`; `None` for every team.
    team: Option<u8>,
    player: Who,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    All,
    Slot(Option<u8>),
    /// A hero (`None`: a name that is no hero, which nobody matches).
    Hero(Option<u16>),
}

impl Filter {
    pub(crate) fn parse(team: &str, player: &str, heroes: &Enum) -> Filter {
        let team = match team {
            "Team 1" => Some(1),
            "Team 2" => Some(2),
            _ => None,
        };
        let player = match player.strip_prefix("Slot ") {
            Some(n) => Who::Slot(n.trim().parse::<u8>().ok()),
            None if player == "All" => Who::All,
            None => Who::Hero(heroes.variant_by_wname(player)),
        };
        Filter { team, player }
    }

    /// A filter by hero and nothing else: the kind check A22c read.
    pub(crate) fn is_hero_only(&self) -> bool {
        self.team.is_none() && matches!(self.player, Who::Hero(_))
    }

    /// No filter at all.
    pub(crate) fn is_all(&self) -> bool {
        self.team.is_none() && self.player == Who::All
    }

    pub(crate) fn passes(&self, p: &SimPlayer) -> bool {
        let team_ok = self.team.is_none_or(|t| p.team == t);
        let player_ok = match self.player {
            Who::All => true,
            Who::Slot(s) => s == Some(p.slot),
            Who::Hero(h) => h == Some(p.hero),
        };
        team_ok && player_ok
    }
}
