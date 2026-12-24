//! Watching a simulation from outside: the hook the debugger and the
//! tracer are built on.
//!
//! An [`Observer`] is called before every action a thread runs, after
//! every change to a variable, and whenever a thread stops running. It
//! can read the paused state through [`Paused`], change a variable, and
//! end the run. Nothing else changes: a run with an observer that only
//! watches has the same outcome as a run without one (`tests.rs` checks
//! this on generated programs).
//!
//! Only one thread runs at a time, and nothing else changes the program's
//! variables while it runs until it waits (D8, check A1). An observer
//! that records each thread's position when it is parked therefore knows
//! where every other thread is while one is paused.

use super::exec::{Ins, Thread, Wait};
use super::value::Value;
use super::{Config, Outcome, SimPlayer, Stop};
use crate::ir::{Expr, ExprId, Program, Src};
use overrust_catalog::catalog;

/// What the run does after an observer's call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Run the action.
    Go,
    /// End the run before the action ([`Stop::Halted`]).
    Halt,
}

/// A variable of the program: a global, or a player variable of one
/// simulated player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VarRef {
    Global(u16),
    /// (player, variable).
    Player(u8, u16),
}

/// A thread, as an observer sees it.
#[derive(Clone, Copy, Debug)]
pub struct ThreadView<'a> {
    /// The rule it runs (`None` for a subroutine started by `Start Rule`).
    pub rule: Option<usize>,
    /// The action list it started in. With `rule` and `player`, this
    /// identifies the thread: no two live threads share all three.
    pub root: usize,
    /// The event player's index into [`Config::players`].
    pub player: Option<u8>,
    /// (action list, position) per subroutine call, outermost first.
    pub frames: &'a [(usize, usize)],
    /// The tick it runs again in, when it waits.
    pub wake: u32,
    /// It waits in a `Wait Until` (which also ends when its condition
    /// holds).
    pub until: bool,
}

impl ThreadView<'_> {
    pub(crate) fn of(t: &Thread) -> ThreadView<'_> {
        ThreadView {
            rule: t.rule,
            root: t.root,
            player: t.ev,
            frames: &t.frames,
            wake: t.wake,
            until: matches!(t.wait, Wait::Until { .. }),
        }
    }
}

/// How a thread stopped running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parked {
    /// It waits, and runs again later.
    Waiting,
    /// It ran to its end, or was aborted.
    Finished,
}

/// Watches a run. Every method has a default that does nothing.
pub trait Observer {
    /// Before each action (each entry of a Workshop action list: `If`,
    /// `End` and loop heads included). `p` is the paused state.
    fn action(&mut self, p: &mut Paused<'_, '_>) -> Control {
        let _ = p;
        Control::Go
    }

    /// A variable changed (writes that leave it as it was are not
    /// reported). Writes by `Chase` actions happen between ticks.
    fn wrote(&mut self, var: VarRef, old: &Value, new: &Value) {
        let _ = (var, old, new);
    }

    /// A thread stopped running.
    fn parked(&mut self, t: &ThreadView<'_>, how: Parked) {
        let _ = (t, how);
    }

    /// A tick begins.
    fn tick(&mut self, tick: u32) {
        let _ = tick;
    }
}

/// The hook that needs the observed simulator itself ([`Paused`] holds
/// it): nothing for a plain run.
pub(crate) trait Hooks {
    /// Before an action; true if the observer ended the run.
    fn action(&mut self, t: &Thread, code: usize, pc: usize) -> bool;
}

impl Hooks for super::Sim<'_, false> {
    #[inline(always)]
    fn action(&mut self, _: &Thread, _: usize, _: usize) -> bool {
        false
    }
}

impl Hooks for super::Sim<'_, true> {
    #[cold]
    #[inline(never)]
    fn action(&mut self, t: &Thread, code: usize, pc: usize) -> bool {
        let Some(o) = self.observer.take() else {
            return false;
        };
        let mut p = Paused {
            sim: self,
            t,
            code,
            pc,
        };
        let c = o.action(&mut p);
        self.observer = Some(o);
        if c == Control::Halt {
            self.stop = Some(super::Stop::Halted { tick: self.tick });
            return true;
        }
        false
    }
}

