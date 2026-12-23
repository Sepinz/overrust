//! Action execution.
//!
//! Rule bodies are flattened into the Workshop's own action list (`If`,
//! `Else If`, `Else`, `End`, `While`, `For`, ... each one entry), so that
//! `Skip` counts actions exactly as the game does and control flow jumps
//! the way the game's does. A thread is a stack of (action list, position)
//! frames: one per subroutine call.

use super::eval::{Arith, append, remove};
use super::groups::Reads;
use super::value::Value;
use super::{Effect, Sim, TICK};
use crate::ir::{Expr, ExprId, Src, Stmt, VarIdx};
use overrust_catalog::ActionId;

/// `Append To Array` among the operations of a `Modify`.
const APPEND: u16 = 8;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Ins<'p> {
    Act {
        id: ActionId,
        args: &'p [ExprId],
    },
    If {
        cond: ExprId,
        next: usize,
    },
    ElseIf {
        cond: ExprId,
        next: usize,
        end: usize,
    },
    Else {
        end: usize,
    },
    /// `End`; `back` is the loop it closes, if any.
    End {
        back: Option<usize>,
    },
    While {
        cond: ExprId,
        end: usize,
    },
    For {
        player: Option<ExprId>,
        var: VarIdx,
        start: ExprId,
        stop: ExprId,
        step: ExprId,
        end: usize,
    },
    /// `Break` / `Continue`, with the innermost enclosing loop.
    Break(Option<usize>),
    Continue(Option<usize>),
    /// A disabled action: it does nothing, but a `Skip` counts it (check
    /// P1, 2026-12-01).
    Disabled,
}

pub(crate) fn flatten<'p>(
    stmts: &'p [Stmt],
    sim_break: ActionId,
    sim_continue: ActionId,
) -> (Vec<Ins<'p>>, Vec<Src>) {
    struct F<'p> {
        out: Vec<Ins<'p>>,
        /// The origin of each instruction.
        srcs: Vec<Src>,
        /// The origin of the statement being flattened.
        at: Src,
        loops: Vec<usize>,
        brk: ActionId,
        cont: ActionId,
        els: ActionId,
        /// Bare `Else` actions of each open `If` (they jump to its `End`).
        ifs: Vec<Vec<usize>>,
    }
    impl<'p> F<'p> {
        fn block(&mut self, stmts: &'p [Stmt]) {
            stmts.iter().for_each(|s| self.stmt(s));
        }
        fn set_next(&mut self, at: usize, to: usize) {
            match &mut self.out[at] {
                Ins::If { next, .. } | Ins::ElseIf { next, .. } => *next = to,
                _ => {}
            }
        }
        fn push(&mut self, ins: Ins<'p>) {
            self.out.push(ins);
            self.srcs.push(self.at);
        }
        fn stmt(&mut self, s: &'p Stmt) {
            let outer = std::mem::replace(&mut self.at, s.src());
            self.stmt_at(s);
            self.at = outer;
        }
        fn stmt_at(&mut self, s: &'p Stmt) {
            match s {
                Stmt::Action { disabled: true, .. } => self.push(Ins::Disabled),
                Stmt::Action { id, args, .. } => {
                    let ins = if *id == self.brk {
                        Ins::Break(self.loops.last().copied())
                    } else if *id == self.cont {
                        Ins::Continue(self.loops.last().copied())
                    } else if *id == self.els && !self.ifs.is_empty() {
                        let at = self.out.len();
                        if let Some(v) = self.ifs.last_mut() {
                            v.push(at);
                        }
                        Ins::Else { end: 0 }
                    } else {
                        Ins::Act { id: *id, args }
                    };
                    self.push(ins);
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    let mut heads = vec![self.out.len()];
                    self.push(Ins::If {
                        cond: *cond,
                        next: 0,
                    });
                    self.ifs.push(Vec::new());
                    self.block(then);
                    for (c, body) in elifs {
                        let at = self.out.len();
                        self.set_next(*heads.last().unwrap_or(&at), at);
                        heads.push(at);
                        self.push(Ins::ElseIf {
                            cond: *c,
                            next: 0,
                            end: 0,
                        });
                        self.block(body);
                    }
                    let mut else_at = None;
                    if let Some(body) = els {
                        let at = self.out.len();
                        self.set_next(*heads.last().unwrap_or(&at), at);
                        else_at = Some(at);
                        self.push(Ins::Else { end: 0 });
                        self.block(body);
                    }
                    let end = self.out.len();
                    self.push(Ins::End { back: None });
                    if else_at.is_none() {
                        self.set_next(*heads.last().unwrap_or(&end), end);
                    }
                    let bare = self.ifs.pop().unwrap_or_default();
                    for &h in heads.iter().chain(else_at.iter()).chain(bare.iter()) {
                        match &mut self.out[h] {
                            Ins::ElseIf { end: e, .. } | Ins::Else { end: e } => *e = end,
                            _ => {}
                        }
                    }
                }
                Stmt::While { cond, body, .. } => {
                    let head = self.out.len();
                    self.push(Ins::While {
                        cond: *cond,
                        end: 0,
                    });
                    self.looped(head, body);
                }
                Stmt::For {
                    player,
                    var,
                    start,
                    stop,
                    step,
                    body,
                    ..
                } => {
                    let head = self.out.len();
                    self.push(Ins::For {
                        player: *player,
                        var: *var,
                        start: *start,
                        stop: *stop,
                        step: *step,
                        end: 0,
                    });
                    self.looped(head, body);
                }
            }
        }
        fn looped(&mut self, head: usize, body: &'p [Stmt]) {
            self.loops.push(head);
            let at = self.at;
            self.block(body);
            self.at = at;
            self.loops.pop();
            let end = self.out.len();
            self.push(Ins::End { back: Some(head) });
            match &mut self.out[head] {
                Ins::While { end: e, .. } | Ins::For { end: e, .. } => *e = end,
                _ => {}
            }
        }
    }
    let mut f = F {
        out: Vec::new(),
        srcs: Vec::new(),
        at: Src::NONE,
        loops: Vec::new(),
        brk: sim_break,
        cont: sim_continue,
        els: crate::Special::get().r#else,
        ifs: Vec::new(),
    };
    f.block(stmts);
    (f.out, f.srcs)
}

