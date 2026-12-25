//! The debug adapter, driven as an editor drives it: the messages of a
//! VS Code session, in the order VS Code sends them.

use overrust_compiler::goal::Goal;
use overrust_debug::dap::serve;
use overrust_debug::prepare::Target;
use overrust_json::{Json, parse};
use std::io::{BufRead, Read, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Bytes from the test to the adapter.
struct Pipe {
    rx: Receiver<Vec<u8>>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for Pipe {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = self.fill_buf()?.len().min(out.len());
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl BufRead for Pipe {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.pos >= self.buf.len() {
            match self.rx.recv() {
                Ok(b) => {
                    self.buf = b;
                    self.pos = 0;
                }
                Err(_) => return Ok(&[]),
            }
        }
        Ok(&self.buf[self.pos..])
    }

    fn consume(&mut self, n: usize) {
        self.pos += n;
    }
}

/// Bytes from the adapter to the test.
struct Sink(Sender<Vec<u8>>);

impl Write for Sink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let _ = self.0.send(b.to_vec());
        Ok(b.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Client {
    to: Sender<Vec<u8>>,
    from: Receiver<Vec<u8>>,
    pending: Vec<u8>,
    seq: u32,
    /// Messages read but not yet asked for.
    inbox: Vec<Json>,
}

impl Client {
    fn new() -> Client {
        let (to, rx) = channel();
        let (tx, from) = channel();
        std::thread::spawn(move || {
            let pipe = Pipe {
                rx,
                buf: Vec::new(),
                pos: 0,
            };
            let _ = serve(pipe, Sink(tx));
        });
        Client {
            to,
            from,
            pending: Vec::new(),
            seq: 0,
            inbox: Vec::new(),
        }
    }

    fn send(&mut self, command: &str, args: &str) -> u32 {
        self.seq += 1;
        let body = format!(
            r#"{{"seq":{},"type":"request","command":"{command}","arguments":{args}}}"#,
            self.seq
        );
        let _ = self
            .to
            .send(format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes());
        self.seq
    }

    /// The next message from the adapter.
    fn read(&mut self) -> Json {
        loop {
            if let Some(i) = find(&self.pending, b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&self.pending[..i]).to_string();
                let len: usize = head
                    .trim()
                    .strip_prefix("Content-Length: ")
                    .and_then(|n| n.parse().ok())
                    .expect("a length");
                if self.pending.len() >= i + 4 + len {
                    let body = self.pending[i + 4..i + 4 + len].to_vec();
                    self.pending.drain(..i + 4 + len);
                    return parse(std::str::from_utf8(&body).unwrap()).unwrap();
                }
            }
            let b = self
                .from
                .recv_timeout(Duration::from_secs(20))
                .expect("a message from the adapter");
            self.pending.extend(b);
        }
    }

    /// The first message matching, keeping the others.
    fn wait(&mut self, f: impl Fn(&Json) -> bool) -> Json {
        if let Some(i) = self.inbox.iter().position(&f) {
            return self.inbox.remove(i);
        }
        loop {
            let m = self.read();
            if f(&m) {
                return m;
            }
            self.inbox.push(m);
        }
    }

    fn request(&mut self, command: &str, args: &str) -> Json {
        let seq = self.send(command, args);
        let r = self.wait(|m| {
            m.get("type").as_str() == Some("response") && m.get("request_seq").as_u32() == Some(seq)
        });
        assert_eq!(r.get("success").as_bool(), Some(true), "{command}: {r}");
        r.get("body").clone()
    }

    fn event(&mut self, name: &str) -> Json {
        let name = name.to_string();
        self.wait(|m| {
            m.get("type").as_str() == Some("event") && m.get("event").as_str() == Some(&name)
        })
        .get("body")
        .clone()
    }
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

const PROGRAM: &str = "\
global total: Number = 0;

fn add(n: Number) {
    total += n;
}

#[test]
fn sums() {
    for i in 0..3 {
        add(i);
    }
    assert_eq(total, 3);
}
";

fn program() -> String {
    let dir = std::env::temp_dir().join(format!("overrust-dap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sums.ovr");
    std::fs::write(&path, PROGRAM).unwrap();
    path.to_string_lossy().replace('\\', "/")
}

#[test]
fn a_vs_code_session() {
    let path = program();
    let mut c = Client::new();
    let caps = c.request(
        "initialize",
        r#"{"adapterID":"overrust","linesStartAt1":true}"#,
    );
    assert_eq!(caps.get("supportsStepBack").as_bool(), Some(true));
    assert_eq!(
        caps.get("supportsConditionalBreakpoints").as_bool(),
        Some(true)
    );
    c.request(
        "launch",
        &format!(r#"{{"program":"{path}","test":"sums"}}"#),
    );
    c.event("initialized");
    let bps = c.request(
        "setBreakpoints",
        &format!(
            r#"{{"source":{{"path":"{path}"}},"breakpoints":[{{"line":4,"condition":"n > 0"}}]}}"#
        ),
    );
    let b = &bps.get("breakpoints").as_arr()[0];
    assert_eq!(b.get("verified").as_bool(), Some(true), "{bps}");
    c.request("setExceptionBreakpoints", r#"{"filters":["assert"]}"#);
    c.request("configurationDone", "{}");

    // n is 1 at the first stop the condition lets through.
    let stop = c.event("stopped");
    assert_eq!(stop.get("reason").as_str(), Some("breakpoint"), "{stop}");
    let thread = stop.get("threadId").as_u32().unwrap();
    let threads = c.request("threads", "{}");
    assert!(
        threads
            .get("threads")
            .as_arr()
            .iter()
            .any(|t| t.get("id").as_u32() == Some(thread))
    );
    let st = c.request("stackTrace", &format!(r#"{{"threadId":{thread}}}"#));
    let frames = st.get("stackFrames").as_arr();
    assert_eq!(frames[0].get("name").as_str(), Some("add"), "{st}");
    assert_eq!(frames[0].get("line").as_u32(), Some(4));
    assert_eq!(frames[1].get("name").as_str(), Some("sums"));
    assert_eq!(frames[1].get("line").as_u32(), Some(10));
    let frame = frames[0].get("id").as_u32().unwrap();
    let ev = c.request(
        "evaluate",
        &format!(r#"{{"expression":"n","frameId":{frame},"context":"watch"}}"#),
    );
    assert_eq!(ev.get("result").as_str(), Some("1"), "{ev}");
    let scopes = c.request("scopes", &format!(r#"{{"frameId":{frame}}}"#));
    let globals = scopes
        .get("scopes")
        .as_arr()
        .iter()
        .find(|s| s.get("name").as_str() == Some("Globals"))
        .unwrap()
        .get("variablesReference")
        .as_u32()
        .unwrap();
    let vars = c.request(
        "variables",
        &format!(r#"{{"variablesReference":{globals}}}"#),
    );
    let total = vars
        .get("variables")
        .as_arr()
        .iter()
        .find(|v| v.get("name").as_str() == Some("total"))
        .unwrap()
        .clone();
    assert_eq!(total.get("value").as_str(), Some("0"));

    // A watch on `total`: the next change stops.
    let info = c.request(
        "dataBreakpointInfo",
        &format!(r#"{{"variablesReference":{globals},"name":"total"}}"#),
    );
    let id = info.get("dataId").as_str().unwrap().to_string();
    c.request(
        "setDataBreakpoints",
        &format!(r#"{{"breakpoints":[{{"dataId":"{id}"}}]}}"#),
    );
    c.request("continue", &format!(r#"{{"threadId":{thread}}}"#));
    let stop = c.event("stopped");
    assert_eq!(
        stop.get("reason").as_str(),
        Some("data breakpoint"),
        "{stop}"
    );
    assert!(
        stop.get("text").as_str().unwrap().contains("0 -> 1"),
        "{stop}"
    );

    // Back to the breakpoint, then on to the end.
    c.request("stepBack", &format!(r#"{{"threadId":{thread}}}"#));
    let stop = c.event("stopped");
    assert_eq!(stop.get("reason").as_str(), Some("step"), "{stop}");
    c.request("setDataBreakpoints", r#"{"breakpoints":[]}"#);
    c.request(
        "setBreakpoints",
        &format!(r#"{{"source":{{"path":"{path}"}},"breakpoints":[]}}"#),
    );
    c.request("continue", &format!(r#"{{"threadId":{thread}}}"#));
    c.event("terminated");
    c.request("disconnect", "{}");
}

#[test]
fn a_failed_launch_says_why() {
    let mut c = Client::new();
    c.request("initialize", "{}");
    let seq = c.send("launch", r#"{"program":"no/such/file.ovr"}"#);
    let r = c.wait(|m| m.get("request_seq").as_u32() == Some(seq));
    assert_eq!(r.get("success").as_bool(), Some(false));
    assert!(
        r.get("message").as_str().unwrap().contains("cannot read"),
        "{r}"
    );
}

#[test]
fn a_launch_takes_a_goal_as_compile_does() {
    let target = |goal: &str| {
        let args = parse(&format!(r#"{{"program":"p","goal":{goal}}}"#)).unwrap();
        Target::of_launch(&args)
    };
    for (goal, want) in [
        (r#""size""#, Goal::Size),
        (r#""speed""#, Goal::Speed),
        (r#""0.5""#, Goal::Rate(0.5)),
        ("0.5", Goal::Rate(0.5)),
        ("0", Goal::Rate(0.0)),
        ("null", Goal::Balanced),
    ] {
        assert_eq!(target(goal).unwrap().goal, want, "{goal}");
    }
    for goal in [r#""fast""#, r#""""#, "-1", "true"] {
        let why = target(goal).unwrap_err();
        assert!(why.contains(&format!("not `{goal}`")), "{why}");
    }
}

#[test]
fn a_launch_refuses_a_bad_goal() {
    let path = program();
    let mut c = Client::new();
    c.request("initialize", "{}");
    let args = format!(r#"{{"program":"{path}","goal":"fast"}}"#);
    let seq = c.send("launch", &args);
    let r = c.wait(|m| m.get("request_seq").as_u32() == Some(seq));
    assert_eq!(r.get("success").as_bool(), Some(false));
    let why = r.get("message").as_str().unwrap();
    assert!(why.contains("overrust.goal"), "{why}");
}
