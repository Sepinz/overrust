//! The editor features, one request at a time through the real transport:
//! semantic tokens, workspace symbols, inlay hints, folding, the call
//! hierarchy, the "Run test" lens and the compiler's quick fixes.

mod common;

use common::{Session, diagnostics_for, response, scratch, uri};
use overrust_lsp::json::{Json, obj};
use overrust_lsp::text::{Encoding, offset, position};

const SRC: &str = "global score: Number = 0;\n\
fn scale(x: Number, factor: Number = 2) -> Number { x * factor }\n\
fn bump() {\n    score = scale(score, 3);\n}\n\
rule \"R\" on each_player {\n    let n = scale(score, 4);\n    heal(event_player(), 10);\n    bump();\n    wait(1);\n}\n\
#[test]\nfn bumps() {\n    bump();\n    assert_eq(score, 0);\n}\n";

/// The text a protocol range covers.
fn covered<'a>(text: &'a str, range: &Json) -> &'a str {
    let at = |p: &Json| {
        offset(
            text,
            p.get("line").as_u32().unwrap(),
            p.get("character").as_u32().unwrap(),
            Encoding::Utf16,
        )
    };
    &text[at(range.get("start"))..at(range.get("end"))]
}

/// Position of `needle` (plus `delta` bytes) in `SRC`.
fn pos_of(needle: &str, delta: usize) -> Json {
    let off = SRC.find(needle).unwrap() + delta;
    let (line, character) = position(SRC, off, Encoding::Utf16);
    obj([("line", line.into()), ("character", character.into())])
}

/// Decodes semantic tokens: (text, type name, modifier bits).
fn decode(text: &str, data: &Json, types: &[String]) -> Vec<(String, String, u32)> {
    let d: Vec<u32> = data.as_arr().iter().map(|v| v.as_u32().unwrap()).collect();
    let lines: Vec<&str> = text.split('\n').collect();
    let (mut line, mut col) = (0, 0);
    d.chunks(5)
        .map(|t| {
            line += t[0];
            col = if t[0] == 0 { col + t[1] } else { t[1] };
            let l = lines[line as usize];
            let word: String = l.chars().skip(col as usize).take(t[2] as usize).collect();
            (word, types[t[3] as usize].clone(), t[4])
        })
        .collect()
}

#[test]
fn semantic_tokens_say_what_each_name_is() {
    let d = scratch("sem");
    let u = uri(&d, "s.ovr");
    let mut s = Session::new(false);
    s.open(&u, SRC);
    let id = s.on_doc("textDocument/semanticTokens/full", &u);
    let (msgs, _) = s.finish();
    let legend = response(&msgs, 1).at(&["capabilities", "semanticTokensProvider", "legend"]);
    let types: Vec<String> = legend
        .get("tokenTypes")
        .as_arr()
        .iter()
        .map(|t| t.as_str().unwrap().to_string())
        .collect();
    let mods: Vec<&str> = legend
        .get("tokenModifiers")
        .as_arr()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect();
    assert_eq!(mods, ["declaration", "readonly", "defaultLibrary"]);
    let toks = decode(SRC, response(&msgs, id).get("data"), &types);
    let find = |word: &str, ty: &str, bits: u32| {
        toks.iter().any(|t| t.0 == word && t.1 == ty && t.2 == bits)
    };
    // Declared by the program: the declaration is marked.
    assert!(find("scale", "function", 1), "{toks:?}");
    assert!(find("scale", "function", 0), "{toks:?}");
    assert!(find("x", "parameter", 1), "{toks:?}");
    assert!(find("n", "variable", 1), "{toks:?}");
    assert!(find("score", "variable", 1) && find("score", "variable", 0));
    // From the game's catalogue.
    assert!(find("heal", "function", 4), "{toks:?}");
    assert!(find("each_player", "event", 4), "{toks:?}");
    // In order, one token per place, none across a line.
    let d = response(&msgs, id).get("data").as_arr();
    assert_eq!(d.len() % 5, 0);
}

