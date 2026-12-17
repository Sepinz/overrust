//! Requests about a document: hover, navigation, completion, editing.
//!
//! Everything that depends on what a name means reads the compiler's
//! semantic index ([`overrust_compiler::index`]), so the editor and the
//! compiler never disagree about a name.

use crate::server::{Costs, Project, Server, name_of_uri};
use overrust_catalog::catalog;
use overrust_compiler::index::{Ref, RefKind, catalog_detail};
use overrust_json::{Json, obj};
use overrust_syntax::ast::ItemKind;
use overrust_syntax::{FileId, Span};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::rc::Rc;

/// Keywords offered by completion.
const KEYWORDS: &[&str] = &[
    "rule", "on", "when", "fn", "let", "const", "global", "player", "enum", "if", "else", "while",
    "for", "in", "loop", "break", "continue", "return", "true", "false", "null", "mod", "pub",
    "settings", "match", "as", "step",
];

// Protocol enumerations.
const SYM_MODULE: u32 = 2;
const SYM_FUNCTION: u32 = 12;
const SYM_VARIABLE: u32 = 13;
const SYM_CONSTANT: u32 = 14;
const SYM_ENUM: u32 = 10;
const SYM_ENUM_MEMBER: u32 = 22;
const SYM_EVENT: u32 = 24;
const SYM_STRUCT: u32 = 23;
const SYM_FIELD: u32 = 8;
const SYM_METHOD: u32 = 6;
const CI_FUNCTION: u32 = 3;
const CI_VARIABLE: u32 = 6;
const CI_MODULE: u32 = 9;
const CI_KEYWORD: u32 = 14;
const CI_ENUM: u32 = 13;
const CI_ENUM_MEMBER: u32 = 20;
const CI_CONSTANT: u32 = 21;
const CI_EVENT: u32 = 23;

/// A document position resolved against its project.
pub(crate) struct At {
    pub(crate) project: Rc<Project>,
    pub(crate) file: FileId,
    /// Global offset (the compiler's coordinates).
    pub(crate) pos: u32,
    pub(crate) text: String,
    /// Byte offset in `text`.
    pub(crate) off: usize,
}

/// Answers a request, or `None` for a method this server does not know.
/// `Err` is a request the server refuses, with the reason shown to the user.
pub fn request<W: Write>(s: &Server<W>, method: &str, p: &Json) -> Option<Result<Json, String>> {
    if method == "textDocument/rename" {
        return Some(rename(s, p));
    }
    Some(Ok(match method {
        "textDocument/hover" => hover(s, p),
        "textDocument/definition" => definition(s, p),
        "textDocument/references" => references(s, p),
        "textDocument/documentHighlight" => highlights(s, p),
        "textDocument/prepareRename" => prepare_rename(s, p),
        "textDocument/completion" => completion(s, p),
        "textDocument/signatureHelp" => signature_help(s, p),
        "textDocument/formatting" => formatting(s, p),
        "textDocument/documentSymbol" => symbols(s, p),
        "textDocument/codeAction" => code_actions(s, p),
        "textDocument/inlayHint" => inlay_hints(s, p),
        "textDocument/semanticTokens/full" => crate::semantic::tokens(s, p),
        "textDocument/foldingRange" => crate::outline::folding(s, p),
        "textDocument/codeLens" => crate::outline::lenses(s, p),
        "overrust/tests" => crate::outline::tests(s, p),
        "workspace/symbol" => crate::outline::workspace_symbols(s, p),
        "textDocument/prepareCallHierarchy" => crate::calls::prepare(s, p),
        "callHierarchy/incomingCalls" => crate::calls::incoming(s, p),
        "callHierarchy/outgoingCalls" => crate::calls::outgoing(s, p),
        _ => return None,
    }))
}