/// What a thread is waiting for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Wait {
    None,
    /// `Wait(…, Abort When False)`.
    AbortWhenFalse,
    /// `Wait(…, Restart When True)`.
    RestartWhenTrue,
    /// `Wait Until(condition, timeout)`.
    Until {
        cond: ExprId,
        deadline: u32,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Thread {
    /// The rule whose conditions apply (`None` for a started subroutine).
    pub rule: Option<usize>,
    pub ev: Option<u8>,
    /// The action list it started in.
    pub root: usize,
    /// (action list, position) per call.
    pub frames: Frames,
    pub wake: u32,
    /// The tick its current `Wait` began (its start, before any).
    pub slept: u32,
    pub wait: Wait,
    pub prev_cond: bool,
    /// The values of the event that started it (test world).
    pub data: Option<super::script::EventData>,
}

/// A thread's call stack of (action list, position): the first frames live
/// in the thread itself, so starting a rule allocates nothing (a rule
/// that calls a subroutine from its body needs two; deeper calls move the
/// stack to the heap). Behaves as the `Vec` it replaces.
#[derive(Debug, Clone)]
pub(crate) enum Frames {
    Inline {
        buf: [(usize, usize); 2],
        len: usize,
    },
    Heap(Vec<(usize, usize)>),
}

/// The values an assignment evaluates after its target: up to three held
/// on the stack (the catalog's actions have no more), a `Vec` for more.
enum Rest {
    Few([Value; 3], usize),
    Many(Vec<Value>),
}

impl Rest {
    /// Collects `n` values from `items`, in order.
    fn collect(n: usize, items: impl Iterator<Item = Value>) -> Rest {
        let mut few = [Value::Null, Value::Null, Value::Null];
        if n <= few.len() {
            for (slot, v) in few.iter_mut().zip(items) {
                *slot = v;
            }
            Rest::Few(few, n)
        } else {
            Rest::Many(items.collect())
        }
    }

    fn as_slice(&self) -> &[Value] {
        match self {
            Rest::Few(a, n) => &a[..*n],
            Rest::Many(v) => v,
        }
    }
}

impl Frames {
    pub fn new(first: (usize, usize)) -> Frames {
        Frames::Inline {
            buf: [first, (0, 0)],
            len: 1,
        }
    }

    pub fn push(&mut self, f: (usize, usize)) {
        match self {
            Frames::Inline { buf, len } if *len < buf.len() => {
                buf[*len] = f;
                *len += 1;
            }
            Frames::Inline { buf, len } => {
                let mut v = Vec::with_capacity(8);
                v.extend_from_slice(&buf[..*len]);
                v.push(f);
                *self = Frames::Heap(v);
            }
            Frames::Heap(v) => v.push(f),
        }
    }

    pub fn pop(&mut self) -> Option<(usize, usize)> {
        match self {
            Frames::Inline { buf, len } => {
                *len = len.checked_sub(1)?;
                Some(buf[*len])
            }
            Frames::Heap(v) => v.pop(),
        }
    }
}

impl std::ops::Deref for Frames {
    type Target = [(usize, usize)];
    fn deref(&self) -> &Self::Target {
        match self {
            Frames::Inline { buf, len } => &buf[..*len],
            Frames::Heap(v) => v,
        }
    }
}

impl std::ops::DerefMut for Frames {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Frames::Inline { buf, len } => &mut buf[..*len],
            Frames::Heap(v) => v,
        }
    }
}

