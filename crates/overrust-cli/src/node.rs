//! Runs OverPy's JavaScript (`__script__` macros, `#!postCompileHook`)
//! with Node.js, for `--allow-scripts` and `--allow-hooks`.
//!
//! Allowing scripts is running the program author's code: this is not
//! a sandbox against a hostile script (Node's `vm` is not one, and Node
//! says its permission model is not one either). What it does limit:
//! one `node` process serves a whole compile, with Node's permission
//! model (`--permission`), so a script cannot read or write files,
//! start processes or load native code; it is started with an
//! environment holding only what Node needs to run (no tokens or other
//! secrets of the caller's); and the compiler stops waiting for it
//! after the script's time and some more. A script can still reach the
//! network, and can write anything to its output (a garbled answer is
//! an error). OverPy runs these scripts in its own interpreter, so a
//! script that needs more than this did not work there either. Each
//! script runs in a fresh context with the helpers OverPy gives it
//! (observed, as a black box): `vect`, `Hero`, `Gamemode`, `Color`, `Team`
//! and `Button` for a macro, and `content` (the output) for a hook. A
//! script ends with an expression that must be a string, and it is
//! stopped after [`TIMEOUT_MS`] (or `OVERRUST_SCRIPT_TIMEOUT_MS`).

use overrust_compiler::overpy::Scripts;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

/// How long one script may run (OverPy stops a script that does not end,
/// observed; how soon is not known).
const TIMEOUT_MS: u32 = 30_000;

/// How long one script may run, in milliseconds.
fn timeout_ms() -> Result<u32, String> {
    match std::env::var("OVERRUST_SCRIPT_TIMEOUT_MS") {
        Err(_) => Ok(TIMEOUT_MS),
        Ok(v) => v.trim().parse().ok().filter(|&ms| ms > 0).ok_or_else(|| {
            format!("OVERRUST_SCRIPT_TIMEOUT_MS is `{v}`, not a number of milliseconds")
        }),
    }
}

/// How much longer than a script's time the compiler waits for its
/// answer before it stops the runner (a stalled or garbled `node`).
const GRACE_MS: u64 = 10_000;

/// The longest answer read (a script's result or the hooked output).
const MAX_ANSWER: usize = 256 << 20;

/// The environment variables `node` is started with, where set: what it
/// needs to start, not the caller's other settings.
const KEEP_ENV: &[&str] = &["PATH", "SystemRoot", "SYSTEMROOT", "windir", "TEMP", "TMP"];

