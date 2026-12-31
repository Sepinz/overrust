//! A simulator for Workshop programs.
//!
//! It runs a [`Program`] tick by tick in a small simulated world (a few
//! players, no map) and records every action that acts on the game, such
//! as messages, HUDs and effects, with its evaluated arguments: the
//! program's *observable behaviour*. Two programs with the same behaviour
//! produce the same [`Outcome::effects`].
//!
//! That makes it the judge of the optimiser: the differential tests run
//! each program compiled with and without every optimisation and compare
//! the effects and the final values of the declared variables. It also
//! counts the work done (actions executed and values evaluated, overall and
//! in the busiest tick), a measure of server load that element counts miss.
//!
//! The simulator models rules (`Ongoing` events, conditions, waits and their
//! behaviours, `Loop`, `Abort`, `Skip`), subroutines (`Call Subroutine`,
//! `Start Rule`), variables, and the pure values: arithmetic, logic,
//! arrays, vectors, strings and the simulated players. Other values come
//! from an oracle (see `eval`). Player events (`Player Died`, ...) fire on a
//! fixed pseudo-random schedule, so that the rules of a game mode run.
//! Where the game's behaviour is unknown the simulator picks a rule and
//! applies it consistently.

mod chase;
pub mod churn;
pub mod clip;
pub mod compare;
pub mod debug;
pub(crate) mod entities;
pub mod entity_work;
pub(crate) mod eval;
pub(crate) mod exec;
pub(crate) use exec::MAX_CALL_DEPTH;
mod effect_log;
mod marks;
use marks::counts_run;
pub use marks::{Mark, profile_counts_on_change, profile_counts_on_change_marked};
pub mod fidelity;
mod filter;
mod groups;
mod held;
mod held_audit;
mod held_derive;
mod heroes;
mod memo;
pub mod never_ran;
mod onchange;
mod oracle;
mod order;
pub mod prices;
pub mod proposed;
mod recurring;
pub mod reeval;
pub mod scenario;
mod script;
mod shown;
mod strings;
pub mod value;
pub mod work;
mod world;

use crate::ir::{EventHeader, Program, Src};
use crate::special::Special;
pub use eval::CREATIONS;
use eval::Op;
use exec::{Ins, Thread, Turn, Wait};
pub use onchange::{checked_every_tick, unchanged_distances};
use overrust_catalog::{ActionId, BaseTy, Catalog, catalog};
use std::collections::BTreeMap;
pub use value::Value;
pub use work::{Class, CondWork, ConditionModel, Work};

/// The one body of [`Sim::count_value`] and [`Sim::count_values`]: a
/// replayed condition (`memo.rs`) counts its values in one go, exactly as
/// evaluating them one by one did. A macro rather than a call so that
/// counting one value, the simulator's commonest step, stays as fast as
/// it was (a call measured 1.2% slower on the corpus).
macro_rules! count_values {
    ($s:ident, $n:expr) => {{
        let n: u64 = $n;
        $s.evaluated += n;
        if $s.quiet || $s.apart {
            return;
        }
        if !$s.in_conditions
            && let Some(v) = &mut $s.entry_values
            && let Some(x) = v.get_mut($s.entry.0).and_then(|r| r.get_mut($s.entry.1))
        {
            *x += n;
        }
        $s.cost.values += n;
        $s.tick_values += n;
        let w = $s.work.get_mut($s.current);
        if $s.in_conditions {
            $s.cost.condition_values += n;
            if let Some(w) = w {
                w.condition_values += n;
            }
        } else if let Some(w) = w {
            w.values += n;
        }
    }};
}

/// Seconds per server tick.
pub const TICK: f64 = 0.016;

/// A player of the simulated world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimPlayer {
    /// Slot within the team.
    pub slot: u8,
    /// 1 or 2.
    pub team: u8,
    /// Variant of the Hero enum.
    pub hero: u16,
    pub alive: bool,
    /// World state that actions change (`world.rs`).
    pub health: f64,
    pub max_health: f64,
    pub position: [f64; 3],
}

impl SimPlayer {
    /// A living player of `hero` at full health: the hero's maximum, as
    /// measured (`verify/heroes-observed.txt`, `world.hero-health`).
    pub fn new(slot: u8, team: u8, hero: u16, position: [f64; 3]) -> SimPlayer {
        let max = heroes::max_health(hero);
        SimPlayer {
            slot,
            team,
            hero,
            alive: true,
            health: max,
            max_health: max,
            position,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub ticks: u32,
    pub players: Vec<SimPlayer>,
    /// Seed of random values and of the oracle.
    pub seed: u64,
    /// Actions one tick may execute before the run stops (a program that
    /// loops without waiting would crash the server). A safety net behind
    /// [`Self::tick_budget`].
    pub max_actions_per_tick: u64,
    /// Work units one tick may do before the run stops, as the game stops
    /// a server on work inside one tick (an action 1, a value 0.25: the
    /// provisional prices of [`TICK_UNITS`]); `None`: no budget, only
    /// the action cap. Provisional until S7 fits prices and the budget
    /// from load sittings (`sched.tick-budget`).
    pub tick_budget: Option<f64>,
    /// On average, ticks between two firings of a player event for one
    /// player (0: player events never fire).
    pub event_period: u32,
    /// The same for the rare events: deaths, eliminations, final blows,
    /// players joining and leaving (0: as `event_period`).
    pub rare_event_period: u32,
    /// On average, ticks between two deaths of one player that no action
    /// caused (0: players die only when an action kills them).
    pub death_period: u32,
    /// The test world (`script.rs`): actions cause the events they cause
    /// in the game (damage, healing, deaths, bots joining and leaving),
    /// and buttons, heroes and scores are what actions set.
    pub scripted: bool,
    /// The bot world: in a world not scripted, `Create Dummy Bot` and the
    /// actions that destroy bots add and remove players, whose rules run
    /// (`world.bot-behaviour`). Off by default and in every standard
    /// scenario; the `bots` scenario turns it on.
    pub bots: bool,
    /// Where the game's schedule is not known: the simulator's choice by
    /// default, an alternative to compare with (`--fidelity strict`).
    pub schedule: Schedule,
    /// Record the work of every tick by class, with the values of these
    /// globals at the tick's end (`Outcome::series`); `None`: no record.
    /// For the load model (S7), which prices work tick by tick.
    pub series: Option<Vec<String>>,
}

/// The schedule a run follows where the game's is not measured (S3 of
/// `docs/design/simulator-fidelity.md`). The default is the simulator's
/// own; the alternatives show whether an outcome depends on the choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Schedule {
    /// The order rules run in within a tick after the first
    /// (`sched.order-mixed`). The first tick is not affected: there the
    /// global rules' first pass runs before any player is present
    /// (`s1-init-order`).
    pub order: Order,
    /// Conditions reading a value the game samples, or one whose sampling
    /// is not measured (`cond.sampled`, `cond.volatile`), are re-checked
    /// only every this many ticks, each rule instance at its own phase,
    /// and keep their last result between. 0 or 1: every tick.
    pub sample_every: u32,
    /// When the players present at the start join (`sched.join-tick`).
    pub join: Join,
}

/// The order rules run in within a tick (`sched.order-mixed`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// The rules whose wait ignoring its condition ends in the tick resume
    /// first, in list order; then every global rule's conditions are
    /// checked before every player rule's (each kind in list order), and
    /// a wait with Abort When False or Restart When True resumes in its
    /// rule's place, after its condition is checked. The order
    /// schedule.ow Q2 showed (2026-12-09, again 2026-12-10): a write
    /// after a wait started two global rules and a player rule, listed
    /// global, player, global, and they ran global, global, player. With
    /// one player in game; more players, and when a conditional wait
    /// resumes, not checked.
    ResumedFirst,
    /// All rules in list order, a resumed wait in its rule's place (the
    /// simulator's order before Q2; an alternative).
    Listed,
    /// Every player rule before every global rule, each kind in list
    /// order (an alternative).
    PlayersFirst,
    /// A trial: the player rules, then the global rules, in each kind the
    /// waits that end first; a rule started by `Start Rule` runs right
    /// after the turn of the rule that started it. It gives what e22.ow R0
    /// and R1 read (2026-12-31) and what schedule.ow Q2 did.
    #[default]
    PlayersThenGlobals,
}

/// When the players present at the start of a run join the match. The game
/// runs the global rules' first pass with no player present
/// (`s1-init-order`), and the players join about a second later: 49 to 84
/// ticks after the first pass in eight runs, the host first, lobby AI over
/// the following ticks (`evidence/join-tick-2026-12-07`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// The first player joins this many ticks after the first pass (at
    /// least 1), at the start of that tick before its rules run; each
    /// further player one tick after the one before, in world order.
    /// The default, [`JOIN_DELAY_TICKS`], keeps runs deterministic; the
    /// game's delay varies from run to run. The spread is not modelled:
    /// in game, lobby AI joined over the 21 to 26 ticks after the host
    /// (J6: the host at 56, the last AI at 77 and 82).
    After(u32),
    /// Everyone joins in the first pass's tick, right after it. Not what the
    /// game does: for tests that need the players from the start.
    SameTick,
    /// Everyone joins at the start of the next tick. Not what the game does
    /// either: for tests of the order of the first ticks.
    NextTick,
}

/// The default delay of [`Join::After`]: about a second, inside the 49 to
/// 84 ticks measured.
pub const JOIN_DELAY_TICKS: u32 = 60;

/// The earliest and latest delays of the host's join measured in game
/// (`evidence/join-tick-2026-12-07`, J): `--fidelity strict` runs a test
/// with players at both.
pub const JOIN_DELAY_MEASURED: [u32; 2] = [49, 84];

#[cfg(test)]
impl Schedule {
    /// The default schedule with the players present from the first tick
    /// (`Join::SameTick`): for tests of anything but the join.
    pub(crate) fn from_start() -> Schedule {
        Schedule {
            join: Join::SameTick,
            ..Schedule::default()
        }
    }
}

#[cfg(test)]
impl Config {
    /// The default world with the players present from the first tick
    /// (`Join::SameTick`): for tests of anything but the join.
    pub(crate) fn from_start() -> Config {
        Config {
            schedule: Schedule::from_start(),
            ..Config::default()
        }
    }
}

impl Default for Join {
    fn default() -> Join {
        Join::After(JOIN_DELAY_TICKS)
    }
}

impl Join {
    /// The tick the first player joins in.
    pub fn first_tick(self) -> u32 {
        match self {
            Join::SameTick => 0,
            Join::NextTick => 1,
            Join::After(d) => d.max(1),
        }
    }

    /// How many of the players present at the start have joined by the
    /// start of `tick`, before its rules run (`Join::SameTick` seats them
    /// later, between the first pass and the player rules).
    fn seated_by(self, tick: u32, present: usize) -> usize {
        match self {
            Join::SameTick if tick > 0 => present,
            Join::SameTick => 0,
            _ if tick < self.first_tick() => 0,
            Join::NextTick => present,
            Join::After(_) => present.min((tick - self.first_tick()) as usize + 1),
        }
    }
}

/// The sampling period of the late schedule: the game saw about a
/// quarter of the rises of `Position Of` and ray casts (check A20: 0.24
/// and 0.20).
pub const LATE_SAMPLING_TICKS: u32 = 4;

impl Default for Config {
    /// Ten seconds with two players in each team.
    fn default() -> Config {
        let p = |slot: u8, team: u8, hero| {
            SimPlayer::new(
                slot,
                team,
                hero,
                [
                    10.0 * f64::from(team) + 3.0 * f64::from(slot),
                    0.0,
                    5.0 * f64::from(slot) - 7.0,
                ],
            )
        };
        Config {
            ticks: 625,
            players: vec![p(0, 1, 0), p(1, 1, 1), p(0, 2, 2), p(1, 2, 3)],
            seed: 0x5eed,
            max_actions_per_tick: 50_000,
            tick_budget: Some(PROVISIONAL_TICK_BUDGET),
            event_period: 47,
            rare_event_period: 0,
            death_period: 0,
            scripted: false,
            bots: false,
            schedule: Schedule::default(),
            series: None,
        }
    }
}

/// An action that acts on the game world, with its evaluated arguments.
#[derive(Clone, Debug)]
pub struct Effect {
    pub tick: u32,
    pub action: ActionId,
    pub args: Vec<Value>,
    /// The origin of the action (see [`crate::ir::Src`]): never compared.
    pub at: Src,
    /// A creation with a re-evaluation option: the option's parameter and
    /// the parts it re-evaluates that can change ([`reeval::seen`]). Two
    /// creations are compared on these parts, not on the option.
    pub seen: Option<(usize, u32)>,
}

impl Effect {
    /// `Small Message(All Players(All Teams), "hi")`-like text.
    pub fn describe(&self) -> String {
        let f = catalog().action(self.action);
        let args: Vec<String> = self.args.iter().map(|a| a.to_string()).collect();
        format!("{}({})", f.wname, args.join(", "))
    }

    /// Equal up to floating-point rounding.
    pub fn same(&self, o: &Effect) -> bool {
        self.tick == o.tick
            && self.action == o.action
            && self.args.len() == o.args.len()
            && self.differing_argument(o).is_none()
    }

    /// The first argument the game would see differently, for two runs of
    /// the same action.
    pub fn differing_argument(&self, o: &Effect) -> Option<usize> {
        let params = &catalog().action(self.action).params;
        // A hidden outline's colour is not seen (OverPy's optimiser writes
        // it as Null).
        let hidden_outline = self.action == outline_action()
            && [self, o]
                .iter()
                .all(|e| e.args.get(2).is_some_and(|v| !v.truthy()));
        (0..self.args.len().min(o.args.len())).find(|&k| {
            if hidden_outline && k == 3 {
                return false;
            }
            if let (Some((i, a)), Some((j, b))) = (self.seen, o.seen)
                && i == k
                && j == k
            {
                return a != b;
            }
            let ty = params.get(k).map(|p| p.ty);
            !same_argument(&self.args[k], &o.args[k], ty)
        })
    }
}

fn outline_action() -> ActionId {
    static ID: std::sync::OnceLock<Option<ActionId>> = std::sync::OnceLock::new();
    ID.get_or_init(|| catalog().action_by_ident("start_forcing_player_outlines"))
        .unwrap_or(ActionId(u16::MAX))
}

