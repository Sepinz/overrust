//! The call hierarchy: who calls a function, and what a function or rule
//! calls, from the compiler's index.

use crate::features::locate_in;
use crate::server::{Project, Server, name_of_uri};
use crate::walk::{Callable, callables};
use overrust_compiler::index::RefKind;
use overrust_json::{Json, obj};
use overrust_syntax::Span;
use std::io::Write;

const SYM_FUNCTION: u32 = 12;
const SYM_EVENT: u32 = 24;

fn item_json<W: Write>(s: &Server<W>, pr: &Project, c: &Callable<'_>) -> Option<Json> {
    let (file, range) = s.range(&pr.sm, c.item.span)?;
    let (_, sel) = s.range(&pr.sm, c.sel)?;
    let uri = s.uri_of(&file);
    // The built-in library has no file an editor can open.
    uri.contains(':').then(|| {
        obj([
            ("name", c.name.clone().into()),
            (
                "kind",
                (if c.is_rule { SYM_EVENT } else { SYM_FUNCTION }).into(),
            ),
            ("uri", uri.into()),
            ("range", range),
            ("selectionRange", sel),
        ])
    })
}

/// A call: a use of a declared function that is not its declaration.
fn is_call(r: &overrust_compiler::index::Ref) -> bool {
    matches!(r.kind, RefKind::Function | RefKind::Subroutine) && r.decl.is_some_and(|d| d != r.span)
}

/// `textDocument/prepareCallHierarchy`: the function or rule at the cursor.
pub fn prepare<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let Some(at) = locate_in(s, p) else {
        return Json::Null;
    };
    let pr = &at.project;
    let list = callables(&pr.analysis.ast, &pr.analysis.interner);
    let by_use = pr
        .analysis
        .index
        .at(at.pos)
        .filter(|r| matches!(r.kind, RefKind::Function | RefKind::Subroutine))
        .and_then(|r| r.decl)
        .and_then(|d| list.iter().find(|c| c.sel == d));
    let by_name = || {
        list.iter()
            .find(|c| c.sel.lo <= at.pos && at.pos <= c.sel.hi)
    };
    match by_use.or_else(by_name).and_then(|c| item_json(s, pr, c)) {
        Some(j) => Json::Arr(vec![j]),
        None => Json::Null,
    }
}

/// The callable an item the client sent back stands for: found by where its
/// name is written.
fn resolve<'a>(
    s: &Server<impl Write>,
    pr: &'a Project,
    item: &Json,
    list: &'a [Callable<'a>],
) -> Option<&'a Callable<'a>> {
    let name = name_of_uri(item.get("uri").as_str()?);
    let file = pr.file(&name)?;
    let f = pr.sm.file(file);
    let sel = item.get("selectionRange").get("start");
    let at = f.base + u32::try_from(s.offset_in(&f.text, sel)).ok()?;
    list.iter().find(|c| c.sel.lo <= at && at <= c.sel.hi)
}

/// The callable containing a span, the innermost.
fn enclosing<'a>(list: &'a [Callable<'a>], sp: Span) -> Option<&'a Callable<'a>> {
    list.iter()
        .filter(|c| c.item.span.lo <= sp.lo && sp.hi <= c.item.span.hi)
        .min_by_key(|c| c.item.span.hi - c.item.span.lo)
}

/// Groups `(callable, call range)` pairs by callable, in order of first
/// appearance.
fn grouped<W: Write>(
    s: &Server<W>,
    pr: &Project,
    key: &str,
    calls: Vec<(&Callable<'_>, Json)>,
) -> Json {
    let mut groups: Vec<(Span, &Callable<'_>, Vec<Json>)> = Vec::new();
    for (c, range) in calls {
        match groups.iter_mut().find(|g| g.0 == c.sel) {
            Some(g) => g.2.push(range),
            None => groups.push((c.sel, c, vec![range])),
        }
    }
    Json::Arr(
        groups
            .into_iter()
            .filter_map(|(_, c, ranges)| {
                Some(obj([
                    (key, item_json(s, pr, c)?),
                    ("fromRanges", Json::Arr(ranges)),
                ]))
            })
            .collect(),
    )
}

/// `callHierarchy/incomingCalls`: the functions and rules that call the item.
pub fn incoming<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let item = p.get("item");
    let Some(name) = item.get("uri").as_str().map(name_of_uri) else {
        return Json::Null;
    };
    let Some(pr) = s.project(&name) else {
        return Json::Null;
    };
    let list = callables(&pr.analysis.ast, &pr.analysis.interner);
    let Some(target) = resolve(s, &pr, item, &list) else {
        return Json::Arr(Vec::new());
    };
    if target.is_rule {
        return Json::Arr(Vec::new());
    }
    let calls = pr
        .analysis
        .index
        .uses(target.sel)
        .filter(|r| is_call(r))
        .filter_map(|r| {
            let from = enclosing(&list, r.span)?;
            let (_, range) = s.range(&pr.sm, r.span)?;
            Some((from, range))
        })
        .collect();
    grouped(s, &pr, "from", calls)
}

/// `callHierarchy/outgoingCalls`: the functions the item calls.
pub fn outgoing<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let item = p.get("item");
    let Some(name) = item.get("uri").as_str().map(name_of_uri) else {
        return Json::Null;
    };
    let Some(pr) = s.project(&name) else {
        return Json::Null;
    };
    let list = callables(&pr.analysis.ast, &pr.analysis.interner);
    let Some(source) = resolve(s, &pr, item, &list) else {
        return Json::Arr(Vec::new());
    };
    let span = source.item.span;
    let calls = pr
        .analysis
        .index
        .refs
        .iter()
        .filter(|r| is_call(r) && span.lo <= r.span.lo && r.span.hi <= span.hi)
        .filter_map(|r| {
            let to = list.iter().find(|c| Some(c.sel) == r.decl && !c.is_rule)?;
            let (_, range) = s.range(&pr.sm, r.span)?;
            Some((to, range))
        })
        .collect();
    grouped(s, &pr, "to", calls)
}
