//! The debugger proper: an [`Observer`] that decides where a run stops,
//! and answers questions about the paused state.
//!
//! It runs on a worker thread of its own ([`crate::session`]), because a
//! paused run has to wait in the middle of the simulator's interpreter for
//! the user. Commands arrive over a channel; events leave through a
//! callback. Values (`Rc`-based) never leave the worker thread: questions
//! are answered there, with text.
//!
//! Going back in time is replay. The simulator is deterministic, so the
//! engine restarts the run and executes silently up to an earlier action
//! (counted from the start), then stops there. Values set in the debugger
//! are recorded with the action count at which they were set and set again
//! during a replay.

use crate::expr::{self, Resolve, Seg};
use crate::map::{DebugMap, Hand, Loc};
use overrust_compiler::debuginfo::{DebugStructVar, DebugTy, DebugValue};
use overrust_workshop::Program;
use overrust_workshop::VarScope;
use overrust_workshop::sim::debug::{
    Control, EntryKind, Observer, Parked, Paused, ThreadView, VarRef, identical, observe,
};
use overrust_workshop::sim::{Config, Outcome, Stop, TICK, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

/// Where the call-depth exception breaks: the debugger's own early
/// stop, not the simulator's (which stops runaway recursion at 10,000)
/// nor the game's (1,024 by the patch notes of 2020-02-25; check C6 ran
/// 1,001).
const MAX_CALL_DEPTH: usize = 64;

/// Actions between two looks at the command channel while running.
const POLL_EVERY: u64 = 4096;

/// Identifies a thread: rule (or `None` for a started subroutine), the
/// action list it started in, and its event player.
pub type ThreadKey = (Option<usize>, usize, Option<u8>);

/// What a parameter shows that the body never reads.
const UNREAD: &str = "<never read: no call passes it>";

/// An action that wrote a variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Writer {
    origin: u32,
    /// Whose value it is: the thread, and how many calls deep. `None`: a
    /// started thread's.
    call: Option<(ThreadKey, usize)>,
}

// ------------------------------------------------------------------ API

/// What a session debugs.
pub struct Launch {
    pub map: Arc<DebugMap>,
    pub prog: Arc<Program>,
    pub cfg: Config,
    /// A test: the rule whose end ends the run.
    pub until: Option<usize>,
    pub stop_on_entry: bool,
}

/// How to go on from a stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resume {
    Continue,
    /// To the next line at this depth or out (over calls and waits).
    Next,
    /// To the next line, into calls.
    StepIn,
    /// Out of the current function.
    StepOut,
    /// To the previous line of this thread.
    StepBack,
    /// Backwards to the previous breakpoint hit (or the start).
    ReverseContinue,
    /// From the start again.
    Restart,
    /// To a number of actions executed since the start.
    Goto(u64),
}

/// A breakpoint, as the user asked for it.
#[derive(Clone, Debug, Default)]
pub struct BreakpointSpec {
    pub line: u32,
    /// Stop only when this is true ([`crate::expr`]).
    pub condition: Option<String>,
    /// `N` (the Nth hit), `>= N`, `> N`, `== N`, `% N` (every Nth).
    pub hit_condition: Option<String>,
    /// A logpoint: print this (with `{expression}`s) instead of stopping.
    pub log_message: Option<String>,
}

/// A breakpoint, as bound.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakpointOut {
    pub id: u32,
    pub verified: bool,
    /// The line it binds on: the line asked for, or the next with code.
    pub line: u32,
    pub message: Option<String>,
}

/// What an exception stop stops on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Exception {
    /// The tick would run more actions than the server allows.
    ActionLimit,
    /// A subroutine call would nest too deeply.
    CallDepth,
    /// A test's `assert` failed.
    AssertFailed,
    /// Any `Log To Inspector`.
    InspectorLog,
}

impl Exception {
    pub const ALL: [Exception; 4] = [
        Exception::ActionLimit,
        Exception::CallDepth,
        Exception::AssertFailed,
        Exception::InspectorLog,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Exception::ActionLimit => "action-limit",
            Exception::CallDepth => "call-depth",
            Exception::AssertFailed => "assert",
            Exception::InspectorLog => "log",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Exception::ActionLimit => "Server crash: too many actions in one tick",
            Exception::CallDepth => "Subroutine calls nested too deeply",
            Exception::AssertFailed => "Failed assert (tests)",
            Exception::InspectorLog => "Log To Inspector",
        }
    }

    /// On unless switched off.
    pub fn default_on(self) -> bool {
        !matches!(self, Exception::InspectorLog)
    }

    pub fn from_id(s: &str) -> Option<Exception> {
        Exception::ALL.into_iter().find(|e| e.id() == s)
    }
}

/// Why the run stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    Entry,
    Breakpoint(Vec<u32>),
    Step,
    Pause,
    /// A watched variable changed: its name, old and new value.
    Watch {
        name: String,
        old: String,
        new: String,
        /// Where it was changed (`main.ovr:12`), when that has a source.
        by: Option<String>,
    },
    Exception(Exception, String),
    Goto,
}

