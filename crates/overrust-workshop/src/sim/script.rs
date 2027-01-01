//! The test world (`Config::scripted`): a world where nothing happens
//! unless an action makes it happen, and where actions make happen what
//! they do in the game.
//!
//! The default world fires player events at random and answers unmodelled
//! values from an oracle, which is right for profiling a mode but useless
//! for testing one: a test must see the events its own actions cause,
//! with their real event values, and nothing else. Here:
//!
//! * `Damage`, `Heal` and `Kill` fire `Player Took Damage` / `Player Dealt
//!   Damage`, `Player Received Healing` / `Player Dealt Healing`, and
//!   `Player Died` / `Player Dealt Final Blow` / `Player Earned
//!   Elimination`, with `Attacker`, `Victim`, `Healer`, `Healee`, `Event
//!   Damage` and `Event Healing` set from the action's arguments;
//! * `Create Dummy Bot` and `Destroy Dummy Bot` add and remove players and
//!   fire `Player Joined Match` and `Player Left Match`; every player of
//!   the world joins at the start;
//! * `Start Holding Button` and `Stop Holding Button` are what `Is Button
//!   Held` reads; `Press Button` is not (the game showed on 2026-12-01 that
//!   a press does not start an `Is Button Held` rule, check T9); `Kill`
//!   with no killer has the victim as `Attacker` (check T5); `Start
//!   Forcing Player To Be Hero` sets `Hero Of`, `Move Player To Team` sets
//!   `Team Of` and `Slot Of`; the score actions set `Score Of` and `Team
//!   Score`.
//!
//! An event an action causes reaches the rules in the next tick (check A1
//! verified in game that it does not interrupt the acting rule). Which of
//! these choices the game has confirmed is listed in `docs/testing.md`
//! and checked by `verify/events.ovr`.

use super::{Instance, Sim, SimPlayer, Value};
use overrust_catalog::{ActionId, EventId, catalog};
use std::sync::OnceLock;

/// Values of the player event a rule is running for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EventData {
    /// The other player of the event: `Attacker` in `Player Took Damage`,
    /// `Victim` in `Player Dealt Damage`, and so on (`None`: null).
    pub other: Option<u8>,
    /// `Event Damage` or `Event Healing`.
    pub amount: f64,
    /// A death that `Kill` caused (unconfirmed in game, check A1).
    pub kill: bool,
}

/// An event an action caused, for the rules of the next tick.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fired {
    pub event: EventId,
    pub player: u8,
    pub data: EventData,
    /// Only rules with no team, slot or hero filter run for it
    /// (`sched.join-slot-left`).
    pub unfiltered_only: bool,
}

/// A dummy bot that gave way to a joining player and leaves one tick
/// after the join (`sched.join-slot-tick`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Displaced {
    pub bot: u8,
    /// The host's join displaced it: its slot reads the bot, not the host.
    pub by_host: bool,
}

/// The test world's own state, beside `Sim::world`.
#[derive(Default)]
pub(crate) struct Script {
    pub on: bool,
    /// The bot world (`Config::bots`): only the bot actions and
    /// `Is Dummy Bot` are applied, in a world not scripted.
    pub bots: bool,
    /// Events fired this tick, delivered in the next.
    pub queue: Vec<Fired>,
    /// Events being delivered this tick.
    pub delivering: Vec<Fired>,
    /// Whether a player has several events of one kind among them.
    pub several: bool,
    /// The rules offered such events this tick, by event and player.
    pub offered: Vec<(EventId, u8, usize)>,
    /// Players added this tick, whose rule instances are still to be made.
    pub joined: Vec<u8>,
    /// The bot the last `Create Dummy Bot` made, with the count of
    /// `Last Created Entity` creations it is: while no other creation
    /// follows, `Last Created Entity` is that bot (`world.bot-entity`).
    pub last_bot: Option<(u32, u8)>,
    /// Per player: has left the match (a destroyed bot).
    pub gone: Vec<bool>,
    /// Bots that gave way in this tick's join and are still present.
    pub displaced: Vec<Displaced>,
    pub bot: Vec<bool>,
    /// Per player: buttons held (bit = variant of the Button enum).
    pub held: Vec<u64>,
    pub score: Vec<f64>,
    /// By team (0 unused, 1, 2).
    pub team_score: [f64; 3],
}

