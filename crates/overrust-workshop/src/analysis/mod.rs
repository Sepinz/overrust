//! Static analysis of Workshop programs: problems that need the whole
//! program and the Workshop's execution model to see.
//!
//! The analysis runs on the IR the game will run (after optimisation and
//! allocation), so it covers OverRust source, pasted Workshop text and
//! OverPy alike. Control flow comes from the simulator's flattener, so
//! there is one model of Workshop control flow. Every finding carries a
//! [`Confidence`]; `docs/design/v0.4-static-analysis.md` states the rule
//! behind each one.

mod events;
pub(crate) mod facts;
pub(crate) mod flow;
mod loops;
mod mixed;
mod resources;
mod seg;
mod shared;
mod simulated;
mod stability;
mod vars;
mod work;

use crate::ir::{EventHeader, Expr, Program, Src, VarScope};
use crate::sim::exec::{Ins, flatten};
use facts::{Acts, ExprFacts, Var};
use flow::{Graph, Time};

pub use mixed::{Mixed, Recursion, Split};
pub use shared::{Overlaps, Reevaluated, Run, Shared, overlaps};
pub use simulated::Simulate;
pub use work::Stretch;

/// How sure a finding is. Ordered: a higher confidence is more certain.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Confidence {
    /// A pattern that is usually a problem in practice, not a fact about
    /// this program.
    Heuristic,
    /// Happens on some runs, depending on values or events.
    Possible,
    /// Happened in a simulated game (`analyze --simulate`).
    Simulated,
    /// Happens on every run that reaches it, under the modelled semantics.
    Proven,
}

impl Confidence {
    pub fn name(self) -> &'static str {
        match self {
            Confidence::Heuristic => "heuristic",
            Confidence::Possible => "possible",
            Confidence::Simulated => "simulated",
            Confidence::Proven => "proven",
        }
    }

    pub fn parse(s: &str) -> Option<Confidence> {
        Some(match s {
            "heuristic" => Confidence::Heuristic,
            "possible" => Confidence::Possible,
            "simulated" => Confidence::Simulated,
            "proven" => Confidence::Proven,
            _ => return None,
        })
    }
}

/// Another place a finding involves.
#[derive(Clone, Debug)]
pub struct Related {
    pub rule: usize,
    pub at: Src,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub code: &'static str,
    pub confidence: Confidence,
    pub message: String,
    /// The rule (or subroutine) it is in, by index.
    pub rule: usize,
    /// The statement it is about; `Src::NONE`: the rule.
    pub at: Src,
    pub related: Vec<Related>,
    pub notes: Vec<String>,
    pub help: Vec<String>,
}

impl Finding {
    fn new(code: &'static str, c: Confidence, rule: usize, at: Src, msg: String) -> Finding {
        Finding {
            code,
            confidence: c,
            message: msg,
            rule,
            at,
            related: Vec::new(),
            notes: Vec::new(),
            help: Vec::new(),
        }
    }

    fn note(mut self, n: impl Into<String>) -> Finding {
        self.notes.push(n.into());
        self
    }

    fn help(mut self, h: impl Into<String>) -> Finding {
        self.help.push(h.into());
        self
    }

    fn related(mut self, rule: usize, at: Src, label: impl Into<String>) -> Finding {
        self.related.push(Related {
            rule,
            at,
            label: label.into(),
        });
        self
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Work units (an action is 1, a value 0.25) a wait-free stretch of a
    /// rule may do before W0602 reports it.
    pub tick_budget: f64,
    /// Players in the largest lobby the mode runs in.
    pub players: u32,
    /// Which global and player variables the user declared, by index;
    /// `None`: all of them (Workshop and OverPy input). Variables the
    /// compiler made are not checked for races: the allocator keeps them
    /// safe.
    pub user_globals: Option<Vec<bool>>,
    pub user_players: Option<Vec<bool>>,
    /// Also run the program in simulated games (W0650-W0654).
    pub simulate: Option<Simulate>,
    /// Run the checks whose findings are all heuristic (W0602, W0608 in
    /// rules one instance runs, W0610, W0612, W0613). Off, the report
    /// leaves them out and the analysis costs less.
    pub heuristics: bool,
    /// Measure the heaviest stretch of each rule (W0602 needs them).
    pub stretches: bool,
    /// Variables the program's `#[test]` functions write, which are not
    /// part of the program: W0609 does not take the values the program
    /// gives them for all they can be (D3).
    pub written_by_tests: Vec<(crate::ir::VarScope, u16)>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            tick_budget: DEFAULT_TICK_BUDGET,
            players: 12,
            user_globals: None,
            user_players: None,
            heuristics: true,
            stretches: true,
            simulate: None,
            written_by_tests: Vec::new(),
        }
    }
}

