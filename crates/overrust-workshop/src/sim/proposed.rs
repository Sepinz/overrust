//! Proposed classes (S7c): work the simulator counts apart from the work
//! vector, because load sitting 2 (`verify/load/load2`, GUIDE row 8) asks
//! the game whether it costs anything. Counted so the refit can test it;
//! each count is a hypothesis, not a measurement:
//!
//! * `state_issue`: re-issuing a player state the game keeps (O7,
//!   `L2:reissue_*`) costs per player it is issued to, the first issue and
//!   every repeat alike. It is counted where the action runs, before the
//!   simulator decides whether it models the action's effect: an action
//!   the simulator ignores still counts, because the game is asked to do
//!   it either way. A first argument with no player (a team) counts as one
//!   target, not as the team's players: an assumption no load paste
//!   exercises ([`targets`]);
//! * `array_length`: appending to or removing by index from an array costs
//!   by the array's length (`L2:append_long`), as if the array were copied;
//! * `bots_present`: each bot present costs every tick by itself (S13,
//!   `L2:bots_2`).
//!
//! None of them is in [`Work`](super::work::Work), `Cost`, a report, a
//! prices file or the tick budget: they are counted only per tick in a
//! series (`Config::series`), so default output cannot move with them.
//! Nothing here is counted twice: the generic classes already count the
//! action that issues a state or modifies an array (one `action`) and its
//! arguments (`value`); these are surcharges on top. `Remove From Array By
//! Value` is left out of `array_length` because `array_element` already
//! counts its comparisons, one per element.

use super::churn;
use super::value::Value;
use overrust_catalog::{ActionId, catalog};
use std::sync::OnceLock;

/// One tick's proposed counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Proposed {
    /// Players a state action ([`state_action`]) was issued to.
    pub state_issue: u64,
    /// Elements of the arrays appended to or removed from by index, before
    /// the change.
    pub array_length: u64,
    /// Bots present at the tick's end.
    pub bots_present: u64,
}

/// Column names in a series, in [`Proposed::columns`] order.
pub const COLUMNS: [&str; 3] = ["state_issue", "array_length", "bots_present"];

impl Proposed {
    pub fn columns(&self) -> [u64; 3] {
        [self.state_issue, self.array_length, self.bots_present]
    }
}

/// Actions that set a player state the game keeps: the no-churn actions
/// (`churn::ACTIONS`) and the two kept out of no-churn because a repeat is
/// not harmless (`churn::EXCLUDED`). Re-issuing any of them is what O7
/// measures.
pub fn state_action(id: ActionId) -> bool {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    let t = T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![false; c.actions.len()];
        for a in churn::ACTIONS.iter().chain(churn::EXCLUDED) {
            t[usize::from(c.must_action(a).0)] = true;
        }
        t
    });
    t.get(usize::from(id.0)).copied().unwrap_or(false)
}

/// Players a state action is issued to: the players in its first argument
/// (one player or an array of them). A first argument with no player (a
/// team, for `Start Forcing Spawn Room`) counts once: an assumption.
pub fn targets(first: Option<&Value>) -> u64 {
    let Some(v) = first else { return 0 };
    if matches!(v, Value::Null) {
        return 0;
    }
    let players = v
        .items()
        .iter()
        .filter(|x| matches!(x, Value::Player(_)))
        .count() as u64;
    if players > 0 || matches!(v, Value::Array(_)) {
        players
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn state_actions_are_the_churn_actions_and_the_excluded_ones() {
        let c = catalog();
        for a in churn::ACTIONS.iter().chain(churn::EXCLUDED) {
            assert!(state_action(c.must_action(a)), "{a}");
        }
        assert!(!state_action(c.must_action("start_rule")));
        assert!(!state_action(c.must_action("create_effect")));
    }

    #[test]
    fn targets_count_players() {
        assert_eq!(targets(None), 0);
        assert_eq!(targets(Some(&Value::Null)), 0);
        assert_eq!(targets(Some(&Value::Player(2))), 1);
        let four = Value::Array(Rc::new((0..4).map(Value::Player).collect()));
        assert_eq!(targets(Some(&four)), 4);
        assert_eq!(targets(Some(&Value::Array(Rc::new(Vec::new())))), 0);
        assert_eq!(targets(Some(&Value::Num(1.0))), 1);
    }
}