/// Hints for a range: the inferred type of each `let`, the parameter name
/// of each argument, and each line's element cost at the end of the line.
fn inlay_hints<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let name = name_of_uri(p.at(&["textDocument", "uri"]).as_str().unwrap_or(""));
    let Some(text) = s.text_of(&name) else {
        return Json::Arr(Vec::new());
    };
    let range = p.get("range");
    let first = range.at(&["start", "line"]).as_f64().unwrap_or(0.0) as u32;
    let last = range.at(&["end", "line"]).as_f64().unwrap_or(f64::MAX) as u32;
    let lines = crate::text::LineIndex::new(&text, s.enc);
    let mut out = Vec::new();
    if let Some(pr) = s.project(&name)
        && let Some(file) = pr.file(&name)
    {
        out = crate::hints::semantic_hints(&pr, file, &lines, (first, last));
    }
    if let Some(costs) = s.costs(&name) {
        out.extend(cost_hints(s, &name, &text, &costs, (first, last)));
    }
    Json::Arr(out)
}

/// Each line's element cost, at the end of the line: `12 elements`, and
/// what it costs unoptimised when that differs (`explain` in the editor).
/// A line inlined into several calls shows all its copies.
fn cost_hints<W: Write>(
    s: &Server<W>,
    name: &str,
    text: &str,
    costs: &Costs,
    (first, last): (u32, u32),
) -> Vec<Json> {
    let mut out = Vec::new();
    let mut lo = 0;
    for (i, line) in text.split('\n').enumerate() {
        let hi = lo + line.trim_end_matches('\r').len();
        let n = i as u32;
        let key = (name.to_string(), n + 1);
        let after = costs.optimised.get(&key).copied();
        let before = costs.plain.get(&key).copied();
        if (first..=last).contains(&n) && (after.is_some() || before.is_some()) {
            let after = after.unwrap_or(0);
            let unit = if after == 1 { "element" } else { "elements" };
            let label = match before {
                Some(b) if b != after => format!("{after} {unit} ({b} unoptimised)"),
                None => format!("{after} {unit} (0 unoptimised)"),
                _ => format!("{after} {unit}"),
            };
            out.push(obj([
                ("position", s.range_in(text, hi, hi).get("start").clone()),
                ("label", label.into()),
                ("paddingLeft", true.into()),
                (
                    "tooltip",
                    "Workshop elements this line's actions cost (all its inlined copies). \
                     `overrust explain` lists what optimisation changed."
                        .into(),
                ),
            ]));
        }
        lo += line.len() + 1;
    }
    out
}

pub(crate) fn locate_in<W: Write>(s: &Server<W>, p: &Json) -> Option<At> {
    locate(s, p)
}

fn locate<W: Write>(s: &Server<W>, p: &Json) -> Option<At> {
    let name = name_of_uri(p.at(&["textDocument", "uri"]).as_str()?);
    let project = s.project(&name)?;
    let file = project.file(&name)?;
    let f = project.sm.file(file);
    let text = f.text.clone();
    let off = s.offset_in(&text, p.get("position"));
    let pos = f.base + off as u32;
    Some(At {
        project,
        file,
        pos,
        text,
        off,
    })
}

fn location<W: Write>(s: &Server<W>, pr: &Project, span: Span) -> Option<Json> {
    let (file, range) = s.range(&pr.sm, span)?;
    let uri = s.uri_of(&file);
    // A file with no URI (the built-in `<std>/math.ovr`) is not one the
    // editor can open: it is left out rather than sent as a broken link.
    uri.contains(':')
        .then(|| obj([("uri", uri.into()), ("range", range)]))
}

/// The reference under the cursor; a cursor just after a name counts.
fn ref_at(at: &At) -> Option<&Ref> {
    at.project.analysis.index.at(at.pos)
}

fn hover<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let Some(at) = locate(s, p) else {
        return Json::Null;
    };
    let Some(r) = ref_at(&at) else {
        return Json::Null;
    };
    let mut md = format!("```overrust\n{}\n```", r.detail);
    if let Some(d) = &r.doc {
        md.push_str("\n\n---\n\n");
        md.push_str(d);
    }
    let range = s.range(&at.project.sm, r.span).map(|(_, r)| r);
    obj([
        (
            "contents",
            obj([("kind", "markdown".into()), ("value", md.into())]),
        ),
        ("range", range.into()),
    ])
}

fn definition<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let Some(at) = locate(s, p) else {
        return Json::Null;
    };
    ref_at(&at)
        .and_then(|r| r.decl)
        .and_then(|d| location(s, &at.project, d))
        .unwrap_or(Json::Null)
}