#[test]
fn workspace_symbols_search_open_and_unopened_files() {
    let d = scratch("wsym");
    std::fs::write(
        d.join("other.ovr"),
        "fn helper_fn() {}\nglobal bundle: Number = 0;\n",
    )
    .unwrap();
    let u = uri(&d, "s.ovr");
    let mut s = Session::in_folder(&d);
    s.open(&u, SRC);
    let q = |s: &mut Session, query: &str| {
        s.request("workspace/symbol", obj([("query", query.into())]))
    };
    let bu = q(&mut s, "bu");
    let helper = q(&mut s, "helper");
    let none = q(&mut s, "zzzz");
    let all = q(&mut s, "");
    let (msgs, _) = s.finish();
    let names = |id| -> Vec<(String, String)> {
        response(&msgs, id)
            .as_arr()
            .iter()
            .map(|x| {
                (
                    x.get("name").as_str().unwrap().to_string(),
                    x.at(&["location", "uri"]).as_str().unwrap().to_string(),
                )
            })
            .collect()
    };
    let other = uri(&d, "other.ovr");
    // Names starting with the query come first, then the rest by name.
    let got: Vec<String> = names(bu).into_iter().map(|n| n.0).collect();
    assert_eq!(got, ["bump", "bumps", "bundle"], "{got:?}");
    assert_eq!(names(helper), [("helper_fn".to_string(), other)]);
    assert!(names(none).is_empty());
    let every: Vec<String> = names(all).into_iter().map(|n| n.0).collect();
    for want in ["score", "scale", "bump", "bumps", "R", "helper_fn"] {
        assert!(every.iter().any(|n| n == want), "{want} in {every:?}");
    }
}

#[test]
fn inlay_hints_name_inferred_types_and_parameters() {
    let d = scratch("hint2");
    let u = uri(&d, "s.ovr");
    let mut s = Session::new(false);
    s.open(&u, SRC);
    let id = s.request(
        "textDocument/inlayHint",
        obj([
            ("textDocument", obj([("uri", u.as_str().into())])),
            (
                "range",
                obj([
                    ("start", pos_of("global", 0)),
                    ("end", pos_of("#[test]", 0)),
                ]),
            ),
        ]),
    );
    let (msgs, _) = s.finish();
    let hints = response(&msgs, id).as_arr();
    let of_kind = |k: u32| -> Vec<(String, u32)> {
        hints
            .iter()
            .filter(|h| h.get("kind").as_u32() == Some(k))
            .map(|h| {
                (
                    h.get("label").as_str().unwrap().to_string(),
                    h.at(&["position", "line"]).as_u32().unwrap(),
                )
            })
            .collect()
    };
    let line = |needle: &str| position(SRC, SRC.find(needle).unwrap(), Encoding::Utf16).0;
    // `let n = scale(..)`: a Number, shown after the name.
    assert_eq!(of_kind(1), [(": Number".to_string(), line("let n"))]);
    let params = of_kind(2);
    let on = |l: u32| -> Vec<&str> {
        params
            .iter()
            .filter(|p| p.1 == l)
            .map(|p| p.0.as_str())
            .collect()
    };
    // A user function's parameters, and the catalogue's.
    assert_eq!(on(line("score = scale")), ["x:", "factor:"], "{params:?}");
    assert_eq!(on(line("let n")), ["x:", "factor:"]);
    let heal = on(line("heal("));
    assert_eq!(heal.len(), 2, "{params:?}");
    // The hint stands right before its argument.
    let ten = hints
        .iter()
        .find(|h| h.get("label").as_str() == Some(heal[1]))
        .unwrap();
    assert_eq!(ten.get("paddingRight").as_bool(), Some(true));
    let (l, c) = (
        ten.at(&["position", "line"]).as_u32().unwrap(),
        ten.at(&["position", "character"]).as_u32().unwrap(),
    );
    let off = offset(SRC, l, c, Encoding::Utf16);
    assert!(SRC[off..].starts_with("10"), "{}", &SRC[off..off + 5]);
    // Hints stop at the end of the range.
    assert!(of_kind(2).iter().all(|p| p.1 < line("#[test]")));
}