impl Reason {
    /// The DAP `reason`.
    pub fn dap(&self) -> &'static str {
        match self {
            Reason::Entry => "entry",
            Reason::Breakpoint(_) => "breakpoint",
            Reason::Step => "step",
            Reason::Pause => "pause",
            Reason::Watch { .. } => "data breakpoint",
            Reason::Exception(..) => "exception",
            Reason::Goto => "goto",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Stopped {
    pub reason: Reason,
    pub thread: u32,
    pub tick: u32,
    /// Actions executed since the start, before the one about to run.
    pub actions: u64,
    /// Where (the innermost source frame), if the action has a source.
    pub at: Option<SrcPos>,
    /// `main.ovr:12: Set Global Variable(score, 3)`-like.
    pub text: String,
}

/// A source position, as front ends show it.
#[derive(Clone, Debug, PartialEq)]
pub struct SrcPos {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug)]
pub struct Ended {
    pub tick: u32,
    pub actions: u64,
    /// How the run ended, if not by running out of time (or by its test
    /// ending).
    pub stop: Option<String>,
    pub effects: usize,
}

/// What a session tells its front end.
#[derive(Clone, Debug)]
pub enum Event {
    Stopped(Stopped),
    /// A logpoint's message, or a note from the debugger.
    Output(String),
    /// A thread ran for the first time, or ended.
    Thread {
        id: u32,
        started: bool,
    },
    Ended(Ended),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThreadOut {
    pub id: u32,
    pub name: String,
    /// `running`, `waiting until 3.20 s`, `finished`.
    pub state: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameOut {
    pub id: u32,
    pub name: String,
    pub at: Option<SrcPos>,
    /// The Workshop action (`Set Global Variable`), for the top frame.
    pub action: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScopeOut {
    pub name: String,
    pub reference: u32,
    /// Expensive or long: the client should not expand it unasked.
    pub expensive: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VarOut {
    pub name: String,
    pub value: String,
    pub ty: String,
    /// Children's reference, 0 for none.
    pub reference: u32,
    /// An expression that evaluates to it (for watches).
    pub evaluate: Option<String>,
    /// The variable, if it can be watched or set.
    pub var: Option<VarRef>,
    /// The element of [`Self::var`] it is, for a field of a packed struct
    /// (A5): set on its own, and not watched (a watch is on a variable).
    pub element: Option<u32>,
}

/// A question about the paused state.
#[derive(Clone, Debug)]
pub enum Query {
    Threads,
    Stack {
        thread: u32,
    },
    Scopes {
        frame: u32,
    },
    Variables {
        reference: u32,
    },
    /// In a frame (`None`: the stopped thread's top frame).
    Evaluate {
        text: String,
        frame: Option<u32>,
    },
    SetVariable {
        reference: u32,
        name: String,
        value: String,
    },
    /// What a watch on a variable would watch.
    WatchTarget {
        reference: u32,
        name: String,
    },
    /// What a watch on an expression would watch.
    WatchExpr {
        text: String,
        frame: Option<u32>,
    },
    /// The last `n` things the program did to the game.
    Effects {
        last: usize,
    },
}

#[derive(Clone, Debug)]
pub enum Reply {
    Threads(Vec<ThreadOut>),
    Stack(Vec<FrameOut>),
    Scopes(Vec<ScopeOut>),
    Variables(Vec<VarOut>),
    Value(VarOut),
    Watch(Option<(VarRef, String)>),
    Effects(Vec<String>),
    Error(String),
}

/// A command to the worker.
pub enum Cmd {
    Resume(Resume),
    /// Replaces the breakpoints of one file.
    SetBreakpoints {
        file: String,
        specs: Vec<BreakpointSpec>,
        reply: Sender<Vec<BreakpointOut>>,
    },
    SetExceptions(Vec<Exception>),
    /// Replaces the watched variables: each with the name shown.
    SetWatches(Vec<(VarRef, String)>),
    Query(Query, Sender<Reply>),
    /// Starts the run (after the breakpoints are set).
    Start,
    /// Starts the run stopped before its first action.
    StartAtEntry,
    /// Ends the session.
    Halt,
}

// --------------------------------------------------------------- engine

struct Bp {
    id: u32,
    file: u32,
    line: u32,
    spec: BreakpointSpec,
    hits: u64,
}

/// What the run is doing, between stops.
#[derive(Clone, Debug, PartialEq)]
enum Mode {
    Run,
    /// A step whose thread ended, or that began where there is no source
    /// (a rule the compiler added): the next line of any thread.
    NextLine,
    Step {
        how: Resume,
        thread: ThreadKey,
        /// The line of each visible frame when the step began, outermost
        /// first.
        lines: Vec<Option<(u32, u32)>>,
    },
    /// Replaying silently to an action count, then stopping for `why`.
    To {
        target: u64,
        why: Reason,
    },
    /// Replaying silently to `until`, to find the previous line of
    /// `thread` (`back`) or the last breakpoint hit (`!back`).
    Find {
        until: u64,
        thread: ThreadKey,
        back: bool,
        /// Line starts of the thread so far: the current one and the one
        /// before it.
        starts: (Option<u64>, Option<u64>),
        last_line: Option<(usize, Option<(u32, u32)>)>,
        hit: Option<u64>,
        /// Line starts of all threads, in the order they ran: the current
        /// one, the one before it, and the line (thread and place) last
        /// begun. Stepping back from a thread's first line goes to the
        /// line run before it, as stepping forward off a thread's end goes
        /// to the next line run.
        any: (Option<u64>, Option<u64>, Option<(ThreadKey, Here)>),
    },
}

/// Where a thread is, for telling lines apart: the depth of its logical
/// stack and the line of the top frame.
type Here = (usize, Option<(u32, u32)>);

/// The last action a thread ran, for line breakpoints and stepping.
#[derive(Clone, Copy)]
struct Prev {
    depth: usize,
    chain: u32,
    kind: Option<EntryKind>,
    /// The action (list, entry).
    at: (usize, usize),
}

impl Prev {
    /// Whether going from this action to `at`, at `depth`, is a turn of a
    /// loop: a jump back (the `End` of a loop, a `Continue`) in the same
    /// action list. The line after it may be the line before it, and is
    /// still a new line to step to.
    fn turns_to(&self, depth: usize, at: (usize, usize)) -> bool {
        self.depth == depth
            && self.kind == Some(EntryKind::Jump)
            && self.at.0 == at.0
            && at.1 <= self.at.1
    }
}

/// Where a thread is, as the engine last saw it.
#[derive(Clone)]
struct ThreadRec {
    id: u32,
    frames: Vec<(usize, usize)>,
    state: TState,
}

#[derive(Clone, Copy, PartialEq)]
enum TState {
    Running,
    Waiting { wake: u32, until: bool },
    Finished,
}

/// A frame of a thread's logical stack (simulator frames, each with its
/// inline chain), outermost first.
#[derive(Clone, Copy, Debug)]
struct LFrame {
    loc: Option<Loc>,
}

/// A node of the variables tree of one stop.
#[derive(Clone)]
enum Node {
    Locals {
        thread: ThreadKey,
        frame: usize,
    },
    Event {
        thread: ThreadKey,
    },
    Action,
    Globals {
        compiler: bool,
    },
    Players,
    PlayerVars {
        player: u8,
        compiler: bool,
    },
    Value {
        v: Value,
        ty: Option<DebugTy>,
    },
    Struct {
        fields: Vec<(String, DebugTy, DebugValue)>,
        player: Option<u8>,
        path: String,
    },
    /// An array of structs: one array variable per leaf field. Its
    /// children are the elements.
    Elements {
        fields: Vec<(String, DebugTy, DebugValue)>,
        player: Option<u8>,
        path: String,
        elem: String,
    },
    /// Element `index` of an array of structs: its fields.
    Element {
        fields: Vec<(String, DebugTy, DebugValue)>,
        player: Option<u8>,
        path: String,
        index: usize,
    },
}

/// The fields of a struct variable, as a struct binding's value: each in
/// its own Workshop variable.
fn struct_value(sv: &DebugStructVar) -> DebugValue {
    DebugValue::Struct(
        sv.fields
            .iter()
            .map(|(name, ty, k)| {
                // Packed (A5): field `k` is element `k` of one variable.
                let v = match sv.packed {
                    Some(var) => DebugValue::Element(sv.scope, var, u32::from(*k)),
                    None => DebugValue::Var(sv.scope, *k),
                };
                (name.clone(), ty.clone(), v)
            })
            .collect(),
    )
}

/// Whether Workshop variable `i` holds fields of a struct variable, and
/// whether the variable is shown there (where its first field is).
fn holds(sv: &DebugStructVar, i: u16) -> (bool, bool) {
    match sv.packed {
        Some(var) => (var == i, var == i),
        None => (
            sv.fields.iter().any(|f| f.2 == i),
            sv.fields.first().is_some_and(|f| f.2 == i),
        ),
    }
}

/// `[Zone]`: an array type, as debug info writes it.
fn is_array(ty: &DebugTy) -> bool {
    ty.name.starts_with('[')
}

/// A frame id handed out at a stop.
#[derive(Clone, Copy)]
struct FrameRef {
    thread: ThreadKey,
    /// Index into the logical stack, outermost first.
    index: usize,
}

pub struct Engine {
    launch: Arc<Launch>,
    cmds: Receiver<Cmd>,
    notify: Box<dyn FnMut(Event) + Send>,
    pause: Arc<AtomicBool>,
    bps: Vec<Bp>,
    next_bp: u32,
    /// Breakpoints on each action: `bp_at[list][entry]`, indexes into
    /// `bp_lists`.
    bp_at: Vec<Vec<u32>>,
    bp_lists: Vec<Vec<(usize, u32)>>,
    exceptions: Vec<Exception>,
    watches: Vec<(VarRef, String)>,
    /// A watched variable changed: (name, old, new), reported at the next
    /// action.
    changed: Option<(String, String, String, Option<String>)>,
    /// The action that ran last: what a watched variable was changed by.
    last_at: (usize, usize),
    /// The origins of the actions that gave each variable the value it has:
    /// the one that changed it last, and those that wrote the same since.
    writers: HashMap<VarRef, Vec<Writer>>,
    /// What the action about to run will write.
    writing: Option<(VarRef, Writer)>,
    /// It changed the variable.
    wrote_new: bool,
    /// Values set in the debugger: (action count, variable, expression).
    edits: Vec<(u64, VarRef, Option<u32>, String)>,
    mode: Mode,
    threads: HashMap<ThreadKey, ThreadRec>,
    thread_ids: HashMap<ThreadKey, u32>,
    prev: HashMap<ThreadKey, Prev>,
    /// The current stop's variables tree and frames.
    nodes: Vec<Node>,
    frames: Vec<FrameRef>,
    /// The run to start next (a replay), when the current one is halted.
    rerun: Option<Mode>,
    /// The session is over.
    done: bool,
    log_action: Option<overrust_catalog::ActionId>,
    stopped_thread: Option<ThreadKey>,
    /// Inline frames hidden at the current stop: the stop shows the
    /// caller, at its call (a breakpoint on the call's line, or a step to
    /// it), and Step In enters the call without running anything.
    hidden: usize,
    entry_pending: bool,
    last_tick: u32,
    since_poll: u64,
    /// Actions the last run made in all (stepping back from its end).
    final_actions: u64,
    /// A resume sent while running, applied at the next stop.
    pending: Option<Resume>,
}

impl Engine {
    pub fn new(
        launch: Arc<Launch>,
        cmds: Receiver<Cmd>,
        notify: Box<dyn FnMut(Event) + Send>,
        pause: Arc<AtomicBool>,
    ) -> Engine {
        let bp_at = launch
            .map
            .lists
            .iter()
            .map(|l| vec![u32::MAX; l.srcs.len()])
            .collect();
        let entry = launch.stop_on_entry;
        Engine {
            launch,
            cmds,
            notify,
            pause,
            bps: Vec::new(),
            next_bp: 1,
            bp_at,
            bp_lists: Vec::new(),
            exceptions: Exception::ALL
                .into_iter()
                .filter(|e| e.default_on())
                .collect(),
            watches: Vec::new(),
            changed: None,
            last_at: (0, 0),
            writers: HashMap::new(),
            writing: None,
            wrote_new: false,
            edits: Vec::new(),
            mode: Mode::Run,
            threads: HashMap::new(),
            thread_ids: HashMap::new(),
            prev: HashMap::new(),
            nodes: Vec::new(),
            frames: Vec::new(),
            rerun: None,
            done: false,
            log_action: overrust_catalog::catalog().action_by_ident("log_to_inspector"),
            stopped_thread: None,
            hidden: 0,
            entry_pending: entry,
            last_tick: 0,
            since_poll: 0,
            final_actions: 0,
            pending: None,
        }
    }

    /// Runs the session: the program, then each replay asked for, until
    /// the run ends or the session is halted.
    pub fn run(mut self) {
        // Breakpoints, exceptions and watches until the run starts.
        loop {
            match self.cmds.recv() {
                Ok(Cmd::Start) => break,
                Ok(Cmd::StartAtEntry) => {
                    self.entry_pending = true;
                    break;
                }
                Ok(Cmd::Halt) | Err(_) => return,
                Ok(Cmd::Query(_, reply)) => {
                    let _ = reply.send(Reply::Error("the program has not started".into()));
                }
                Ok(c) => self.setting(c),
            }
        }
        loop {
            if self.done {
                return;
            }
            // A pause asked for before a restart does not carry over.
            self.pause.store(false, Ordering::Relaxed);
            self.threads.clear();
            self.writers.clear();
            self.writing = None;
            self.prev.clear();
            self.changed = None;
            // A replay counts breakpoint hits again from the start, so hit
            // conditions mean the same in it as in the first run.
            for b in &mut self.bps {
                b.hits = 0;
            }
            self.hidden = 0;
            self.stopped_thread = None;
            let launch = Arc::clone(&self.launch);
            let (out, ended) = observe(&launch.prog, &launch.cfg, launch.until, &mut self);
            if self.done {
                return;
            }
            if let Some(mode) = self.rerun.take() {
                self.mode = mode;
                continue;
            }
            if let Mode::Find { thread, back, .. } = &self.mode {
                // The run ended before the replay got where it was going:
                // go to what was found, or the start.
                let to = self.found_target(*back);
                let _ = thread;
                self.mode = Mode::To {
                    target: to,
                    why: Reason::Step,
                };
                continue;
            }
            self.ended(&out, ended);
            // After the end, answer questions until halted or restarted.
            if !self.after_end() {
                return;
            }
        }
    }

    fn found_target(&self, back: bool) -> u64 {
        match &self.mode {
            Mode::Find { starts, any, .. } if back => starts.1.or(starts.0).or(any.1).unwrap_or(0),
            Mode::Find { hit, .. } => hit.unwrap_or(0),
            _ => 0,
        }
    }

    fn ended(&mut self, out: &Outcome, ended: Option<u32>) {
        let stop = out.stop.and_then(|s| match s {
            Stop::Halted { .. } => None,
            Stop::ActionLimit { tick } => Some(format!(
                "the server would crash at {:.2} s: too many actions in one tick",
                f64::from(tick) * TICK
            )),
            Stop::WorkLimit { tick } => Some(format!(
                "the server would crash at {:.2} s: too much work in one tick",
                f64::from(tick) * TICK
            )),
            Stop::CallDepth { tick } => Some(format!(
                "subroutine calls nested too deeply at {:.2} s",
                f64::from(tick) * TICK
            )),
            Stop::ResourceLimit { tick } => Some(format!(
                "the simulator's memory bound was reached at {:.2} s",
                f64::from(tick) * TICK
            )),
        });
        let tick = ended.unwrap_or(match out.stop {
            Some(s) => s.tick(),
            None => self.launch.cfg.ticks.saturating_sub(1),
        });
        for (key, t) in &self.threads {
            if t.state != TState::Finished
                && let Some(&id) = self.thread_ids.get(key)
            {
                let _ = id;
            }
        }
        self.final_actions = out.cost.actions;
        (self.notify)(Event::Ended(Ended {
            tick,
            actions: out.cost.actions,
            stop,
            effects: out.effects.len(),
        }));
    }

    /// Waits for commands after the run ended: true to run again.
    fn after_end(&mut self) -> bool {
        while let Ok(c) = self.cmds.recv() {
            match c {
                Cmd::Resume(Resume::Restart) => {
                    self.edits.clear();
                    self.mode = Mode::Run;
                    self.entry_pending = true;
                    return true;
                }
                Cmd::Resume(Resume::StepBack | Resume::ReverseContinue) => {
                    // Back from the end: to the last action.
                    self.mode = Mode::To {
                        target: self.final_actions.saturating_sub(1),
                        why: Reason::Step,
                    };
                    return true;
                }
                Cmd::Resume(Resume::Goto(n)) => {
                    self.mode = Mode::To {
                        target: n,
                        why: Reason::Goto,
                    };
                    return true;
                }
                Cmd::Resume(_) => {}
                Cmd::Halt => return false,
                Cmd::Query(_, reply) => {
                    let _ = reply.send(Reply::Error("the run has ended".into()));
                }
                other => self.setting(other),
            }
        }
        false
    }

    /// Takes commands that need no stop (breakpoints, exceptions,
    /// watches) without waiting.
    fn poll(&mut self) {
        loop {
            match self.cmds.try_recv() {
                Ok(Cmd::Halt) => {
                    self.done = true;
                    return;
                }
                Ok(Cmd::Query(_, reply)) => {
                    let _ = reply.send(Reply::Error("the program is running".into()));
                }
                // A resume sent while running (a restart after a pause)
                // applies at the next stop.
                Ok(Cmd::Resume(how)) => self.pending = Some(how),
                Ok(c) => self.setting(c),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.done = true;
                    return;
                }
            }
        }
    }

    fn setting(&mut self, c: Cmd) {
        match c {
            Cmd::SetBreakpoints { file, specs, reply } => {
                let out = self.set_breakpoints(&file, specs);
                let _ = reply.send(out);
            }
            Cmd::SetExceptions(e) => self.exceptions = e,
            Cmd::SetWatches(w) => self.watches = w,
            _ => {}
        }
    }

    fn set_breakpoints(&mut self, file: &str, specs: Vec<BreakpointSpec>) -> Vec<BreakpointOut> {
        let map = Arc::clone(&self.launch.map);
        let f = map.file_index(file);
        self.bps.retain(|b| Some(b.file) != f);
        let mut out = Vec::new();
        for spec in specs {
            let id = self.next_bp;
            self.next_bp += 1;
            // Lines count from 1; a line past the end has no code to move to.
            let outside = f.and_then(|f| {
                let lines = map.texts[f as usize].lines().count() as u32;
                if spec.line == 0 {
                    Some("lines count from 1".to_string())
                } else if spec.line > lines {
                    Some(format!(
                        "line {} is past the end of the file ({lines} lines)",
                        spec.line
                    ))
                } else if map.only_continue(f, spec.line) {
                    // Moving it to the next line with code would stop in
                    // the other branch, on turns the `continue` skips.
                    Some(format!(
                        "line {} is a `continue`, which compiles to no action: \
                         set it on its `if` instead",
                        spec.line
                    ))
                } else {
                    None
                }
            });
            if let Some(message) = outside {
                out.push(BreakpointOut {
                    id,
                    verified: false,
                    line: spec.line,
                    message: Some(message),
                });
                continue;
            }
            let bound = f.and_then(|f| map.bind(f, spec.line).map(|(l, _)| (f, l)));
            match bound {
                Some((file, line)) => {
                    out.push(BreakpointOut {
                        id,
                        verified: true,
                        line,
                        message: (line != spec.line).then(|| {
                            format!("no code on line {}; moved to line {line}", spec.line)
                        }),
                    });
                    self.bps.push(Bp {
                        id,
                        file,
                        line,
                        spec,
                        hits: 0,
                    });
                }
                None => out.push(BreakpointOut {
                    id,
                    verified: false,
                    line: spec.line,
                    message: Some(match f {
                        None => "this file is not part of the program".into(),
                        Some(_) => "no code on or after this line".into(),
                    }),
                }),
            }
        }
        self.index_breakpoints();
        out
    }

    fn index_breakpoints(&mut self) {
        for row in &mut self.bp_at {
            row.fill(u32::MAX);
        }
        self.bp_lists.clear();
        let map = Arc::clone(&self.launch.map);
        for (bi, b) in self.bps.iter().enumerate() {
            let Some((_, acts)) = map.bind(b.file, b.line) else {
                continue;
            };
            for &(list, entry, k) in acts {
                let slot = &mut self.bp_at[list as usize][entry as usize];
                if *slot == u32::MAX {
                    self.bp_lists.push(Vec::new());
                    *slot = self.bp_lists.len() as u32 - 1;
                }
                self.bp_lists[*slot as usize].push((bi, k));
            }
        }
    }

    fn thread_id(&mut self, key: ThreadKey) -> u32 {
        let n = self.thread_ids.len() as u32 + 1;
        *self.thread_ids.entry(key).or_insert(n)
    }

    fn key(t: &ThreadView<'_>) -> ThreadKey {
        (t.rule, t.root, t.player)
    }

    // ------------------------------------------------------ positions

    /// A thread's logical stack, outermost first. `paused`: the thread is
    /// about to run the action its last frame points at (not resuming
    /// after a wait there).
    fn logical(&self, frames: &[(usize, usize)]) -> Vec<LFrame> {
        let map = &self.launch.map;
        let mut out = Vec::new();
        for k in 0..frames.len() {
            let (list, entry) = self.entry_of(frames, k);
            let chain = map.chain(list, entry);
            if chain.is_empty() {
                out.push(LFrame { loc: None });
            }
            for loc in chain.iter().rev() {
                out.push(LFrame { loc: Some(*loc) });
            }
        }
        out
    }

    /// The stack a front end sees: hidden inline frames left out.
    fn visible(&self, key: ThreadKey, frames: &[(usize, usize)]) -> Vec<LFrame> {
        let mut s = self.logical(frames);
        if Some(key) == self.stopped_thread {
            let keep = s.len().saturating_sub(self.hidden).max(1);
            s.truncate(keep);
        }
        s
    }

    fn line_of(l: &LFrame) -> Option<(u32, u32)> {
        l.loc.map(|l| (l.file, l.line))
    }

    /// Can a step stop at this action: it has a source and is not a jump
    /// (`End`, `Break`, `Continue` belong to the statement they end).
    fn stoppable(&self, list: usize, entry: usize) -> bool {
        let map = &self.launch.map;
        !map.chain(list, entry).is_empty() && map.kind(list, entry) != Some(EntryKind::Jump)
    }

    fn src_pos(&self, l: &Loc) -> SrcPos {
        SrcPos {
            file: self.launch.map.files[l.file as usize].clone(),
            line: l.line,
            column: l.column,
        }
    }

    // ---------------------------------------------------------- stops

    /// Decides whether to stop before this action.
    fn decide(&mut self, p: &mut Paused<'_, '_>) -> Option<Reason> {
        let (list, entry) = p.at();
        let (key, depth) = {
            let t = p.thread();
            (Self::key(&t), t.frames.len())
        };
        let count = p.actions();
        let kind = self.launch.map.kind(list, entry);

        // Replays first: they stop nowhere else.
        if let Mode::Find { .. } = self.mode {
            self.find_step(p, key, count);
            return None;
        }
        if let Mode::To { target, .. } = self.mode {
            let prev = self.note_prev(key, depth, list, entry, kind);
            self.hidden = 0;
            // Counted as the run counted it; a hit at the target keeps its
            // hidden frames, so the stop shows what the run showed.
            self.breakpoint(p, list, entry, depth, prev);
            if count < target {
                return None;
            }
            let Mode::To { why, .. } = std::mem::replace(&mut self.mode, Mode::Run) else {
                unreachable!()
            };
            return Some(why);
        }
        // Where the thread was, whatever this action turns out to be: a
        // stop below is still an arrival on its line.
        let prev = self.note_prev(key, depth, list, entry, kind);
        // Breakpoints count (and logpoints log) this action even when it
        // stops for another reason first: it runs once resumed, and a
        // replay counts it the same way.
        self.hidden = 0;
        let at_bp = self.breakpoint(p, list, entry, depth, prev);
        if self.entry_pending {
            self.entry_pending = false;
            return Some(Reason::Entry);
        }
        if let Some((name, old, new, by)) = self.changed.take() {
            return Some(Reason::Watch { name, old, new, by });
        }
        if self.pause.swap(false, Ordering::Relaxed) {
            return Some(Reason::Pause);
        }
        if let Some(r) = self.exception(p, kind) {
            return Some(r);
        }
        if at_bp.is_some() {
            return at_bp;
        }
        if matches!(self.mode, Mode::NextLine) && self.stoppable(list, entry) {
            self.mode = Mode::Run;
            return Some(Reason::Step);
        }
        let looped = prev.is_some_and(|pv| pv.turns_to(depth, (list, entry)));
        if let Mode::Step { .. } = self.mode
            && let Some(h) = self.step_done(key, list, entry, p.thread().frames, looped)
        {
            self.mode = Mode::Run;
            self.hidden = h;
            return Some(Reason::Step);
        }
        None
    }

    /// Records this action as the thread's last; returns the one before.
    fn note_prev(
        &mut self,
        key: ThreadKey,
        depth: usize,
        list: usize,
        entry: usize,
        kind: Option<EntryKind>,
    ) -> Option<Prev> {
        let chain = self.launch.map.chain_id(list, entry);
        self.prev.insert(
            key,
            Prev {
                depth,
                chain,
                kind,
                at: (list, entry),
            },
        )
    }

    fn exception(&mut self, p: &mut Paused<'_, '_>, kind: Option<EntryKind>) -> Option<Reason> {
        let on = |e| self.exceptions.contains(&e);
        let (n, max) = p.tick_actions();
        if on(Exception::ActionLimit) && n + 1 > max {
            return Some(Reason::Exception(
                Exception::ActionLimit,
                format!(
                    "this action would be number {} of the tick: the server stops a mode that runs this many without waiting",
                    n + 1
                ),
            ));
        }
        // The action itself costs a unit, before its arguments' values.
        let (work, budget) = p.tick_work();
        if on(Exception::ActionLimit) && work + 1.0 > budget {
            return Some(Reason::Exception(
                Exception::ActionLimit,
                format!(
                    "this action would take the tick past {budget} units of work (provisional: an action 1, a value 0.25): the server stops a mode that does this much without waiting"
                ),
            ));
        }
        let Some(EntryKind::Action { id, call, .. }) = kind else {
            return None;
        };
        if call && on(Exception::CallDepth) && p.thread().frames.len() >= MAX_CALL_DEPTH {
            return Some(Reason::Exception(
                Exception::CallDepth,
                format!(
                    "this call would nest {} subroutines deep",
                    MAX_CALL_DEPTH + 1
                ),
            ));
        }
        if Some(id) == self.log_action
            && (on(Exception::AssertFailed) || on(Exception::InspectorLog))
        {
            let text = p
                .current()
                .args
                .first()
                .map(|(_, v)| v.to_string())
                .unwrap_or_default();
            if text.starts_with("[test] failed") && on(Exception::AssertFailed) {
                let why = text
                    .trim_start_matches("[test] failed")
                    .trim_start_matches(':');
                return Some(Reason::Exception(
                    Exception::AssertFailed,
                    format!(
                        "assert failed{}",
                        if why.is_empty() {
                            String::new()
                        } else {
                            format!(":{why}")
                        }
                    ),
                ));
            }
            if on(Exception::InspectorLog) && !text.starts_with("[test] ") {
                return Some(Reason::Exception(Exception::InspectorLog, text));
            }
        }
        None
    }

    fn breakpoint(
        &mut self,
        p: &mut Paused<'_, '_>,
        list: usize,
        entry: usize,
        depth: usize,
        prev: Option<Prev>,
    ) -> Option<Reason> {
        let slot = *self.bp_at.get(list)?.get(entry)?;
        // Control flow with no source of its own (the `Else` that skips
        // the else branch, a loop's `End`) is not the line running again.
        if slot == u32::MAX || !self.stoppable(list, entry) {
            return None;
        }
        let map = Arc::clone(&self.launch.map);
        let here = map.chain(list, entry);
        // A replay runs again what the user has seen: no output.
        let quiet = matches!(self.mode, Mode::To { .. } | Mode::Find { .. });
        let mut hit = Vec::new();
        let mut hidden: Option<usize> = None;
        for &(bi, k) in &self.bp_lists[slot as usize].clone() {
            let (bfile, bline) = (self.bps[bi].file, self.bps[bi].line);
            // Stop when the thread arrives on the line: its last action was
            // elsewhere at this depth, or it jumps back to a loop's head.
            let arrived = match prev {
                None => true,
                Some(pv) => {
                    let pc = map.chain_of(pv.chain);
                    let was = pc
                        .iter()
                        .rev()
                        .nth(k as usize)
                        .is_some_and(|l| l.file == bfile && l.line == bline);
                    pv.depth != depth || !was || pv.turns_to(depth, (list, entry))
                }
            };
            if !arrived || here.is_empty() {
                continue;
            }
            if let Some(c) = self.bps[bi].spec.condition.clone()
                && !c.trim().is_empty()
            {
                match self.eval_in(p, &c, None) {
                    Ok(v) if v.truthy() => {}
                    Ok(_) => continue,
                    // A condition that cannot be evaluated stops, so the
                    // user sees why.
                    Err(e) if !quiet => {
                        (self.notify)(Event::Output(format!("breakpoint condition `{c}`: {e}\n")));
                    }
                    Err(_) => {}
                }
            }
            self.bps[bi].hits += 1;
            if let Some(h) = self.bps[bi].spec.hit_condition.clone()
                && !hit_ok(&h, self.bps[bi].hits)
            {
                continue;
            }
            if let Some(msg) = self.bps[bi].spec.log_message.clone() {
                if !quiet {
                    let text = self.interpolate(p, &msg);
                    let at = here.first().map(|l| map.describe(l)).unwrap_or_default();
                    (self.notify)(Event::Output(format!("{at}: {text}\n")));
                }
                continue;
            }
            hit.push(self.bps[bi].id);
            let h = here.len().saturating_sub(1 + k as usize);
            hidden = Some(hidden.map_or(h, |x: usize| x.min(h)));
        }
        if let Some(h) = hidden {
            self.hidden = h;
        }
        (!hit.is_empty()).then_some(Reason::Breakpoint(hit))
    }

    /// Does the step end at this action: the frames hidden there if so.
    ///
    /// The stack is compared with the one the step began on, frame by
    /// frame from the outermost: the first frame whose line changed is
    /// where the thread now is (deeper frames are calls it began on that
    /// line, hidden until stepped into). A loop's jump back to its head
    /// counts as a change.
    fn step_done(
        &self,
        key: ThreadKey,
        list: usize,
        entry: usize,
        frames: &[(usize, usize)],
        looped: bool,
    ) -> Option<usize> {
        let Mode::Step { how, thread, lines } = &self.mode else {
            return None;
        };
        if *thread != key || !self.stoppable(list, entry) {
            return None;
        }
        let stack = self.logical(frames);
        let d = stack.len();
        let d0 = lines.len();
        let changed = (0..d.min(d0)).find(|&i| Self::line_of(&stack[i]) != lines[i]);
        let at = |i: usize| d - 1 - i;
        match how {
            Resume::Next => match changed {
                Some(i) => Some(at(i)),
                None if d < d0 => Some(0),
                None if looped && d == d0 => Some(0),
                None => None,
            },
            Resume::StepIn => match changed {
                Some(i) => Some(at(i)),
                None if d > d0 => Some(at(d0)),
                None if d < d0 || looped => Some(0),
                None => None,
            },
            Resume::StepOut => match changed {
                Some(i) if i + 1 < d0 => Some(at(i)),
                _ if d < d0 => Some(0),
                _ => None,
            },
            _ => None,
        }
    }

    /// A replay looking for the previous line or breakpoint hit.
    /// Where a thread is (its logical depth and line), for telling lines
    /// apart.
    fn here(&self, p: &Paused<'_, '_>) -> Here {
        let stack = self.logical(p.thread().frames);
        (stack.len(), stack.last().and_then(Self::line_of))
    }

    fn find_step(&mut self, p: &mut Paused<'_, '_>, key: ThreadKey, count: u64) {
        let (list, entry) = p.at();
        let Mode::Find {
            until,
            thread,
            back,
            ..
        } = self.mode.clone()
        else {
            return;
        };
        let depth = p.thread().frames.len();
        let turned = back
            && key == thread
            && self
                .prev
                .get(&key)
                .is_some_and(|pv| pv.turns_to(depth, (list, entry)));
        if back && key == thread {
            let chain = self.launch.map.chain_id(list, entry);
            let kind = self.launch.map.kind(list, entry);
            self.prev.insert(
                key,
                Prev {
                    depth,
                    chain,
                    kind,
                    at: (list, entry),
                },
            );
        }
        let here = (back && self.stoppable(list, entry)).then(|| self.here(p));
        if let Some(here) = here
            && let Mode::Find { any, .. } = &mut self.mode
            && (turned || any.2 != Some((key, here)))
        {
            *any = (Some(count), any.0, Some((key, here)));
        }
        if count >= until {
            if let Some(here) = here
                && key == thread
            {
                // The current line starts here: the line before it is the
                // last one begun.
                if let Mode::Find {
                    starts, last_line, ..
                } = &mut self.mode
                    && (turned || *last_line != Some(here))
                {
                    *starts = (None, starts.0);
                }
            }
            let target = self.found_target(back);
            self.rerun = Some(Mode::To {
                target,
                why: if back {
                    Reason::Step
                } else if target == 0 {
                    Reason::Entry
                } else {
                    Reason::Breakpoint(Vec::new())
                },
            });
            return;
        }
        if back {
            let Some(here) = here.filter(|_| key == thread) else {
                return;
            };
            if let Mode::Find {
                starts, last_line, ..
            } = &mut self.mode
                && (turned || *last_line != Some(here))
            {
                *last_line = Some(here);
                *starts = (Some(count), starts.0);
            }
        } else {
            let kind = self.launch.map.kind(list, entry);
            let prev = self.note_prev(key, depth, list, entry, kind);
            // Quiet (a replay), counting hits from the start as the run did.
            let r = self.breakpoint(p, list, entry, depth, prev);
            if r.is_some()
                && let Mode::Find { hit, .. } = &mut self.mode
            {
                *hit = Some(count);
            }
        }
    }

    // ------------------------------------------------------ stopping

    /// Stopped: tells the front end, and answers it until it resumes.
    fn stop(&mut self, p: &mut Paused<'_, '_>, reason: Reason) -> Control {
        let t = p.thread();
        let key = Self::key(&t);
        let id = self.thread_id(key);
        self.stopped_thread = Some(key);
        self.record(&t, TState::Running);
        self.nodes.clear();
        self.frames.clear();
        self.announce(p, reason, id);
        loop {
            let c = match self.pending.take() {
                Some(how) => Cmd::Resume(how),
                None => match self.cmds.recv() {
                    Ok(c) => c,
                    Err(_) => {
                        self.done = true;
                        return Control::Halt;
                    }
                },
            };
            match c {
                Cmd::Query(q, reply) => {
                    let r = self.answer(p, q);
                    let _ = reply.send(r);
                }
                Cmd::Resume(how) => match self.resume(p, key, how) {
                    Some(c) => return c,
                    None => self.announce(p, Reason::Step, id),
                },
                Cmd::Halt => {
                    self.done = true;
                    return Control::Halt;
                }
                other => self.setting(other),
            }
        }
    }

    fn announce(&mut self, p: &mut Paused<'_, '_>, reason: Reason, id: u32) {
        let map = Arc::clone(&self.launch.map);
        let key = Self::key(&p.thread());
        let top = self
            .visible(key, p.thread().frames)
            .last()
            .and_then(|f| f.loc);
        let cur = p.current();
        let args: Vec<String> = cur.args.iter().map(|(_, v)| short(v)).collect();
        let text = format!(
            "{}{}({})",
            top.map(|l| format!("{}: ", map.describe(&l)))
                .unwrap_or_default(),
            cur.name,
            args.join(", ")
        );
        let at = top.map(|l| self.src_pos(&l));
        (self.notify)(Event::Stopped(Stopped {
            reason,
            thread: id,
            tick: p.tick(),
            actions: p.actions(),
            at,
            text,
        }));
    }

    /// Goes on from a stop; `None`: stopped again without running (a step
    /// into a hidden inline frame).
    fn resume(&mut self, p: &mut Paused<'_, '_>, key: ThreadKey, how: Resume) -> Option<Control> {
        let count = p.actions();
        self.nodes.clear();
        self.frames.clear();
        if how == Resume::StepIn && self.hidden > 0 {
            self.hidden -= 1;
            return None;
        }
        let visible = self.visible(key, p.thread().frames);
        self.hidden = 0;
        match how {
            Resume::Continue => self.mode = Mode::Run,
            Resume::Next | Resume::StepIn | Resume::StepOut => {
                let lines: Vec<_> = visible.iter().map(Self::line_of).collect();
                self.mode = if lines.iter().all(Option::is_none) {
                    Mode::NextLine
                } else {
                    Mode::Step {
                        how,
                        thread: key,
                        lines,
                    }
                };
            }
            Resume::StepBack | Resume::ReverseContinue => {
                self.rerun = Some(Mode::Find {
                    until: count,
                    thread: key,
                    back: how == Resume::StepBack,
                    starts: (None, None),
                    last_line: None,
                    any: (None, None, None),
                    hit: None,
                });
                return Some(Control::Halt);
            }
            Resume::Restart => {
                self.edits.clear();
                self.entry_pending = true;
                self.rerun = Some(Mode::Run);
                return Some(Control::Halt);
            }
            Resume::Goto(n) if n > count => {
                self.mode = Mode::To {
                    target: n,
                    why: Reason::Goto,
                };
            }
            Resume::Goto(n) => {
                self.rerun = Some(Mode::To {
                    target: n,
                    why: Reason::Goto,
                });
                return Some(Control::Halt);
            }
        }
        Some(Control::Go)
    }

    fn record(&mut self, t: &ThreadView<'_>, state: TState) {
        let key = Self::key(t);
        let id = self.thread_id(key);
        let new = !self.threads.contains_key(&key)
            || self
                .threads
                .get(&key)
                .is_some_and(|r| r.state == TState::Finished);
        let rec = self.threads.entry(key).or_insert_with(|| ThreadRec {
            id,
            frames: Vec::new(),
            state,
        });
        rec.frames.clear();
        rec.frames.extend_from_slice(t.frames);
        rec.state = state;
        let quiet = matches!(self.mode, Mode::To { .. } | Mode::Find { .. });
        if new && state != TState::Finished && !quiet {
            (self.notify)(Event::Thread { id, started: true });
        }
        if state == TState::Finished && !quiet {
            (self.notify)(Event::Thread { id, started: false });
        }
    }

    // ----------------------------------------------------- questions

    fn answer(&mut self, p: &mut Paused<'_, '_>, q: Query) -> Reply {
        match q {
            Query::Threads => Reply::Threads(self.thread_list(p)),
            Query::Stack { thread } => self.stack(p, thread),
            Query::Scopes { frame } => self.scopes(frame),
            Query::Variables { reference } => self.variables(p, reference),
            Query::Evaluate { text, frame } => match self.eval_in(p, &text, frame) {
                Ok(v) => {
                    let ty = self.static_type(p, &text, frame);
                    Reply::Value(self.var_out(p, text.clone(), &v, ty.as_ref(), Some(text)))
                }
                Err(e) => Reply::Error(e),
            },
            Query::SetVariable {
                reference,
                name,
                value,
            } => self.set_variable(p, reference, &name, &value),
            Query::WatchTarget { reference, name } => {
                let vars = match self.variables(p, reference) {
                    Reply::Variables(v) => v,
                    _ => Vec::new(),
                };
                Reply::Watch(
                    vars.into_iter()
                        .find(|v| v.name == name)
                        .filter(|v| v.element.is_none())
                        .and_then(|v| v.var.map(|r| (r, v.evaluate.unwrap_or(v.name)))),
                )
            }
            Query::WatchExpr { text, frame } => Reply::Watch(
                expr::path_of(&text)
                    .and_then(|path| self.var_of(p, &path, frame))
                    .map(|v| (v, text)),
            ),
            Query::Effects { last } => {
                let all = p.effects();
                let from = all.len().saturating_sub(last);
                Reply::Effects(
                    all[from..]
                        .iter()
                        .map(|e| format!("{:.2} s  {}", f64::from(e.tick) * TICK, e.describe()))
                        .collect(),
                )
            }
        }
    }

    fn thread_list(&mut self, p: &Paused<'_, '_>) -> Vec<ThreadOut> {
        let tick = p.tick();
        let mut v: Vec<(u32, ThreadKey, TState)> = self
            .threads
            .iter()
            .filter(|(_, r)| r.state != TState::Finished)
            .map(|(k, r)| (r.id, *k, r.state))
            .collect();
        v.sort_by_key(|x| x.0);
        v.into_iter()
            .map(|(id, key, st)| ThreadOut {
                id,
                name: self.thread_name(key),
                state: match st {
                    TState::Running if Some(key) == self.stopped_thread => "paused".into(),
                    TState::Running => "ready".into(),
                    TState::Waiting { wake, until } => {
                        let at = f64::from(wake.max(tick)) * TICK;
                        if until {
                            "waiting for a condition".into()
                        } else {
                            format!("waiting until {at:.2} s")
                        }
                    }
                    TState::Finished => "finished".into(),
                },
            })
            .collect()
    }

    fn thread_name(&self, key: ThreadKey) -> String {
        let map = &self.launch.map;
        let (rule, root, player) = key;
        let base = match rule {
            Some(r) => format!("rule \"{}\"", map.rules.get(r).map_or("", String::as_str)),
            None => {
                let r = map.lists.get(root).map_or(0, |l| l.rule);
                format!(
                    "started \"{}\"",
                    map.rules.get(r).map_or("", String::as_str)
                )
            }
        };
        match player.and_then(|k| self.launch.cfg.players.get(usize::from(k))) {
            Some(pl) => format!(
                "{base} for player {} (Team {}, slot {})",
                player.unwrap_or(0),
                pl.team,
                pl.slot
            ),
            None => base,
        }
    }

    fn frames_of(&self, p: &Paused<'_, '_>, key: ThreadKey) -> Option<Vec<(usize, usize)>> {
        // The thread about to run an action: its frames now (a stop's, or
        // a breakpoint condition's before the stop).
        if key == Self::key(&p.thread()) {
            return Some(p.thread().frames.to_vec());
        }
        self.threads.get(&key).map(|r| r.frames.clone())
    }

    fn key_of_id(&self, id: u32) -> Option<ThreadKey> {
        self.thread_ids
            .iter()
            .find(|(_, v)| **v == id)
            .map(|(k, _)| *k)
    }

    fn stack(&mut self, p: &mut Paused<'_, '_>, thread: u32) -> Reply {
        let Some(key) = self.key_of_id(thread) else {
            return Reply::Error(format!("no thread {thread}"));
        };
        let Some(frames) = self.frames_of(p, key) else {
            return Reply::Error(format!("thread {thread} has ended"));
        };
        let stack = self.visible(key, &frames);
        let map = Arc::clone(&self.launch.map);
        let current = Some(key) == self.stopped_thread;
        let action = current.then(|| p.current().name);
        let mut out = Vec::new();
        for (i, f) in stack.iter().enumerate().rev() {
            self.frames.push(FrameRef {
                thread: key,
                index: i,
            });
            let id = self.frames.len() as u32 - 1;
            let name = match f.loc {
                Some(l) => map.names[l.item as usize].clone(),
                None => self.thread_name(key),
            };
            out.push(FrameOut {
                id,
                name,
                at: f.loc.map(|l| self.src_pos(&l)),
                action: if i + 1 == stack.len() {
                    action.clone()
                } else {
                    None
                },
            });
        }
        Reply::Stack(out)
    }

    fn node(&mut self, n: Node) -> u32 {
        self.nodes.push(n);
        self.nodes.len() as u32
    }

    fn scopes(&mut self, frame: u32) -> Reply {
        let Some(fr) = self.frames.get(frame as usize).copied() else {
            return Reply::Error(format!("no frame {frame}"));
        };
        let mut out = Vec::new();
        if self.launch.map.debug.is_some() {
            let r = self.node(Node::Locals {
                thread: fr.thread,
                frame: fr.index,
            });
            out.push(ScopeOut {
                name: "Locals".into(),
                reference: r,
                expensive: false,
            });
        }
        if fr.thread.2.is_some() {
            let r = self.node(Node::Event { thread: fr.thread });
            out.push(ScopeOut {
                name: "Event".into(),
                reference: r,
                expensive: false,
            });
        }
        if Some(fr.thread) == self.stopped_thread {
            let r = self.node(Node::Action);
            out.push(ScopeOut {
                name: "Action".into(),
                reference: r,
                expensive: false,
            });
        }
        let r = self.node(Node::Globals { compiler: false });
        out.push(ScopeOut {
            name: "Globals".into(),
            reference: r,
            expensive: false,
        });
        let r = self.node(Node::Players);
        out.push(ScopeOut {
            name: "Players".into(),
            reference: r,
            expensive: true,
        });
        Reply::Scopes(out)
    }

    fn variables(&mut self, p: &mut Paused<'_, '_>, reference: u32) -> Reply {
        let Some(n) = reference
            .checked_sub(1)
            .and_then(|i| self.nodes.get(i as usize))
            .cloned()
        else {
            return Reply::Error(format!("no variables {reference}"));
        };
        let prog = Arc::clone(&self.launch.prog);
        let mut out = Vec::new();
        match n {
            Node::Locals { thread, frame } => {
                for b in self.locals(p, thread, frame) {
                    out.push(self.binding_out(p, &b.0, &b.1, &b.2, thread.2, b.0.clone()));
                }
            }
            Node::Event { thread } => {
                if let Some(k) = thread.2 {
                    out.push(self.var_out(
                        p,
                        "event_player".into(),
                        &Value::Player(k),
                        None,
                        Some("event_player".into()),
                    ));
                }
                if Some(thread) == self.stopped_thread
                    && let Some((other, amount)) = p.event_values()
                {
                    let o = other.map_or(Value::Null, Value::Player);
                    out.push(self.var_out(
                        p,
                        "other player (attacker, victim, healer...)".into(),
                        &o,
                        None,
                        None,
                    ));
                    out.push(self.var_out(
                        p,
                        "amount (damage or healing)".into(),
                        &Value::Num(amount),
                        None,
                        None,
                    ));
                }
            }
            Node::Action => {
                let cur = p.current();
                out.push(VarOut {
                    name: "action".into(),
                    value: cur.name,
                    ty: String::new(),
                    reference: 0,
                    evaluate: None,
                    var: None,
                    element: None,
                });
                for (name, v) in cur.args {
                    out.push(self.var_out(p, name, &v, None, None));
                }
                let (n, max) = p.tick_actions();
                out.push(VarOut {
                    name: "actions this tick".into(),
                    value: format!("{n} of {max}"),
                    ty: String::new(),
                    reference: 0,
                    evaluate: None,
                    var: None,
                    element: None,
                });
                out.push(VarOut {
                    name: "texts alive".into(),
                    value: p.text_count().to_string(),
                    ty: String::new(),
                    reference: 0,
                    evaluate: None,
                    var: None,
                    element: None,
                });
                out.push(VarOut {
                    name: "entities alive".into(),
                    value: p.entity_count().to_string(),
                    ty: String::new(),
                    reference: 0,
                    evaluate: None,
                    var: None,
                    element: None,
                });
            }
            Node::Globals { compiler } => {
                let structs = self.struct_vars(VarScope::Global);
                for (i, name) in prog.global_names.iter().enumerate() {
                    let Some(name) = name else { continue };
                    if name.starts_with('_') != compiler {
                        continue;
                    }
                    // A struct variable's fields are shown under its own
                    // name, where its first field is.
                    if let Some(sv) = structs.iter().find(|sv| holds(sv, i as u16).0) {
                        if !compiler && holds(sv, i as u16).1 {
                            let o = self.binding_out(
                                p,
                                &sv.name,
                                &sv.ty,
                                &struct_value(sv),
                                None,
                                sv.name.clone(),
                            );
                            out.push(o);
                        }
                        continue;
                    }
                    let v = p.global(i as u16);
                    let mut o = self.var_out(p, name.clone(), &v, None, Some(name.clone()));
                    o.var = Some(VarRef::Global(i as u16));
                    out.push(o);
                }
                if !compiler
                    && prog
                        .global_names
                        .iter()
                        .flatten()
                        .any(|n| n.starts_with('_'))
                {
                    let r = self.node(Node::Globals { compiler: true });
                    out.push(VarOut {
                        name: "(compiler)".into(),
                        value: "variables the compiler made".into(),
                        ty: String::new(),
                        reference: r,
                        evaluate: None,
                        var: None,
                        element: None,
                    });
                }
            }
            Node::Players => {
                for (k, pl) in p.players().to_vec().iter().enumerate() {
                    let r = self.node(Node::PlayerVars {
                        player: k as u8,
                        compiler: false,
                    });
                    out.push(VarOut {
                        name: format!("player {k}"),
                        value: format!(
                            "Team {} slot {}, {}, {:.0} health",
                            pl.team,
                            pl.slot,
                            if pl.alive { "alive" } else { "dead" },
                            pl.health
                        ),
                        ty: "Player".into(),
                        reference: r,
                        evaluate: None,
                        var: None,
                        element: None,
                    });
                }
            }
            Node::PlayerVars { player, compiler } => {
                let structs = self.struct_vars(VarScope::Player);
                for (i, name) in prog.player_names.iter().enumerate() {
                    let Some(name) = name else { continue };
                    if name.starts_with('_') != compiler {
                        continue;
                    }
                    if let Some(sv) = structs.iter().find(|sv| holds(sv, i as u16).0) {
                        if !compiler && holds(sv, i as u16).1 {
                            let path = format!("players[{player}].{}", sv.name);
                            let o = self.binding_out(
                                p,
                                &sv.name,
                                &sv.ty,
                                &struct_value(sv),
                                Some(player),
                                path,
                            );
                            out.push(o);
                        }
                        continue;
                    }
                    let v = p.player_var(player, i as u16);
                    let path = format!("players[{player}].{name}");
                    let mut o = self.var_out(p, name.clone(), &v, None, Some(path));
                    o.var = Some(VarRef::Player(player, i as u16));
                    out.push(o);
                }
                if !compiler
                    && prog
                        .player_names
                        .iter()
                        .flatten()
                        .any(|n| n.starts_with('_'))
                {
                    let r = self.node(Node::PlayerVars {
                        player,
                        compiler: true,
                    });
                    out.push(VarOut {
                        name: "(compiler)".into(),
                        value: "variables the compiler made".into(),
                        ty: String::new(),
                        reference: r,
                        evaluate: None,
                        var: None,
                        element: None,
                    });
                }
            }
            Node::Value { v, ty } => {
                if let Value::Array(a) = &v {
                    let elem = ty.as_ref().map(|t| DebugTy {
                        name: t
                            .name
                            .trim_start_matches('[')
                            .trim_end_matches(']')
                            .to_string(),
                        enum_of: t.enum_of,
                    });
                    for (k, x) in a.iter().enumerate() {
                        out.push(self.var_out(p, format!("[{k}]"), x, elem.as_ref(), None));
                    }
                }
            }
            Node::Struct {
                fields,
                player,
                path,
            } => {
                for (name, ty, dv) in fields {
                    let full = format!("{path}.{name}");
                    out.push(self.binding_out(p, &name, &ty, &dv, player, full));
                }
            }
            Node::Elements {
                fields,
                player,
                path,
                elem,
            } => {
                let n = self.element_count(p, &fields, player);
                for index in 0..n {
                    let r = self.node(Node::Element {
                        fields: fields.clone(),
                        player,
                        path: path.clone(),
                        index,
                    });
                    out.push(VarOut {
                        name: format!("[{index}]"),
                        value: elem.clone(),
                        ty: elem.clone(),
                        reference: r,
                        evaluate: Some(format!("{path}[{index}]")),
                        var: None,
                        element: None,
                    });
                }
            }
            Node::Element {
                fields,
                player,
                path,
                index,
            } => {
                for (name, ty, dv) in fields {
                    let v = match self.field_array(p, &dv, player) {
                        Ok(Value::Array(a)) => a.get(index).cloned().unwrap_or(Value::Null),
                        Ok(_) => Value::Null,
                        Err(why) => {
                            out.push(VarOut {
                                name,
                                value: why,
                                ty: ty.name.clone(),
                                reference: 0,
                                evaluate: None,
                                var: None,
                                element: None,
                            });
                            continue;
                        }
                    };
                    let full = format!("{path}[{index}].{name}");
                    out.push(self.var_out(p, name, &v, Some(&ty), Some(full)));
                }
            }
        }
        Reply::Variables(out)
    }

    /// The locals in scope in a frame: (name, type, value), innermost
    /// declaration of each name.
    fn locals(
        &self,
        p: &Paused<'_, '_>,
        thread: ThreadKey,
        frame: usize,
    ) -> Vec<(String, DebugTy, DebugValue)> {
        let Some(debug) = &self.launch.map.debug else {
            return Vec::new();
        };
        let Some(frames) = self.frames_of(p, thread) else {
            return Vec::new();
        };
        let stack = self.visible(thread, &frames);
        let Some(loc) = stack.get(frame).and_then(|f| f.loc) else {
            return Vec::new();
        };
        if loc.origin == u32::MAX {
            return Vec::new();
        }
        let origin = loc.origin as usize;
        let placed = self.placed(p, thread, &frames, frame);
        let depth = |k: usize| self.launch.map.depth(&frames[..=k]);
        let call = self.physical(&frames, frame).map(|k| (thread, depth(k)));
        let writer = |scope, slot| {
            let var = match scope {
                VarScope::Global => VarRef::Global(slot),
                VarScope::Player => match thread.2 {
                    Some(p) => VarRef::Player(p, slot),
                    None => return Vec::new(),
                },
            };
            let of = self.writers.get(&var).map_or(&[][..], Vec::as_slice);
            of.iter()
                .map(|w| {
                    // Another thread's is not another call's: runs that
                    // overlap share the variable, and read what it holds.
                    let other = w.call.zip(call);
                    let other = other.is_some_and(|(x, y)| x.0 == y.0 && x.1 != y.1);
                    (w.origin, other)
                })
                .collect()
        };
        debug
            .in_scope(origin)
            .into_iter()
            .filter(|b| b.decl.is_some())
            .map(|b| {
                let v = debug.at(origin, &writer, &b.value);
                let v = match placed {
                    Some(pl) => {
                        let i = debug.bindings.iter().position(|x| std::ptr::eq(x, b));
                        saved(v, i, pl)
                    }
                    None => v,
                };
                (b.name.clone(), b.ty.clone(), v)
            })
            .collect()
    }

    /// The values logical frame `frame` has on a re-entering call's stack,
    /// if any: its physical frame is suspended at such a call, or is the
    /// innermost and between that call's push and pop.
    fn placed<'d>(
        &'d self,
        p: &Paused<'_, '_>,
        thread: ThreadKey,
        frames: &[(usize, usize)],
        frame: usize,
    ) -> Option<crate::spill::Placed<'d>> {
        let map = &self.launch.map;
        let debug = map.debug.as_ref()?;
        let k = self.physical(frames, frame)?;
        let len = |(scope, slot): (VarScope, u16)| {
            let var = match scope {
                VarScope::Global => VarRef::Global(slot),
                VarScope::Player => match thread.2 {
                    Some(pl) => VarRef::Player(pl, slot),
                    None => return 0,
                },
            };
            match p.var(var) {
                Value::Array(a) => a.len(),
                _ => 0,
            }
        };
        crate::spill::place(map, debug, frames, len)
            .get(k)
            .copied()
            .flatten()
    }

    /// The action physical frame `k` is at: an outer frame points past its
    /// call.
    fn entry_of(&self, frames: &[(usize, usize)], k: usize) -> (usize, usize) {
        let (list, pc) = frames[k];
        let len = self.launch.map.lists.get(list).map_or(0, |l| l.srcs.len());
        let entry = if k + 1 < frames.len() {
            pc.saturating_sub(1)
        } else {
            pc
        };
        (list, entry.min(len.saturating_sub(1)))
    }

    /// The physical frame (index into the simulator's frames) a logical
    /// frame belongs to: [`Engine::logical`] in reverse.
    fn physical(&self, frames: &[(usize, usize)], logical: usize) -> Option<usize> {
        let map = &self.launch.map;
        let mut end = 0;
        for k in 0..frames.len() {
            let (list, entry) = self.entry_of(frames, k);
            end += map.chain(list, entry).len().max(1);
            if logical < end {
                return Some(k);
            }
        }
        None
    }

    fn binding_out(
        &mut self,
        p: &mut Paused<'_, '_>,
        name: &str,
        ty: &DebugTy,
        v: &DebugValue,
        player: Option<u8>,
        path: String,
    ) -> VarOut {
        match v {
            DebugValue::Var(scope, slot) | DebugValue::Local(scope, slot, ..) => {
                let var = match scope {
                    VarScope::Global => Some(VarRef::Global(*slot)),
                    VarScope::Player => player.map(|k| VarRef::Player(k, *slot)),
                };
                let Some(var) = var else {
                    return VarOut {
                        name: name.to_string(),
                        value: "<no event player>".into(),
                        ty: ty.name.clone(),
                        reference: 0,
                        evaluate: None,
                        var: None,
                        element: None,
                    };
                };
                let value = p.var(var);
                let mut o = self.var_out(p, name.to_string(), &value, Some(ty), Some(path));
                o.var = Some(var);
                o
            }
            DebugValue::Struct(fields) if is_array(ty) => {
                let n = self.element_count(p, fields, player);
                let elem = ty
                    .name
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .to_string();
                let r = self.node(Node::Elements {
                    fields: fields.clone(),
                    player,
                    path: path.clone(),
                    elem,
                });
                let unit = if n == 1 { "element" } else { "elements" };
                VarOut {
                    name: name.to_string(),
                    value: format!("{} ({n} {unit})", ty.name),
                    ty: ty.name.clone(),
                    reference: r,
                    evaluate: None,
                    var: None,
                    element: None,
                }
            }
            DebugValue::Struct(fields) => {
                let r = self.node(Node::Struct {
                    fields: fields.clone(),
                    player,
                    path: path.clone(),
                });
                VarOut {
                    name: name.to_string(),
                    value: ty.name.clone(),
                    ty: ty.name.clone(),
                    reference: r,
                    evaluate: Some(path),
                    var: None,
                    element: None,
                }
            }
            DebugValue::Element(scope, slot, index)
            | DebugValue::LocalElement(scope, slot, index, ..) => {
                let var = match scope {
                    VarScope::Global => Some(VarRef::Global(*slot)),
                    VarScope::Player => player.map(|k| VarRef::Player(k, *slot)),
                };
                let Some(var) = var else {
                    return VarOut {
                        name: name.to_string(),
                        value: "<no event player>".into(),
                        ty: ty.name.clone(),
                        reference: 0,
                        evaluate: None,
                        var: None,
                        element: None,
                    };
                };
                let value = expr::index(&p.var(var), f64::from(*index));
                let mut o = self.var_out(p, name.to_string(), &value, Some(ty), Some(path));
                // A field of a packed struct can be set; a value saved on a
                // re-entering call's stack is shown, but is not one to set.
                if !self.is_stack(*scope, *slot) {
                    o.var = Some(var);
                    o.element = Some(*index);
                }
                o
            }
            DebugValue::Const(c) => VarOut {
                name: name.to_string(),
                value: c.clone(),
                ty: ty.name.clone(),
                reference: 0,
                evaluate: None,
                var: None,
                element: None,
            },
            DebugValue::NotLive => VarOut {
                name: name.to_string(),
                value: "<not live here: its variable is shared>".into(),
                ty: ty.name.clone(),
                reference: 0,
                evaluate: None,
                var: None,
                element: None,
            },
            DebugValue::Unread => VarOut {
                name: name.to_string(),
                value: UNREAD.into(),
                ty: ty.name.clone(),
                reference: 0,
                evaluate: None,
                var: None,
                element: None,
            },
            DebugValue::Inlined => VarOut {
                name: name.to_string(),
                value: "<inlined: substituted where it is used>".into(),
                ty: ty.name.clone(),
                reference: 0,
                evaluate: None,
                var: None,
                element: None,
            },
        }
    }

    /// The program's struct variables of one scope.
    fn struct_vars(&self, scope: VarScope) -> Vec<DebugStructVar> {
        self.launch
            .map
            .debug
            .as_ref()
            .map(|d| {
                d.struct_vars
                    .iter()
                    .filter(|sv| sv.scope == scope)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The value of one field of an array of structs: the array holding
    /// that field of every element.
    fn field_array(
        &self,
        p: &Paused<'_, '_>,
        dv: &DebugValue,
        player: Option<u8>,
    ) -> Result<Value, String> {
        match dv {
            DebugValue::Var(VarScope::Global, s) | DebugValue::Local(VarScope::Global, s, ..) => {
                Ok(p.var(VarRef::Global(*s)))
            }
            DebugValue::Var(VarScope::Player, s) | DebugValue::Local(VarScope::Player, s, ..) => {
                match player {
                    Some(k) => Ok(p.var(VarRef::Player(k, *s))),
                    None => Err("<no event player>".into()),
                }
            }
            DebugValue::NotLive => Err("<not live here: its variable is shared>".into()),
            DebugValue::Const(c) => Err(c.clone()),
            DebugValue::Unread => Err(UNREAD.into()),
            _ => Err("<inlined: substituted where it is used>".into()),
        }
    }

    /// How many elements an array of structs has: the longest of its
    /// fields' arrays (they have the same length unless a field was
    /// written on its own).
    fn element_count(
        &self,
        p: &Paused<'_, '_>,
        fields: &[(String, DebugTy, DebugValue)],
        player: Option<u8>,
    ) -> usize {
        fields
            .iter()
            .filter_map(|(_, _, dv)| match self.field_array(p, dv, player) {
                Ok(Value::Array(a)) => Some(a.len()),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }

    fn var_out(
        &mut self,
        p: &Paused<'_, '_>,
        name: String,
        v: &Value,
        ty: Option<&DebugTy>,
        evaluate: Option<String>,
    ) -> VarOut {
        let reference = match v {
            Value::Array(a) if !a.is_empty() => self.node(Node::Value {
                v: v.clone(),
                ty: ty.cloned(),
            }),
            _ => 0,
        };
        VarOut {
            name,
            value: self.show(p, v, ty),
            ty: ty.map_or_else(|| kind_name(v).to_string(), |t| t.name.clone()),
            reference,
            evaluate,
            var: None,
            element: None,
        }
    }

    /// A value as shown: enum numbers by variant name, players with their
    /// team and slot, arrays by length and first elements.
    fn show(&self, p: &Paused<'_, '_>, v: &Value, ty: Option<&DebugTy>) -> String {
        let enums = self.launch.map.debug.as_ref().map(|d| &d.enums);
        let variant = |n: f64| -> Option<String> {
            let e = &enums?.get(usize::from(ty?.enum_of?))?;
            let (name, _) = e.1.iter().find(|(_, x)| *x == n)?;
            Some(format!("{}::{name}", e.0))
        };
        match v {
            Value::Num(n) => variant(*n).unwrap_or_else(|| v.to_string()),
            Value::Player(k) => match p.players().get(usize::from(*k)) {
                Some(pl) => format!("player {k} (Team {}, slot {})", pl.team, pl.slot),
                None => v.to_string(),
            },
            Value::Str(s) => format!("\"{s}\""),
            Value::Array(a) => {
                let items: Vec<String> = a
                    .iter()
                    .take(8)
                    .map(|x| match x {
                        Value::Num(n) => variant(*n).unwrap_or_else(|| x.to_string()),
                        _ => short(x),
                    })
                    .collect();
                let more = if a.len() > 8 { ", …" } else { "" };
                let unit = if a.len() == 1 { "element" } else { "elements" };
                format!("[{}{more}] ({} {unit})", items.join(", "), a.len())
            }
            _ => v.to_string(),
        }
    }

    fn set_variable(
        &mut self,
        p: &mut Paused<'_, '_>,
        reference: u32,
        name: &str,
        value: &str,
    ) -> Reply {
        let vars = match self.variables(p, reference) {
            Reply::Variables(v) => v,
            r => return r,
        };
        let Some((target, element)) = vars
            .iter()
            .find(|v| v.name == name)
            .and_then(|v| Some((v.var?, v.element)))
        else {
            return Reply::Error(format!("`{name}` cannot be set"));
        };
        let v = match self.eval_in(p, value, None) {
            Ok(v) => v,
            Err(e) => return Reply::Error(e),
        };
        set(p, target, element, v.clone());
        self.edits
            .push((p.actions(), target, element, value.to_string()));
        let ty = vars.iter().find(|v| v.name == name).map(|v| DebugTy {
            name: v.ty.clone(),
            enum_of: None,
        });
        Reply::Value(self.var_out(p, name.to_string(), &v, ty.as_ref(), None))
    }

    // ---------------------------------------------------- expressions

    fn eval_in(&self, p: &Paused<'_, '_>, text: &str, frame: Option<u32>) -> Result<Value, String> {
        let (thread, index) = self.frame_ctx(p, frame);
        let locals = match index {
            Some(i) => self.locals(p, thread, i),
            None => Vec::new(),
        };
        let mut r = Names {
            p,
            locals: self.with_struct_vars(locals),
            player: thread.2,
            prog: &self.launch.prog,
        };
        expr::eval(text, &mut r)
    }

    fn static_type(&self, p: &Paused<'_, '_>, text: &str, frame: Option<u32>) -> Option<DebugTy> {
        let path = expr::path_of(text)?;
        let (thread, index) = self.frame_ctx(p, frame);
        let locals = self.with_struct_vars(self.locals(p, thread, index?));
        let Seg::Name(first) = path.first()? else {
            return None;
        };
        let (_, ty, v) = locals.into_iter().find(|(n, _, _)| n == first)?;
        if path.len() == 1 {
            return Some(ty);
        }
        // An array of structs' element index comes before its field.
        let skip = usize::from(is_array(&ty) && matches!(path.get(1), Some(Seg::Index(_))));
        let rest: Vec<&str> = path[1 + skip..]
            .iter()
            .map_while(|s| match s {
                Seg::Name(n) => Some(n.as_str()),
                Seg::Index(_) => None,
            })
            .collect();
        match v {
            DebugValue::Struct(fields) => fields
                .into_iter()
                .find(|(n, _, _)| *n == rest.join("."))
                .map(|(_, t, _)| t),
            _ => None,
        }
    }

    /// A frame's locals followed by the program's struct variables, which
    /// are found by their source name (`zones`), not their Workshop
    /// variables' (`zones_center`). Locals come first and shadow them.
    /// Whether a variable is a re-entering call's stack (its elements
    /// are saved values, not fields to set).
    fn is_stack(&self, scope: VarScope, slot: u16) -> bool {
        self.launch
            .map
            .debug
            .as_ref()
            .is_some_and(|d| d.spills.iter().any(|s| s.stack == (scope, slot)))
    }

    fn with_struct_vars(
        &self,
        mut locals: Vec<(String, DebugTy, DebugValue)>,
    ) -> Vec<(String, DebugTy, DebugValue)> {
        if let Some(d) = &self.launch.map.debug {
            for sv in &d.struct_vars {
                locals.push((sv.name.clone(), sv.ty.clone(), struct_value(sv)));
            }
        }
        locals
    }

    /// The thread and logical frame a question is asked in.
    fn frame_ctx(&self, p: &Paused<'_, '_>, frame: Option<u32>) -> (ThreadKey, Option<usize>) {
        if let Some(f) = frame.and_then(|f| self.frames.get(f as usize)) {
            return (f.thread, Some(f.index));
        }
        let key = Self::key(&p.thread());
        let n = self.visible(key, p.thread().frames).len();
        (key, n.checked_sub(1))
    }

    /// The variable a path names, if it names one.
    fn var_of(&self, p: &Paused<'_, '_>, path: &[Seg], frame: Option<u32>) -> Option<VarRef> {
        let (thread, index) = self.frame_ctx(p, frame);
        let locals = index.map(|i| self.locals(p, thread, i)).unwrap_or_default();
        let r = Names {
            p,
            locals: self.with_struct_vars(locals),
            player: thread.2,
            prog: &self.launch.prog,
        };
        r.var_of(path)
    }

    /// A logpoint's message: `{expression}`s replaced by their values.
    fn interpolate(&self, p: &Paused<'_, '_>, msg: &str) -> String {
        let mut out = String::new();
        let mut rest = msg;
        while let Some(i) = rest.find('{') {
            out.push_str(&rest[..i]);
            let Some(j) = rest[i..].find('}') else {
                out.push_str(&rest[i..]);
                return out;
            };
            let e = &rest[i + 1..i + j];
            match self.eval_in(p, e, None) {
                Ok(v) => out.push_str(&short(&v)),
                Err(err) => out.push_str(&format!("<{err}>")),
            }
            rest = &rest[i + j + 1..];
        }
        out.push_str(rest);
        out
    }
}

/// Resolves names: the frame's locals, then the program's variables.
struct Names<'a, 'b, 'c> {
    p: &'a Paused<'b, 'c>,
    locals: Vec<(String, DebugTy, DebugValue)>,
    player: Option<u8>,
    prog: &'a Program,
}

impl Names<'_, '_, '_> {
    fn global(&self, name: &str) -> Option<u16> {
        self.prog
            .global_names
            .iter()
            .position(|n| n.as_deref() == Some(name))
            .map(|i| i as u16)
    }

    fn player_var(&self, name: &str) -> Option<u16> {
        self.prog
            .player_names
            .iter()
            .position(|n| n.as_deref() == Some(name))
            .map(|i| i as u16)
    }

    /// A local's variable, following struct fields: (variable, segments
    /// used, the element of it an array of structs names).
    fn local(&self, path: &[Seg]) -> Option<(Result<VarRef, String>, usize, Option<f64>)> {
        let Seg::Name(first) = path.first()? else {
            return None;
        };
        let (_, ty, v) = self.locals.iter().find(|(n, _, _)| n == first)?;
        let mut v = v.clone();
        let mut used = 1;
        // `zones[1].radius`: element 1 of the array that holds every
        // element's `radius`.
        let mut element = None;
        if is_array(ty) && matches!(v, DebugValue::Struct(_)) {
            match path.get(1) {
                Some(Seg::Index(k)) => {
                    element = Some(*k);
                    used = 2;
                }
                _ => {
                    return Some((
                        Err(format!(
                            "`{first}` is an array of structs: name an element's field, as in `{first}[0].{}`",
                            match &v {
                                DebugValue::Struct(f) =>
                                    f.first().map_or("field", |f| f.0.as_str()),
                                _ => "field",
                            }
                        )),
                        used,
                        None,
                    ));
                }
            }
        }
        while let DebugValue::Struct(fields) = &v {
            let mut name = String::new();
            let mut found = None;
            for (k, seg) in path[used..].iter().enumerate() {
                let Seg::Name(n) = seg else { break };
                if !name.is_empty() {
                    name.push('.');
                }
                name.push_str(n);
                if let Some((_, _, fv)) = fields.iter().find(|(f, _, _)| *f == name) {
                    found = Some((fv.clone(), used + k + 1));
                    break;
                }
            }
            let Some((fv, u)) = found else {
                return Some((
                    Err(format!("`{first}` is a struct: name a field")),
                    used,
                    None,
                ));
            };
            v = fv;
            used = u;
        }
        if let DebugValue::Element(_, _, i) = v {
            element = Some(f64::from(i));
        }
        let r = match v {
            DebugValue::Var(VarScope::Global, s) | DebugValue::Element(VarScope::Global, s, _) => {
                Ok(VarRef::Global(s))
            }
            DebugValue::Element(VarScope::Player, s, _) => match self.player {
                Some(k) => Ok(VarRef::Player(k, s)),
                None => Err(format!(
                    "`{first}` is a player variable and there is no event player"
                )),
            },
            DebugValue::Var(VarScope::Player, s) => match self.player {
                Some(k) => Ok(VarRef::Player(k, s)),
                None => Err(format!(
                    "`{first}` is a player variable and there is no event player"
                )),
            },
            DebugValue::Const(c) => Err(format!("const:{c}")),
            DebugValue::NotLive => Err(format!(
                "`{first}` is not live here: its variable may hold another local's value"
            )),
            DebugValue::Unread => {
                let mut name = String::new();
                for seg in &path[..used] {
                    match seg {
                        Seg::Name(n) if name.is_empty() => name.push_str(n),
                        Seg::Name(n) => name.push_str(&format!(".{n}")),
                        Seg::Index(k) => name.push_str(&format!("[{k}]")),
                    }
                }
                Err(format!(
                    "`{name}` is never read in its function: no call passes it"
                ))
            }
            _ => Err(format!("`{first}` was inlined: it has no variable to read")),
        };
        Some((r, used, element))
    }

    fn var_of(&self, path: &[Seg]) -> Option<VarRef> {
        if let Some((r, _, element)) = self.local(path) {
            // One element of an array is not a variable of its own.
            return r.ok().filter(|_| element.is_none());
        }
        let Seg::Name(first) = path.first()? else {
            return None;
        };
        if first == "players"
            && let (Some(Seg::Index(k)), Some(Seg::Name(n))) = (path.get(1), path.get(2))
        {
            let k = self.player_index(*k)?;
            return Some(VarRef::Player(k, self.player_var(n)?));
        }
        let joined = joined_name(path);
        if let Some(i) = self.global(&joined).or_else(|| self.global(first)) {
            return Some(VarRef::Global(i));
        }
        let k = self.player?;
        Some(VarRef::Player(
            k,
            self.player_var(&joined)
                .or_else(|| self.player_var(first))?,
        ))
    }
}

/// `zone.radius` as the Workshop variable a struct global's field is
/// (`zone_radius`).
/// A whole number naming one of the slots' players.
impl Names<'_, '_, '_> {
    fn player_index(&self, k: f64) -> Option<u8> {
        let n = self.p.players().len();
        (k.fract() == 0.0 && k >= 0.0 && (k as usize) < n).then_some(k as u8)
    }
}

fn joined_name(path: &[Seg]) -> String {
    path.iter()
        .map_while(|s| match s {
            Seg::Name(n) => Some(n.as_str()),
            Seg::Index(_) => None,
        })
        .collect::<Vec<_>>()
        .join("_")
}

impl Resolve for Names<'_, '_, '_> {
    fn resolve(&mut self, path: &[Seg]) -> Result<(Value, usize), String> {
        if let Some((r, used, element)) = self.local(path) {
            return match r {
                Ok(v) => {
                    let v = self.p.var(v);
                    let v = match element {
                        Some(k) => expr::index(&v, k),
                        None => v,
                    };
                    Ok((v, used))
                }
                Err(e) => match e.strip_prefix("const:") {
                    Some(c) => Ok((Value::Num(c.parse().unwrap_or(0.0)), used)),
                    None => Err(e),
                },
            };
        }
        let Some(Seg::Name(first)) = path.first() else {
            return Err("expected a name".into());
        };
        match first.as_str() {
            "tick" => return Ok((Value::Num(f64::from(self.p.tick())), 1)),
            "time" => return Ok((Value::Num(f64::from(self.p.tick()) * TICK), 1)),
            "event_player" => return Ok((self.player.map_or(Value::Null, Value::Player), 1)),
            "players" => {
                if let (Some(Seg::Index(k)), Some(Seg::Name(n))) = (path.get(1), path.get(2)) {
                    let i = self
                        .player_var(n)
                        .ok_or_else(|| format!("no player variable `{n}`"))?;
                    let k = self.player_index(*k).ok_or_else(|| {
                        format!("no player {k} (there are {})", self.p.players().len())
                    })?;
                    return Ok((self.p.player_var(k, i), 3));
                }
                let all = (0..self.p.players().len())
                    .map(|k| Value::Player(k as u8))
                    .collect();
                return Ok((Value::array(all), 1));
            }
            _ => {}
        }
        let joined = joined_name(path);
        // The segments the joined name stands for: the leading names.
        let segs = path
            .iter()
            .take_while(|s| matches!(s, Seg::Name(_)))
            .count();
        if let Some(i) = self.global(&joined) {
            return Ok((self.p.global(i), segs));
        }
        if let Some(i) = self.global(first) {
            return Ok((self.p.global(i), 1));
        }
        if let Some(k) = self.player {
            if let Some(i) = self.player_var(&joined) {
                return Ok((self.p.player_var(k, i), segs));
            }
            if let Some(i) = self.player_var(first) {
                return Ok((self.p.player_var(k, i), 1));
            }
        }
        Err(format!("no variable `{first}` here"))
    }
}

fn hit_ok(cond: &str, hits: u64) -> bool {
    let c = cond.trim();
    let num = |s: &str| s.trim().parse::<u64>().ok();
    if let Some(n) = c.strip_prefix(">=").and_then(num) {
        hits >= n
    } else if let Some(n) = c.strip_prefix('>').and_then(num) {
        hits > n
    } else if let Some(n) = c.strip_prefix("==").and_then(num) {
        hits == n
    } else if let Some(n) = c.strip_prefix('%').and_then(num) {
        n > 0 && hits.is_multiple_of(n)
    } else if let Some(n) = num(c) {
        hits == n
    } else {
        true
    }
}

fn kind_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "Null",
        Value::Num(_) => "Number",
        Value::Bool(_) => "Bool",
        Value::Vector(_) => "Vector",
        Value::Str(_) => "String",
        Value::Player(_) => "Player",
        Value::Enum(..) => "Enum",
        Value::Array(_) => "Array",
        Value::Opaque(_) => "Value",
    }
}

/// A short form of a value, for one line.
fn short(v: &Value) -> String {
    match v {
        Value::Array(a) if a.len() > 4 => format!("[{} elements]", a.len()),
        Value::Str(s) => format!("\"{s}\""),
        _ => v.to_string(),
    }
}

impl Observer for Engine {
    fn action(&mut self, p: &mut Paused<'_, '_>) -> Control {
        if self.done {
            return Control::Halt;
        }
        let count = p.actions();
        // Values set in the debugger, again in a replay.
        if !self.edits.is_empty() {
            let due: Vec<(VarRef, Option<u32>, String)> = self
                .edits
                .iter()
                .filter(|(n, ..)| *n == count)
                .map(|(_, v, k, e)| (*v, *k, e.clone()))
                .collect();
            for (var, k, e) in due {
                if let Ok(v) = self.eval_in(p, &e, None) {
                    set(p, var, k, v);
                }
            }
        }
        self.since_poll += 1;
        if self.since_poll >= POLL_EVERY {
            self.since_poll = 0;
            self.poll();
            if self.done {
                return Control::Halt;
            }
        }
        if self.rerun.is_some() {
            return Control::Halt;
        }
        let t = p.thread();
        let key = Self::key(&t);
        if !self
            .threads
            .get(&key)
            .is_some_and(|r| r.state == TState::Running)
        {
            self.record(&t, TState::Running);
        }
        self.last_at = p.at();
        // The action before this one has run.
        if let Some((var, writer)) = self.writing.take() {
            let by = self.writers.entry(var).or_default();
            if self.wrote_new {
                by.clear();
            }
            if !by.contains(&writer) {
                by.push(writer);
            }
        }
        let map = &self.launch.map;
        self.writing = map.writes(self.last_at, key.2).map(|(var, origin)| {
            let depth = map.depth(t.frames);
            let call = match map.hand(self.last_at) {
                Hand::Own => Some((key, depth)),
                Hand::Call => Some((key, depth + 1)),
                Hand::Start => None,
            };
            (var, Writer { origin, call })
        });
        self.wrote_new = false;
        match self.decide(p) {
            Some(r) => self.stop(p, r),
            None if self.rerun.is_some() => Control::Halt,
            None => Control::Go,
        }
    }

