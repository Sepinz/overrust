//! Execution traces: what a whole run did, action by action, in source
//! terms, with the variable changes between them.
//!
//! The recorder is an [`Observer`] on an ordinary run, so the trace is of
//! exactly the run `simulate` and `test` make (the observer changes
//! nothing: `differential.rs::watching_a_run_changes_nothing`). Entries are
//! a few machine words each (names are looked up when printed), the
//! number kept is bounded (`limit`), and the summary counts every action
//! whatever the filters and the limit keep.

use crate::engine::Launch;
use crate::map::{DebugMap, Loc};
use overrust_lsp::json::{Json, obj};
use overrust_workshop::sim::debug::{
    Control, Observer, Parked, Paused, ThreadView, VarRef, observe,
};
use overrust_workshop::sim::{Outcome, Stop, TICK, Value};
use std::collections::HashMap;
use std::fmt::Write;

/// Entries kept unless asked otherwise.
pub const DEFAULT_LIMIT: usize = 100_000;

/// What to record.
#[derive(Clone, Debug)]
pub struct TraceOptions {
    /// Keep the actions of threads whose rule's name contains one of these
    /// (all when empty).
    pub rules: Vec<String>,
    /// Keep the actions with a frame on one of these lines: (file, line),
    /// the file compared loosely, as breakpoints compare it.
    pub lines: Vec<(String, u32)>,
    /// Keep the changes of these variables (`score`, `players.mine`);
    /// `*` for every variable. None when empty.
    pub vars: Vec<String>,
    /// Keep actions (else only variable changes and thread events).
    pub actions: bool,
    /// Evaluate each kept action's arguments.
    pub values: bool,
    /// From this tick on.
    pub from_tick: u32,
    /// At most this many entries.
    pub limit: usize,
}

impl Default for TraceOptions {
    fn default() -> Self {
        TraceOptions {
            rules: Vec::new(),
            lines: Vec::new(),
            vars: Vec::new(),
            actions: true,
            values: false,
            from_tick: 0,
            limit: DEFAULT_LIMIT,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Action {
        tick: u32,
        /// Actions run before it since the start.
        n: u64,
        thread: u32,
        /// Its chain in the map ([`crate::map::NO_CHAIN`]: no source).
        chain: u32,
        name: &'static str,
        args: Option<Vec<String>>,
    },
    Write {
        tick: u32,
        n: u64,
        var: VarRef,
        old: String,
        new: String,
    },
    Thread {
        tick: u32,
        thread: u32,
        started: bool,
    },
}

/// Counts over the whole run.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub actions: u64,
    pub ticks: u32,
    /// Actions per source line (the innermost frame), most first.
    pub lines: Vec<(Loc, u64)>,
    /// Actions per thread name, most first.
    pub threads: Vec<(String, u64)>,
    /// Changes per variable name, most first.
    pub writes: Vec<(String, u64)>,
    /// The busiest tick and its actions.
    pub busiest: (u32, u64),
    /// Actions with no source line.
    pub unmapped: u64,
}

pub struct Trace {
    pub entries: Vec<Entry>,
    /// More entries matched than were kept.
    pub truncated: bool,
    pub summary: Summary,
    pub threads: Vec<String>,
    pub outcome: Outcome,
}

struct Recorder<'a> {
    map: &'a DebugMap,
    prog: &'a overrust_workshop::Program,
    opts: &'a TraceOptions,
    /// Lines to keep, resolved: (file index, line).
    lines: Vec<(u32, u32)>,
    rule_ok: Vec<bool>,
    vars_all: bool,
    var_names: Vec<String>,
    entries: Vec<Entry>,
    truncated: bool,
    thread_ids: HashMap<(Option<usize>, usize, Option<u8>), u32>,
    thread_names: Vec<String>,
    by_chain: HashMap<u32, u64>,
    by_thread: Vec<u64>,
    by_var: HashMap<VarRef, u64>,
    actions: u64,
    tick: u32,
    tick_actions: u64,
    busiest: (u32, u64),
    started: Vec<bool>,
}