fn references<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let Some(at) = locate(s, p) else {
        return Json::Null;
    };
    let Some(decl) = ref_at(&at).and_then(|r| r.decl) else {
        return Json::Arr(Vec::new());
    };
    let with_decl = p
        .at(&["context", "includeDeclaration"])
        .as_bool()
        .unwrap_or(true);
    let list = at
        .project
        .analysis
        .index
        .uses(decl)
        .filter(|r| with_decl || r.span != decl)
        .filter_map(|r| location(s, &at.project, r.span))
        .collect();
    Json::Arr(list)
}

fn highlights<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let Some(at) = locate(s, p) else {
        return Json::Null;
    };
    let Some(decl) = ref_at(&at).and_then(|r| r.decl) else {
        return Json::Arr(Vec::new());
    };
    let f = at.project.sm.file(at.file);
    let (lo, hi) = (f.base, f.end());
    let list = at
        .project
        .analysis
        .index
        .uses(decl)
        .filter(|r| lo <= r.span.lo && r.span.hi <= hi)
        .filter_map(|r| {
            let range = s.range(&at.project.sm, r.span)?.1;
            // 3 = write (the declaration), 2 = read.
            let kind: u32 = if r.span == decl { 3 } else { 2 };
            Some(obj([("range", range), ("kind", kind.into())]))
        })
        .collect();
    Json::Arr(list)
}

/// A reference that rename may change: declared in the source, and in
/// this project, as is every use (not the standard library or a package,
/// which are not the user's to edit here).
fn renamable<'a, W: Write>(s: &Server<W>, at: &'a At) -> Option<&'a Ref> {
    let r = ref_at(at).filter(|r| r.decl.is_some() && r.kind != RefKind::Event)?;
    let sm = &at.project.sm;
    let root = Path::new(&sm.file(at.project.root).name).parent()?;
    let own = |span: Span| {
        s.range(sm, span).is_some_and(|(file, _)| {
            s.uri_of(&file).contains(':') && Path::new(&file).starts_with(root)
        })
    };
    let decl = r.decl?;
    (own(decl) && at.project.analysis.index.uses(decl).all(|u| own(u.span))).then_some(r)
}

fn prepare_rename<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let Some(at) = locate(s, p) else {
        return Json::Null;
    };
    match renamable(s, &at) {
        Some(r) => s
            .range(&at.project.sm, r.span)
            .map_or(Json::Null, |(_, r)| r),
        None => Json::Null,
    }
}

/// Whether `s` can be a name.
pub fn is_ident(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && cs.all(|c| c == '_' || c.is_ascii_alphanumeric())
        && !overrust_syntax::lexer::is_keyword(s)
}

/// A name the program already uses, so that renaming something to it would
/// change what another name means: an item, or a local, parameter or enum
/// variant of an item the declaration or any of its uses is in. (A global
/// renamed to the name of a local of a function that reads it would read
/// the local there instead.)
fn clashes(at: &At, decl: Span, new: &str) -> bool {
    let int = &at.project.analysis.interner;
    let items = &at.project.analysis.ast.items;
    let item_name = |it: &overrust_syntax::ast::Item| match &it.kind {
        ItemKind::Global(v) | ItemKind::Player(v) => Some(v.name.sym),
        ItemKind::Const { name, .. } | ItemKind::Enum { name, .. } | ItemKind::Mod { name } => {
            Some(name.sym)
        }
        ItemKind::Fn(f) => Some(f.name.sym),
        _ => None,
    };
    if items
        .iter()
        .filter_map(item_name)
        .any(|n| int.resolve(n) == new)
    {
        return true;
    }
    let index = &at.project.analysis.index;
    let inside = |outer: Span, s: Span| outer.lo <= s.lo && s.hi <= outer.hi;
    let owners: Vec<Span> = items
        .iter()
        .map(|it| it.span)
        .filter(|&o| index.uses(decl).any(|r| inside(o, r.span)))
        .collect();
    index.refs.iter().any(|r| {
        matches!(r.kind, RefKind::Local | RefKind::Param | RefKind::Variant)
            && r.decl == Some(r.span)
            && r.span != decl
            && owners.iter().any(|&o| inside(o, r.span))
            && at.project.sm.snippet(r.span) == new
    })
}