impl Thread {
    pub fn new(rule: Option<usize>, ev: Option<u8>, root: usize, tick: u32) -> Thread {
        Thread {
            rule,
            ev,
            root,
            frames: Frames::new((root, 0)),
            wake: tick,
            slept: tick,
            wait: Wait::None,
            prev_cond: true,
            data: None,
        }
    }

    pub fn restart(&mut self, tick: u32) {
        self.frames = Frames::new((self.root, 0));
        self.wake = tick;
        self.slept = tick;
        self.wait = Wait::None;
    }
}

/// How a thread's turn ended.
#[derive(PartialEq, Debug)]
pub(crate) enum Turn {
    Waiting,
    Done,
    /// Only with an observer: the action about to run, for it to see.
    Observe,
}

/// The game documents a limit of 1,024 nested calls (patch notes of
/// 2020-02-25, which introduced subroutines) and ran 1,001 (check C6,
/// 2026-12-01). The simulator stops runaway recursion only here, above
/// the game's limit: a depth from 1,025 to 10,000 runs in the simulator
/// but not, by the patch notes, in the game.
pub(crate) const MAX_CALL_DEPTH: usize = 10_000;

impl<'p, const OBS: bool> Sim<'p, OBS>
where
    Self: super::debug::Hooks,
{
    /// Runs a thread until it waits or finishes.
    ///
    /// With an observer (`OBS`), the loop hands back each action before
    /// running it ([`Turn::Observe`]) and the observer is called from
    /// outside the loop.
    #[inline]
    pub(crate) fn run(&mut self, t: &mut Thread) -> Turn {
        if self.observed_run() {
            return self.run_observed(t);
        }
        self.run_actions(t)
    }

    #[cold]
    #[inline(never)]
    fn run_observed(&mut self, t: &mut Thread) -> Turn {
        // A run inside a run (an event handled at once) keeps the outer
        // one's state.
        let saved = (self.observing, std::mem::take(&mut self.observed));
        self.observing = true;
        let turn = loop {
            match self.run_actions(t) {
                Turn::Observe => {
                    let (code, pc) = self.entry;
                    if self.observe_action(t, code, pc) {
                        break Turn::Done;
                    }
                    // Run that action, then hand back the next one.
                    self.observed = true;
                }
                turn => break turn,
            }
        };
        (self.observing, self.observed) = saved;
        self.parked_after_run(t, &turn);
        turn
    }

    /// Tells the observer where a thread stopped (out of the way of runs
    /// that have no observer).
    #[cold]
    #[inline(never)]
    fn parked_after_run(&mut self, t: &Thread, turn: &Turn) {
        let how = match turn {
            Turn::Waiting => super::debug::Parked::Waiting,
            Turn::Done | Turn::Observe => super::debug::Parked::Finished,
        };
        self.park(t, how);
    }

    #[inline(never)]
    fn run_actions(&mut self, t: &mut Thread) -> Turn {
        t.wait = Wait::None;
        loop {
            if self.stop.is_some() {
                return Turn::Done;
            }
            let Some(&(code, pc)) = t.frames.last() else {
                return Turn::Done;
            };
            let Some(&ins) = self.code[code].get(pc) else {
                t.frames.pop();
                continue;
            };
            // A disabled action is passed over: it takes a place a `Skip`
            // counts, but no work.
            if matches!(ins, Ins::Disabled) {
                if let Some(f) = t.frames.last_mut() {
                    f.1 = pc + 1;
                }
                continue;
            }
            // Work in a subroutine counts towards the rule that runs it.
            self.current = t.rule.unwrap_or(self.code_rule[t.frames[0].0]);
            self.entry = (code, pc);
            if OBS && self.observing && !std::mem::take(&mut self.observed) {
                return Turn::Observe;
            }
            if !self.count_action() {
                return Turn::Done;
            }
            if let Some(p) = &mut self.profile {
                p[code][pc] += 1;
            }
            let next = self.step(t, ins, code, pc);
            match next {
                Next::Go(to) => {
                    if let Some(f) = t.frames.last_mut() {
                        f.1 = to;
                    }
                }
                Next::Call(sub) => {
                    if let Some(f) = t.frames.last_mut() {
                        f.1 = pc + 1;
                    }
                    if t.frames.len() >= MAX_CALL_DEPTH {
                        self.clip_at(super::clip::Cap::CallDepth);
                        return Turn::Done;
                    }
                    t.frames.push((sub, 0));
                }
                Next::Wait(ticks, w) => {
                    if let Some(f) = t.frames.last_mut() {
                        f.1 = pc + 1;
                    }
                    t.wake = self.tick + ticks;
                    t.slept = self.tick;
                    t.wait = w;
                    return Turn::Waiting;
                }
                Next::Restart => {
                    // `Loop`: the current action list from the top.
                    if let Some(f) = t.frames.last_mut() {
                        f.1 = 0;
                    }
                }
                // `Abort` ends the current action list: in a called
                // subroutine it returns to the caller (check Q3, in game).
                Next::Abort => {
                    t.frames.pop();
                }
            }
        }
    }

    /// Calls the observer before an action; true if it ended the run.
    fn observe_action(&mut self, t: &Thread, code: usize, pc: usize) -> bool {
        super::debug::Hooks::action(self, t, code, pc)
    }

    /// Tells the observer a thread stopped running.
    pub(crate) fn park(&mut self, t: &Thread, how: super::debug::Parked) {
        if let Some(o) = self.observer.as_deref_mut() {
            o.parked(&super::debug::ThreadView::of(t), how);
        }
    }

    fn cond_true(&mut self, rule: Option<usize>, ev: Option<u8>) -> bool {
        rule.is_none_or(|r| self.conditions(r, ev))
    }

    fn step(&mut self, t: &mut Thread, ins: Ins<'p>, code: usize, pc: usize) -> Next {
        let ev = t.ev;
        match ins {
            Ins::If { cond, next } => {
                if self.eval_true(cond, ev) {
                    Next::Go(pc + 1)
                } else {
                    Next::Go(self.branch(code, next, ev))
                }
            }
            // Reached from the branch above: skip to `End`.
            Ins::ElseIf { end, .. } | Ins::Else { end } => Next::Go(end + 1),
            Ins::End { back: None } => Next::Go(pc + 1),
            Ins::End { back: Some(head) } => match self.code[code][head] {
                Ins::For {
                    player,
                    var,
                    stop,
                    step,
                    end,
                    ..
                } => {
                    let pl = player.map(|p| self.eval(p, ev));
                    let v = self.for_var(pl.as_ref(), var);
                    let s = self.eval(step, ev).to_num();
                    if matches!(v, Value::Bool(_) | Value::Null) {
                        self.rely(super::fidelity::BOOL_ARGUMENT_OTHER.dep());
                    }
                    self.set_for_var(pl.as_ref(), var, Value::num(v.to_num() + s));
                    Next::Go(self.for_test(head, pl.as_ref(), var, stop, step, end, ev))
                }
                _ => Next::Go(head),
            },
            Ins::While { cond, end } => {
                if self.eval_true(cond, ev) {
                    Next::Go(pc + 1)
                } else {
                    Next::Go(end + 1)
                }
            }
            Ins::For {
                player,
                var,
                start,
                stop,
                step,
                end,
            } => {
                let pl = player.map(|p| self.eval(p, ev));
                let v = self.eval(start, ev);
                self.set_for_var(pl.as_ref(), var, v);
                Next::Go(self.for_test(pc, pl.as_ref(), var, stop, step, end, ev))
            }
            Ins::Break(Some(head)) => Next::Go(self.loop_end(code, head) + 1),
            Ins::Continue(Some(head)) => match self.code[code][head] {
                Ins::For { end, .. } => Next::Go(end),
                _ => Next::Go(head),
            },
            Ins::Break(None) | Ins::Continue(None) | Ins::Disabled => Next::Go(pc + 1),
            Ins::Act { id, args } => self.action(t, id, args, pc),
        }
    }

    /// From a false `If`/`Else If`: the first branch that runs, or `End`.
    fn branch(&mut self, code: usize, mut at: usize, ev: Option<u8>) -> usize {
        loop {
            match self.code[code][at] {
                Ins::ElseIf { cond, next, .. } => {
                    if self.eval_true(cond, ev) {
                        return at + 1;
                    }
                    at = next;
                }
                _ => return at + 1,
            }
        }
    }

    fn loop_end(&self, code: usize, head: usize) -> usize {
        match self.code[code][head] {
            Ins::While { end, .. } | Ins::For { end, .. } => end,
            _ => head,
        }
    }

    fn for_var(&mut self, player: Option<&Value>, var: VarIdx) -> Value {
        match player {
            // The writes to a group's variable do nothing here, so its
            // read is not the first player's.
            Some(Value::Array(_)) => {
                self.rely(super::fidelity::GROUP_FOR.dep());
                Value::ZERO
            }
            Some(p) => self.read_player_var(p, var.0),
            None => self.read_global(var.0),
        }
    }

    fn set_for_var(&mut self, player: Option<&Value>, var: VarIdx, v: Value) {
        match player {
            Some(p) => self.set_player_var(p, var.0, v),
            None => self.set_global(var.0, v),
        }
    }

    /// Records what a `For` rests on whose control variable, stop or step is
    /// a Bool or Null when it is tested: a `True` step of the global form, the
    /// other two numbers, was read (E01 L1, `num.bool-argument`); any other
    /// is assumed.
    fn rely_for_values(&mut self, bounds: [&Value; 2], step: &Value, player: bool) {
        let short = |v: &Value| matches!(v, Value::Bool(_) | Value::Null);
        let bounds = bounds.into_iter().any(short);
        if !(bounds || short(step)) {
            return;
        }
        let read = matches!(step, Value::Bool(true)) && !(player || bounds);
        self.rely(if read {
            super::fidelity::BOOL_ARGUMENT.dep()
        } else {
            super::fidelity::BOOL_ARGUMENT_OTHER.dep()
        });
    }

    /// The loop test of `For`; the stop and step are evaluated each time.
    #[allow(clippy::too_many_arguments)]
    fn for_test(
        &mut self,
        head: usize,
        player: Option<&Value>,
        var: VarIdx,
        stop: ExprId,
        step: ExprId,
        end: usize,
        ev: Option<u8>,
    ) -> usize {
        // On a player who left it runs no turn, whatever the variable reads
        // (p9-left-writes.ow, 2026-12-13: an observation, `var.leaver-for`).
        let leaver = matches!(player, Some(Value::Player(p)) if self.is_leaver(*p));
        let v = self.for_var(player, var);
        let (stop_at, step_at) = (stop, step);
        let stop = self.eval(stop, ev);
        let step = self.eval(step, ev);
        self.rely_for_values([&v, &stop], &step, player.is_some());
        let (v, stop, step) = (v.to_num(), stop.to_num(), step.to_num());
        // A step of 0 counts up: `For(i, 0, 3, 0)` runs for ever (check F1,
        // 2026-12-01), as W0107 warns.
        if leaver {
            self.rely_leaver_for(player);
            return end + 1;
        }
        if !self.constant(stop_at) {
            self.rely(super::fidelity::FOR_REEVALUATES.dep());
        }
        if !self.constant(step_at) {
            self.rely(super::fidelity::FOR_STEP.dep());
        }
        if v != stop && super::fidelity::near_equal(v, stop) {
            self.rely(super::fidelity::FOR_BAND.dep());
        }
        let go = if step >= 0.0 { v < stop } else { v > stop };
        if go { head + 1 } else { end + 1 }
    }

    fn action(&mut self, t: &mut Thread, id: ActionId, args: &'p [ExprId], pc: usize) -> Next {
        self.count_action_class(id);
        let a = self.acts;
        let ev = t.ev;
        let arg = |s: &mut Self, i: usize| match args.get(i) {
            Some(&e) => s.eval(e, ev),
            None => Value::Null,
        };
        let arg_true = |s: &mut Self, i: usize| args.get(i).is_some_and(|&e| s.eval_true(e, ev));
        if id == a.wait {
            let secs = arg(self, 0).to_num();
            let w = match arg(self, 1) {
                Value::Enum(_, 1) => Wait::AbortWhenFalse,
                Value::Enum(_, 2) => Wait::RestartWhenTrue,
                _ => Wait::None,
            };
            t.prev_cond = true;
            return Next::Wait(wait_ticks(secs), w);
        }
        if id == a.wait_until {
            let secs = arg(self, 1).to_num();
            let cond = args.first().copied();
            if let Some(cond) = cond
                && !self.eval_true(cond, ev)
            {
                if !self.waits_for_joins(cond) {
                    self.rely(super::fidelity::WAIT_UNTIL.dep());
                }
                let deadline = self.tick + wait_ticks(secs);
                return Next::Wait(1, Wait::Until { cond, deadline });
            }
            return Next::Go(pc + 1);
        }
        if id == a.abort {
            return Next::Abort;
        }
        if id == a.abort_if {
            return if arg_true(self, 0) {
                Next::Abort
            } else {
                Next::Go(pc + 1)
            };
        }
        if id == a.abort_if_false || id == a.abort_if_true {
            let c = self.cond_true(t.rule, ev);
            return if c == (id == a.abort_if_true) {
                Next::Abort
            } else {
                Next::Go(pc + 1)
            };
        }
        if id == a.r#loop {
            return Next::Restart;
        }
        if id == a.loop_if {
            return if arg_true(self, 0) {
                Next::Restart
            } else {
                Next::Go(pc + 1)
            };
        }
        if id == a.loop_if_false || id == a.loop_if_true {
            let c = self.cond_true(t.rule, ev);
            return if c == (id == a.loop_if_true) {
                Next::Restart
            } else {
                Next::Go(pc + 1)
            };
        }
        if id == a.skip || id == a.skip_if {
            let (go, n) = if id == a.skip {
                (true, arg(self, 0).to_num())
            } else {
                (arg_true(self, 0), arg(self, 1).to_num())
            };
            if go && (n < 0.0 || n.fract() != 0.0) {
                self.rely(super::fidelity::SKIP_COUNT.dep());
            }
            let n = if go { n.max(0.0) as usize } else { 0 };
            // A skip past the end ends the rule; a huge count must not wrap.
            return Next::Go(pc.saturating_add(1).saturating_add(n));
        }
        if id == a.call_subroutine || id == a.start_rule {
            let sub = match args.first().map(|&e| self.prog.expr(e)) {
                Some(Expr::SubRef(s)) => self.subs.get(usize::from(s.0)).copied().flatten(),
                _ => None,
            };
            let Some(sub) = sub else {
                return Next::Go(pc + 1);
            };
            if id == a.call_subroutine {
                return Next::Call(sub);
            }
            let restart = !matches!(arg(self, 1), Value::Enum(_, 1));
            self.start_requests.push((sub, ev, restart));
            return Next::Go(pc + 1);
        }
        if self.assign(id, args, ev) {
            return Next::Go(pc + 1);
        }
        if inspector_switch(id) {
            return Next::Go(pc + 1);
        }
        self.chase_action(id, args, ev);
        // Everything else acts on the game world: apply what the world
        // model knows of it, and record it.
        // A creation the `shown_*` queries can read records the values of
        // its `Evaluate Once`s as it evaluates them (`shown.rs`).
        let records = self.shown.is_some() && super::shown::shows(id);
        if records {
            self.once_seen = Some(Vec::new());
        }
        let mut vals: Vec<Value> = (0..args.len()).map(|i| arg(self, i)).collect();
        let seen = if records {
            self.once_seen.take().unwrap_or_default()
        } else {
            Vec::new()
        };
        let f = self.cat.action(id);
        self.number_slots(f.ident, &f.params, &mut vals);
        let at = self.here();
        self.live.maker = ev;
        let made = self.world_effects(id, &vals, at);
        self.live.maker = None;
        if let Some(k) = made
            && self.shown.is_some()
        {
            self.keep_shown(id, k, args, &vals, seen, ev);
        }
        if made.is_none() && self.live.last_refused() == Some(super::entities::Counts::Entity) {
            self.rely(super::fidelity::ENTITY_CAP.dep());
        }
        if super::recurring::ongoing(id, &vals) {
            self.rely(super::fidelity::ONGOING_REEVAL.dep());
        }
        if self.effects_made >= super::MAX_EFFECTS as u64 {
            self.clip_at(super::clip::Cap::Effects);
            return Next::Abort;
        }
        let seen = super::reeval::creation(id).and_then(|c| {
            let option = vals.get(c.param)?;
            super::reeval::seen(self.prog, id, args, option)
        });
        if let (Some(k), Some((_, bits))) = (made, seen) {
            self.track_entity(id, k, args, bits, ev, at);
        }
        let effect = Effect {
            tick: self.tick,
            action: id,
            args: vals,
            at,
            seen,
        };
        if super::churn::repeats(self.last_effect(), &effect) {
            return Next::Go(pc + 1);
        }
        self.record_effect(effect);
        Next::Go(pc + 1)
    }

    /// What an action does to the world, the held state (`held.rs`) and
    /// the entities, given its arguments' values: every action that acts
    /// on the game takes this path. Returns the kind of entity it made.
    #[inline(always)]
    pub(crate) fn world_effects(&mut self, id: ActionId, vals: &[Value], at: Src) -> Option<usize> {
        self.apply_to_world(id, vals);
        if super::proposed::state_action(id) {
            let n = super::proposed::targets(vals.first());
            self.count_proposed(|u| u.state_issue += n);
        }
        if id == self.acts.set_match_time {
            let set = vals.first().map_or(0.0, Value::to_num);
            if set < 0.0 {
                self.rely(super::fidelity::MATCH_TIME_NEGATIVE.dep());
            }
            self.match_clock = Some((self.tick, set.max(0.0)));
        }
        let bot_action = self.script.bots && super::fidelity::is_bot_action(id);
        // Held oracle values the action sets or draws again (`held.rs`);
        // a change the simulator does not follow is recorded as ignored.
        let cx = super::held::Ctx {
            tick: self.tick,
            players: &self.world,
            hero_enum: self.sp.hero_enum,
        };
        let unfollowed = self.held.action(id, vals, &cx);
        if !bot_action && (unfollowed || super::fidelity::ignores(id, self.script.on)) {
            self.rely(super::fidelity::Dep::Ignored(id));
        }
        if self.script.on || bot_action {
            self.script_action(id, vals);
        }
        self.live.apply(id, vals, at)
    }

    /// Starts or stops a chase (the action is also recorded as an effect).
    fn chase_action(&mut self, id: ActionId, args: &'p [ExprId], ev: Option<u8>) {
        let a = self.acts;
        let (player, kind) = match (
            a.chase_g.iter().position(|&x| x == id),
            a.chase_p.iter().position(|&x| x == id),
        ) {
            (Some(k), _) => (false, k),
            (_, Some(k)) => (true, k),
            _ => return,
        };
        let at = usize::from(player);
        let Some(Expr::VarRef(_, var)) = args.get(at).map(|&e| self.prog.expr(e)) else {
            return;
        };
        let var = var.0;
        let who = player.then(|| self.eval(args[0], ev));
        if kind == 2 {
            return self.stop_chase(who.as_ref(), var);
        }
        let (Some(&dest), Some(&speed)) = (args.get(at + 1), args.get(at + 2)) else {
            return;
        };
        // Reevaluation variant 0 re-evaluates; 1 is `None`.
        let reevaluate = !matches!(
            args.get(at + 3).map(|&e| self.eval(e, ev)),
            Some(Value::Enum(_, 1))
        );
        let targets: Vec<Option<Value>> = match who {
            None => vec![None],
            Some(Value::Array(ps)) => ps.iter().cloned().map(Some).collect(),
            Some(p) => vec![Some(p)],
        };
        for t in targets {
            let c = super::chase::Chase::new(t, var, dest, speed, kind == 1, reevaluate, ev);
            self.start_chase(c);
        }
    }

    /// Set and Modify Variable actions; returns false for other actions.
    fn assign(&mut self, id: ActionId, args: &'p [ExprId], ev: Option<u8>) -> bool {
        let a = self.acts;
        let player = id == a.set_pv || id == a.set_pv_at || id == a.mod_pv || id == a.mod_pv_at;
        let global = id == a.set_gv || id == a.set_gv_at || id == a.mod_gv || id == a.mod_gv_at;
        if !player && !global {
            return false;
        }
        let at = usize::from(player);
        let Some(Expr::VarRef(_, var)) = args.get(at).map(|&e| self.prog.expr(e)) else {
            return true;
        };
        let var = var.0;
        let indexed =
            id == a.set_gv_at || id == a.set_pv_at || id == a.mod_gv_at || id == a.mod_pv_at;
        let modify = id == a.mod_gv || id == a.mod_pv || id == a.mod_gv_at || id == a.mod_pv_at;
        // The values after the target, evaluated in order.
        let n_rest = args.len().saturating_sub(at + 1);
        let values = &args[at + 1..];
        let mut rest = Rest::collect(n_rest, values.iter().map(|&e| self.eval(e, ev)));
        // The players it applies to (one, or each of an array), in order.
        let (single, group) = if player {
            match self.eval(args[0], ev) {
                Value::Array(ps) => (Value::Null, Some(ps)),
                p => (p, None),
            }
        } else {
            (Value::Null, None)
        };
        let get = |rest: &[Value], i: usize| rest.get(i).cloned().unwrap_or(Value::Null);
        let count = group.as_ref().map_or(1, |g| g.len());
        let mut again = false;
        if group.is_some() && count > 1 {
            let reads = Reads::of(self.prog, super::eval::ops(), args[0], var, values, indexed);
            for rule in reads.rests_on(modify) {
                self.rely(rule.dep());
            }
            again = !modify && reads.again();
        }
        for k in 0..count {
            if again && k > 0 {
                rest = Rest::collect(n_rest, values.iter().map(|&e| self.eval(e, ev)));
            }
            let rest = rest.as_slice();
            let target = match &group {
                Some(g) => g[k].clone(),
                None => single.clone(),
            };
            let old = if player {
                self.read_player_var(&target, var)
            } else {
                self.read_global(var)
            };
            let new = match (indexed, modify) {
                (false, false) => get(rest, 0),
                (false, true) => self.modify(&old, &get(rest, 0), &get(rest, 1)),
                (true, m) => {
                    let raw = get(rest, 0).to_num();
                    if raw.fract() != 0.0 {
                        self.rely(super::fidelity::ARRAY_FRACTIONAL_WRITE.dep());
                    }
                    let mut i = super::eval::fractional_index(raw);
                    if raw == -1.0 {
                        // Element 0 is written (arrays.ow Q8a, 2026-12-13).
                        self.rely(if m {
                            super::fidelity::ARRAY_NEGATIVE_MODIFY.dep()
                        } else {
                            super::fidelity::ARRAY_NEGATIVE_WRITE.dep()
                        });
                        i = 0.0;
                    } else if i < 0.0 {
                        self.rely(super::fidelity::ARRAY_NEGATIVE_WRITE_OTHER.dep());
                        continue;
                    }
                    let i = i as usize;
                    if i >= super::MAX_ARRAY_LEN {
                        self.rely(super::fidelity::ARRAY_WRITE_CAP.dep());
                        self.clip_at(super::clip::Cap::ArrayLen);
                        return true;
                    }
                    if !matches!(old, Value::Array(_)) {
                        self.rely(super::fidelity::ARRAY_INDEX_NON_ARRAY.dep());
                    }
                    let mut items = old.items().as_ref().clone();
                    let elem = items.get(i).cloned().unwrap_or(Value::ZERO);
                    let v = if m {
                        if i >= items.len()
                            && matches!(old, Value::Array(_))
                            && matches!(get(rest, 1), Value::Enum(_, APPEND))
                        {
                            self.rely(super::fidelity::ARRAY_APPEND_PAST_END.dep());
                        }
                        self.modify(&elem, &get(rest, 1), &get(rest, 2))
                    } else {
                        get(rest, 1)
                    };
                    if items.len() < i {
                        self.rely(super::fidelity::ARRAY_SET_PAST_END.dep());
                    }
                    if items.len() <= i {
                        items.resize(i + 1, Value::ZERO);
                    }
                    items[i] = v;
                    Value::array(items)
                }
            };
            if player {
                self.set_player_var(&target, var, new);
            } else {
                self.set_global(var, new);
            }
        }
        true
    }

    fn modify(&mut self, old: &Value, op: &Value, v: &Value) -> Value {
        let Value::Enum(_, op) = op else {
            return old.clone();
        };
        let ar = [
            Arith::Add,
            Arith::Sub,
            Arith::Mul,
            Arith::Div,
            Arith::Mod,
            Arith::Pow,
            Arith::Min,
            Arith::Max,
        ];
        match *op as usize {
            k @ 0..=7 => self.arith(ar[k], old, v),
            k if k == APPEND as usize => {
                let n = old.items().len() as u64;
                self.count_proposed(|u| u.array_length += n);
                append(old, v)
            }
            9 => {
                self.count_class(super::work::Class::ArrayElement, old.items().len() as u64);
                let (out, banded) = remove(old, v);
                if banded {
                    self.rely(super::fidelity::EQ_TOLERANCE.dep());
                }
                out
            }
            10 => {
                let n = old.items().len() as u64;
                self.count_proposed(|u| u.array_length += n);
                let raw = v.to_num();
                let i = raw.floor();
                let mut items = old.items().as_ref().clone();
                if raw != i || i < 0.0 || i >= items.len() as f64 {
                    self.rely(super::fidelity::ARRAY_REMOVE_INDEX.dep());
                }
                if i >= 0.0 && (i as usize) < items.len() {
                    items.remove(i as usize);
                }
                Value::array(items)
            }
            _ => old.clone(),
        }
    }
}