/// Runs a program as [`super::simulate`] does, with an observer. With
/// `until`, the run ends after the tick in which that rule's instance
/// ended (as [`super::simulate_until`]).
pub fn observe(
    prog: &Program,
    cfg: &Config,
    until: Option<usize>,
    obs: &mut dyn Observer,
) -> (Outcome, Option<u32>) {
    let mut sim = super::Sim::<true>::new(prog, cfg);
    sim.observer = Some(obs);
    let ended = sim.run_ticks(cfg, until);
    sim.observer = None;
    (sim.outcome(), ended)
}

/// The state of a run paused before an action.
pub struct Paused<'a, 'p> {
    pub(crate) sim: &'a mut super::Sim<'p, true>,
    pub(crate) t: &'a Thread,
    pub(crate) code: usize,
    pub(crate) pc: usize,
}

/// The action about to run, with its arguments' values.
#[derive(Clone, Debug)]
pub struct Current {
    /// `Set Global Variable`, `If`, `While`, ...
    pub name: String,
    /// (parameter name, value). A variable an action sets is shown by its
    /// name, not evaluated.
    pub args: Vec<(String, Value)>,
}

impl<'p> Paused<'_, 'p> {
    pub fn tick(&self) -> u32 {
        self.sim.tick
    }

    pub fn thread(&self) -> ThreadView<'_> {
        ThreadView::of(self.t)
    }

    /// (action list, position) of the action about to run.
    pub fn at(&self) -> (usize, usize) {
        (self.code, self.pc)
    }

    /// The origin of the action about to run (in the program simulated).
    pub fn src(&self) -> Src {
        self.sim.srcs[self.code][self.pc]
    }

    /// The rule each action list belongs to (a subroutine's list belongs
    /// to its own rule), by action list.
    pub fn rule_of(&self, code: usize) -> usize {
        self.sim.code_rule[code]
    }

    pub fn program(&self) -> &'p Program {
        self.sim.prog
    }

    pub fn global(&self, i: u16) -> Value {
        self.sim.global(i)
    }

    pub fn player_var(&self, player: u8, i: u16) -> Value {
        self.sim.player_var(&Value::Player(player), i)
    }

    pub fn var(&self, v: VarRef) -> Value {
        match v {
            VarRef::Global(i) => self.global(i),
            VarRef::Player(p, i) => self.player_var(p, i),
        }
    }

    /// Changes a variable, as the debugger's "set value". The change is
    /// not reported to the observer.
    pub fn set_var(&mut self, v: VarRef, value: Value) {
        match v {
            VarRef::Global(i) => self.sim.set_global(i, value),
            VarRef::Player(p, i) => self.sim.set_player_var(&Value::Player(p), i, value),
        }
    }

    pub fn players(&self) -> &[SimPlayer] {
        &self.sim.world
    }

    /// Texts alive (in-world texts and HUD texts), as `text_count()`.
    pub fn text_count(&self) -> usize {
        self.sim.live.count(super::entities::Counts::Text)
    }

    /// Other entities alive (effects, beams, icons), as `entity_count()`.
    pub fn entity_count(&self) -> usize {
        self.sim.live.count(super::entities::Counts::Entity)
    }

    /// Actions run so far in this tick, and the most a tick may run.
    pub fn tick_actions(&self) -> (u64, u64) {
        (self.sim.tick_actions, self.sim.max_actions)
    }

    /// Work done so far in this tick, and the most a tick may do, in
    /// provisional units ([`super::TICK_UNITS`]; infinite: no budget).
    pub fn tick_work(&self) -> (f64, f64) {
        (self.sim.tick_work(), self.sim.tick_budget)
    }

    /// Actions run so far in the whole run.
    pub fn actions(&self) -> u64 {
        self.sim.cost.actions
    }

    /// The things the program has done to the game so far.
    pub fn effects(&self) -> &[super::Effect] {
        &self.sim.effects
    }

    /// The other player of the event the thread runs for (the attacker of
    /// `Player Took Damage`, ...) and the event's amount (damage or
    /// healing), in the test world.
    pub fn event_values(&self) -> Option<(Option<u8>, f64)> {
        self.t.data.map(|d| (d.other, d.amount))
    }

    /// Evaluates one of the program's expressions in the paused thread's
    /// context, quietly: no work is counted and the random state is
    /// restored, so the run goes on as if it had not been evaluated.
    pub fn eval(&mut self, e: ExprId) -> Value {
        let s = &mut *self.sim;
        let saved = (s.rng, s.quiet, s.evaluated);
        s.quiet = true;
        let v = s.eval(e, self.t.ev);
        (s.rng, s.quiet, s.evaluated) = saved;
        v
    }

    /// The Workshop name of the action about to run (`Set Global
    /// Variable`, `If`, `End`), without evaluating anything.
    pub fn action_name(&self) -> &'static str {
        match self.sim.code[self.code][self.pc] {
            Ins::Act { id, .. } => catalog().action(id).wname,
            Ins::If { .. } => "If",
            Ins::ElseIf { .. } => "Else If",
            Ins::Else { .. } => "Else",
            Ins::End { .. } => "End",
            Ins::While { .. } => "While",
            Ins::For { .. } => "For",
            Ins::Break(_) => "Break",
            Ins::Continue(_) => "Continue",
            Ins::Disabled => "disabled action",
        }
    }

    /// The action about to run, its arguments evaluated quietly.
    pub fn current(&mut self) -> Current {
        let prog = self.sim.prog;
        let ins = self.sim.code[self.code][self.pc];
        let named = |n: &str, v| (n.to_string(), v);
        match ins {
            Ins::Act { id, args } => {
                let f = catalog().action(id);
                let mut out = Vec::with_capacity(args.len());
                for (k, &a) in args.iter().enumerate() {
                    let name = f.params.get(k).map_or("", |p| p.name).to_string();
                    let v = match prog.expr(a) {
                        Expr::VarRef(scope, v) => {
                            let names = match scope {
                                crate::ir::VarScope::Global => &prog.global_names,
                                crate::ir::VarScope::Player => &prog.player_names,
                            };
                            let n = names.get(usize::from(v.0)).cloned().flatten();
                            Value::Str(n.unwrap_or_else(|| format!("variable {}", v.0)).into())
                        }
                        _ => self.eval(a),
                    };
                    out.push((name, v));
                }
                Current {
                    name: f.wname.to_string(),
                    args: out,
                }
            }
            Ins::If { cond, .. } => Current {
                name: "If".into(),
                args: vec![named("condition", self.eval(cond))],
            },
            Ins::ElseIf { cond, .. } => Current {
                name: "Else If".into(),
                args: vec![named("condition", self.eval(cond))],
            },
            Ins::While { cond, .. } => Current {
                name: "While".into(),
                args: vec![named("condition", self.eval(cond))],
            },
            Ins::For {
                start, stop, step, ..
            } => Current {
                name: "For".into(),
                args: vec![
                    named("start", self.eval(start)),
                    named("stop", self.eval(stop)),
                    named("step", self.eval(step)),
                ],
            },
            Ins::Else { .. } => Current {
                name: "Else".into(),
                args: Vec::new(),
            },
            Ins::End { .. } => Current {
                name: "End".into(),
                args: Vec::new(),
            },
            Ins::Break(_) => Current {
                name: "Break".into(),
                args: Vec::new(),
            },
            Ins::Continue(_) => Current {
                name: "Continue".into(),
                args: Vec::new(),
            },
            Ins::Disabled => Current {
                name: "disabled action".into(),
                args: Vec::new(),
            },
        }
    }
}