fn rename<W: Write>(s: &Server<W>, p: &Json) -> Result<Json, String> {
    let Some(at) = locate(s, p) else {
        return Ok(Json::Null);
    };
    let new = p.get("newName").as_str().unwrap_or("");
    if !is_ident(new) {
        return Err(format!("`{new}` is not a valid name"));
    }
    let Some(r) = renamable(s, &at) else {
        return Err("only names declared in this project can be renamed".into());
    };
    let Some(decl) = r.decl else {
        return Ok(Json::Null);
    };
    let old = at.project.sm.snippet(decl);
    if old == new {
        return Ok(Json::Null);
    }
    if clashes(&at, decl, new) {
        return Err(format!("`{new}` is already used in this program"));
    }
    // Each edit replaces a use's text with the new name, so every use must
    // be written as the name itself: a use spelt with escapes inside a
    // format string (`{\u{73}core}`) is left for the user to change rather
    // than overwritten along with what surrounds it.
    if let Some(r) = at
        .project
        .analysis
        .index
        .uses(decl)
        .find(|r| at.project.sm.snippet(r.span) != old)
    {
        let line = s
            .range(&at.project.sm, r.span)
            .and_then(|(_, range)| range.at(&["start", "line"]).as_u32())
            .map_or(String::new(), |l| format!(" on line {}", l + 1));
        return Err(format!(
            "`{old}` is written another way{line} (with escapes?); rename it there by hand first"
        ));
    }
    let mut changes: BTreeMap<String, Vec<Json>> = BTreeMap::new();
    for r in at.project.analysis.index.uses(decl) {
        if let Some((file, range)) = s.range(&at.project.sm, r.span) {
            changes
                .entry(s.uri_of(&file))
                .or_default()
                .push(obj([("range", range), ("newText", new.into())]));
        }
    }
    let changes = Json::Obj(
        changes
            .into_iter()
            .map(|(k, v)| (k, Json::Arr(v)))
            .collect(),
    );
    Ok(obj([("changes", changes)]))
}

fn item(label: &str, kind: u32, detail: Option<String>, doc: Option<String>) -> Json {
    obj([
        ("label", label.into()),
        ("kind", kind.into()),
        ("detail", detail.into()),
        (
            "documentation",
            doc.map(|d| obj([("kind", "markdown".into()), ("value", d.into())]))
                .into(),
        ),
    ])
}

/// The identifier ending at byte `end` of `text`.
fn ident_before(text: &str, end: usize) -> &str {
    let b = text.as_bytes();
    let mut i = end;
    while i > 0 && (b[i - 1] == b'_' || b[i - 1].is_ascii_alphanumeric()) {
        i -= 1;
    }
    &text[i..end]
}

/// The Workshop and OverPy names of built-in functions that begin like the
/// word being typed (without regard to case), each inserting the function's
/// own name. Nothing is offered before a letter is typed: the list would
/// double for no one.
fn alias_items(cat: &overrust_catalog::Catalog, word: &str) -> Vec<Json> {
    if word.is_empty() {
        return Vec::new();
    }
    let w = word.to_ascii_lowercase();
    let list = overrust_compiler::lower::aliases::aliases(cat);
    let from = list.partition_point(|a| a.name.to_ascii_lowercase() < w);
    list[from..]
        .iter()
        .filter(|a| a.name.to_ascii_lowercase().starts_with(&w))
        .map(|a| {
            obj([
                ("label", a.name.as_str().into()),
                ("kind", CI_FUNCTION.into()),
                (
                    "detail",
                    format!("{} name of `{}`", a.source, a.ident).into(),
                ),
                ("insertText", a.ident.into()),
                ("filterText", a.name.as_str().into()),
            ])
        })
        .collect()
}

