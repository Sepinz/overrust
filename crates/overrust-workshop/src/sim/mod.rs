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

mod eval;
mod exec;
pub mod value;
mod world;

use crate::ir::{EventHeader, Program};
use crate::special::Special;
use eval::Op;
use exec::{Ins, Thread, Turn, Wait};
use overrust_catalog::{ActionId, Catalog, catalog};
pub use value::Value;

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

#[derive(Clone, Debug)]
pub struct Config {
    pub ticks: u32,
    pub players: Vec<SimPlayer>,
    /// Seed of random values and of the oracle.
    pub seed: u64,
    /// Actions one tick may execute before the run stops (a program that
    /// loops without waiting would crash the server).
    pub max_actions_per_tick: u64,
    /// On average, ticks between two firings of a player event for one
    /// player (0: player events never fire).
    pub event_period: u32,
}

impl Default for Config {
    /// Ten seconds with two players in each team.
    fn default() -> Config {
        let p = |slot: u8, team: u8, hero| SimPlayer {
            slot,
            team,
            hero,
            alive: true,
            health: 200.0,
            max_health: 200.0,
            position: [
                10.0 * f64::from(team) + 3.0 * f64::from(slot),
                0.0,
                5.0 * f64::from(slot) - 7.0,
            ],
        };
        Config {
            ticks: 625,
            players: vec![p(0, 1, 0), p(1, 1, 1), p(0, 2, 2), p(1, 2, 3)],
            seed: 0x5eed,
            max_actions_per_tick: 50_000,
            event_period: 47,
        }
    }
}

/// An action that acts on the game world, with its evaluated arguments.
#[derive(Clone, Debug)]
pub struct Effect {
    pub tick: u32,
    pub action: ActionId,
    pub args: Vec<Value>,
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
            && self.args.iter().zip(&o.args).all(|(a, b)| a.same(b))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// More than `max_actions_per_tick` actions in one tick.
    ActionLimit { tick: u32 },
    /// Subroutine calls nested too deeply.
    CallDepth { tick: u32 },
}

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
}

/// Work attributed to one rule: its actions, including the subroutines it
/// calls, and its conditions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuleWork {
    pub actions: u64,
    pub values: u64,
    pub condition_checks: u64,
    pub condition_values: u64,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub effects: Vec<Effect>,
    /// Final value of every named global variable.
    pub globals: Vec<(String, Value)>,
    /// Final value of every named player variable, per player.
    pub players: Vec<Vec<(String, Value)>>,
    pub stop: Option<Stop>,
    pub cost: Cost,
    /// Work per rule, by rule index (subroutines are rules too).
    pub rules: Vec<RuleWork>,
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
        }
    }
}

/// A rule running for one event player (or once, for a global rule).
struct Instance {
    rule: usize,
    ev: Option<u8>,
    /// For a player event other than `Ongoing`: a number that spreads the
    /// event's firings over the ticks.
    fires: Option<u64>,
    /// Conditions were true when it last started and have not been false
    /// since: it does not start again until they turn false and true.
    latched: bool,
    thread: Option<Thread>,
}

pub(crate) struct Sim<'p> {
    prog: &'p Program,
    sp: &'static Special,
    cat: &'static Catalog,
    ops: &'static [Op],
    acts: Acts,
    world: Vec<SimPlayer>,
    seed: u64,
    rng: u64,
    tick: u32,
    globals: Vec<Value>,
    pvars: Vec<Vec<Value>>,
    /// Current array element and index of `Filtered Array` and friends.
    elems: Vec<(Value, usize)>,
    /// Flattened action lists.
    code: Vec<Vec<Ins<'p>>>,
    /// Action list of each rule (by rule index) and subroutine (by slot).
    rule_code: Vec<Option<usize>>,
    subs: Vec<Option<usize>>,
    start_requests: Vec<(usize, Option<u8>, bool)>,
    effects: Vec<Effect>,
    stop: Option<Stop>,
    max_actions: u64,
    event_period: u32,
    cost: Cost,
    tick_actions: u64,
    tick_values: u64,
    /// Executions per action list entry, when profiling.
    profile: Option<Vec<Vec<u64>>>,
    /// Rule each action list belongs to, the rule whose work is being
    /// counted, and the counts.
    code_rule: Vec<usize>,
    current: usize,
    in_conditions: bool,
    work: Vec<RuleWork>,
}

/// Runs a program and returns what it did.
pub fn simulate(prog: &Program, cfg: &Config) -> Outcome {
    let mut sim = Sim::new(prog, cfg);
    sim.run_ticks(cfg);
    sim.outcome()
}

