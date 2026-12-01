//! A debugging session: the engine on a worker thread of its own, and a
//! handle that sends it commands.
//!
//! The simulator's values are not `Send`, so they stay on the worker; the
//! handle only sends commands and receives plain answers.

use crate::engine::{
    BreakpointOut, BreakpointSpec, Cmd, Engine, Event, Exception, Launch, Query, Reply, Resume,
};
use overrust_workshop::sim::debug::VarRef;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

/// Stack for the worker: the simulator recurses in expression evaluation.
const WORKER_STACK: usize = 64 * 1024 * 1024;

pub struct Session {
    cmds: Sender<Cmd>,
    pause: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Session {
    /// Starts a session, held before the run until [`Session::begin`]:
    /// set breakpoints first. Events (stops, output, the end) go to
    /// `notify`, called on the worker thread.
    pub fn start(launch: Launch, notify: impl FnMut(Event) + Send + 'static) -> Session {
        let (tx, rx) = channel();
        let pause = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&pause);
        let launch = Arc::new(launch);
        let worker = std::thread::Builder::new()
            .name("overrust-debug".into())
            .stack_size(WORKER_STACK)
            .spawn(move || Engine::new(launch, rx, Box::new(notify), flag).run())
            .expect("the debugger's worker thread starts");
        Session {
            cmds: tx,
            pause,
            worker: Some(worker),
        }
    }

    /// Starts the run.
    pub fn begin(&self) {
        let _ = self.cmds.send(Cmd::Start);
    }

    /// Starts the run stopped before its first action, whatever the
    /// launch said.
    pub fn begin_at_entry(&self) {
        let _ = self.cmds.send(Cmd::StartAtEntry);
    }

    pub fn resume(&self, how: Resume) {
        let _ = self.cmds.send(Cmd::Resume(how));
    }

    /// Stops the run at its next action.
    pub fn pause(&self) {
        self.pause.store(true, Ordering::Relaxed);
    }

    /// Sets the breakpoints of a file; waits for them to be bound.
    pub fn set_breakpoints(&self, file: &str, specs: Vec<BreakpointSpec>) -> Vec<BreakpointOut> {
        let (tx, rx) = channel();
        let _ = self.cmds.send(Cmd::SetBreakpoints {
            file: file.to_string(),
            specs,
            reply: tx,
        });
        rx.recv().unwrap_or_default()
    }

    pub fn set_exceptions(&self, e: Vec<Exception>) {
        let _ = self.cmds.send(Cmd::SetExceptions(e));
    }

    pub fn set_watches(&self, w: Vec<(VarRef, String)>) {
        let _ = self.cmds.send(Cmd::SetWatches(w));
    }

    /// Asks about the paused state.
    pub fn query(&self, q: Query) -> Reply {
        let (tx, rx) = channel();
        if self.cmds.send(Cmd::Query(q, tx)).is_err() {
            return Reply::Error("the session has ended".into());
        }
        rx.recv()
            .unwrap_or_else(|_| Reply::Error("the session has ended".into()))
    }

    /// Ends the session and waits for the worker.
    pub fn halt(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        let _ = self.cmds.send(Cmd::Halt);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}
