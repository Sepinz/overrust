//! The Debug Adapter Protocol: OverRust's debugger for editors (VS Code,
//! and any other client of the protocol), over standard input and output.
//!
//! Requests are answered in order on the reading thread; the session's
//! events (stops, output, the end) are written by its worker thread. Both
//! write through one lock, so messages never interleave.

use crate::engine::{
    BreakpointSpec, Event, Exception, FrameOut, Query, Reason, Reply, Resume, SrcPos, VarOut,
};
use crate::map::DebugMap;
use crate::prepare::{Target, prepare};
use crate::session::Session;
use overrust_compiler::{FileLoader, PackageInfo, PackageSource};
use overrust_json::{Json, obj, parse};
use overrust_lsp::server::read_message;
use overrust_workshop::sim::debug::VarRef;
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Where messages go: one writer, one sequence.
#[derive(Clone)]
struct Out(Arc<Mutex<(Box<dyn Write + Send>, u64)>>);

impl Out {
    fn send(&self, mut msg: Vec<(String, Json)>) {
        let Ok(mut g) = self.0.lock() else {
            return;
        };
        g.1 += 1;
        msg.insert(0, ("seq".into(), Json::Num(g.1 as f64)));
        let body = Json::Obj(msg).to_string();
        let _ = write!(g.0, "Content-Length: {}\r\n\r\n{body}", body.len());
        let _ = g.0.flush();
    }

    fn event(&self, name: &str, body: Json) {
        self.send(vec![
            ("type".into(), "event".into()),
            ("event".into(), name.into()),
            ("body".into(), body),
        ]);
    }

    fn respond(&self, req: &Json, result: Result<Json, String>) {
        let mut m = vec![
            ("type".into(), "response".into()),
            ("request_seq".into(), req.get("seq").clone()),
            ("command".into(), req.get("command").clone()),
        ];
        match result {
            Ok(body) => {
                m.push(("success".into(), Json::Bool(true)));
                m.push(("body".into(), body));
            }
            Err(e) => {
                m.push(("success".into(), Json::Bool(false)));
                m.push(("message".into(), e.as_str().into()));
                m.push((
                    "body".into(),
                    obj([(
                        "error",
                        obj([("id", Json::Num(1.0)), ("format", e.as_str().into())]),
                    )]),
                ));
            }
        }
        self.send(m);
    }
}

struct Adapter {
    out: Out,
    session: Option<Session>,
    map: Option<Arc<DebugMap>>,
    prog: Option<Arc<overrust_workshop::Program>>,
    /// The program is stopped (or ended): set by the session's events.
    stopped: Arc<AtomicBool>,
    configured: bool,
    started: bool,
    /// The last exception stop: (id, label, message).
    exception: Arc<Mutex<Option<(String, String, String)>>>,
    /// Finds the program's packages; without it, programs have none.
    packages: Option<PackageSource>,
}

/// Reads files from disk and lists the packages it was given.
struct Loader(Vec<PackageInfo>, Vec<String>);

impl FileLoader for Loader {
    fn load(&self, path: &std::path::Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }
    fn packages(&self) -> Vec<PackageInfo> {
        self.0.clone()
    }
    fn root_deps(&self) -> Vec<String> {
        self.1.clone()
    }
}

/// Serves one debugging session; returns when the client disconnects.
pub fn serve(input: impl BufRead, output: impl Write + Send + 'static) -> io::Result<()> {
    serve_with(input, output, None)
}

/// [`serve`], with a way to find the program's packages.
pub fn serve_with(
    input: impl BufRead,
    output: impl Write + Send + 'static,
    packages: Option<PackageSource>,
) -> io::Result<()> {
    let mut input = input;
    let mut a = Adapter {
        out: Out(Arc::new(Mutex::new((Box::new(output), 0)))),
        session: None,
        map: None,
        prog: None,
        stopped: Arc::new(AtomicBool::new(true)),
        configured: false,
        started: false,
        exception: Arc::new(Mutex::new(None)),
        packages,
    };
    while let Some(text) = read_message(&mut input)? {
        let Ok(req) = parse(&text) else {
            continue;
        };
        if req.get("type").as_str() != Some("request") {
            continue;
        }
        let command = req.get("command").as_str().unwrap_or("").to_string();
        if !a.handle(&command, &req) {
            break;
        }
    }
    if let Some(s) = a.session.take() {
        s.halt();
    }
    Ok(())
}