/// Every code the analysis reports (what `#[allow(...)]` accepts).
pub const CODES: &[&str] = &[
    "W0601", "W0602", "W0603", "W0604", "W0605", "W0606", "W0607", "W0608", "W0609", "W0610",
    "W0611", "W0612", "W0613", "W0614", "W0615", "W0616", "W0650", "W0651", "W0652", "W0653",
    "W0654",
];

/// The default of [`Options::tick_budget`] (see the qualification report
/// for how it was chosen).
pub const DEFAULT_TICK_BUDGET: f64 = 2000.0;

/// The game's limit on HUD and in-world texts at once (check L1,
/// 2026-12-01).
pub use crate::sim::entities::TEXT_LIMIT;

/// The game's limit on array length (check L4, 2026-12-01).
pub const ARRAY_LIMIT: u32 = 1000;

pub struct Report {
    pub findings: Vec<Finding>,
    /// The heaviest wait-free stretch of each enabled rule, heaviest first.
    pub stretches: Vec<Stretch>,
}

/// What a subroutine does, seen from a call.
#[derive(Clone, Default, Debug)]
pub(crate) struct Summary {
    pub always_waits: bool,
    pub may_wait: bool,
    /// Variables it (and what it calls) may write, and read.
    pub writes: Vec<Var>,
    pub reads: Vec<Var>,
    /// It (or what it calls) acts on the game world.
    pub world: bool,
}

/// One enabled rule's action list and its graph.
pub(crate) struct Body<'p> {
    pub ins: Vec<Ins<'p>>,
    pub srcs: Vec<Src>,
    pub g: Graph,
    pub time: Vec<Time>,
}

pub(crate) struct Ctx<'p> {
    pub p: &'p Program,
    pub o: &'p Options,
    pub a: &'static Acts,
    pub f: ExprFacts,
    /// By rule index; `None` for disabled rules.
    pub bodies: Vec<Option<Body<'p>>>,
    /// Subroutine slot to rule index.
    pub sub_rule: Vec<Option<usize>>,
    /// By rule index (meaningful for subroutines).
    pub sums: Vec<Summary>,
    /// How often each place runs, built on first use (after `summarise`).
    places: std::cell::OnceCell<resources::Places>,
}

pub fn analyze(p: &Program, o: &Options) -> Report {
    let mut cx = Ctx::new(p, o);
    cx.summarise();
    let mut findings = Vec::new();
    loops::check(&cx, &mut findings);
    resources::check(&cx, &mut findings);
    events::check(&cx, &mut findings);
    vars::check(&cx, &mut findings);
    stability::check(&cx, &mut findings);
    let stretches = if o.heuristics || o.stretches {
        work::check(&cx, &mut findings)
    } else {
        Vec::new()
    };
    if let Some(s) = o.simulate {
        simulated::check(&cx, s, &mut findings);
    }
    findings.sort_by(|a, b| {
        (
            a.rule,
            a.at.index().unwrap_or(usize::MAX),
            a.code,
            &a.message,
        )
            .cmp(&(
                b.rule,
                b.at.index().unwrap_or(usize::MAX),
                b.code,
                &b.message,
            ))
    });
    findings.dedup_by(|a, b| {
        a.code == b.code
            && a.rule == b.rule
            && a.at.index() == b.at.index()
            && a.message == b.message
    });
    Report {
        findings,
        stretches,
    }
}