/// Two action arguments the game cannot tell apart, since an action
/// converts its argument to the type it takes: equal values; for a number
/// or boolean parameter, a boolean and the number it converts to (`True`
/// and `1`); for a number parameter, null and 0; for a players parameter,
/// a player and the list of just them. Elsewhere (a text's values, say)
/// they differ: the game shows `False * 1` as `0` (check I6).
fn same_argument(a: &Value, b: &Value, ty: Option<overrust_catalog::Ty>) -> bool {
    let number = ty.is_some_and(|t| t.depth == 0 && t.base == BaseTy::Number);
    let scalar = number || ty.is_some_and(|t| t.depth == 0 && t.base == BaseTy::Bool);
    let players =
        ty.is_some_and(|t| t.base == BaseTy::Players || (t.base == BaseTy::Player && t.depth > 0));
    let numeric = |v: &Value| match v {
        Value::Bool(_) | Value::Num(_) => scalar,
        Value::Null => number,
        _ => false,
    };
    if std::mem::discriminant(a) != std::mem::discriminant(b) && numeric(a) && numeric(b) {
        return a.to_num() == b.to_num();
    }
    if players {
        let list = |v: &Value| match v {
            Value::Player(_) => Value::array(vec![v.clone()]),
            v => v.clone(),
        };
        return list(a).same(&list(b));
    }
    a.same(b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// More than `max_actions_per_tick` actions in one tick.
    ActionLimit { tick: u32 },
    /// More work in one tick than `Config::tick_budget`.
    WorkLimit { tick: u32 },
    /// Subroutine calls nested too deeply.
    CallDepth { tick: u32 },
    /// A variable grew past `MAX_ARRAY_LEN` elements, or the program did
    /// more than `MAX_EFFECTS` things to the game: the simulator's own
    /// bounds on memory, not the game's.
    ResourceLimit { tick: u32 },
    /// An observer ended the run ([`debug::Control::Halt`]).
    Halted { tick: u32 },
}

/// Provisional prices of the tick budget, in work units: an action, and a
/// value (as `overrust cost` and W0602 rank work). Not fitted to the
/// game; S7 replaces them with fitted prices.
pub const TICK_UNITS: (f64, f64) = (1.0, 0.25);

/// Provisional budget of one tick, in [`TICK_UNITS`]: twice the action
/// cap at one unit an action, so that a tick of plain actions still meets
/// the cap first and only value-heavy ticks (more than four values an
/// action) meet the budget. Not fitted to the game (`sched.tick-budget`).
pub const PROVISIONAL_TICK_BUDGET: f64 = 100_000.0;

/// Most elements a stored array may have in the simulator. The game's own
/// limit is not measured; this only bounds the simulator's memory.
pub const MAX_ARRAY_LEN: usize = 1 << 16;

/// The most elements an array variable keeps: 1,000 of 1,100 appended
/// (check L4, 2026-12-01). Which ones the game keeps past that is not
/// measured; the simulator keeps the first.
pub const ARRAY_LIMIT: usize = 1000;

/// `v` as a variable keeps it.
fn kept(v: Value) -> Value {
    match v {
        Value::Array(a) if a.len() > ARRAY_LIMIT => Value::array(a[..ARRAY_LIMIT].to_vec()),
        v => v,
    }
}

/// Most actions on the game one run records.
pub const MAX_EFFECTS: usize = 1 << 20;

/// Work done by the program: a measure of the server load it causes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub actions: u64,
    pub values: u64,
    /// Actions and values in the busiest tick.
    pub peak_actions: u64,
    pub peak_values: u64,
    /// Evaluations of a rule's condition list, and the values they took.
    pub condition_checks: u64,
    pub condition_values: u64,
    /// The work by class (see `work.rs`), conditions under the
    /// every-tick model.
    pub work: Work,
    /// The most work of each class in one tick (each class's own busiest
    /// tick).
    pub peak: Work,
    /// Condition checks and their values under the on-change model, and
    /// its strict variant (`work::ConditionModel`): only counted by
    /// [`simulate_on_change`] and [`profile_on_change`].
    pub on_change: Option<CondWork>,
    pub on_change_strict: Option<CondWork>,
}

impl Cost {
    /// The work by class, conditions under `model`; `None` if that model
    /// was not counted.
    pub fn classes(&self, model: ConditionModel) -> Option<Work> {
        classes(self.work, model, self.on_change, self.on_change_strict)
    }
}

fn classes(
    work: Work,
    model: ConditionModel,
    on_change: Option<CondWork>,
    strict: Option<CondWork>,
) -> Option<Work> {
    match model {
        ConditionModel::EveryTick => Some(work),
        ConditionModel::OnChange => on_change.map(|c| work.with_conditions(c)),
        ConditionModel::OnChangeStrict => strict.map(|c| work.with_conditions(c)),
    }
}

/// Work attributed to one rule: its actions, including the subroutines it
/// calls, and its conditions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuleWork {
    pub actions: u64,
    pub values: u64,
    pub condition_checks: u64,
    pub condition_values: u64,
    /// By class, as [`Cost::work`].
    pub work: Work,
    /// Entity creates and destroys by kind.
    pub entities: entity_work::EntityWork,
    pub on_change: Option<CondWork>,
    pub on_change_strict: Option<CondWork>,
}

impl RuleWork {
    /// The work by class, conditions under `model`; `None` if that model
    /// was not counted.
    pub fn classes(&self, model: ConditionModel) -> Option<Work> {
        classes(self.work, model, self.on_change, self.on_change_strict)
    }
}

#[derive(Clone, Debug)]
pub struct Outcome {
    /// What the program did to the game, in order. Empty after a profile
    /// run ([`profile`] and the others of its family), which only counts
    /// them: nothing it is for reads them, and over a long run they took
    /// most of its memory.
    pub effects: Vec<Effect>,
    /// Final value of every named global variable.
    pub globals: Vec<(String, Value)>,
    /// Final value of every named player variable, per player.
    pub players: Vec<Vec<(String, Value)>>,
    pub stop: Option<Stop>,
    /// The cap that cut the run short, if one did (`clip.rs`); `None` for
    /// a run that ended at its last tick or at the debugger's halt.
    pub clip: Option<clip::Clip>,
    /// The origin of the instruction that was running when the run
    /// stopped (`Src::NONE` if it did not stop, or the origin is unknown).
    pub stopped_at: Src,
    pub cost: Cost,
    /// Work per rule, by rule index (subroutines are rules too).
    pub rules: Vec<RuleWork>,
    /// What the run relied on that is not measured in game
    /// (`fidelity.rs`).
    pub reliance: fidelity::Reliance,
    /// Each tick's work, when `Config::series` asked for it.
    pub series: Vec<TickWork>,
    /// Rules still in a `Wait` begun in the run's first two seconds that
    /// would go on a second or more after its end: (rule, the second the
    /// wait ends), the latest first. A run shorter than a mode's warmup
    /// ends in one.
    pub waiting: Vec<(usize, f64)>,
}

/// One tick's work by class (conditions under the every-tick model, as
/// `Cost::work`) and the globals `Config::series` names, at its end.
#[derive(Clone, Debug)]
pub struct TickWork {
    pub work: Work,
    /// The tick's condition checks and values under the on-change-strict
    /// model. Counted only by [`simulate_on_change`]; otherwise every
    /// check counts, as in `work`.
    pub strict: CondWork,
    /// The tick's proposed classes (`proposed.rs`): hypotheses for the
    /// refit, never in `work`.
    pub proposed: proposed::Proposed,
    pub globals: Vec<Value>,
}

/// Action ids the interpreter dispatches on.
#[derive(Clone, Copy)]
pub(crate) struct Acts {
    wait: ActionId,
    wait_until: ActionId,
    abort: ActionId,
    abort_if: ActionId,
    abort_if_false: ActionId,
    abort_if_true: ActionId,
    r#loop: ActionId,
    loop_if: ActionId,
    loop_if_false: ActionId,
    loop_if_true: ActionId,
    skip: ActionId,
    skip_if: ActionId,
    call_subroutine: ActionId,
    start_rule: ActionId,
    set_gv: ActionId,
    set_gv_at: ActionId,
    mod_gv: ActionId,
    mod_gv_at: ActionId,
    set_pv: ActionId,
    set_pv_at: ActionId,
    mod_pv: ActionId,
    mod_pv_at: ActionId,
    /// Chase at rate, over time, stop: global, then player.
    chase_g: [ActionId; 3],
    chase_p: [ActionId; 3],
    set_match_time: ActionId,
}

impl Acts {
    fn load(sp: &Special, c: &Catalog) -> Acts {
        Acts {
            wait: sp.wait,
            wait_until: c.must_action("wait_until"),
            abort: sp.abort,
            abort_if: sp.abort_if,
            abort_if_false: c.must_action("abort_if_condition_is_false"),
            abort_if_true: c.must_action("abort_if_condition_is_true"),
            r#loop: sp.r#loop,
            loop_if: sp.loop_if,
            loop_if_false: c.must_action("loop_if_condition_is_false"),
            loop_if_true: c.must_action("loop_if_condition_is_true"),
            skip: sp.skip,
            skip_if: sp.skip_if,
            call_subroutine: sp.call_subroutine,
            start_rule: sp.start_rule,
            set_gv: sp.set_global_var,
            set_gv_at: sp.set_global_var_at_index,
            mod_gv: sp.modify_global_var,
            mod_gv_at: sp.modify_global_var_at_index,
            set_pv: sp.set_player_var,
            set_pv_at: sp.set_player_var_at_index,
            mod_pv: sp.modify_player_var,
            mod_pv_at: sp.modify_player_var_at_index,
            set_match_time: c.must_action("set_match_time"),
            chase_g: [
                c.must_action("chase_global_var_at_rate"),
                c.must_action("chase_global_var_over_time"),
                c.must_action("stop_chasing_global_var"),
            ],
            chase_p: [
                c.must_action("chase_player_var_at_rate"),
                c.must_action("chase_player_var_over_time"),
                c.must_action("stop_chasing_player_var"),
            ],
        }
    }
}

/// The world as `Sim::sync_world` last saw it.
#[derive(Default)]
struct Shadow {
    players: Vec<SimPlayer>,
    gone: Vec<bool>,
    bot: Vec<bool>,
    seated: usize,
    present: usize,
}

/// A rule running for one event player (or once, for a global rule).
struct Instance {
    rule: usize,
    ev: Option<u8>,
    /// For a player event other than `Ongoing`: a number that spreads the
    /// event's firings over the ticks.
    fires: Option<u64>,
    /// In the test world, a player event other than `Ongoing`: the event
    /// whose deliveries start it.
    queued: Option<overrust_catalog::EventId>,
    /// Conditions were true when it last started and have not been false
    /// since: it does not start again until they turn false and true.
    latched: bool,
    /// Ticks between firings, on average, for a player event.
    period: u32,
    /// A `Player Died` rule: it fires when the world kills its player.
    died: bool,
    /// A `Player Joined Match` rule: it fires once, at the start (every
    /// simulated player is there from the start and never leaves).
    once: bool,
    /// The `once` event has fired.
    spent: bool,
    /// An `Ongoing - Each Player` rule with a team or player filter: the
    /// filter, checked before the conditions at every check, as a
    /// condition would be (`filter.rs`).
    filter: Option<filter::Filter>,
    /// The conditions at the previous check (`None` before the first).
    last_cond: Option<bool>,
    thread: Option<Thread>,
}

/// Ticks a dead player waits before respawning in the test world: 10.1 s
/// from the `Kill`, as read in Skirmish (e22.ow B0). A `Set Respawn Max
/// Time` can only shorten it (`world::Respawning`).
pub const RESPAWN_TICKS: u32 = 630;
/// The same in the other worlds, whose deaths come at invented rates that
/// go with it: 2 s, chosen, not read. With 10.1 s most of a lobby would be
/// dead at times, and the compiler's choices would rest on one mode's time.
pub const PROFILE_RESPAWN_TICKS: u32 = 125;

