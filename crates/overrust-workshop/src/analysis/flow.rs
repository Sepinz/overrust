//! The control-flow graph of an action list.
//!
//! Built from the simulator's flattened action list (`sim::exec::flatten`),
//! so each edge is a jump the simulator makes: `Skip` counts actions,
//! `Loop` restarts the list, `Abort` leaves it, `Break` and `Continue` go
//! where the interpreter sends them. Node `n` (the list's length) is the
//! end of the list.

use super::facts::{Acts, number};
use crate::ir::{Expr, ExprId, Program};
use crate::sim::Value;
use crate::sim::exec::Ins;

/// What a node does to time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Time {
    /// Never waits.
    Plain,
    /// Waits on every run (`Wait`, a call of a subroutine that always waits).
    Yield,
    /// May or may not wait (`Wait Until`, a call of a subroutine that waits
    /// on some paths).
    Maybe,
}

pub(crate) struct Graph {
    pub succ: Vec<Vec<u32>>,
    /// For each `For` whose `End` jumps back: (`End` position, head).
    pub for_backs: Vec<(usize, usize)>,
    /// Some edge goes back (to the same node or an earlier one). Nodes are
    /// numbered in list order, so without one the graph has no cycle.
    back: bool,
}

impl Graph {
    /// The end node.
    pub fn end(&self) -> usize {
        self.succ.len() - 1
    }

    /// `constant` gives the value of an expression that is the same every
    /// time: the branch such a condition rules out gets no edge, and a skip
    /// of such a count (`2`, `True`) one landing.
    pub fn build(
        ins: &[Ins<'_>],
        p: &Program,
        constant: &dyn Fn(ExprId) -> Option<Value>,
    ) -> Graph {
        let truth = |e: ExprId| constant(e).map(|v| v.truthy());
        let a = Acts::get();
        let n = ins.len();
        let mut succ: Vec<Vec<u32>> = vec![Vec::new(); n + 1];
        let mut for_backs = Vec::new();
        let num = |e: Option<&ExprId>| match e.map(|&e| p.expr(e)) {
            Some(Expr::Num(x)) => Some(*x),
            _ => None,
        };
        let clamp = |to: usize| to.min(n) as u32;
        for (pc, i) in ins.iter().enumerate() {
            let s = &mut succ[pc];
            let next = clamp(pc + 1);
            match *i {
                Ins::If { cond, next: nx } => {
                    let t = truth(cond);
                    if t != Some(false) {
                        s.push(next);
                    }
                    if t != Some(true) {
                        branch_targets(ins, nx, s);
                    }
                }
                Ins::ElseIf { end, .. } | Ins::Else { end } => s.push(clamp(end + 1)),
                Ins::End { back: None } => s.push(next),
                Ins::End { back: Some(h) } => match ins[h] {
                    Ins::For { end, .. } => {
                        s.push(clamp(h + 1));
                        s.push(clamp(end + 1));
                        for_backs.push((pc, h));
                    }
                    _ => s.push(h as u32),
                },
                Ins::While { cond, end } => {
                    let t = truth(cond);
                    if t != Some(false) {
                        s.push(next);
                    }
                    if t != Some(true) {
                        s.push(clamp(end + 1));
                    }
                }
                Ins::For {
                    end,
                    start,
                    stop,
                    step,
                    ..
                } => {
                    // The head runs once, on entry (the `End` goes back past
                    // it): a constant range that is not empty always enters.
                    // A step of True is 1 (E01 L1; `short-numbers` writes it).
                    // No other Bool, and no Null, was read in a `For`.
                    let by = num(Some(&step)).or_else(|| number(p, step).filter(|&k| k == 1.0));
                    let (enters, no_turn) = match (num(Some(&start)), num(Some(&stop)), by) {
                        // A step of 0 counts up (check F1, 2026-12-01).
                        // With nothing to count it has no turn: an edge
                        // in would let its `End` make an endless cycle.
                        (Some(a), Some(b), Some(k)) => (
                            (k >= 0.0 && a < b) || (k < 0.0 && a > b),
                            k == 0.0 && a >= b,
                        ),
                        _ => (false, false),
                    };
                    if !no_turn {
                        s.push(next);
                    }
                    if !enters {
                        s.push(clamp(end + 1));
                    }
                }
                Ins::Break(Some(h)) => {
                    let end = match ins[h] {
                        Ins::While { end, .. } | Ins::For { end, .. } => end,
                        _ => h,
                    };
                    s.push(clamp(end + 1));
                }
                Ins::Continue(Some(h)) => match ins[h] {
                    Ins::For { end, .. } => s.push(end as u32),
                    _ => s.push(h as u32),
                },
                Ins::Break(None) | Ins::Continue(None) | Ins::Disabled => s.push(next),
                Ins::Act { id, args } => {
                    if id == a.abort {
                        s.push(n as u32);
                    } else if id == a.abort_if || id == a.abort_if_false || id == a.abort_if_true {
                        let t = if id == a.abort_if {
                            args.first().and_then(|&c| truth(c))
                        } else {
                            None
                        };
                        if t != Some(false) {
                            s.push(n as u32);
                        }
                        if t != Some(true) {
                            s.push(next);
                        }
                    } else if id == a.r#loop {
                        s.push(0);
                    } else if id == a.loop_if || id == a.loop_if_false || id == a.loop_if_true {
                        let t = if id == a.loop_if {
                            args.first().and_then(|&c| truth(c))
                        } else {
                            None
                        };
                        if t != Some(false) {
                            s.push(0);
                        }
                        if t != Some(true) {
                            s.push(next);
                        }
                    } else if id == a.skip || id == a.skip_if {
                        let count = if id == a.skip {
                            args.first()
                        } else {
                            args.get(1)
                        };
                        let t = if id == a.skip_if {
                            args.first().and_then(|&c| truth(c))
                        } else {
                            Some(true)
                        };
                        if t != Some(true) {
                            s.push(next);
                        }
                        if t == Some(false) {
                            // Never skips.
                        } else {
                            match count.and_then(|&e| constant(e)).map(|v| v.to_num()) {
                                Some(k) => {
                                    s.push(clamp((pc + 1).saturating_add(k.max(0.0) as usize)))
                                }
                                // An unknown count: any later action.
                                None => s.extend((pc + 1..=n).map(|t| t as u32)),
                            }
                        }
                    } else {
                        s.push(next);
                    }
                }
            }
            s.sort_unstable();
            s.dedup();
        }
        let back = succ
            .iter()
            .enumerate()
            .any(|(x, ts)| ts.iter().any(|&t| t as usize <= x));
        Graph {
            succ,
            for_backs,
            back,
        }
    }