impl Script {
    /// Moves the queued events to this tick's delivery, in order. A rule
    /// that does not wait runs once for each of its own (e22.ow E1); one
    /// still running drops them (check T13 of `verify/events.ovr`). Gives
    /// whether a player has several of one kind.
    pub(crate) fn next_delivery(&mut self) -> bool {
        self.delivering = std::mem::take(&mut self.queue);
        self.offered.clear();
        let d = &self.delivering;
        self.several = d.iter().enumerate().any(|(i, f)| {
            d[..i]
                .iter()
                .any(|e| e.event == f.event && e.player == f.player)
        });
        self.several
    }

    /// Notes that `rule` takes the several events `event` of player `k`;
    /// gives whether another rule took them before it this tick.
    pub(crate) fn offer(&mut self, event: EventId, k: u8, rule: usize) -> bool {
        let shared = (self.offered.iter()).any(|&(e, p, r)| e == event && p == k && r != rule);
        self.offered.push((event, k, rule));
        shared
    }
}

/// Highest slot number a dummy bot may take in a team.
const MAX_SLOT: u8 = 11;

#[derive(Clone, Copy, PartialEq)]
enum Act {
    CreateBot,
    DestroyBot,
    DestroyAllBots,
    Press,
    Hold,
    Release,
    ForceHero,
    MoveToTeam,
    SetScore,
    AddScore,
    SetTeamScore,
    AddTeamScore,
}

fn table() -> &'static [Option<Act>] {
    static T: OnceLock<Vec<Option<Act>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![None; c.actions.len()];
        for (ident, act) in [
            ("create_dummy_bot", Act::CreateBot),
            ("destroy_dummy_bot", Act::DestroyBot),
            ("destroy_all_dummy_bots", Act::DestroyAllBots),
            ("press_button", Act::Press),
            ("start_holding_button", Act::Hold),
            ("stop_holding_button", Act::Release),
            ("start_forcing_player_to_be_hero", Act::ForceHero),
            ("move_player_to_team", Act::MoveToTeam),
            ("set_player_score", Act::SetScore),
            ("modify_player_score", Act::AddScore),
            ("set_team_score", Act::SetTeamScore),
            ("modify_team_score", Act::AddTeamScore),
        ] {
            if let Some(id) = c.action_by_ident(ident) {
                t[usize::from(id.0)] = Some(act);
            }
        }
        t
    })
}

/// The players a `Players` argument names.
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

fn player(v: &Value) -> Option<u8> {
    match v {
        Value::Player(p) => Some(*p),
        _ => None,
    }
}

/// The variant of an enum value (`Team 1` is 1, `All Teams` 0).
fn variant(v: &Value) -> Option<u16> {
    match v {
        Value::Enum(_, k) => Some(*k),
        _ => None,
    }
}

/// The value functions the test world answers itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Query {
    ButtonHeld,
    ScoreOf,
    TeamScore,
    IsBot,
    Host,
    InSpawn,
}

