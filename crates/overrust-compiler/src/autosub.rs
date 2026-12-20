//! Functions made subroutines (F2, M3-a part 2, `--goal size` only).
//!
//! A function is inlined at each call: a body of 150 elements called twice
//! costs 300. Written once as a subroutine, with its parameters passed
//! through variables, it costs the body, the rule and a call with the
//! arguments written per call. This pass finds the functions for which
//! that is smaller, by compiling the program with each made a subroutine
//! and keeping it only when the whole program, outlined and optimised as
//! `--goal size` does, has fewer elements.
//!
//! A candidate ([`crate::lower::AutoFn`]) is a function the program (or a
//! library) declares without `#[subroutine]`, not generic, with no closure
//! parameter, no `&mut self`, no default argument and a body, that returns
//! nothing or has a body that cannot be written as one expression, and
//! that was inlined at least twice. The calling convention is
//! `#[subroutine]`'s
//! (`lower/subcall.rs`): the caller evaluates the arguments, left to right,
//! writes them to the parameters' variables, and calls; the subroutine
//! runs with the caller's event values (A10).
//!
//! Kept only when, in the program compiled with it:
//!
//! * nothing new is said: no error (a call in a condition, a closure or a
//!   value arm, E0457 and E0466; too many variables or subroutines, which
//!   outlining shares; the element limit) and no warning that the inlined
//!   program does not give, the analysis' findings (W06xx) and a rule near
//!   the size limit (W0503) included, nor one less but a W0503 the
//!   smaller rule no longer has;
//! * no local of its body (parameters included) is read by an argument the
//!   game keeps evaluating (a HUD text, an effect, a chase): inlined, each
//!   copy has its own; one subroutine's next call would change what an
//!   earlier one shows (W0114's reason);
//! * it never waits, here or in what it calls: its parameters then share
//!   the pool of variables that no wait crosses, and no other rule can run
//!   between the writing of the arguments and their last read;
//! * no `Last ...` value crosses the new call (the kinds G1 and G6 lifted
//!   are free): the body reads a kind only after it made it itself, in the
//!   same block or one around it, calls no subroutine that touches it, and
//!   no caller, a rule, reads it after the call before it makes it again;
//! * it does not refer to the calling rule's conditions (G5 read one
//!   level);
//! * of the event values it reads at most `Event Player`, and then is no
//!   more than three calls deep: G11 read it at the third level from
//!   each-player rules (2026-12-17, `g11-depth3.ow`, 4 PASS 0 FAIL);
//! * no chain of calls is deeper than outlining allows (`MAX_DEPTH`),
//!   or than the program's deepest chain before, where that was deeper
//!   already: a set refuses only a chain past both;
//! * no call of it lies in a body (after inlining) with a counted jump,
//!   `skip()`, `skip_if()` or a bare `Else`, enabled or not: such a body
//!   keeps its actions exactly as written (`crate::control::fixed_layout`);
//! * it runs no control action of its own: `abort()`, `abort_if()`,
//!   `r#loop()`, `loop_if()`, `skip()`, `skip_if()`, their condition forms,
//!   or a `r#break()` or `r#continue()` outside its own loops, in its body
//!   or a function it inlines (in a subroutine they would act on the
//!   subroutine, not on the caller). Its own `return`s are the compiler's
//!   and stay returns;
//! * no call of it lies in a loop, of the caller or of a body the call is
//!   inlined into: each run would add a `Call Subroutine` and the writing
//!   of its arguments;
//!
//! No bound on work is kept: an argument a body read only on some paths
//! is evaluated at every call, and each call adds a `Call Subroutine`
//! (the size goal puts elements first, docs/optimisation.md). Calls in
//! loops are refused above because there that is paid on every pass.
//!
//! The candidates are tried as one set, and a set that does not do is
//! split in two (see [`choose`]): one more lowering to count the calls,
//! the program compiled as it is, then at most [`MAX_TRIALS`] compilations
//! of sets: the time the pass takes stays a small multiple of one
//! compilation however many functions the program has.
//!
//! Generic functions stay inlined: a subroutine is one copy of the code,
//! and each instantiation is code of its own (E0544 is not lifted).