impl Recorder<'_> {
    fn push(&mut self, e: Entry) {
        if self.entries.len() < self.opts.limit {
            self.entries.push(e);
        } else {
            self.truncated = true;
        }
    }

    fn thread(&mut self, t: &ThreadView<'_>) -> u32 {
        let key = (t.rule, t.root, t.player);
        if let Some(&id) = self.thread_ids.get(&key) {
            return id;
        }
        let id = self.thread_names.len() as u32;
        let rule = t
            .rule
            .unwrap_or_else(|| self.map.lists.get(t.root).map_or(0, |l| l.rule));
        let name = self.map.rules.get(rule).cloned().unwrap_or_default();
        let base = match t.rule {
            Some(_) => format!("rule \"{name}\""),
            None => format!("started \"{name}\""),
        };
        self.thread_names.push(match t.player {
            Some(k) => format!("{base} [player {k}]"),
            None => base,
        });
        self.thread_ids.insert(key, id);
        self.by_thread.push(0);
        self.started.push(false);
        id
    }

    fn keeps_thread(&self, t: &ThreadView<'_>) -> bool {
        if self.opts.rules.is_empty() {
            return true;
        }
        let rule = t
            .rule
            .unwrap_or_else(|| self.map.lists.get(t.root).map_or(0, |l| l.rule));
        self.rule_ok.get(rule).copied().unwrap_or(false)
    }

    fn keeps_var(&self, v: VarRef) -> bool {
        self.vars_all || {
            let n = program_var_name(self.prog, v);
            let field = n.rsplit('.').next().unwrap_or(&n);
            self.var_names.iter().any(|w| *w == n || w == field)
        }
    }
}

impl Observer for Recorder<'_> {
    fn action(&mut self, p: &mut Paused<'_, '_>) -> Control {
        let (list, entry) = p.at();
        let chain = self.map.chain_id(list, entry);
        let t = p.thread();
        let id = self.thread(&t);
        self.actions += 1;
        self.tick_actions += 1;
        *self.by_chain.entry(chain).or_default() += 1;
        self.by_thread[id as usize] += 1;
        if !self.started[id as usize] {
            self.started[id as usize] = true;
            if p.tick() >= self.opts.from_tick && self.keeps_thread(&t) {
                self.push(Entry::Thread {
                    tick: p.tick(),
                    thread: id,
                    started: true,
                });
            }
        }
        if !self.opts.actions || p.tick() < self.opts.from_tick || !self.keeps_thread(&t) {
            return Control::Go;
        }
        if !self.lines.is_empty() {
            let c = self.map.chain(list, entry);
            if !c.iter().any(|l| self.lines.contains(&(l.file, l.line))) {
                return Control::Go;
            }
        }
        if self.entries.len() >= self.opts.limit {
            self.truncated = true;
            return Control::Go;
        }
        let args = self
            .opts
            .values
            .then(|| p.current().args.iter().map(|(_, v)| short(v)).collect());
        self.push(Entry::Action {
            tick: p.tick(),
            n: p.actions(),
            thread: id,
            chain,
            name: p.action_name(),
            args,
        });
        Control::Go
    }

    fn wrote(&mut self, var: VarRef, old: &Value, new: &Value) {
        *self.by_var.entry(var).or_default() += 1;
        if self.tick < self.opts.from_tick || self.opts.vars.is_empty() || !self.keeps_var(var) {
            return;
        }
        if self.entries.len() >= self.opts.limit {
            self.truncated = true;
            return;
        }
        self.push(Entry::Write {
            tick: self.tick,
            n: self.actions,
            var,
            old: short(old),
            new: short(new),
        });
    }

    fn parked(&mut self, t: &ThreadView<'_>, how: Parked) {
        if how == Parked::Finished {
            let id = self.thread(t);
            self.started[id as usize] = false;
            if self.tick >= self.opts.from_tick && self.keeps_thread(t) {
                self.push(Entry::Thread {
                    tick: self.tick,
                    thread: id,
                    started: false,
                });
            }
        }
    }

    fn tick(&mut self, tick: u32) {
        if self.tick_actions > self.busiest.1 {
            self.busiest = (self.tick, self.tick_actions);
        }
        self.tick = tick;
        self.tick_actions = 0;
    }
}

