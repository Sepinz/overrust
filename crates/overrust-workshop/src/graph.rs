//! Walking an expression as the graph it is.
//!
//! Equal expressions share one node ([`crate::build::Builder`]), so an
//! expression can be exponentially larger written out than it is in memory:
//! each level of `f(f(f(x)))`, with an `f` that reads its argument twice,
//! adds one node and doubles the text. A walk that enters a node once for
//! each place it is used takes time to the text; one that keeps what it
//! found of a node takes time to the nodes.

use crate::ir::{Expr, ExprId, Program};
use overrust_syntax::FxHashMap;
use std::hash::Hash;

/// Visits a walk makes before it starts to keep results. Nearly every
/// expression is smaller than this, and walking it again costs less than
/// looking it up.
const FREE: u32 = 256;

/// What a walk of one expression found of the nodes it has been to. `K` is
/// the node, with whatever else the result depends on.
#[derive(Debug)]
pub struct Memo<K, V = ()> {
    visits: u32,
    kept: FxHashMap<K, V>,
}

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Memo {
            visits: 0,
            kept: FxHashMap::default(),
        }
    }
}

impl<K: Copy + Eq + Hash, V: Copy> Memo<K, V> {
    /// What was kept of `k`, if anything. Counts as a visit.
    pub fn get(&mut self, k: K) -> Option<V> {
        if self.visits < FREE {
            self.visits += 1;
            return None;
        }
        self.kept.get(&k).copied()
    }

    /// Keeps `v` for `k`, and gives it back.
    pub fn keep(&mut self, k: K, v: V) -> V {
        if self.visits >= FREE {
            self.kept.insert(k, v);
        }
        v
    }
}

impl<K: Copy + Eq + Hash> Memo<K> {
    /// Whether the walk need enter `k`: false once it surely has. For walks
    /// that find nothing new in a node the second time.
    pub fn enter(&mut self, k: K) -> bool {
        if self.get(k).is_some() {
            return false;
        }
        self.keep(k, ());
        true
    }
}

impl<K: Copy + Eq + Hash> Memo<K, u8> {
    /// Whether the walk need enter `k`: false once it surely has twice. For
    /// walks that count, where only none, one and more are told apart: what
    /// is in a node entered twice has been counted twice.
    pub fn enter_twice(&mut self, k: K) -> bool {
        let times = self.get(k).unwrap_or(0);
        if times < 2 {
            self.keep(k, times + 1);
        }
        times < 2
    }
}

/// What [`any`] does at a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// This is one: the search ends.
    Found,
    /// Not this node; its operands may be.
    Inside,
    /// Not this node, and only its first operand may be.
    First,
    /// Nor anything in it.
    Past,
}

impl Look {
    /// [`Look::Found`] if `yes`, else [`Look::Inside`].
    pub fn found(yes: bool) -> Look {
        if yes { Look::Found } else { Look::Inside }
    }
}

/// Whether `look` finds a node in `e`, asked of each node before its
/// operands, left to right, and not of every use of a shared one.
pub fn any(p: &Program, e: ExprId, mut look: impl FnMut(ExprId, &Expr) -> Look) -> bool {
    any_in(p, e, &mut look, &mut Memo::default())
}

fn any_in(
    p: &Program,
    e: ExprId,
    look: &mut impl FnMut(ExprId, &Expr) -> Look,
    been: &mut Memo<ExprId>,
) -> bool {
    let node = p.expr(e);
    let most = match look(e, node) {
        Look::Found => return true,
        Look::Past => return false,
        Look::First => 1,
        Look::Inside => usize::MAX,
    };
    // A leaf costs less to look at again than to look up.
    match node {
        Expr::Value(_, args) if !args.is_empty() => {
            been.enter(e) && args.iter().take(most).any(|&x| any_in(p, x, look, been))
        }
        Expr::Player(who, _) => been.enter(e) && any_in(p, *who, look, been),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first visits keep nothing; from the last of them each node is
    /// entered once more at most.
    #[test]
    fn a_long_walk_enters_each_node_once() {
        let mut m: Memo<u32> = Memo::default();
        assert!((1..FREE).all(|_| m.enter(7)));
        assert!(m.enter(7));
        assert!(!m.enter(7));
        assert!(m.enter(8));
    }

    #[test]
    fn a_long_count_enters_each_node_twice() {
        let mut m: Memo<u32, u8> = Memo::default();
        assert!((1..FREE).all(|_| m.enter_twice(7)));
        assert_eq!(
            [(); 4].map(|()| m.enter_twice(7)),
            [true, true, false, false]
        );
    }

    /// `any` finds what a walk of the written expression would, and ends on
    /// one that is exponentially larger than its graph.
    #[test]
    fn any_looks_at_a_shared_node_once() {
        let add = overrust_catalog::catalog()
            .value_by_wname("Add")
            .expect("Add");
        let mut p = Program::default();
        let leaf = p.add(Expr::Global(crate::VarIdx(1)));
        let top = (0..60).fold(leaf, |e, _| p.add(Expr::Value(add, Box::new([e, e]))));
        let is = |v: u16| {
            move |_: ExprId, e: &Expr| Look::found(matches!(e, Expr::Global(x) if x.0 == v))
        };
        assert!(any(&p, top, is(1)));
        assert!(!any(&p, top, is(2)));
        let mut looks = 0;
        assert!(!any(&p, top, |_, _| {
            looks += 1;
            Look::Inside
        }));
        assert!(looks < 2_000, "{looks}");
        // Only the first operand, and nothing.
        let other = p.add(Expr::Global(crate::VarIdx(2)));
        let two = p.add(Expr::Value(add, Box::new([leaf, other])));
        let first = |v: u16| {
            move |_: ExprId, e: &Expr| match e {
                Expr::Global(x) if x.0 == v => Look::Found,
                _ => Look::First,
            }
        };
        assert!(any(&p, two, first(1)));
        assert!(!any(&p, two, first(2)));
        assert!(!any(&p, two, |_, _| Look::Past));
    }
}