fn num(n: impl Into<f64>) -> Json {
    Json::Num(n.into())
}

fn source(pos: &SrcPos) -> Json {
    let name = pos.file.rsplit(['/', '\\']).next().unwrap_or(&pos.file);
    obj([("name", name.into()), ("path", pos.file.as_str().into())])
}

fn var_json(v: &VarOut) -> Json {
    let mut kv = vec![
        ("name".to_string(), Json::Str(v.name.clone())),
        ("value".into(), Json::Str(v.value.clone())),
        ("type".into(), Json::Str(v.ty.clone())),
        ("variablesReference".into(), num(v.reference)),
    ];
    if let Some(e) = &v.evaluate {
        kv.push(("evaluateName".into(), Json::Str(e.clone())));
    }
    Json::Obj(kv)
}

/// A watchable variable as a data breakpoint id, and back.
fn data_id(v: VarRef) -> String {
    match v {
        VarRef::Global(i) => format!("g{i}"),
        VarRef::Player(k, i) => format!("p{k}.{i}"),
    }
}

fn parse_data_id(s: &str) -> Option<VarRef> {
    if let Some(i) = s.strip_prefix('g') {
        return i.parse().ok().map(VarRef::Global);
    }
    let (k, i) = s.strip_prefix('p')?.split_once('.')?;
    Some(VarRef::Player(k.parse().ok()?, i.parse().ok()?))
}

impl Adapter {
    /// Handles one request: false to end the session.
    fn handle(&mut self, command: &str, req: &Json) -> bool {
        let args = req.get("arguments");
        let r = match command {
            "initialize" => Ok(capabilities()),
            "launch" => self.launch(args),
            "setBreakpoints" => self.set_breakpoints(args),
            "setExceptionBreakpoints" => self.set_exceptions(args),
            "configurationDone" => {
                self.configured = true;
                self.out.respond(req, Ok(Json::Null));
                self.begin();
                return true;
            }
            "threads" => self.threads(),
            "stackTrace" => self.stack(args),
            "scopes" => self.scopes(args),
            "variables" => self.variables(args),
            "evaluate" => self.evaluate(args),
            "setVariable" => self.set_variable(args),
            "setExpression" => Err("set the variable instead".into()),
            "exceptionInfo" => self.exception_info(),
            "dataBreakpointInfo" => self.data_info(args),
            "setDataBreakpoints" => self.set_data(args),
            "breakpointLocations" => self.locations(args),
            "continue" | "next" | "stepIn" | "stepOut" | "stepBack" | "reverseContinue"
            | "restart" | "goto" => {
                let how = match command {
                    "continue" => Resume::Continue,
                    "next" => Resume::Next,
                    "stepIn" => Resume::StepIn,
                    "stepOut" => Resume::StepOut,
                    "stepBack" => Resume::StepBack,
                    "reverseContinue" => Resume::ReverseContinue,
                    "goto" => Resume::Goto(args.get("targetId").as_f64().unwrap_or(0.0) as u64),
                    _ => Resume::Restart,
                };
                let body = if command == "continue" {
                    obj([("allThreadsContinued", Json::Bool(true))])
                } else {
                    Json::Null
                };
                self.out.respond(req, Ok(body));
                if let Some(s) = &self.session {
                    // A running program stops first: commands are taken
                    // at stops.
                    if how == Resume::Restart && !self.stopped.load(Ordering::SeqCst) {
                        s.pause();
                    }
                    self.stopped.store(false, Ordering::SeqCst);
                    s.resume(how);
                }
                return true;
            }
            "pause" => {
                if let Some(s) = &self.session {
                    s.pause();
                }
                Ok(Json::Null)
            }
            "terminate" => {
                self.out.respond(req, Ok(Json::Null));
                if let Some(s) = self.session.take() {
                    s.halt();
                }
                self.out.event("terminated", obj([]));
                return true;
            }
            "disconnect" => {
                self.out.respond(req, Ok(Json::Null));
                return false;
            }
            "source" => Err("the source is the program's own file".into()),
            other => Err(format!("`{other}` is not supported")),
        };
        // `initialized` (ready for breakpoints) is sent by `launch`.
        self.out.respond(req, r);
        true
    }