fn completion<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let Some(at) = locate(s, p) else {
        return Json::Arr(Vec::new());
    };
    let cat = catalog();
    let word = ident_before(&at.text, at.off);
    let before = &at.text[..at.off - word.len()];
    let int = &at.project.analysis.interner;
    let items = &at.project.analysis.ast.items;
    let mut out = Vec::new();
    if let Some(path) = before.strip_suffix("::") {
        // Variants of an enum.
        let en = ident_before(path, path.len());
        if let Some(e) = cat.enum_by_name(en) {
            for v in &cat.enum_(e).variants {
                let doc = Some(format!("Workshop: `{}`", v.wname));
                out.push(item(
                    v.ident,
                    CI_ENUM_MEMBER,
                    Some(format!("{en}::{}", v.ident)),
                    doc,
                ));
            }
        }
        for it in items {
            if let ItemKind::Enum { name, variants } = &it.kind
                && int.resolve(name.sym) == en
            {
                for v in variants {
                    out.push(item(int.resolve(v.name.sym), CI_ENUM_MEMBER, None, None));
                }
            }
        }
        return Json::Arr(out);
    }
    if before.ends_with('.') {
        // Methods: values whose first parameter is the receiver, and
        // player variables.
        for f in &cat.values {
            if !f.params.is_empty() {
                out.push(item(f.ident, CI_FUNCTION, Some(catalog_detail(f)), None));
            }
        }
        for f in &cat.actions {
            if !f.params.is_empty() {
                out.push(item(f.ident, CI_FUNCTION, Some(catalog_detail(f)), None));
            }
        }
        for it in items {
            if let ItemKind::Player(v) = &it.kind {
                out.push(item(
                    int.resolve(v.name.sym),
                    CI_VARIABLE,
                    None,
                    it.doc.clone(),
                ));
            }
        }
        return Json::Arr(out);
    }
    if before.trim_end().ends_with(" on") || before.trim_end() == "on" {
        for e in &cat.events {
            out.push(item(
                e.ident,
                CI_EVENT,
                None,
                Some(format!("Workshop: `{}`", e.wname)),
            ));
        }
        return Json::Arr(out);
    }
    for k in KEYWORDS {
        out.push(item(k, CI_KEYWORD, None, None));
    }
    // Locals and parameters declared earlier in the enclosing item.
    let enclosing = items
        .iter()
        .find(|it| it.span.lo <= at.pos && at.pos <= it.span.hi)
        .map(|it| it.span);
    let mut seen = std::collections::HashSet::new();
    if let Some(sp) = enclosing {
        for r in &at.project.analysis.index.refs {
            if matches!(r.kind, RefKind::Local | RefKind::Param)
                && r.decl == Some(r.span)
                && sp.lo <= r.span.lo
                && r.span.hi < at.pos
            {
                let name = &at.project.sm.snippet(r.span).to_string();
                if seen.insert(name.clone()) {
                    out.push(item(name, CI_VARIABLE, Some(r.detail.clone()), None));
                }
            }
        }
    }
    for it in items {
        let (name, kind) = match &it.kind {
            ItemKind::Global(v) | ItemKind::Player(v) => (v.name, CI_VARIABLE),
            ItemKind::Const { name, .. } => (*name, CI_CONSTANT),
            ItemKind::Enum { name, .. } => (*name, CI_ENUM),
            ItemKind::Fn(f) => (f.name, CI_FUNCTION),
            ItemKind::Mod { name } => (*name, CI_MODULE),
            _ => continue,
        };
        out.push(item(int.resolve(name.sym), kind, None, it.doc.clone()));
    }
    for f in cat.actions.iter().chain(&cat.values) {
        out.push(item(f.ident, CI_FUNCTION, Some(catalog_detail(f)), None));
    }
    for e in &cat.enums {
        out.push(item(e.name, CI_ENUM, None, None));
    }
    out.extend(alias_items(cat, word));
    obj([("isIncomplete", false.into()), ("items", Json::Arr(out))])
}

/// The call around byte `off`: the callee's name, whether it is a method
/// call, and the index of the argument the cursor is in.
pub fn call_context(text: &str, off: usize) -> Option<(&str, bool, u32)> {
    let b = text.as_bytes();
    let (mut depth, mut arg) = (0i32, 0u32);
    let mut i = off.min(b.len());
    while i > 0 {
        i -= 1;
        match b[i] {
            b')' | b']' | b'}' => depth += 1,
            b'(' if depth == 0 => {
                let name = ident_before(text, i);
                if name.is_empty() {
                    return None;
                }
                let method = text[..i - name.len()].ends_with('.');
                return Some((name, method, arg));
            }
            b'(' | b'[' | b'{' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            b',' if depth == 0 => arg += 1,
            b';' => return None,
            _ => {}
        }
    }
    None
}