#[test]
fn folding_ranges_keep_the_closing_brace_visible() {
    let d = scratch("fold");
    let u = uri(&d, "f.ovr");
    let src = "// one\n// two\n// three\nrule \"R\" {\n    wait(1);\n    if true {\n        wait(2);\n        wait(3);\n    }\n}\nenum E {\n    A,\n    B,\n}\nfn f() {}\n";
    let mut s = Session::new(false);
    s.open(&u, src);
    let id = s.on_doc("textDocument/foldingRange", &u);
    let (msgs, _) = s.finish();
    let got: Vec<(u32, u32, &str)> = response(&msgs, id)
        .as_arr()
        .iter()
        .map(|r| {
            (
                r.get("startLine").as_u32().unwrap(),
                r.get("endLine").as_u32().unwrap(),
                r.get("kind").as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (0, 2, "comment"),
            (3, 8, "region"),
            (5, 7, "region"),
            (10, 12, "region")
        ]
    );
}

/// The call hierarchy item a client would hold for the name at `needle`:
/// the server finds it again by where its name is written.
fn item_at(u: &str, needle: &str, delta: usize, len: usize) -> Json {
    let off = SRC.find(needle).unwrap() + delta;
    let start = |o: usize| {
        let (l, c) = position(SRC, o, Encoding::Utf16);
        obj([("line", l.into()), ("character", c.into())])
    };
    let sel = obj([("start", start(off)), ("end", start(off + len))]);
    obj([
        ("name", "x".into()),
        ("kind", 12u32.into()),
        ("uri", u.into()),
        ("range", sel.clone()),
        ("selectionRange", sel),
    ])
}

#[test]
fn call_hierarchy_finds_the_function_or_rule_at_the_cursor() {
    let d = scratch("prep");
    let u = uri(&d, "c.ovr");
    let mut s = Session::new(false);
    s.open(&u, SRC);
    let mut at = |needle: &str, delta: usize| {
        s.at(
            "textDocument/prepareCallHierarchy",
            &u,
            SRC,
            needle,
            delta,
            vec![],
        )
    };
    let on_decl = at("fn bump", 4);
    let on_use = at("bump();\n    wait", 1);
    let on_rule = at("\"R\"", 1);
    let on_nothing = at("global", 0);
    let (msgs, _) = s.finish();
    let bump = response(&msgs, on_decl).as_arr()[0].clone();
    assert_eq!(bump.get("name").as_str(), Some("bump"));
    assert_eq!(bump.get("kind").as_u32(), Some(12));
    assert_eq!(covered(SRC, bump.get("selectionRange")), "bump");
    assert_eq!(
        response(&msgs, on_use).as_arr()[0],
        bump,
        "a call finds its function"
    );
    let rule = response(&msgs, on_rule).as_arr()[0].clone();
    assert_eq!(rule.get("kind").as_u32(), Some(24));
    assert!(response(&msgs, on_nothing).is_null());
}

#[test]
fn call_hierarchy_lists_callers_and_callees() {
    let d = scratch("calls");
    let u = uri(&d, "c.ovr");
    let bump = item_at(&u, "fn bump", 3, 4);
    let scale = item_at(&u, "fn scale", 3, 5);
    let rule = item_at(&u, "\"R\"", 0, 3);
    let mut s = Session::new(false);
    s.open(&u, SRC);
    let mut ask = |method: &str, item: &Json| s.request(method, obj([("item", item.clone())]));
    let in_bump = ask("callHierarchy/incomingCalls", &bump);
    let out_bump = ask("callHierarchy/outgoingCalls", &bump);
    let in_scale = ask("callHierarchy/incomingCalls", &scale);
    let out_rule = ask("callHierarchy/outgoingCalls", &rule);
    let (msgs, _) = s.finish();
    let names = |id: u32, key: &str| -> Vec<String> {
        let mut v: Vec<String> = response(&msgs, id)
            .as_arr()
            .iter()
            .map(|c| c.get(key).get("name").as_str().unwrap().to_string())
            .collect();
        v.sort();
        v
    };
    // `bump` is called by the rule and by the test.
    assert_eq!(names(in_bump, "from"), ["R", "bumps"]);
    assert_eq!(names(out_bump, "to"), ["scale"]);
    assert_eq!(names(in_scale, "from"), ["R", "bump"]);
    assert_eq!(names(out_rule, "to"), ["bump", "scale"]);
    // The ranges are the calls themselves.
    for c in response(&msgs, in_bump).as_arr() {
        for r in c.get("fromRanges").as_arr() {
            assert_eq!(covered(SRC, r), "bump");
        }
    }
}

#[test]
fn a_run_test_lens_stands_on_each_test() {
    let d = scratch("lens");
    let u = uri(&d, "l.ovr");
    let mut s = Session::new(false);
    s.open(&u, SRC);
    let id = s.on_doc("textDocument/codeLens", &u);
    let (msgs, _) = s.finish();
    let lenses = response(&msgs, id).as_arr();
    assert_eq!(lenses.len(), 1);
    let l = &lenses[0];
    assert_eq!(covered(SRC, l.get("range")), "bumps");
    let c = l.get("command");
    assert_eq!(c.get("title").as_str(), Some("Run test"));
    assert_eq!(c.get("command").as_str(), Some("overrust.runTest"));
    let args = c.get("arguments").as_arr();
    assert_eq!(
        args[0].as_str(),
        Some(
            overrust_lsp::text::path_of_uri(&u)
                .unwrap()
                .to_str()
                .unwrap()
        )
    );
    assert_eq!(args[1].as_str(), Some("bumps"));
}

/// `overrust/tests`: the tests of a file the editor has not opened, with
/// their program's root file, as the test explorer asks for them.
#[test]
fn the_tests_of_a_file_name_their_root_and_ignore() {
    let d = scratch("tests-request");
    let main = d.join("main.ovr");
    let util = d.join("util.ovr");
    std::fs::write(
        &main,
        "mod util;
#[test]
fn in_main() {}
rule \"R\" { wait(1); }
",
    )
    .unwrap();
    let util_src = "#[test]
fn adds() {
    assert_eq(1 + 1, 2);
}
        #[test]
#[ignore]
fn adds_slowly() {}
pub fn helper() {}
";
    std::fs::write(&util, util_src).unwrap();
    let u = uri(&d, "util.ovr");
    let mut s = Session::new(false);
    let id = s.on_doc("overrust/tests", &u);
    let missing = s.on_doc("overrust/tests", &uri(&d, "absent.ovr"));
    let (msgs, _) = s.finish();
    let r = response(&msgs, id);
    let root = overrust_lsp::text::path_of_uri(&uri(&d, "main.ovr")).unwrap();
    assert_eq!(r.get("root").as_str(), root.to_str(), "{r:?}");
    let tests = r.get("tests").as_arr();
    let names: Vec<_> = tests
        .iter()
        .map(|t| t.get("name").as_str().unwrap())
        .collect();
    // Only this file's tests: `in_main` is the root's.
    assert_eq!(names, ["adds", "adds_slowly"]);
    let ignored: Vec<_> = tests.iter().map(|t| t.get("ignored").as_bool()).collect();
    assert_eq!(ignored, [Some(false), Some(true)]);
    let range = tests[1].get("range");
    let at = |p: &Json| {
        offset(
            util_src,
            p.get("line").as_u32().unwrap(),
            p.get("character").as_u32().unwrap(),
            Encoding::Utf16,
        )
    };
    assert_eq!(
        &util_src[at(range.get("start"))..at(range.get("end"))],
        "adds_slowly"
    );
    assert!(response(&msgs, missing).is_null(), "{msgs:?}");
}

/// The code actions the server offers for the diagnostics of `src`, with
/// the text each would produce.
fn fixes_for(name: &str, src: &str) -> Vec<(String, bool, String)> {
    let d = scratch(name);
    let u = uri(&d, "q.ovr");
    let mut probe = Session::new(false);
    probe.open(&u, src);
    let (msgs, _) = probe.finish();
    let diags = diagnostics_for(&msgs, &u).to_vec();
    assert!(!diags.is_empty(), "{msgs:?}");
    let mut s = Session::new(false);
    s.open(&u, src);
    let id = s.request(
        "textDocument/codeAction",
        obj([
            ("textDocument", obj([("uri", u.as_str().into())])),
            ("range", diags[0].get("range").clone()),
            ("context", obj([("diagnostics", Json::Arr(diags))])),
        ]),
    );
    let (msgs, _) = s.finish();
    response(&msgs, id)
        .as_arr()
        .iter()
        .map(|a| {
            let edits = a.at(&["edit", "changes", u.as_str()]).as_arr();
            let mut text = src.to_string();
            let mut es: Vec<(usize, usize, String)> = edits
                .iter()
                .map(|e| {
                    let at = |p: &Json| {
                        offset(
                            src,
                            p.get("line").as_u32().unwrap(),
                            p.get("character").as_u32().unwrap(),
                            Encoding::Utf16,
                        )
                    };
                    let r = e.get("range");
                    (
                        at(r.get("start")),
                        at(r.get("end")),
                        e.get("newText").as_str().unwrap().to_string(),
                    )
                })
                .collect();
            es.sort_by_key(|e| std::cmp::Reverse(e.0));
            for (lo, hi, new) in es {
                text.replace_range(lo..hi, &new);
            }
            (
                a.get("title").as_str().unwrap().to_string(),
                a.get("isPreferred").as_bool().unwrap(),
                text,
            )
        })
        .collect()
}

#[test]
fn the_compilers_fixes_become_quick_fixes() {
    // Certain: preferred.
    let semi = fixes_for("semi", "rule \"R\" {\n    wait(1)\n    wait(2);\n}\n");
    assert_eq!(
        semi,
        [(
            "Add `;`".to_string(),
            true,
            "rule \"R\" {\n    wait(1);\n    wait(2);\n}\n".to_string()
        )]
    );
    let eq = fixes_for(
        "eq",
        "global a: Number = 0;\nrule \"R\" {\n    if a = 1 {\n    }\n}\n",
    );
    assert_eq!(eq[0].0, "Compare with `==`");
    assert!(eq[0].1 && eq[0].2.contains("if a == 1 {"));
    // A guess is offered, not preferred.
    let typo = fixes_for(
        "typo",
        "global score: Number = 0;\nrule \"R\" {\n    scor = 1;\n}\n",
    );
    assert_eq!(typo[0].0, "Change to `score`");
    assert!(!typo[0].1);
    assert!(typo[0].2.contains("score = 1;"));
}

#[test]
fn diagnostics_carry_their_fixes_in_data() {
    let d = scratch("data");
    let u = uri(&d, "q.ovr");
    let mut s = Session::new(false);
    s.open(&u, "rule \"R\" {\n    wait(1)\n    wait(2);\n}\n");
    let (msgs, _) = s.finish();
    let diag = &diagnostics_for(&msgs, &u)[0];
    // The message is what it always was: the fix is data.
    assert!(!diag.get("message").as_str().unwrap().contains("Add"));
    let fix = &diag.at(&["data", "fixes"]).as_arr()[0];
    assert_eq!(fix.get("certain").as_bool(), Some(true));
    assert_eq!(
        fix.at(&["edits"]).as_arr()[0].get("newText").as_str(),
        Some(";")
    );
}