use crate::lower::{AutoFn, AutoSubs, Lowered};
use crate::outline::kinds::{Kinds, MAX_DEPTH, callee};
use crate::outline::touch::{EV_PLAYER, KIND_BITS, MAX_KINDS, Touch};
use overrust_syntax::Diagnostics;
use overrust_workshop::count::Counter;
use overrust_workshop::ir::{EventHeader, Expr, Program, Rule, Stmt, SubIdx};

/// The deepest call of a subroutine that reads `Event Player` (and no
/// other event value): the third level, which G11 read in game
/// (2026-12-17, game 2.26.0.1: `Event Player` at levels 1 to 3 from three
/// each-player callers in one tick and after waits, and written through at
/// level 3; `C:/OverRust-durable/evidence/sitting-2026-12-17/NOTES.md`
/// row 5). It was two (`MAX_DEPTH - 1`) before. Nothing deeper is known,
/// and the third level only from player and subroutine rules: a subroutine
/// a global rule reaches keeps two ([`from_global`]).
const EVENT_DEPTH: u8 = MAX_DEPTH;

/// The most compilations [`choose`] makes after the one it starts with:
/// each is a compilation of the whole program, so this bounds the time
/// the pass takes to a small multiple of one (a program of 100 candidates
/// would otherwise take about 200).
const MAX_TRIALS: u32 = 12;

/// One compilation of the program to its final IR: what it said, the
/// lowering, the program and the program before outlining (whose moves
/// are checked by outlining itself); `None` if it had errors.
pub(crate) type Trial = Option<(Diagnostics, Lowered, Program, Program)>;

/// What [`choose`] asks `build` for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Build {
    /// Only the lowering, to count the calls (the programs are empty).
    Probe,
    /// The program under `--goal size`.
    Size,
}

/// The functions to make subroutines, given `build`, which compiles the
/// program with a set of them.
///
/// First `build` only lowers ([`Build::Probe`]: the programs it gives are
/// empty) and counts the calls: when no function is called twice, nothing
/// more is compiled.
///
/// The candidates are estimated from the lowering ([`estimates`]) and
/// those that would save elements tried together, in one compilation; a
/// set that does not do, for its elements or what it says, is
/// split in two, most saving first, and each half tried on what was kept.
/// A program whose candidates all do takes two compilations besides the
/// lowering; at most [`MAX_TRIALS`] more follow.
pub(crate) fn choose(mut build: impl FnMut(AutoSubs, Build) -> Trial) -> AutoSubs {
    let Some((_, base, _, _)) = build(AutoSubs::default(), Build::Probe) else {
        return AutoSubs::default();
    };
    let eligible: Vec<&AutoFn> = (base.auto.iter())
        .filter(|f| f.calls >= 2 && !f.raw && !f.hot)
        .collect();
    // Estimated from the lowering, most first; those that would not save
    // anything are not tried.
    let mut ranked: Vec<(f64, usize)> = estimates(&base, &eligible)
        .into_iter()
        .zip(eligible.iter().map(|f| f.fi))
        .filter(|(e, _)| *e > 0.0)
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    // No more than the Workshop's subroutines left: a set past them is an
    // error (E0309), and splitting it would cost compilations.
    let room = crate::lower::MAX_SUBROUTINES.saturating_sub(base.subroutine_names.len());
    let candidates: Vec<usize> = ranked.into_iter().take(room).map(|(_, fi)| fi).collect();
    if candidates.is_empty() {
        return AutoSubs::default();
    }
    let Some((said, _, prog, before)) = build(AutoSubs::default(), Build::Size) else {
        return AutoSubs::default();
    };
    let mut st = State {
        codes: codes_of(&said),
        best: crate::count(&prog).elements,
        deepest: deepest(&before),
        chosen: AutoSubs::default(),
        trials: 0,
    };
    st.settle(candidates, &mut build);
    st.chosen
}

/// Elements a subroutine's rule costs (its header and event).
const RULE_COST: f64 = 2.0;
/// Elements of a `Call Subroutine(name)`.
const CALL_COST: f64 = 2.0;
/// Elements of the writing of one parameter at a call, besides the
/// argument (which an inlined copy has too, where it reads it).
const PARAM_COST: f64 = 2.0;

