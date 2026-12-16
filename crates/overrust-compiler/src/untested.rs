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

/// `ow` with each compiler-made name (`_tmp3`, `_hoist21`, `_ret_4`) numbered anew
/// by where it first appears.
fn names_apart(ow: &str) -> String {
    let (mut out, mut seen) = (String::new(), Vec::<String>::new());
    let mut rest = ow;
    while let Some(i) = rest.find('_') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let letters = tail
            .find(|c: char| !c.is_ascii_lowercase())
            .unwrap_or(tail.len());
        // `_ret_4` as well as `_tmp4`.
        let sep = usize::from(tail[letters..].starts_with('_'));
        let digits = tail[letters + sep..]
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(tail.len() - letters - sep);
        let before = out.chars().last().is_some_and(|c| c.is_alphanumeric());
        if letters == 0 || digits == 0 || before {
            out.push('_');
            rest = tail;
            continue;
        }
        let letters = letters + sep;
        let name = &tail[..letters + digits];
        let k = match seen.iter().position(|n| n == name) {
            Some(k) => k,
            None => {
                seen.push(name.to_string());
                seen.len() - 1
            }
        };
        out.push_str(&format!("_{}#{k}", &tail[..letters]));
        rest = &tail[letters + digits..];
    }
    out.push_str(rest);
    out
}

/// Where the rules of `mode`, the text `compile` gives, are not the first
/// rules of `build`, the build of one of its tests, the compiler's own
/// names apart: the index of the first rule that differs, or `None` when
/// the test runs the mode that ships.
pub fn mode_differs(mode: &str, build: &str) -> Option<usize> {
    let ours: Vec<String> = rule_blocks(mode).into_iter().map(names_apart).collect();
    let theirs: Vec<String> = rule_blocks(build).into_iter().map(names_apart).collect();
    (0..ours.len())
        .find(|&k| theirs.get(k) != Some(&ours[k]))
        .or_else(|| (theirs.len() <= ours.len()).then_some(ours.len()))
}