impl<'p> Ctx<'p> {
    fn new(p: &'p Program, o: &'p Options) -> Ctx<'p> {
        let sp = crate::Special::get();
        let f = ExprFacts::new(p);
        // Built on the first constant condition or skip: most programs have none.
        let ev: std::cell::RefCell<Option<crate::sim::Evaluator<'_>>> = Default::default();
        let constant = |e: crate::ir::ExprId| {
            let fixed = facts::RANDOM | facts::WORLD | facts::VARS | facts::EVENT | facts::UNKNOWN;
            (f.flags(e) & fixed == 0).then(|| {
                ev.borrow_mut()
                    .get_or_insert_with(|| crate::sim::Evaluator::new(p))
                    .expr(e)
            })
        };
        let mut sub_rule = vec![None; 256];
        let bodies = p
            .rules
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if r.disabled {
                    return None;
                }
                if let EventHeader::Subroutine(s) = r.event {
                    sub_rule[usize::from(s.0)] = Some(i);
                }
                let (ins, srcs) = flatten(&r.actions, sp.r#break, sp.r#continue);
                let g = Graph::build(&ins, p, &constant);
                let time = vec![Time::Plain; ins.len() + 1];
                Some(Body { ins, srcs, g, time })
            })
            .collect();
        Ctx {
            p,
            o,
            a: Acts::get(),
            f,
            bodies,
            sub_rule,
            sums: vec![Summary::default(); p.rules.len()],
            places: std::cell::OnceCell::new(),
        }
    }

    /// How often each place of each rule runs.
    pub(super) fn places(&self) -> &resources::Places {
        self.places.get_or_init(|| resources::Places::new(self))
    }

    /// The rule a `Call Subroutine` or `Start Rule` argument names.
    pub fn sub_of(&self, args: &[crate::ir::ExprId]) -> Option<usize> {
        match args.first().map(|&e| self.p.expr(e)) {
            Some(Expr::SubRef(s)) => self.sub_rule.get(usize::from(s.0)).copied().flatten(),
            _ => None,
        }
    }

    /// Whether node `pc` of `body` waits, with the current summaries.
    fn node_time(&self, b: &Body<'_>, pc: usize) -> Time {
        let Some(Ins::Act { id, args }) = b.ins.get(pc).copied() else {
            return Time::Plain;
        };
        if id == self.a.wait {
            return Time::Yield;
        }
        if id == self.a.wait_until {
            let sp = crate::Special::get();
            let never = matches!(args.first().map(|&e| self.p.expr(e)),
                Some(Expr::Value(v, _)) if *v == sp.r#false);
            return if never { Time::Yield } else { Time::Maybe };
        }
        if id == self.a.call
            && let Some(s) = self.sub_of(args)
        {
            let sum = &self.sums[s];
            return if sum.always_waits {
                Time::Yield
            } else if sum.may_wait {
                Time::Maybe
            } else {
                Time::Plain
            };
        }
        Time::Plain
    }

    /// Computes what each subroutine does (a least fixed point over the
    /// call graph: "always waits" starts false, so a recursion with no
    /// wait never claims one), then each node's [`Time`].
    fn summarise(&mut self) {
        // Own reads, writes and world actions of each body.
        let mut own: Vec<Summary> = vec![Summary::default(); self.p.rules.len()];
        let mut callees: Vec<Vec<usize>> = vec![Vec::new(); self.p.rules.len()];
        // Only subroutines are called: only their summaries are read.
        let subs: Vec<usize> = (0..self.p.rules.len())
            .filter(|&r| {
                self.bodies[r].is_some()
                    && matches!(self.p.rules[r].event, EventHeader::Subroutine(_))
            })
            .collect();
        for &r in &subs {
            let Some(b) = &self.bodies[r] else { continue };
            let s = &mut own[r];
            for ins in &b.ins {
                self.node_vars(ins, &mut s.reads, &mut s.writes);
                if let Ins::Act { id, args } = *ins {
                    if id == self.a.call
                        && let Some(t) = self.sub_of(args)
                    {
                        callees[r].push(t);
                    }
                    s.world |= self.a.acts_on_world(id, args, self.p);
                }
            }
            s.reads.sort_unstable();
            s.reads.dedup();
            s.writes.sort_unstable();
            s.writes.dedup();
        }
        self.sums = own.clone();
        for _ in 0..=self.p.rules.len().min(256) {
            let mut changed = false;
            for &r in &subs {
                let Some(b) = &self.bodies[r] else { continue };
                let time: Vec<Time> = (0..=b.ins.len()).map(|pc| self.node_time(b, pc)).collect();
                let end = b.g.end();
                let free = b.g.reach(0, &|x| time[x] == Time::Yield);
                // Waits on every way out, and does wait: a subroutine that
                // never returns and never waits does not count.
                let always =
                    !free[end] && (0..=b.ins.len()).any(|i| free[i] && time[i] == Time::Yield);
                let may = time
                    .iter()
                    .enumerate()
                    .any(|(i, t)| *t != Time::Plain && free[i]);
                let mut s = own[r].clone();
                for &c in &callees[r] {
                    let cs = &self.sums[c];
                    s.reads.extend_from_slice(&cs.reads);
                    s.writes.extend_from_slice(&cs.writes);
                    s.world |= cs.world;
                }
                s.reads.sort_unstable();
                s.reads.dedup();
                s.writes.sort_unstable();
                s.writes.dedup();
                s.always_waits = always;
                s.may_wait = may || always;
                let old = &self.sums[r];
                if old.always_waits != s.always_waits
                    || old.may_wait != s.may_wait
                    || old.reads.len() != s.reads.len()
                    || old.writes.len() != s.writes.len()
                    || old.world != s.world
                {
                    changed = true;
                    self.sums[r] = s;
                }
            }
            if !changed {
                break;
            }
        }
        for r in 0..self.bodies.len() {
            let time = match &self.bodies[r] {
                Some(b) => (0..=b.ins.len()).map(|pc| self.node_time(b, pc)).collect(),
                None => continue,
            };
            if let Some(b) = &mut self.bodies[r] {
                b.time = time;
            }
        }
    }

    /// The variables an instruction reads and writes by itself (a call
    /// adds its subroutine's through the summary, see [`Ctx::effect`]).
    pub fn node_vars(&self, ins: &Ins<'_>, reads: &mut Vec<Var>, writes: &mut Vec<Var>) {
        let p = self.p;
        match *ins {
            Ins::If { cond, .. } | Ins::ElseIf { cond, .. } | Ins::While { cond, .. } => {
                facts::reads(p, cond, reads)
            }
            Ins::For {
                player,
                var,
                start,
                stop,
                step,
                ..
            } => {
                for e in [Some(start), Some(stop), Some(step), player]
                    .into_iter()
                    .flatten()
                {
                    facts::reads(p, e, reads);
                }
                let scope = if player.is_some() {
                    VarScope::Player
                } else {
                    VarScope::Global
                };
                writes.push((scope, var.0));
            }
            Ins::Act { id, args } => {
                for &e in args {
                    facts::reads(p, e, reads);
                }
                facts::writes(p, args, writes);
                // A modify reads its variable.
                if id == self.a.mod_gv || id == self.a.mod_pv {
                    facts::writes(p, args, reads);
                }
            }
            _ => {}
        }
    }

    /// Reads and writes of node `pc` of rule `r`, its called subroutine's
    /// included, and whether it acts on the world. `For` loops' `End`s read
    /// and write their variable.
    pub fn effect(&self, r: usize, pc: usize) -> (Vec<Var>, Vec<Var>, bool) {
        let mut reads = Vec::new();
        let mut writes = Vec::new();
        let world = self.effect_into(r, pc, &mut reads, &mut writes);
        (reads, writes, world)
    }

    /// [`Ctx::effect`] into buffers the caller reuses (cleared first).
    pub fn effect_into(
        &self,
        r: usize,
        pc: usize,
        reads: &mut Vec<Var>,
        writes: &mut Vec<Var>,
    ) -> bool {
        reads.clear();
        writes.clear();
        let mut world = false;
        let Some(b) = &self.bodies[r] else {
            return world;
        };
        match b.ins.get(pc) {
            Some(Ins::End { back: Some(h) }) => {
                if let Some(Ins::For {
                    player,
                    var,
                    stop,
                    step,
                    ..
                }) = b.ins.get(*h)
                {
                    let scope = if player.is_some() {
                        VarScope::Player
                    } else {
                        VarScope::Global
                    };
                    reads.push((scope, var.0));
                    writes.push((scope, var.0));
                    facts::reads(self.p, *stop, reads);
                    facts::reads(self.p, *step, reads);
                }
            }
            Some(ins) => {
                self.node_vars(ins, reads, writes);
                if let Ins::Act { id, args } = *ins {
                    world |= self.a.acts_on_world(id, args, self.p);
                    if id == self.a.call
                        && let Some(s) = self.sub_of(args)
                    {
                        let sum = &self.sums[s];
                        reads.extend_from_slice(&sum.reads);
                        writes.extend_from_slice(&sum.writes);
                        world |= sum.world;
                    }
                }
            }
            None => {}
        }
        world
    }

    /// `Global.name` or `Player.name`, as the output spells the variable.
    pub fn var_name(&self, v: Var) -> String {
        let (names, prefix) = match v.0 {
            VarScope::Global => (&self.p.global_names, "Global"),
            VarScope::Player => (&self.p.player_names, "Event Player"),
        };
        match names.get(usize::from(v.1)).and_then(|n| n.as_deref()) {
            Some(n) => format!("{prefix}.{n}"),
            None => format!("{prefix}.{}", v.1),
        }
    }

    /// Whether the user declared this variable (see [`Options`]).
    pub fn is_user_var(&self, v: Var) -> bool {
        let list = match v.0 {
            VarScope::Global => &self.o.user_globals,
            VarScope::Player => &self.o.user_players,
        };
        match list {
            None => v.1 < 128,
            Some(l) => l.get(usize::from(v.1)).copied().unwrap_or(false),
        }
    }

    pub fn rule_name(&self, r: usize) -> &str {
        &self.p.rules[r].name
    }

    /// Where in rule `r` node `pc` came from.
    pub fn src(&self, r: usize, pc: usize) -> Src {
        self.bodies[r]
            .as_ref()
            .and_then(|b| b.srcs.get(pc).copied())
            .unwrap_or(Src::NONE)
    }
}
