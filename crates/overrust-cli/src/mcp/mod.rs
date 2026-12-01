//! `overrust mcp`: OverRust's tools for AI agents, over the Model Context
//! Protocol (JSON-RPC 2.0, one message per line, on stdin and stdout).
//!
//! The tools are the command line's own commands. A stateless tool runs
//! this executable as a child process with the command's arguments, so an
//! agent gets exactly what a person running the command gets, a crash or
//! a hang in one call cannot take the server down (calls have a time
//! limit), and no command is implemented twice. Debugging sessions are
//! stateful: they live in this process, one [`Repl`] each, and are driven
//! by the same commands as `overrust debug`.
//!
//! Source text passed to a tool (instead of a path) is written to a file
//! in a directory of this server's own, removed when it exits.
//!
//! [`Repl`]: overrust_debug::repl::Repl

mod tools;

use overrust_lsp::json::{Json, obj, parse};
use overrust_lsp::server::read_line_capped;
use std::io::Write;
use std::process::ExitCode;

/// Longest message read (bytes), as for the language server. Source text
/// passed to a tool is limited far below this (4 MB).
const MAX_MESSAGE: usize = 64 << 20;

/// The protocol version this server speaks, when the client's is newer.
const PROTOCOL: &str = "2025-06-18";
/// Versions it also accepts as they are.
const KNOWN: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];

const INSTRUCTIONS: &str = "\
OverRust compiles a Rust-like language (.ovr) to Overwatch Workshop text, \
and runs programs in a simulator of the Workshop. Use overrust_check after \
every edit; overrust_test runs #[test] functions; overrust_analyze finds \
server crashes, infinite loops and leaks; overrust_trace and the \
overrust_debug_* tools show what a run does line by line. Tools take a \
`path` to a file or `source` text. The language reference is the resource \
overrust://docs/language (also the overrust_docs tool).";

pub(crate) fn serve() -> ExitCode {
    let stdin = std::io::stdin();
    let mut server = tools::Server::new();
    let mut out = std::io::stdout().lock();
    let mut input = stdin.lock();
    let mut raw = Vec::new();
    loop {
        raw.clear();
        let n = match read_line_capped(&mut input, &mut raw, MAX_MESSAGE) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        // A line too long (the rest of it was read and dropped, not kept)
        // or not UTF-8 is an error for that message, not the end of the
        // session.
        let line = if n > raw.len() {
            Err("the message is over 64 MiB")
        } else {
            std::str::from_utf8(&raw).map_err(|_| "the message is not UTF-8")
        };
        let line = match line {
            Ok(line) => line,
            Err(why) => {
                let _ = writeln!(
                    out,
                    r#"{{"jsonrpc":"2.0","id":null,"error":{{"code":-32700,"message":"{why}"}}}}"#
                );
                let _ = out.flush();
                continue;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&mut server, line) {
            let _ = writeln!(out, "{reply}");
            let _ = out.flush();
        }
    }
    server.close();
    ExitCode::SUCCESS
}

/// One message in; the reply, if it needs one.
pub(crate) fn handle(server: &mut tools::Server, line: &str) -> Option<Json> {
    let msg = match parse(line) {
        Ok(m) => m,
        Err(e) => return Some(error(&Json::Null, -32700, &format!("parse error: {e}"))),
    };
    // A batch (older protocol versions).
    if let Json::Arr(items) = &msg {
        let replies: Vec<Json> = items.iter().filter_map(|m| one(server, m)).collect();
        return (!replies.is_empty()).then_some(Json::Arr(replies));
    }
    one(server, &msg)
}

fn one(server: &mut tools::Server, msg: &Json) -> Option<Json> {
    let id = msg.get("id").clone();
    let method = msg.get("method").as_str().unwrap_or("");
    // Notifications and responses get no reply.
    if id.is_null() {
        return None;
    }
    let params = msg.get("params");
    let result = match method {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(obj([])),
        "tools/list" => Ok(obj([("tools", tools::list())])),
        "tools/call" => {
            let name = params.get("name").as_str().unwrap_or("");
            let args = params.get("arguments");
            Ok(server.call(name, args))
        }
        "resources/list" => Ok(obj([("resources", tools::resources())])),
        "resources/templates/list" => Ok(obj([("resourceTemplates", Json::Arr(Vec::new()))])),
        "resources/read" => {
            let uri = params.get("uri").as_str().unwrap_or("");
            match tools::read_resource(uri) {
                Some(text) => Ok(obj([(
                    "contents",
                    Json::Arr(vec![obj([
                        ("uri", uri.into()),
                        ("mimeType", "text/markdown".into()),
                        ("text", text.into()),
                    ])]),
                )])),
                None => Err((-32002, format!("no resource `{uri}`"))),
            }
        }
        "prompts/list" => Ok(obj([("prompts", Json::Arr(Vec::new()))])),
        _ => Err((-32601, format!("method `{method}` not found"))),
    };
    Some(match result {
        Ok(r) => obj([("jsonrpc", "2.0".into()), ("id", id), ("result", r)]),
        Err((code, m)) => error(&id, code, &m),
    })
}

fn error(id: &Json, code: i32, message: &str) -> Json {
    obj([
        ("jsonrpc", "2.0".into()),
        ("id", id.clone()),
        (
            "error",
            obj([
                ("code", Json::Num(f64::from(code))),
                ("message", message.into()),
            ]),
        ),
    ])
}

fn initialize(params: &Json) -> Json {
    let asked = params.get("protocolVersion").as_str().unwrap_or(PROTOCOL);
    let version = if KNOWN.contains(&asked) {
        asked
    } else {
        PROTOCOL
    };
    obj([
        ("protocolVersion", version.into()),
        (
            "capabilities",
            obj([
                ("tools", obj([("listChanged", Json::Bool(false))])),
                ("resources", obj([("listChanged", Json::Bool(false))])),
            ]),
        ),
        (
            "serverInfo",
            obj([
                ("name", "overrust".into()),
                ("title", "OverRust".into()),
                ("version", env!("CARGO_PKG_VERSION").into()),
            ]),
        ),
        ("instructions", INSTRUCTIONS.into()),
    ])
}

#[cfg(test)]
mod tests;