    fn wrote(&mut self, var: VarRef, old: &Value, new: &Value) {
        self.wrote_new |= self.writing.is_some_and(|(v, _)| v == var);
        if self.watches.is_empty() || matches!(self.mode, Mode::To { .. } | Mode::Find { .. }) {
            return;
        }
        if let Some((_, name)) = self.watches.iter().find(|(v, _)| *v == var)
            && !identical(old, new)
        {
            let (list, entry) = self.last_at;
            let map = &self.launch.map;
            let by = map.chain(list, entry).first().map(|l| map.describe(l));
            self.changed = Some((name.clone(), short(old), short(new), by));
        }
    }

    fn parked(&mut self, t: &ThreadView<'_>, how: Parked) {
        let state = match how {
            Parked::Waiting => TState::Waiting {
                wake: t.wake,
                until: t.until,
            },
            Parked::Finished => TState::Finished,
        };
        let key = Self::key(t);
        if how == Parked::Finished {
            self.prev.remove(&key);
            // A step out of a thread's end goes on to the next line run,
            // in whichever thread runs it.
            if let Mode::Step { thread, .. } = self.mode
                && thread == key
            {
                self.mode = Mode::NextLine;
            }
            // Looking for the line before: an earlier run of the same rule
            // (for the same player) is another thread. The line before
            // this run's first is the line run before it, in any thread.
            if let Mode::Find {
                thread,
                starts,
                last_line,
                ..
            } = &mut self.mode
                && *thread == key
            {
                *starts = (None, None);
                *last_line = None;
            }
        }
        self.record(t, state);
    }

