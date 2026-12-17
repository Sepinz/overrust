//! The shape of a file: folding ranges, "Run test" lenses, and the symbols
//! of the whole workspace.

use crate::server::{Project, Server, name_of_uri};
use crate::text::LineIndex;
use crate::walk::{Node, all_items, walk};
use overrust_json::{Json, obj};
use overrust_syntax::Span;
use overrust_syntax::ast::{ItemKind, StmtKind};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

const SYM_MODULE: u32 = 2;
const SYM_ENUM: u32 = 10;
const SYM_FUNCTION: u32 = 12;
const SYM_VARIABLE: u32 = 13;
const SYM_CONSTANT: u32 = 14;
const SYM_STRUCT: u32 = 23;
const SYM_EVENT: u32 = 24;
const SYM_METHOD: u32 = 6;

/// `textDocument/foldingRange`: blocks, items with a body, `match`
/// statements and runs of comment lines.
pub fn folding<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let name = name_of_uri(p.at(&["textDocument", "uri"]).as_str().unwrap_or(""));
    let Some(text) = s.text_of(&name) else {
        return Json::Arr(Vec::new());
    };
    let lines = LineIndex::new(&text, s.enc);
    let mut found: BTreeSet<(u32, u32, &'static str)> = BTreeSet::new();
    if let Some(pr) = s.project(&name)
        && let Some(file) = pr.file(&name)
    {
        let f = pr.sm.file(file);
        let (base, end) = (f.base, f.end());
        // A range keeps the line of its closing brace visible.
        let mut add = |sp: Span| {
            if sp.lo < base || sp.hi > end || sp.hi <= sp.lo {
                return;
            }
            let (a, _) = lines.position((sp.lo - base) as usize);
            let (b, _) = lines.position((sp.hi - 1 - base) as usize);
            if b > a + 1 {
                found.insert((a, b - 1, "region"));
            }
        };
        let ast = &pr.analysis.ast;
        for it in all_items(ast) {
            if matches!(
                it.kind,
                ItemKind::Struct { .. }
                    | ItemKind::Enum { .. }
                    | ItemKind::Impl { .. }
                    | ItemKind::Trait { .. }
                    | ItemKind::Settings { .. }
            ) {
                add(it.span);
            }
        }
        walk(ast, &mut |n| match n {
            Node::Block(b) => add(b.span),
            Node::Stmt(st) if matches!(st.kind, StmtKind::Match { .. }) => add(st.span),
            Node::Stmt(_) => {}
        });
    }
    // Two or more `//` lines in a row fold into the first.
    let mut run: Option<u32> = None;
    let all: Vec<&str> = text.split('\n').collect();
    for (i, l) in all.iter().enumerate() {
        let i = i as u32;
        let comment = l.trim_start().starts_with("//");
        match (comment, run) {
            (true, None) => run = Some(i),
            (false, Some(a)) => {
                if i - 1 > a {
                    found.insert((a, i - 1, "comment"));
                }
                run = None;
            }
            _ => {}
        }
    }
    if let Some(a) = run
        && all.len() as u32 - 1 > a
    {
        found.insert((a, all.len() as u32 - 1, "comment"));
    }
    Json::Arr(
        found
            .into_iter()
            .map(|(a, b, kind)| {
                obj([
                    ("startLine", a.into()),
                    ("endLine", b.into()),
                    ("kind", kind.into()),
                ])
            })
            .collect(),
    )
}

/// The command a "Run test" lens runs (the editor registers it).
pub const RUN_TEST: &str = "overrust.runTest";

/// One `#[test]` function of a file: its name, the range of its name and
/// whether it is `#[ignore]`.
struct TestFn {
    name: String,
    range: Json,
    ignored: bool,
}

