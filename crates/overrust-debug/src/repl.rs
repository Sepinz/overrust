//! A command-line debugger: commands in, text out. Interactive at a
//! terminal, and scriptable (`--commands FILE`, or commands on standard
//! input), so a session can be written down, replayed and checked.
//!
//! Commands (each has a short form):
//!
//! ```text
//! break FILE:LINE [if COND]   b      set a breakpoint (FILE: optional)
//! log FILE:LINE MESSAGE              a logpoint: print MESSAGE ({expr}s)
//! delete [FILE:LINE]          d      remove breakpoints
//! watch EXPR                  w      stop when the variable changes
//! catch KIND... | none               exception stops (action-limit,
//!                                    call-depth, assert, log)
//! run | continue              c      run to the next stop
//! next                        n      the next line, over calls
//! step                        s      the next line, into calls
//! finish                      f      out of the current function
//! back                               the previous line (replay)
//! rc                                 back to the previous breakpoint hit
//! goto N                             to the Nth action of the run
//! restart                            from the start
//! print EXPR                  p      evaluate (locals, globals, players[k].v)
//! set NAME = EXPR                    change a variable (kept in replays)
//! locals | globals | event | action  a scope's variables
//! stack                       bt     the call stack
//! threads                            the threads and what they wait for
//! effects [N]                        the last N things done to the game
//! list                        l      the source around the stop
//! quit                        q
//! ```

use crate::engine::{
    BreakpointSpec, Event, Exception, Query, Reason, Reply, Resume, Stopped, VarOut,
};
use crate::map::DebugMap;
use crate::session::Session;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

/// A run with no stop for this long is reported as still running.
const WAIT: Duration = Duration::from_secs(60);

pub struct Repl {
    s: Session,
    ev: Receiver<Event>,
    map: Arc<DebugMap>,
    /// Breakpoints by file: (line, spec).
    bps: BTreeMap<String, Vec<BreakpointSpec>>,
    stop: Option<Stopped>,
    ended: bool,
    started: bool,
    watches: Vec<(overrust_workshop::sim::debug::VarRef, String)>,
}

impl Repl {
    pub fn new(s: Session, ev: Receiver<Event>, map: Arc<DebugMap>) -> Repl {
        Repl {
            s,
            ev,
            map,
            bps: BTreeMap::new(),
            stop: None,
            ended: false,
            started: false,
            watches: Vec::new(),
        }
    }

    /// The file a breakpoint names, or the main one.
    fn file_line(&self, arg: &str) -> Result<(String, u32), String> {
        let (file, line) = match arg.rsplit_once(':') {
            Some((f, l)) if !f.is_empty() => (f.to_string(), l),
            _ => (self.map.files.first().cloned().unwrap_or_default(), arg),
        };
        let line = line
            .trim()
            .parse()
            .map_err(|_| format!("`{arg}` is not a line (FILE:LINE or LINE)"))?;
        Ok((file, line))
    }

    /// Runs one command; the text it prints. `None`: quit.
    pub fn command(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return Some(String::new());
        }
        let (cmd, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let r = match cmd {
            "q" | "quit" | "exit" => return None,
            "b" | "break" => self.brk(rest, None),
            "log" => match rest.split_once(char::is_whitespace) {
                Some((at, msg)) => self.brk(at, Some(msg.trim().to_string())),
                None => Err("log FILE:LINE MESSAGE".into()),
            },
            "d" | "delete" => self.delete(rest),
            "w" | "watch" => self.watch(rest),
            "catch" => self.catch(rest),
            "r" | "run" | "c" | "continue" => self.go(Resume::Continue),
            "n" | "next" => self.go(Resume::Next),
            "s" | "step" => self.go(Resume::StepIn),
            "f" | "finish" => self.go(Resume::StepOut),
            "back" => self.go(Resume::StepBack),
            "rc" => self.go(Resume::ReverseContinue),
            "restart" => self.go(Resume::Restart),
            "goto" => match rest.parse() {
                Ok(n) => self.go(Resume::Goto(n)),
                Err(_) => Err("goto N: the Nth action of the run".into()),
            },
            "p" | "print" => self.print(rest),
            "set" => self.set(rest),
            "locals" | "globals" | "event" | "action" | "players" => self.scope(cmd),
            "bt" | "stack" | "where" => self.stack(),
            "threads" => self.threads(),
            "effects" => self.effects(rest),
            "l" | "list" => self.list(),
            "h" | "help" => Ok(HELP.to_string()),
            _ => Err(format!("unknown command `{cmd}` (try `help`)")),
        };
        Some(match r {
            Ok(t) => t,
            Err(e) => format!("error: {e}\n"),
        })
    }