    fn tick(&mut self, tick: u32) {
        self.last_tick = tick;
        self.poll();
    }
}

/// Sets a variable, or one element of it (a packed struct's field), as
/// the Workshop's Set At Index would: a value that is not an array is
/// first the array the simulator takes it for, and the array grows with
/// zeros to reach the element.
fn set(p: &mut Paused<'_, '_>, var: VarRef, element: Option<u32>, v: Value) {
    let Some(k) = element else {
        p.set_var(var, v);
        return;
    };
    let k = k as usize;
    let mut items = p.var(var).items().as_ref().clone();
    if items.len() <= k {
        items.resize(k + 1, Value::ZERO);
    }
    items[k] = v;
    p.set_var(var, Value::array(items));
}

/// A binding's value in a frame whose values are on a re-entering call's
/// stack: each value the call saved, itself or through a copy, is its
/// element of the stack; anything
/// else held in a variable is not live there (the callee reuses the
/// variables). `binding` is the binding's index in `DebugInfo::bindings`.
fn saved(v: DebugValue, binding: Option<usize>, pl: crate::spill::Placed<'_>) -> DebugValue {
    let (scope, slot) = pl.spill.stack;
    // The binding's own value, or else an exact copy of it the call saved
    // in its place (`DebugSpilled::copy_of`): its own wins.
    let at = |path: &str| {
        let is = |b: Option<u32>| b.is_some_and(|b| Some(b as usize) == binding);
        let values = &pl.spill.values;
        values
            .iter()
            .position(|s| is(s.binding) && s.path == path)
            .or_else(|| values.iter().position(|s| is(s.copy_of) && s.path == path))
    };
    let element = |k: usize| DebugValue::Element(scope, slot, (pl.base + k) as u32);
    // A packed field (`Element`) is in a variable the callee reuses too.
    let gone = |v: DebugValue| match v {
        DebugValue::Var(..) | DebugValue::Local(..) | DebugValue::Element(..) => {
            DebugValue::NotLive
        }
        v => v,
    };
    if let Some(k) = at("") {
        return element(k);
    }
    match v {
        DebugValue::Struct(fields) => DebugValue::Struct(
            fields
                .into_iter()
                .map(|(n, t, f)| {
                    let f = at(&n).map_or_else(|| gone(f), element);
                    (n, t, f)
                })
                .collect(),
        ),
        v => gone(v),
    }
}