pub(crate) struct Sim<'p, const OBS: bool = false> {
    prog: &'p Program,
    /// Every so many ticks, what the run had done
    /// ([`profile_counts_on_change_marked`]), counts per code.
    marks: Option<(u32, Vec<Mark>)>,
    sp: &'static Special,
    cat: &'static Catalog,
    ops: &'static [Op],
    /// Per expression: a `Custom String` text, shared rather than copied
    /// on every evaluation (S8). Filled for a run ([`Sim::new`]); empty
    /// in a bare simulator, whose set-up does not grow with the program:
    /// a text is then made where it is evaluated.
    texts: Vec<Option<std::rc::Rc<str>>>,
    acts: Acts,
    world: Vec<SimPlayer>,
    /// Per player: the tick it respawns, while dead.
    respawn_at: Vec<Option<u32>>,
    /// The delay with nothing set: [`RESPAWN_TICKS`] in the test world,
    /// else [`PROFILE_RESPAWN_TICKS`].
    respawn_ticks: u32,
    /// Per player: how it respawns (`Set Respawn Max Time`, built-in
    /// respawning disabled).
    respawning: Vec<world::Respawning>,
    /// Per player: damage and healing dealt and received, as fractions.
    modifiers: Vec<world::Modifiers>,
    /// When each player last lost health to one of the other team.
    hurt_by_enemy: Vec<Option<world::Hurt>>,
    /// Per player: did the world kill it this tick (`Player Died` fires)?
    died_now: Vec<bool>,
    /// Per player: the pending death, and this tick's, came from `Kill`.
    killed: Vec<bool>,
    killed_now: Vec<bool>,
    /// Per player: killed by an action, so `Player Died` fires next tick.
    death_pending: Vec<bool>,
    /// What held oracle values depend on (`held.rs`): values actions
    /// set, values drawn again, the world's deaths.
    pub(crate) held: held::Held,
    /// Variables being chased.
    chases: Vec<chase::Chase>,
    /// Objects created so far, and the entities alive.
    live: entities::Live,
    /// Living entities that re-evaluate something (`recurring.rs`).
    recurring: Vec<recurring::Entity>,
    /// When each variable was last written, for re-evaluations reused
    /// while what they read has not changed.
    writes: recurring::Writes,
    /// Re-evaluating an entity: record no reliance and no variable use.
    reevaluating: bool,
    /// While re-evaluating: the tick the entity was made. `Local Player`,
    /// each viewer's own, keeps the answer it had then.
    viewer_tick: Option<u32>,
    /// What living entities show, for a program that asks (`shown.rs`).
    shown: Option<Box<shown::Store>>,
    /// While answering a `shown_*` query: the viewer `Local Player` is,
    /// and the `Evaluate Once` values the entity keeps.
    shown_viewer: Option<u8>,
    shown_once: Box<[(crate::ir::ExprId, Value)]>,
    /// Answering one: only the value counts, no branch is evaluated for its
    /// work.
    value_only: bool,
    /// While a creation the queries read evaluates its arguments: the
    /// value of each `Evaluate Once` in them, as evaluated.
    once_seen: Option<Vec<(crate::ir::ExprId, Value)>>,
    /// `Outcome::waiting`, set when the run ends.
    waiting: Vec<(usize, f64)>,
    /// `Profile::parked`, set when the run ends.
    parked: Vec<(usize, f64)>,
    /// While re-evaluating an entity keyed by variables: the variables
    /// read (`recurring::var_key`) and the players used as points
    /// (`recurring::place_key`).
    traced: Option<Vec<u32>>,
    /// Evaluating a chase's re-evaluated arguments: their values are
    /// counted apart (`Class::Reevaluation`), not as values.
    apart: bool,
    seed: u64,
    rng: u64,
    tick: u32,
    globals: Vec<Value>,
    pvars: Vec<Vec<Value>>,
    /// Current array element and index of `Filtered Array` and friends.
    elems: Vec<(Value, usize)>,
    /// Spare argument lists, reused so evaluating a value's arguments
    /// allocates nothing once warm ([`Sim::take_args`]). Not state: the
    /// outcome never depends on it.
    arg_pool: Vec<Vec<Value>>,
    /// Flattened action lists.
    code: Vec<Vec<Ins<'p>>>,
    /// The origin of each instruction of `code`.
    srcs: Vec<Vec<Src>>,
    /// Action list of each rule (by rule index) and subroutine (by slot).
    rule_code: Vec<Option<usize>>,
    subs: Vec<Option<usize>>,
    start_requests: Vec<(usize, Option<u8>, bool)>,
    /// The effects recorded, when the run keeps them (`log_effects`); how
    /// many were recorded, and the last (`effect_log.rs`).
    effects: Vec<Effect>,
    log_effects: bool,
    effects_made: u64,
    last_effect: Option<Effect>,
    stop: Option<Stop>,
    /// The cap behind `stop`, when one clipped the run (`clip.rs`).
    clip: Option<clip::Clip>,
    max_actions: u64,
    tick_budget: f64,
    event_period: u32,
    rare_event_period: u32,
    death_period: u32,
    cost: Cost,
    tick_actions: u64,
    tick_values: u64,
    /// This tick's condition checks and values, and surcharge classes.
    tick_start: (u64, u64, Work),
    /// Surcharge classes by rule.
    rule_classes: Vec<Work>,
    /// `Config::series`: the globals to record, and the ticks so far.
    series: Option<(Vec<u16>, Vec<TickWork>)>,
    /// This tick's condition checks and values under on-change-strict.
    tick_strict: CondWork,
    /// This tick's proposed counts (`proposed.rs`), in a series only.
    tick_proposed: proposed::Proposed,
    /// What the run relied on (`fidelity.rs`).
    ledger: fidelity::Ledger,
    /// Count the work classes and the on-change model (never changes
    /// what the program does: see `simulate_unaccounted`).
    account: bool,
    /// Surcharge class of each action and oracle value.
    action_classes: &'static [Option<Class>],
    pub(crate) oracle_classes: &'static [Option<Class>],
    /// The on-change condition model's state (`onchange.rs`).
    watch: Option<Box<onchange::Watch>>,
    /// Increases at every change of the world: a player's state (`SimPlayer`),
    /// who has left, who is a bot. What was found from the world stands
    /// while it has not changed (`memo.rs`, `Sim::players_where`).
    world_gen: u64,
    /// `Sim::players_where` by team (0 to 2) and life (any, alive, dead),
    /// and the world generation it was found in.
    players_seen: [[Option<PlayersSeen>; 3]; 3],
    /// Conditions' results kept between checks (`memo.rs`): a speedup,
    /// in runs no observer watches.
    memo: Option<Box<memo::Memo>>,
    /// The players whose state the evaluation under way has read, by
    /// group (`Sim::read_world`); a condition's kept result takes it.
    wr: [std::cell::Cell<u64>; 3],
    /// The world generation `sync_world` last saw, and the world as it
    /// saw it.
    wsynced: u64,
    shadow: Shadow,
    /// While a kept condition is evaluated: what it did besides counting
    /// values, to replay.
    echo: Option<Vec<memo::Echo>>,
    /// Evaluate kept conditions too, and panic where replaying would
    /// differ ([`check_memo`]).
    memo_check: bool,
    /// Debug builds: check every replayed condition result and every
    /// kept array of players against the state they stand for, found
    /// afresh, and panic where an invalidation was missed (`memo.rs`).
    /// Off only in tests that show what a missed one would do.
    #[cfg(debug_assertions)]
    verify: bool,
    /// Tests: an invalidation left out on purpose, to prove the checks
    /// above catch it.
    #[cfg(test)]
    fault: Option<memo::Fault>,
    /// By rule: how the game notices changes its conditions read.
    sampling: Vec<onchange::Sampling>,
    /// The schedule followed where the game's is not known.
    sched: Schedule,
    /// The players present at the start (`present`) and how many of them
    /// have joined, in world order: those from `seated` to `present` have
    /// not. A run starts with none joined: the global rules' first pass sees
    /// no player (measured, `s1-init-order`). A dummy bot is present once
    /// made. Outside a run (`eval_with`) everyone is seated.
    seated: usize,
    present: usize,
    /// `Set Match Time`: the tick it ran in and the time it set; `Match Time`
    /// counts down from it (`world.match-time`).
    match_clock: Option<(u32, f64)>,
    /// Uses of variables by global and player rules (`order.rs`), when
    /// the program has both.
    order: Option<Box<order::Order>>,
    /// Executions per action list entry, when profiling.
    profile: Option<Vec<Vec<u64>>>,
    /// Values evaluated per action list entry, when profiling, and the
    /// entry running.
    entry_values: Option<Vec<Vec<u64>>>,
    entry: (usize, usize),
    /// When profiling, every condition is evaluated at every check, those
    /// after a false one quietly (not counted as work, random state
    /// restored), so that each condition's statistics are complete.
    cond_stats: Option<Vec<Vec<CondStat>>>,
    /// The list `observed_conditions` fills, kept between checks so a
    /// check allocates nothing. Invariant: `observed_conditions` takes it
    /// and clears it on entry, and `conditions` puts it back on every exit
    /// (after `record_conditions`, or without it); whoever takes it must
    /// return it, or the next check allocates again (output is unchanged,
    /// only the saving is lost). Debug builds assert it
    /// ([`Self::seen_out`]).
    seen_pool: Vec<(u64, bool)>,
    /// Debug builds: the pool is out (taken, not yet returned).
    #[cfg(debug_assertions)]
    seen_out: bool,
    /// Which checks [`Self::cond_stats`] and [`Self::patterns`] record
    /// ([`profile_model`]).
    weigh: ConditionModel,
    /// By rule, each combination of condition results seen and how often
    /// ([`Profile::patterns`]).
    patterns: Vec<BTreeMap<u32, u64>>,
    /// By rule: no one reads its condition statistics or patterns
    /// ([`profile_conditions`]), so its checks are made as outside a
    /// profile, and not recorded. Empty: every rule's are read.
    unread: Vec<bool>,
    quiet: bool,
    /// Values evaluated, counted or quiet.
    evaluated: u64,
    /// Rule each action list belongs to, the rule whose work is being
    /// counted, and the counts.
    code_rule: Vec<usize>,
    current: usize,
    in_conditions: bool,
    work: Vec<RuleWork>,
    /// The test world's state (`Config::scripted`).
    script: script::Script,
    /// The values of the event the running thread was started by, in the
    /// test world.
    cur_data: Option<script::EventData>,
    /// The player whose `Player Left Match` rule runs now: what it does
    /// with their variables is measured (`Sim::rely_leaver`).
    leaving: Option<u8>,
    /// `Player Left Match`.
    left_event: Option<overrust_catalog::EventId>,
    /// Under an observer: the action loop hands back each action before
    /// running it (`exec.rs`, `run_observed`).
    observing: bool,
    /// The action handed back has been observed: run it.
    observed: bool,
    /// Watches the run (`debug.rs`); `None` except under [`debug::observe`].
    observer: Option<&'p mut dyn debug::Observer>,
    /// The players a held value names, kept to spare an allocation per
    /// read (`Sim::oracle_typed`).
    players_named: Vec<u8>,
}

/// A list of players found in a generation of the world.
type PlayersSeen = (u64, std::rc::Rc<Vec<Value>>);

/// Runs a program and returns what it did.
pub fn simulate(prog: &Program, cfg: &Config) -> Outcome {
    let mut sim = Sim::<false>::new(prog, cfg);
    sim.run_ticks(cfg, None);
    sim.outcome()
}

/// [`simulate`], also counting condition checks under the on-change
/// models (`Cost::on_change`): a little slower.
pub fn simulate_on_change(prog: &Program, cfg: &Config) -> Outcome {
    let mut sim = Sim::<false>::new(prog, cfg);
    sim.watch_conditions();
    sim.run_ticks(cfg, None);
    sim.outcome()
}

/// Runs [`simulate_on_change`] and [`profile_on_change`] evaluating every
/// condition whose result is kept (`memo.rs`) as well, and panics where
/// replaying the kept result would not have done what evaluating did.
/// The outcomes are those of the runs. For tests.
#[doc(hidden)]
pub fn check_memo(prog: &Program, cfg: &Config) -> (Outcome, Outcome) {
    let mut sim = Sim::<false>::new(prog, cfg);
    sim.memo_check = true;
    sim.watch_conditions();
    sim.run_ticks(cfg, None);
    let plain = sim.outcome();
    let mut sim = Sim::<false>::new(prog, cfg);
    sim.memo_check = true;
    sim.watch_conditions();
    let (profiled, _) = profile_run(sim, cfg);
    (plain, profiled)
}

/// [`simulate`] without the work classes and the on-change condition
/// model: the reference that proves counting them changes nothing the
/// program does (`tests/accounting_neutral.rs`). Its `Cost::work` and
/// `peak` hold only the generic classes.
#[doc(hidden)]
pub fn simulate_unaccounted(prog: &Program, cfg: &Config) -> Outcome {
    let mut sim = Sim::<false>::bare(prog, cfg);
    sim.account = false;
    sim.load_rules();
    sim.run_ticks(cfg, None);
    sim.outcome()
}

/// Simulates until rule `rule` (an `Ongoing - Global` rule) has run to its
/// end, or for `cfg.ticks`: the outcome, and the tick in which the rule
/// ended (`None` if it did not end, or the run stopped first).
pub fn simulate_until(prog: &Program, cfg: &Config, rule: usize) -> (Outcome, Option<u32>) {
    let mut sim = Sim::<false>::new(prog, cfg);
    let ended = sim.run_ticks(cfg, Some(rule));
    (sim.outcome(), ended)
}

/// How often each action of each rule ran: `counts[rule][i]` for the
/// `i`-th entry of the rule's Workshop action list (see [`flat_size`]).
/// Disabled rules have no entries.
///
/// A profile can cover several scenarios (see [`envelope`]): then `counts`
/// holds the most runs of each entry in any of them and `low` the fewest,
/// so that a decision can charge its costs at the most and credit its
/// savings at the least, and pay in every scenario.
#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub counts: Vec<Vec<u64>>,
    pub low: Vec<Vec<u64>>,
    /// Values evaluated by each entry (its arguments, and conditions of
    /// `If`, `While`, ... entries), most in any scenario.
    pub values: Vec<Vec<u64>>,
    /// Statistics of each rule condition, by rule.
    pub conditions: Vec<Vec<CondStat>>,
    /// Per rule, how often each combination of condition results came up:
    /// bit `i` of the key is set when condition `i` was true (rules of at
    /// most 32 conditions). The cost of any order of the conditions follows.
    pub patterns: Vec<BTreeMap<u32, u64>>,
    /// Simulated seconds the counts cover.
    pub seconds: f64,
    /// Rules with a thread in a timed `Wait` when the run ended (not a
    /// `Wait Until`, which an event ends), in rule order, with the second
    /// the wait ends: what such a rule does after the last action that ran
    /// first runs then, later than the counts reach. Of an envelope, the
    /// first profile's.
    pub parked: Vec<(usize, f64)>,
}

/// How a rule condition behaved: checks, values evaluated, and checks it
/// was false. Every condition is evaluated at every check, so these are
/// what the condition would cost in any position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CondStat {
    pub checks: u64,
    pub values: u64,
    pub falses: u64,
}

/// Runs a program and counts how often each action runs.
pub fn profile(prog: &Program, cfg: &Config) -> (Outcome, Profile) {
    profile_with(prog, cfg, false)
}

/// [`profile`], also counting condition checks under the on-change models
/// (`Cost::on_change`).
pub fn profile_on_change(prog: &Program, cfg: &Config) -> (Outcome, Profile) {
    profile_with(prog, cfg, true)
}

/// [`profile_on_change`], with the condition statistics and patterns
/// ([`Profile::conditions`], [`Profile::patterns`]) of only the checks
/// `model` makes: under the on-change models, a check the game would not
/// make costs nothing, so it does not weigh in a decision. Behaviour, and
/// the counts of actions and values, are [`profile`]'s.
pub fn profile_model(prog: &Program, cfg: &Config, model: ConditionModel) -> (Outcome, Profile) {
    let mut sim = Sim::<false>::new(prog, cfg);
    sim.watch_conditions();
    sim.weigh = model;
    profile_run(sim, cfg)
}

/// [`profile_model`] for a decision that reads only the condition
/// statistics and patterns ([`Profile::conditions`],
/// [`Profile::patterns`], [`Profile::seconds`]); the other parts are
/// empty. The run counts no work classes and keeps no entity to
/// re-evaluate: accounting the run does not depend on
/// (`tests/accounting_neutral.rs`), and most of a long profile's time in a
/// mode with many re-evaluated texts. Only the rules `read` names are
/// recorded: the others' statistics are zero and their patterns empty, and
/// their conditions are checked as outside a profile (stopping at the first
/// false one), though still weighed under `model`, whose notes of the
/// world decide the checks of the rules read. So are a read rule's checks
/// that `model` does not make. The condition statistics and
/// patterns of the rules read, and the outcome's stop, are
/// [`profile_model`]'s.
pub fn profile_conditions(
    prog: &Program,
    cfg: &Config,
    model: ConditionModel,
    read: &[bool],
) -> (Outcome, Profile) {
    let mut sim = Sim::<false>::new(prog, cfg);
    sim.watch_conditions();
    sim.weigh = model;
    // After the watch, which only an accounting run sets up.
    sim.account = false;
    sim.unread = (0..prog.rules.len())
        .map(|r| !read.get(r).copied().unwrap_or(false))
        .collect();
    sim.cond_stats = Some(
        prog.rules
            .iter()
            .map(|r| vec![CondStat::default(); r.conditions.len()])
            .collect(),
    );
    sim.patterns = vec![BTreeMap::new(); prog.rules.len()];
    sim.log_effects = false;
    sim.run_ticks(cfg, None);
    let prof = Profile {
        conditions: sim.cond_stats.take().unwrap_or_default(),
        patterns: std::mem::take(&mut sim.patterns),
        seconds: f64::from(sim.tick + 1) * TICK,
        parked: std::mem::take(&mut sim.parked),
        ..Profile::default()
    };
    (sim.outcome(), prof)
}

