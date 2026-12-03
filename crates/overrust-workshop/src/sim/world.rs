//! The simulated world: the state that actions change and values read.
//!
//! Without it, `Damage` would be recorded but `Health` would still come
//! from the oracle, so an optimisation that moved a `Health` read across a
//! `Damage` would act the same before and after: a wrong belief the
//! compiler and the simulator would share. The model is small and keeps to
//! what is plain from the actions' meaning: damage and healing move health
//! between 0 and the maximum, health 0 kills, a kill sets it to 0,
//! resurrecting and respawning restore it (and cancel the pending
//! respawn), teleporting moves the player to a position or to another
//! player, `Set Player Health` sets health within the pool.
//! What the game does beyond that (armour, damage modifiers, statuses,
//! movement) is not modelled; values that depend on it stay oracles.

use super::{Sim, Value};
use overrust_catalog::{ActionId, catalog};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Damage,
    Heal,
    Kill,
    Restore,
    Teleport,
    SetMaxHealth,
    SetHealth,
}

/// World action of each catalog action, if it has one.
fn table() -> &'static [Option<Act>] {
    static T: OnceLock<Vec<Option<Act>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![None; c.actions.len()];
        for (ident, act) in [
            ("damage", Act::Damage),
            ("heal", Act::Heal),
            ("kill", Act::Kill),
            ("resurrect", Act::Restore),
            ("respawn", Act::Restore),
            ("teleport", Act::Teleport),
            ("set_max_health", Act::SetMaxHealth),
            ("set_player_health", Act::SetHealth),
        ] {
            if let Some(id) = c.action_by_ident(ident) {
                t[usize::from(id.0)] = Some(act);
            }
        }
        t
    })
}

/// The players a `Players` argument names: one player, or each player in
/// an array.
fn players(v: &Value) -> Vec<usize> {
    match v {
        Value::Player(p) => vec![usize::from(*p)],
        Value::Array(a) => a
            .iter()
            .filter_map(|x| match x {
                Value::Player(p) => Some(usize::from(*p)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Max health before any `Set Max Health`.
pub(crate) const BASE_MAX_HEALTH: f64 = 200.0;

impl<const OBS: bool> Sim<'_, OBS>
where
    Self: super::debug::Hooks,
{
    /// Applies an action's effect on the world, given its evaluated
    /// arguments.
    pub(crate) fn apply_to_world(&mut self, id: ActionId, args: &[Value]) {
        let Some(&Some(act)) = table().get(usize::from(id.0)) else {
            return;
        };
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        // The player the action credits (damager, healer, killer).
        let by = if self.script.on {
            self.source(&arg(1))
        } else {
            None
        };
        if act == Act::SetHealth {
            self.rely(super::fidelity::SET_HEALTH.dep());
        }
        // Where a teleport goes: a position, or where a player stands.
        let to = match arg(1) {
            Value::Vector(v) if act == Act::Teleport => Some(v),
            Value::Player(q) if act == Act::Teleport => {
                self.world.get(usize::from(q)).map(|t| t.position)
            }
            _ => None,
        };
        for p in players(&arg(0)) {
            if self.is_gone(p) {
                continue;
            }
            let Some(pl) = self.world.get_mut(p) else {
                continue;
            };
            let was_alive = pl.alive;
            let before = pl.health;
            match act {
                Act::Damage if pl.alive => {
                    pl.health = (pl.health - arg(2).to_num().max(0.0)).max(0.0);
                    if pl.health == 0.0 {
                        pl.alive = false;
                    }
                    if was_alive && !pl.alive && p < self.death_pending.len() {
                        self.death_pending[p] = true;
                    }
                }
                Act::Heal if pl.alive => {
                    pl.health = (pl.health + arg(2).to_num().max(0.0)).min(pl.max_health);
                }
                Act::Kill => {
                    pl.alive = false;
                    pl.health = 0.0;
                    if was_alive && p < self.death_pending.len() {
                        self.death_pending[p] = true;
                    }
                    if was_alive && p < self.killed.len() {
                        self.killed[p] = true;
                    }
                }
                Act::Restore => {
                    pl.alive = true;
                    pl.health = pl.max_health;
                    if let Some(r) = self.respawn_at.get_mut(p) {
                        *r = None;
                    }
                }
                Act::Teleport => {
                    if let Some(v) = to {
                        pl.position = v;
                    }
                }
                // Within 0 and the pool; whether 0 kills is unknown
                // (`world.set-health`), so the player stays alive.
                Act::SetHealth if pl.alive => {
                    pl.health = arg(1).to_num().clamp(0.0, pl.max_health);
                }
                Act::SetMaxHealth => {
                    let pct = arg(1).to_num().max(0.0);
                    pl.max_health = BASE_MAX_HEALTH * pct / 100.0;
                    pl.health = pl.health.min(pl.max_health);
                }
                Act::Damage | Act::Heal | Act::SetHealth => {}
            }
            if self.script.on {
                let pl = &self.world[p];
                let (after, alive) = (pl.health, pl.alive);
                match act {
                    Act::Damage if was_alive => self.damaged(p, by, before - after),
                    Act::Heal if was_alive => self.healed(p, by, after - before),
                    _ => {}
                }
                if was_alive && !alive && matches!(act, Act::Damage | Act::Kill) {
                    self.died(p, by, act == Act::Kill);
                }
            }
        }
    }
}