    fn brk(&mut self, at: &str, log: Option<String>) -> Result<String, String> {
        let (at, cond) = match at.split_once(" if ") {
            Some((a, c)) => (a.trim(), Some(c.trim().to_string())),
            None => (at, None),
        };
        let (file, line) = self.file_line(at)?;
        let list = self.bps.entry(file.clone()).or_default();
        list.retain(|b| b.line != line);
        list.push(BreakpointSpec {
            line,
            condition: cond,
            hit_condition: None,
            log_message: log,
        });
        let specs = list.clone();
        let out = self.s.set_breakpoints(&file, specs);
        let b = out.last().ok_or("no breakpoint")?;
        let base = file.rsplit(['/', '\\']).next().unwrap_or(&file);
        if !b.verified {
            return Err(b.message.clone().unwrap_or_default());
        }
        let mut t = format!("breakpoint {} at {base}:{}", b.id, b.line);
        if let Some(m) = &b.message {
            let _ = write!(t, " ({m})");
        }
        t.push('\n');
        Ok(t)
    }

    fn delete(&mut self, at: &str) -> Result<String, String> {
        if at.is_empty() {
            let files: Vec<String> = self.bps.keys().cloned().collect();
            for f in files {
                self.s.set_breakpoints(&f, Vec::new());
            }
            self.bps.clear();
            return Ok("all breakpoints deleted\n".into());
        }
        let (file, line) = self.file_line(at)?;
        let list = self.bps.entry(file.clone()).or_default();
        list.retain(|b| b.line != line);
        let specs = list.clone();
        self.s.set_breakpoints(&file, specs);
        Ok(format!("deleted {at}\n"))
    }

    fn watch(&mut self, text: &str) -> Result<String, String> {
        match self.s.query(Query::WatchExpr {
            text: text.to_string(),
            frame: None,
        }) {
            Reply::Watch(Some(w)) => {
                self.watches.push(w);
                self.s.set_watches(self.watches.clone());
                Ok(format!("watching {text}\n"))
            }
            Reply::Error(e) => Err(e),
            _ => Err(format!("`{text}` names no variable to watch")),
        }
    }

    fn catch(&mut self, kinds: &str) -> Result<String, String> {
        if kinds == "none" {
            self.s.set_exceptions(Vec::new());
            return Ok("no exception stops\n".into());
        }
        let mut on = Vec::new();
        for k in kinds.split_whitespace() {
            on.push(Exception::from_id(k).ok_or_else(|| {
                format!("`{k}`: the kinds are action-limit, call-depth, assert, log")
            })?);
        }
        self.s.set_exceptions(on);
        Ok(format!("stopping on: {kinds}\n"))
    }

    fn go(&mut self, how: Resume) -> Result<String, String> {
        if !self.started {
            self.started = true;
            if how == Resume::Continue {
                self.s.begin();
                return Ok(self.wait());
            }
            // A step or a goto before the run: from its first action.
            self.s.begin_at_entry();
            let first = self.wait();
            if self.stop.is_none() {
                return Ok(first);
            }
        }
        if self.ended
            && !matches!(
                how,
                Resume::Restart | Resume::StepBack | Resume::ReverseContinue | Resume::Goto(_)
            )
        {
            return Err("the run has ended (restart, back, rc and goto still work)".into());
        }
        self.ended = false;
        self.s.resume(how);
        Ok(self.wait())
    }

