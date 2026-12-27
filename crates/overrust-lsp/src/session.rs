//! The server's main loop: what arrives, in what order it is served, and
//! what a panic costs.
//!
//! One thread reads the client's messages; this loop serves them one at a
//! time. Between messages it looks at everything that has arrived, so that
//!
//! * a request the client has cancelled is answered without being started;
//! * a document change is applied at once, but the compile for its
//!   diagnostics waits until the client has been quiet for the debounce
//!   time, so a burst of keystrokes costs one compile; the exception is the
//!   change that follows a pause as long as the debounce (see
//!   `Server::leads`): it is compiled at once, so an isolated edit is
//!   answered in the time of one compile, and a burst costs one more when
//!   a compile is faster than the debounce;
//! * a request for the whole document (semantic tokens, hints, folding)
//!   waits for a quiet moment too, and is dropped as stale when a change to
//!   its program arrived in the meantime: the client asks again.
//!
//! A bug in one request must not end the editing session. Every request,
//! and every compile for diagnostics, runs under `catch_unwind`: a panic is
//! logged, the request answered with an error, and the server goes on. That
//! needs a build that unwinds, which is why the release profile does not
//! use `panic = "abort"`.

use crate::server::{
    CONTENT_MODIFIED, DEFERRED, Deferred, Incoming, REQUEST_CANCELLED, Server, name_of_uri,
};
use overrust_json::{Json, obj, parse};
use std::collections::VecDeque;
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Instant;

/// The longest a whole-document request waits for quiet, in idle times:
/// a client that never pauses still gets its answers.
const MAX_WAIT: u32 = 10;

/// Sizes of a document's text (bytes) up to which the debounce is a quarter
/// and a half of the configured one.
const SMALL: usize = 32 << 10;
const MEDIUM: usize = 96 << 10;
/// The least debounce of a program larger than that.
const LARGE_FLOOR: std::time::Duration = std::time::Duration::from_millis(100);

impl<W: Write> Server<W> {
    /// Serves the messages of `rx` until `exit` or the end of the input.
    /// Returns whether `shutdown` came first.
    pub(crate) fn serve(&mut self, rx: &Receiver<Incoming>) -> io::Result<bool> {
        match self.serve_loop(rx) {
            // The client has left: a pipe it closed before the last reply
            // was read is the ordinary end of a session that was shut down.
            Err(_) if self.shutdown => Ok(true),
            r => r,
        }
    }