/// [`profile`], counting only how often each action runs: no values per
/// entry, condition statistics or patterns ([`Profile::values`],
/// [`Profile::conditions`], [`Profile::patterns`] are empty). The counts
/// are [`profile`]'s; a decision that reads nothing else (hoisting) takes
/// less time and memory.
pub fn profile_counts(prog: &Program, cfg: &Config) -> (Outcome, Profile) {
    counts_run(Sim::<false>::new(prog, cfg), cfg)
}

fn profile_with(prog: &Program, cfg: &Config, on_change: bool) -> (Outcome, Profile) {
    let mut sim = Sim::<false>::new(prog, cfg);
    if on_change {
        sim.watch_conditions();
    }
    profile_run(sim, cfg)
}

fn profile_run(mut sim: Sim<'_, false>, cfg: &Config) -> (Outcome, Profile) {
    let prog = sim.prog;
    let zeros: Vec<Vec<u64>> = sim.code.iter().map(|c| vec![0; c.len()]).collect();
    sim.profile = Some(zeros.clone());
    sim.entry_values = Some(zeros);
    sim.cond_stats = Some(
        prog.rules
            .iter()
            .map(|r| vec![CondStat::default(); r.conditions.len()])
            .collect(),
    );
    sim.patterns = vec![BTreeMap::new(); prog.rules.len()];
    sim.log_effects = false;
    sim.run_ticks(cfg, None);
    let p = sim.profile.take().unwrap_or_default();
    let counts = sim.per_rule(p);
    let v = sim.entry_values.take().unwrap_or_default();
    let values = sim.per_rule(v);
    let conditions = sim.cond_stats.take().unwrap_or_default();
    let patterns = std::mem::take(&mut sim.patterns);
    let seconds = f64::from(sim.tick + 1) * TICK;
    let prof = Profile {
        low: counts.clone(),
        counts,
        values,
        conditions,
        patterns,
        seconds,
        parked: std::mem::take(&mut sim.parked),
    };
    (sim.outcome(), prof)
}

/// The envelope of profiles of one program in several scenarios: per
/// entry, the most and the fewest runs (scaled to the first profile's
/// duration). Condition statistics are summed.
pub fn envelope(ps: &[Profile]) -> Profile {
    let Some(first) = ps.first() else {
        return Profile::default();
    };
    let mut out = first.clone();
    for p in &ps[1..] {
        let k = first.seconds / p.seconds.max(1e-9);
        let scale = |x: u64| (x as f64 * k).round() as u64;
        let both = |a: &mut Vec<Vec<u64>>, b: &[Vec<u64>], f: fn(u64, u64) -> u64| {
            for (ra, rb) in a.iter_mut().zip(b) {
                for (x, &y) in ra.iter_mut().zip(rb) {
                    *x = f(*x, scale(y));
                }
            }
        };
        both(&mut out.counts, &p.counts, u64::max);
        both(&mut out.low, &p.low, u64::min);
        both(&mut out.values, &p.values, u64::max);
        for (ra, rb) in out.conditions.iter_mut().zip(&p.conditions) {
            for (a, b) in ra.iter_mut().zip(rb) {
                a.checks += b.checks;
                a.values += b.values;
                a.falses += b.falses;
            }
        }
        for (ra, rb) in out.patterns.iter_mut().zip(&p.patterns) {
            for (&k, &n) in rb {
                *ra.entry(k).or_insert(0) += n;
            }
        }
    }
    out
}

/// Entries a statement takes in the Workshop action list: one per action,
/// plus `If`, `Else If`, `Else`, loop heads and `End`s. A disabled action
/// takes one too: a `Skip` counts it (check P1, 2026-12-01).
pub fn flat_size(s: &crate::ir::Stmt) -> usize {
    use crate::ir::Stmt;
    let block = |b: &[Stmt]| b.iter().map(flat_size).sum::<usize>();
    match s {
        Stmt::Action { .. } => 1,
        Stmt::If {
            then, elifs, els, ..
        } => {
            2 + block(then)
                + elifs.iter().map(|(_, b)| 1 + block(b)).sum::<usize>()
                + els.as_deref().map_or(0, |b| 1 + block(b))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => 2 + block(body),
    }
}

impl<const OBS: bool> Sim<'_, OBS>
where
    Self: debug::Hooks,
{
    /// Runs the ticks; with `until`, stops after the tick in which that
    /// rule's instance ended, and returns that tick.
    fn run_ticks(&mut self, cfg: &Config, until: Option<usize>) -> Option<u32> {
        let sim = self;
        let mut instances = sim.instances();
        let mut started: Vec<(usize, Thread)> = Vec::new();
        let has_global = instances.iter().any(|x| x.ev.is_none());
        if has_global && instances.iter().any(|x| x.ev.is_some()) {
            sim.order = Some(Box::default());
        }
        // The players present at the start, who join once the global
        // rules' first pass has run (`Join`).
        sim.present = sim.world.len();
        sim.seated = 0;
        for tick in 0..cfg.ticks {
            sim.tick = tick;
            if sim.observed_run() {
                sim.observed_tick(tick);
            }
            sim.tick_actions = 0;
            sim.tick_values = 0;
            let c = &sim.cost;
            sim.tick_start = (c.condition_checks, c.condition_values, c.work);
            if sim.series.is_some() {
                sim.tick_strict = CondWork::default();
                sim.tick_proposed = proposed::Proposed::default();
            }
            if sim.script.next_delivery() {
                sim.rely(fidelity::SEVERAL_EVENTS.dep());
            }
            sim.finish_displaced();
            sim.world_deaths();
            sim.step_chases();
            // Players due by this tick join before its rules run; the world
            // acts on them from the tick after.
            let due = sim.sched.join.seated_by(tick, sim.present);
            if due > sim.seated {
                sim.seat(due);
            }
            // The waits that end resume, then the global rules and then the
            // player rules (the default); or, the alternatives, all in list
            // order, or player rules first. In the first tick the global
            // rules' first pass runs with no player present; with `Join::SameTick` the players join right after
            // it and their rules run.
            let first = tick == 0 && sim.seated < sim.present;
            if sim.sched.order == Order::ResumedFirst && !first {
                sim.resume_waits(&mut instances, &mut started, None);
            }
            let split = sim.sched.order == Order::PlayersThenGlobals;
            let passes: &[Option<bool>] = match sim.sched.order {
                _ if first => &[Some(false), Some(true)],
                Order::ResumedFirst => &[Some(false), Some(true)],
                Order::PlayersFirst | Order::PlayersThenGlobals => &[Some(true), Some(false)],
                Order::Listed => &[None],
            };
            'rules: for &pass in passes {
                // A stop in the resumed waits still ends the tick below,
                // which counts its work.
                if sim.stop.is_some() {
                    break;
                }
                if pass == Some(true) && first && sim.sched.join == Join::SameTick {
                    sim.seat(sim.present);
                }
                if split && !first {
                    sim.resume_waits(&mut instances, &mut started, pass);
                    if sim.stop.is_some() {
                        break;
                    }
                }
                for inst in &mut instances {
                    if pass.is_some_and(|player| inst.ev.is_some() != player) {
                        continue;
                    }
                    // A player not seated yet runs no rule (`schedule`).
                    if inst.ev.is_some_and(|k| sim.unseated(usize::from(k))) {
                        continue;
                    }
                    if sim.is_idle(inst) {
                        continue;
                    }
                    sim.schedule(inst);
                    sim.start_threads(&mut started);
                    if split {
                        sim.run_started(&mut started);
                    }
                    if sim.stop.is_some() {
                        break 'rules;
                    }
                }
            }
            let mut i = 0;
            while i < started.len() && sim.stop.is_none() {
                let (_, t) = &mut started[i];
                if sim.resume(t) == Turn::Done {
                    started.remove(i);
                } else {
                    i += 1;
                }
                sim.start_threads(&mut started);
            }
            sim.cost.peak_actions = sim.cost.peak_actions.max(sim.tick_actions);
            sim.cost.peak_values = sim.cost.peak_values.max(sim.tick_values);
            if sim.stop.is_none() {
                sim.reevaluate_entities();
            }
            sim.tick_peaks();
            if sim.stop.is_some() {
                break;
            }
            sim.take_mark(tick);
            for k in std::mem::take(&mut sim.script.joined) {
                instances.extend(sim.player_instances(usize::from(k)));
            }
            if let Some(r) = until
                && instances
                    .iter()
                    .any(|x| x.rule == r && x.latched && x.thread.is_none())
            {
                return Some(tick);
            }
        }
        sim.waiting = still_waiting(&instances, sim.tick);
        sim.parked = still_parked(&instances);
        None
    }
}

/// The rules whose threads are in a plain `Wait` (not `Wait Until`) begun
/// in the first two seconds that ends a second or more after tick `last`,
/// the run's last: each rule once, with the second its wait ends, the
/// latest first. Such a wait is a warmup's, or a setup's; a timer begun
/// later is play's, and is left out.
fn still_waiting(instances: &[Instance], last: u32) -> Vec<(usize, f64)> {
    let second = (1.0 / TICK).round() as u32;
    let far = last + second;
    let mut w: Vec<(usize, u32)> = Vec::new();
    for x in instances {
        let Some(t) = &x.thread else { continue };
        if matches!(t.wait, Wait::Until { .. }) || t.wake <= far || t.slept > 2 * second {
            continue;
        }
        match w.iter_mut().find(|(r, _)| *r == x.rule) {
            Some((_, wake)) => *wake = (*wake).max(t.wake),
            None => w.push((x.rule, t.wake)),
        }
    }
    w.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    w.into_iter()
        .map(|(r, wake)| (r, f64::from(wake) * TICK))
        .collect()
}

/// The rules with a thread in a timed `Wait` at the end of the run (a rule
/// that ended, or waits for a condition, has none), each once, with the
/// second its wait ends (the latest, if it has several threads), in rule
/// order.
fn still_parked(instances: &[Instance]) -> Vec<(usize, f64)> {
    let mut w: Vec<(usize, u32)> = Vec::new();
    for x in instances {
        let Some(t) = x
            .thread
            .as_ref()
            .filter(|t| !matches!(t.wait, Wait::Until { .. }))
        else {
            continue;
        };
        match w.iter_mut().find(|(r, _)| *r == x.rule) {
            Some((_, wake)) => *wake = (*wake).max(t.wake),
            None => w.push((x.rule, t.wake)),
        }
    }
    w.sort_unstable_by_key(|&(r, _)| r);
    w.into_iter()
        .map(|(r, wake)| (r, f64::from(wake) * TICK))
        .collect()
}

/// The value of one expression of a program, evaluated at tick 0 with no
/// event player, in the default world: the reference the constant folder
/// is tested against.
pub fn eval_expr(prog: &Program, e: crate::ir::ExprId) -> Value {
    let cfg = Config::default();
    let mut sim = Sim::<false>::bare(prog, &cfg);
    sim.eval(e, None)
}

/// The values of expressions with some variables set (the rest have
/// their initial value), evaluated at tick 0 with player 0 as the event
/// player: how the static analysis decides what a condition can be, with
/// the simulator's own comparisons.
pub fn eval_with(
    prog: &Program,
    exprs: &[crate::ir::ExprId],
    vars: &[(crate::ir::VarScope, u16, Value)],
) -> Vec<Value> {
    let cfg = Config::default();
    let mut sim = Sim::<false>::bare(prog, &cfg);
    let me = Value::Player(0);
    for (scope, i, v) in vars {
        match scope {
            crate::ir::VarScope::Global => sim.set_global(*i, v.clone()),
            crate::ir::VarScope::Player => sim.set_player_var(&me, *i, v.clone()),
        }
    }
    exprs.iter().map(|&e| sim.eval(e, Some(0))).collect()
}

/// [`eval_with`] and [`eval_expr`] for many evaluations of one program:
/// one simulator, its variables put back after each evaluation. Setting
/// up a simulator costs time in proportion to the program, so the static
/// analysis evaluates through one of these.
pub(crate) struct Evaluator<'p> {
    sim: Sim<'p>,
}

