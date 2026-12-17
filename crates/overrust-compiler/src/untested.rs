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

/// The rules of a Workshop text, without the variable and subroutine
/// lists: each `rule(...)` block, in order.
fn rule_blocks(ow: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = ow.match_indices("\nrule(").map(|(i, _)| i + 1).collect();
    if ow.starts_with("rule(") {
        starts.insert(0, 0);
    }
    starts.push(ow.len());
    starts
        .windows(2)
        .map(|w| ow[w[0]..w[1]].trim_end())
        .collect()
}

/// The entries of the `variables` and `subroutines` lists of a Workshop
/// text, each with its section and scope: `global 3: x`, `sub 0: s`.
fn name_entries(ow: &str) -> Vec<String> {
    let head = ow.find("\nrule(").map_or(ow, |i| &ow[..i]);
    let (mut out, mut scope) = (Vec::new(), "");
    for line in head.lines().map(str::trim) {
        match line {
            "variables" | "global:" => scope = "global",
            "player:" => scope = "player",
            "subroutines" => scope = "sub",
            l if l.contains(": ") => out.push(format!("{scope} {l}")),
            _ => {}
        }
    }
    out
}

/// Where the mode `mode`, the text `compile` gives, is not in `build`, the
/// build of one of its tests: a rule of the mode (`rule 3`) that is not the
/// same rule there, byte for byte, or a variable or subroutine of the mode
/// that does not keep its number and name there. `None` when the test runs
/// the mode that ships. A test's build is the mode as `compile` gives it
/// with the test's own rules after it, and its variables and subroutines in
/// what the mode leaves free (`crate::stitch`), so nothing is let pass.
pub fn mode_differs(mode: &str, build: &str) -> Option<String> {
    let ours = rule_blocks(mode);
    let theirs = rule_blocks(build);
    if let Some(k) = (0..ours.len()).find(|&k| theirs.get(k) != Some(&ours[k])) {
        return Some(format!("rule {}", k + 1));
    }
    if theirs.len() <= ours.len() {
        return Some(format!("rule {}", ours.len() + 1));
    }
    let names = name_entries(build);
    name_entries(mode)
        .into_iter()
        .find(|e| !names.contains(e))
        .map(|e| format!("`{e}` of its variables and subroutines"))
}