    fn launch(&mut self, args: &Json) -> Result<Json, String> {
        let program = args
            .get("program")
            .as_str()
            .ok_or("`program` is missing: the file to debug")?
            .to_string();
        let text = std::fs::read_to_string(&program)
            .map_err(|e| format!("cannot read `{program}`: {e}"))?;
        let target = Target {
            test: args.get("test").as_str().map(str::to_string),
            seconds: args.get("seconds").as_f64(),
            seed: args.get("seed").as_f64().map(|s| s as u64),
            stop_on_entry: args.get("stopOnEntry").as_bool().unwrap_or(false),
            optimize: args.get("optimize").as_bool().unwrap_or(true),
            ..Target::default()
        };
        let (pkgs, deps) = match &self.packages {
            Some(f) => f(std::path::Path::new(&program))?,
            None => (Vec::new(), Vec::new()),
        };
        let prepared = prepare(&program, text, &Loader(pkgs, deps), &target)?;
        for w in &prepared.warnings {
            self.out.event(
                "output",
                obj([
                    ("category", "console".into()),
                    ("output", format!("{w}\n").into()),
                ]),
            );
        }
        self.map = Some(Arc::clone(&prepared.launch.map));
        self.prog = Some(Arc::clone(&prepared.launch.prog));
        let out = self.out.clone();
        let exc = Arc::clone(&self.exception);
        let stopped = Arc::clone(&self.stopped);
        let session = Session::start(prepared.launch, move |e| {
            if matches!(e, Event::Stopped(_) | Event::Ended(_)) {
                stopped.store(true, Ordering::SeqCst);
            }
            on_event(&out, &exc, e);
        });
        self.session = Some(session);
        // Ready for breakpoints.
        self.out.event("initialized", obj([]));
        Ok(Json::Null)
    }

    fn begin(&mut self) {
        if self.configured
            && !self.started
            && let Some(s) = &self.session
        {
            self.started = true;
            self.stopped.store(false, Ordering::SeqCst);
            s.begin();
        }
    }

    fn session(&self) -> Result<&Session, String> {
        self.session
            .as_ref()
            .ok_or_else(|| "no program is being debugged".into())
    }

    fn set_breakpoints(&mut self, args: &Json) -> Result<Json, String> {
        let path = args
            .at(&["source", "path"])
            .as_str()
            .ok_or("the breakpoints' source has no path")?
            .to_string();
        let specs: Vec<BreakpointSpec> = args
            .get("breakpoints")
            .as_arr()
            .iter()
            .map(|b| BreakpointSpec {
                line: b.get("line").as_u32().unwrap_or(1),
                condition: b.get("condition").as_str().map(str::to_string),
                hit_condition: b.get("hitCondition").as_str().map(str::to_string),
                log_message: b.get("logMessage").as_str().map(str::to_string),
            })
            .collect();
        let out = self.session()?.set_breakpoints(&path, specs);
        let src = obj([("path", path.as_str().into())]);
        Ok(obj([(
            "breakpoints",
            Json::Arr(
                out.iter()
                    .map(|b| {
                        let mut kv = vec![
                            ("id".to_string(), num(b.id)),
                            ("verified".into(), Json::Bool(b.verified)),
                            ("line".into(), num(b.line)),
                            ("source".into(), src.clone()),
                        ];
                        if let Some(m) = &b.message {
                            kv.push(("message".into(), Json::Str(m.clone())));
                        }
                        Json::Obj(kv)
                    })
                    .collect(),
            ),
        )]))
    }

    fn set_exceptions(&mut self, args: &Json) -> Result<Json, String> {
        let on: Vec<Exception> = args
            .get("filters")
            .as_arr()
            .iter()
            .filter_map(|f| Exception::from_id(f.as_str()?))
            .collect();
        self.session()?.set_exceptions(on);
        Ok(Json::Null)
    }