/// Exactly the same value (unlike [`Value::same`], which allows rounding).
pub fn identical(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.to_bits() == y.to_bits(),
        (Value::Vector(x), Value::Vector(y)) => {
            x.iter().zip(y).all(|(p, q)| p.to_bits() == q.to_bits())
        }
        (Value::Array(x), Value::Array(y)) => {
            std::rc::Rc::ptr_eq(x, y)
                || (x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| identical(p, q)))
        }
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Player(x), Value::Player(y)) => x == y,
        (Value::Enum(e, x), Value::Enum(f, y)) => e == f && x == y,
        (Value::Opaque(x), Value::Opaque(y)) => x == y,
        _ => false,
    }
}

impl Stop {
    /// The tick the run stopped in.
    pub fn tick(self) -> u32 {
        match self {
            Stop::ActionLimit { tick }
            | Stop::WorkLimit { tick }
            | Stop::CallDepth { tick }
            | Stop::ResourceLimit { tick }
            | Stop::Halted { tick } => tick,
        }
    }
}

/// One action list of a simulated program, as the simulator lays it out:
/// the action lists are numbered as [`Paused::at`] numbers them.
#[derive(Clone, Debug)]
pub struct ActionList {
    /// The rule (or subroutine rule) it is the actions of.
    pub rule: usize,
    /// The origin of each entry.
    pub srcs: Vec<Src>,
    /// Each entry's kind: what [`Paused::current`] names it.
    pub kinds: Vec<EntryKind>,
    /// The variable each entry writes (`true`: global): `Set`, `Modify`, the
    /// head and the `End` of a `For`. The player of a player variable is not told.
    pub writes: Vec<Option<(bool, u16)>>,
}