fn signature_help<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let Some(at) = locate(s, p) else {
        return Json::Null;
    };
    let Some((name, method, arg)) = call_context(&at.text, at.off) else {
        return Json::Null;
    };
    let int = &at.project.analysis.interner;
    // A user function first, as the compiler resolves it.
    for it in &at.project.analysis.ast.items {
        if let ItemKind::Fn(f) = &it.kind
            && int.resolve(f.name.sym) == name
        {
            let ps: Vec<String> = f
                .params
                .iter()
                .map(|p| match &p.ty {
                    Some(t) => format!(
                        "{}: {}",
                        int.resolve(p.name.sym),
                        at.project.sm.snippet(t.span)
                    ),
                    None => int.resolve(p.name.sym).to_string(),
                })
                .collect();
            let skip = u32::from(method && !ps.is_empty() && ps[0].starts_with("self"));
            return signature(&format!("fn {name}"), &ps, it.doc.clone(), arg + skip);
        }
    }
    let cat = catalog();
    let f = cat
        .action_by_ident(name)
        .map(|a| cat.action(a))
        .or_else(|| cat.value_by_ident(name).map(|v| cat.value(v)));
    let Some(f) = f else {
        return Json::Null;
    };
    let detail = catalog_detail(f);
    let inner = detail
        .split_once('(')
        .and_then(|(_, r)| r.rsplit_once(')'))
        .map_or("", |(ps, _)| ps);
    let ps: Vec<String> = if inner.is_empty() {
        Vec::new()
    } else {
        inner.split(", ").map(str::to_string).collect()
    };
    // In a method call the receiver is the first parameter.
    let active = arg + u32::from(method);
    signature(
        &format!("fn {name}"),
        &ps,
        Some(format!("Workshop: `{}`", f.wname)),
        active,
    )
}

fn signature(head: &str, ps: &[String], doc: Option<String>, active: u32) -> Json {
    let label = format!("{head}({})", ps.join(", "));
    let params: Vec<Json> = ps
        .iter()
        .map(|p| obj([("label", p.clone().into())]))
        .collect();
    obj([
        (
            "signatures",
            Json::Arr(vec![obj([
                ("label", label.into()),
                ("documentation", doc.into()),
                ("parameters", Json::Arr(params)),
            ])]),
        ),
        ("activeSignature", 0u32.into()),
        ("activeParameter", active.into()),
    ])
}

fn formatting<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let name = name_of_uri(p.at(&["textDocument", "uri"]).as_str().unwrap_or(""));
    let Some(text) = s.text_of(&name) else {
        return Json::Null;
    };
    // The formatter is OverRust's: OverPy and Workshop text are left as
    // they are, even where they happen to parse as OverRust.
    let ext = Path::new(&name).extension().and_then(|e| e.to_str());
    if ext.is_some_and(|e| e.eq_ignore_ascii_case("opy") || e.eq_ignore_ascii_case("ow")) {
        return Json::Null;
    }
    // A file that does not parse is left alone; diagnostics say why.
    let Ok(out) = overrust_syntax::format::format(&text) else {
        return Json::Null;
    };
    if out == text {
        return Json::Arr(Vec::new());
    }
    Json::Arr(vec![obj([
        ("range", s.range_in(&text, 0, text.len())),
        ("newText", out.into()),
    ])])
}

