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
//! * a `Call Subroutine` of a subroutine that waits moves only if the wait is
//!   in that callee itself, a `Wait(..., Ignore Condition)` (G2: rule,
//!   outlined subroutine, callee that waits), and the sequence is in an
//!   `Ongoing - Each Player` rule that reads no event value and no `Last ...`
//!   value anywhere, the callee included: G2 logged no read after the outer
//!   call returned. `Abort When False`, `Restart When True` (they test the
//!   calling rule's conditions, G5 one level deeper) and `Wait Until` stay;
//! * the `Last ...` values: `Last Created Entity` and `Last Text ID` survive
//!   a call in both directions (G1, G6, rows made with `Create Effect` and
//!   `Create HUD Text`) and are not tracked, unless the program creates the
//!   kind with another action. For the other kinds (`Last Damage
//!   Modification ID`, ...) a sequence that creates one or reads one moves
//!   only if its first touch of each kind is a creation in the sequence
//!   itself, and the rule has no read of that kind outside the sequence (and
//!   no subroutine of the program reads it, nor is the rule a subroutine's:
//!   the callers read after it). Not tested in game;
//! * a `Call Subroutine` counts as everything its subroutine does,
//!   transitively (the `Last ...` and event values it touches); one that
//!   refers to the rule's conditions (`Abort If Condition Is ...`) stays: G5
//!   showed that they test the calling rule's conditions one level up, not
//!   which rule's when the call is one level further down;
//! * no chain of calls deeper than three levels, the program's own
//!   subroutines counted (`kinds::MAX_DEPTH`). G9 ran three levels in one
//!   rule for damage taken reading `Event Player`, `Victim`, `Event Damage`
//!   and `Last Text ID`, and G11 (2026-12-17) `Event Player` from
//!   each-player rules and `Last Created Entity` made with `Create Effect`:
//!   the third level takes a sequence that reads nothing, no more than
//!   G9's values in such a rule, `Event Player` alone where every chain of
//!   calls starts at an each-player or damage-taken rule, or `Last Created
//!   Entity` alone where every chain starts at a global rule, as G11d's
//!   did (`Kinds::deep_ok`);
//! * a sequence that reads `Victim`, `Attacker` or `Event Damage` is shared
//!   between rules of the damage taken, death and elimination events (each
//!   gives the values read; G3, G7), else only between rules of the same
//!   event; one that reads any other event value, only between rules of the
//!   same event;
//! * `Event Player` is never shared with a global rule, which has none
//!   (G8a);
//! * nothing in the rule of a subroutine on a call cycle (recursion): a
//!   call there would add a level of calls to every level of the
//!   recursion, and the game's depth limit is not known.
//!
//! Values such as `Event Player` or `Event Damage` stay correct because a
//! subroutine sees the calling rule's event values, three levels down
//! (A10 and G9, passed in game).
//!
//! The pass adds no variable, and stops at the Workshop's 128 subroutines,
//! the program's own included. Its names, `_outlineN`, skip any a
//! subroutine or rule already has.
//!
//! `--goal size` runs it (at rate 0, so without a profile); the other goals
//! only with `--experimental outline`.
//!
//! Elements are not the only cost. Each run of an outlined occurrence also
//! runs a `Call Subroutine`, so outlining code that runs often trades a few
//! elements for steady server load. Given a [`Profile`] from the simulator,
//! each candidate is charged for the calls it adds per second, at the
//! rate of the optimisation goal (`crate::goal`: none for `size`, 0.25
//! elements per call per second for `balanced`, prohibitive for `speed`),
//! and only candidates that still save something are taken. Without a
//! profile, element savings alone decide.

mod copies;
pub mod inline;
pub(crate) mod kinds;
mod roots;
pub(crate) mod touch;
pub(crate) mod weights;

use kinds::{Kinds, MAX_DEPTH};
use overrust_syntax::FxHashMap;
use overrust_syntax::intern::FxHasher;
use overrust_workshop::count::Counter;
use overrust_workshop::ir::Src;
use overrust_workshop::ir::{EventHeader, Expr, Program, Rule, Stmt, SubIdx};
use overrust_workshop::sim::Profile;
use std::hash::{Hash, Hasher};
use touch::{Counts, MAX_KINDS};
use weights::{W, add_into, blocks_of, blocks_of_mut};

