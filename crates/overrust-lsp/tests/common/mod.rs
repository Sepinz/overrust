//! Helpers the protocol tests share: a scripted client session against the
//! real server, and what it wrote back.
#![allow(dead_code)]

use overrust_lsp::json::{Json, obj, parse};
use overrust_lsp::text::{Encoding, position, uri_of_path};
use std::path::{Path, PathBuf};

pub fn frame(msg: &Json) -> String {
    let body = msg.to_string();
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// Splits the server's output into messages.
pub fn messages(out: &[u8]) -> Vec<Json> {
    let s = std::str::from_utf8(out).unwrap();
    let mut rest = s;
    let mut list = Vec::new();
    while let Some(i) = rest.find("Content-Length: ") {
        let after = &rest[i + 16..];
        let (n, body) = after.split_once("\r\n\r\n").unwrap();
        let n: usize = n.trim().parse().unwrap();
        list.push(parse(&body[..n]).unwrap());
        rest = &body[n..];
    }
    list
}

pub struct Session {
    pub input: String,
    pub next: u32,
}

impl Session {
    pub fn new(utf8: bool) -> Session {
        let mut s = Session {
            input: String::new(),
            next: 0,
        };
        let encs: Vec<Json> = if utf8 {
            vec!["utf-8".into(), "utf-16".into()]
        } else {
            vec!["utf-16".into()]
        };
        let caps = obj([("general", obj([("positionEncodings", Json::Arr(encs))]))]);
        s.request("initialize", obj([("capabilities", caps)]));
        s.notify("initialized", obj([]));
        s
    }

    /// A session whose client has `dir` as its workspace folder.
    pub fn in_folder(dir: &Path) -> Session {
        let mut s = Session {
            input: String::new(),
            next: 0,
        };
        let folder = obj([("uri", uri_of_path(dir).into()), ("name", "w".into())]);
        s.request(
            "initialize",
            obj([
                ("capabilities", obj([])),
                ("workspaceFolders", Json::Arr(vec![folder])),
            ]),
        );
        s.notify("initialized", obj([]));
        s
    }

    /// `didChange` with the whole new text.
    pub fn change(&mut self, uri: &str, text: &str) {
        let change = obj([("text", text.into())]);
        self.notify(
            "textDocument/didChange",
            obj([
                ("textDocument", obj([("uri", uri.into())])),
                ("contentChanges", Json::Arr(vec![change])),
            ]),
        );
    }

    /// A request whose only parameter is the document.
    pub fn on_doc(&mut self, method: &str, uri: &str) -> u32 {
        self.request(method, obj([("textDocument", obj([("uri", uri.into())]))]))
    }

    pub fn notify(&mut self, method: &str, params: Json) {
        let m = obj([
            ("jsonrpc", "2.0".into()),
            ("method", method.into()),
            ("params", params),
        ]);
        self.input.push_str(&frame(&m));
    }

    pub fn request(&mut self, method: &str, params: Json) -> u32 {
        self.next += 1;
        let m = obj([
            ("jsonrpc", "2.0".into()),
            ("id", self.next.into()),
            ("method", method.into()),
            ("params", params),
        ]);
        self.input.push_str(&frame(&m));
        self.next
    }

    pub fn open(&mut self, uri: &str, text: &str) {
        let doc = obj([
            ("uri", uri.into()),
            ("languageId", "overrust".into()),
            ("version", 1u32.into()),
            ("text", text.into()),
        ]);
        self.notify("textDocument/didOpen", obj([("textDocument", doc)]));
    }

    /// A request at the byte offset of `needle` (plus `delta`) in `text`.
    pub fn at(
        &mut self,
        method: &str,
        uri: &str,
        text: &str,
        needle: &str,
        delta: usize,
        extra: Vec<(&str, Json)>,
    ) -> u32 {
        let off = text.find(needle).unwrap_or_else(|| panic!("{needle}")) + delta;
        let (line, character) = position(text, off, Encoding::Utf16);
        let mut kv = vec![
            ("textDocument".to_string(), obj([("uri", uri.into())])),
            (
                "position".to_string(),
                obj([("line", line.into()), ("character", character.into())]),
            ),
        ];
        kv.extend(extra.into_iter().map(|(k, v)| (k.to_string(), v)));
        self.request(method, Json::Obj(kv))
    }

    /// Ends the session and returns what the server wrote, and whether it
    /// exited cleanly.
    pub fn finish(self) -> (Vec<Json>, bool) {
        self.finish_with(overrust_lsp::Config::default())
    }

    /// [`Session::finish`] with the server paced and hooked as `config` says.
    pub fn finish_with(mut self, config: overrust_lsp::Config) -> (Vec<Json>, bool) {
        self.request("shutdown", Json::Null);
        self.notify("exit", Json::Null);
        let mut out = Vec::new();
        let clean =
            overrust_lsp::run_configured(self.input.as_bytes(), &mut out, None, config).unwrap();
        (messages(&out), clean)
    }
}

pub fn response(msgs: &[Json], id: u32) -> &Json {
    msgs.iter()
        .find(|m| m.get("id").as_u32() == Some(id))
        .unwrap_or_else(|| panic!("no response {id}"))
        .get("result")
}

pub fn diagnostics_for<'a>(msgs: &'a [Json], uri: &str) -> &'a [Json] {
    msgs.iter()
        .rev()
        .find(|m| {
            m.get("method").as_str() == Some("textDocument/publishDiagnostics")
                && m.at(&["params", "uri"]).as_str() == Some(uri)
        })
        .map_or(&[], |m| m.at(&["params", "diagnostics"]).as_arr())
}

/// A fresh directory for a test's files.
pub fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-lsp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    overrust_lsp::text::normal(&d)
}

pub fn uri(dir: &Path, file: &str) -> String {
    uri_of_path(&dir.join(file))
}