/// For each function of `fns`, the elements making it a subroutine would
/// save, estimated from the lowering `low` (before any optimisation): its
/// inlined copies (the statements whose origin, or an origin they were
/// inlined into, lies in its declaration), less one copy, the
/// subroutine's rule, and at each call the call and the writing of its
/// parameters. One pass over the program's statements.
fn estimates(low: &Lowered, fns: &[&AutoFn]) -> Vec<f64> {
    let prog = &low.b.prog;
    let mut spans: Vec<(u32, u32, usize)> = (fns.iter().enumerate())
        .map(|(i, f)| (f.span.0, f.span.1, i))
        .collect();
    spans.sort_unstable();
    let mut copies = vec![0u64; fns.len()];
    let counter = Counter::new(prog);
    let mut hit: Vec<usize> = Vec::new();
    for r in &low.rules {
        counter.by_statement(r, &mut |src, elements| {
            hit.clear();
            let mut at = src;
            // A chain of inlined frames is as deep as calls nest.
            for _ in 0..256 {
                let Some(o) = prog.origin_of(at) else { break };
                let k = spans.partition_point(|x| x.0 <= o.span.lo);
                if let Some(&(_, hi, i)) = k.checked_sub(1).map(|k| &spans[k])
                    && o.span.hi <= hi
                    && !hit.contains(&i)
                {
                    hit.push(i);
                }
                at = o.parent;
            }
            for &i in &hit {
                copies[i] += u64::from(elements);
            }
        });
    }
    (fns.iter().zip(copies))
        .map(|(f, c)| {
            let c = c as f64;
            let calls = f64::from(f.calls.max(1));
            c - c / calls - RULE_COST - calls * (CALL_COST + f64::from(f.params) * PARAM_COST)
        })
        .collect()
}

/// What [`choose`] has decided so far.
struct State {
    /// What the program without functions made subroutines says.
    codes: Vec<(&'static str, u32, u32)>,
    /// Elements of the program with [`State::chosen`].
    best: u32,
    deepest: u8,
    chosen: AutoSubs,
    /// Compilations made so far (see [`MAX_TRIALS`]).
    trials: u32,
}

/// Why a set of candidates was not taken.
enum Refused {
    /// These functions, made subroutines, do not mean what their copies
    /// meant (see [`fits`]); the others may.
    Misfits(Vec<usize>),
    /// The set as a whole: an error or a new warning, or no fewer
    /// elements.
    Whole,
}

impl State {
    /// Takes what it can of `batch` (see [`choose`]): a set refused as a
    /// whole is split in two, and each half tried on what was kept, so a
    /// function that does not do (for a warning, say) does not keep the
    /// others out, as long as compilations are left.
    fn settle(&mut self, batch: Vec<usize>, build: &mut impl FnMut(AutoSubs, Build) -> Trial) {
        if batch.is_empty() || self.trials >= MAX_TRIALS {
            return;
        }
        self.trials += 1;
        match self.try_set(&batch, build) {
            Ok(()) => {}
            Err(Refused::Misfits(bad)) => {
                let rest: Vec<usize> = batch.into_iter().filter(|f| !bad.contains(f)).collect();
                self.settle(rest, build);
            }
            Err(Refused::Whole) if batch.len() > 1 => {
                let mut left = batch;
                let right = left.split_off(left.len() / 2);
                self.settle(left, build);
                self.settle(right, build);
            }
            Err(Refused::Whole) => {}
        }
    }

