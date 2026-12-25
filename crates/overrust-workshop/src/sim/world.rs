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
//! In every world, `Damage`, `Heal` and `Kill` with a source fire the
//! events the game showed (rows T1 to T6 of `verify/events.ovr`), with
//! what they dealt, beside the world's synthetic events.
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
    RespawnMaxTime,
    RespawningOff,
    RespawningOn,
    DamageDealt,
    DamageReceived,
    HealingDealt,
    HealingReceived,
}

/// A player's damage and healing modifiers, as fractions (100% is 1).
#[derive(Clone, Copy)]
pub(crate) struct Modifiers {
    pub damage_dealt: f64,
    pub damage_received: f64,
    pub healing_dealt: f64,
    pub healing_received: f64,
}

impl Default for Modifiers {
    fn default() -> Self {
        Self {
            damage_dealt: 1.0,
            damage_received: 1.0,
            healing_dealt: 1.0,
            healing_received: 1.0,
        }
    }
}

/// How a player respawns.
#[derive(Clone, Copy)]
pub(crate) struct Respawning {
    /// Ticks from death to respawn: the assumed 2 s, or less under a
    /// `Set Respawn Max Time`.
    pub delay: u32,
    /// Built-in respawning disabled: the player stays dead.
    pub off: bool,
    /// A respawn action changed it (`world.respawn-settings`).
    pub set: bool,
}

