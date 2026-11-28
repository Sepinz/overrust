//! How long the server takes to answer on a given program: publishing
//! diagnostics (a full compile) and a hover (an analysis).
//! `cargo run --release -p overrust-lsp --example latency -- FILE`

use overrust_lsp::json::{Json, obj};
use std::time::Instant;

fn frame(m: &Json) -> String {
    let b = m.to_string();
    format!("Content-Length: {}\r\n\r\n{b}", b.len())
}

fn session(text: &str, requests: usize) -> f64 {
    let uri = "untitled:bench.ovr";
    let mut input = String::new();
    let msg = |id: Option<u32>, method: &str, params: Json| {
        let mut kv = vec![("jsonrpc".to_string(), Json::from("2.0"))];
        if let Some(i) = id {
            kv.push(("id".into(), i.into()));
        }
        kv.push(("method".into(), method.into()));
        kv.push(("params".into(), params));
        frame(&Json::Obj(kv))
    };
    input += &msg(Some(0), "initialize", obj([]));
    let doc = obj([("uri", uri.into()), ("text", text.into())]);
    input += &msg(None, "textDocument/didOpen", obj([("textDocument", doc)]));
    let line = text.lines().count() as u32 / 2;
    for i in 0..requests {
        let pos = obj([("line", line.into()), ("character", 8u32.into())]);
        let p = obj([
            ("textDocument", obj([("uri", uri.into())])),
            ("position", pos),
        ]);
        input += &msg(Some(i as u32 + 1), "textDocument/hover", p);
    }
    input += &msg(None, "exit", Json::Null);
    let t = Instant::now();
    let mut out = Vec::new();
    overrust_lsp::run(input.as_bytes(), &mut out).unwrap();
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let path = std::env::args().nth(1).expect("FILE");
    let text = std::fs::read_to_string(&path).unwrap();
    // Best of five, to keep scheduling noise out.
    let best = |n| (0..5).map(|_| session(&text, n)).fold(f64::MAX, f64::min);
    let open = best(0);
    let ten = best(10);
    println!(
        "{path}: {} lines; open + diagnostics {open:.1} ms; hover {:.1} ms each",
        text.lines().count(),
        (ten - open) / 10.0
    );
}
