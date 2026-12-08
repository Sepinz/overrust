//! The server's main loop: what arrives, in what order it is served, and
//! what a panic costs.
//!
//! One thread reads the client's messages; this loop serves them one at a
//! time. Between messages it looks at everything that has arrived, so that
//!
//! * a request the client has cancelled is answered without being started;
//! * a document change is applied at once, but the compile for its
//!   diagnostics waits until the client has been quiet for the debounce
//!   time, so a burst of keystrokes costs one compile;
//! * a request for the whole document (semantic tokens, hints, folding)
//!   waits for a quiet moment too, and is dropped as stale when a change to
//!   its program arrived in the meantime: the client asks again.
//!
//! A bug in one request must not end the editing session. Every request,
//! and every compile for diagnostics, runs under `catch_unwind`: a panic is
//! logged, the request answered with an error, and the server goes on. That
//! needs a build that unwinds, which is why the release profile does not
//! use `panic = "abort"`.

use crate::json::{Json, obj, parse};
use crate::server::{
    CONTENT_MODIFIED, DEFERRED, Deferred, Incoming, REQUEST_CANCELLED, Server, name_of_uri,
};
use std::collections::VecDeque;
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Instant;

/// The longest a whole-document request waits for quiet, in idle times:
/// a client that never pauses still gets its answers.
const MAX_WAIT: u32 = 10;

impl<W: Write> Server<W> {
    /// Serves the messages of `rx` until `exit` or the end of the input.
    /// Returns whether `shutdown` came first.
    pub(crate) fn serve(&mut self, rx: &Receiver<Incoming>) -> io::Result<bool> {
        let mut inbox: VecDeque<Json> = VecDeque::new();
        let mut last = Instant::now();
        let mut eof = false;
        loop {
            if inbox.is_empty() && !eof {
                let wait = match self.deadline(last) {
                    Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match wait {
                    Ok(m) => {
                        last = Instant::now();
                        self.take(m, &mut inbox)?;
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        self.fire(last, false)?;
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => eof = true,
                }
            }
            while let Ok(m) = rx.try_recv() {
                last = Instant::now();
                self.take(m, &mut inbox)?;
            }
            self.cancel(&mut inbox)?;
            let Some(msg) = inbox.pop_front() else {
                if eof {
                    self.fire(last, true)?;
                    return Ok(self.shutdown);
                }
                continue;
            };
            let method = msg.get("method").as_str().unwrap_or("");
            if method == "exit" {
                self.fire(last, true)?;
                return Ok(self.shutdown);
            }
            if method == "shutdown" {
                self.fire(last, true)?;
            }
            if let Some(d) = self.defer(&msg) {
                self.deferred.push(d);
                continue;
            }
            self.serve_one(&msg)?;
        }
    }

    /// Parses an incoming message into the inbox; a body that is not JSON
    /// is answered at once.
    fn take(&mut self, m: Incoming, inbox: &mut VecDeque<Json>) -> io::Result<()> {
        match m {
            Incoming::Err(e) => Err(e),
            Incoming::Msg(body) => {
                match parse(&body) {
                    Ok(m) => inbox.push_back(m),
                    Err(e) => self.send(&obj([
                        ("jsonrpc", "2.0".into()),
                        ("id", Json::Null),
                        (
                            "error",
                            obj([("code", (-32700).into()), ("message", e.into())]),
                        ),
                    ]))?,
                }
                Ok(())
            }
        }
    }

    /// Answers the requests `$/cancelRequest` names, among the messages
    /// waiting and the deferred ones, without doing their work, and drops
    /// the cancellations.
    fn cancel(&mut self, inbox: &mut VecDeque<Json>) -> io::Result<()> {
        let ids: Vec<Json> = inbox
            .iter()
            .filter(|m| m.get("method").as_str() == Some("$/cancelRequest"))
            .map(|m| m.at(&["params", "id"]).clone())
            .collect();
        if ids.is_empty() {
            return Ok(());
        }
        inbox.retain(|m| m.get("method").as_str() != Some("$/cancelRequest"));
        for id in ids {
            let waiting = |m: &Json| !m.get("method").is_null() && *m.get("id") == id;
            if let Some(i) = inbox.iter().position(waiting) {
                inbox.remove(i);
                self.reply_error(&id, REQUEST_CANCELLED, "the request was cancelled")?;
            } else if let Some(i) = self.deferred.iter().position(|d| waiting(&d.msg)) {
                self.deferred.remove(i);
                self.reply_error(&id, REQUEST_CANCELLED, "the request was cancelled")?;
            }
        }
        Ok(())
    }

    /// The request to hold back until the client is quiet, if `msg` is one.
    fn defer(&mut self, msg: &Json) -> Option<Deferred> {
        let method = msg.get("method").as_str()?;
        if msg.get("id").is_null() || !DEFERRED.contains(&method) || self.shutdown {
            return None;
        }
        let uri = msg.at(&["params", "textDocument", "uri"]).as_str()?;
        Some(Deferred {
            root: self.root_of(&name_of_uri(uri)),
            seen: self.changes,
            at: Instant::now(),
            msg: msg.clone(),
        })
    }

    /// When the next timer is due: a program's diagnostics after the
    /// debounce, the deferred requests after the idle time.
    fn deadline(&self, last: Instant) -> Option<Instant> {
        let diags = self
            .pending
            .values()
            .map(|(_, at)| *at + self.config.debounce)
            .min();
        let idle = self.config.idle;
        let requests = self
            .deferred
            .iter()
            .map(|d| d.at)
            .min()
            .map(|first| (last + idle).min(first + idle * MAX_WAIT));
        [diags, requests].into_iter().flatten().min()
    }

    /// Does what is due: the programs whose debounce has passed are
    /// compiled and published, the deferred requests served. `all` does
    /// everything now (before `shutdown`, `exit` and the end of the input).
    fn fire(&mut self, last: Instant, all: bool) -> io::Result<()> {
        let now = Instant::now();
        let due: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, (_, at))| all || now >= *at + self.config.debounce)
            .map(|(root, _)| root.clone())
            .collect();
        for root in due {
            if let Some((uri, _)) = self.pending.remove(&root) {
                self.publish_guarded(&uri)?;
            }
        }
        let idle = self.config.idle;
        let waited = |d: &Deferred| all || now >= (last + idle).min(d.at + idle * MAX_WAIT);
        if self.deferred.iter().any(waited) {
            for d in std::mem::take(&mut self.deferred) {
                if !all && !waited(&d) {
                    self.deferred.push(d);
                } else {
                    self.serve_deferred(d)?;
                }
            }
        }
        Ok(())
    }