fn short(v: &Value) -> String {
    match v {
        Value::Array(a) if a.len() > 6 => format!("[{} elements]", a.len()),
        Value::Str(s) => format!("\"{s}\""),
        _ => v.to_string(),
    }
}

/// Runs a program, recording its trace.
pub fn record(launch: &Launch, opts: &TraceOptions) -> Trace {
    let map = &launch.map;
    let lines = opts
        .lines
        .iter()
        .filter_map(|(f, l)| Some((map.file_index(f)?, *l)))
        .collect();
    let rule_ok = map
        .rules
        .iter()
        .map(|r| opts.rules.iter().any(|w| r.contains(w.as_str())))
        .collect();
    let mut rec = Recorder {
        map,
        prog: &launch.prog,
        opts,
        lines,
        rule_ok,
        vars_all: opts.vars.iter().any(|v| v == "*"),
        var_names: opts.vars.clone(),
        entries: Vec::new(),
        truncated: false,
        thread_ids: HashMap::new(),
        thread_names: Vec::new(),
        by_chain: HashMap::new(),
        by_thread: Vec::new(),
        by_var: HashMap::new(),
        actions: 0,
        tick: 0,
        tick_actions: 0,
        busiest: (0, 0),
        started: Vec::new(),
    };
    let (outcome, ended) = observe(&launch.prog, &launch.cfg, launch.until, &mut rec);
    rec.tick(rec.tick);
    let ticks = ended
        .map(|t| t + 1)
        .or_else(|| outcome.stop.map(|s| s.tick() + 1))
        .unwrap_or(launch.cfg.ticks);
    let mut lines: HashMap<Loc, u64> = HashMap::new();
    let mut unmapped = 0;
    for (&c, &n) in &rec.by_chain {
        match map.chain_of(c).first() {
            Some(l) => {
                let key = Loc {
                    column: 0,
                    origin: 0,
                    item: 0,
                    ..*l
                };
                *lines.entry(key).or_default() += n;
            }
            None => unmapped += n,
        }
    }
    let mut lines: Vec<(Loc, u64)> = lines.into_iter().collect();
    lines.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then((a.0.file, a.0.line).cmp(&(b.0.file, b.0.line)))
    });
    let mut threads: Vec<(String, u64)> = rec
        .thread_names
        .iter()
        .cloned()
        .zip(rec.by_thread.iter().copied())
        .collect();
    threads.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let prog = &launch.prog;
    let mut writes: Vec<(String, u64)> = rec
        .by_var
        .iter()
        .map(|(v, n)| (program_var_name(prog, *v), *n))
        .collect();
    writes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Trace {
        summary: Summary {
            actions: rec.actions,
            ticks,
            lines,
            threads,
            writes,
            busiest: rec.busiest,
            unmapped,
        },
        entries: rec.entries,
        truncated: rec.truncated,
        threads: rec.thread_names,
        outcome,
    }
}

/// A variable's name in the program: `score`, `players[2].mine`.
pub fn program_var_name(prog: &overrust_workshop::Program, v: VarRef) -> String {
    match v {
        VarRef::Global(i) => prog
            .global_names
            .get(usize::from(i))
            .cloned()
            .flatten()
            .unwrap_or_else(|| format!("global {i}")),
        VarRef::Player(k, i) => {
            let n = prog
                .player_names
                .get(usize::from(i))
                .cloned()
                .flatten()
                .unwrap_or_else(|| format!("variable {i}"));
            format!("players[{k}].{n}")
        }
    }
}

fn seconds(tick: u32) -> f64 {
    f64::from(tick) * TICK
}

impl Trace {
    fn at(&self, map: &DebugMap, chain: u32) -> String {
        map.chain_of(chain)
            .first()
            .map(|l| map.describe(l))
            .unwrap_or_else(|| "(no source)".into())
    }