/// Longest sequence considered, in statements.
const MAX_LEN: usize = 48;
/// Workshop limit on subroutines.
const MAX_SUBROUTINES: usize = 128;
/// Elements of a `Call Subroutine(name)` action.
const CALL_COST: u32 = 1;
/// Elements of the generated subroutine rule itself.
const RULE_COST: u32 = 1;
/// Outlines repeated sequences in `p`, charging for the calls each one adds
/// at run time when a profile is given. Returns how many subroutines were
/// added.
pub fn outline(p: &mut Program, profile: Option<&Profile>, rate: f64) -> usize {
    outline_seen(p, profile, rate).0
}

/// [`outline`], and the rules (indices into `p.rules` before it) with an
/// occurrence of a sequence it outlined that the profile never ran (no
/// entry, in any scenario): its calls were priced as free there, which is
/// known only for code the profile reached. None without a profile or at
/// rate 0, where calls are free anyway.
pub fn outline_seen(p: &mut Program, profile: Option<&Profile>, rate: f64) -> (usize, Vec<usize>) {
    let mut kinds = Kinds::of(p);
    let was = p.shared.is_some().then(|| p.rules.clone());
    let sp = overrust_workshop::Special::get();
    let seconds = profile.map_or(1.0, |pr| pr.seconds.max(1e-9));
    let mut weights: Vec<Vec<W>> = p
        .rules
        .iter()
        .enumerate()
        .map(|(i, r)| match profile.and_then(|pr| pr.counts.get(i)) {
            Some(c) if !c.is_empty() => weights::from_counts(&r.actions, c),
            _ => weights::zero(&r.actions),
        })
        .collect();
    let mut added = 0;
    let mut blind: Vec<usize> = Vec::new();
    let original = p.rules.len();
    while p.subroutine_names.len() < MAX_SUBROUTINES {
        let Some(found) = best_candidate(p, &weights, &kinds, seconds, rate) else {
            break;
        };
        if profile.is_some() && rate > 0.0 {
            // A subroutine made by this pass holds copies of occurrences
            // already listed under their own rules: not again.
            blind.extend(found.unseen.iter().filter(|&&i| i < original));
        }
        let best = &found.seq;
        let sub_reads = if found.touched == 0 {
            0
        } else {
            kinds.sub_reads(p)
        };
        // Where it may go, judged on the program as it stands.
        let sites: Vec<bool> = p
            .rules
            .iter()
            .map(|r| {
                !sp.counted_jumps(&r.actions)
                    && !kinds.cyclic_rule(r)
                    // Event values mean the same only in rules of one kind.
                    && kinds.class(r, found.need) == found.class
                    // No chain of calls deeper than `MAX_DEPTH`.
                    && kinds.depth_in(r) + 1 + found.depth <= MAX_DEPTH
                    // The third level only for what G9 and G11 read there.
                    && (kinds.depth_in(r) + 1 + found.depth < MAX_DEPTH
                        || kinds.deep_ok(r, found.need, found.raw))
                    // A call that waits moves only out of an each-player
                    // rule that reads no event or `Last ...` value at all
                    // (G2), nor after the call.
                    && (found.waits == 0
                        || (kinds.each_player(r) && RuleInfo::new(p, r, &kinds).any == 0))
                    // A creation and the reads of what it made stay together.
                    && (found.touched == 0
                        || RuleInfo::new(p, r, &kinds).closed(
                            found.touched,
                            &found.counts,
                            count_in(&r.actions, best),
                            sub_reads,
                        ))
            })
            .collect();
        let sub = SubIdx(p.subroutine_names.len() as u8);
        // A subroutine or rule of the program may already have the name.
        let name = (added..)
            .map(|n| format!("_outline{n}"))
            .find(|n| {
                !p.subroutine_names.iter().flatten().any(|s| s == n)
                    && !p.rules.iter().any(|r| &r.name == n)
            })
            .expect("names are not exhausted");
        let call_arg = p.add(Expr::SubRef(sub));
        let call = Stmt::Action {
            id: kinds.call,
            args: Box::new([call_arg]),
            disabled: false,
            comment: None,
            src: Src::NONE,
        };
        let mut sub_w = None;
        for ((r, w), ok) in p.rules.iter_mut().zip(weights.iter_mut()).zip(&sites) {
            if *ok {
                replace_in(&mut r.actions, w, best, &call, &mut sub_w);
            }
        }
        let best = found.seq;
        weights.push(sub_w.unwrap_or_else(|| weights::zero(&best)));
        p.subroutine_names.push(Some(name.clone()));
        p.rules.push(Rule {
            name,
            event: EventHeader::Subroutine(sub),
            conditions: Vec::new(),
            actions: best,
            disabled: false,
            origin: None,
        });
        // The calls changed: what reaches what, and how deep.
        kinds.graph(p);
        added += 1;
    }
    if let Some(was) = was {
        p.shared = Some(copies::find(p, &kinds, &was));
    }
    (added, blind)
}

