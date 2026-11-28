//! Outlining: moves action sequences that repeat into generated subroutines.
//!
//! A sequence of `C` elements that appears `k` times costs `k * C`. As a
//! subroutine it costs `C` once, plus a rule (1 element) and a
//! `Call Subroutine` (1 element) per use, so it saves `(k - 1) * C - k - 1`
//! elements. The pass repeatedly picks the sequence that saves the most,
//! replaces every non-overlapping occurrence with a call and adds the
//! subroutine rule, until nothing saves anything or the 128 subroutine
//! slots run out. Subroutine bodies are searched too, so a sequence inside
//! an outlined body can be outlined again.
//!
//! A sequence moves only if running it in a subroutine is the same as
//! running it in place:
//! * no `Wait`, `Wait Until`, `Abort*`, `Loop*`, `Skip*` or `Continue`
//!   (they refer to the rule's conditions, its position or its loop);
//! * no `Break` except inside a loop that is part of the sequence.
//!
//! Values such as `Event Player` or `Event Damage` stay correct because a
//! subroutine sees the calling rule's event values (assumed; experimental
//! until verification check A10 passes).

use overrust_catalog::catalog;
use overrust_syntax::FxHashMap;
use overrust_syntax::intern::FxHasher;
use overrust_workshop::count::Counter;
use overrust_workshop::ir::{EventHeader, Expr, Program, Rule, Stmt, SubIdx};
use std::hash::{Hash, Hasher};

/// Longest sequence considered, in statements.
const MAX_LEN: usize = 48;
/// Workshop limit on subroutines.
const MAX_SUBROUTINES: usize = 128;
/// Elements of a `Call Subroutine(name)` action.
const CALL_COST: u32 = 1;
/// Elements of the generated subroutine rule itself.
const RULE_COST: u32 = 1;

/// Outlines repeated sequences in `p`. Returns how many subroutines were
/// added.
pub fn outline(p: &mut Program) -> usize {
    let kinds = Kinds::new();
    let mut added = 0;
    while p.subroutine_names.len() < MAX_SUBROUTINES {
        let Some(best) = best_candidate(p, &kinds) else {
            break;
        };
        let sub = SubIdx(p.subroutine_names.len() as u8);
        let name = format!("_outline{added}");
        let call_arg = p.add(Expr::SubRef(sub));
        let call = Stmt::Action {
            id: kinds.call,
            args: Box::new([call_arg]),
            disabled: false,
            comment: None,
        };
        for r in &mut p.rules {
            replace_in(&mut r.actions, &best, &call);
        }
        p.subroutine_names.push(Some(name.clone()));
        p.rules.push(Rule {
            name,
            event: EventHeader::Subroutine(sub),
            conditions: Vec::new(),
            actions: best,
            disabled: false,
        });
        added += 1;
    }
    added
}

/// Actions that decide where a sequence may run.
struct Kinds {
    call: overrust_catalog::ActionId,
    brk: overrust_catalog::ActionId,
    /// Actions that must not move into a subroutine.
    pinned: Vec<overrust_catalog::ActionId>,
}

impl Kinds {
    fn new() -> Self {
        let c = catalog();
        let pinned = [
            "wait",
            "wait_until",
            "abort",
            "abort_if",
            "abort_if_condition_is_false",
            "abort_if_condition_is_true",
            "loop",
            "loop_if",
            "loop_if_condition_is_false",
            "loop_if_condition_is_true",
            "skip",
            "skip_if",
            "continue",
        ]
        .iter()
        .map(|n| c.must_action(n))
        .collect();
        Kinds {
            call: c.must_action("call_subroutine"),
            brk: c.must_action("break"),
            pinned,
        }
    }

