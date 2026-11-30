//! Actions that set a state the game keeps (a player's scale, a status,
//! a forced throttle): issued again at once with the same arguments, they
//! set the state it already has.
//!
//! The simulator records every action on the game as an effect. For these
//! it records an action that repeats the effect just before it (the same
//! action, the same arguments, the same tick, nothing else done to the
//! game in between) only once: the second sets what the first set, in the
//! same tick, so nothing a player could see differs. For `Set Status` with
//! a duration the two start the same duration in the same tick. That is
//! the assumption check A24 measures in game, in the narrow form the
//! `no-churn` optimisation (O7) relies on: the same action again later,
//! or after anything else, is recorded as usual.

use super::Effect;
use overrust_catalog::{ActionId, catalog};
use std::sync::OnceLock;

/// The actions whose immediate repetition changes nothing.
pub const ACTIONS: &[&str] = &[
    "set_status",
    "start_scaling_player",
    "start_scaling_barriers",
    "start_accelerating",
    "start_facing",
    "start_forcing_throttle",
    "start_forcing_player_outlines",
    "start_forcing_player_position",
    "start_forcing_dummy_bot_name",
    "start_forcing_spawn_room",
];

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