    fn threads(&mut self) -> Result<Json, String> {
        let list = match self.session.as_ref().map(|s| s.query(Query::Threads)) {
            Some(Reply::Threads(t)) => t,
            _ => Vec::new(),
        };
        // Clients need a thread to show before the first stop.
        let threads = if list.is_empty() {
            vec![obj([("id", num(1)), ("name", "program".into())])]
        } else {
            list.iter()
                .map(|t| {
                    obj([
                        ("id", num(t.id)),
                        ("name", format!("{} ({})", t.name, t.state).into()),
                    ])
                })
                .collect()
        };
        Ok(obj([("threads", Json::Arr(threads))]))
    }

    fn stack(&mut self, args: &Json) -> Result<Json, String> {
        let thread = args.get("threadId").as_u32().unwrap_or(1);
        let frames = match self.session()?.query(Query::Stack { thread }) {
            Reply::Stack(f) => f,
            Reply::Error(e) => return Err(e),
            _ => Vec::new(),
        };
        let start = args.get("startFrame").as_u32().unwrap_or(0) as usize;
        let levels = args
            .get("levels")
            .as_u32()
            .filter(|&l| l > 0)
            .unwrap_or(u32::MAX) as usize;
        let total = frames.len();
        let list = frames
            .iter()
            .skip(start)
            .take(levels)
            .map(frame_json)
            .collect();
        Ok(obj([
            ("stackFrames", Json::Arr(list)),
            ("totalFrames", num(total as u32)),
        ]))
    }

    fn scopes(&mut self, args: &Json) -> Result<Json, String> {
        let frame = args.get("frameId").as_u32().unwrap_or(0);
        match self.session()?.query(Query::Scopes { frame }) {
            Reply::Scopes(s) => Ok(obj([(
                "scopes",
                Json::Arr(
                    s.iter()
                        .map(|s| {
                            obj([
                                ("name", s.name.as_str().into()),
                                ("variablesReference", num(s.reference)),
                                ("expensive", Json::Bool(s.expensive)),
                                (
                                    "presentationHint",
                                    if s.name == "Locals" {
                                        "locals"
                                    } else {
                                        "registers"
                                    }
                                    .into(),
                                ),
                            ])
                        })
                        .collect(),
                ),
            )])),
            Reply::Error(e) => Err(e),
            _ => Err("no scopes".into()),
        }
    }

    fn variables(&mut self, args: &Json) -> Result<Json, String> {
        let reference = args.get("variablesReference").as_u32().unwrap_or(0);
        match self.session()?.query(Query::Variables { reference }) {
            Reply::Variables(v) => Ok(obj([(
                "variables",
                Json::Arr(v.iter().map(var_json).collect()),
            )])),
            Reply::Error(e) => Err(e),
            _ => Err("no variables".into()),
        }
    }

    fn evaluate(&mut self, args: &Json) -> Result<Json, String> {
        let text = args
            .get("expression")
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        let frame = args.get("frameId").as_u32();
        let s = self.session()?;
        // Debugger commands in the console.
        if let Some(rest) = text.strip_prefix(':') {
            let mut words = rest.split_whitespace();
            let cmd = words.next().unwrap_or("");
            let n: Option<usize> = words.next().and_then(|w| w.parse().ok());
            let result = match cmd {
                "effects" => match s.query(Query::Effects {
                    last: n.unwrap_or(10),
                }) {
                    Reply::Effects(e) if e.is_empty() => "nothing yet".to_string(),
                    Reply::Effects(e) => e.join("\n"),
                    Reply::Error(e) => return Err(e),
                    _ => String::new(),
                },
                "goto" => {
                    let n = n.ok_or(":goto takes an action count")?;
                    s.resume(Resume::Goto(n as u64));
                    format!("going to action {n}")
                }
                _ => {
                    return Err(
                        "console commands: `:effects [N]` (the last things the program did), `:goto N` (to the Nth action)"
                            .into(),
                    );
                }
            };
            return Ok(obj([
                ("result", result.into()),
                ("variablesReference", num(0)),
            ]));
        }
        match s.query(Query::Evaluate { text, frame }) {
            Reply::Value(v) => Ok(obj([
                ("result", v.value.as_str().into()),
                ("type", v.ty.as_str().into()),
                ("variablesReference", num(v.reference)),
            ])),
            Reply::Error(e) => Err(e),
            _ => Err("no value".into()),
        }
    }