type Answer = Result<(&'static str, String), String>;

/// A running `node`: the process, its input and its answers.
type Proc = (Child, ChildStdin, Receiver<Answer>);

/// The program Node.js runs: reads one request per line, evaluates it in a
/// new context, and answers `ok <bytes>\n<text>` or `error <bytes>\n<why>`.
const SERVER: &str = r#""use strict";
const vm = require("node:vm");
const TIMEOUT = Number(process.argv[1]);
// Observed in OverPy 9.7: what its macro scripts see besides the language.
const table = (kind, names) =>
  Object.fromEntries(names.split(" ").map((n) => [n, kind + "." + n]));
// OverPy's Color, Team and Button keys are spelt with `_` between letters
// (observed), so `Color.RED` is undefined there and here.
const spaced = (names) =>
  names.split(" ").map((n) => [...n].join("_")).join(" ");
const HERO = "ANA ANRAN ASHE BAPTISTE BASTION BRIGITTE CASSIDY DMON DOOMFIST DOMINA DVA ECHO EMRE FREJA GENJI ILLARI WRECKING_BALL HANZO JETPACK_CAT JUNKER_QUEEN JUNKRAT KIRIKO LUCIO MAUGA MEI MERCY MIZUKI MOIRA ORISA PHARAH REAPER REINHARDT ROADHOG SHION SIERRA SIGMA SOJOURN SOLDIER SOMBRA SYMMETRA TORBJORN TRACER WIDOWMAKER WINSTON ZARYA ZENYATTA RAMATTRA LIFEWEAVER VENTURE JUNO HAZARD WUYANG VENDETTA DOCTRINE";
const GAMEMODE = "ASSAULT BOUNTY_HUNTER CLASH CONTROL CONTROL_APRIL_FOOLS CONTROL_COMMUNITY CTF ELIMINATION ESCORT ESCORT_COMMUNITY ESCORT_APRIL_FOOLS FFA FLASHPOINT FLASHPOINT_APRIL_FOOLS FREEZETHAW_ELIMINATION HYBRID HYBRID_APRIL_FOOLS HYBRID_COMMUNITY JUNKENSTEIN LUCIOBALL MEIS_SNOWBALL_OFFENSIVE PRACTICE_RANGE PUSH PUSH_APRIL_FOOLS PUSH_COMMUNITY SKIRMISH SNOWBALL_FFA STADIUM_PRACTICE_RANGE TDM YETI_HUNTER ASSAULT_BALANCED_OVERWATCH CONTROL_BALANCED_OVERWATCH ESCORT_BALANCED_OVERWATCH HYBRID_BALANCED_OVERWATCH PUSH_BALANCED_OVERWATCH";
const COLOR = spaced("WHITE AQUA BLACK BLUE GRAY GREEN LIME_GREEN ORANGE PURPLE RED LIGHT_RED LIGHT_PURPLE LIGHT_VIOLET LIGHT_GRAY ROSE SKY_BLUE TEAM_1 TEAM_2 TURQUOISE VIOLET YELLOW");
const BUTTON = spaced("ABILITY_1 ABILITY_2 CROUCH INTERACT JUMP MELEE PRIMARY_FIRE RELOAD SECONDARY_FIRE ULTIMATE");
const log = (...xs) => process.stderr.write(xs.map(String).join(" ") + "\n");
const consoleLike = { log, info: log, warn: log, error: log, debug: log };
function vect(x, y, z) {
  return { x, y, z, toString() { return "vect(" + this.x + "," + this.y + "," + this.z + ")"; } };
}
function macroContext() {
  return vm.createContext({
    console: consoleLike, vect,
    Hero: table("Hero", HERO), Gamemode: table("Gamemode", GAMEMODE),
    Color: table("Color", COLOR), Team: table("Team", "1 2 A_L_L"),
    Button: table("Button", BUTTON),
  }, { microtaskMode: "afterEvaluate" });
}
const opts = (file) => ({ filename: file, timeout: TIMEOUT });
function run(req) {
  let ctx;
  if (req.kind === "macro") {
    ctx = macroContext();
    // Observed: each argument is the value of its text as JavaScript.
    for (const [name, src] of req.args) {
      ctx[name] = vm.runInContext("(" + src + "\n)", ctx, opts("argument " + name));
    }
  } else {
    ctx = vm.createContext({ console: consoleLike, content: req.content },
      { microtaskMode: "afterEvaluate" });
  }
  const v = vm.runInContext(req.code, ctx, opts(req.file));
  if (typeof v !== "string") {
    throw new Error("the script ends with a " + (v === null ? "null" : typeof v) +
      ", not a string (end it with a string, or call `.toString()`)");
  }
  return v;
}
function answer(status, text) {
  process.stdout.write(status + " " + Buffer.byteLength(text) + "\n" + text);
}
const rl = require("node:readline").createInterface({ input: process.stdin });
rl.on("line", (line) => {
  try {
    answer("ok", run(JSON.parse(line)));
  } catch (e) {
    answer("error", String(e && e.message !== undefined ? (e.name || "Error") + ": " + e.message : e));
  }
});
answer("ready", "");
"#;

/// The `node` process, started on first use.
pub(crate) struct Node {
    /// The process, its input, and its answers (read on a thread, so
    /// that waiting for one can stop).
    proc: Option<Proc>,
    /// How long to wait for an answer.
    wait: Duration,
    /// Why it could not start, once it failed (not retried).
    failed: Option<String>,
}

impl Node {
    pub(crate) fn new() -> Node {
        Node {
            proc: None,
            wait: Duration::ZERO,
            failed: None,
        }
    }

    /// The program to run: `OVERRUST_NODE`, else `node` on the path.
    fn program() -> String {
        std::env::var("OVERRUST_NODE")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "node".into())
    }

    fn start(&mut self) -> Result<(), String> {
        if self.proc.is_some() {
            return Ok(());
        }
        if let Some(e) = &self.failed {
            return Err(e.clone());
        }
        let r = Self::spawn();
        match r {
            Ok((p, wait)) => {
                self.proc = Some(p);
                self.wait = wait;
                Ok(())
            }
            Err(e) => {
                self.failed = Some(e.clone());
                Err(e)
            }
        }
    }

    fn spawn() -> Result<(Proc, Duration), String> {
        let program = Self::program();
        let timeout = timeout_ms()?;
        let mut cmd = Command::new(&program);
        cmd.env_clear();
        for k in KEEP_ENV {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        let mut child = cmd
            .args(["--permission", "-e", SERVER, &timeout.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| {
                format!(
                    "cannot run `{program}`: {e} (scripts run with Node.js 22.13 or \
                     later; name its `node` program with OVERRUST_NODE)"
                )
            })?;
        let stdin = child.stdin.take().ok_or("no stdin for node")?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("no stdout for node")?);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            loop {
                let a = read_answer(&mut stdout);
                let end = a.is_err();
                if tx.send(a).is_err() || end {
                    return;
                }
            }
        });
        let wait = Duration::from_millis(u64::from(timeout) + GRACE_MS);
        match rx.recv_timeout(wait) {
            Ok(Ok(("ready", _))) => Ok(((child, stdin, rx), wait)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                Err(format!(
                    "`{program}` did not start the script runner (it needs Node.js 22.13 \
                     or later, for `--permission`)"
                ))
            }
        }
    }

    /// Sends one request (a JSON object) and reads the answer.
    fn request(&mut self, json: &str) -> Result<String, String> {
        self.start()?;
        let wait = self.wait;
        let Some((_, stdin, answers)) = self.proc.as_mut() else {
            return Err("the script runner is not running".into());
        };
        let sent = stdin
            .write_all(json.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
            .and_then(|()| stdin.flush());
        let got = sent
            .map_err(|e| e.to_string())
            .and_then(|()| match answers.recv_timeout(wait) {
                Ok(a) => a,
                Err(RecvTimeoutError::Timeout) => {
                    Err(format!("no answer in {} ms", wait.as_millis()))
                }
                Err(RecvTimeoutError::Disconnected) => Err("no answer".into()),
            });
        match got {
            Ok(("ok", text)) => Ok(text),
            Ok((_, why)) => Err(why),
            Err(e) => {
                // The process is gone: start a new one next time.
                if let Some((mut c, _, _)) = self.proc.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                Err(format!("the script runner stopped: {e}"))
            }
        }
    }

    /// Runs the post-compile hook `path` (its text `code`) over `content`.
    pub(crate) fn hook(
        &mut self,
        path: &Path,
        code: &str,
        content: &str,
    ) -> Result<String, String> {
        let json = format!(
            "{{\"kind\":\"hook\",\"file\":{},\"code\":{},\"content\":{}}}",
            json_str(&path.display().to_string()),
            json_str(code),
            json_str(content)
        );
        self.request(&json)
    }
}

