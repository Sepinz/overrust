//! Actions that set a state the game keeps (a player's scale, a forced
//! throttle): issued again at once with the same arguments, they
//! set the state it already has.
//!
//! The simulator records every action on the game as an effect. For these
//! it records an action that repeats the effect just before it (the same
//! action, the same arguments, the same tick, nothing else done to the
//! game in between) only once: the second sets what the first set, in the
//! same tick, so nothing a player could see differs. That is the
//! assumption check A24 and the promotion audit (verify/promo-o7.ovr,
//! every listed action one by one) measure in game, in the narrow form the
//! `no-churn` optimisation (O7) relies on: the same action again later,
//! or after anything else, is recorded as usual.

use super::Effect;
use overrust_catalog::{ActionId, catalog};
use std::sync::OnceLock;

/// The actions whose immediate repetition changes nothing.
///
/// Not `Start Accelerating` or `Set Status`: the promotion audit of
/// 2026-12-01 (verify/promo-o7.ovr) found that `Start Accelerating` issued
/// twice in one tick stacks (the host rose 3.85 m instead of 1.33 m in
/// 0.5 s, four trials alike) and one `Stop Accelerating` does not end it,
/// and that `Set Status` twice with a long duration then one `Clear
/// Status` left a different set of statuses than once in one sitting of
/// two. The simulator therefore records both repeats.
pub const ACTIONS: &[&str] = &[
    "start_scaling_player",
    "start_scaling_barriers",
    "start_facing",
    "start_forcing_throttle",
    "start_forcing_player_outlines",
    "start_forcing_player_position",
    "start_forcing_dummy_bot_name",
    "start_forcing_spawn_room",
];

/// Actions that are never in [`ACTIONS`], permanently (user decision after
/// the v0.9 promotion audit): the game stacks two `Start Accelerating` in
/// one tick, and a repeated `Set Status` did not reproduce. A test keeps
/// them out.
pub const EXCLUDED: &[&str] = &["start_accelerating", "set_status"];

fn table() -> &'static [bool] {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![false; c.actions.len()];
        for a in ACTIONS {
            t[usize::from(c.must_action(a).0)] = true;
        }
        t
    })
}

/// Whether action `id` sets a state that repeating it at once leaves as
/// it is.
pub fn idempotent(id: ActionId) -> bool {
    table().get(usize::from(id.0)).copied().unwrap_or(false)
}

/// Whether `e` repeats the last effect recorded: then it changes nothing.
pub(crate) fn repeats(effects: &[Effect], e: &Effect) -> bool {
    idempotent(e.action) && effects.last().is_some_and(|last| last.same(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_actions_are_never_idempotent() {
        let c = catalog();
        for a in EXCLUDED {
            assert!(
                !ACTIONS.contains(a),
                "{a} is excluded from no-churn for good"
            );
            assert!(!idempotent(c.must_action(a)), "{a}");
        }
    }
}