    /// Waits for the next stop or the end; what happened.
    fn wait(&mut self) -> String {
        let mut out = String::new();
        loop {
            match self.ev.recv_timeout(WAIT) {
                Ok(Event::Output(o)) => out.push_str(&o),
                Ok(Event::Thread { .. }) => {}
                Ok(Event::Stopped(s)) => {
                    out.push_str(&describe(&s));
                    self.stop = Some(s);
                    return out;
                }
                Ok(Event::Ended(e)) => {
                    self.ended = true;
                    self.stop = None;
                    let how = e.stop.unwrap_or_else(|| {
                        format!(
                            "the run ended at {:.2} s",
                            f64::from(e.tick) * overrust_workshop::sim::TICK
                        )
                    });
                    let _ = writeln!(out, "{how} ({} actions)", e.actions);
                    return out;
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.s.pause();
                }
                Err(RecvTimeoutError::Disconnected) => {
                    out.push_str("the session has ended\n");
                    return out;
                }
            }
        }
    }

    fn thread(&self) -> Result<u32, String> {
        self.stop
            .as_ref()
            .map(|s| s.thread)
            .ok_or_else(|| "the program is not stopped".into())
    }

    fn print(&mut self, text: &str) -> Result<String, String> {
        self.thread()?;
        match self.s.query(Query::Evaluate {
            text: text.to_string(),
            frame: None,
        }) {
            Reply::Value(v) => {
                let mut t = format!("{} = {}\n", text, v.value);
                if v.reference > 0 {
                    t.push_str(&self.children(v.reference, 1));
                }
                Ok(t)
            }
            Reply::Error(e) => Err(e),
            _ => Err("no value".into()),
        }
    }

    fn set(&mut self, text: &str) -> Result<String, String> {
        let (name, value) = text.split_once('=').ok_or("set NAME = EXPR")?;
        let (name, value) = (name.trim(), value.trim());
        let thread = self.thread()?;
        // The variable is in Locals, Globals or a player's variables.
        let Reply::Stack(frames) = self.s.query(Query::Stack { thread }) else {
            return Err("no stack".into());
        };
        let frame = frames.first().ok_or("no frame")?.id;
        let Reply::Scopes(scopes) = self.s.query(Query::Scopes { frame }) else {
            return Err("no scopes".into());
        };
        for sc in scopes.iter().filter(|s| s.name != "Players") {
            if let Reply::Value(v) = self.s.query(Query::SetVariable {
                reference: sc.reference,
                name: name.to_string(),
                value: value.to_string(),
            }) {
                return Ok(format!("{name} = {}\n", v.value));
            }
        }
        Err(format!("`{name}` is not a variable here that can be set"))
    }

    fn scope_vars(&mut self, name: &str) -> Result<Vec<VarOut>, String> {
        let thread = self.thread()?;
        let Reply::Stack(frames) = self.s.query(Query::Stack { thread }) else {
            return Err("no stack".into());
        };
        let frame = frames.first().ok_or("no frame")?.id;
        let Reply::Scopes(scopes) = self.s.query(Query::Scopes { frame }) else {
            return Err("no scopes".into());
        };
        let want = match name {
            "locals" => "Locals",
            "globals" => "Globals",
            "event" => "Event",
            "action" => "Action",
            _ => "Players",
        };
        let Some(sc) = scopes.iter().find(|s| s.name == want) else {
            return Ok(Vec::new());
        };
        match self.s.query(Query::Variables {
            reference: sc.reference,
        }) {
            Reply::Variables(v) => Ok(v),
            Reply::Error(e) => Err(e),
            _ => Ok(Vec::new()),
        }
    }

    fn scope(&mut self, name: &str) -> Result<String, String> {
        let vars = self.scope_vars(name)?;
        if vars.is_empty() {
            return Ok(format!("(no {name})\n"));
        }
        let mut t = String::new();
        for v in &vars {
            let _ = writeln!(t, "{} = {}", v.name, v.value);
            if v.reference > 0 && name == "players" {
                t.push_str(&self.children(v.reference, 1));
            }
        }
        Ok(t)
    }

    fn children(&mut self, reference: u32, depth: usize) -> String {
        let mut t = String::new();
        if let Reply::Variables(vs) = self.s.query(Query::Variables { reference }) {
            for v in vs.iter().take(32) {
                let _ = writeln!(t, "{}{} = {}", "  ".repeat(depth), v.name, v.value);
                if v.reference > 0 && depth < 3 {
                    t.push_str(&self.children(v.reference, depth + 1));
                }
            }
            if vs.len() > 32 {
                let _ = writeln!(t, "{}... {} more", "  ".repeat(depth), vs.len() - 32);
            }
        }
        t
    }