/// The program's root file and the `#[test]` functions written in the file
/// `name`, in source order. They are the tests `overrust test ROOT` runs:
/// functions at the top level of the program's own files (not methods, not
/// a dependency's).
fn test_fns<W: Write>(s: &Server<W>, name: &str) -> Option<(String, Vec<TestFn>)> {
    let pr = s.project(name)?;
    let file = pr.file(name)?;
    let f = pr.sm.file(file);
    let ast = &pr.analysis.ast;
    let int = &pr.analysis.interner;
    let has = |it: &overrust_syntax::ast::Item, attr: &str| {
        it.attrs.iter().any(|a| int.resolve(a.name.sym) == attr)
    };
    let mut out = Vec::new();
    for it in &ast.items {
        let ItemKind::Fn(d) = &it.kind else { continue };
        let sel = d.name.span;
        if !has(it, "test") || ast.packages.of(it.span) != 0 || sel.lo < f.base || sel.hi > f.end()
        {
            continue;
        }
        let Some((_, range)) = s.range(&pr.sm, sel) else {
            continue;
        };
        out.push(TestFn {
            name: int.resolve(d.name.sym).to_string(),
            range,
            ignored: has(it, "ignore"),
        });
    }
    Some((pr.sm.file(pr.root).name.clone(), out))
}

/// `textDocument/codeLens`: "Run test" above each `#[test]` function.
pub fn lenses<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let name = name_of_uri(p.at(&["textDocument", "uri"]).as_str().unwrap_or(""));
    let Some((root, tests)) = test_fns(s, &name) else {
        return Json::Arr(Vec::new());
    };
    let lens = |t: TestFn| {
        obj([
            ("range", t.range),
            (
                "command",
                obj([
                    ("title", "Run test".into()),
                    ("command", RUN_TEST.into()),
                    (
                        "arguments",
                        Json::Arr(vec![root.clone().into(), t.name.into()]),
                    ),
                ]),
            ),
        ])
    };
    Json::Arr(tests.into_iter().map(lens).collect())
}

/// `overrust/tests` (an extension of the protocol, for the editor's test
/// explorer): the `#[test]` functions of a document, open or on disk, and
/// the root file of its program, which `overrust test` takes. The answer
/// is `{ root, tests: [{ name, range, ignored }] }`, or `null` for a file
/// that is not part of an OverRust program the server can read.
pub fn tests<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let name = name_of_uri(p.at(&["textDocument", "uri"]).as_str().unwrap_or(""));
    let Some((root, tests)) = test_fns(s, &name) else {
        return Json::Null;
    };
    let list = tests
        .into_iter()
        .map(|t| {
            obj([
                ("name", t.name.into()),
                ("range", t.range),
                ("ignored", t.ignored.into()),
            ])
        })
        .collect();
    obj([("root", root.into()), ("tests", Json::Arr(list))])
}

/// Directories a workspace search does not enter.
const SKIP_DIRS: &[&str] = &["target", "node_modules", ".git"];
/// The most `.ovr` files one workspace search looks at.
const MAX_FILES: usize = 300;
/// The most symbols one workspace search answers with.
const MAX_SYMBOLS: usize = 200;

fn ovr_files(dir: &Path, depth: u32, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        if out.len() >= MAX_FILES {
            return;
        }
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            if depth < 6 && !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
                ovr_files(&path, depth + 1, out);
            }
        } else if path.extension().is_some_and(|x| x == "ovr") {
            out.push(crate::text::normal(&path).to_string_lossy().into_owned());
        }
    }
}

/// Whether the characters of `query` appear in `name` in order, ignoring
/// case: how editors match a symbol search.
fn matches(query: &str, name: &str) -> bool {
    let mut q = query.chars().flat_map(char::to_lowercase);
    let mut next = q.next();
    for c in name.chars().flat_map(char::to_lowercase) {
        if Some(c) == next {
            next = q.next();
        }
    }
    next.is_none()
}