/// Finds the sequence whose outlining saves the most: elements, less the
/// price of the calls it adds per second.
fn best_candidate(
    p: &Program,
    weights: &[Vec<W>],
    kinds: &Kinds,
    seconds: f64,
    rate: f64,
) -> Option<Best> {
    best_of(p, weights, kinds, (seconds, rate), Hashes::of)
}

/// [`best_candidate`], among the sequences `hashes` lets through.
fn best_of(
    p: &Program,
    weights: &[Vec<W>],
    kinds: &Kinds,
    (seconds, rate): (f64, f64),
    hashes: impl Fn(&Blocks) -> Hashes,
) -> Option<Best> {
    let counter = Counter::new(p);
    let mut blocks: Blocks = Vec::new();
    let sp = overrust_workshop::Special::get();
    let infos: Vec<RuleInfo> = p
        .rules
        .iter()
        .enumerate()
        .map(|(index, r)| RuleInfo {
            index,
            ..RuleInfo::new(p, r, kinds)
        })
        .collect();
    let sub_reads = kinds.sub_reads(p);
    for ((r, w), info) in p.rules.iter().zip(weights).zip(&infos) {
        // A rule that jumps by counting actions keeps its layout.
        if sp.counted_jumps(&r.actions) || kinds.cyclic_rule(r) {
            continue;
        }
        gather(&r.actions, w, info, &mut blocks);
    }
    let hashes = hashes(&blocks);
    // Per sequence hash: occurrences, cost and where the first one is.
    let mut seen: FxHashMap<u64, Group> = FxHashMap::default();
    for id in 0..blocks.len() {
        collect(
            id, p, &blocks, &hashes, &counter, kinds, sub_reads, &mut seen,
        );
    }
    let mut best: Option<(f64, &Group)> = None;
    for g in seen.values() {
        let k = g.count;
        if k < 2 {
            continue;
        }
        let gain = (k - 1).saturating_mul(g.cost);
        let price = k * CALL_COST + RULE_COST;
        if gain <= price {
            continue;
        }
        let calls_per_second = g.runs as f64 / seconds;
        let save = f64::from(gain - price) - calls_per_second * rate;
        if save <= 0.0 {
            continue;
        }
        // A tie goes to the sequence met first: the map's order follows
        // hashes, which subroutine numbers change (a test's build has its
        // copies' too), and must not decide.
        let first = |g: &Group| (g.block, g.start, g.end);
        if best.is_none_or(|(b, bg)| save > b || (save == b && first(g) < first(bg))) {
            best = Some((save, g));
        }
    }
    best.map(|(_, g)| {
        let seq = blocks[g.block].0[g.start..g.end].to_vec();
        let (mut touched, mut counts, mut depth, mut waits, mut raw) =
            (0, [0; MAX_KINDS], 0, 0, 0u32);
        for s in &seq {
            let t = kinds.touches.touch(p, s);
            touched |= t.reads | t.creates;
            depth = depth.max(t.depth);
            waits = waits.max(t.waits);
            raw |= t.raw;
            kinds.touches.read_counts(p, s, &mut counts);
        }
        Best {
            seq,
            unseen: g.unseen.clone(),
            need: g.need,
            class: g.class,
            touched,
            counts,
            depth,
            waits,
            raw,
        }
    })
}

/// The sequence chosen, and what limits where it may be used.
struct Best {
    seq: Vec<Stmt>,
    /// The rules with an occurrence of it that the profile never entered.
    unseen: Vec<usize>,
    /// The event values it reads, and the class of rules that may share it.
    need: u32,
    class: u64,
    /// The kinds of `Last ...` value it reads or creates, and how many
    /// statements read each.
    touched: u32,
    counts: Counts,
    /// The deepest chain of calls inside it (0: none).
    depth: u8,
    /// How far below it a wait is (0: none).
    waits: u8,
    /// Every `Last ...` kind it reads or creates, the lifted ones too.
    raw: u32,
}