    fn stack(&mut self) -> Result<String, String> {
        let thread = self.thread()?;
        match self.s.query(Query::Stack { thread }) {
            Reply::Stack(frames) => {
                let mut t = String::new();
                for (i, f) in frames.iter().enumerate() {
                    let at =
                        f.at.as_ref()
                            .map(|a| {
                                let base = a.file.rsplit(['/', '\\']).next().unwrap_or(&a.file);
                                format!("{base}:{}", a.line)
                            })
                            .unwrap_or_else(|| "(no source)".into());
                    let _ = writeln!(t, "#{i} {} at {at}", f.name);
                }
                Ok(t)
            }
            Reply::Error(e) => Err(e),
            _ => Err("no stack".into()),
        }
    }

    fn threads(&mut self) -> Result<String, String> {
        match self.s.query(Query::Threads) {
            Reply::Threads(ts) => {
                let mut t = String::new();
                for th in ts {
                    let mark = if self.stop.as_ref().is_some_and(|s| s.thread == th.id) {
                        "*"
                    } else {
                        " "
                    };
                    let _ = writeln!(t, "{mark}{} {} ({})", th.id, th.name, th.state);
                }
                Ok(t)
            }
            Reply::Error(e) => Err(e),
            _ => Err("no threads".into()),
        }
    }

    fn effects(&mut self, n: &str) -> Result<String, String> {
        let last = n.parse().unwrap_or(10);
        match self.s.query(Query::Effects { last }) {
            Reply::Effects(e) if e.is_empty() => Ok("nothing yet\n".into()),
            Reply::Effects(e) => Ok(e.join("\n") + "\n"),
            Reply::Error(e) => Err(e),
            _ => Err("no effects".into()),
        }
    }

    fn list(&mut self) -> Result<String, String> {
        let at = self
            .stop
            .as_ref()
            .and_then(|s| s.at.clone())
            .ok_or("the program is not stopped on a source line")?;
        let file = self
            .map
            .file_index(&at.file)
            .ok_or("the file is not part of the program")?;
        let mut t = String::new();
        for l in at.line.saturating_sub(4).max(1)..=at.line + 4 {
            let text = self.map.line_text(file, l);
            if text.is_empty() && l > at.line {
                break;
            }
            let mark = if l == at.line { ">" } else { " " };
            let _ = writeln!(t, "{mark}{l:>5}  {text}");
        }
        Ok(t)
    }

    /// Ends the session.
    pub fn close(self) {
        self.s.halt();
    }
}

/// `stopped at main.ovr:12 (breakpoint 1), 0.50 s, action 123: Set ...`.
pub fn describe(s: &Stopped) -> String {
    let why = match &s.reason {
        Reason::Entry => "at the start".to_string(),
        Reason::Breakpoint(ids) if ids.is_empty() => "at a breakpoint".to_string(),
        Reason::Breakpoint(ids) => {
            let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
            format!("breakpoint {}", ids.join(", "))
        }
        Reason::Step => "step".into(),
        Reason::Pause => "paused".into(),
        Reason::Goto => "goto".into(),
        Reason::Watch { name, old, new, by } => match by {
            Some(at) => format!("{name} changed at {at}: {old} -> {new}"),
            None => format!("{name} changed: {old} -> {new}"),
        },
        Reason::Exception(e, msg) => format!("{}: {msg}", e.label()),
    };
    let at =
        s.at.as_ref()
            .map(|a| {
                let base = a.file.rsplit(['/', '\\']).next().unwrap_or(&a.file);
                format!("{base}:{}", a.line)
            })
            .unwrap_or_else(|| "(no source)".into());
    format!(
        "stopped at {at} ({why}), {:.2} s, action {}\n  {}\n",
        f64::from(s.tick) * overrust_workshop::sim::TICK,
        s.actions,
        s.text
    )
}

const HELP: &str = "\
break FILE:LINE [if COND]  (b)   log FILE:LINE MESSAGE   delete [FILE:LINE]  (d)
watch EXPR  (w)   catch KIND... | none   (action-limit call-depth assert log)
run | continue  (c)   next  (n)   step  (s)   finish  (f)
back   rc (reverse continue)   goto N   restart
print EXPR  (p)   set NAME = EXPR   locals   globals   event   action   players
stack  (bt)   threads   effects [N]   list  (l)   quit  (q)
";