    /// Whether `s` may run in a subroutine. `in_loop`: `s` is inside a loop
    /// that is itself part of the sequence.
    fn movable(&self, s: &Stmt, in_loop: bool) -> bool {
        match s {
            Stmt::Action { id, .. } => !self.pinned.contains(id) && (*id != self.brk || in_loop),
            Stmt::If {
                then, elifs, els, ..
            } => {
                let ok = |b: &[Stmt]| b.iter().all(|s| self.movable(s, in_loop));
                ok(then) && elifs.iter().all(|(_, b)| ok(b)) && els.as_deref().is_none_or(ok)
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => {
                body.iter().all(|s| self.movable(s, true))
            }
        }
    }
}

/// Finds the sequence whose outlining saves the most elements.
fn best_candidate(p: &Program, kinds: &Kinds) -> Option<Vec<Stmt>> {
    let counter = Counter::new(p);
    let mut blocks: Vec<&[Stmt]> = Vec::new();
    for r in &p.rules {
        gather(&r.actions, &mut blocks);
    }
    // Per sequence hash: occurrences, cost and where the first one is.
    let mut seen: FxHashMap<u64, Group> = FxHashMap::default();
    for id in 0..blocks.len() {
        collect(id, &blocks, &counter, kinds, &mut seen);
    }
    let mut best: Option<(u32, &Group)> = None;
    for g in seen.values() {
        let k = g.count;
        if k < 2 {
            continue;
        }
        let gain = (k - 1) * g.cost;
        let price = k * CALL_COST + RULE_COST;
        if gain <= price {
            continue;
        }
        let save = gain - price;
        if best.is_none_or(|(b, _)| save > b) {
            best = Some((save, g));
        }
    }
    best.map(|(_, g)| blocks[g.block][g.start..g.end].to_vec())
}

struct Group {
    /// The first occurrence: `blocks[block][start..end]`.
    block: usize,
    start: usize,
    end: usize,
    cost: u32,
    count: u32,
    /// (block, end) of the last counted occurrence, to skip overlaps.
    last: (usize, usize),
}

/// Lists `block` and every block nested in it.
fn gather<'a>(block: &'a [Stmt], out: &mut Vec<&'a [Stmt]>) {
    out.push(block);
    for s in block {
        match s {
            Stmt::Action { .. } => {}
            Stmt::If {
                then, elifs, els, ..
            } => {
                gather(then, out);
                for (_, b) in elifs {
                    gather(b, out);
                }
                if let Some(b) = els {
                    gather(b, out);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => gather(body, out),
        }
    }
}

/// Counts the sequences of `blocks[id]`.
fn collect(
    id: usize,
    blocks: &[&[Stmt]],
    counter: &Counter<'_>,
    kinds: &Kinds,
    seen: &mut FxHashMap<u64, Group>,
) {
    let block = blocks[id];
    let hashes: Vec<u64> = block.iter().map(stmt_hash).collect();
    let movable: Vec<bool> = block.iter().map(|s| kinds.movable(s, false)).collect();
    let costs: Vec<u32> = block
        .iter()
        .map(|s| counter.stmts(std::slice::from_ref(s)))
        .collect();
    for i in 0..block.len() {
        let mut h = FxHasher::default();
        let mut cost = 0;
        for j in i..block.len().min(i + MAX_LEN) {
            if !movable[j] {
                break;
            }
            hashes[j].hash(&mut h);
            cost += costs[j];
            let key = h.finish() ^ ((j - i) as u64).rotate_left(32);
            let slice = &block[i..=j];
            match seen.get_mut(&key) {
                Some(g) => {
                    // A hash collision between different sequences is
                    // treated as no match.
                    if blocks[g.block][g.start..g.end] != *slice {
                        continue;
                    }
                    if g.last.0 == id && i < g.last.1 {
                        continue; // overlaps the previous occurrence
                    }
                    g.count += 1;
                    g.last = (id, j + 1);
                }
                None => {
                    seen.insert(
                        key,
                        Group {
                            block: id,
                            start: i,
                            end: j + 1,
                            cost,
                            count: 1,
                            last: (id, j + 1),
                        },
                    );
                }
            }
        }
    }
}

/// Replaces non-overlapping occurrences of `seq` (left to right) in `block`
/// and every block nested in it.
fn replace_in(block: &mut Vec<Stmt>, seq: &[Stmt], call: &Stmt) {
    let n = seq.len();
    if block.len() >= n {
        let mut out = Vec::with_capacity(block.len());
        let mut i = 0;
        while i < block.len() {
            if i + n <= block.len() && block[i..i + n] == *seq {
                out.push(call.clone());
                i += n;
            } else {
                out.push(block[i].clone());
                i += 1;
            }
        }
        *block = out;
    }
    for s in block.iter_mut() {
        match s {
            Stmt::Action { .. } => {}
            Stmt::If {
                then, elifs, els, ..
            } => {
                replace_in(then, seq, call);
                for (_, b) in elifs {
                    replace_in(b, seq, call);
                }
                if let Some(b) = els {
                    replace_in(b, seq, call);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => replace_in(body, seq, call),
        }
    }
}

fn stmt_hash(s: &Stmt) -> u64 {
    let mut h = FxHasher::default();
    hash_stmt(s, &mut h);
    h.finish()
}

fn hash_stmt(s: &Stmt, h: &mut impl Hasher) {
    std::mem::discriminant(s).hash(h);
    match s {
        Stmt::Action {
            id,
            args,
            disabled,
            comment,
        } => {
            id.hash(h);
            args.hash(h);
            disabled.hash(h);
            comment.hash(h);
        }
        Stmt::If {
            cond,
            then,
            elifs,
            els,
        } => {
            cond.hash(h);
            hash_block(then, h);
            for (c, b) in elifs {
                c.hash(h);
                hash_block(b, h);
            }
            if let Some(b) = els {
                hash_block(b, h);
            }
        }
        Stmt::While { cond, body } => {
            cond.hash(h);
            hash_block(body, h);
        }
        Stmt::For {
            player,
            var,
            start,
            stop,
            step,
            body,
        } => {
            player.hash(h);
            var.hash(h);
            start.hash(h);
            stop.hash(h);
            step.hash(h);
            hash_block(body, h);
        }
    }
}

fn hash_block(b: &[Stmt], h: &mut impl Hasher) {
    b.len().hash(h);
    for s in b {
        hash_stmt(s, h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_workshop::ir::{ExprId, VarIdx};

    /// Small deterministic generator (xorshift), so failures reproduce.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// A random statement list over a small alphabet, so sequences repeat.
    /// Shared expressions, as the compiler's hash-consing produces them.
    struct Pool {
        nums: [ExprId; 3],
        globals: [ExprId; 2],
    }

    fn block(r: &mut Rng, p: &Pool, k: &Kinds, depth: u32, in_loop: bool) -> Vec<Stmt> {
        let c = catalog();
        let plain = [
            c.must_action("set_global_var"),
            c.must_action("small_message"),
            c.must_action("wait"),
            c.must_action("abort"),
        ];
        let n = r.below(9);
        (0..n)
            .map(|_| {
                let roll = r.below(20);
                if depth < 3 && roll == 0 {
                    let cond = p.globals[r.below(2) as usize];
                    Stmt::If {
                        cond,
                        then: block(r, p, k, depth + 1, in_loop),
                        elifs: Vec::new(),
                        els: (r.below(2) == 0).then(|| block(r, p, k, depth + 1, in_loop)),
                    }
                } else if depth < 3 && roll == 1 {
                    let cond = p.globals[0];
                    Stmt::While {
                        cond,
                        body: block(r, p, k, depth + 1, true),
                    }
                } else if roll == 2 && in_loop {
                    Stmt::Action {
                        id: k.brk,
                        args: Box::new([]),
                        disabled: false,
                        comment: None,
                    }
                } else {
                    let id = plain[[0, 0, 0, 0, 0, 0, 1, 1, 2, 3][r.below(10) as usize]];
                    let a = p.nums[r.below(3) as usize];
                    Stmt::Action {
                        id,
                        args: Box::new([a]),
                        disabled: false,
                        comment: None,
                    }
                }
            })
            .collect()
    }

    /// Replaces every call to a generated subroutine with its body.
    fn inline(
        block: &[Stmt],
        p: &Program,
        subs: &FxHashMap<u8, Vec<Stmt>>,
        k: &Kinds,
    ) -> Vec<Stmt> {
        let mut out = Vec::new();
        for s in block {
            match s {
                Stmt::Action { id, args, .. } if *id == k.call => {
                    let Expr::SubRef(SubIdx(i)) = p.expr(args[0]) else {
                        panic!()
                    };
                    out.extend(inline(&subs[i], p, subs, k));
                }
                Stmt::Action { .. } => out.push(s.clone()),
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                } => out.push(Stmt::If {
                    cond: *cond,
                    then: inline(then, p, subs, k),
                    elifs: elifs
                        .iter()
                        .map(|(c, b)| (*c, inline(b, p, subs, k)))
                        .collect(),
                    els: els.as_ref().map(|b| inline(b, p, subs, k)),
                }),
                Stmt::While { cond, body } => out.push(Stmt::While {
                    cond: *cond,
                    body: inline(body, p, subs, k),
                }),
                Stmt::For { .. } => unreachable!(),
            }
        }
        out
    }

    #[test]
    fn outlining_then_inlining_gives_back_the_program() {
        let k = Kinds::new();
        let mut outlined_any = false;
        for seed in 1..400u64 {
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let mut p = Program::default();
            let pool = Pool {
                nums: [0.0, 1.0, 2.0].map(|n| p.add(Expr::Num(n))),
                globals: [0, 1].map(|v| p.add(Expr::Global(VarIdx(v)))),
            };
            let rules: Vec<Rule> = (0..1 + r.below(6))
                .map(|i| Rule {
                    name: format!("r{i}"),
                    event: EventHeader::Global(overrust_catalog::EventId(0)),
                    conditions: Vec::new(),
                    actions: block(&mut r, &pool, &k, 0, false),
                    disabled: false,
                })
                .collect();
            p.rules = rules.clone();
            let before = overrust_workshop::count::count(&p).elements;
            let added = outline(&mut p);
            outlined_any |= added > 0;
            let after = overrust_workshop::count::count(&p).elements;
            assert!(after <= before, "seed {seed}: {before} -> {after}");
            let mut subs = FxHashMap::default();
            for rule in &p.rules[rules.len()..] {
                let EventHeader::Subroutine(SubIdx(i)) = rule.event else {
                    panic!()
                };
                // Nothing that must stay in its rule was moved.
                assert!(
                    rule.actions.iter().all(|s| k.movable(s, false)),
                    "seed {seed}"
                );
                subs.insert(i, rule.actions.clone());
            }
            for (orig, now) in rules.iter().zip(&p.rules) {
                assert_eq!(
                    orig.actions,
                    inline(&now.actions, &p, &subs, &k),
                    "seed {seed}"
                );
            }
        }
        assert!(outlined_any, "the generator should produce repeats");
    }
}