/// What a rule reads of the `Last ...` values.
struct RuleInfo<'a> {
    rule: &'a Rule,
    /// Its place in the program's rules (0 where not asked).
    index: usize,
    /// Per kind, the statements of the rule that read it.
    totals: Counts,
    /// How deep calls reach the rule (0 for a rule, not a subroutine).
    depth_in: u8,
    /// The event values and `Last ...` kinds the rule's actions touch, a
    /// call's callee included (0: none).
    any: u32,
}

impl<'a> RuleInfo<'a> {
    fn new(p: &Program, rule: &'a Rule, kinds: &Kinds) -> Self {
        RuleInfo {
            rule,
            index: 0,
            totals: kinds.touches.totals(p, &rule.actions),
            depth_in: kinds.depth_in(rule),
            any: rule.actions.iter().fold(0, |f, s| {
                let t = kinds.touches.touch(p, s);
                f | t.events | t.raw
            }),
        }
    }

    /// Whether a sequence that touches the kinds `touched`, reading each
    /// `counts` times, and found `n` times in the rule, takes with it every
    /// read of them: none is left outside, to see what the call may not
    /// keep. Not in a subroutine's rule, whose callers read after it, nor
    /// where a subroutine of the program reads them.
    fn closed(&self, touched: u32, counts: &Counts, n: u32, sub_reads: u32) -> bool {
        !matches!(self.rule.event, EventHeader::Subroutine(_))
            && sub_reads & touched == 0
            && (0..MAX_KINDS)
                .filter(|k| touched >> k & 1 != 0)
                .all(|k| self.totals[k] == counts[k] * n)
    }
}

/// The blocks of the rules, with their weights and rule.
type Blocks<'a> = Vec<(&'a [Stmt], &'a [W], &'a RuleInfo<'a>)>;

struct Group {
    /// The first occurrence: `blocks[block][start..end]`.
    block: usize,
    start: usize,
    end: usize,
    cost: u32,
    count: u32,
    /// Times the counted occurrences were entered, together.
    runs: u64,
    /// The rules of the counted occurrences the profile never entered.
    unseen: Vec<usize>,
    /// (block, end) of the last counted occurrence, to skip overlaps.
    last: (usize, usize),
    /// The event values the sequence reads, and which rules may share it.
    need: u32,
    class: u64,
}

/// Lists `block` and every block nested in it, with their weights.
fn gather<'a>(block: &'a [Stmt], w: &'a [W], r: &'a RuleInfo<'a>, out: &mut Blocks<'a>) {
    out.push((block, w, r));
    for (s, ws) in block.iter().zip(w) {
        for (b, wb) in blocks_of(s).into_iter().zip(&ws.kids) {
            gather(b, wb, r, out);
        }
    }
}

/// The statements of the blocks, hashed, and what occurs more than once.
struct Hashes {
    /// By block, the hash of each statement.
    stmts: Vec<Vec<u64>>,
    /// By block, what is known of each statement.
    again: Vec<Vec<Again>>,
}

/// How many lengths of a run of statements are looked up: 1, 2, 4, .. 32.
/// The next is longer than any sequence ([`MAX_LEN`]).
const RUNS: usize = 6;

/// Of a statement: of the 1, 2, 4, .. statements that end with it, the
/// longest run that occurs more than once, as the number of those lengths
/// that do (0: the statement itself occurs once).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Again(u8);

impl Again {
    /// Whether a sequence of `len` statements that ends here may occur more
    /// than once: every run inside one that does occurs more than once too.
    fn may_repeat(self, len: usize) -> bool {
        u32::from(self.0) > len.ilog2()
    }
}