    fn serve_loop(&mut self, rx: &Receiver<Incoming>) -> io::Result<bool> {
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
                    return Ok(self.leave());
                }
                continue;
            };
            let method = msg.get("method").as_str().unwrap_or("");
            if method == "exit" {
                return Ok(self.leave());
            }
            if method == "textDocument/didChange" && superseded(&msg, &inbox) {
                continue;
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

    /// Ends the session: what waits for a quiet moment is dropped, not
    /// compiled for a client that has gone.
    fn leave(&mut self) -> bool {
        self.pending.clear();
        self.deferred.clear();
        self.shutdown
    }

    /// Parses an incoming message into the inbox; a body that is not JSON
    /// is answered at once.
    fn take(&mut self, m: Incoming, inbox: &mut VecDeque<Json>) -> io::Result<()> {
        match m {
            Incoming::Err(e) => Err(e),
            Incoming::Msg(body) => {
                let started = Instant::now();
                let parsed = parse(&body);
                crate::server::trace("json", started);
                match parsed {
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
            // A cancellation names a request; without an id it names none
            // (and must not match a notification, which has no id either).
            .filter(|id| !id.is_null())
            .collect();
        let any = inbox
            .iter()
            .any(|m| m.get("method").as_str() == Some("$/cancelRequest"));
        if !any {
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
        let diags = self.pending.values().map(|(_, at)| *at).min();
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
            .filter(|(_, (_, at))| all || now >= *at)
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
        if method == "textDocument/didOpen" || method == "textDocument/didChange" {
            return self.serve_document(msg, &method);
        }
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

    /// `didOpen` and `didChange`: the text is stored first, on its own, so
    /// that a failure while compiling can never lose what the user typed.
    fn serve_document(&mut self, msg: &Json, method: &str) -> io::Result<()> {
        let started = Instant::now();
        let stored = catch_unwind(AssertUnwindSafe(|| self.store_doc(msg)));
        crate::server::trace("store", started);
        let uri = match stored {
            Ok(u) => u,
            Err(p) => {
                return self.log_panic(&format!("`{method}`"), &crate::server::panic_text(&*p));
            }
        };
        let opened = method == "textDocument/didOpen";
        let r = catch_unwind(AssertUnwindSafe(|| {
            if let Some(hook) = &self.config.hook {
                hook(method);
            }
            self.after_doc(opened, &uri)
        }));
        match r {
            Ok(r) => r,
            Err(p) => {
                self.log_panic(&format!("`{method}`"), &crate::server::panic_text(&*p))?;
                self.publish_failure(&uri)
            }
        }
    }

    /// Compiles the program of `uri` and publishes its diagnostics, and
    /// survives a panic in the compiler: the diagnostics stay as they were.
    pub(crate) fn publish_guarded(&mut self, uri: &str) -> io::Result<()> {
        let started = Instant::now();
        let r = self.publish_caught(uri);
        let root = self.root_of(&crate::server::name_of_uri(uri));
        self.lead_cost.insert(root, started.elapsed());
        r
    }

    fn publish_caught(&mut self, uri: &str) -> io::Result<()> {
        let r = catch_unwind(AssertUnwindSafe(|| {
            if let Some(hook) = &self.config.hook {
                hook("publishDiagnostics");
            }
            self.publish(uri)
        }));
        match r {
            Ok(r) => r,
            Err(p) => {
                self.log_panic("the diagnostics", &crate::server::panic_text(&*p))?;
                self.publish_failure(uri)
            }
        }
    }

    /// Replaces a document's diagnostics, which could not be computed, with
    /// one that says so: stale ones would pass for the program's own.
    fn publish_failure(&mut self, uri: &str) -> io::Result<()> {
        let zero = obj([("line", 0u32.into()), ("character", 0u32.into())]);
        let d = obj([
            ("range", obj([("start", zero.clone()), ("end", zero)])),
            ("severity", 2u32.into()),
            ("code", "internal".into()),
            ("source", "overrust".into()),
            (
                "message",
                "the compiler failed on this program (an internal error); its diagnostics \
                 are not available until the next change"
                    .into(),
            ),
        ]);
        // The other files of the program lose theirs too, and the document is
        // recorded so that the next compile that succeeds replaces it.
        self.sent += 1;
        let root = self.root_of(&crate::server::name_of_uri(uri));
        let mut all = self.published.remove(&root).unwrap_or_default();
        for u in all.iter().filter(|u| u.as_str() != uri) {
            if self.speaks_for_itself(&name_of_uri(u), &root) {
                continue;
            }
            self.notify(
                "textDocument/publishDiagnostics",
                obj([
                    ("uri", u.as_str().into()),
                    ("diagnostics", Json::Arr(Vec::new())),
                ]),
            )?;
        }
        if !all.iter().any(|u| u == uri) {
            all.push(uri.to_string());
        }
        self.published.insert(root, all);
        self.notify(
            "textDocument/publishDiagnostics",
            obj([("uri", uri.into()), ("diagnostics", Json::Arr(vec![d]))]),
        )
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

    /// Notes that the program of `uri` is being edited now.
    pub(crate) fn note_edit(&mut self, uri: &str) {
        let root = self.root_of(&name_of_uri(uri));
        self.last_edit.insert(root, Instant::now());
    }

    /// Whether a change to `uri` comes after a pause as long as the debounce,
    /// which is to say that it starts a burst of typing instead of continuing
    /// one. Its diagnostics need not wait: a program typed into without a
    /// pause pays for one more check at most (the change that starts the
    /// burst), and an isolated edit pays for the same one check as before,
    /// without the wait. That holds while a check is faster than the
    /// debounce: after one that is not, nothing leads until a check is
    /// (see `lead_cost`, the cost of the last check), and a burst costs the checks the debounce always
    /// cost. Relies on the single-threaded loop: the pause is stamped here,
    /// and again when the immediate check has ended. Notes the edit.
    pub(crate) fn leads(&mut self, uri: &str) -> bool {
        if self.shutdown {
            return false;
        }
        let name = name_of_uri(uri);
        let root = self.root_of(&name);
        let now = Instant::now();
        let debounce = self.debounce_for(&name);
        let slow = self.lead_cost.get(&root).is_some_and(|c| *c >= debounce);
        self.last_edit
            .insert(root, now)
            .is_some_and(|t| now.duration_since(t) >= debounce)
            && !slow
    }

    /// Asks for the diagnostics of the program of `uri` after the debounce.
    pub(crate) fn schedule(&mut self, uri: &str) {
        if self.shutdown {
            return;
        }
        let root = self.root_of(&name_of_uri(uri));
        let wait = self.debounce_for(&name_of_uri(uri));
        self.pending
            .insert(root, (uri.to_string(), Instant::now() + wait));
    }

    /// How long to wait for the typing to pause before compiling the program
    /// of `name`. A compile takes time in proportion to the whole program
    /// (as of its last compile; the document's own size before the first),
    /// so a small program is compiled sooner. A large one waits at least
    /// `LARGE_FLOOR`, so a typist does not start a compile of 40 ms or
    /// more at every pause. Syntax errors do not wait at all (see
    /// `publish_syntax`).
    fn debounce_for(&self, name: &str) -> std::time::Duration {
        let root = self.root_of(name);
        let len = self
            .sizes
            .borrow()
            .get(&root)
            .copied()
            .or_else(|| self.docs.get(name).map(|d| d.text.len()))
            .unwrap_or(0);
        let full = self.config.debounce;
        if len <= SMALL {
            full / 4
        } else if len <= MEDIUM {
            full / 2
        } else {
            full.max(LARGE_FLOOR)
        }
    }

    /// Forgets a wait for diagnostics that are about to be published.
    pub(crate) fn unschedule(&mut self, uri: &str) {
        let root = self.root_of(&name_of_uri(uri));
        self.pending.remove(&root);
    }
}

/// Whether a later `didChange` of the same document in `inbox` replaces its
/// whole text, so that this one need not be applied or compiled. Only
/// notifications may lie between them: a request there must be answered on
/// the text this change leaves.
fn superseded(msg: &Json, inbox: &VecDeque<Json>) -> bool {
    let Some(uri) = msg.at(&["params", "textDocument", "uri"]).as_str() else {
        return false;
    };
    for m in inbox {
        // A request in between sees the document as this change leaves it.
        if !m.get("id").is_null() {
            return false;
        }
        if m.get("method").as_str() == Some("textDocument/didChange")
            && m.at(&["params", "textDocument", "uri"]).as_str() == Some(uri)
            && m.at(&["params", "contentChanges"])
                .as_arr()
                .iter()
                .any(|c| c.get("range").is_null() && c.get("text").as_str().is_some())
        {
            return true;
        }
    }
    false
}