    fn serve_deferred(&mut self, d: Deferred) -> io::Result<()> {
        if self.is_stale(&d.root, d.seen) {
            let id = d.msg.get("id").clone();
            return self.reply_error(&id, CONTENT_MODIFIED, "the document changed; ask again");
        }
        self.serve_one(&d.msg)
    }

    /// Serves one message, and survives its panic.
    fn serve_one(&mut self, msg: &Json) -> io::Result<()> {
        let method = msg.get("method").as_str().unwrap_or("").to_string();
        let r = catch_unwind(AssertUnwindSafe(|| {
            if let Some(hook) = &self.config.hook {
                hook(&method);
            }
            self.handle(msg)
        }));
        match r {
            Ok(r) => r,
            Err(p) => {
                self.log_panic(&format!("`{method}`"), &crate::server::panic_text(&*p))?;
                let id = msg.get("id");
                if id.is_null() {
                    Ok(())
                } else {
                    self.reply_error(id, -32603, "internal error in the OverRust language server")
                }
            }
        }
    }

    /// Compiles the program of `uri` and publishes its diagnostics, and
    /// survives a panic in the compiler: the diagnostics stay as they were.
    fn publish_guarded(&mut self, uri: &str) -> io::Result<()> {
        let r = catch_unwind(AssertUnwindSafe(|| {
            if let Some(hook) = &self.config.hook {
                hook("publishDiagnostics");
            }
            self.publish(uri)
        }));
        match r {
            Ok(r) => r,
            Err(p) => self.log_panic("the diagnostics", &crate::server::panic_text(&*p)),
        }
    }

    /// Reports a panic to the client's log (and to standard error).
    fn log_panic(&mut self, what: &str, why: &str) -> io::Result<()> {
        let text = format!("overrust: internal error in {what}: {why}");
        eprintln!("{text}");
        self.notify(
            "window/logMessage",
            obj([("type", 1u32.into()), ("message", text.into())]),
        )
    }

    /// Whether a change to the program of `root` came after `seen`.
    fn is_stale(&self, root: &str, seen: u64) -> bool {
        self.touched_all > seen || self.touched.get(root).is_some_and(|&t| t > seen)
    }

    /// Notes that the program of `name` changed.
    pub(crate) fn touch(&mut self, name: &str) {
        self.changes += 1;
        let root = self.root_of(name);
        self.touched.insert(root, self.changes);
    }

    /// Asks for the diagnostics of the program of `uri` after the debounce.
    pub(crate) fn schedule(&mut self, uri: &str) {
        let root = self.root_of(&name_of_uri(uri));
        self.pending.insert(root, (uri.to_string(), Instant::now()));
    }

    /// Forgets a wait for diagnostics that are about to be published.
    pub(crate) fn unschedule(&mut self, uri: &str) {
        let root = self.root_of(&name_of_uri(uri));
        self.pending.remove(&root);
    }
}