impl Hashes {
    fn of(blocks: &Blocks) -> Hashes {
        let stmts: Vec<Vec<u64>> = blocks
            .iter()
            .map(|b| b.0.iter().map(stmt_hash).collect())
            .collect();
        let mut again: Vec<Vec<Again>> = stmts
            .iter()
            .map(|row| vec![Again::default(); row.len()])
            .collect();
        // By block, the hash of the run that ends at each statement: first
        // of one statement, then of two such runs, one after the other. A run
        // is looked up only if both its halves occur again: no other can.
        let mut runs = stmts.clone();
        let mut times: FxHashMap<u64, u32> = FxHashMap::default();
        for k in 0..RUNS {
            let len = 1usize << k;
            let open = |found: &[Again], j: usize| {
                let k = k as u8;
                found[j].0 == k && (k == 0 || found[j - len / 2].0 >= k)
            };
            times.clear();
            for (row, found) in runs.iter().zip(&again) {
                for j in (len - 1..row.len()).filter(|&j| open(found, j)) {
                    *times.entry(row[j]).or_insert(0) += 1;
                }
            }
            let mut any = false;
            for (row, found) in runs.iter().zip(&mut again) {
                for j in len - 1..row.len() {
                    if open(found, j) && times[&row[j]] > 1 {
                        found[j] = Again(k as u8 + 1);
                        any = true;
                    }
                }
            }
            if !any {
                break;
            }
            for (row, found) in runs.iter_mut().zip(&again) {
                for j in (2 * len - 1..row.len()).rev() {
                    if usize::from(found[j].0.min(found[j - len].0)) > k {
                        let mut h = FxHasher::default();
                        (row[j - len], row[j]).hash(&mut h);
                        row[j] = h.finish();
                    }
                }
            }
        }
        Hashes { stmts, again }
    }
}

/// Counts the sequences of `blocks[id]` that may occur more than once
/// ([`Again`]).
#[allow(clippy::too_many_arguments)]
fn collect(
    id: usize,
    p: &Program,
    blocks: &[(&[Stmt], &[W], &RuleInfo<'_>)],
    all: &Hashes,
    counter: &Counter<'_>,
    kinds: &Kinds,
    sub_reads: u32,
    seen: &mut FxHashMap<u64, Group>,
) {
    let (block, w, info) = blocks[id];
    let rule = info.rule;
    let runs = |i: usize| w.get(i).map_or(0, |x| x.runs);
    let (hashes, again) = (&all.stmts[id], &all.again[id]);
    // May run in a subroutine, and occurs elsewhere.
    let usable: Vec<bool> = (block.iter().zip(again))
        .map(|(s, a)| a.may_repeat(1) && kinds.movable(p, s, false))
        .collect();
    let touches: Vec<touch::Touch> = block.iter().map(|s| kinds.touches.touch(p, s)).collect();
    let tops: Vec<Option<usize>> = block.iter().map(|s| kinds.touches.creates_top(s)).collect();
    let costs: Vec<u32> = block
        .iter()
        .map(|s| counter.stmts(std::slice::from_ref(s)))
        .collect();
    for i in 0..block.len() {
        let mut h = FxHasher::default();
        let mut cost = 0;
        let mut need = 0;
        let (mut depth, mut waits, mut raw) = (0, 0, 0u32);
        let (mut created, mut touched, mut read_in) = (0u32, 0u32, [0u32; MAX_KINDS]);
        for j in i..block.len().min(i + MAX_LEN) {
            if !usable[j] || !again[j].may_repeat(j - i + 1) {
                break;
            }
            hashes[j].hash(&mut h);
            cost = u32::saturating_add(cost, costs[j]);
            need |= touches[j].events;
            let t = &touches[j];
            depth = depth.max(t.depth);
            waits = waits.max(t.waits);
            raw |= t.raw;
            // Calls inside, and the call that replaces them, make a chain
            // no deeper than the limit.
            if info.depth_in + 1 + depth > MAX_DEPTH {
                break;
            }
            // A call that waits: only from an each-player rule (G2), and
            // a rule that reads no event or `Last ...` value (what a rule
            // reads after the call was not logged).
            if waits > 0 && (!kinds.each_player(rule) || info.any != 0) {
                break;
            }
            // The third level only for what G9 and G11 read there.
            if info.depth_in + 1 + depth >= MAX_DEPTH && !kinds.deep_ok(rule, need, raw) {
                break;
            }
            // A read of what an earlier statement of the sequence did not
            // create would depend on what happened before it.
            if t.reads & !created != 0 {
                break;
            }
            if t.reads | t.creates != 0 {
                touched |= t.reads | t.creates;
                if t.reads != 0 {
                    kinds.touches.read_counts(p, &block[j], &mut read_in);
                }
                if let Some(k) = tops[j] {
                    created |= 1 << k;
                }
            }
            if touched != 0 && !info.closed(touched, &read_in, 1, sub_reads) {
                continue;
            }
            let class = kinds.class(rule, need);
            let key = h.finish()
                ^ ((j - i) as u64).rotate_left(32)
                ^ class.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let slice = &block[i..=j];
            match seen.get_mut(&key) {
                Some(g) => {
                    // A hash collision between different sequences is
                    // treated as no match.
                    if blocks[g.block].0[g.start..g.end] != *slice {
                        continue;
                    }
                    if g.last.0 == id && i < g.last.1 {
                        continue; // overlaps the previous occurrence
                    }
                    g.count += 1;
                    g.runs += runs(i);
                    if runs(i) == 0 {
                        g.unseen.push(info.index);
                    }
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
                            runs: runs(i),
                            unseen: if runs(i) == 0 {
                                vec![info.index]
                            } else {
                                Vec::new()
                            },
                            last: (id, j + 1),
                            need,
                            class,
                        },
                    );
                }
            }
        }
    }
}