impl Default for Respawning {
    fn default() -> Self {
        Self {
            delay: super::RESPAWN_TICKS,
            off: false,
            set: false,
        }
    }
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
            ("set_respawn_max_time", Act::RespawnMaxTime),
            ("disable_built_in_game_mode_respawning", Act::RespawningOff),
            ("enable_built_in_game_mode_respawning", Act::RespawningOn),
            ("set_damage_dealt", Act::DamageDealt),
            ("set_damage_received", Act::DamageReceived),
            ("set_healing_dealt", Act::HealingDealt),
            ("set_healing_received", Act::HealingReceived),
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
        let by = self.source(&arg(1));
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
        if matches!(
            act,
            Act::RespawnMaxTime | Act::RespawningOff | Act::RespawningOn
        ) {
            self.respawn_setting(act, &arg(0), arg(1).to_num());
            return;
        }
        if matches!(
            act,
            Act::DamageDealt | Act::DamageReceived | Act::HealingDealt | Act::HealingReceived
        ) {
            self.modifier_setting(act, &arg(0), arg(1).to_num());
            return;
        }
        // Who deals the damage or healing, for its modifier.
        let dealer = self.source(&arg(1));
        // T3: the game healed 0.7 of the amount (`world.heal-amount`).
        if act == Act::Heal
            && arg(2).to_num() > 0.0
            && players(&arg(0)).into_iter().any(|p| {
                !self.is_gone(p)
                    && self
                        .world
                        .get(p)
                        .is_some_and(|pl| pl.alive && pl.health < pl.max_health)
            })
        {
            self.rely(super::fidelity::HEAL_AMOUNT.dep());
        }
        for p in players(&arg(0)) {
            if self.is_gone(p) {
                continue;
            }
            if matches!(act, Act::Damage | Act::Heal)
                && self.world.get(p).is_some_and(|pl| {
                    let (pools, _) = super::heroes::pools(pl.hero);
                    pl.alive && (pools[1] > 0.0 || pools[2] > 0.0)
                })
            {
                self.rely(super::fidelity::HEALTH_POOLS.dep());
            }
            let scale = match act {
                Act::Damage => self.scale(dealer, p, false),
                Act::Heal => self.scale(dealer, p, true),
                _ => 1.0,
            };
            let Some(pl) = self.world.get_mut(p) else {
                continue;
            };
            let old = *pl;
            let was_alive = pl.alive;
            let before = pl.health;
            match act {
                Act::Damage if pl.alive => {
                    pl.health = (pl.health - arg(2).to_num().max(0.0) * scale).max(0.0);
                    if pl.health == 0.0 {
                        pl.alive = false;
                    }
                    if was_alive && !pl.alive && p < self.death_pending.len() {
                        self.death_pending[p] = true;
                    }
                }
                Act::Heal if pl.alive => {
                    pl.health = (pl.health + arg(2).to_num().max(0.0) * scale).min(pl.max_health);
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
                        // Only while entities re-evaluate, as for variables.
                        if !self.recurring.is_empty() && old.position != v {
                            self.writes.changed(super::recurring::place_key(p as u8));
                        }
                    }
                }
                // Within 0 and the pool; whether 0 kills is unknown
                // (`world.set-health`), so the player stays alive.
                Act::SetHealth if pl.alive => {
                    pl.health = arg(1).to_num().clamp(0.0, pl.max_health);
                }
                Act::SetMaxHealth => {
                    let pct = arg(1).to_num().max(0.0);
                    pl.max_health = super::heroes::max_health(pl.hero) * pct / 100.0;
                    pl.health = pl.health.min(pl.max_health);
                }
                Act::Damage
                | Act::Heal
                | Act::SetHealth
                | Act::RespawnMaxTime
                | Act::RespawningOff
                | Act::RespawningOn
                | Act::DamageDealt
                | Act::DamageReceived
                | Act::HealingDealt
                | Act::HealingReceived => {}
            }
            {
                let pl = &self.world[p];
                // `world_changed`, inline (`pl` is borrowed).
                if !super::memo::same(&old, pl) && !self.faulty(super::memo::Fault::WorldAction) {
                    self.world_gen += 1;
                }
                let (after, alive) = (pl.health, pl.alive);
                match act {
                    Act::Damage if was_alive => self.damaged(p, by, before - after),
                    Act::Heal if was_alive => self.healed(p, by, after - before),
                    _ => {}
                }
                if was_alive && !alive && matches!(act, Act::Damage | Act::Kill) {
                    self.held.died(p, by);
                    self.died(p, by, act == Act::Kill);
                }
            }
        }
    }

    /// What an amount of damage (or healing) from `dealer` to `p` is
    /// multiplied by: the dealer's dealt and the target's received
    /// modifier.
    fn scale(&mut self, dealer: Option<usize>, p: usize, healing: bool) -> f64 {
        let pick = |m: &Modifiers, dealt: bool| match (healing, dealt) {
            (false, true) => m.damage_dealt,
            (false, false) => m.damage_received,
            (true, true) => m.healing_dealt,
            (true, false) => m.healing_received,
        };
        let d = dealer
            .and_then(|k| self.modifiers.get(k))
            .map_or(1.0, |m| pick(m, true));
        let r = self.modifiers.get(p).map_or(1.0, |m| pick(m, false));
        if d != 1.0 || r != 1.0 {
            self.rely(super::fidelity::DAMAGE_MODIFIERS.dep());
        }
        d * r
    }

    /// `Set Damage Dealt` and its kin: a percentage, negative as 0.
    fn modifier_setting(&mut self, act: Act, who: &Value, percent: f64) {
        let f = percent.max(0.0) / 100.0;
        for p in players(who) {
            if self.is_gone(p) {
                continue;
            }
            let Some(m) = self.modifiers.get_mut(p) else {
                continue;
            };
            match act {
                Act::DamageDealt => m.damage_dealt = f,
                Act::DamageReceived => m.damage_received = f,
                Act::HealingDealt => m.healing_dealt = f,
                Act::HealingReceived => m.healing_received = f,
                _ => {}
            }
        }
    }

    /// `Set Respawn Max Time` (at most the assumed 2 s; the game's own
    /// time is not modelled) and built-in respawning off or on.
    fn respawn_setting(&mut self, act: Act, who: &Value, seconds: f64) {
        for p in players(who) {
            if self.is_gone(p) {
                continue;
            }
            let Some(r) = self.respawning.get_mut(p) else {
                continue;
            };
            r.set = true;
            match act {
                Act::RespawnMaxTime => {
                    let ticks = (seconds.max(0.0) * 62.5).round();
                    r.delay = super::RESPAWN_TICKS.min(ticks as u32);
                }
                Act::RespawningOff => r.off = true,
                Act::RespawningOn => r.off = false,
                _ => {}
            }
        }
    }
}