impl Scripts for Node {
    fn macro_result(
        &mut self,
        path: &Path,
        code: &str,
        args: &[(Box<str>, String)],
    ) -> Result<String, String> {
        let args: Vec<String> = args
            .iter()
            .map(|(n, v)| format!("[{},{}]", json_str(n), json_str(v)))
            .collect();
        let json = format!(
            "{{\"kind\":\"macro\",\"file\":{},\"code\":{},\"args\":[{}]}}",
            json_str(&path.display().to_string()),
            json_str(code),
            args.join(",")
        );
        self.request(&json)
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        if let Some((mut c, stdin, _)) = self.proc.take() {
            // Closing its input ends it; kill it if it lingers.
            drop(stdin);
            if !matches!(c.try_wait(), Ok(Some(_))) {
                let _ = c.kill();
            }
            let _ = c.wait();
        }
    }
}

/// Reads `status <bytes>\n` and that many bytes of UTF-8.
fn read_answer(r: &mut BufReader<ChildStdout>) -> Result<(&'static str, String), String> {
    let mut head = String::new();
    let n = r.read_line(&mut head).map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("no answer".into());
    }
    let (status, len) = head
        .trim_end()
        .split_once(' ')
        .ok_or_else(|| format!("unexpected answer `{}`", head.trim_end()))?;
    let status = match status {
        "ok" => "ok",
        "ready" => "ready",
        "error" => "error",
        s => return Err(format!("unexpected answer `{s}`")),
    };
    let len: usize = len.parse().map_err(|_| "bad answer length".to_string())?;
    if len > MAX_ANSWER {
        return Err(format!("an answer of {len} bytes, more than {MAX_ANSWER}"));
    }
    let mut buf = Vec::new();
    r.take(len as u64)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() != len {
        return Err("the answer ends early".into());
    }
    let text = String::from_utf8(buf).map_err(|_| "the answer is not UTF-8".to_string())?;
    Ok((status, text))
}

/// `s` as a JSON string.
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_strings_escape_what_json_needs() {
        assert_eq!(json_str("a\"b\\c\nd\u{1}é"), "\"a\\\"b\\\\c\\nd\\u0001é\"");
    }
}
