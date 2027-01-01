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
//! What the game does beyond that (armour, damage of weapons, statuses,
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

/// Ticks after damage from the other team in which a `Heal` gives less.
/// The game's end lies between the two below (e30.ow D2 and D3); 2.5 s is
/// assumed (`fidelity::HEAL_REDUCED_OTHER`).
const REDUCED_TICKS: u32 = 156;
/// Ana's was read up to here: waits of 2 s and 0.05 s.
const ANA_READ_TICKS: u32 = 130;
/// Soldier: 76's and Reinhardt's up to here: two waits of 0.05 s.
const OTHERS_READ_TICKS: u32 = 8;
/// Its absence was read from here, for Ana: waits of 3 s and 0.05 s.
const ANA_UNREDUCED_TICKS: u32 = 190;

/// A player's last loss of health to one of the other team.
#[derive(Clone, Copy)]
pub(crate) struct Hurt {
    tick: u32,
    /// The hero they were.
    hero: u16,
    /// They have died since.
    died: bool,
}

/// What a `Heal` `ago` ticks after damage from the other team is multiplied
/// by, and whether that was read in the game (e30.ow).
fn after_damage(hero: u16, ago: u32) -> (f64, bool) {
    static READ: OnceLock<[Option<u16>; 3]> = OnceLock::new();
    let [ana, soldier, reinhardt] =
        *READ.get_or_init(|| ["Ana", "Soldier: 76", "Reinhardt"].map(super::heroes::variant_named));
    let h = Some(hero);
    let read = if h == ana {
        ago <= ANA_READ_TICKS || ago >= ANA_UNREDUCED_TICKS
    } else {
        (h == soldier || h == reinhardt) && ago <= OTHERS_READ_TICKS
    };
    let factor = match ago <= REDUCED_TICKS {
        true if h == reinhardt => 0.85,
        true => 0.7,
        false => 1.0,
    };
    (factor, read)
}

/// How a player respawns.
#[derive(Clone, Copy)]
pub(crate) struct Respawning {
    /// Ticks from death to respawn: the world's own, or less under a
    /// `Set Respawn Max Time`.
    pub delay: u32,
    /// Built-in respawning disabled: the player stays dead.
    pub off: bool,
    /// A respawn action changed it (`world.respawn-settings`).
    pub set: bool,
}

impl Respawning {
    /// Nothing set: a respawn `delay` ticks after the death.
    pub(crate) fn after(delay: u32) -> Self {
        Self {
            delay,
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
            Value::Num(_) if act == Act::Teleport => {
                self.rely(super::fidelity::TELEPORT_TO_NUMBER.dep());
                Some([0.0; 3])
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
                Act::Damage => self.damage_scale(dealer, p),
                Act::Heal if arg(2).to_num() > 0.0 => self.heal_scale(dealer, p),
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
                // Within 1 and the pool: 0 leaves the player alive at 1
                // (e21.ow S2, `world.set-health`).
                Act::SetHealth if pl.alive => {
                    pl.health = arg(1).to_num().min(pl.max_health).max(1.0);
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
                    Act::Damage if was_alive => {
                        let enemy = by.is_some_and(|k| self.world[k].team != self.world[p].team);
                        if enemy && after < before {
                            self.hurt_by_enemy[p] = Some(Hurt {
                                tick: self.tick,
                                hero: self.world[p].hero,
                                died: false,
                            });
                        }
                        self.damaged(p, by, before - after);
                    }
                    Act::Heal if was_alive => self.healed(p, by, after - before),
                    _ => {}
                }
                if was_alive && !alive && matches!(act, Act::Damage | Act::Kill) {
                    self.held.died(p, by);
                    self.died_since_hurt(p);
                    self.died(p, by, act == Act::Kill);
                }
            }
        }
    }

    /// What an amount of damage from `dealer` to `p` is multiplied by: the
    /// dealer's dealt and the target's received modifier.
    fn damage_scale(&mut self, dealer: Option<usize>, p: usize) -> f64 {
        let d = dealer
            .and_then(|k| self.modifiers.get(k))
            .map_or(1.0, |m| m.damage_dealt);
        let r = self.modifiers.get(p).map_or(1.0, |m| m.damage_received);
        if d != 1.0 || r != 1.0 {
            self.rely(super::fidelity::DAMAGE_MODIFIERS.dep());
        }
        d * r
    }

    /// What a `Heal` of `p` is multiplied by: `p`'s healing received (the
    /// healer's healing dealt does nothing), and less for a while after
    /// damage from the other team.
    fn heal_scale(&mut self, dealer: Option<usize>, p: usize) -> f64 {
        use super::fidelity as f;
        let r = self.modifiers.get(p).map_or(1.0, |m| m.healing_received);
        let dealt = dealer
            .and_then(|k| self.modifiers.get(k))
            .is_some_and(|m| m.healing_dealt != 1.0);
        if r != 1.0 || dealt {
            self.rely(f::HEALING_MODIFIERS.dep());
        }
        let Some(hurt) = self.hurt_by_enemy.get(p).copied().flatten() else {
            return r;
        };
        // Alive only: a dead player is not healed.
        let Some(hero) = self.world.get(p).filter(|pl| pl.alive).map(|pl| pl.hero) else {
            return r;
        };
        let (factor, read) = after_damage(hero, self.tick.saturating_sub(hurt.tick));
        if !read || hurt.died || hurt.hero != hero {
            self.rely(f::HEAL_REDUCED_OTHER.dep());
        } else if factor != 1.0 {
            self.rely(f::HEAL_REDUCED.dep());
        }
        r * factor
    }

    /// A player died: whether a respawn ends the reduction was not read.
    pub(crate) fn died_since_hurt(&mut self, p: usize) {
        if let Some(Some(h)) = self.hurt_by_enemy.get_mut(p) {
            h.died = true;
        }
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

    /// `Set Respawn Max Time` and built-in respawning off or on. A maximum
    /// of 1, 3 and 6 s gave 2, 2 and 4 s in the game (e22.ow B1, B4, B2):
    /// 2 s less than the maximum, and at least 2 s. Other maximums follow
    /// that rule here, unread, and none makes a respawn later.
    fn respawn_setting(&mut self, act: Act, who: &Value, seconds: f64) {
        let longest = self.respawn_ticks;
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
                    let ticks = ((seconds - 2.0).max(2.0) * 62.5).round();
                    r.delay = longest.min((ticks as u32).saturating_add(1));
                }
                Act::RespawningOff => r.off = true,
                Act::RespawningOn => r.off = false,
                _ => {}
            }
        }
    }
}
