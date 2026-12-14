//! A program without its `#[test]` functions.
//!
//! What is compiled must be the same as if the tests were not there:
//! lowered in one go with them, a test left expressions, facts about them
//! and the rules of packages only it uses in the mode. So the mode is
//! compiled from a tree that never held a test, and the tests are checked
//! on their own ([`crate::compile`]).

use overrust_syntax::ast::{Ast, ExprKind, Item, ItemKind};
use overrust_syntax::{FxHashMap, Interner, Span};

/// The source ranges of `#[test]` functions, in order.
#[derive(Default)]
pub struct Tests(Vec<(u32, u32)>);

impl Tests {
    /// Those among `items` whose source `of` takes.
    pub fn find(items: &[Item], int: &mut Interner, of: impl Fn(Span) -> bool) -> Tests {
        let test = int.intern("test");
        let mut at: Vec<(u32, u32)> = (items.iter())
            .filter(|it| matches!(it.kind, ItemKind::Fn(_)) && it.attr(test).is_some())
            .filter(|it| of(it.span))
            .map(|it| (it.span.lo, it.span.hi))
            .collect();
        at.sort_unstable();
        Tests(at)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn hold(&self, s: Span) -> bool {
        let i = self.0.partition_point(|t| t.0 <= s.lo);
        i.checked_sub(1).is_some_and(|i| s.hi <= self.0[i].1)
    }

    /// Takes these tests out of the program. Their expressions stay in the
    /// tree's list, as ones that say nothing.
    pub fn remove_from(&self, ast: &mut Ast) {
        if self.is_empty() {
            return;
        }
        for e in &mut ast.exprs {
            if self.hold(e.span) {
                e.kind = ExprKind::Error;
            }
        }
        let keep: Vec<bool> = (ast.items.iter()).map(|it| !self.hold(it.span)).collect();
        retain_items(ast, &keep);
    }
}

/// Keeps the items `keep` says, and what is recorded by their index.
pub fn retain_items(ast: &mut Ast, keep: &[bool]) {
    let mut moved: FxHashMap<usize, usize> = FxHashMap::default();
    for (i, _) in keep.iter().enumerate().filter(|(_, k)| **k) {
        moved.insert(i, moved.len());
    }
    let mut kept = keep.iter();
    ast.items.retain(|_| kept.next().copied().unwrap_or(true));
    ast.expanded = std::mem::take(&mut ast.expanded)
        .into_iter()
        .filter_map(|(at, e)| moved.get(&at).map(|&to| (to, e)))
        .collect();
}