impl<'p> Evaluator<'p> {
    pub(crate) fn new(prog: &'p Program) -> Evaluator<'p> {
        Evaluator {
            sim: Sim::<false>::bare(prog, &Config::default()),
        }
    }

    /// As [`eval_expr`].
    pub(crate) fn expr(&mut self, e: crate::ir::ExprId) -> Value {
        self.sim.eval(e, None)
    }

    /// As [`eval_with`].
    pub(crate) fn with(
        &mut self,
        exprs: &[crate::ir::ExprId],
        vars: &[(crate::ir::VarScope, u16, Value)],
    ) -> Vec<Value> {
        let me = Value::Player(0);
        let mut saved = Vec::with_capacity(vars.len());
        for (scope, i, v) in vars {
            let old = match scope {
                crate::ir::VarScope::Global => self.sim.global(*i),
                crate::ir::VarScope::Player => self.sim.player_var(&me, *i),
            };
            saved.push((*scope, *i, old));
            self.set(*scope, *i, v.clone());
        }
        let out = exprs.iter().map(|&e| self.sim.eval(e, Some(0))).collect();
        for (scope, i, old) in saved.into_iter().rev() {
            self.set(scope, i, old);
        }
        out
    }

    fn set(&mut self, scope: crate::ir::VarScope, i: u16, v: Value) {
        match scope {
            crate::ir::VarScope::Global => self.sim.set_global(i, v),
            crate::ir::VarScope::Player => self.sim.set_player_var(&Value::Player(0), i, v),
        }
    }
}

impl<'p, const OBS: bool> Sim<'p, OBS>
where
    Self: debug::Hooks,
{
    fn new(prog: &'p Program, cfg: &Config) -> Self {
        let mut s = Self::bare(prog, cfg);
        s.texts = prog
            .exprs
            .iter()
            .map(|e| match e {
                crate::ir::Expr::Text(t) => Some(t.as_ref().into()),
                _ => None,
            })
            .collect();
        s.load_rules();
        if shown::wanted(prog) {
            s.shown = Some(Box::default());
        }
        if !OBS {
            s.memo = memo::Memo::new(prog, s.ops).map(Box::new);
            s.shadow = s.snapshot();
        }
        s
    }

    /// Records this tick's work in the busiest-tick figures.
    fn tick_peaks(&mut self) {
        let c = &mut self.cost;
        let (checks, cond_values, start) = self.tick_start;
        let mut t = Work::default();
        for (k, n) in t.0.iter_mut().enumerate() {
            *n = c.work.0[k] - start.0[k];
        }
        let cond_values = c.condition_values - cond_values;
        t.set(Class::Action, self.tick_actions);
        t.set(Class::Value, self.tick_values - cond_values);
        t.set(Class::ConditionCheck, c.condition_checks - checks);
        t.set(Class::ConditionValue, cond_values);
        for (p, n) in c.peak.0.iter_mut().zip(t.0) {
            *p = (*p).max(n);
        }
        if let Some((ids, _)) = &self.series {
            let globals = ids
                .iter()
                .map(|&i| {
                    if i == u16::MAX {
                        Value::Null
                    } else {
                        self.global(i)
                    }
                })
                .collect();
            let bots = (0..self.world.len())
                .filter(|&k| self.script.bot.get(k).copied().unwrap_or(false) && !self.is_gone(k))
                .count() as u64;
            let proposed = proposed::Proposed {
                bots_present: bots,
                ..self.tick_proposed
            };
            if let Some((_, rows)) = &mut self.series {
                rows.push(TickWork {
                    work: t,
                    strict: self.tick_strict,
                    proposed,
                    globals,
                });
            }
        }
    }

    /// Counts proposed work (`proposed.rs`): only in a series, and only
    /// where the work classes count.
    #[inline]
    pub(crate) fn count_proposed(&mut self, f: impl FnOnce(&mut proposed::Proposed)) {
        if self.series.is_some() && self.account && !self.quiet {
            f(&mut self.tick_proposed);
        }
    }

    /// Counts `n` occurrences of a surcharge class.
    #[inline]
    pub(crate) fn count_class(&mut self, c: Class, n: u64) {
        if let Some(log) = self.echo.as_mut() {
            memo::push(log, memo::Echo::Class(c, n));
        }
        if !self.account || self.quiet {
            return;
        }
        let k = c as usize;
        self.cost.work.0[k] += n;
        if let Some(w) = self.rule_classes.get_mut(self.current) {
            w.0[k] += n;
        }
    }

    /// The surcharge class of an action, if any, counted.
    #[inline]
    pub(crate) fn count_action_class(&mut self, id: ActionId) {
        if let Some(&Some(c)) = self.action_classes.get(usize::from(id.0)) {
            self.count_class(c, 1);
            if matches!(c, Class::EntityCreate | Class::EntityDestroy)
                && self.account
                && !self.quiet
                && let Some(w) = self.work.get_mut(self.current)
            {
                w.entities.count(id);
            }
        }
    }

    /// A simulator without the rules' code: enough to evaluate values,
    /// which never run a rule, at a cost that does not grow with the
    /// program.
    fn bare(prog: &'p Program, cfg: &Config) -> Self {
        let sp = Special::get();
        let cat = catalog();
        let respawn_ticks = if cfg.scripted {
            RESPAWN_TICKS
        } else {
            PROFILE_RESPAWN_TICKS
        };
        let mut s = Self {
            prog,
            sp,
            cat,
            ops: eval::ops(),
            texts: Vec::new(),
            acts: Acts::load(sp, cat),
            world: cfg.players.iter().copied().take(255).collect(),
            respawn_at: vec![None; cfg.players.len().min(255)],
            respawn_ticks,
            respawning: vec![world::Respawning::after(respawn_ticks); cfg.players.len().min(255)],
            modifiers: vec![world::Modifiers::default(); cfg.players.len().min(255)],
            hurt_by_enemy: vec![None; cfg.players.len().min(255)],
            live: entities::Live::capped(),
            recurring: Vec::new(),
            writes: recurring::Writes::default(),
            reevaluating: false,
            viewer_tick: None,
            shown: None,
            shown_viewer: None,
            value_only: false,
            shown_once: Box::default(),
            once_seen: None,
            waiting: Vec::new(),
            parked: Vec::new(),
            traced: None,
            apart: false,
            chases: Vec::new(),
            died_now: vec![false; cfg.players.len().min(255)],
            killed: vec![false; cfg.players.len().min(255)],
            killed_now: vec![false; cfg.players.len().min(255)],
            death_pending: vec![false; cfg.players.len().min(255)],
            held: held::Held::default(),
            players_named: Vec::new(),
            seed: cfg.seed,
            rng: cfg.seed | 1,
            tick: 0,
            globals: Vec::new(),
            pvars: vec![Vec::new(); cfg.players.len().min(255)],
            elems: Vec::new(),
            arg_pool: Vec::new(),
            code: Vec::new(),
            srcs: Vec::new(),
            rule_code: Vec::new(),
            subs: Vec::new(),
            start_requests: Vec::new(),
            effects: Vec::new(),
            log_effects: true,
            effects_made: 0,
            last_effect: None,
            stop: None,
            clip: None,
            max_actions: cfg.max_actions_per_tick,
            tick_budget: cfg.tick_budget.unwrap_or(f64::INFINITY),
            event_period: cfg.event_period,
            rare_event_period: cfg.rare_event_period,
            death_period: cfg.death_period,
            sched: cfg.schedule,
            seated: 0,
            match_clock: None,
            present: 0,
            cost: Cost::default(),
            tick_actions: 0,
            tick_values: 0,
            tick_start: (0, 0, Work::default()),
            tick_strict: CondWork::default(),
            tick_proposed: proposed::Proposed::default(),
            rule_classes: vec![Work::default(); prog.rules.len()],
            series: cfg.series.as_ref().map(|names| {
                let ids = names
                    .iter()
                    .map(|n| {
                        prog.global_names
                            .iter()
                            .position(|g| g.as_deref() == Some(n.as_str()))
                            .map_or(u16::MAX, |i| i as u16)
                    })
                    .collect();
                (ids, Vec::with_capacity(cfg.ticks as usize))
            }),
            account: true,
            ledger: fidelity::Ledger::new(),
            action_classes: work::action_classes(),
            oracle_classes: work::oracle_classes(),
            watch: None,
            world_gen: 0,
            players_seen: Default::default(),
            memo: None,
            wr: [const { std::cell::Cell::new(0) }; 3],
            wsynced: 0,
            shadow: Shadow::default(),
            echo: None,
            memo_check: false,
            #[cfg(debug_assertions)]
            verify: true,
            #[cfg(test)]
            fault: None,
            order: None,
            sampling: Vec::new(),
            profile: None,
            entry_values: None,
            entry: (0, 0),
            marks: None,
            cond_stats: None,
            seen_pool: Vec::new(),
            #[cfg(debug_assertions)]
            seen_out: false,
            weigh: ConditionModel::EveryTick,
            patterns: Vec::new(),
            unread: Vec::new(),
            quiet: false,
            evaluated: 0,
            code_rule: Vec::new(),
            current: 0,
            in_conditions: false,
            work: vec![RuleWork::default(); prog.rules.len()],
            script: script::Script::default(),
            cur_data: None,
            leaving: None,
            left_event: catalog().event_by_ident("player_left_match"),
            observing: false,
            observed: false,
            observer: None,
        };
        if cfg.scripted {
            s.script_init();
        } else if cfg.bots {
            s.bots_init();
        }
        s
    }

    fn load_rules(&mut self) {
        let s = self;
        let (prog, sp) = (s.prog, s.sp);
        s.sampling = prog
            .rules
            .iter()
            .map(|r| onchange::Sampling::of(prog, s.ops, &r.conditions))
            .collect();
        for (ri, r) in prog.rules.iter().enumerate() {
            if r.disabled {
                s.rule_code.push(None);
                continue;
            }
            let at = s.code.len();
            let (code, srcs) = exec::flatten(&r.actions, sp.r#break, sp.r#continue);
            s.code.push(code);
            s.srcs.push(srcs);
            s.rule_code.push(Some(at));
            s.code_rule.push(ri);
            if let EventHeader::Subroutine(i) = r.event {
                let i = usize::from(i.0);
                if s.subs.len() <= i {
                    s.subs.resize(i + 1, None);
                }
                s.subs[i].get_or_insert(at);
            }
        }
    }

    /// Also counts condition checks under the on-change models.
    fn watch_conditions(&mut self) {
        if self.account {
            let players = self.world.len();
            self.watch = Some(Box::new(onchange::Watch::new(self.prog, self.ops, players)));
        }
    }

    /// One instance per global rule, and per matching player for an
    /// `Ongoing - Each Player` rule. Other events never fire.
    fn instances(&self) -> Vec<Instance> {
        let global = self.cat.event_by_ident("ongoing_global");
        let each = self.cat.event_by_ident("ongoing_each_player");
        let rare = [
            "player_died",
            "player_earned_elimination",
            "player_dealt_final_blow",
            "player_joined_match",
            "player_left_match",
        ]
        .map(|e| self.cat.event_by_ident(e));
        // The events `Damage`, `Heal` and `Kill` fire (world.rs), in every
        // world: they follow the measured rows T1 to T6 of `events.ovr`.
        let by_action = [
            "player_took_damage",
            "player_dealt_damage",
            "player_received_healing",
            "player_dealt_healing",
            "player_died",
            "player_dealt_final_blow",
            "player_earned_elimination",
        ]
        .map(|e| self.cat.event_by_ident(e));
        let mut out = Vec::new();
        for (i, r) in self.prog.rules.iter().enumerate() {
            if self.rule_code[i].is_none() {
                continue;
            }
            let inst = |ev| Instance {
                rule: i,
                ev,
                fires: None,
                queued: None,
                latched: false,
                period: self.event_period,
                died: false,
                once: false,
                spent: false,
                filter: None,
                last_cond: None,
                thread: None,
            };
            match &r.event {
                EventHeader::Global(e) if Some(*e) == global => out.push(inst(None)),
                EventHeader::Player {
                    event,
                    team,
                    player,
                } => {
                    let scripted = self.script.on;
                    if Some(*event) == rare[4] && !scripted {
                        // Nobody leaves the simulated match.
                        continue;
                    }
                    let fires = (Some(*event) != each).then_some(u64::from(event.0) * 7919);
                    let action_fired = by_action.contains(&Some(*event));
                    // With no events of its own, the world still has the
                    // events actions cause.
                    // Every player present joins at the start, in every
                    // world (row 2j D4/D9): `Player Joined Match` is not a
                    // random event and fires even with none.
                    let joins = Some(*event) == rare[3];
                    if fires.is_some()
                        && self.event_period == 0
                        && !action_fired
                        && !scripted
                        && !joins
                    {
                        continue;
                    }
                    let f = self.filter(team, player);
                    for (k, p) in self.world.iter().enumerate() {
                        if fires.is_none() && !f.is_all() {
                            // Its filter can come to match later.
                            let mut x = inst(Some(k as u8));
                            x.filter = Some(f);
                            out.push(x);
                        } else if f.passes(p) {
                            let mut x = inst(Some(k as u8));
                            if rare.contains(&Some(*event)) && self.rare_event_period > 0 {
                                x.period = self.rare_event_period;
                            }
                            x.fires = fires.map(|f| f + k as u64 * 104_729);
                            x.died = Some(*event) == rare[0];
                            x.once = Some(*event) == rare[3];
                            if scripted && fires.is_some() {
                                // Actions fire it; random firings only
                                // if the world has random events.
                                x.queued = Some(*event);
                                x.died = false;
                                x.once = false;
                                // A player in the match cannot join again:
                                // only a real join (the start, a bot) fires
                                // `Player Joined Match`.
                                let joined = Some(*event) == rare[3];
                                if joined || self.event_period == 0 || x.period == 0 {
                                    x.fires = None;
                                }
                            } else if action_fired {
                                // Actions fire it as well as the world.
                                x.queued = Some(*event);
                                if self.event_period == 0 || x.period == 0 {
                                    x.fires = None;
                                }
                            }
                            out.push(x);
                        }
                    }
                }
                _ => {}
            }
        }
        self.join_rules_first(out)
    }

    /// The instances in schedule order: each player's `Player Joined
    /// Match` instances move ahead of that player's other instances (in
    /// list order among themselves); everything else keeps list order.
    /// Measured in game, row 2j D4 and D9 (2026-12-07): an `Ongoing - Each
    /// Player` rule listed before the join rule still ran after it, for
    /// the host at the start and for a dummy bot.
    fn join_rules_first(&self, instances: Vec<Instance>) -> Vec<Instance> {
        let Some(joined) = self.cat.event_by_ident("player_joined_match") else {
            return instances;
        };
        let is_join = |x: &Instance| {
            matches!(&self.prog.rules[x.rule].event,
                EventHeader::Player { event, .. } if *event == joined)
        };
        let mut out: Vec<Instance> = Vec::with_capacity(instances.len());
        for x in instances {
            let at = if is_join(&x) {
                out.iter().position(|y| y.ev == x.ev && !is_join(y))
            } else {
                None
            };
            match at {
                Some(i) => out.insert(i, x),
                None => out.push(x),
            }
        }
        out
    }

    /// A rule's team and player filters.
    fn filter(&self, team: &str, player: &str) -> filter::Filter {
        filter::Filter::parse(team, player, self.cat.enum_(self.sp.hero_enum))
    }

    /// Resumes, in list order, every rule instance whose wait ignoring its
    /// condition ends this tick, before any condition is checked
    /// ([`Order::ResumedFirst`]). A wait with Abort When False or Restart
    /// When True resumes in its rule's pass, after its condition is
    /// checked, as in list order; so does an instance whose player no
    /// longer passes the rule's filter, which `schedule` ends (A22c).
    ///
    /// `kind`: only player rules (`Some(true)`) or global rules.
    fn resume_waits(
        &mut self,
        instances: &mut [Instance],
        started: &mut Vec<(usize, Thread)>,
        kind: Option<bool>,
    ) {
        for inst in instances.iter_mut() {
            if kind.is_some_and(|player| inst.ev.is_some() != player) {
                continue;
            }
            // No thread, nothing to resume: what follows only reads.
            if inst.thread.is_none() {
                continue;
            }
            if let Some(k) = inst.ev {
                let k = usize::from(k);
                if self.unseated(k) || self.is_gone(k) {
                    continue;
                }
                let filtered_out = inst
                    .filter
                    .as_ref()
                    .is_some_and(|f| !self.world.get(k).is_some_and(|p| f.passes(p)));
                if filtered_out {
                    continue;
                }
            }
            let Some(mut t) = inst.thread.take() else {
                continue;
            };
            if t.wake <= self.tick && matches!(t.wait, Wait::None) {
                if self.resume(&mut t) != Turn::Done {
                    inst.thread = Some(t);
                }
                self.start_threads(started);
                if kind.is_some() {
                    self.run_started(started);
                }
            } else {
                inst.thread = Some(t);
            }
            if self.stop.is_some() {
                return;
            }
        }
    }

    /// Starts, aborts, restarts and resumes one rule instance.
    fn schedule(&mut self, inst: &mut Instance) {
        if inst.fires.is_some() || inst.queued.is_some() {
            let spread = inst.fires.unwrap_or(0);
            return self.schedule_event(inst, spread);
        }
        if inst.ev.is_some_and(|k| self.is_gone(usize::from(k))) {
            // A player who left runs no more rules.
            self.end_thread(inst.thread.take());
            return;
        }
        let passes = match (&inst.filter, inst.ev) {
            (Some(f), Some(k)) => self.world.get(usize::from(k)).is_some_and(|p| f.passes(p)),
            _ => true,
        };
        let cond = passes
            && match self.held(inst) {
                Some(c) => c,
                None => self.conditions(inst.rule, inst.ev),
            };
        // A change of the conditions since the previous check, which the
        // game may see late if they read a sampled value.
        let changed = inst.last_cond.is_some_and(|c| c != cond) && passes;
        inst.last_cond = Some(cond);
        if inst.thread.is_none() && !(cond && !inst.latched) {
            // Nothing to start, end or resume: only a false condition
            // unlatches (the general case below, with no thread).
            if !cond {
                inst.latched = false;
            }
            return;
        }
        let mut th = inst.thread.take();
        if !passes && th.is_some() {
            if inst.filter.is_some_and(|f| !f.is_hero_only()) {
                self.rely(fidelity::FILTER_ENDS_OTHER.dep());
            }
            // A player who stops matching the filter ends the running
            // instance; a false condition would not (check A22c).
            self.end_thread(th.take());
        }
        match &mut th {
            Some(t) => {
                match t.wait {
                    Wait::AbortWhenFalse if !cond => {
                        self.sampled_change(inst.rule, changed);
                        self.end_thread(th.take());
                    }
                    Wait::RestartWhenTrue if cond && !t.prev_cond => {
                        self.sampled_change(inst.rule, changed);
                        t.restart(self.tick);
                    }
                    _ => {}
                }
                if let Some(t) = &mut th {
                    t.prev_cond = cond;
                }
            }
            None if cond && !inst.latched => {
                self.sampled_change(inst.rule, changed);
                if let Some(root) = self.rule_code[inst.rule] {
                    th = Some(Thread::new(Some(inst.rule), inst.ev, root, self.tick));
                    inst.latched = true;
                }
            }
            None => {}
        }
        if th.is_none() && !cond {
            inst.latched = false;
        }
        if let Some(t) = &mut th
            && self.resume(t) == Turn::Done
        {
            th = None;
        }
        inst.thread = th;
    }

    /// Whether a check of `inst` would do nothing (`Sim::schedule`): it
    /// has no thread and has not fired; its player, who is still in the
    /// match, does not match its filter, and the check before this one
    /// found that already.
    #[inline]
    fn is_idle(&self, inst: &Instance) -> bool {
        let (Some(f), Some(k)) = (&inst.filter, inst.ev) else {
            return false;
        };
        let k = usize::from(k);
        inst.thread.is_none()
            && inst.last_cond == Some(false)
            && !inst.latched
            && inst.fires.is_none()
            && inst.queued.is_none()
            && !self.world.get(k).is_some_and(|p| f.passes(p))
            && !self.has_left(k)
            && !self.observed_run()
    }

    /// Under late sampling, the conditions an instance keeps from its
    /// previous check this tick, if it is not due.
    fn held(&self, inst: &Instance) -> Option<bool> {
        let every = self.sched.sample_every;
        if every <= 1
            || self
                .sampling
                .get(inst.rule)
                .is_none_or(|s| *s == onchange::Sampling::OnChange)
        {
            return None;
        }
        let phase = inst.rule as u64 * 7 + inst.ev.map_or(0, |k| u64::from(k) + 1);
        let due = (u64::from(self.tick) + phase).is_multiple_of(u64::from(every));
        if due { None } else { inst.last_cond }
    }

    /// A rule started, ended or restarted on a change of its conditions
    /// (`changed`): records it if the game may have seen the change late.
    fn sampled_change(&mut self, rule: usize, changed: bool) {
        if !changed {
            return;
        }
        match self.sampling.get(rule) {
            Some(onchange::Sampling::Sampled) => self.rely(fidelity::COND_SAMPLED.dep()),
            Some(onchange::Sampling::Unmeasured) => self.rely(fidelity::COND_VOLATILE.dep()),
            Some(onchange::Sampling::Random) => self.rely(fidelity::COND_RANDOM.dep()),
            _ => {}
        }
    }

    /// Does the event spread by `spread` fire this tick, once in `period`
    /// ticks on average?
    fn event_fires(&self, spread: u64, period: u32) -> bool {
        let period = u64::from(period.max(1));
        let mut h = spread ^ self.seed ^ (u64::from(self.tick) << 20);
        h = h.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        (h >> 32).is_multiple_of(period)
    }

    /// The world's own deaths and respawns, whatever rules the program
    /// has: a player dies at the ticks its `Player Died` event fires (if
    /// player events fire at all) and respawns `respawn_ticks` later, as
    /// does a player an action killed. A dummy bot dies only by an action.
    fn world_deaths(&mut self) {
        let died = self.cat.event_by_ident("player_died");
        let period = self.death_period;
        for k in 0..self.world.len() {
            self.died_now[k] = std::mem::take(&mut self.death_pending[k]);
            self.killed_now[k] = std::mem::take(&mut self.killed[k]);
            if self.unseated(k) {
                // Not in the match yet: the world does nothing to them.
                continue;
            }
            let how = self.respawning[k];
            if how.off {
                // Disabled: no respawn is pending; enabling schedules one.
                self.respawn_at[k] = None;
            } else if self.respawn_at[k].is_some_and(|t| t <= self.tick) {
                self.rely(if how.set {
                    fidelity::RESPAWN_SETTINGS.dep()
                } else {
                    fidelity::RESPAWN_TIME.dep()
                });
                self.respawn_at[k] = None;
                let p = &mut self.world[k];
                p.alive = true;
                p.health = p.max_health;
                self.world_changed(memo::Fault::Respawn);
            }
            if !self.world[k].alive {
                if how.off {
                    self.rely(fidelity::RESPAWN_SETTINGS.dep());
                } else {
                    self.respawn_at[k].get_or_insert(self.tick + how.delay);
                }
                continue;
            }
            if self.script.bot.get(k).copied().unwrap_or(false) {
                // Only an action kills a bot (`world.bot-behaviour`).
                continue;
            }
            let Some(died) = died else { continue };
            let spread = u64::from(died.0) * 7919 + k as u64 * 104_729;
            if period > 0 && self.event_fires(spread, period) {
                self.rely(fidelity::SYNTHETIC_DEATH.dep());
                let p = &mut self.world[k];
                p.alive = false;
                p.health = 0.0;
                self.world_changed(memo::Fault::Death);
                self.respawn_at[k] = (!how.off).then_some(self.tick + how.delay);
                self.died_now[k] = true;
                self.held.died(k, None);
                self.died_since_hurt(k);
            }
        }
    }

    /// A player-event rule: each firing starts it if its conditions hold
    /// and it is not already running.
    fn schedule_event(&mut self, inst: &mut Instance, spread: u64) {
        if inst.ev.is_some_and(|k| self.is_gone(usize::from(k))) && inst.queued != self.left_event {
            // A player who left runs no more rules but `Player Left Match`.
            self.end_thread(inst.thread.take());
            return;
        }
        self.leaving = inst.ev.filter(|_| self.is_left_rule(inst.rule));
        let busy = inst.thread.is_some();
        self.run_event(inst, spread, 0);
        if let Some(event) = inst.queued.filter(|_| !busy && self.script.several) {
            if let Some(k) = inst.ev
                && self.delivered(event, inst.ev, inst.rule, 1).is_some()
                && self.script.offer(event, k, inst.rule)
            {
                self.rely(fidelity::SEVERAL_EVENTS_RULES.dep());
            }
            // The tick's other events of this kind, unless a run waits.
            let mut nth = 1;
            while inst.thread.is_none()
                && !(inst.ev.is_some_and(|k| self.is_gone(usize::from(k)))
                    && Some(event) != self.left_event)
                && self.delivered(event, inst.ev, inst.rule, nth).is_some()
            {
                self.run_event(inst, spread, nth);
                nth += 1;
            }
        }
        self.leaving = None;
    }

    /// Whether `rule` runs on `Player Left Match`.
    fn is_left_rule(&self, rule: usize) -> bool {
        matches!(&self.prog.rules[rule].event, crate::ir::EventHeader::Player { event, .. }
            if Some(*event) == self.left_event)
    }

    /// Starts the rule for the `nth` of the tick's events of its kind, if
    /// it is not running, and goes on with it.
    fn run_event(&mut self, inst: &mut Instance, spread: u64, nth: usize) {
        let mut th = inst.thread.take();
        let data = inst
            .queued
            .and_then(|e| self.delivered(e, inst.ev, inst.rule, nth));
        let fired = if data.is_some() {
            if th.is_none() && data.is_some_and(|d| d.kill) {
                self.rely(fidelity::KILL_DEATH.dep());
            }
            true
        } else if inst.died {
            let died = inst.ev.is_some_and(|k| self.died_now[usize::from(k)]);
            if died && th.is_none() && inst.ev.is_some_and(|k| self.killed_now[usize::from(k)]) {
                self.rely(fidelity::KILL_DEATH.dep());
            }
            died
        } else if inst.once {
            !std::mem::replace(&mut inst.spent, true)
        } else if inst.fires.is_some() {
            let fires = self.event_fires(spread, inst.period);
            if fires && th.is_none() {
                self.rely(fidelity::SYNTHETIC_EVENT.dep());
            }
            fires
        } else {
            false
        };
        if th.is_none() && fired {
            self.cur_data = data;
            if let Some(w) = self.watch.as_deref_mut() {
                // The event is a change: this check counts.
                w.forget(inst.rule, inst.ev);
            }
            if self.conditions(inst.rule, inst.ev)
                && let Some(root) = self.rule_code[inst.rule]
            {
                let mut t = Thread::new(Some(inst.rule), inst.ev, root, self.tick);
                t.data = data;
                th = Some(t);
            }
        }
        if let Some(t) = &mut th {
            self.cur_data = t.data;
            let aborted = match t.wait {
                Wait::AbortWhenFalse => {
                    let ended = !self.conditions(inst.rule, inst.ev);
                    // The event's conditions held when it started.
                    self.sampled_change(inst.rule, ended);
                    ended
                }
                // An event rule is not restarted: its wait runs out as with
                // Ignore Condition (schedule.ow Q3, 2026-12-09, a Player
                // Joined Match rule; `sched.restart-event-rule`). A rise of
                // the conditions, where an ongoing rule would restart, is
                // where that choice is made: recorded once per rise, with
                // when the game may have seen the change.
                Wait::RestartWhenTrue => {
                    let cond = self.conditions(inst.rule, inst.ev);
                    if cond && !t.prev_cond {
                        self.sampled_change(inst.rule, true);
                        self.rely(fidelity::RESTART_EVENT_RULE.dep());
                    }
                    t.prev_cond = cond;
                    false
                }
                _ => false,
            };
            if aborted {
                self.end_thread(th.take());
            } else if self.resume(t) == Turn::Done {
                th = None;
            }
        }
        self.cur_data = None;
        inst.thread = th;
    }

    /// Whether an observer watches this run. Always false for a plain
    /// run (`OBS` false), which so has no hook at all: a test per action
    /// cost 3% of `simulate` once the debugger was linked in.
    #[inline(always)]
    pub(crate) fn observed_run(&self) -> bool {
        OBS && self.observer.is_some()
    }

    /// A thread that ends without running (aborted, or its player left).
    #[inline]
    fn end_thread(&mut self, t: Option<Thread>) {
        if self.observed_run() {
            self.observed_end(t);
        }
    }

    // The observer's hooks, out of the way of runs that have none.

    #[cold]
    #[inline(never)]
    fn observed_end(&mut self, t: Option<Thread>) {
        if let Some(t) = t {
            self.park(&t, debug::Parked::Finished);
        }
    }

    #[cold]
    #[inline(never)]
    fn observed_tick(&mut self, tick: u32) {
        if let Some(o) = self.observer.as_deref_mut() {
            o.tick(tick);
        }
    }

    /// Writes a variable the observer is told about.
    #[cold]
    #[inline(never)]
    fn observed_write(&mut self, var: debug::VarRef, v: Value) {
        let slot = match var {
            debug::VarRef::Global(i) => &mut self.globals[usize::from(i)],
            debug::VarRef::Player(p, i) => &mut self.pvars[usize::from(p)][usize::from(i)],
        };
        let old = std::mem::replace(slot, v);
        let new = slot.clone();
        if let Some(o) = self.observer.as_deref_mut()
            && !debug::identical(&old, &new)
        {
            o.wrote(var, &old, &new);
        }
    }

    /// Runs a thread if it is due, with its event's values.
    fn resume(&mut self, t: &mut Thread) -> Turn {
        let saved = std::mem::replace(&mut self.cur_data, t.data);
        let running = self.running(Some(t.ev.is_some()));
        let turn = self.resume_due(t);
        self.running(running);
        self.cur_data = saved;
        turn
    }

    /// Sets the kind of rule running for the order tracker; returns the
    /// previous one.
    fn running(&mut self, player: Option<bool>) -> Option<bool> {
        match self.order.as_deref_mut() {
            Some(o) => std::mem::replace(&mut o.running, player),
            None => None,
        }
    }

    /// A rule used a variable: records it when the outcome may depend on
    /// the order of global and player rules (`order.rs`).
    #[inline]
    fn used(&mut self, var: order::Var, write: bool) {
        if let Some(log) = self.echo.as_mut() {
            log.push(memo::Echo::Used(var, write));
        }
        if self.reevaluating {
            return;
        }
        let tick = self.tick;
        let joined = self.sched.join.first_tick();
        let Some(o) = self.order.as_deref_mut() else {
            return;
        };
        // In the first tick the global rules' first pass runs before every
        // player rule (measured): no order to report.
        let mixed = o.touch(var, write, tick) && tick > 0;
        let window = o.touch_join(var, write, tick, joined);
        if mixed {
            self.relied(fidelity::ORDER_MIXED.dep());
        }
        if window {
            self.relied(fidelity::JOIN_TICK.dep());
        }
    }

    /// A global variable read by a rule.
    pub(crate) fn read_global(&mut self, i: u16) -> Value {
        if let Some(t) = self.traced.as_mut() {
            t.push(recurring::var_key(None, i));
        }
        self.used(order::Var::Global(i), false);
        self.global(i)
    }

    /// A player variable read by a rule.
    /// Of several players, the first one's.
    pub(crate) fn read_player_var(&mut self, p: &Value, i: u16) -> Value {
        if let Value::Array(group) = p {
            return match group.first() {
                Some(first @ Value::Player(_)) => {
                    self.rely(fidelity::GROUP_READ_FIRST.dep());
                    self.read_player_var(first, i)
                }
                first => {
                    self.rely(match first {
                        None | Some(Value::Num(_)) => fidelity::GROUP_READ_OTHER.dep(),
                        Some(_) => fidelity::GROUP_READ_UNREAD.dep(),
                    });
                    Value::ZERO
                }
            };
        }
        if let Value::Player(k) = p {
            if self.is_leaver(*k) {
                self.rely_leaver(*k);
                return Value::ZERO;
            }
            if let Some(t) = self.traced.as_mut() {
                t.push(recurring::var_key(Some(*k), i));
            }
            self.used(order::Var::Player(*k, i), false);
        }
        self.player_var(p, i)
    }

    fn resume_due(&mut self, t: &mut Thread) -> Turn {
        if let Wait::Until { cond, deadline } = t.wait {
            let ev = t.ev;
            if self.tick < deadline && !self.eval_true(cond, ev) {
                t.wake = self.tick + 1;
                return Turn::Waiting;
            }
            t.wake = self.tick;
        }
        if t.wake > self.tick {
            return Turn::Waiting;
        }
        self.run(t)
    }

    /// `Start Rule` requests made during the last turn.
    /// Runs the started rules that begin this tick, and those they start.
    fn run_started(&mut self, started: &mut Vec<(usize, Thread)>) {
        let mut i = 0;
        while i < started.len() && self.stop.is_none() {
            let t = &mut started[i].1;
            // Begun this tick: one that waited resumes with the others.
            if t.slept != self.tick || t.wake > self.tick {
                i += 1;
                continue;
            }
            if self.resume(t) == Turn::Done {
                started.remove(i);
            } else {
                i += 1;
            }
            self.start_threads(started);
        }
    }

    fn start_threads(&mut self, started: &mut Vec<(usize, Thread)>) {
        for (sub, ev, restart) in std::mem::take(&mut self.start_requests) {
            self.rely(fidelity::START_RULE.dep());
            match started.iter_mut().find(|(s, t)| *s == sub && t.ev == ev) {
                Some((_, t)) if restart => t.restart(self.tick),
                Some(_) => {}
                None => started.push((sub, Thread::new(None, ev, sub, self.tick))),
            }
        }
    }

    pub(crate) fn conditions(&mut self, rule: usize, ev: Option<u8>) -> bool {
        let prog = self.prog;
        let saved = (self.current, self.in_conditions);
        (self.current, self.in_conditions) = (rule, true);
        let running = self.running(Some(ev.is_some()));
        self.cost.condition_checks += 1;
        if let Some(w) = self.work.get_mut(rule) {
            w.condition_checks += 1;
        }
        let before = self.cost.condition_values;
        let conds = &prog.rules[rule].conditions;
        let unread = self.unread.get(rule).copied().unwrap_or(false);
        // Whether the on-change models would make this check is decided
        // before the conditions are evaluated: nothing they do changes what
        // it reads (variables written, the world's event state, the tick
        // and the effects made). An unread rule's check is weighed too,
        // though nothing reads the answer: the world's event state it notes
        // (`Watch::due`) decides other rules' checks. A state changed and
        // changed back between two checks of a rule is a change if a check
        // in between noted it.
        let watched = self.watch.as_deref().is_some_and(|w| !w.always(rule));
        let (due, strict) = if watched {
            self.on_change_weigh(rule, ev)
        } else {
            (true, true)
        };
        let made = match self.weigh {
            ConditionModel::EveryTick => true,
            ConditionModel::OnChange => due,
            ConditionModel::OnChangeStrict => strict,
        };
        // A profile observes only the checks it records.
        let (ok, seen) = if self.cond_stats.is_none() || unread || !made {
            let mut all = conds.iter().enumerate();
            let ok = all.all(|(i, &c)| self.condition(rule, i, c, ev));
            (ok, None)
        } else {
            let (ok, seen) = self.observed_conditions(rule, conds, ev);
            (ok, Some(seen))
        };
        let values = self.cost.condition_values - before;
        if watched && let Some(w) = self.watch.as_deref_mut() {
            w.count(rule, (due, strict), values);
        }
        if strict && self.series.is_some() {
            self.tick_strict.checks += 1;
            self.tick_strict.values += values;
        }
        if let Some(seen) = seen {
            self.record_conditions(rule, conds.len(), &seen);
            self.seen_pool = seen;
            #[cfg(debug_assertions)]
            {
                self.seen_out = false;
            }
        }
        (self.current, self.in_conditions) = saved;
        self.running(running);
        ok
    }

    /// Whether the on-change models would make a check of the instance now
    /// (`Watch::due`).
    fn on_change_weigh(&mut self, rule: usize, ev: Option<u8>) -> (bool, bool) {
        let Some(w) = self.watch.as_deref_mut() else {
            return (true, true);
        };
        // The event state changes only at the start of a tick and in actions
        // on the world, which all record an effect.
        let when = (self.tick, self.effects_made);
        w.due(
            rule,
            ev,
            (
                &self.world,
                &self.script.gone,
                &self.script.bot,
                self.seated..self.present,
            ),
            when,
        )
    }

    /// Conditions when profiling: all evaluated, those after the first
    /// false one quietly. Gives the result and, per condition, the values
    /// it took and whether it was true.
    fn observed_conditions(
        &mut self,
        rule: usize,
        conds: &[crate::ir::ExprId],
        ev: Option<u8>,
    ) -> (bool, Vec<(u64, bool)>) {
        let mut ok = true;
        let mut rng_at_false = None;
        #[cfg(debug_assertions)]
        {
            assert!(
                !self.seen_out,
                "the seen list was not returned by the last check"
            );
            self.seen_out = true;
        }
        let mut seen = std::mem::take(&mut self.seen_pool);
        seen.clear();
        for (i, &c) in conds.iter().enumerate() {
            self.quiet = !ok;
            let before = self.evaluated;
            let t = self.condition(rule, i, c, ev);
            seen.push((self.evaluated - before, t));
            if ok && !t {
                ok = false;
                rng_at_false = Some(self.rng);
            }
        }
        // Quiet evaluations must not change what follows.
        if let Some(r) = rng_at_false {
            self.rng = r;
        }
        self.quiet = false;
        (ok, seen)
    }

    /// Adds one check's conditions to the profile's statistics.
    fn record_conditions(&mut self, rule: usize, n: usize, seen: &[(u64, bool)]) {
        let mut mask = 0u32;
        for (i, &(values, t)) in seen.iter().enumerate() {
            if let Some(st) = self
                .cond_stats
                .as_mut()
                .and_then(|s| s.get_mut(rule))
                .and_then(|r| r.get_mut(i))
            {
                st.checks += 1;
                st.values += values;
                st.falses += u64::from(!t);
            }
            if t && i < 32 {
                mask |= 1 << i;
            }
        }
        if n <= 32
            && let Some(m) = self.patterns.get_mut(rule)
        {
            *m.entry(mask).or_insert(0) += 1;
        }
    }

    /// Per-action-list counts by rule index.
    fn per_rule(&self, per_code: Vec<Vec<u64>>) -> Vec<Vec<u64>> {
        self.rule_code
            .iter()
            .map(|c| c.and_then(|c| per_code.get(c).cloned()).unwrap_or_default())
            .collect()
    }

    pub(crate) fn count_action(&mut self) -> bool {
        self.cost.actions += 1;
        self.tick_actions += 1;
        if let Some(w) = self.work.get_mut(self.current) {
            w.actions += 1;
        }
        if self.tick_actions > self.max_actions {
            self.rely(fidelity::ACTION_CAP.dep());
            self.clip_at(clip::Cap::ActionCap);
            return false;
        }
        if self.tick_work() > self.tick_budget {
            self.rely(fidelity::TICK_BUDGET.dep());
            self.clip_at(clip::Cap::TickBudget);
            return false;
        }
        true
    }

    /// Ends the run at this tick because `cap` was passed.
    pub(crate) fn clip_at(&mut self, cap: clip::Cap) {
        self.stop = Some(cap.stop(self.tick));
        self.clip = Some(clip::Clip {
            cap,
            tick: self.tick,
        });
    }

    /// The work of this tick so far, in [`TICK_UNITS`].
    pub(crate) fn tick_work(&self) -> f64 {
        TICK_UNITS.0 * self.tick_actions as f64 + TICK_UNITS.1 * self.tick_values as f64
    }

    /// One value evaluated (the body of [`Sim::count_values`], written once
    /// in `count_values!`; inlined, not called).
    pub(crate) fn count_value(&mut self) {
        count_values!(self, 1);
    }

    /// `n` values evaluated, in one go (a replayed condition's).
    fn count_values(&mut self, n: u64) {
        count_values!(self, n);
    }

    /// Whether condition `i` of `rule` (expression `c`) holds for instance
    /// `ev`: evaluated, or its kept result replayed (`memo.rs`).
    fn condition(&mut self, rule: usize, i: usize, c: crate::ir::ExprId, ev: Option<u8>) -> bool {
        let k = match self.memo.as_deref() {
            Some(m)
                if self.traced.is_none()
                    && !self.reevaluating
                    && self.echo.is_none()
                    && self.elems.is_empty() =>
            {
                m.index(rule, i)
            }
            _ => None,
        };
        let Some(k) = k else {
            return self.eval_true(c, ev);
        };
        if self.world_gen != self.wsynced {
            self.sync_world();
        }
        #[cfg(debug_assertions)]
        self.verify_kept(rule, i, k, ev);
        let check = self.memo_check;
        let mut kept = None;
        if check {
            if let Some(e) = self.memo.as_deref_mut().and_then(|m| m.valid(k, ev)) {
                kept = Some((e.truthy, e.values, e.echoes.clone()));
            }
        } else if let Some(mut m) = self.memo.take() {
            // The memo is out of the simulator while its echoes replay (a
            // replay does not touch it), so they are read in place.
            let truthy = m.valid(k, ev).map(|e| {
                self.replay(e.values, &e.echoes);
                e.truthy
            });
            #[cfg(test)]
            if truthy.is_some() {
                m.hits += 1;
            }
            self.memo = Some(m);
            if let Some(truthy) = truthy {
                return truthy;
            }
        }
        let log = self
            .memo
            .as_deref_mut()
            .map(|m| m.recycle(k, ev))
            .unwrap_or_default();
        let stopped = self.stop.is_some();
        self.echo = Some(log);
        let before = self.evaluated;
        self.wr.iter().for_each(|c| c.set(0));
        let truthy = self.eval_true(c, ev);
        let wr = self.wr.each_ref().map(std::cell::Cell::get);
        let log = self.echo.take().unwrap_or_default();
        let values = self.evaluated - before;
        if let Some(k) = kept {
            assert!(
                k == (truthy, values, log.clone()),
                "a kept result of rule {rule} condition {i} differs from evaluating it at tick {}",
                self.tick
            );
        }
        if self.stop.is_some() == stopped
            && let Some(m) = self.memo.as_deref_mut()
        {
            m.keep(k, ev, truthy, wr, values, log);
            #[cfg(debug_assertions)]
            if self.verify {
                let seen = self.seen(k, ev, wr);
                if let Some(m) = self.memo.as_deref_mut() {
                    m.note(k, ev, seen);
                }
            }
        }
        truthy
    }

    /// Debug builds: the state condition `k` for instance `ev` reads, found
    /// afresh (not through the write clock or the world generation).
    #[cfg(debug_assertions)]
    fn seen(&self, k: usize, ev: Option<u8>, wr: [u64; 3]) -> memo::Seen {
        let mut vars = Vec::new();
        if let Some(m) = self.memo.as_deref() {
            let (globals, mine, anyone) = m.reads(k);
            let var = |row: Option<&Vec<Value>>, i: u16| {
                row.and_then(|r| r.get(usize::from(i)))
                    .cloned()
                    .unwrap_or(Value::ZERO)
            };
            vars.extend(globals.iter().map(|&i| var(Some(&self.globals), i)));
            if let Some(p) = ev {
                let row = self.pvars.get(usize::from(p));
                vars.extend(mine.iter().map(|&i| var(row, i)));
            }
            for row in &self.pvars {
                vars.extend(anyone.iter().map(|&i| var(Some(row), i)));
            }
        }
        memo::Seen {
            wr,
            world: self.world_print(wr),
            vars,
        }
    }

    /// Debug builds: a fingerprint of what a kept condition read of the
    /// world (`wr`): those players' state to the bit, by group, and who
    /// has left or is a bot.
    #[cfg(debug_assertions)]
    pub(crate) fn world_print(&self, wr: [u64; 3]) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        if wr == [0; 3] {
            return 0;
        }
        self.world.len().hash(&mut h);
        (self.seated, self.present).hash(&mut h);
        for (k, p) in self.world.iter().enumerate() {
            let reads = |g: usize| wr[g] >> 63 != 0 || (k < 63 && wr[g] >> k & 1 != 0);
            if reads(memo::ID) {
                (p.slot, p.team, p.hero, p.alive).hash(&mut h);
                self.script.gone.get(k).hash(&mut h);
                self.script.bot.get(k).hash(&mut h);
            }
            if reads(memo::HEALTH) {
                [p.health, p.max_health].map(f64::to_bits).hash(&mut h);
            }
            if reads(memo::POSITION) {
                p.position.map(f64::to_bits).hash(&mut h);
            }
        }
        h.finish()
    }

    /// Debug builds: where condition `k` of `rule` for instance `ev` has a
    /// result the memo would replay, panics unless the state it reads is
    /// the state it was evaluated in: a write not stamped or a change of
    /// the world that did not bump the generation. Independent of the
    /// write clock, the generation and the kept arrays of players, not of
    /// the memo's list of what the condition reads (`memo::Reads`), whose
    /// gaps [`check_memo`] catches.
    #[cfg(debug_assertions)]
    fn verify_kept(&mut self, rule: usize, i: usize, k: usize, ev: Option<u8>) {
        if !self.verify {
            return;
        }
        let Some(then) = self
            .memo
            .as_deref_mut()
            .and_then(|m| m.valid(k, ev))
            .and_then(|e| e.seen.clone())
        else {
            return;
        };
        let now = self.seen(k, ev, then.wr);
        let what = if then.world != now.world {
            "the world changed, its generation did not"
        } else if then.vars.len() > now.vars.len()
            || then
                .vars
                .iter()
                .zip(&now.vars)
                .any(|(a, b)| !debug::identical(a, b))
            // Players added since (a bot joined) have the variables of a
            // player not in the world: 0.
            || now.vars[then.vars.len()..]
                .iter()
                .any(|v| !debug::identical(v, &Value::ZERO))
        {
            "a variable it reads changed, no write was stamped"
        } else {
            return;
        };
        panic!(
            "missed invalidation: the kept result of rule {rule} condition {i} (instance {ev:?}) would be replayed at tick {}, but {what}",
            self.tick
        );
    }

    /// What evaluating a kept condition did besides its result: `values`
    /// values counted and the echoes, in order.
    fn replay(&mut self, values: u64, echoes: &[memo::Echo]) {
        self.count_values(values);
        for &x in echoes {
            match x {
                memo::Echo::Used(var, write) => self.used(var, write),
                memo::Echo::Rely(d) => self.relied(d),
                memo::Echo::Class(c, n) => self.count_class(c, n),
            }
        }
    }

    /// An evaluation read player `p`'s state of group `g` ([`memo::ID`]:
    /// slot, team, hero, life, whether it has left or is a bot;
    /// [`memo::HEALTH`]; [`memo::POSITION`]): a kept result is tied to
    /// what it read, not to the world as a whole (`memo.rs`). Every read of
    /// `Sim::world`, `Script::gone` and `Script::bot` by a value a
    /// condition can keep comes through here (debug builds check what it
    /// read: `Sim::verify_kept`).
    #[inline(always)]
    pub(crate) fn read_world(&self, p: usize, g: usize) {
        let bit = if p < 63 { 1u64 << p } else { 1 << 63 };
        self.wr[g].set(self.wr[g].get() | bit);
    }

    /// An evaluation read group `g` of every player.
    #[inline(always)]
    pub(crate) fn read_world_all(&self, g: usize) {
        self.wr[g].set(self.wr[g].get() | 1 << 63);
    }

    /// The world as the kept results see it, to find what changed.
    fn snapshot(&self) -> Shadow {
        Shadow {
            players: self.world.clone(),
            gone: (0..self.world.len()).map(|k| self.has_left(k)).collect(),
            bot: (0..self.world.len())
                .map(|k| self.script.bot.get(k).copied().unwrap_or(false))
                .collect(),
            seated: self.seated,
            present: self.present,
        }
    }

    /// The world's generation moved: finds which players changed, and in
    /// which groups, so that a kept result ends only if it read one. A
    /// change of who is in the world or seated changes all.
    fn sync_world(&mut self) {
        self.wsynced = self.world_gen;
        if self.memo.is_none() {
            return;
        }
        let n = self.world.len();
        let sh = &self.shadow;
        if sh.players.len() != n || (sh.seated, sh.present) != (self.seated, self.present) {
            self.shadow = self.snapshot();
            if let Some(m) = self.memo.as_deref_mut() {
                m.world_changed_all(n);
            }
            return;
        }
        for k in 0..n {
            let (a, b) = (&self.shadow.players[k], &self.world[k]);
            let gone = self.has_left(k);
            let bot = self.script.bot.get(k).copied().unwrap_or(false);
            let id = (a.slot, a.team, a.hero, a.alive) != (b.slot, b.team, b.hero, b.alive)
                || self.shadow.gone[k] != gone
                || self.shadow.bot[k] != bot;
            let health = [a.health, a.max_health].map(f64::to_bits)
                != [b.health, b.max_health].map(f64::to_bits);
            let position = a.position.map(f64::to_bits) != b.position.map(f64::to_bits);
            if id || health || position {
                self.shadow.players[k] = *b;
                self.shadow.gone[k] = gone;
                self.shadow.bot[k] = bot;
                if let Some(m) = self.memo.as_deref_mut() {
                    m.world_changed(k, [id, health, position]);
                }
            }
        }
    }

    /// The players, who has left or who is a bot changed: no kept
    /// condition result stands.
    /// `site` says where, so a test can leave one out (`Sim::faulty`).
    #[inline(always)]
    pub(crate) fn world_changed(&mut self, site: memo::Fault) {
        if !self.faulty(site) {
            self.world_gen += 1;
        }
    }

    /// Whether the invalidation `f` is left out (tests only; never in a
    /// build that is not a unit test).
    #[inline(always)]
    pub(crate) fn faulty(&self, f: memo::Fault) -> bool {
        #[cfg(test)]
        {
            self.fault == Some(f)
        }
        #[cfg(not(test))]
        {
            let _ = f;
            false
        }
    }

    pub(crate) fn random(&mut self) -> u64 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        self.rng.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub(crate) fn global(&self, i: u16) -> Value {
        self.globals
            .get(usize::from(i))
            .cloned()
            .unwrap_or(Value::ZERO)
    }

    /// Stops the run (ResourceLimit) when `v` is an array too long to keep;
    /// records an array of arrays whose numbers pass the limit of 1,000
    /// when its rows do not.
    fn too_long(&mut self, v: &Value) -> bool {
        let Value::Array(a) = v else {
            return false;
        };
        if a.len() > MAX_ARRAY_LEN {
            self.clip_at(clip::Cap::ArrayLen);
            return true;
        }
        if a.len() <= ARRAY_LIMIT && a.first().is_some_and(|x| matches!(x, Value::Array(_))) {
            let all: usize = a
                .iter()
                .map(|x| match x {
                    Value::Array(r) => r.len().max(1),
                    _ => 1,
                })
                .sum();
            if all > ARRAY_LIMIT {
                self.rely(fidelity::ARRAY_NESTED_CAP.dep());
            }
        }
        false
    }

    pub(crate) fn set_global(&mut self, i: u16, v: Value) {
        if self.too_long(&v) {
            return;
        }
        self.used(order::Var::Global(i), true);
        let v = kept(v);
        let i = usize::from(i);
        if self.globals.len() <= i {
            self.globals.resize(i + 1, Value::ZERO);
        }
        // Only while entities re-evaluate: no reuse spans a time without.
        if !self.recurring.is_empty() && !debug::identical(&self.globals[i], &v) {
            self.writes.changed(recurring::var_key(None, i as u16));
        }
        if !self.faulty(memo::Fault::GlobalWrite)
            && let Some(m) = self.memo.as_deref_mut()
        {
            m.wrote_global(i as u16);
        }
        if let Some(w) = self.watch.as_deref_mut()
            && w.watches_global(i as u16)
        {
            w.wrote_global(i as u16, !debug::identical(&self.globals[i], &v));
        }
        if self.observed_run() {
            self.observed_write(debug::VarRef::Global(i as u16), v);
        } else {
            self.globals[i] = v;
        }
    }

    /// Whether player `k`'s variables are those of a leaver: they read 0
    /// and take no writes (p8-leaver-heal.ow and p9-left-writes.ow,
    /// 2026-12-13, runs 21 and 25: `var.leaver`).
    pub(crate) fn is_leaver(&self, k: u8) -> bool {
        self.has_left(usize::from(k))
    }

    /// Records a use of a leaver's variable: in their own `Player Left
    /// Match` rule, where it was read, or anywhere else.
    fn rely_leaver(&mut self, k: u8) {
        self.rely(if self.leaving == Some(k) {
            fidelity::LEAVER_VARS.dep()
        } else {
            fidelity::LEAVER_VARS_OTHER.dep()
        });
    }

    /// The same for a `For Player Variable` on `player`, who left.
    pub(crate) fn rely_leaver_for(&mut self, player: Option<&Value>) {
        let own = matches!(player, Some(Value::Player(p)) if self.leaving == Some(*p));
        self.rely(if own {
            fidelity::LEAVER_FOR.dep()
        } else {
            fidelity::LEAVER_FOR_OTHER.dep()
        });
    }

    /// Player `p` is leaving: their variables are 0 from here on.
    pub(crate) fn clear_player_vars(&mut self, p: u8) {
        let n = self.pvars.get(usize::from(p)).map_or(0, Vec::len);
        for i in 0..n {
            self.store_player_var(p, i as u16, Value::ZERO);
        }
    }

    /// A player variable; 0 for anything that is not a player.
    pub(crate) fn player_var(&self, p: &Value, i: u16) -> Value {
        match p {
            Value::Player(p) => self
                .pvars
                .get(usize::from(*p))
                .and_then(|vars| vars.get(usize::from(i)))
                .cloned()
                .unwrap_or(Value::ZERO),
            _ => Value::ZERO,
        }
    }

    pub(crate) fn set_player_var(&mut self, p: &Value, i: u16, v: Value) {
        let Value::Player(p) = p else {
            return;
        };
        if self.is_leaver(*p) {
            self.rely_leaver(*p);
            return;
        }
        if self.too_long(&v) {
            return;
        }
        self.used(order::Var::Player(*p, i), true);
        self.store_player_var(*p, i, kept(v));
    }

    /// Writes a player variable and tells whoever keeps results of it.
    fn store_player_var(&mut self, p: u8, i: u16, v: Value) {
        let observed = self.observed_run();
        let unstamped = self.faulty(memo::Fault::PlayerWrite);
        let Some(vars) = self.pvars.get_mut(usize::from(p)) else {
            return;
        };
        let i = usize::from(i);
        if vars.len() <= i {
            vars.resize(i + 1, Value::ZERO);
        }
        if !self.recurring.is_empty() && !debug::identical(&vars[i], &v) {
            self.writes.changed(recurring::var_key(Some(p), i as u16));
        }
        if !unstamped && let Some(m) = self.memo.as_deref_mut() {
            m.wrote_player(p, i as u16);
        }
        if let Some(w) = self.watch.as_deref_mut()
            && w.watches_player(i as u16)
        {
            w.wrote_player(p, i as u16, !debug::identical(&vars[i], &v));
        }
        if observed {
            self.observed_write(debug::VarRef::Player(p, i as u16), v);
        } else {
            vars[i] = v;
        }
    }

    fn outcome(mut self) -> Outcome {
        let c = &mut self.cost;
        c.work.set(Class::Action, c.actions);
        c.work.set(Class::Value, c.values - c.condition_values);
        c.work.set(Class::ConditionCheck, c.condition_checks);
        c.work.set(Class::ConditionValue, c.condition_values);
        let watch = self.watch.take();
        if watch.is_some() {
            c.on_change = Some(CondWork::default());
            c.on_change_strict = Some(CondWork::default());
        }
        for (i, r) in self.work.iter_mut().enumerate() {
            if let Some(w) = watch.as_deref() {
                let all = CondWork {
                    checks: r.condition_checks,
                    values: r.condition_values,
                };
                // A rule whose every check counts was not asked about.
                let (oc, strict) = if w.always(i) {
                    (all, all)
                } else {
                    w.counted(i)
                };
                for (rule, total, n) in [
                    (&mut r.on_change, &mut c.on_change, oc),
                    (&mut r.on_change_strict, &mut c.on_change_strict, strict),
                ] {
                    *rule = Some(n);
                    if let Some(t) = total {
                        t.checks += n.checks;
                        t.values += n.values;
                    }
                }
            }
            r.work = self.rule_classes.get(i).copied().unwrap_or_default();
            r.work.set(Class::Action, r.actions);
            r.work.set(Class::Value, r.values);
            r.work.set(Class::ConditionCheck, r.condition_checks);
            r.work.set(Class::ConditionValue, r.condition_values);
        }
        let named = |names: &[Option<String>], vals: &dyn Fn(u16) -> Value| {
            names
                .iter()
                .enumerate()
                .filter_map(|(i, n)| Some((n.clone()?, vals(i as u16))))
                .collect::<Vec<_>>()
        };
        let globals = named(&self.prog.global_names, &|i| self.global(i));
        let players = (0..self.world.len())
            .map(|p| {
                named(&self.prog.player_names, &|i| {
                    self.player_var(&Value::Player(p as u8), i)
                })
            })
            .collect();
        let stopped_at = if self.stop.is_some() {
            self.here()
        } else {
            Src::NONE
        };
        Outcome {
            effects: self.effects,
            globals,
            players,
            stopped_at,
            stop: self.stop,
            clip: self.clip,
            cost: self.cost,
            rules: self.work,
            reliance: self.ledger.reliance(),
            series: self.series.map(|(_, rows)| rows).unwrap_or_default(),
            waiting: self.waiting,
        }
    }

    /// Records that the run relied on `d` here (`fidelity.rs`).
    pub(crate) fn rely(&mut self, d: fidelity::Dep) {
        if let Some(log) = self.echo.as_mut() {
            log.push(memo::Echo::Rely(d));
        }
        self.relied(d);
    }

    /// [`Sim::rely`], not replayed on its own: for reliance that follows
    /// from something replayed (a variable's use).
    fn relied(&mut self, d: fidelity::Dep) {
        if self.reevaluating {
            return;
        }
        let at = self.here();
        self.ledger.record(d, self.tick, at);
    }

    /// The game's `==` on two values, recording a verdict that rested on
    /// the unmeasured band (`fidelity::EQ_TOLERANCE`).
    pub(crate) fn eq_rely(&mut self, a: &Value, b: &Value) -> bool {
        // Two empty arrays are equal by any rule the game might follow.
        if matches!((a, b), (Value::Array(x), Value::Array(y)) if !(x.is_empty() && y.is_empty())) {
            self.rely(fidelity::ARRAY_COMPARE_ARRAYS.dep());
        }
        match value::unlike(a, b) {
            value::Unlike::No => {}
            value::Unlike::ArrayNumber => self.rely(fidelity::COMPARE_ARRAY_NUMBER.dep()),
            value::Unlike::NumberOther => self.rely(fidelity::COMPARE_NUMBER_OTHER.dep()),
            value::Unlike::BoolRead => self.rely(fidelity::COMPARE_BOOL.dep()),
            value::Unlike::BoolOther => self.rely(fidelity::COMPARE_BOOL_OTHER.dep()),
            value::Unlike::Kinds => self.rely(fidelity::COMPARE_KINDS.dep()),
        }
        let (eq, banded) = a.eq_banded(b);
        if banded {
            self.rely(fidelity::EQ_TOLERANCE.dep());
        }
        eq
    }

    /// The origin of the instruction running (or that ran last).
    pub(crate) fn here(&self) -> Src {
        self.srcs
            .get(self.entry.0)
            .and_then(|c| c.get(self.entry.1))
            .copied()
            .unwrap_or(Src::NONE)
    }
}

#[cfg(test)]
mod group_tests;
#[cfg(test)]
mod host_chase_tests;
#[cfg(test)]
mod join_tests;
#[cfg(test)]
mod ledger_tests;
#[cfg(test)]
mod ternary_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod work_tests;

#[cfg(test)]
mod memo_tests;
#[cfg(test)]
mod recurring_tests;

#[cfg(test)]
mod clip_tests;
#[cfg(test)]
mod evidence_tests;
#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod number_slot_tests;
#[cfg(test)]
mod oracle_tests;
#[cfg(test)]
mod proposed_tests;
#[cfg(test)]
mod reliance_tests;
#[cfg(test)]
mod sitting_1213_tests;
#[cfg(test)]
mod sitting_1231_tests;
#[cfg(test)]
mod sitting_1231_world_tests;