/// The symbols (name, kind, whole item, name, container) of the files of a
/// project that are on disk.
fn symbols_of(pr: &Project) -> Vec<(String, u32, Span, Span, Option<String>)> {
    let int = &pr.analysis.interner;
    let mut out = Vec::new();
    let mut add = |name: &str, kind, full, sel, container: Option<&str>| {
        out.push((
            name.to_string(),
            kind,
            full,
            sel,
            container.map(str::to_string),
        ));
    };
    for it in &pr.analysis.ast.items {
        match &it.kind {
            ItemKind::Global(v) | ItemKind::Player(v) => {
                add(
                    int.resolve(v.name.sym),
                    SYM_VARIABLE,
                    it.span,
                    v.name.span,
                    None,
                );
            }
            ItemKind::Const { name, .. } => {
                add(
                    int.resolve(name.sym),
                    SYM_CONSTANT,
                    it.span,
                    name.span,
                    None,
                );
            }
            ItemKind::Enum { name, .. } => {
                add(int.resolve(name.sym), SYM_ENUM, it.span, name.span, None);
            }
            ItemKind::Struct { name, .. } => {
                add(int.resolve(name.sym), SYM_STRUCT, it.span, name.span, None);
            }
            ItemKind::Mod { name } => {
                add(int.resolve(name.sym), SYM_MODULE, it.span, name.span, None);
            }
            ItemKind::Fn(d) => {
                add(
                    int.resolve(d.name.sym),
                    SYM_FUNCTION,
                    it.span,
                    d.name.span,
                    None,
                );
            }
            ItemKind::Trait { name, items } => {
                for m in items {
                    if let ItemKind::Fn(d) = &m.kind {
                        let owner = int.resolve(name.sym);
                        add(
                            int.resolve(d.name.sym),
                            SYM_METHOD,
                            m.span,
                            d.name.span,
                            Some(owner),
                        );
                    }
                }
            }
            ItemKind::Impl { ty, items, .. } => {
                for m in items {
                    if let ItemKind::Fn(d) = &m.kind {
                        let owner = int.resolve(ty.sym);
                        add(
                            int.resolve(d.name.sym),
                            SYM_METHOD,
                            m.span,
                            d.name.span,
                            Some(owner),
                        );
                    }
                }
            }
            ItemKind::Rule(r) => {
                let (n, sel) = match (&r.name, &r.event) {
                    (Some((n, sp)), _) => (n.clone(), *sp),
                    _ => continue,
                };
                add(&n, SYM_EVENT, it.span, sel, None);
            }
            ItemKind::Settings { .. } | ItemKind::Use(_) => {}
        }
    }
    out
}

/// `workspace/symbol`: the declarations of the open programs and of the
/// `.ovr` programs in the workspace folders whose names contain the query's
/// letters in order.
pub fn workspace_symbols<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let query = p.get("query").as_str().unwrap_or("").to_string();
    let mut roots: BTreeSet<String> = s
        .docs
        .keys()
        .filter(|k| !crate::server::is_overpy(k) && Path::new(k).is_absolute())
        .map(|k| s.root_of(k))
        .collect();
    let mut files = Vec::new();
    for dir in &s.folders {
        ovr_files(dir, 0, &mut files);
    }
    roots.extend(files.iter().map(|f| s.root_of(f)));
    let mut found: Vec<(bool, String, Json)> = Vec::new();
    let mut seen = BTreeSet::new();
    for root in roots {
        let Some(pr) = s.project(&root) else { continue };
        for (name, kind, full, sel, container) in symbols_of(&pr) {
            if !matches(&query, &name) {
                continue;
            }
            let Some((file, range)) = s.range(&pr.sm, full) else {
                continue;
            };
            let uri = s.uri_of(&file);
            // The built-in library has no file an editor can open.
            if !uri.contains(':') || !seen.insert((uri.clone(), sel.lo)) {
                continue;
            }
            let mut kv = vec![
                ("name", name.clone().into()),
                ("kind", kind.into()),
                ("location", obj([("uri", uri.into()), ("range", range)])),
            ];
            if let Some(c) = container {
                kv.push(("containerName", c.into()));
            }
            let prefix = name.to_lowercase().starts_with(&query.to_lowercase());
            found.push((!prefix, name, overrust_json::obj_of(kv)));
        }
    }
    // Names that start with the query first, then by name.
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    Json::Arr(found.into_iter().take(MAX_SYMBOLS).map(|f| f.2).collect())
}