    /// One line per entry, then how the run ended.
    pub fn text(&self, launch: &Launch) -> String {
        let map = &launch.map;
        let mut out = String::new();
        for e in &self.entries {
            match e {
                Entry::Action {
                    tick,
                    n,
                    thread,
                    chain,
                    name,
                    args,
                } => {
                    let args = args
                        .as_ref()
                        .map(|a| format!("({})", a.join(", ")))
                        .unwrap_or_default();
                    let _ = writeln!(
                        out,
                        "{:>8.3} s  #{n:<7} {:<18} {}  {name}{args}",
                        seconds(*tick),
                        self.at(map, *chain),
                        self.threads[*thread as usize],
                    );
                }
                Entry::Write {
                    tick,
                    var,
                    old,
                    new,
                    ..
                } => {
                    let _ = writeln!(
                        out,
                        "{:>8.3} s  {:<8} {} = {new}   (was {old})",
                        seconds(*tick),
                        "",
                        program_var_name(&launch.prog, *var),
                    );
                }
                Entry::Thread {
                    tick,
                    thread,
                    started,
                } => {
                    let _ = writeln!(
                        out,
                        "{:>8.3} s  {:<8} {} {}",
                        seconds(*tick),
                        "",
                        if *started { "starts" } else { "ends" },
                        self.threads[*thread as usize],
                    );
                }
            }
        }
        if self.truncated {
            let _ = writeln!(
                out,
                "(the trace is cut at {} entries: narrow it with --rule, --line, --var or --from, or raise --limit)",
                self.entries.len()
            );
        }
        out.push_str(&self.ending());
        out
    }

    fn ending(&self) -> String {
        let s = &self.summary;
        let how = match self.outcome.stop {
            Some(Stop::ActionLimit { tick }) => format!(
                "the server would crash at {:.2} s: too many actions in one tick",
                seconds(tick)
            ),
            Some(Stop::WorkLimit { tick }) => format!(
                "the server would crash at {:.2} s: too much work in one tick",
                seconds(tick)
            ),
            Some(Stop::CallDepth { tick }) => {
                format!(
                    "subroutine calls nested too deeply at {:.2} s",
                    seconds(tick)
                )
            }
            Some(Stop::ResourceLimit { tick }) => format!(
                "the simulator's memory bound was reached at {:.2} s",
                seconds(tick)
            ),
            Some(Stop::Halted { tick }) => format!("stopped at {:.2} s", seconds(tick)),
            None => format!("ran {:.2} s", seconds(s.ticks)),
        };
        format!("{how}: {} actions\n", s.actions)
    }

    /// Where the work went.
    pub fn summary_text(&self, launch: &Launch, top: usize) -> String {
        let map = &launch.map;
        let s = &self.summary;
        let mut out = self.ending();
        let pct = |n: u64| 100.0 * n as f64 / s.actions.max(1) as f64;
        let _ = writeln!(
            out,
            "busiest tick: {:.2} s, {} actions",
            seconds(s.busiest.0),
            s.busiest.1
        );
        let _ = writeln!(out, "\nlines (actions run):");
        for (l, n) in s.lines.iter().take(top) {
            let text = map.line_text(l.file, l.line).trim();
            let _ = writeln!(
                out,
                "  {n:>9} {:>5.1}%  {:<18} {text}",
                pct(*n),
                map.describe(l)
            );
        }
        if s.unmapped > 0 {
            let _ = writeln!(
                out,
                "  {:>9} {:>5.1}%  (no source)",
                s.unmapped,
                pct(s.unmapped)
            );
        }
        let _ = writeln!(out, "\nthreads (actions run):");
        for (t, n) in s.threads.iter().take(top) {
            let _ = writeln!(out, "  {n:>9} {:>5.1}%  {t}", pct(*n));
        }
        if !s.writes.is_empty() {
            let _ = writeln!(out, "\nvariables (changes):");
            for (v, n) in s.writes.iter().take(top) {
                let _ = writeln!(out, "  {n:>9}  {v}");
            }
        }
        out
    }

