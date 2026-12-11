//! Walks over the syntax tree, for the features that need its shape (folding,
//! hints, the call hierarchy).

use overrust_syntax::Span;
use overrust_syntax::ast::{Ast, Block, Else, Item, ItemKind, Stmt, StmtKind};
use overrust_syntax::intern::Interner;

/// What a walk shows to its visitor.
pub enum Node<'a> {
    Block(&'a Block),
    Stmt(&'a Stmt),
}

/// Every block and statement inside the bodies of the program's functions,
/// rules and methods, outermost first.
pub fn walk(ast: &Ast, f: &mut dyn FnMut(Node<'_>)) {
    for it in all_items(ast) {
        match &it.kind {
            ItemKind::Fn(d) => block(&d.body, f),
            ItemKind::Rule(r) => block(&r.body, f),
            _ => {}
        }
    }
}

fn block(b: &Block, f: &mut dyn FnMut(Node<'_>)) {
    f(Node::Block(b));
    for s in &b.stmts {
        stmt(s, f);
    }
}

fn stmt(s: &Stmt, f: &mut dyn FnMut(Node<'_>)) {
    f(Node::Stmt(s));
    match &s.kind {
        StmtKind::If { then, els, .. } => {
            block(then, f);
            match els {
                Some(Else::Block(b)) => block(b, f),
                Some(Else::If(s)) => stmt(s, f),
                None => {}
            }
        }
        StmtKind::LetElse { els, .. } => block(els, f),
        StmtKind::While { body, .. } | StmtKind::For { body, .. } | StmtKind::Loop { body } => {
            block(body, f)
        }
        StmtKind::Match { arms, .. } => {
            for a in arms {
                block(&a.body, f);
            }
        }
        StmtKind::Block(b) => block(b, f),
        _ => {}
    }
}

/// Every item, the functions inside `impl` blocks included.
pub fn all_items(ast: &Ast) -> Vec<&Item> {
    let mut out = Vec::new();
    for it in &ast.items {
        out.push(it);
        if let ItemKind::Impl { items, .. } | ItemKind::Trait { items, .. } = &it.kind {
            out.extend(items.iter());
        }
    }
    out
}

/// What the call hierarchy and the lenses treat as a unit of code: a
/// function (a method too) or a rule.
pub struct Callable<'a> {
    pub item: &'a Item,
    pub name: String,
    /// Where the name is written; the whole item for an unnamed rule.
    pub sel: Span,
    pub is_rule: bool,
}

pub fn callables<'a>(ast: &'a Ast, int: &Interner) -> Vec<Callable<'a>> {
    all_items(ast)
        .into_iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Fn(d) => Some(Callable {
                item,
                name: int.resolve(d.name.sym).to_string(),
                sel: d.name.span,
                is_rule: false,
            }),
            ItemKind::Rule(r) => {
                let (name, sel) = match (&r.name, &r.event) {
                    (Some((n, sp)), _) => (n.clone(), *sp),
                    (None, Some(e)) => {
                        (format!("rule on {}", int.resolve(e.name.sym)), e.name.span)
                    }
                    (None, None) => ("rule".to_string(), item.span),
                };
                Some(Callable {
                    item,
                    name,
                    sel,
                    is_rule: true,
                })
            }
            _ => None,
        })
        .collect()
}