/// How often each action of each rule ran: `counts[rule][i]` for the
/// `i`-th entry of the rule's Workshop action list (see [`flat_size`]).
/// Disabled rules have no entries.
#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub counts: Vec<Vec<u64>>,
    /// Simulated seconds the counts cover.
    pub seconds: f64,
}

/// Runs a program and counts how often each action runs.
pub fn profile(prog: &Program, cfg: &Config) -> (Outcome, Profile) {
    let mut sim = Sim::new(prog, cfg);
    sim.profile = Some(sim.code.iter().map(|c| vec![0; c.len()]).collect());
    sim.run_ticks(cfg);
    let per_code = sim.profile.take().unwrap_or_default();
    let counts = sim
        .rule_code
        .iter()
        .map(|c| c.and_then(|c| per_code.get(c).cloned()).unwrap_or_default())
        .collect();
    let seconds = f64::from(sim.tick + 1) * TICK;
    (sim.outcome(), Profile { counts, seconds })
}

/// Entries a statement takes in the Workshop action list: one per action,
/// plus `If`, `Else If`, `Else`, loop heads and `End`s. Disabled actions
/// take none.
pub fn flat_size(s: &crate::ir::Stmt) -> usize {
    use crate::ir::Stmt;
    let block = |b: &[Stmt]| b.iter().map(flat_size).sum::<usize>();
    match s {
        Stmt::Action { disabled, .. } => usize::from(!disabled),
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

impl Sim<'_> {
    fn run_ticks(&mut self, cfg: &Config) {
        let sim = self;
        let mut instances = sim.instances();
        let mut started: Vec<(usize, Thread)> = Vec::new();
        for tick in 0..cfg.ticks {
            sim.tick = tick;
            sim.tick_actions = 0;
            sim.tick_values = 0;
            for inst in &mut instances {
                sim.schedule(inst);
                sim.start_threads(&mut started);
                if sim.stop.is_some() {
                    break;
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
            if sim.stop.is_some() {
                break;
            }
        }
    }
}

/// The value of one expression of a program, evaluated at tick 0 with no
/// event player, in the default world: the reference the constant folder
/// is tested against.
pub fn eval_expr(prog: &Program, e: crate::ir::ExprId) -> Value {
    let cfg = Config::default();
    let mut sim = Sim::new(prog, &cfg);
    sim.eval(e, None)
}

impl<'p> Sim<'p> {
    fn new(prog: &'p Program, cfg: &Config) -> Sim<'p> {
        let sp = Special::get();
        let cat = catalog();
        let mut s = Sim {
            prog,
            sp,
            cat,
            ops: eval::ops(),
            acts: Acts::load(sp, cat),
            world: cfg.players.iter().copied().take(255).collect(),
            seed: cfg.seed,
            rng: cfg.seed | 1,
            tick: 0,
            globals: Vec::new(),
            pvars: vec![Vec::new(); cfg.players.len().min(255)],
            elems: Vec::new(),
            code: Vec::new(),
            rule_code: Vec::new(),
            subs: Vec::new(),
            start_requests: Vec::new(),
            effects: Vec::new(),
            stop: None,
            max_actions: cfg.max_actions_per_tick,
            event_period: cfg.event_period,
            cost: Cost::default(),
            tick_actions: 0,
            tick_values: 0,
            profile: None,
            code_rule: Vec::new(),
            current: 0,
            in_conditions: false,
            work: vec![RuleWork::default(); prog.rules.len()],
        };
        for (ri, r) in prog.rules.iter().enumerate() {
            if r.disabled {
                s.rule_code.push(None);
                continue;
            }
            let at = s.code.len();
            s.code
                .push(exec::flatten(&r.actions, sp.r#break, sp.r#continue));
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
        s
    }

    /// One instance per global rule, and per matching player for an
    /// `Ongoing - Each Player` rule. Other events never fire.
    fn instances(&self) -> Vec<Instance> {
        let global = self.cat.event_by_ident("ongoing_global");
        let each = self.cat.event_by_ident("ongoing_each_player");
        let mut out = Vec::new();
        for (i, r) in self.prog.rules.iter().enumerate() {
            if self.rule_code[i].is_none() {
                continue;
            }
            let inst = |ev| Instance {
                rule: i,
                ev,
                fires: None,
                latched: false,
                thread: None,
            };
            match &r.event {
                EventHeader::Global(e) if Some(*e) == global => out.push(inst(None)),
                EventHeader::Player {
                    event,
                    team,
                    player,
                } => {
                    let fires = (Some(*event) != each).then_some(u64::from(event.0) * 7919);
                    if fires.is_some() && self.event_period == 0 {
                        continue;
                    }
                    for (k, p) in self.world.iter().enumerate() {
                        if self.matches(p, team, player) {
                            let mut x = inst(Some(k as u8));
                            x.fires = fires.map(|f| f + k as u64 * 104_729);
                            out.push(x);
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Whether a player passes a rule's team and player filters.
    fn matches(&self, p: &SimPlayer, team: &str, player: &str) -> bool {
        let team_ok = match team {
            "Team 1" => p.team == 1,
            "Team 2" => p.team == 2,
            _ => true,
        };
        let player_ok = match player.strip_prefix("Slot ") {
            Some(n) => n.trim().parse::<u8>().ok() == Some(p.slot),
            None if player == "All" => true,
            None => {
                let heroes = self.cat.enum_(self.sp.hero_enum);
                heroes.variant_by_wname(player) == Some(p.hero)
            }
        };
        team_ok && player_ok
    }

    /// Starts, aborts, restarts and resumes one rule instance.
    fn schedule(&mut self, inst: &mut Instance) {
        if let Some(f) = inst.fires {
            return self.schedule_event(inst, f);
        }
        let cond = self.conditions(inst.rule, inst.ev);
        let mut th = inst.thread.take();
        match &mut th {
            Some(t) => {
                match t.wait {
                    Wait::AbortWhenFalse if !cond => th = None,
                    Wait::RestartWhenTrue if cond && !t.prev_cond => t.restart(self.tick),
                    _ => {}
                }
                if let Some(t) = &mut th {
                    t.prev_cond = cond;
                }
            }
            None if cond && !inst.latched => {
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

    /// A player-event rule: each firing starts it if its conditions hold
    /// and it is not already running.
    fn schedule_event(&mut self, inst: &mut Instance, spread: u64) {
        let mut th = inst.thread.take();
        let period = u64::from(self.event_period.max(1));
        let mut h = spread ^ self.seed ^ (u64::from(self.tick) << 20);
        h = h.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let fired = (h >> 32).is_multiple_of(period);
        if th.is_none()
            && fired
            && self.conditions(inst.rule, inst.ev)
            && let Some(root) = self.rule_code[inst.rule]
        {
            th = Some(Thread::new(Some(inst.rule), inst.ev, root, self.tick));
        }
        if let Some(t) = &mut th {
            let aborted = t.wait == Wait::AbortWhenFalse && !self.conditions(inst.rule, inst.ev);
            if aborted || self.resume(t) == Turn::Done {
                th = None;
            }
        }
        inst.thread = th;
    }

    /// Runs a thread if it is due.
    fn resume(&mut self, t: &mut Thread) -> Turn {
        if let Wait::Until { cond, deadline } = t.wait {
            let ev = t.ev;
            if self.tick < deadline && !self.eval(cond, ev).truthy() {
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
    fn start_threads(&mut self, started: &mut Vec<(usize, Thread)>) {
        for (sub, ev, restart) in std::mem::take(&mut self.start_requests) {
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
        self.cost.condition_checks += 1;
        if let Some(w) = self.work.get_mut(rule) {
            w.condition_checks += 1;
        }
        let ok = prog.rules[rule]
            .conditions
            .iter()
            .all(|&c| self.eval(c, ev).truthy());
        (self.current, self.in_conditions) = saved;
        ok
    }

    pub(crate) fn count_action(&mut self) -> bool {
        self.cost.actions += 1;
        self.tick_actions += 1;
        if let Some(w) = self.work.get_mut(self.current) {
            w.actions += 1;
        }
        if self.tick_actions > self.max_actions {
            self.stop = Some(Stop::ActionLimit { tick: self.tick });
            return false;
        }
        true
    }

    pub(crate) fn count_value(&mut self) {
        self.cost.values += 1;
        self.tick_values += 1;
        let w = self.work.get_mut(self.current);
        if self.in_conditions {
            self.cost.condition_values += 1;
            if let Some(w) = w {
                w.condition_values += 1;
            }
        } else if let Some(w) = w {
            w.values += 1;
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

    pub(crate) fn set_global(&mut self, i: u16, v: Value) {
        let i = usize::from(i);
        if self.globals.len() <= i {
            self.globals.resize(i + 1, Value::ZERO);
        }
        self.globals[i] = v;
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
        let Some(vars) = self.pvars.get_mut(usize::from(*p)) else {
            return;
        };
        let i = usize::from(i);
        if vars.len() <= i {
            vars.resize(i + 1, Value::ZERO);
        }
        vars[i] = v;
    }

    fn outcome(self) -> Outcome {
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
        Outcome {
            effects: self.effects,
            globals,
            players,
            stop: self.stop,
            cost: self.cost,
            rules: self.work,
        }
    }
}

#[cfg(test)]
mod tests;