/// What an entry of an action list is, as far as stepping cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// An action; `call` when it is `Call Subroutine`, `wait` when it is a
    /// wait.
    Action {
        id: overrust_catalog::ActionId,
        call: bool,
        wait: bool,
    },
    /// `If`, `While`, `For`.
    Branch,
    /// `Else If`, `Else` (each runs only to skip to `End`), `End`, `Break`,
    /// `Continue`: control flow with no source of its own.
    Jump,
}

/// The action lists the simulator runs for a program, in its numbering.
pub fn layout(prog: &Program) -> Vec<ActionList> {
    let sp = crate::special::Special::get();
    let cat = catalog();
    let call = cat.action_by_ident("call_subroutine");
    let waits = ["wait", "wait_until"].map(|w| cat.action_by_ident(w));
    let mut out = Vec::new();
    for (ri, r) in prog.rules.iter().enumerate() {
        if r.disabled {
            continue;
        }
        let (code, srcs) = super::exec::flatten(&r.actions, sp.r#break, sp.r#continue);
        let kinds = code
            .iter()
            .map(|ins| match *ins {
                Ins::Act { id, .. } => EntryKind::Action {
                    id,
                    call: Some(id) == call,
                    wait: waits.contains(&Some(id)),
                },
                Ins::If { .. } | Ins::While { .. } | Ins::For { .. } => EntryKind::Branch,
                // An `Else If` or `Else` runs only at the end of the branch
                // above it, to skip to `End` (a false condition jumps past
                // it): control flow with no source of its own.
                Ins::ElseIf { .. }
                | Ins::Else { .. }
                | Ins::End { .. }
                | Ins::Break(_)
                | Ins::Continue(_)
                // A disabled action is passed over without a stop.
                | Ins::Disabled => EntryKind::Jump,
            })
            .collect();
        let counter = |head: &Ins<'_>| match *head {
            Ins::For { player, var, .. } => Some((player.is_none(), var.0)),
            _ => None,
        };
        let writes = code
            .iter()
            .map(|ins| match *ins {
                Ins::Act { args, .. } => args.iter().find_map(|&x| match *prog.expr(x) {
                    Expr::VarRef(scope, v) => Some((scope == crate::ir::VarScope::Global, v.0)),
                    _ => None,
                }),
                Ins::For { .. } => counter(ins),
                Ins::End { back: Some(k) } => counter(&code[k]),
                _ => None,
            })
            .collect();
        out.push(ActionList {
            rule: ri,
            srcs,
            kinds,
            writes,
        });
    }
    out
}
