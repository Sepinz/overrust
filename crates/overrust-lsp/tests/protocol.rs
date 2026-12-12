//! The server driven through its real transport: framed JSON-RPC in, framed
//! JSON-RPC out.

use overrust_lsp::json::{Json, obj, parse};
use overrust_lsp::text::{Encoding, position, uri_of_path};
use std::path::{Path, PathBuf};

const TOUR: &str = include_str!("../../overrust-compiler/tests/cases/tour.ovr");
const UNKNOWN: &str = include_str!("../../overrust-compiler/tests/cases/unknown.err.ovr");

fn frame(msg: &Json) -> String {
    let body = msg.to_string();
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// Splits the server's output into messages.
fn messages(out: &[u8]) -> Vec<Json> {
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

struct Session {
    input: String,
    next: u32,
}

impl Session {
    fn new(utf8: bool) -> Session {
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

    fn notify(&mut self, method: &str, params: Json) {
        let m = obj([
            ("jsonrpc", "2.0".into()),
            ("method", method.into()),
            ("params", params),
        ]);
        self.input.push_str(&frame(&m));
    }

    fn request(&mut self, method: &str, params: Json) -> u32 {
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

    fn open(&mut self, uri: &str, text: &str) {
        let doc = obj([
            ("uri", uri.into()),
            ("languageId", "overrust".into()),
            ("version", 1u32.into()),
            ("text", text.into()),
        ]);
        self.notify("textDocument/didOpen", obj([("textDocument", doc)]));
    }

    /// A request at the byte offset of `needle` (plus `delta`) in `text`.
    fn at(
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
    fn finish(mut self) -> (Vec<Json>, bool) {
        self.request("shutdown", Json::Null);
        self.notify("exit", Json::Null);
        let mut out = Vec::new();
        let clean = overrust_lsp::run(self.input.as_bytes(), &mut out).unwrap();
        (messages(&out), clean)
    }
}

fn response(msgs: &[Json], id: u32) -> &Json {
    msgs.iter()
        .find(|m| m.get("id").as_u32() == Some(id))
        .unwrap_or_else(|| panic!("no response {id}"))
        .get("result")
}

fn diagnostics_for<'a>(msgs: &'a [Json], uri: &str) -> &'a [Json] {
    msgs.iter()
        .rev()
        .find(|m| {
            m.get("method").as_str() == Some("textDocument/publishDiagnostics")
                && m.at(&["params", "uri"]).as_str() == Some(uri)
        })
        .map_or(&[], |m| m.at(&["params", "diagnostics"]).as_arr())
}

/// A fresh directory for a test's files.
fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("overrust-lsp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    overrust_lsp::text::normal(&d)
}

fn uri(dir: &Path, file: &str) -> String {
    uri_of_path(&dir.join(file))
}

#[test]
fn initialize_negotiates_the_position_encoding() {
    for (utf8, want) in [(true, "utf-8"), (false, "utf-16")] {
        let (msgs, clean) = Session::new(utf8).finish();
        assert!(clean);
        let caps = response(&msgs, 1).get("capabilities");
        assert_eq!(caps.get("positionEncoding").as_str(), Some(want));
        assert_eq!(caps.get("hoverProvider").as_bool(), Some(true));
    }
}

#[test]
fn diagnostics_and_quick_fixes() {
    let d = scratch("diag");
    let u = uri(&d, "unknown.ovr");
    let mut s = Session::new(false);
    s.open(&u, UNKNOWN);
    let (msgs, _) = {
        // First learn the diagnostics, then ask for fixes for them.
        let mut probe = Session::new(false);
        probe.open(&u, UNKNOWN);
        probe.finish()
    };
    let diags = diagnostics_for(&msgs, &u).to_vec();
    let codes: Vec<&str> = diags
        .iter()
        .filter_map(|d| d.get("code").as_str())
        .collect();
    assert_eq!(codes, ["E0410", "E0443", "E0313"], "{diags:?}");
    assert!(diags.iter().all(|d| d.get("severity").as_u32() == Some(1)));
    let range0 = diags[0].get("range");
    assert_eq!(range0.at(&["start", "line"]).as_u32(), Some(2));
    assert_eq!(range0.at(&["start", "character"]).as_u32(), Some(4));
    let ctx = obj([("diagnostics", Json::Arr(diags.clone()))]);
    let id = s.request(
        "textDocument/codeAction",
        obj([
            ("textDocument", obj([("uri", u.as_str().into())])),
            ("range", range0.clone()),
            ("context", ctx),
        ]),
    );
    let (msgs, _) = s.finish();
    let titles: Vec<&str> = response(&msgs, id)
        .as_arr()
        .iter()
        .filter_map(|a| a.get("title").as_str())
        .collect();
    assert_eq!(titles, ["Change to `score`", "Change to `big_message`"]);
}

#[test]
fn hover_definition_references_and_rename() {
    let d = scratch("nav");
    let u = uri(&d, "tour.ovr");
    let mut s = Session::new(false);
    s.open(&u, TOUR);
    let hover_var = s.at("textDocument/hover", &u, TOUR, "kills > 2", 1, vec![]);
    let hover_cat = s.at("textDocument/hover", &u, TOUR, "heal(", 0, vec![]);
    let hover_const = s.at("textDocument/hover", &u, TOUR, "p.kills = MAX", 11, vec![]);
    let hover_local = s.at("textDocument/hover", &u, TOUR, "p.kills", 0, vec![]);
    let def = s.at("textDocument/definition", &u, TOUR, "bump();", 0, vec![]);
    let ctx = obj([("includeDeclaration", true.into())]);
    let refs = s.at(
        "textDocument/references",
        &u,
        TOUR,
        "kills > MAX",
        0,
        vec![("context", ctx)],
    );
    let ren = s.at(
        "textDocument/rename",
        &u,
        TOUR,
        "kills > MAX",
        0,
        vec![("newName", "frags".into())],
    );
    let bad = s.at(
        "textDocument/rename",
        &u,
        TOUR,
        "kills > MAX",
        0,
        vec![("newName", "loop".into())],
    );
    let cat_ren = s.at("textDocument/prepareRename", &u, TOUR, "heal(", 0, vec![]);
    let (msgs, _) = s.finish();

    let text = |id| {
        response(&msgs, id)
            .at(&["contents", "value"])
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    assert!(
        text(hover_var).contains("player kills: Number"),
        "{}",
        text(hover_var)
    );
    assert!(text(hover_cat).contains("fn heal(") && text(hover_cat).contains("Workshop: `Heal`"));
    assert!(
        text(hover_const).contains("const MAX"),
        "{}",
        text(hover_const)
    );
    assert!(
        text(hover_local).contains("let p: Player"),
        "{}",
        text(hover_local)
    );

    let bump_decl = TOUR.find("fn bump").unwrap() + 3;
    let (line, col) = position(TOUR, bump_decl, Encoding::Utf16);
    let r = response(&msgs, def).get("range");
    assert_eq!(r.at(&["start", "line"]).as_u32(), Some(line));
    assert_eq!(r.at(&["start", "character"]).as_u32(), Some(col));

    // `kills` is declared once and used throughout the file (`p.kills`
    // included, as a player variable).
    let n = response(&msgs, refs).as_arr().len();
    let in_source = TOUR.matches("kills").count() - TOUR.matches("{kills}").count();
    assert!(n >= in_source - 1 && n <= in_source, "{n} of {in_source}");
    let edits = response(&msgs, ren).at(&["changes", u.as_str()]).as_arr();
    assert_eq!(edits.len(), n);
    assert!(
        edits
            .iter()
            .all(|e| e.get("newText").as_str() == Some("frags"))
    );
    assert!(response(&msgs, bad).is_null(), "keywords are not names");
    assert!(
        response(&msgs, cat_ren).is_null(),
        "catalog names are not renamed"
    );
}

#[test]
fn completion_and_signature_help() {
    let d = scratch("complete");
    let u = uri(&d, "c.ovr");
    let src = "player kills: Number = 0;\nrule \"R\" on each_player {\n    wait(1, WaitBehavior::);\n    heal(event_player(), );\n    event_player().k;\n    let mine = 2;\n    \n}\n";
    let mut s = Session::new(false);
    s.open(&u, src);
    let variants = s.at(
        "textDocument/completion",
        &u,
        src,
        "WaitBehavior::",
        14,
        vec![],
    );
    let methods = s.at("textDocument/completion", &u, src, ".k;", 2, vec![]);
    let general = s.at("textDocument/completion", &u, src, "    \n}", 4, vec![]);
    let sig = s.at(
        "textDocument/signatureHelp",
        &u,
        src,
        "heal(event_player(), ",
        21,
        vec![],
    );
    let sig_wait = s.at("textDocument/signatureHelp", &u, src, "wait(1", 5, vec![]);
    let (msgs, _) = s.finish();

    let labels = |r: &Json| -> Vec<String> {
        let list = if r.get("items").is_null() {
            r.as_arr()
        } else {
            r.get("items").as_arr()
        };
        list.iter()
            .filter_map(|i| i.get("label").as_str().map(str::to_string))
            .collect()
    };
    let v = labels(response(&msgs, variants));
    assert!(v.iter().any(|l| l == "AbortWhenFalse"), "{v:?}");
    let m = labels(response(&msgs, methods));
    assert!(m.iter().any(|l| l == "kills") && m.iter().any(|l| l == "is_alive"));
    let g = labels(response(&msgs, general));
    for want in ["mine", "kills", "wait", "rule", "Hero"] {
        assert!(g.iter().any(|l| l == want), "{want} missing");
    }
    let h = response(&msgs, sig);
    assert_eq!(h.get("activeParameter").as_u32(), Some(1));
    let label = h.get("signatures").as_arr()[0]
        .get("label")
        .as_str()
        .unwrap();
    assert!(label.starts_with("fn heal(player"), "{label}");
    assert_eq!(
        response(&msgs, sig_wait).get("activeParameter").as_u32(),
        Some(0)
    );
}

#[test]
fn formatting_and_symbols() {
    let d = scratch("fmt");
    let u = uri(&d, "f.ovr");
    let messy = "global  x : Number=1;\nrule \"A\"   { x+=1; }\nfn f(){}\nenum E { A, B }\n";
    let mut s = Session::new(false);
    s.open(&u, messy);
    let doc = obj([("textDocument", obj([("uri", u.as_str().into())]))]);
    let f = s.request("textDocument/formatting", doc.clone());
    let syms = s.request("textDocument/documentSymbol", doc);
    let (msgs, _) = s.finish();
    let edits = response(&msgs, f).as_arr();
    assert_eq!(edits.len(), 1);
    let new = edits[0].get("newText").as_str().unwrap();
    assert_eq!(
        overrust_syntax::format::format(new).unwrap(),
        new,
        "formatting is stable"
    );
    let names: Vec<&str> = response(&msgs, syms)
        .as_arr()
        .iter()
        .filter_map(|s| s.get("name").as_str())
        .collect();
    assert_eq!(names, ["x", "A", "f", "E"]);
    let e = &response(&msgs, syms).as_arr()[3];
    assert_eq!(e.get("children").as_arr().len(), 2);
}

#[test]
fn projects_span_modules() {
    let d = scratch("mods");
    std::fs::write(d.join("main.ovr"), "mod util;\nrule \"R\" { bump(); }\n").unwrap();
    let util = "pub fn bump() { wait(nope); }\n";
    std::fs::write(d.join("util.ovr"), util).unwrap();
    let (um, uu) = (uri(&d, "main.ovr"), uri(&d, "util.ovr"));
    let main = std::fs::read_to_string(d.join("main.ovr")).unwrap();
    let mut s = Session::new(false);
    // Opening the module alone checks the program it belongs to.
    s.open(&uu, util);
    let def = s.at("textDocument/definition", &um, &main, "bump();", 0, vec![]);
    let (msgs, _) = s.finish();
    let diags = diagnostics_for(&msgs, &uu);
    assert_eq!(diags.len(), 1, "{msgs:?}");
    assert!(diags[0].get("message").as_str().unwrap().contains("nope"));
    assert!(diagnostics_for(&msgs, &um).is_empty());
    let loc = response(&msgs, def);
    assert_eq!(loc.get("uri").as_str(), Some(uu.as_str()));
}

/// Analysis findings carry their confidence; a proven one is a warning and
/// a heuristic one a hint.
#[test]
fn analysis_findings_carry_their_confidence() {
    let d = scratch("analysis");
    let u = uri(&d, "a.ovr");
    let mut s = Session::new(false);
    s.open(
        &u,
        "global x: Number = 0;\n\
         rule \"spin\" { loop { x += 1; } }\n\
         rule \"count\" { while x < 10 { x += 1; } }\n",
    );
    let (msgs, clean) = s.finish();
    assert!(clean);
    let got: Vec<(Option<&str>, Option<f64>, Option<&str>)> = diagnostics_for(&msgs, &u)
        .iter()
        .filter(|d| d.get("code").as_str() == Some("W0601"))
        .map(|d| {
            (
                d.at(&["data", "confidence"]).as_str(),
                d.get("severity").as_f64(),
                d.get("code").as_str(),
            )
        })
        .collect();
    assert!(
        got.contains(&(Some("proven"), Some(2.0), Some("W0601"))),
        "{got:?}"
    );
    assert!(
        got.contains(&(Some("heuristic"), Some(4.0), Some("W0601"))),
        "{got:?}"
    );
}

/// The server-stability lints (W0612, W0615, W0616) reach the editor with
/// their confidence: a proven or possible one is a warning, a heuristic
/// one a hint.
#[test]
fn server_stability_lints_reach_the_editor() {
    let d = scratch("stability");
    let u = uri(&d, "s.ovr");
    let mut s = Session::new(false);
    s.open(
        &u,
        "global x: Number = 0;\nglobal h: TextId = null;\n\
         #[subroutine] fn timer() { wait(1); x += 1; }\n\
         rule \"restart\" { loop { start_rule(timer); wait(0.1); } }\n\
         rule \"each death\" on died(team: All, player: All) { start_rule(timer); }\n\
         rule \"remake\" { loop { destroy_hud_text(h); create_hud_text(all_players(), \"hi\"); h = last_text_id(); wait(0.1); } }\n\
         rule \"ray\" on ongoing_each_player(team: All, player: All) when ray_cast_hit_player(eye_position(event_player()), eye_position(event_player()) + facing_direction_of(event_player()) * 10, all_players(), event_player(), true) != null { x += 1; }\n",
    );
    let (msgs, clean) = s.finish();
    assert!(clean);
    // code, severity, confidence, line (0-based)
    let got: Vec<String> = diagnostics_for(&msgs, &u)
        .iter()
        .map(|d| {
            format!(
                "{} {} {} {}",
                d.get("code").as_str().unwrap_or(""),
                d.get("severity").as_f64().unwrap_or(0.0),
                d.at(&["data", "confidence"]).as_str().unwrap_or(""),
                d.at(&["range", "start", "line"]).as_f64().unwrap_or(-1.0),
            )
        })
        .collect();
    for want in [
        "W0612 2 proven 3",
        "W0612 4 heuristic 4",
        "W0616 2 proven 5",
        "W0615 2 possible 6",
    ] {
        assert!(got.iter().any(|g| g == want), "{want} in {got:?}");
    }
}

#[test]
fn edits_republish_and_errors_are_reported() {
    let d = scratch("edit");
    let u = uri(&d, "e.ovr");
    let mut s = Session::new(false);
    s.open(&u, "rule \"R\" { wait(x); }\n");
    let change = obj([("text", "rule \"R\" { wait(1); }\n".into())]);
    s.notify(
        "textDocument/didChange",
        obj([
            (
                "textDocument",
                obj([("uri", u.as_str().into()), ("version", 2u32.into())]),
            ),
            ("contentChanges", Json::Arr(vec![change])),
        ]),
    );
    let unknown = s.request("textDocument/typeDefinition", obj([]));
    let (msgs, clean) = s.finish();
    assert!(clean);
    let published: Vec<usize> = msgs
        .iter()
        .filter(|m| m.at(&["params", "uri"]).as_str() == Some(u.as_str()))
        .map(|m| m.at(&["params", "diagnostics"]).as_arr().len())
        .collect();
    assert_eq!(published, [1, 0]);
    let err = msgs
        .iter()
        .find(|m| m.get("id").as_u32() == Some(unknown))
        .unwrap();
    assert_eq!(err.at(&["error", "code"]).as_f64(), Some(-32601.0));
}

#[test]
fn exit_without_shutdown_is_not_clean() {
    let m = obj([("jsonrpc", "2.0".into()), ("method", "exit".into())]);
    let mut out = Vec::new();
    assert!(!overrust_lsp::run(frame(&m).as_bytes(), &mut out).unwrap());
    // Malformed JSON gets a parse error, and the server carries on.
    let input = "Content-Length: 3\r\n\r\n{x}".to_string() + &frame(&m);
    let mut out = Vec::new();
    overrust_lsp::run(input.as_bytes(), &mut out).unwrap();
    let msgs = messages(&out);
    assert_eq!(msgs[0].at(&["error", "code"]).as_f64(), Some(-32700.0));
}

/// Every request at every position of every prefix of a program: the server
/// must answer, never panic, whatever half-typed text it is given.
#[test]
fn requests_on_partial_text_never_panic() {
    let d = scratch("partial");
    let u = uri(&d, "p.ovr");
    let methods = [
        "textDocument/hover",
        "textDocument/definition",
        "textDocument/completion",
        "textDocument/signatureHelp",
        "textDocument/references",
    ];
    let cuts: Vec<usize> = TOUR.char_indices().map(|(i, _)| i).step_by(37).collect();
    for &cut in &cuts {
        let text = &TOUR[..cut];
        let mut s = Session::new(false);
        s.open(&u, text);
        for (k, (off, _)) in text.char_indices().step_by(23).enumerate() {
            let (line, character) = position(text, off, Encoding::Utf16);
            let ctx = obj([("includeDeclaration", true.into())]);
            s.request(
                methods[k % methods.len()],
                obj([
                    ("textDocument", obj([("uri", u.as_str().into())])),
                    (
                        "position",
                        obj([("line", line.into()), ("character", character.into())]),
                    ),
                    ("context", ctx),
                ]),
            );
        }
        let (msgs, clean) = s.finish();
        assert!(clean, "cut {cut}");
        assert!(msgs.iter().all(|m| m.get("error").is_null()), "cut {cut}");
    }
}

/// Occurrences of `word` as a whole name in `text`.
fn whole_words(text: &str, word: &str) -> usize {
    let b = text.as_bytes();
    let is_name = |c: u8| c == b'_' || c.is_ascii_alphanumeric();
    text.match_indices(word)
        .filter(|(i, _)| {
            let before = *i == 0 || !is_name(b[i - 1]);
            let after = b.get(i + word.len()).is_none_or(|&c| !is_name(c));
            before && after
        })
        .count()
}

/// Rename must reach every use, wherever the name appears: variable
/// arguments, type annotations, named arguments, and functions nothing
/// calls yet. A use it missed would be left with the old name.
#[test]
fn rename_reaches_every_use() {
    let d = scratch("rename");
    let u = uri(&d, "r.ovr");
    let src = "global score: Number = 0;\nglobal unused_by_rules: Number = 0;\nenum Mode { A, B }\n\
fn pick(m: Mode) -> Mode { m }\n\
fn scale(x: Number, factor: Number = 2) -> Number { x * factor }\n\
fn helper() { unused_by_rules = score + 1; }\n\
rule \"R\" {\n    let m: Mode = pick(Mode::A);\n    chase_global_var_over_time(score, 10, 2);\n    score = scale(x: score, factor: 3);\n}\n";
    let cases = [
        // (name, text the cursor is in, cursor offset in it, new name)
        ("score", "global score", 7, "points"),
        ("Mode", "enum Mode", 5, "Phase"),
        ("factor", "factor: Number", 0, "k"),
        ("unused_by_rules", "global unused_by_rules", 7, "spare"),
        ("helper", "fn helper", 3, "aid"),
    ];
    let mut s = Session::new(false);
    s.open(&u, src);
    let ids: Vec<u32> = cases
        .iter()
        .map(|(_, at, delta, new)| {
            s.at(
                "textDocument/rename",
                &u,
                src,
                at,
                *delta,
                vec![("newName", (*new).into())],
            )
        })
        .collect();
    let clash = s.at(
        "textDocument/rename",
        &u,
        src,
        "global score",
        7,
        vec![("newName", "pick".into())],
    );
    let local_clash = s.at(
        "textDocument/rename",
        &u,
        src,
        "fn scale(x",
        9,
        vec![("newName", "factor".into())],
    );
    let (msgs, _) = s.finish();
    for ((name, _, _, _), id) in cases.iter().zip(ids) {
        let edits = response(&msgs, id).at(&["changes", u.as_str()]).as_arr();
        assert_eq!(
            edits.len(),
            whole_words(src, name),
            "renaming `{name}`: {edits:?}"
        );
    }
    for id in [clash, local_clash] {
        let m = msgs
            .iter()
            .find(|m| m.get("id").as_u32() == Some(id))
            .unwrap();
        assert_eq!(m.at(&["error", "code"]).as_f64(), Some(-32803.0), "{m:?}");
    }
}

#[test]
fn closing_a_module_keeps_the_programs_diagnostics() {
    let d = scratch("close");
    std::fs::write(d.join("main.ovr"), "mod part;\nrule \"R\" { go(); }\n").unwrap();
    std::fs::write(d.join("part.ovr"), "pub fn go() { wait(oops); }\n").unwrap();
    let (um, up) = (uri(&d, "main.ovr"), uri(&d, "part.ovr"));
    let main = std::fs::read_to_string(d.join("main.ovr")).unwrap();
    let part = std::fs::read_to_string(d.join("part.ovr")).unwrap();
    let mut s = Session::new(false);
    s.open(&um, &main);
    s.open(&up, &part);
    s.notify(
        "textDocument/didClose",
        obj([("textDocument", obj([("uri", up.as_str().into())]))]),
    );
    let (msgs, _) = s.finish();
    // The error in the closed module is still reported: main.ovr is open.
    assert_eq!(diagnostics_for(&msgs, &up).len(), 1);
}

#[test]
fn module_declarations_and_cycles() {
    use overrust_lsp::server::declares_mod;
    assert!(declares_mod("mod util;", "util"));
    assert!(declares_mod("  pub   mod  util ;  // x", "util"));
    assert!(!declares_mod("mod utility;", "util"));
    assert!(!declares_mod("module util;", "util"));
    assert!(!declares_mod("// mod util;", "util"));
    // `a` and `b` include each other: the server must still answer.
    let d = scratch("cycle");
    std::fs::write(d.join("a.ovr"), "mod b;\n").unwrap();
    std::fs::write(d.join("b.ovr"), "mod a;\nrule \"R\" { wait(1); }\n").unwrap();
    let ub = uri(&d, "b.ovr");
    let b = std::fs::read_to_string(d.join("b.ovr")).unwrap();
    let mut s = Session::new(false);
    s.open(&ub, &b);
    let h = s.at("textDocument/hover", &ub, &b, "wait", 0, vec![]);
    let (msgs, clean) = s.finish();
    assert!(clean);
    assert!(!response(&msgs, h).is_null());
}

/// An OverPy project: each file of it gets its diagnostics, `#!mainFile`
/// leads to the main file, and other requests answer nothing.
#[test]
fn overpy_projects_get_diagnostics() {
    let d = scratch("opy");
    std::fs::write(
        d.join("main.opy"),
        "globalvar x\n#!include \"part.opy\"\nrule \"r\":\n    x = 1\n",
    )
    .unwrap();
    std::fs::write(
        d.join("part.opy"),
        "#!mainFile \"main.opy\"\nrule \"p\":\n    x = nope()\n",
    )
    .unwrap();
    let (um, up) = (uri(&d, "main.opy"), uri(&d, "part.opy"));
    let part = std::fs::read_to_string(d.join("part.opy")).unwrap();
    let mut s = Session::new(false);
    s.open(&up, &part);
    let id = s.request(
        "textDocument/hover",
        obj([
            ("textDocument", obj([("uri", up.as_str().into())])),
            (
                "position",
                obj([("line", 2.into()), ("character", 9.into())]),
            ),
        ]),
    );
    let (msgs, clean) = s.finish();
    assert!(clean);
    let diags = diagnostics_for(&msgs, &up);
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].at(&["range", "start", "line"]).as_u32(), Some(2));
    assert!(diagnostics_for(&msgs, &um).is_empty());
    assert!(response(&msgs, id).is_null());
}

/// Half-written OverPy gets diagnostics, never a crash.
#[test]
fn partial_overpy_never_panics() {
    let d = scratch("opy-partial");
    let u = uri(&d, "p.opy");
    let src = "globalvar x\nplayervar hp\nenum E:\n    A = 3\n    B\n\
               rule \"r\":\n    @Event eachPlayer\n    @Condition eventPlayer.hp > 2\n\
               if x == E.A:\n        x = [i * 2 for i in range(3)]\n    elif x:\n        \
               eventPlayer.hp = \"{} {}\".format(x, eventPlayer)\n    else:\n        goto RULE_START\n\
               def sub():\n    while x < 3:\n        x += 1\n        wait(0.1)\n";
    for (cut, _) in src.char_indices() {
        let mut s = Session::new(false);
        s.open(&u, &src[..cut]);
        let (msgs, clean) = s.finish();
        assert!(clean, "cut {cut}");
        assert!(msgs.iter().all(|m| m.get("error").is_null()), "cut {cut}");
    }
}

#[test]
fn ranged_changes_are_applied_in_order() {
    let d = scratch("ranged");
    let u = uri(&d, "r.ovr");
    let mut s = Session::new(false);
    s.open(&u, "rule \"R\" { wait(x); }\n");
    let pos = |c: u32| obj([("line", 0u32.into()), ("character", c.into())]);
    // `x` (column 16) becomes `1`, then `1` becomes `2`: no error left.
    let edit = |c: u32, t: &str| {
        obj([
            ("range", obj([("start", pos(c)), ("end", pos(c + 1))])),
            ("text", t.into()),
        ])
    };
    s.notify(
        "textDocument/didChange",
        obj([
            (
                "textDocument",
                obj([("uri", u.as_str().into()), ("version", 2u32.into())]),
            ),
            (
                "contentChanges",
                Json::Arr(vec![edit(16, "1"), edit(16, "2")]),
            ),
        ]),
    );
    let (msgs, _) = s.finish();
    let published: Vec<usize> = msgs
        .iter()
        .filter(|m| m.at(&["params", "uri"]).as_str() == Some(u.as_str()))
        .map(|m| m.at(&["params", "diagnostics"]).as_arr().len())
        .collect();
    assert_eq!(published, [1, 0]);
}

#[test]
fn an_oversized_message_is_skipped() {
    let m = obj([("jsonrpc", "2.0".into()), ("method", "exit".into())]);
    let n = (64 << 20) + 1;
    let mut input = format!("Content-Length: {n}\r\n\r\n").into_bytes();
    input.resize(input.len() + n, b' ');
    input.extend_from_slice(frame(&m).as_bytes());
    let mut out = Vec::new();
    overrust_lsp::run(input.as_slice(), &mut out).unwrap();
    let msgs = messages(&out);
    assert_eq!(msgs[0].at(&["error", "code"]).as_f64(), Some(-32700.0));
}

#[test]
fn inlay_hints_show_the_elements_of_each_line() {
    let d = scratch("hints");
    let u = uri(&d, "h.ovr");
    // Line 3 is dropped by optimisation (it can never run), line 2 stays;
    // line 6 is inlined twice.
    let src = "global x: Number = 0;\nrule \"r\" {\n    x = 1;\n    abort();\n    x = 2;\n}\n\
               fn add() {\n    x += 1;\n}\nrule \"s\" {\n    add();\n    add();\n}\n";
    let mut s = Session::new(false);
    s.open(&u, src);
    let doc = obj([
        ("textDocument", obj([("uri", u.as_str().into())])),
        (
            "range",
            obj([
                (
                    "start",
                    obj([("line", 0u32.into()), ("character", 0u32.into())]),
                ),
                (
                    "end",
                    obj([("line", 20u32.into()), ("character", 0u32.into())]),
                ),
            ]),
        ),
    ]);
    let h = s.request("textDocument/inlayHint", doc.clone());
    // A second request with no edit in between is answered from the cache.
    let h2 = s.request("textDocument/inlayHint", doc);
    let (msgs, _) = s.finish();
    let hints: Vec<(u32, String)> = response(&msgs, h)
        .as_arr()
        .iter()
        .map(|h| {
            (
                h.at(&["position", "line"]).as_u32().unwrap(),
                h.get("label").as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(response(&msgs, h2).as_arr().len(), hints.len());
    let label = |line: u32| {
        hints
            .iter()
            .find(|h| h.0 == line)
            .map(|h| h.1.clone())
            .unwrap_or_default()
    };
    assert!(label(2).ends_with(" elements"), "{hints:?}");
    assert!(label(4).starts_with("0 elements ("), "{hints:?}");
    let one: u32 = label(2).split(' ').next().unwrap().parse().unwrap();
    assert_eq!(label(7), format!("{} elements", 2 * one), "{hints:?}");
    // At the end of its line.
    let at = response(&msgs, h)
        .as_arr()
        .iter()
        .find(|h| h.at(&["position", "line"]).as_u32() == Some(2))
        .map(|h| h.at(&["position", "character"]).as_u32());
    assert_eq!(at, Some(Some(10)));
}

/// A header line without end, or not UTF-8, costs no memory and does not
/// end the session: it is a header the server does not know.
#[test]
fn odd_header_lines_are_ignored() {
    let ping = obj([
        ("jsonrpc", "2.0".into()),
        ("id", 7u32.into()),
        ("method", "shutdown".into()),
    ]);
    let mut input = b"X-Odd: \xff\xfe\r\n".to_vec();
    input.extend_from_slice(b"X-Long: ");
    input.resize(input.len() + (8 << 20), b'x');
    input.extend_from_slice(b"\r\n");
    input.extend_from_slice(frame(&ping).as_bytes());
    let mut out = Vec::new();
    overrust_lsp::run(input.as_slice(), &mut out).unwrap();
    let msgs = messages(&out);
    assert_eq!(msgs.len(), 1, "{msgs:?}");
    assert_eq!(msgs[0].get("id").as_f64(), Some(7.0));
}

#[test]
fn a_long_line_is_read_whole_but_kept_short() {
    use overrust_lsp::server::read_line_capped;
    let mut r = std::io::BufReader::with_capacity(16, &b"abcdefghijklmnopqrstuvwxyz\nrest"[..]);
    let mut buf = Vec::new();
    assert_eq!(read_line_capped(&mut r, &mut buf, 5).unwrap(), 27);
    assert_eq!(buf, b"abcde");
    buf.clear();
    assert_eq!(read_line_capped(&mut r, &mut buf, 5).unwrap(), 4);
    assert_eq!(buf, b"rest");
    buf.clear();
    assert_eq!(read_line_capped(&mut r, &mut buf, 5).unwrap(), 0);
}

/// The text a range covers, for UTF-16 positions.
fn covered<'a>(text: &'a str, range: &Json) -> &'a str {
    let at = |p: &Json| {
        overrust_lsp::text::offset(
            text,
            p.get("line").as_u32().unwrap(),
            p.get("character").as_u32().unwrap(),
            Encoding::Utf16,
        )
    };
    &text[at(range.get("start"))..at(range.get("end"))]
}

/// `text` with text edits applied (UTF-16 positions).
fn apply(text: &str, edits: &[Json]) -> String {
    let at = |p: &Json| {
        overrust_lsp::text::offset(
            text,
            p.get("line").as_u32().unwrap(),
            p.get("character").as_u32().unwrap(),
            Encoding::Utf16,
        )
    };
    let mut spans: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            let r = e.get("range");
            (
                at(r.get("start")),
                at(r.get("end")),
                e.get("newText").as_str().unwrap(),
            )
        })
        .collect();
    spans.sort_by_key(|s| std::cmp::Reverse(s.0));
    let mut out = text.to_string();
    for (lo, hi, new) in spans {
        out.replace_range(lo..hi, new);
    }
    out
}

/// A program whose format strings name variables every way the lexer
/// accepts: repeated, several in one string, spaced, next to escaped braces
/// and quotes, and after characters of one, two and four UTF-8 bytes (one
/// and two UTF-16 units).
const FORMATS: &str = "global score: Number = 0;\nglobal max_hp: Number = 0;\n\
rule \"R\" {\n    let n = 1;\n    \
small_message(all_players(), format!(\"{score} {score}/{max_hp}\"));\n    \
small_message(all_players(), format!(\"\\\"q\\\" \\n {{score}} { score } {n}\"));\n    \
small_message(all_players(), format!(\"\u{e9}\u{1F600} \\u{1F600} {} {max_hp} {score}\", n));\n    \
score += max_hp;\n}\n";

/// Renaming a name read inside format strings changes that name and nothing
/// else: the strings' other text, the escaped `{{score}}`, the other names.
#[test]
fn rename_inside_format_strings_changes_only_the_name() {
    let d = scratch("fmt-rename");
    let u = uri(&d, "f.ovr");
    let mut s = Session::new(false);
    s.open(&u, FORMATS);
    let cases = [
        ("global score", 7, "points"),
        ("{max_hp}\"));", 1, "life"),
        ("{n}", 1, "k"),
    ];
    let ids: Vec<u32> = cases
        .iter()
        .map(|(at, delta, new)| {
            s.at(
                "textDocument/rename",
                &u,
                FORMATS,
                at,
                *delta,
                vec![("newName", (*new).into())],
            )
        })
        .collect();
    let refs = s.at(
        "textDocument/references",
        &u,
        FORMATS,
        "{score}/",
        1,
        vec![("context", obj([("includeDeclaration", true.into())]))],
    );
    let hl = s.at(
        "textDocument/documentHighlight",
        &u,
        FORMATS,
        "{ score }",
        3,
        vec![],
    );
    let hover = s.at(
        "textDocument/hover",
        &u,
        FORMATS,
        "{max_hp} {score}",
        2,
        vec![],
    );
    let def = s.at(
        "textDocument/definition",
        &u,
        FORMATS,
        "{max_hp} {score}",
        11,
        vec![],
    );
    let (msgs, _) = s.finish();

    let want = [
        FORMATS
            .replace("score:", "points:")
            .replace("{score}", "{points}")
            .replace("{{points}}", "{{score}}")
            .replace("{ score }", "{ points }")
            .replace("score +=", "points +="),
        FORMATS.replace("max_hp", "life"),
        FORMATS
            .replace("let n", "let k")
            .replace("{n}", "{k}")
            .replace(", n)", ", k)"),
    ];
    for ((id, want), (at, _, new)) in ids.iter().zip(&want).zip(&cases) {
        let edits = response(&msgs, *id).at(&["changes", u.as_str()]).as_arr();
        let got = apply(FORMATS, edits);
        assert_eq!(&got, want, "renaming at `{at}` to `{new}`");
        // The renamed program still compiles cleanly.
        let mut check = Session::new(false);
        let u2 = uri(&d, "renamed.ovr");
        check.open(&u2, &got);
        let (m2, _) = check.finish();
        assert!(
            diagnostics_for(&m2, &u2).is_empty(),
            "{:?}",
            diagnostics_for(&m2, &u2)
        );
    }
    let refs = response(&msgs, refs).as_arr();
    assert_eq!(refs.len(), 1 + 4 + 1, "{refs:?}");
    for r in refs {
        assert_eq!(covered(FORMATS, r.get("range")), "score");
    }
    let hl = response(&msgs, hl).as_arr();
    assert_eq!(hl.len(), 6, "{hl:?}");
    for h in hl {
        assert_eq!(covered(FORMATS, h.get("range")), "score");
    }
    let hover = response(&msgs, hover);
    assert_eq!(covered(FORMATS, hover.get("range")), "max_hp");
    assert!(
        hover
            .at(&["contents", "value"])
            .as_str()
            .unwrap()
            .contains("max_hp")
    );
    let def = response(&msgs, def);
    assert_eq!(covered(FORMATS, def.get("range")), "score");
    assert_eq!(def.at(&["range", "start", "line"]).as_u32(), Some(0));
}

/// Errors inside a format string point at the part that is wrong, and the
/// "did you mean" fix replaces only the misspelt name.
#[test]
fn format_string_errors_point_inside_the_string() {
    let d = scratch("fmt-diag");
    let u = uri(&d, "e.ovr");
    let src = "global score: Number = 0;\nrule \"R\" {\n    \
small_message(all_players(), format!(\"\u{1F600} \\\"{scroe}\\\" {}\", 1));\n    \
small_message(all_players(), format!(\"a {} b {}\", 1));\n    \
small_message(all_players(), format!(\"a } b\"));\n    \
small_message(all_players(), format!(\"\u{e9} {score\"));\n}\n";
    let (msgs, _) = {
        let mut probe = Session::new(false);
        probe.open(&u, src);
        probe.finish()
    };
    let diags = diagnostics_for(&msgs, &u).to_vec();
    let got: Vec<(&str, &str)> = diags
        .iter()
        .map(|d| {
            (
                d.get("code").as_str().unwrap(),
                covered(src, d.get("range")),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("E0410", "scroe"),
            ("E0433", "{}"),
            ("E0434", "}"),
            ("E0432", "{score")
        ],
        "{diags:?}"
    );
    let mut s = Session::new(false);
    s.open(&u, src);
    let id = s.request(
        "textDocument/codeAction",
        obj([
            ("textDocument", obj([("uri", u.as_str().into())])),
            ("range", diags[0].get("range").clone()),
            (
                "context",
                obj([("diagnostics", Json::Arr(vec![diags[0].clone()]))]),
            ),
        ]),
    );
    let (msgs, _) = s.finish();
    let actions = response(&msgs, id).as_arr();
    assert_eq!(actions.len(), 1, "{actions:?}");
    let edits = actions[0].at(&["edit", "changes", u.as_str()]).as_arr();
    assert_eq!(apply(src, edits), src.replace("{scroe}", "{score}"));
}

/// Rename never writes over text that is not the name: where a use is
/// written another way (an escape inside a format string), it refuses.
#[test]
fn rename_refuses_a_use_written_with_escapes() {
    let d = scratch("fmt-escape");
    let u = uri(&d, "x.ovr");
    let src = "global score: Number = 0;\nrule \"R\" {\n    \
small_message(all_players(), format!(\"{\\u{73}core}\"));\n}\n";
    let mut s = Session::new(false);
    s.open(&u, src);
    let id = s.at(
        "textDocument/rename",
        &u,
        src,
        "global score",
        7,
        vec![("newName", "points".into())],
    );
    let (msgs, _) = s.finish();
    assert!(
        diagnostics_for(&msgs, &u).is_empty(),
        "{:?}",
        diagnostics_for(&msgs, &u)
    );
    let m = msgs
        .iter()
        .find(|m| m.get("id").as_u32() == Some(id))
        .unwrap();
    assert!(matches!(m.get("result"), Json::Null), "{m:?}");
    let msg = m.at(&["error", "message"]).as_str().unwrap_or("");
    assert!(msg.contains("on line 3"), "{m:?}");
}

/// Rename refuses a new name that would make a use mean something else: a
/// global renamed to the name of a local of a function that reads it, a
/// variant renamed to another variant of its enum, a local renamed to
/// another local of its function. A name nothing clashes with is renamed.
#[test]
fn rename_refuses_names_that_would_capture_a_use() {
    let d = scratch("capture");
    let u = uri(&d, "c.ovr");
    let src = "global g: Number = 0;\nenum Mode { A, B }\n\
fn f() {\n    let x = 5;\n    let y = Mode::A;\n    g = x + g;\n}\n\
rule \"R\" {\n    let k = 1;\n    let m = Mode::B;\n    g = k;\n    f();\n}\n";
    let mut s = Session::new(false);
    s.open(&u, src);
    let refused = [
        ("global g", 7, "x"),
        ("A, B", 0, "B"),
        ("let k", 4, "m"),
        ("let x", 4, "y"),
    ];
    let ids: Vec<u32> = refused
        .iter()
        .map(|(at, delta, new)| {
            s.at(
                "textDocument/rename",
                &u,
                src,
                at,
                *delta,
                vec![("newName", (*new).into())],
            )
        })
        .collect();
    let ok = s.at(
        "textDocument/rename",
        &u,
        src,
        "global g",
        7,
        vec![("newName", "total".into())],
    );
    let (msgs, _) = s.finish();
    for ((at, _, new), id) in refused.iter().zip(ids) {
        let m = msgs
            .iter()
            .find(|m| m.get("id").as_u32() == Some(id))
            .unwrap();
        assert_eq!(
            m.at(&["error", "code"]).as_f64(),
            Some(-32803.0),
            "renaming at `{at}` to `{new}`: {m:?}"
        );
    }
    let edits = response(&msgs, ok).at(&["changes", u.as_str()]).as_arr();
    assert_eq!(
        apply(src, edits),
        src.replace("g =", "total =")
            .replace("+ g", "+ total")
            .replace("global g", "global total")
    );
}

/// The standard library is not the user's to edit: renaming one of its
/// functions is refused, and no location the server sends names a file
/// that is not a `file:` URI (`<std>/math.ovr` is not one).
#[test]
fn the_standard_library_is_not_renamed_or_linked() {
    let d = scratch("stdrename");
    let u = uri(&d, "s.ovr");
    let src =
        "use std::math::*;\nglobal g: Number = 0;\nrule \"R\" {\n    g = clamp(g, 0, 3);\n}\n";
    let mut s = Session::new(false);
    s.open(&u, src);
    let rename = s.at(
        "textDocument/rename",
        &u,
        src,
        "clamp(g",
        1,
        vec![("newName", "limit".into())],
    );
    let prepare = s.at("textDocument/prepareRename", &u, src, "clamp(g", 1, vec![]);
    let def = s.at("textDocument/definition", &u, src, "clamp(g", 1, vec![]);
    let refs = s.at(
        "textDocument/references",
        &u,
        src,
        "clamp(g",
        1,
        vec![("context", obj([("includeDeclaration", true.into())]))],
    );
    let (msgs, _) = s.finish();
    let m = msgs
        .iter()
        .find(|m| m.get("id").as_u32() == Some(rename))
        .unwrap();
    assert_ne!(*m.get("error"), Json::Null, "{m:?}");
    assert_eq!(*response(&msgs, prepare), Json::Null);
    let mut uris = Vec::new();
    for id in [def, refs] {
        let r = response(&msgs, id);
        let list = match r.as_arr().is_empty() {
            true if r.get("uri").as_str().is_some() => vec![r.clone()],
            _ => r.as_arr().to_vec(),
        };
        uris.extend(
            list.iter()
                .filter_map(|l| l.get("uri").as_str().map(str::to_string)),
        );
    }
    assert!(uris.iter().all(|x| x.starts_with("file:")), "{uris:?}");
}

/// Text in a `.opy` file that also parses as OverRust is not rewritten in
/// OverRust's style.
#[test]
fn overpy_files_are_not_formatted() {
    let d = scratch("opyfmt");
    let u = uri(&d, "m.opy");
    let src = "rule  \"r\"  {  }\n";
    let mut s = Session::new(false);
    s.open(&u, src);
    let id = s.request(
        "textDocument/formatting",
        obj([
            ("textDocument", obj([("uri", u.as_str().into())])),
            (
                "options",
                obj([("tabSize", Json::Num(4.0)), ("insertSpaces", true.into())]),
            ),
        ]),
    );
    let (msgs, _) = s.finish();
    assert_eq!(*response(&msgs, id), Json::Null);
}

const GENERICS: &str = "trait Scored { fn score(self) -> Number; }\n\
impl Scored for Number { fn score(self) -> Number { self } }\n\
fn best<T: Scored>(a: T, b: T) -> T { if a.score() > b.score() { a } else { b } }\n\
global out: Number = 0;\n\
rule \"R\" { out = best(3, 4); out = out.score(); }\n";

#[test]
fn hover_shows_generics_and_traits() {
    let d = scratch("generics");
    let u = uri(&d, "g.ovr");
    let mut s = Session::new(false);
    s.open(&u, GENERICS);
    let hover_fn = s.at("textDocument/hover", &u, GENERICS, "best(3", 0, vec![]);
    let hover_trait = s.at("textDocument/hover", &u, GENERICS, "Scored for", 0, vec![]);
    let hover_method = s.at("textDocument/hover", &u, GENERICS, "score();", 0, vec![]);
    let (msgs, _) = s.finish();
    let text = |id| {
        response(&msgs, id)
            .at(&["contents", "value"])
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    assert!(
        text(hover_fn).contains("fn best<T: Scored>(a: T, b: T) -> T"),
        "{}",
        text(hover_fn)
    );
    assert!(
        text(hover_trait).contains("trait Scored"),
        "{}",
        text(hover_trait)
    );
    assert!(
        text(hover_method).contains("fn score("),
        "{}",
        text(hover_method)
    );
}

#[test]
fn completion_offers_workshop_and_overpy_names() {
    let d = scratch("complete-alias");
    let u = uri(&d, "a.ovr");
    let src = "global n: Number = 0;\nrule \"R\" {\n    getAllP\n    AllPla\n    \n}\n";
    let mut s = Session::new(false);
    s.open(&u, src);
    let opy = s.at("textDocument/completion", &u, src, "getAllP", 7, vec![]);
    let ws = s.at("textDocument/completion", &u, src, "AllPla", 6, vec![]);
    let empty = s.at("textDocument/completion", &u, src, "    \n}", 4, vec![]);
    let (msgs, _) = s.finish();
    let find = |id: u32, label: &str| {
        response(&msgs, id)
            .get("items")
            .as_arr()
            .iter()
            .find(|i| i.get("label").as_str() == Some(label))
            .cloned()
    };
    // The item shows the other name and inserts this one.
    let a = find(opy, "getAllPlayers").expect("the OverPy name");
    assert_eq!(a.get("insertText").as_str(), Some("all_players"));
    assert!(a.get("detail").as_str().unwrap().contains("OverPy"));
    let w = find(ws, "AllPlayers").expect("the Workshop name");
    assert_eq!(w.get("insertText").as_str(), Some("all_players"));
    // Only a typed word brings them: an empty one lists the names as before.
    assert!(find(empty, "getAllPlayers").is_none());
    assert!(find(empty, "all_players").is_some());
}