fn symbols<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let name = name_of_uri(p.at(&["textDocument", "uri"]).as_str().unwrap_or(""));
    let Some(pr) = s.project(&name) else {
        return Json::Arr(Vec::new());
    };
    let Some(file) = pr.file(&name) else {
        return Json::Arr(Vec::new());
    };
    let f = pr.sm.file(file);
    let int = &pr.analysis.interner;
    let range = |sp: Span| s.range(&pr.sm, sp).map_or(Json::Null, |(_, r)| r);
    let sym = |name: &str, kind: u32, full: Span, sel: Span, children: Vec<Json>| {
        obj([
            ("name", name.into()),
            ("kind", kind.into()),
            ("range", range(full)),
            ("selectionRange", range(sel)),
            ("children", Json::Arr(children)),
        ])
    };
    let mut out = Vec::new();
    for it in &pr.analysis.ast.items {
        if it.span.lo < f.base || it.span.hi > f.end() {
            continue;
        }
        let j = match &it.kind {
            ItemKind::Global(v) | ItemKind::Player(v) => sym(
                int.resolve(v.name.sym),
                SYM_VARIABLE,
                it.span,
                v.name.span,
                Vec::new(),
            ),
            ItemKind::Const { name, .. } => sym(
                int.resolve(name.sym),
                SYM_CONSTANT,
                it.span,
                name.span,
                Vec::new(),
            ),
            ItemKind::Enum { name, variants } => {
                let ch = variants
                    .iter()
                    .map(|v| {
                        sym(
                            int.resolve(v.name.sym),
                            SYM_ENUM_MEMBER,
                            v.name.span,
                            v.name.span,
                            Vec::new(),
                        )
                    })
                    .collect();
                sym(int.resolve(name.sym), SYM_ENUM, it.span, name.span, ch)
            }
            ItemKind::Fn(d) => sym(
                int.resolve(d.name.sym),
                SYM_FUNCTION,
                it.span,
                d.name.span,
                Vec::new(),
            ),
            ItemKind::Mod { name } => sym(
                int.resolve(name.sym),
                SYM_MODULE,
                it.span,
                name.span,
                Vec::new(),
            ),
            // An import declares nothing of its own.
            ItemKind::Use(_) => continue,
            ItemKind::Rule(r) => {
                let (label, sel) = match (&r.name, &r.event) {
                    (Some((n, sp)), _) => (n.clone(), *sp),
                    (None, Some(e)) => {
                        (format!("rule on {}", int.resolve(e.name.sym)), e.name.span)
                    }
                    (None, None) => ("rule".to_string(), it.span),
                };
                sym(&label, SYM_EVENT, it.span, sel, Vec::new())
            }
            ItemKind::Struct { name, fields, .. } => {
                let ch = fields
                    .iter()
                    .map(|f| {
                        sym(
                            int.resolve(f.name.sym),
                            SYM_FIELD,
                            f.name.span,
                            f.name.span,
                            Vec::new(),
                        )
                    })
                    .collect();
                sym(int.resolve(name.sym), SYM_STRUCT, it.span, name.span, ch)
            }
            ItemKind::Trait { name, items } => {
                let ch = items
                    .iter()
                    .filter_map(|m| match &m.kind {
                        ItemKind::Fn(d) => Some(sym(
                            int.resolve(d.name.sym),
                            SYM_METHOD,
                            m.span,
                            d.name.span,
                            Vec::new(),
                        )),
                        _ => None,
                    })
                    .collect();
                let label = format!("trait {}", int.resolve(name.sym));
                sym(&label, SYM_STRUCT, it.span, name.span, ch)
            }
            ItemKind::Impl {
                ty, trait_, items, ..
            } => {
                let ch = items
                    .iter()
                    .filter_map(|m| match &m.kind {
                        ItemKind::Fn(d) => Some(sym(
                            int.resolve(d.name.sym),
                            SYM_METHOD,
                            m.span,
                            d.name.span,
                            Vec::new(),
                        )),
                        _ => None,
                    })
                    .collect();
                let label = match trait_ {
                    Some(t) => format!("impl {} for {}", int.resolve(t.sym), int.resolve(ty.sym)),
                    None => format!("impl {}", int.resolve(ty.sym)),
                };
                sym(&label, SYM_STRUCT, it.span, ty.span, ch)
            }
            ItemKind::Settings { .. } => continue,
        };
        out.push(j);
    }
    Json::Arr(out)
}

/// The replacement a "did you mean `X`?" help line proposes.
pub fn suggestion(message: &str) -> Option<&str> {
    let rest = message.split("help: did you mean `").nth(1)?;
    let s = rest.split_once("`?")?.0;
    // `.f()` suggestions replace more than the diagnostic's span.
    (!s.starts_with('.')).then_some(s)
}