/// How many occurrences `replace_in` would replace.
fn count_in(block: &[Stmt], seq: &[Stmt]) -> u32 {
    let n = seq.len();
    let mut found = 0;
    let mut i = 0;
    while i < block.len() {
        if i + n <= block.len() && block[i..i + n] == *seq {
            found += 1;
            i += n;
        } else {
            for b in blocks_of(&block[i]) {
                found += count_in(b, seq);
            }
            i += 1;
        }
    }
    found
}

/// Replaces non-overlapping occurrences of `seq` (left to right) in `block`
/// and every block nested in it, editing the weights `w` in step. The
/// weights of the replaced occurrences are summed into `sub`: the runs of
/// the subroutine's statements.
fn replace_in(
    block: &mut Vec<Stmt>,
    w: &mut Vec<W>,
    seq: &[Stmt],
    call: &Stmt,
    sub: &mut Option<Vec<W>>,
) {
    let n = seq.len();
    if block.len() >= n {
        let mut out = Vec::with_capacity(block.len());
        let mut wout = Vec::with_capacity(block.len());
        let mut i = 0;
        while i < block.len() {
            if i + n <= block.len() && block[i..i + n] == *seq {
                // The call stands where the first replaced statement was.
                let mut c = call.clone();
                if let Stmt::Action { src, .. } = &mut c {
                    *src = block[i].src();
                }
                out.push(c);
                wout.push(W {
                    runs: w[i].runs,
                    kids: Vec::new(),
                });
                match sub {
                    Some(acc) => add_into(acc, &w[i..i + n]),
                    None => *sub = Some(w[i..i + n].to_vec()),
                }
                i += n;
            } else {
                out.push(block[i].clone());
                wout.push(w[i].clone());
                i += 1;
            }
        }
        *block = out;
        *w = wout;
    }
    for (s, ws) in block.iter_mut().zip(w.iter_mut()) {
        for (b, wb) in blocks_of_mut(s).into_iter().zip(ws.kids.iter_mut()) {
            replace_in(b, wb, seq, call, sub);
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
            ..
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
            ..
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
        Stmt::While { cond, body, .. } => {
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
            ..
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
    use overrust_catalog::catalog;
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
                        src: Src::NONE,
                    }
                } else if depth < 3 && roll == 1 {
                    let cond = p.globals[0];
                    Stmt::While {
                        cond,
                        body: block(r, p, k, depth + 1, true),
                        src: Src::NONE,
                    }
                } else if roll == 2 && in_loop {
                    Stmt::Action {
                        id: k.brk,
                        args: Box::new([]),
                        disabled: false,
                        comment: None,
                        src: Src::NONE,
                    }
                } else {
                    let id = plain[[0, 0, 0, 0, 0, 0, 1, 1, 2, 3][r.below(10) as usize]];
                    let a = p.nums[r.below(3) as usize];
                    Stmt::Action {
                        id,
                        args: Box::new([a]),
                        disabled: false,
                        comment: None,
                        src: Src::NONE,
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
                    ..
                } => out.push(Stmt::If {
                    cond: *cond,
                    then: inline(then, p, subs, k),
                    elifs: elifs
                        .iter()
                        .map(|(c, b)| (*c, inline(b, p, subs, k)))
                        .collect(),
                    els: els.as_ref().map(|b| inline(b, p, subs, k)),
                    src: Src::NONE,
                }),
                Stmt::While { cond, body, src } => out.push(Stmt::While {
                    cond: *cond,
                    body: inline(body, p, subs, k),
                    src: *src,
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
                    origin: None,
                })
                .collect();
            p.rules = rules.clone();
            let before = overrust_workshop::count::count(&p).elements;
            let added = outline(&mut p, None, 0.0);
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
                    rule.actions.iter().all(|s| k.movable(&p, s, false)),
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

    /// Leaving out what occurs once changes no choice: the same sequence is
    /// found among all of them, at every rate, before the pass and after it.
    #[test]
    fn what_occurs_once_is_never_chosen() {
        let k = Kinds::new();
        let every = |b: &Blocks| {
            let mut all = Hashes::of(b);
            let any = Again(RUNS as u8);
            all.again.iter_mut().flatten().for_each(|x| *x = any);
            all
        };
        // Every sequence that occurs twice is kept, and one of 1, 2, 4, ..
        // statements is kept only if it does.
        let checked = |b: &Blocks| {
            let all = Hashes::of(b);
            for len in 1..=MAX_LEN {
                let mut times = FxHashMap::default();
                let runs = all.stmts.iter().flat_map(|row| row.windows(len));
                runs.for_each(|w| *times.entry(w).or_insert(0) += 1);
                for (row, again) in all.stmts.iter().zip(&all.again) {
                    for (w, a) in row.windows(len).zip(again.iter().skip(len - 1)) {
                        let (kept, twice) = (a.may_repeat(len), times[w] > 1);
                        assert!(kept || !twice, "{len} statements");
                        assert!(!kept || twice || !len.is_power_of_two(), "{len} statements");
                    }
                }
            }
            all
        };
        let (mut found, mut none) = (0, 0);
        for seed in 1..400u64 {
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let mut p = Program::default();
            let pool = Pool {
                nums: [0.0, 1.0, 2.0].map(|n| p.add(Expr::Num(n))),
                globals: [0, 1].map(|v| p.add(Expr::Global(VarIdx(v)))),
            };
            p.rules = (0..2 + r.below(5))
                .map(|i| Rule {
                    name: format!("r{i}"),
                    event: EventHeader::Global(overrust_catalog::EventId(0)),
                    conditions: Vec::new(),
                    actions: block(&mut r, &pool, &k, 0, false),
                    disabled: false,
                    origin: None,
                })
                .collect();
            for _ in 0..2 {
                let kinds = Kinds::of(&p);
                let mut weights: Vec<Vec<W>> =
                    p.rules.iter().map(|x| weights::zero(&x.actions)).collect();
                weights
                    .iter_mut()
                    .flatten()
                    .for_each(|w| w.runs = u64::from(r.below(4) as u32));
                for rate in [0.0, 0.25, 2.0] {
                    let key = |b: Best| (b.seq, b.unseen, b.need, b.class, b.depth);
                    let at = (1.0, rate);
                    let few = best_of(&p, &weights, &kinds, at, checked).map(key);
                    let all = best_of(&p, &weights, &kinds, at, every).map(key);
                    assert_eq!(few, all, "seed {seed}, rate {rate}");
                    if few.is_some() { found += 1 } else { none += 1 }
                }
                outline(&mut p, None, 0.0);
            }
        }
        assert!(found > 300 && none > 300, "{found} found, {none} not");
    }

    /// Gives every statement an origin of its own, from `n` on.
    fn number(p: &mut Program, block: &mut [Stmt], n: &mut u32) {
        for s in block {
            let span = overrust_syntax::Span { lo: *n, hi: *n };
            let own = p.origin(span, Src::NONE);
            match s {
                Stmt::Action { src, .. }
                | Stmt::If { src, .. }
                | Stmt::While { src, .. }
                | Stmt::For { src, .. } => *src = own,
            }
            *n += 1;
            for b in blocks_of_mut(s) {
                number(p, b, n);
            }
        }
    }

    /// The origins of `block` as it runs, its calls to shared bodies
    /// followed and each read as the place that runs it.
    fn as_run(
        p: &Program,
        k: &Kinds,
        block: &[Stmt],
        path: &mut Vec<(u32, u32)>,
        at: (u32, &mut u32),
        out: &mut Vec<u32>,
    ) {
        let shared = p.shared.as_ref().unwrap();
        let copy = |path: &[(u32, u32)]| shared.copies.iter().find(|c| c.path == path);
        let (rule, nth) = at;
        for s in block {
            if matches!(s, Stmt::Action { id, .. } if *id == k.call) {
                path.push((rule, *nth));
                *nth += 1;
                let body = copy(path).expect("each place has its copy").body;
                let actions = &p.rules[body as usize].actions;
                as_run(p, k, actions, path, (body, &mut 0), out);
                path.pop();
                continue;
            }
            let src = s.src().index().unwrap();
            let here = copy(path).map_or(src, |c| {
                let found = c.stands.iter().find(|x| x.0.index() == Some(src));
                found.and_then(|x| x.1.index()).unwrap()
            });
            out.push(here as u32);
            for b in blocks_of(s) {
                as_run(p, k, b, path, (rule, &mut *nth), out);
            }
        }
    }

    #[test]
    fn each_place_keeps_the_origins_of_its_statements() {
        let k = Kinds::new();
        let mut nested = false;
        for seed in 1..400u64 {
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let mut p = Program::default();
            let pool = Pool {
                nums: [0.0, 1.0, 2.0].map(|n| p.add(Expr::Num(n))),
                globals: [0, 1].map(|v| p.add(Expr::Global(VarIdx(v)))),
            };
            p.shared = Some(Default::default());
            let mut n = 0;
            for i in 0..1 + r.below(6) {
                let mut actions = block(&mut r, &pool, &k, 0, false);
                number(&mut p, &mut actions, &mut n);
                p.rules.push(Rule {
                    name: format!("r{i}"),
                    event: EventHeader::Global(overrust_catalog::EventId(0)),
                    conditions: Vec::new(),
                    actions,
                    disabled: false,
                    origin: None,
                });
            }
            let rules = p.rules.len();
            outline(&mut p, None, 0.0);
            let shared = p.shared.as_ref().unwrap();
            assert_eq!(shared.bodies.len(), p.rules.len() - rules);
            nested |= shared.copies.iter().any(|c| c.path.len() > 1);
            let mut out = Vec::new();
            for (i, r) in p.rules[..rules].iter().enumerate() {
                let at = (i as u32, &mut 0);
                as_run(&p, &k, &r.actions, &mut Vec::new(), at, &mut out);
            }
            assert_eq!(out, (0..n).collect::<Vec<_>>(), "seed {seed}");
        }
        assert!(nested, "the generator should nest shared bodies");
    }

    /// Compiles with outlining and returns the number of outlined subroutines.
    fn outlined(src: &str) -> usize {
        outlined_for(src, crate::goal::Goal::default())
    }

    fn outlined_for(src: &str, goal: crate::goal::Goal) -> usize {
        let opts = crate::Options {
            goal,
            experimental: crate::experimental::Experimental {
                outline: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let out = crate::compile_str("t.ovr", src, opts)
            .0
            .output
            .expect("compiles");
        out.matches("rule(\"_outline").count()
    }

    const SEQ: &str = "small_message(all_players(), 1); small_message(all_players(), 2); \
                       small_message(all_players(), 3);";

    #[test]
    fn code_that_runs_every_tick_stays_in_place() {
        // Saves about 9 elements, but would add 62 calls a second.
        let hot = format!(
            "rule \"hot\" {{ loop {{ {SEQ} wait(0.016); }} }}
             rule \"also hot\" {{ loop {{ {SEQ} wait(0.016); }} }}"
        );
        assert_eq!(outlined(&hot), 0);
    }

    #[test]
    fn code_that_rarely_runs_is_outlined() {
        let cold = format!(
            "rule \"once\" {{ {SEQ} }}
             rule \"on death\" on died(team: All, player: All) {{ {SEQ} }}"
        );
        assert_eq!(outlined(&cold), 1);
    }

    #[test]
    fn the_goal_sets_the_price_of_a_call() {
        use crate::goal::Goal;
        let hot = format!(
            "rule \"hot\" {{ loop {{ {SEQ} wait(0.016); }} }}
             rule \"also hot\" {{ loop {{ {SEQ} wait(0.016); }} }}"
        );
        let cold = format!(
            "rule \"once\" {{ {SEQ} }}
             rule \"on death\" on died(team: All, player: All) {{ {SEQ} }}"
        );
        // Size outlines anything that saves elements; speed only what adds
        // no calls in the profile... which the death rule does, sometimes.
        assert_eq!(outlined_for(&hot, Goal::Size), 1);
        assert_eq!(outlined_for(&hot, Goal::Speed), 0);
        assert_eq!(outlined_for(&cold, Goal::Speed), 0);
        assert_eq!(outlined_for(&cold, Goal::Size), 1);
    }
}