    /// Compiles with `batch` made subroutines too, and keeps them if the
    /// program is smaller, says nothing new, and each of them fits.
    fn try_set(
        &mut self,
        batch: &[usize],
        build: &mut impl FnMut(AutoSubs, Build) -> Trial,
    ) -> Result<(), Refused> {
        let mut trial = self.chosen;
        for &fi in batch {
            trial = trial.with(fi);
        }
        if trial == self.chosen {
            return Err(Refused::Whole); // past `AutoSubs::MAX`
        }
        let (said, low, prog, whole) = build(trial, Build::Size).ok_or(Refused::Whole)?;
        if !same_findings(&self.codes, &codes_of(&said)) {
            return Err(Refused::Whole);
        }
        let elements = crate::count(&prog).elements;
        if elements >= self.best {
            return Err(Refused::Whole);
        }
        let bad = misfits(&low, &whole, batch, self.deepest).ok_or(Refused::Whole)?;
        if !bad.is_empty() {
            // Each fits or not on its own: the others may go without.
            return Err(Refused::Misfits(bad));
        }
        self.best = elements;
        self.chosen = trial;
        Ok(())
    }
}

/// Whether `now` says what `before` said: nothing new, and nothing gone
/// but a rule near the size limit (W0503) that the smaller program no
/// longer has, which is what a subroutine is for.
fn same_findings(before: &[(&'static str, u32, u32)], now: &[(&'static str, u32, u32)]) -> bool {
    use overrust_workshop::rule_size::WARNING_CODE;
    now.iter().all(|c| before.contains(c))
        && before
            .iter()
            .all(|c| c.0 == WARNING_CODE || now.contains(c))
}

/// What was said, as codes and places, in order, each once.
fn codes_of(d: &Diagnostics) -> Vec<(&'static str, u32, u32)> {
    let mut v: Vec<_> = (d.list.iter())
        .map(|x| (x.code, x.span.lo, x.span.hi))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The deepest chain of calls from a rule.
fn deepest(p: &Program) -> u8 {
    let kinds = Kinds::of(p);
    deepest_with(p, &kinds)
}

fn deepest_with(p: &Program, kinds: &Kinds) -> u8 {
    p.rules.iter().map(|r| kinds.depth_in(r)).max().unwrap_or(0)
}

/// Of the functions `new`, made subroutines in `low` (compiled to `p`),
/// those that do not mean what their inlined copies meant (see the module
/// docs). Every subroutine made of a function is checked, the copies for
/// `left` rules, initial values and tests included: each has callers of
/// its own. The subroutines made before that call one of them, or that
/// one of them calls, are checked again: a new call changes how deep they
/// are and what a `Last ...` value crosses. `None` when the set as a whole
/// does not do: one of those no longer fits, or calls go deeper than
/// outlining allows and than the program's deepest chain before.
fn misfits(low: &Lowered, p: &Program, new: &[usize], deepest_before: u8) -> Option<Vec<usize>> {
    let kinds = Kinds::of(p);
    let deepest_now = deepest_with(p, &kinds);
    if deepest_now > MAX_DEPTH && deepest_now > deepest_before {
        return None;
    }
    let bad: Vec<usize> = new
        .iter()
        .copied()
        .filter(|&fi| !fits(low, p, &kinds, fi))
        .collect();
    let new_subs: Vec<usize> = new
        .iter()
        .flat_map(|&fi| subs_of(low, p, fi).into_iter().flatten().flatten())
        .collect();
    let neighbours = (low.auto.iter())
        .filter(|g| g.sub.is_some() && !new.contains(&g.fi))
        .filter(|g| {
            (subs_of(low, p, g.fi).into_iter().flatten().flatten()).any(|s| {
                new_subs
                    .iter()
                    .any(|&n| sub_calls(p, n, s) || sub_calls(p, s, n))
            })
        });
    for g in neighbours {
        if !fits(low, p, &kinds, g.fi) {
            return None;
        }
    }
    Some(bad)
}

/// Each subroutine made of function `fi` in `low`, the original first and
/// then its copies, by its place in `p` (`None` for one that is gone from
/// `p`); `None` if `fi` was not made one.
fn subs_of(low: &Lowered, p: &Program, fi: usize) -> Option<Vec<Option<usize>>> {
    let f = low.auto.iter().find(|f| f.fi == fi)?;
    let sub = f.sub?;
    let place = |s: &SubIdx| {
        let name = low
            .subroutine_names
            .get(usize::from(s.0))
            .cloned()
            .flatten();
        p.subroutine_names
            .iter()
            .position(|n| n.is_some() && *n == name)
    };
    Some(std::iter::once(&sub).chain(&f.copies).map(place).collect())
}

/// Whether the rule of subroutine `a` calls subroutine `b`.
fn sub_calls(p: &Program, a: usize, b: usize) -> bool {
    rule_of(p, a).is_some_and(|r| calls(p, &r.actions, SubIdx(b as u8)))
}

/// The rule of subroutine `s`.
fn rule_of(p: &Program, s: usize) -> Option<&Rule> {
    p.rules
        .iter()
        .find(|r| matches!(r.event, EventHeader::Subroutine(SubIdx(i)) if usize::from(i) == s))
}

/// Whether function `fi`, made subroutines of `p` (see [`subs_of`]), means
/// what its inlined copies meant: every subroutine made of it fits.
fn fits(low: &Lowered, p: &Program, kinds: &Kinds, fi: usize) -> bool {
    let Some(f) = low.auto.iter().find(|f| f.fi == fi) else {
        return false;
    };
    if f.live || f.raw {
        return false;
    }
    let Some(subs) = subs_of(low, p, fi) else {
        return false;
    };
    // The original gone: inlining wrote it back in place of its one call,
    // with what that pass allows. Nothing is gained by making it, and its
    // own checks could not run: refused. A copy gone (one call from a
    // `left` rule, say) was written in place by the same pass, which
    // refuses what a call there would change (a counted jump, a `Last
    // ...` value): no call of it is left to check.
    subs[0].is_some() && subs.iter().flatten().all(|&s| sub_fits(p, kinds, s))
}

/// Whether subroutine `s` of `p`, made of a function, means with its
/// callers what the function's inlined copies meant.
fn sub_fits(p: &Program, kinds: &Kinds, s: usize) -> bool {
    // A body with a counted jump keeps its actions exactly as written
    // (language.md): no copy in it becomes a call, whatever the jump
    // passes over. The function may come from a body that jumps (a raw
    // function inlined into the rule) as well as the rule itself.
    // A disabled copy counts too: it is a disabled call now, with fewer
    // actions than the copy had, and a jump counts disabled actions.
    let sub = SubIdx(s as u8);
    if p.rules
        .iter()
        .any(|r| crate::control::fixed_layout(&r.actions) && names(p, &r.actions, sub))
    {
        return false;
    }
    let Some(rule) = rule_of(p, s) else {
        return true; // an empty body: no rule
    };
    let mut t = Touch::default();
    for x in &rule.actions {
        t.union(&kinds.touches.touch(p, x));
    }
    let depth = kinds.depth_in(rule);
    t.waits == 0
        && !kinds.waits_sub(s)
        && !kinds.cond_ref_sub(s)
        && !kinds.cyclic_sub(s)
        && lasts_fit(p, kinds, s, rule, (t.reads | t.creates) & KIND_BITS)
        && t.events & !EV_PLAYER == 0
        && (t.events == 0 || depth < EVENT_DEPTH || (depth == EVENT_DEPTH && !from_global(p, s)))
}

/// Whether a global rule calls subroutine `s`, directly or through other
/// subroutines. G11 read the third level from each-player rules only.
fn from_global(p: &Program, s: usize) -> bool {
    let mut reached: Vec<usize> = Vec::new();
    let mut todo: Vec<usize> = (0..p.subroutine_names.len())
        .filter(|&t| {
            p.rules.iter().any(|r| {
                matches!(r.event, EventHeader::Global(_)) && calls(p, &r.actions, SubIdx(t as u8))
            })
        })
        .collect();
    while let Some(t) = todo.pop() {
        if reached.contains(&t) {
            continue;
        }
        reached.push(t);
        todo.extend((0..p.subroutine_names.len()).filter(|&u| sub_calls(p, t, u)));
    }
    reached.contains(&s)
}

/// Whether no `Last ...` value of the kinds `bits` crosses a call of `s`
/// (rule `rule`): see the module docs.
fn lasts_fit(p: &Program, kinds: &Kinds, s: usize, rule: &Rule, bits: u32) -> bool {
    let sub = SubIdx(s as u8);
    (0..MAX_KINDS)
        .map(|k| 1u32 << k)
        .filter(|b| bits & b != 0)
        .all(|bit| {
            let mut st = Seen::Old;
            if !reads_made(p, kinds, &rule.actions, bit, None, &mut st) {
                return false;
            }
            p.rules
                .iter()
                .filter(|r| calls(p, &r.actions, sub))
                .all(|r| {
                    !matches!(r.event, EventHeader::Subroutine(_))
                        && reads_made(p, kinds, &r.actions, bit, Some(sub), &mut Seen::Old)
                })
        })
}

/// What a read of a `Last ...` kind would read at a point.
#[derive(Clone, Copy, PartialEq)]
enum Seen {
    /// What it read before: nothing here changed it.
    Old,
    /// What this block made.
    Made,
    /// What the call of the subroutine made, which a read would get across
    /// the call.
    Lost,
}

/// Walks `b` for kind `bit`: in the subroutine's body (`call` is `None`) a
/// read must see `Made`; in a caller, no read may see `Lost`. Another
/// subroutine called that touches the kind must itself read only what it
/// made.
fn reads_made(
    p: &Program,
    kinds: &Kinds,
    b: &[Stmt],
    bit: u32,
    call: Option<SubIdx>,
    st: &mut Seen,
) -> bool {
    let bad = |st: Seen| st == Seen::Lost || (call.is_none() && st == Seen::Old);
    for x in b {
        if call.is_some_and(|c| is_call(p, x, c)) {
            *st = Seen::Lost;
            continue;
        }
        let t = kinds.touches.touch(p, x);
        if (t.reads | t.creates) & bit == 0 {
            continue;
        }
        match x {
            Stmt::Action { id, args, .. } if *id == kinds.call => {
                if !callee_reads_made(p, kinds, args, bit) {
                    return false;
                }
                if t.creates & bit != 0 && *st == Seen::Made {
                    *st = Seen::Old;
                }
            }
            Stmt::Action { .. } => {
                if (t.reads & bit != 0 && bad(*st)) || (t.creates & bit != 0 && t.reads & bit != 0)
                {
                    return false;
                }
                if t.creates & bit != 0 {
                    *st = Seen::Made;
                }
            }
            _ => {
                let own = kinds.touches.touch(p, &crate::outline::inline::shallow(x));
                if (own.reads & bit != 0 && bad(*st))
                    || !nested_reads_made(p, kinds, x, bit, call, st)
                {
                    return false;
                }
            }
        }
    }
    true
}

/// [`reads_made`] of the subroutine a `Call Subroutine` with `args` calls:
/// one that reads only what it made itself. What follows the call reads its
/// value as it did before (no new call between them), but not one the
/// caller's block made.
fn callee_reads_made(
    p: &Program,
    kinds: &Kinds,
    args: &[overrust_workshop::ir::ExprId],
    bit: u32,
) -> bool {
    let own = callee(p, args).and_then(|c| {
        p.rules
            .iter()
            .find(|r| matches!(r.event, EventHeader::Subroutine(SubIdx(i)) if usize::from(i) == c))
    });
    own.filter(|r| !kinds.cyclic_rule(r))
        .is_some_and(|r| reads_made(p, kinds, &r.actions, bit, None, &mut Seen::Old))
}

/// [`reads_made`] of each block nested in `x`, each from `st`; `st` is lost
/// after `x` if it is lost after any of them.
fn nested_reads_made(
    p: &Program,
    kinds: &Kinds,
    x: &Stmt,
    bit: u32,
    call: Option<SubIdx>,
    st: &mut Seen,
) -> bool {
    let mut lost = false;
    for blk in crate::outline::weights::blocks_of(x) {
        let mut c = *st;
        if !reads_made(p, kinds, blk, bit, call, &mut c) {
            return false;
        }
        lost |= c == Seen::Lost;
    }
    if lost {
        *st = Seen::Lost;
    }
    true
}

/// Whether `x` is a `Call Subroutine(s)`.
fn is_call(p: &Program, x: &Stmt, s: SubIdx) -> bool {
    let call = overrust_workshop::Special::get().call_subroutine;
    matches!(x, Stmt::Action { id, args, disabled: false, .. } if *id == call
        && args.first().is_some_and(|a| matches!(p.expr(*a), Expr::SubRef(t) if *t == s)))
}

/// Whether `b` has a call of `s`, enabled or disabled, at any depth.
fn names(p: &Program, b: &[Stmt], s: SubIdx) -> bool {
    let call = overrust_workshop::Special::get().call_subroutine;
    b.iter().any(|x| {
        matches!(x, Stmt::Action { id, args, .. } if *id == call
            && args.first().is_some_and(|a| matches!(p.expr(*a), Expr::SubRef(t) if *t == s)))
            || crate::outline::weights::blocks_of(x)
                .into_iter()
                .any(|blk| names(p, blk, s))
    })
}

/// Whether `b` has an enabled call of `s`, at any depth.
fn calls(p: &Program, b: &[Stmt], s: SubIdx) -> bool {
    b.iter().any(|x| {
        is_call(p, x, s)
            || crate::outline::weights::blocks_of(x)
                .into_iter()
                .any(|blk| calls(p, blk, s))
    })
}

mod trial;
pub(crate) use trial::auto_subs;

#[cfg(test)]
mod tests;