/// A quick fix from a fix the compiler attached to a diagnostic (its
/// edits are in the diagnostic's `data`). Only a certain first fix is
/// preferred: a guess is offered, not pushed.
fn fix_action(fix: &Json, diag: &Json, first: bool) -> Option<Json> {
    let title = fix.get("title").as_str()?;
    let mut changes: Vec<(String, Vec<Json>)> = Vec::new();
    for e in fix.get("edits").as_arr() {
        let uri = e.get("uri").as_str()?.to_string();
        let edit = obj([
            ("range", e.get("range").clone()),
            ("newText", e.get("newText").clone()),
        ]);
        match changes.iter_mut().find(|c| c.0 == uri) {
            Some(c) => c.1.push(edit),
            None => changes.push((uri, vec![edit])),
        }
    }
    if changes.is_empty() {
        return None;
    }
    let certain = fix.get("certain").as_bool().unwrap_or(false);
    Some(obj([
        ("title", title.into()),
        ("kind", "quickfix".into()),
        ("diagnostics", Json::Arr(vec![diag.clone()])),
        ("isPreferred", (certain && first).into()),
        (
            "edit",
            obj([(
                "changes",
                Json::Obj(
                    changes
                        .into_iter()
                        .map(|(u, e)| (u, Json::Arr(e)))
                        .collect(),
                ),
            )]),
        ),
    ]))
}

fn code_actions<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let uri = p
        .at(&["textDocument", "uri"])
        .as_str()
        .unwrap_or("")
        .to_string();
    let Some(text) = s.text_of(&name_of_uri(&uri)) else {
        return Json::Arr(Vec::new());
    };
    let mut out = Vec::new();
    for d in p.at(&["context", "diagnostics"]).as_arr() {
        if d.get("source").as_str() != Some("overrust") {
            continue;
        }
        // The compiler's own fixes, which came with the diagnostic.
        let fixes = d.at(&["data", "fixes"]).as_arr();
        if !fixes.is_empty() {
            for (i, f) in fixes.iter().enumerate() {
                if let Some(a) = fix_action(f, d, i == 0) {
                    out.push(a);
                }
            }
            continue;
        }
        let Some(fix) = d.get("message").as_str().and_then(suggestion) else {
            continue;
        };
        let range = d.get("range");
        let lo = s.offset_in(&text, range.get("start"));
        let hi = s.offset_in(&text, range.get("end"));
        let old = text.get(lo..hi.max(lo)).unwrap_or("");
        // A path suggestion (`Enum::Variant`) replaces only the part after
        // `::` when the span covers one name.
        let new = match fix.rsplit_once("::") {
            Some((_, last)) if !old.contains("::") => last,
            _ => fix,
        };
        if old.is_empty()
            || old == new
            || !old
                .bytes()
                .all(|c| c == b'_' || c == b':' || c.is_ascii_alphanumeric())
        {
            continue;
        }
        let edit = obj([("range", range.clone()), ("newText", new.into())]);
        out.push(obj([
            ("title", format!("Change to `{new}`").into()),
            ("kind", "quickfix".into()),
            ("diagnostics", Json::Arr(vec![d.clone()])),
            ("isPreferred", true.into()),
            (
                "edit",
                obj([(
                    "changes",
                    Json::Obj(vec![(uri.clone(), Json::Arr(vec![edit]))]),
                )]),
            ),
        ]));
    }
    Json::Arr(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_contexts() {
        assert_eq!(call_context("wait(1, ", 8), Some(("wait", false, 1)));
        assert_eq!(
            call_context("p.set_status(f(x), ", 19),
            Some(("set_status", true, 1))
        );
        assert_eq!(call_context("f(a); g", 7), None);
        assert_eq!(call_context("(1 + 2", 6), None);
    }

    #[test]
    fn suggestions() {
        assert_eq!(
            suggestion("unknown name\nhelp: did you mean `score`?"),
            Some("score")
        );
        assert_eq!(suggestion("x\nhelp: did you mean `.kill()`?"), None);
        assert_eq!(suggestion("no help"), None);
        assert!(is_ident("abc_1") && !is_ident("1a") && !is_ident("loop") && !is_ident(""));
    }
}