    fn set_variable(&mut self, args: &Json) -> Result<Json, String> {
        let q = Query::SetVariable {
            reference: args.get("variablesReference").as_u32().unwrap_or(0),
            name: args.get("name").as_str().unwrap_or("").to_string(),
            value: args.get("value").as_str().unwrap_or("").to_string(),
        };
        match self.session()?.query(q) {
            Reply::Value(v) => Ok(obj([
                ("value", v.value.as_str().into()),
                ("type", v.ty.as_str().into()),
                ("variablesReference", num(v.reference)),
            ])),
            Reply::Error(e) => Err(e),
            _ => Err("not set".into()),
        }
    }

    fn exception_info(&mut self) -> Result<Json, String> {
        let e = self.exception.lock().ok().and_then(|g| g.clone());
        let (id, label, text) = e.ok_or("no exception")?;
        Ok(obj([
            ("exceptionId", id.into()),
            ("description", format!("{label}: {text}").into()),
            ("breakMode", "always".into()),
        ]))
    }

    fn data_info(&mut self, args: &Json) -> Result<Json, String> {
        let name = args.get("name").as_str().unwrap_or("").to_string();
        let q = match args.get("variablesReference").as_u32() {
            Some(reference) if reference > 0 => Query::WatchTarget { reference, name },
            _ => Query::WatchExpr {
                text: name,
                frame: args.get("frameId").as_u32(),
            },
        };
        match self.session()?.query(q) {
            Reply::Watch(Some((v, desc))) => Ok(obj([
                ("dataId", data_id(v).into()),
                ("description", format!("when {desc} changes").into()),
                ("accessTypes", Json::Arr(vec!["write".into()])),
                ("canPersist", Json::Bool(true)),
            ])),
            _ => Ok(obj([
                ("dataId", Json::Null),
                (
                    "description",
                    "only a variable can be watched: this has none".into(),
                ),
            ])),
        }
    }

    fn set_data(&mut self, args: &Json) -> Result<Json, String> {
        let list: Vec<(Option<VarRef>, String)> = args
            .get("breakpoints")
            .as_arr()
            .iter()
            .map(|b| {
                let id = b.get("dataId").as_str().unwrap_or("");
                (parse_data_id(id), id.to_string())
            })
            .collect();
        let prog = self.prog.clone();
        let watches = list
            .iter()
            .filter_map(|(v, _)| {
                let v = (*v)?;
                let name = prog
                    .as_ref()
                    .map_or_else(|| data_id(v), |p| crate::trace::program_var_name(p, v));
                Some((v, name))
            })
            .collect();
        self.session()?.set_watches(watches);
        Ok(obj([(
            "breakpoints",
            Json::Arr(
                list.iter()
                    .map(|(v, _)| obj([("verified", Json::Bool(v.is_some()))]))
                    .collect(),
            ),
        )]))
    }

    fn locations(&mut self, args: &Json) -> Result<Json, String> {
        let map = self.map.as_ref().ok_or("no program is being debugged")?;
        let path = args.at(&["source", "path"]).as_str().unwrap_or("");
        let from = args.get("line").as_u32().unwrap_or(1);
        let to = args.get("endLine").as_u32().unwrap_or(from);
        let lines = map
            .file_index(path)
            .map(|f| map.lines_with_actions(f))
            .unwrap_or_default();
        Ok(obj([(
            "breakpoints",
            Json::Arr(
                lines
                    .into_iter()
                    .filter(|l| (from..=to).contains(l))
                    .map(|l| obj([("line", num(l))]))
                    .collect(),
            ),
        )]))
    }
}

fn frame_json(f: &FrameOut) -> Json {
    let mut kv = vec![
        ("id".to_string(), num(f.id)),
        ("name".into(), Json::Str(f.name.clone())),
        ("line".into(), num(f.at.as_ref().map_or(0, |a| a.line))),
        ("column".into(), num(f.at.as_ref().map_or(0, |a| a.column))),
    ];
    if let Some(a) = &f.at {
        kv.push(("source".into(), source(a)));
    } else {
        kv.push(("presentationHint".into(), "subtle".into()));
    }
    Json::Obj(kv)
}