impl<const OBS: bool> Sim<'_, OBS>
where
    Self: super::debug::Hooks,
{
    /// Sets up the test world. Every player of the world joins when the
    /// run seats them ([`Sim::seat`]).
    pub(crate) fn script_init(&mut self) {
        let n = self.world.len();
        self.script = Script {
            on: true,
            gone: vec![false; n],
            bot: vec![false; n],
            held: vec![0; n],
            score: vec![0.0; n],
            ..Script::default()
        };
    }

    /// The players present at the start up to `upto` join: from now on rules
    /// see them. In the test world each fires `Player Joined Match`,
    /// delivered this tick. Elsewhere the join rules fire once on their own,
    /// at their first check (`Instance::once`).
    pub(crate) fn seat(&mut self, upto: usize) {
        let from = self.seated;
        let upto = upto.min(self.present);
        if upto <= from {
            return;
        }
        self.seated = upto;
        for k in from..upto.min(self.world.len()) {
            self.make_room(k);
        }
        self.world_changed(super::memo::Fault::Join);
        if let Some(w) = self.watch.as_deref_mut() {
            w.reseat();
        }
        if !self.script.on {
            return;
        }
        let at = self.script.queue.len();
        for k in from..upto.min(self.world.len()) {
            self.fire("player_joined_match", k, None, 0.0);
        }
        let joined = self.script.queue.split_off(at);
        self.script.delivering.extend(joined);
    }

    /// A player not yet seated holds no slot, so a dummy bot made before
    /// they join may take theirs. The game removes that bot when the player
    /// joins, and the player takes their slot; bots in other slots stay.
    /// Measured for the host in Team 1 (`sched.join-slot`:
    /// `evidence/join-tick-2026-12-07`, S), for any other player's slot,
    /// Team 2 included (`sched.join-slot-other`, O), and for the `Player
    /// Left Match` the bot fires (`sched.join-slot-left`, O, JF). The bot
    /// stays for the join's own tick and goes at the start of the next
    /// (`sched.join-slot-tick`, JF F4 to F6): `Entity Exists` reads it, the
    /// counts include it, and the host's slot reads it; a joining AI's reads
    /// the AI ([`Sim::finish_displaced`]).
    fn make_room(&mut self, k: usize) {
        use super::fidelity::{JOIN_SLOT, JOIN_SLOT_LEFT, JOIN_SLOT_OTHER};
        let (team, slot) = (self.world[k].team, self.world[k].slot);
        let taken: Vec<usize> = (self.present..self.world.len())
            .filter(|&j| {
                let p = &self.world[j];
                p.team == team && p.slot == slot && !self.is_gone(j)
            })
            .collect();
        if taken.is_empty() {
            return;
        }
        // The starting players are the first in the world: the host is 0.
        let by_host = k == 0 && team == 1;
        let rule = if by_host { JOIN_SLOT } else { JOIN_SLOT_OTHER };
        let left = self.handles("player_left_match");
        if self.seated < self.present {
            self.rely(super::fidelity::JOIN_ORDER.dep());
        }
        for j in taken {
            // The event is fired now and reaches the rules in the next tick,
            // when the bot goes; only unfiltered rules take it.
            self.fire_as("player_left_match", j, None, 0.0, true);
            self.script.displaced.push(Displaced {
                bot: j as u8,
                by_host,
            });
            self.rely(rule.dep());
            if left {
                self.rely(JOIN_SLOT_LEFT.dep());
            }
        }
    }

    /// The bots that gave way in the previous tick's join leave the match:
    /// called at the start of each tick.
    pub(crate) fn finish_displaced(&mut self) {
        for d in std::mem::take(&mut self.script.displaced) {
            let j = usize::from(d.bot);
            if !self.has_left(j) {
                self.remove_player(j);
            }
        }
    }

    /// The bot a joining host displaced that holds `slot` of `team` in the
    /// join's tick: the slot reads the bot, not the host (JF F4, code 0).
    pub(crate) fn displaced_in_slot(&self, slot: f64, team: u8) -> Option<usize> {
        self.script.displaced.iter().find_map(|d| {
            let p = &self.world[usize::from(d.bot)];
            (d.by_host && p.team == team && f64::from(p.slot) == slot).then_some(usize::from(d.bot))
        })
    }

    /// Whether a compiled rule of the program runs on player event `event`.
    fn handles(&self, event: &str) -> bool {
        self.left_rules(event, false)
    }

    /// Whether a compiled rule of the program runs on player event `event`
    /// with a team, slot or hero filter.
    fn handles_filtered(&self, event: &str) -> bool {
        self.left_rules(event, true)
    }

    fn left_rules(&self, event: &str, filtered: bool) -> bool {
        let Some(event) = self.cat.event_by_ident(event) else {
            return false;
        };
        self.prog.rules.iter().enumerate().any(|(i, r)| {
            self.rule_code[i].is_some()
                && matches!(&r.event, crate::ir::EventHeader::Player { event: e, team, player }
                    if *e == event && (!filtered || !self.filter(team, player).is_all()))
        })
    }

    /// Player `k`, present at the start, has not joined yet.
    pub(crate) fn unseated(&self, k: usize) -> bool {
        (self.seated..self.present).contains(&k)
    }

    /// Sets up the bot world: the configured players are present and
    /// none is a bot. Nothing fires: the world's events stay synthetic.
    pub(crate) fn bots_init(&mut self) {
        let n = self.world.len();
        self.script = Script {
            bots: true,
            gone: vec![false; n],
            bot: vec![false; n],
            held: vec![0; n],
            score: vec![0.0; n],
            ..Script::default()
        };
    }

    /// Player `k` is not in the match for the rules: not yet seated, or
    /// left.
    pub(crate) fn is_gone(&self, k: usize) -> bool {
        self.unseated(k) || self.has_left(k)
    }

    /// Player `k` has left the match (a player not yet seated has not).
    pub(crate) fn has_left(&self, k: usize) -> bool {
        self.script.gone.get(k).copied().unwrap_or(false)
    }

    /// Fires `event` for player `k` in the next tick.
    ///
    /// (See [`Script::next_delivery`] for several of one kind.)
    pub(crate) fn fire(&mut self, event: &str, k: usize, other: Option<usize>, amount: f64) {
        self.fire_as(event, k, other, amount, false);
    }

    fn fire_as(
        &mut self,
        event: &str,
        k: usize,
        other: Option<usize>,
        amount: f64,
        unfiltered_only: bool,
    ) {
        let (Some(event), Ok(player)) = (self.cat.event_by_ident(event), u8::try_from(k)) else {
            return;
        };
        self.script.queue.push(Fired {
            event,
            player,
            data: EventData {
                other: other.and_then(|o| u8::try_from(o).ok()),
                amount,
                kill: false,
            },
            unfiltered_only,
        });
    }

    /// The `nth` event `event` of player `k` delivered this tick to rule
    /// `rule`, from 0, if there is one. A leave that only unfiltered rules see is not delivered to
    /// a rule with a team, slot or hero filter.
    pub(crate) fn delivered(
        &self,
        event: EventId,
        k: Option<u8>,
        rule: usize,
        nth: usize,
    ) -> Option<EventData> {
        let k = k?;
        let f = self
            .script
            .delivering
            .iter()
            .filter(|f| f.event == event && f.player == k)
            .nth(nth)?;
        if f.unfiltered_only
            && let crate::ir::EventHeader::Player { team, player, .. } =
                &self.prog.rules[rule].event
            && !self.filter(team, player).is_all()
        {
            return None;
        }
        Some(f.data)
    }

    /// The events of a player's damage, healing or death (called from the
    /// world model with the amounts the action actually dealt). Damage and
    /// healing with no source change health but fire no event, as the
    /// game showed on 2026-11-28 (`verify.ovr`, check A1).
    pub(crate) fn damaged(&mut self, victim: usize, by: Option<usize>, dealt: f64) {
        if dealt > 0.0 {
            self.held.dealt(victim, by);
        }
        if dealt > 0.0 && by.is_none() {
            self.rely(super::fidelity::DAMAGE_NULL.dep());
        }
        let Some(a) = by.filter(|_| dealt > 0.0) else {
            return;
        };
        self.fire("player_took_damage", victim, by, dealt);
        self.fire("player_dealt_damage", a, Some(victim), dealt);
    }

    pub(crate) fn healed(&mut self, healee: usize, by: Option<usize>, healed: f64) {
        if healed > 0.0 {
            self.held.dealt(healee, by);
        }
        if healed > 0.0 && by.is_none() {
            self.rely(super::fidelity::HEAL_NULL.dep());
        }
        let Some(h) = by.filter(|_| healed > 0.0) else {
            return;
        };
        self.fire("player_received_healing", healee, by, healed);
        self.fire("player_dealt_healing", h, Some(healee), healed);
    }

    /// With no killer, `Attacker` is the victim: the game's `Kill(p, Null)`
    /// gives a `Player Died` whose `Attacker` is not null (check T5,
    /// 2026-12-01).
    pub(crate) fn died(&mut self, victim: usize, by: Option<usize>, kill: bool) {
        self.fire("player_died", victim, by.or(Some(victim)), 0.0);
        if let Some(f) = self.script.queue.last_mut() {
            f.data.kill = kill;
        }
        if let Some(a) = by.filter(|&a| a != victim) {
            self.fire("player_dealt_final_blow", a, Some(victim), 0.0);
            self.fire("player_earned_elimination", a, Some(victim), 0.0);
        }
    }

    /// The player an action's `damager`, `healer` or `killer` names.
    pub(crate) fn source(&self, v: &Value) -> Option<usize> {
        player(v)
            .map(usize::from)
            .filter(|&k| k < self.world.len() && !self.is_gone(k))
    }

    /// The test world's actions: bots, buttons, heroes and scores.
    pub(crate) fn script_action(&mut self, id: ActionId, args: &[Value]) {
        let Some(&Some(act)) = table().get(usize::from(id.0)) else {
            return;
        };
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        let present = |s: &Self, ps: Vec<usize>| -> Vec<usize> {
            ps.into_iter()
                .filter(|&k| k < s.world.len() && !s.is_gone(k))
                .collect()
        };
        match act {
            Act::CreateBot => {
                let hero = variant(&arg(0)).unwrap_or(0);
                let team = variant(&arg(1)).unwrap_or(0) as u8;
                let slot = arg(2).to_num();
                let pos = match arg(3) {
                    Value::Vector(v) => v,
                    _ => [0.0; 3],
                };
                self.create_bot(hero, team, slot, pos);
            }
            Act::DestroyBot => {
                let team = variant(&arg(0)).unwrap_or(0) as u8;
                let slot = arg(1).to_num();
                let found: Vec<usize> = (0..self.world.len())
                    .filter(|&k| {
                        let p = &self.world[k];
                        self.script.bot[k]
                            && !self.is_gone(k)
                            && (team == 0 || p.team == team)
                            && f64::from(p.slot) == slot
                    })
                    .collect();
                for k in found {
                    self.destroyed(k, false);
                }
            }
            Act::DestroyAllBots => {
                for k in 0..self.world.len() {
                    if self.script.bot[k] && !self.is_gone(k) {
                        self.destroyed(k, true);
                    }
                }
            }
            // A press is not a hold for `Is Button Held` (check T9).
            Act::Press => {}
            Act::Hold | Act::Release => {
                let Some(bit) = variant(&arg(1)).filter(|&b| b < 64).map(|b| 1u64 << b) else {
                    return;
                };
                for k in present(self, players(&arg(0))) {
                    if act == Act::Hold {
                        self.script.held[k] |= bit;
                    } else {
                        self.script.held[k] &= !bit;
                    }
                }
            }
            Act::ForceHero => {
                let Some(hero) = variant(&arg(1)) else { return };
                for k in present(self, players(&arg(0))) {
                    if self.world[k].hero != hero {
                        self.held.hero_changed(k);
                        // The new hero's pools, full, at the same share of
                        // the hero's maximum (`world.health-pools`).
                        let pl = &mut self.world[k];
                        let pct = pl.max_health / super::heroes::max_health(pl.hero);
                        pl.max_health = super::heroes::max_health(hero) * pct;
                        if pl.alive {
                            pl.health = pl.max_health;
                        }
                        self.rely(super::fidelity::HEALTH_POOLS.dep());
                    }
                    self.world[k].hero = hero;
                    self.world_changed(super::memo::Fault::Hero);
                }
            }
            Act::MoveToTeam => {
                let team = variant(&arg(1)).unwrap_or(0) as u8;
                let slot = arg(2).to_num();
                for k in present(self, players(&arg(0))) {
                    self.rely(super::fidelity::MOVE_TO_TEAM.dep());
                    self.move_to_team(k, team, slot);
                }
            }
            Act::SetScore | Act::AddScore => {
                self.rely(super::fidelity::SCORE_ACTIONS.dep());
                let n = arg(1).to_num();
                for k in present(self, players(&arg(0))) {
                    let s = &mut self.script.score[k];
                    *s = if act == Act::SetScore { n } else { *s + n };
                }
            }
            Act::SetTeamScore | Act::AddTeamScore => {
                self.rely(super::fidelity::TEAM_SCORE_ACTIONS.dep());
                let team = variant(&arg(0)).unwrap_or(0) as usize;
                let n = arg(1).to_num();
                // Teams 1 and 2 (0 means both).
                for (t, s) in self
                    .script
                    .team_score
                    .iter_mut()
                    .enumerate()
                    .skip(1)
                    .take(2)
                {
                    if team == 0 || team == t {
                        *s = if act == Act::SetTeamScore { n } else { *s + n };
                    }
                }
            }
        }
    }

    /// Moves player `k` to `team` (1 or 2) and `slot` (negative: the first
    /// free one), if that slot is free; otherwise it stays where it is. Only
    /// the team and slot change here: what else the game does to a moved
    /// player (a respawn, say) is not modelled.
    fn move_to_team(&mut self, k: usize, team: u8, slot: f64) {
        if !matches!(team, 1 | 2) {
            return;
        }
        let taken = |s: &Self, n: u8| {
            (0..s.world.len()).any(|j| {
                let p = &s.world[j];
                j != k && p.team == team && p.slot == n && !s.is_gone(j)
            })
        };
        let slot = if slot < 0.0 {
            (0..=MAX_SLOT).find(|&n| !taken(self, n))
        } else if slot.fract() == 0.0 && slot <= f64::from(MAX_SLOT) && !taken(self, slot as u8) {
            Some(slot as u8)
        } else {
            None
        };
        if let Some(slot) = slot {
            let p = &mut self.world[k];
            p.team = team;
            p.slot = slot;
            self.world_changed(super::memo::Fault::Team);
        }
    }

    /// A dummy bot in `team` (`0`: the team with fewer players) and `slot`
    /// (negative: the first free one), if that slot is free.
    fn create_bot(&mut self, hero: u16, team: u8, slot: f64, pos: [f64; 3]) {
        let named = matches!(team, 1 | 2) && slot >= 0.0;
        let count = |s: &Self, t: u8| {
            (0..s.world.len())
                .filter(|&k| s.world[k].team == t && !s.is_gone(k))
                .count()
        };
        let team = match team {
            1 | 2 => team,
            _ if count(self, 2) < count(self, 1) => 2,
            _ => 1,
        };
        let taken = |s: &Self, n: u8| {
            (0..s.world.len()).any(|k| {
                let p = &s.world[k];
                p.team == team && p.slot == n && !s.is_gone(k)
            })
        };
        let slot = if slot < 0.0 {
            (0..=MAX_SLOT).find(|&n| !taken(self, n))
        } else if slot.fract() == 0.0 && slot <= f64::from(MAX_SLOT) && !taken(self, slot as u8) {
            Some(slot as u8)
        } else {
            None
        };
        if !named || slot.is_none() {
            self.rely(super::fidelity::BOT_SLOT.dep());
        }
        let Some(slot) = slot else { return };
        let k = self.world.len();
        if k >= 255 {
            return;
        }
        self.world.push(SimPlayer::new(slot, team, hero, pos));
        self.respawn_at.push(None);
        self.respawning
            .push(super::world::Respawning::after(self.respawn_ticks));
        self.modifiers.push(super::world::Modifiers::default());
        self.hurt_by_enemy.push(None);
        self.died_now.push(false);
        self.killed.push(false);
        self.killed_now.push(false);
        self.death_pending.push(false);
        self.pvars.push(Vec::new());
        let s = &mut self.script;
        s.gone.push(false);
        s.bot.push(true);
        s.held.push(0);
        s.score.push(0.0);
        s.joined.push(k as u8);
        // The creation is counted after this action (`entities::Live`).
        s.last_bot = Some((self.live.made(0) + 1, k as u8));
        self.world_changed(super::memo::Fault::Join);
        self.held.joined(k);
        // The bot fires `Player Joined Match` in every world that adds it
        // (row 2j D9, measured 2026-12-07).
        self.fire("player_joined_match", k, None, 0.0);
        if !self.script.on {
            self.rely(super::fidelity::BOT_BEHAVIOUR.dep());
        }
    }

    /// Player `k` leaves the match: `Player Left Match` fires for it, and
    /// its other rules stop.
    fn leave(&mut self, k: usize) {
        // A bot that gave way in this tick already fired its leave: one bot
        // fires at most one (what the game does is not measured:
        // `sched.destroy-left`).
        let pending = self
            .script
            .displaced
            .iter()
            .any(|d| usize::from(d.bot) == k);
        self.remove_player(k);
        if pending {
            self.script.displaced.retain(|d| usize::from(d.bot) != k);
            self.rely(super::fidelity::DESTROY_LEFT.dep());
            return;
        }
        self.fire("player_left_match", k, None, 0.0);
    }

    /// A bot removed by `Destroy Dummy Bot` (`all`: `Destroy All Dummy
    /// Bots`) fired `Player Left Match`. Measured for the first, a rule with
    /// no filter (verify/events.ovr T8); a filtered rule, and the second
    /// action, are assumed (`sched.destroy-left`).
    fn destroyed(&mut self, k: usize, all: bool) {
        if all || self.handles_filtered("player_left_match") {
            self.rely(super::fidelity::DESTROY_LEFT.dep());
        }
        self.leave(k);
    }

    fn remove_player(&mut self, k: usize) {
        self.clear_player_vars(k as u8);
        self.script.gone[k] = true;
        if self.live.leave(k as u8) > 0 {
            self.rely(super::fidelity::ENTITY_AFTER_LEAVE.dep());
        }
        self.world_changed(super::memo::Fault::Leave);
    }

    /// The rule instances of a player who joined after the start, in rule
    /// order (see [`Sim::instances`]).
    pub(super) fn player_instances(&self, k: usize) -> Vec<Instance> {
        let each = self.cat.event_by_ident("ongoing_each_player");
        let mut out = Vec::new();
        for (i, r) in self.prog.rules.iter().enumerate() {
            if self.rule_code[i].is_none() {
                continue;
            }
            let crate::ir::EventHeader::Player {
                event,
                team,
                player,
            } = &r.event
            else {
                continue;
            };
            let f = self.filter(team, player);
            let ongoing = Some(*event) == each;
            // An `Ongoing - Each Player` rule's filter is checked at every
            // check (see `Sim::instances`).
            let refilter = ongoing && !f.is_all();
            if !refilter && !f.passes(&self.world[k]) {
                continue;
            }
            out.push(Instance {
                rule: i,
                ev: Some(k as u8),
                fires: None,
                queued: (!ongoing).then_some(*event),
                latched: false,
                period: self.event_period,
                died: false,
                once: false,
                spent: false,
                filter: refilter.then_some(f),
                last_cond: None,
                thread: None,
            });
        }
        self.join_rules_first(out)
    }

    /// A value the test world answers, from its evaluated arguments.
    pub(crate) fn query(&self, q: Query, args: &[Value], ev: Option<u8>) -> Value {
        self.read_world_all(super::memo::ID);
        let who = |i: usize| -> Option<usize> {
            let p = match args.get(i) {
                Some(v) => player(v),
                None => ev,
            };
            p.map(usize::from)
                .filter(|&k| k < self.world.len() && !self.is_gone(k))
        };
        match q {
            Query::ButtonHeld => {
                let (Some(k), Some(b)) = (who(0), args.get(1).and_then(variant)) else {
                    return Value::Bool(false);
                };
                let bit = if b < 64 { 1u64 << b } else { 0 };
                Value::Bool(self.script.held[k] & bit != 0)
            }
            Query::ScoreOf => who(0).map_or(Value::ZERO, |k| Value::num(self.script.score[k])),
            Query::TeamScore => {
                let t = args.first().and_then(variant).unwrap_or(0) as usize;
                Value::num(self.script.team_score.get(t).copied().unwrap_or(0.0))
            }
            Query::IsBot => Value::Bool(who(0).is_some_and(|k| self.script.bot[k])),
            // The first player of the world who is no bot: no world of
            // players without a script has any (`bot` is empty there).
            Query::Host => (0..self.world.len())
                .find(|&k| !self.script.bot.get(k).copied().unwrap_or(false) && !self.is_gone(k))
                .map_or(Value::Null, |k| Value::Player(k as u8)),
            // Players of the test world are out in the map.
            Query::InSpawn => Value::Bool(false),
        }
    }
}