    /// Nodes reachable from `from`, not leaving nodes `stop` says are
    /// barriers (a barrier is reached but not left).
    pub fn reach(&self, from: usize, stop: &dyn Fn(usize) -> bool) -> Vec<bool> {
        self.reach_from(&[from], stop)
    }

    /// [`Graph::reach`] from any of `from`. A run of successors in a row (a
    /// skip of unknown count: every later action) costs only the nodes not
    /// seen yet.
    pub fn reach_from(&self, from: &[usize], stop: &dyn Fn(usize) -> bool) -> Vec<bool> {
        let len = self.succ.len();
        // The first node not seen at or after each one, by path halving.
        let mut unseen: Vec<usize> = (0..=len).collect();
        let first_unseen = |unseen: &mut [usize], mut x: usize| {
            while unseen[x] != x {
                unseen[x] = unseen[unseen[x]];
                x = unseen[x];
            }
            x
        };
        let mut seen = vec![false; len];
        let mut work = Vec::new();
        let mut see = |x: usize, unseen: &mut [usize], work: &mut Vec<usize>| {
            if !std::mem::replace(&mut seen[x], true) {
                unseen[x] = x + 1;
                work.push(x);
            }
        };
        for &x in from {
            see(x, &mut unseen, &mut work);
        }
        while let Some(x) = work.pop() {
            if stop(x) {
                continue;
            }
            match *self.succ[x].as_slice() {
                [lo, .., hi] if (hi - lo) as usize + 1 == self.succ[x].len() => {
                    let mut t = first_unseen(&mut unseen, lo as usize);
                    while t <= hi as usize {
                        see(t, &mut unseen, &mut work);
                        t = first_unseen(&mut unseen, t + 1);
                    }
                }
                ref to => {
                    for &t in to {
                        see(t as usize, &mut unseen, &mut work);
                    }
                }
            }
        }
        seen
    }

    /// Strongly connected components with a cycle, over the edges `keep`
    /// allows (`keep(from, to)`). Iterative Tarjan.
    pub fn cycles(&self, keep: &dyn Fn(usize, usize) -> bool) -> Vec<Vec<usize>> {
        if !self.back {
            return Vec::new();
        }
        let n = self.succ.len();
        let mut index = vec![u32::MAX; n];
        let mut low = vec![0u32; n];
        let mut on = vec![false; n];
        let mut stack: Vec<usize> = Vec::new();
        let mut out = Vec::new();
        let mut next = 0u32;
        for root in 0..n {
            if index[root] != u32::MAX {
                continue;
            }
            // (node, next successor to look at)
            let mut call: Vec<(usize, usize)> = vec![(root, 0)];
            index[root] = next;
            low[root] = next;
            next += 1;
            stack.push(root);
            on[root] = true;
            while let Some(&(v, k)) = call.last() {
                if let Some(&w) = self.succ[v].get(k) {
                    if let Some(top) = call.last_mut() {
                        top.1 += 1;
                    }
                    let w = w as usize;
                    if !keep(v, w) {
                        continue;
                    }
                    if index[w] == u32::MAX {
                        index[w] = next;
                        low[w] = next;
                        next += 1;
                        stack.push(w);
                        on[w] = true;
                        call.push((w, 0));
                    } else if on[w] {
                        low[v] = low[v].min(index[w]);
                    }
                    continue;
                }
                call.pop();
                if let Some(&(u, _)) = call.last() {
                    low[u] = low[u].min(low[v]);
                }
                if low[v] == index[v] {
                    let mut comp = Vec::new();
                    while let Some(w) = stack.pop() {
                        on[w] = false;
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    let cyclic = comp.len() > 1
                        || self.succ[v].iter().any(|&t| t as usize == v && keep(v, v));
                    if cyclic {
                        comp.sort_unstable();
                        out.push(comp);
                    }
                }
            }
        }
        out
    }
}

/// Where a false `If` (or `Else If`) at the chain position `at` can go:
/// the body of each later branch, or past the `End`.
fn branch_targets(ins: &[Ins<'_>], mut at: usize, out: &mut Vec<u32>) {
    let n = ins.len();
    loop {
        match ins.get(at) {
            Some(Ins::ElseIf { next, .. }) => {
                out.push((at + 1).min(n) as u32);
                at = *next;
            }
            _ => {
                out.push((at + 1).min(n) as u32);
                return;
            }
        }
    }
}
