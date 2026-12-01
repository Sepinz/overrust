//! The protocol, without running tools (crates/overrust-cli/tests/mcp.rs
//! runs them, against the built binary).

use super::{handle, tools::Server};
use overrust_lsp::json::{Json, parse};

fn ask(s: &mut Server, msg: &str) -> Json {
    handle(s, msg).expect("a reply")
}

#[test]
fn initialize_names_the_server_and_its_capabilities() {
    let mut s = Server::with_exe("overrust".into());
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
    );
    assert_eq!(
        r.at(&["result", "protocolVersion"]).as_str(),
        Some("2025-03-26")
    );
    assert_eq!(
        r.at(&["result", "serverInfo", "name"]).as_str(),
        Some("overrust")
    );
    assert!(!r.at(&["result", "capabilities", "tools"]).is_null());
    // A version it does not know: its own.
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2099-01-01"}}"#,
    );
    assert_eq!(
        r.at(&["result", "protocolVersion"]).as_str(),
        Some(super::PROTOCOL)
    );
}

#[test]
fn notifications_get_no_reply_and_unknown_methods_an_error() {
    let mut s = Server::with_exe("overrust".into());
    assert!(
        handle(
            &mut s,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        )
        .is_none()
    );
    let r = ask(&mut s, r#"{"jsonrpc":"2.0","id":"a","method":"nope"}"#);
    assert_eq!(r.at(&["error", "code"]).as_f64(), Some(-32601.0));
    assert_eq!(r.get("id").as_str(), Some("a"));
    let r = ask(&mut s, "{not json");
    assert_eq!(r.at(&["error", "code"]).as_f64(), Some(-32700.0));
}

#[test]
fn every_tool_has_a_schema_and_a_description() {
    let mut s = Server::with_exe("overrust".into());
    let r = ask(&mut s, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let tools = r.at(&["result", "tools"]).as_arr();
    assert!(tools.len() >= 16, "{}", tools.len());
    for t in tools {
        let name = t.get("name").as_str().unwrap();
        assert!(name.starts_with("overrust_"), "{name}");
        assert!(
            t.get("description").as_str().is_some_and(|d| d.len() > 20),
            "{name}"
        );
        assert_eq!(
            t.at(&["inputSchema", "type"]).as_str(),
            Some("object"),
            "{name}"
        );
    }
    // The text it lists round-trips through the JSON parser.
    assert!(parse(&r.to_string()).is_ok());
}

#[test]
fn documents_are_resources() {
    let mut s = Server::with_exe("overrust".into());
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":1,"method":"resources/list"}"#,
    );
    let list = r.at(&["result", "resources"]).as_arr();
    assert!(
        list.iter()
            .any(|x| x.get("uri").as_str() == Some("overrust://docs/language"))
    );
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":2,"method":"resources/read","params":{"uri":"overrust://docs/debugging"}}"#,
    );
    let text = r.at(&["result", "contents"]).as_arr()[0]
        .get("text")
        .as_str()
        .unwrap();
    assert!(text.starts_with("# Debugging"));
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"overrust://docs/nope"}}"#,
    );
    assert!(!r.get("error").is_null());
}

#[test]
fn tool_errors_are_results_the_agent_can_read() {
    let mut s = Server::with_exe("overrust".into());
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"overrust_check","arguments":{}}}"#,
    );
    assert_eq!(r.at(&["result", "isError"]).as_bool(), Some(true));
    let text = r.at(&["result", "content"]).as_arr()[0]
        .get("text")
        .as_str()
        .unwrap();
    assert!(text.contains("`path`"), "{text}");
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"overrust_nope","arguments":{}}}"#,
    );
    assert_eq!(r.at(&["result", "isError"]).as_bool(), Some(true));
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"overrust_debug_command","arguments":{"session":9,"command":"next"}}}"#,
    );
    assert_eq!(r.at(&["result", "isError"]).as_bool(), Some(true));
}

#[test]
fn docs_tool_lists_topics() {
    let mut s = Server::with_exe("overrust".into());
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"overrust_docs","arguments":{}}}"#,
    );
    let text = r.at(&["result", "content"]).as_arr()[0]
        .get("text")
        .as_str()
        .unwrap();
    assert!(
        text.contains("language") && text.contains("debugging"),
        "{text}"
    );
}

#[test]
fn a_debugging_session_in_process() {
    let mut s = Server::with_exe("overrust".into());
    let src = "global n: Number = 0;\\n#[test]\\nfn t() {\\n    n = 4;\\n    n += 1;\\n    assert_eq(n, 5);\\n}\\n";
    let r = ask(
        &mut s,
        &format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"overrust_debug_start","arguments":{{"source":"{src}","test":"t","breakpoints":["5"]}}}}}}"#
        ),
    );
    let text = r.at(&["result", "content"]).as_arr()[0]
        .get("text")
        .as_str()
        .unwrap()
        .to_string();
    assert!(text.starts_with("session 1"), "{text}");
    assert!(text.contains("(breakpoint 1)"), "{text}");
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"overrust_debug_command","arguments":{"session":1,"commands":["print n","next","print n","back","print n"]}}}"#,
    );
    let text = r.at(&["result", "content"]).as_arr()[0]
        .get("text")
        .as_str()
        .unwrap()
        .to_string();
    let values: Vec<&str> = text.lines().filter(|l| l.starts_with("n = ")).collect();
    assert_eq!(values, ["n = 4", "n = 5", "n = 4"], "{text}");
    let r = ask(
        &mut s,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"overrust_debug_stop","arguments":{"session":1}}}"#,
    );
    assert_eq!(r.at(&["result", "isError"]).as_bool(), Some(false));
    s.close();
}
