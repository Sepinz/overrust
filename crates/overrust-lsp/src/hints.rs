//! Inlay hints from the compiler's reading of the program: the type a `let`
//! was inferred to have, and the name of the parameter each argument of a
//! call goes to.

use crate::server::Project;
use crate::text::LineIndex;
use crate::walk::{Node, all_items, walk};
use overrust_compiler::index::{Ref, RefKind};
use overrust_json::{Json, obj};
use overrust_syntax::ast::{ExprKind, ItemKind, StmtKind};
use overrust_syntax::{FileId, Span};
use std::collections::HashMap;

const HINT_TYPE: u32 = 1;
const HINT_PARAMETER: u32 = 2;

/// The type and parameter-name hints of `file`, for the lines `first..=last`.
pub fn semantic_hints(
    pr: &Project,
    file: FileId,
    lines: &LineIndex<'_>,
    (first, last): (u32, u32),
) -> Vec<Json> {
    let f = pr.sm.file(file);
    let (base, end) = (f.base, f.end());
    let mut out: Vec<(usize, Json)> = Vec::new();
    let mut push = |at: u32, label: String, kind: u32, pad_right: bool| {
        let off = (at - base) as usize;
        let (line, col) = lines.position(off);
        if !(first..=last).contains(&line) {
            return;
        }
        out.push((
            off,
            obj([
                (
                    "position",
                    obj([("line", line.into()), ("character", col.into())]),
                ),
                ("label", label.into()),
                ("kind", kind.into()),
                ("paddingRight", pad_right.into()),
            ]),
        ));
    };
    let index = &pr.analysis.index;
    let by_span: HashMap<(u32, u32), &Ref> = index
        .refs
        .iter()
        .map(|r| ((r.span.lo, r.span.hi), r))
        .collect();
    let int = &pr.analysis.interner;
    let ast = &pr.analysis.ast;

    // `let x = ..;` shows what x became.
    walk(ast, &mut |n| {
        let Node::Stmt(s) = n else { return };
        let (StmtKind::Let { name, ty: None, .. } | StmtKind::LetElse { name, .. }) = &s.kind
        else {
            return;
        };
        if name.span.lo < base || name.span.hi > end {
            return;
        }
        let Some(r) = by_span.get(&(name.span.lo, name.span.hi)) else {
            return;
        };
        let n = int.resolve(name.sym);
        let Some(ty) = r
            .detail
            .strip_prefix("let ")
            .and_then(|d| d.strip_prefix(n))
            .filter(|t| !t.contains("{error}") && !t.contains("()"))
        else {
            return;
        };
        push(name.span.hi, ty.to_string(), HINT_TYPE, false);
    });

    // User functions by the place of their name, for their parameter names.
    let user: HashMap<u32, Vec<(String, bool)>> = all_items(ast)
        .into_iter()
        .filter_map(|it| match &it.kind {
            ItemKind::Fn(d) => Some((
                d.name.span.lo,
                d.params
                    .iter()
                    .map(|p| (int.resolve(p.name.sym).to_string(), p.receiver.is_some()))
                    .collect(),
            )),
            _ => None,
        })
        .collect();
    for e in &ast.exprs {
        if e.span.lo < base || e.span.hi > end {
            continue;
        }
        let (name_span, args, method) = match &e.kind {
            ExprKind::Call { callee, args } => match &ast.expr(*callee).kind {
                ExprKind::Name(id) => (id.span, args, false),
                ExprKind::Path(p) => match p.last() {
                    Some(id) => (id.span, args, false),
                    None => continue,
                },
                _ => continue,
            },
            ExprKind::MethodCall { method, args, .. } => (method.span, args, true),
            _ => continue,
        };
        let Some(r) = by_span.get(&(name_span.lo, name_span.hi)) else {
            continue;
        };
        let Some(params) = parameter_names(r, &user, method) else {
            continue;
        };
        for (a, p) in args.iter().zip(&params) {
            let v = ast.expr(a.value);
            // A named argument says it; an argument that is the name says it.
            if a.name.is_some() || p.is_empty() || p.starts_with('_') {
                continue;
            }
            if let ExprKind::Name(id) = &v.kind
                && int.resolve(id.sym) == p
            {
                continue;
            }
            if v.span.lo >= base && v.span.hi <= end {
                push(v.span.lo, format!("{p}:"), HINT_PARAMETER, true);
            }
        }
    }
    out.sort_by_key(|(off, _)| *off);
    out.into_iter().map(|(_, j)| j).collect()
}

/// The names of the parameters a call to `r` fills, without the receiver of
/// a method call.
fn parameter_names(
    r: &Ref,
    user: &HashMap<u32, Vec<(String, bool)>>,
    method: bool,
) -> Option<Vec<String>> {
    match r.kind {
        RefKind::Function | RefKind::Subroutine => {
            let decl: Span = r.decl?;
            let ps = user.get(&decl.lo)?;
            Some(
                ps.iter()
                    .filter(|(_, is_self)| !(method && *is_self))
                    .map(|(n, _)| n.clone())
                    .collect(),
            )
        }
        RefKind::Action | RefKind::Value => {
            // `fn name(a: T, b: T = d) -> R`
            let inner = r.detail.split_once('(')?.1.rsplit_once(')')?.0;
            let names = inner
                .split(", ")
                .filter(|p| !p.is_empty())
                .filter_map(|p| p.split_once(':').map(|(n, _)| n.trim().to_string()));
            // In a method call the receiver is the first parameter.
            Some(names.skip(usize::from(method)).collect())
        }
        _ => None,
    }
}