pub(crate) enum Next {
    Go(usize),
    Call(usize),
    Wait(u32, Wait),
    Restart,
    Abort,
}

/// Server ticks a wait lasts: at least one (`sched.wait-length`, an
/// assumption no run records, as nearly every one would).
fn wait_ticks(secs: f64) -> u32 {
    let t = (secs / TICK - 1e-6).ceil();
    if t.is_finite() {
        t.clamp(1.0, 1e9) as u32
    } else {
        1
    }
}

/// `Enable` and `Disable Inspector Recording`: they decide what the
/// Inspector (an editor tool) records and nothing in the game, so they are
/// not effects. (`Log To Inspector` still is: a test reads its logs.)
fn inspector_switch(id: ActionId) -> bool {
    static S: std::sync::OnceLock<[Option<ActionId>; 2]> = std::sync::OnceLock::new();
    let ids = S.get_or_init(|| {
        let c = overrust_catalog::catalog();
        [
            c.action_by_ident("enable_inspector_recording"),
            c.action_by_ident("disable_inspector_recording"),
        ]
    });
    ids.contains(&Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_frames_stay_inline_and_pop_in_order() {
        let mut f = Frames::new((7, 0));
        f.push((8, 1));
        assert!(matches!(f, Frames::Inline { .. }));
        assert_eq!(&f[..], &[(7, 0), (8, 1)]);
        assert_eq!(f.last(), Some(&(8, 1)));
        assert_eq!(f.pop(), Some((8, 1)));
        assert_eq!(f.pop(), Some((7, 0)));
        assert_eq!(f.pop(), None);
        assert_eq!(f.pop(), None);
        assert!(f.is_empty() && f.last().is_none());
    }

    #[test]
    fn the_third_frame_moves_the_stack_to_the_heap_in_order() {
        let mut f = Frames::new((1, 0));
        f.push((2, 0));
        f.push((3, 0));
        assert!(matches!(f, Frames::Heap(_)));
        assert_eq!(&f[..], &[(1, 0), (2, 0), (3, 0)]);
        f.push((4, 0));
        if let Some(top) = f.last_mut() {
            top.1 = 9;
        }
        assert_eq!(f.len(), 4);
        assert_eq!(f[0], (1, 0));
        assert_eq!(f.pop(), Some((4, 9)));
        assert_eq!(f.pop(), Some((3, 0)));
        assert_eq!(f.len(), 2);
    }

    #[test]
    fn a_restart_goes_back_to_one_inline_frame() {
        let mut t = Thread::new(Some(0), None, 5, 0);
        t.frames.push((6, 3));
        t.frames.push((7, 2));
        assert!(matches!(t.frames, Frames::Heap(_)));
        t.restart(10);
        assert!(matches!(t.frames, Frames::Inline { .. }));
        assert_eq!(&t.frames[..], &[(5, 0)]);
        assert_eq!(t.wake, 10);
    }

    #[test]
    fn assignment_values_are_the_same_inline_or_in_a_vec() {
        let items = || (0..5).map(|i| Value::num(f64::from(i)));
        for n in 0..=5 {
            let r = Rest::collect(n, items().take(n));
            assert_eq!(r.as_slice().len(), n);
            let want: Vec<Value> = items().take(n).collect();
            assert_eq!(format!("{:?}", r.as_slice()), format!("{want:?}"));
            assert_eq!(matches!(r, Rest::Few(..)), n <= 3);
        }
    }
}