fn capabilities() -> Json {
    obj([
        ("supportsConfigurationDoneRequest", Json::Bool(true)),
        ("supportsConditionalBreakpoints", Json::Bool(true)),
        ("supportsHitConditionalBreakpoints", Json::Bool(true)),
        ("supportsLogPoints", Json::Bool(true)),
        ("supportsEvaluateForHovers", Json::Bool(true)),
        ("supportsSetVariable", Json::Bool(true)),
        ("supportsStepBack", Json::Bool(true)),
        ("supportsRestartRequest", Json::Bool(true)),
        ("supportsTerminateRequest", Json::Bool(true)),
        ("supportsDataBreakpoints", Json::Bool(true)),
        ("supportsExceptionInfoRequest", Json::Bool(true)),
        ("supportsBreakpointLocationsRequest", Json::Bool(true)),
        ("supportsDelayedStackTraceLoading", Json::Bool(true)),
        (
            "exceptionBreakpointFilters",
            Json::Arr(
                Exception::ALL
                    .iter()
                    .map(|e| {
                        obj([
                            ("filter", e.id().into()),
                            ("label", e.label().into()),
                            ("default", Json::Bool(e.default_on())),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

fn on_event(out: &Out, exc: &Mutex<Option<(String, String, String)>>, e: Event) {
    match e {
        Event::Stopped(s) => {
            let (reason, description, text, ids) = match &s.reason {
                Reason::Breakpoint(ids) => (
                    "breakpoint",
                    "Paused on breakpoint".to_string(),
                    None,
                    ids.clone(),
                ),
                Reason::Exception(x, msg) => {
                    if let Ok(mut g) = exc.lock() {
                        *g = Some((x.id().into(), x.label().into(), msg.clone()));
                    }
                    (
                        "exception",
                        x.label().to_string(),
                        Some(msg.clone()),
                        Vec::new(),
                    )
                }
                Reason::Watch { name, old, new, by } => (
                    "data breakpoint",
                    format!("{name} changed"),
                    Some(match by {
                        Some(at) => format!("{name} changed at {at}: {old} -> {new}"),
                        None => format!("{name}: {old} -> {new}"),
                    }),
                    Vec::new(),
                ),
                r => (r.dap(), String::new(), None, Vec::new()),
            };
            let mut kv = vec![
                ("reason".to_string(), Json::Str(reason.into())),
                ("threadId".into(), num(s.thread)),
                ("allThreadsStopped".into(), Json::Bool(true)),
                ("preserveFocusHint".into(), Json::Bool(false)),
            ];
            if !description.is_empty() {
                kv.push(("description".into(), Json::Str(description)));
            }
            if let Some(t) = text {
                kv.push(("text".into(), Json::Str(t)));
            }
            if !ids.is_empty() {
                kv.push((
                    "hitBreakpointIds".into(),
                    Json::Arr(ids.iter().map(|&i| num(i)).collect()),
                ));
            }
            out.event("stopped", Json::Obj(kv));
        }
        Event::Output(o) => out.event(
            "output",
            obj([("category", "console".into()), ("output", o.into())]),
        ),
        Event::Thread { id, started } => out.event(
            "thread",
            obj([
                ("reason", if started { "started" } else { "exited" }.into()),
                ("threadId", num(id)),
            ]),
        ),
        Event::Ended(e) => {
            let how = e.stop.clone().unwrap_or_else(|| {
                format!(
                    "the run ended at {:.2} s",
                    f64::from(e.tick) * overrust_workshop::sim::TICK
                )
            });
            out.event(
                "output",
                obj([
                    ("category", "console".into()),
                    (
                        "output",
                        format!(
                            "{how}: {} actions, {} effects on the game\n",
                            e.actions, e.effects
                        )
                        .into(),
                    ),
                ]),
            );
            out.event(
                "exited",
                obj([("exitCode", num(u32::from(e.stop.is_some())))]),
            );
            out.event("terminated", obj([]));
        }
    }
}