    /// The trace as JSON: `{entries, truncated, summary, end, clipped}`.
    pub fn json(&self, launch: &Launch) -> Json {
        let map = &launch.map;
        let loc = |chain: u32| -> Json {
            match map.chain_of(chain).first() {
                Some(l) => obj([
                    ("file", map.files[l.file as usize].as_str().into()),
                    ("line", Json::Num(f64::from(l.line))),
                ]),
                None => Json::Null,
            }
        };
        let entries = self
            .entries
            .iter()
            .map(|e| match e {
                Entry::Action {
                    tick,
                    n,
                    thread,
                    chain,
                    name,
                    args,
                } => obj([
                    ("kind", "action".into()),
                    ("time", Json::Num(seconds(*tick))),
                    ("tick", Json::Num(f64::from(*tick))),
                    ("n", Json::Num(*n as f64)),
                    ("thread", self.threads[*thread as usize].as_str().into()),
                    ("at", loc(*chain)),
                    (
                        "frames",
                        Json::Arr(
                            map.chain_of(*chain)
                                .iter()
                                .map(|l| Json::Str(map.describe(l)))
                                .collect(),
                        ),
                    ),
                    ("action", (*name).into()),
                    (
                        "args",
                        args.as_ref().map_or(Json::Null, |a| {
                            Json::Arr(a.iter().map(|x| Json::Str(x.clone())).collect())
                        }),
                    ),
                ]),
                Entry::Write {
                    tick,
                    n,
                    var,
                    old,
                    new,
                } => obj([
                    ("kind", "write".into()),
                    ("time", Json::Num(seconds(*tick))),
                    ("tick", Json::Num(f64::from(*tick))),
                    ("n", Json::Num(*n as f64)),
                    ("var", Json::Str(program_var_name(&launch.prog, *var))),
                    ("old", old.as_str().into()),
                    ("new", new.as_str().into()),
                ]),
                Entry::Thread {
                    tick,
                    thread,
                    started,
                } => obj([
                    ("kind", if *started { "start" } else { "end" }.into()),
                    ("time", Json::Num(seconds(*tick))),
                    ("tick", Json::Num(f64::from(*tick))),
                    ("thread", self.threads[*thread as usize].as_str().into()),
                ]),
            })
            .collect();
        let s = &self.summary;
        let summary = obj([
            ("actions", Json::Num(s.actions as f64)),
            ("ticks", Json::Num(f64::from(s.ticks))),
            (
                "busiest",
                obj([
                    ("time", Json::Num(seconds(s.busiest.0))),
                    ("actions", Json::Num(s.busiest.1 as f64)),
                ]),
            ),
            (
                "lines",
                Json::Arr(
                    s.lines
                        .iter()
                        .take(50)
                        .map(|(l, n)| {
                            obj([
                                ("file", map.files[l.file as usize].as_str().into()),
                                ("line", Json::Num(f64::from(l.line))),
                                ("actions", Json::Num(*n as f64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "threads",
                Json::Arr(
                    s.threads
                        .iter()
                        .map(|(t, n)| {
                            obj([
                                ("thread", t.as_str().into()),
                                ("actions", Json::Num(*n as f64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "writes",
                Json::Arr(
                    s.writes
                        .iter()
                        .take(50)
                        .map(|(v, n)| {
                            obj([
                                ("var", v.as_str().into()),
                                ("changes", Json::Num(*n as f64)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]);
        obj([
            ("entries", Json::Arr(entries)),
            ("truncated", Json::Bool(self.truncated)),
            ("summary", summary),
            ("end", self.ending().trim_end().into()),
            ("clipped", self.clipped(&launch.cfg)),
        ])
    }

    /// Whether a simulator cap cut the run short (`sim/clip.rs`), as the
    /// `clipped` object of `simulate --json`: the figures of a clipped run
    /// cover only the ticks that ran.
    fn clipped(&self, cfg: &overrust_workshop::sim::Config) -> Json {
        let k = self.outcome.clip;
        obj([
            ("clipped", Json::Bool(k.is_some())),
            ("cap", k.map(|k| k.cap.id()).into()),
            (
                "limit",
                k.and_then(|k| k.cap.limit(cfg))
                    .map_or(Json::Null, Json::Num),
            ),
            (
                "tick",
                k.map_or(Json::Null, |k| Json::Num(f64::from(k.tick))),
            ),
            (
                "ticks_run",
                Json::Num(f64::from(k.map_or(cfg.ticks, |k| k.ticks_run()))),
            ),
            ("ticks_requested", Json::Num(f64::from(cfg.ticks))),
        ])
    }
}
