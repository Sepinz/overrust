//! Inlining subroutines that have one call (`inline-subs`, M3-a).
//!
//! A subroutine called from exactly one `Call Subroutine`, and never named
//! by a `Start Rule` or anything else, is written in place of its call; its
//! rule and its name go, and the subroutines after it are numbered one
//! lower. That saves the call, the rule and its `Abort`s, frees one of the
//! Workshop's 128 subroutines for outlining, and removes a `Call
//! Subroutine` from every run of the caller.
//!
//! A call runs the subroutine to its end in the caller's thread, with the
//! caller's event values (A10, G3, G7, G9 in game): the caller waits while
//! it waits, and nothing else runs in between. So the body runs the same in
//! place, except for what refers to the subroutine itself, which is
//! rewritten or keeps the subroutine:
//!
//! * `Abort` ends the subroutine and returns to the caller (Q3 in game).
//!   In place it would end the caller, so it is rewritten from the body's
//!   structure ([`rewrite`]): a path that reaches an `Abort` ends there,
//!   and what follows goes, once, to the end of every path that does not:
//!   into the one branch of an `If` that may end normally (an `Else` when it
//!   has none), recursively; `Abort If(c)` becomes `If(Not c)` around it.
//!   Where that would copy code (two branches end normally and code
//!   follows), or an `Abort` is in a loop, the subroutine stays. The result
//!   is then checked path by path against the body ([`same_paths`]: the
//!   same conditions in the same order, the same statements), up to 12
//!   conditions; a body it cannot check stays a subroutine.
//! * The actions whose scope is the body itself (`crate::control`):
//!   `Loop`, `Loop If`, `Break` or `Continue` outside a loop of the body,
//!   `Abort If Condition Is ...`, `Loop If Condition Is ...`, and a `Wait`
//!   that is not `Ignore Condition` (they refer to the subroutine's own
//!   position or to the calling rule's conditions, which G5 checked one
//!   level only), here or in what it calls: the subroutine stays.
//! * Recursion (a subroutine on a call cycle) stays.
//! * Event values. The body moves into its caller's rule, where the game
//!   checks them on paste: into a global rule only a body that reads none
//!   (G8: the game refuses them there); into a player rule `Event Player`
//!   (A10), and `Victim`, `Attacker`, `Event Damage` where the rule's event
//!   gives them and G3 tested the event (damage dealt, damage taken, death,
//!   elimination); into a subroutine `Event Player` and those three (it
//!   moves one level up its callers' chain, which A10 and G9 read). Any
//!   other event value keeps the subroutine.
//! * `Last ...` values. The kinds that cross a call both ways (`Last
//!   Created Entity` and `Last Text ID`, in a program that makes them with
//!   `Create Effect` and `Create HUD Text` only: G1, G6) are free. Any
//!   other kind the body (or what it calls) touches, it must make itself,
//!   in a top-level statement, before it reads it, and the caller, a rule
//!   and not a subroutine, must read it nowhere else: then no read relied
//!   on the value crossing the call that goes. Otherwise it stays.
//! * Counted jumps. A caller or a body with a `Skip`, a `Skip If` or a
//!   bare `Else` (`crate::control::fixed_layout`) keeps its actions
//!   exactly as written (language.md): the subroutine stays.
//! * Size. A caller that would come near the game's size limit for a rule
//!   (`rule_size`, W0503: the author may have split it there, or read its
//!   size in game) keeps the call, and a body that would cost elements (an
//!   `Abort If` rewritten) stays.
//!
//! The chain of calls only gets shorter, so outlining's depth limits hold.
//!
//! The debugger still shows the subroutine and its callers: [`placed_at`]
//! notes the call.

use super::kinds::Kinds;
use super::touch::{EV_OTHER, EV_PLAYER, EV_TESTED, MAX_KINDS, TESTED_VALUES, Touch};
use crate::control::{Control, Scope};
use overrust_catalog::catalog;
use overrust_workshop::count::Counter;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Rule, Src, Stmt, SubIdx};
use overrust_workshop::rule_size::{Shape, may_exceed_limit};
use std::collections::{HashMap, HashSet};

/// The player events in whose rules G3 and G7 read the calling rule's
/// `Victim`, `Attacker` and `Event Damage` in a subroutine.
const TESTED_EVENTS: &[&str] = &[
    "player_dealt_damage",
    "player_took_damage",
    "player_died",
    "player_earned_elimination",
];

/// Inlines every subroutine with one call that may be (see the module
/// docs), repeatedly. Returns how many were inlined.
pub fn inline_single_calls(p: &mut Program) -> usize {
    let mut done = 0;
    while let Some(sub) = next_inline(p) {
        apply(p, sub);
        done += 1;
    }
    done
}

/// Inlines the first subroutine that may be, into its caller; which one.
fn next_inline(p: &mut Program) -> Option<SubIdx> {
    let n = p.subroutine_names.len();
    if n == 0 {
        return None;
    }
    let refs = references(p, n);
    let kinds = Kinds::of(p);
    for (s, r) in refs.into_iter().enumerate() {
        let Some(r) = r else { continue };
        if try_one(p, &kinds, SubIdx(s as u8), r).is_some() {
            return Some(SubIdx(s as u8));
        }
    }
    None
}

/// Where a subroutine is named: the rule (by index) of its one reference,
/// when that is a `Call Subroutine` that runs and it is named nowhere else.
fn references(p: &Program, n: usize) -> Vec<Option<usize>> {
    let call = overrust_workshop::Special::get().call_subroutine;
    // (references, the rule of the last call)
    let mut seen: Vec<(u32, Option<usize>)> = vec![(0, None); n];
    for (ri, r) in p.rules.iter().enumerate() {
        for &c in &r.conditions {
            count_refs(p, c, &mut |i| bump(&mut seen, i));
        }
        walk(&r.actions, &mut |s| {
            let Stmt::Action {
                id, args, disabled, ..
            } = s
            else {
                for e in stmt_exprs(s) {
                    count_refs(p, e, &mut |i| bump(&mut seen, i));
                }
                return;
            };
            for (k, &a) in args.iter().enumerate() {
                match p.expr(a) {
                    Expr::SubRef(SubIdx(i)) if k == 0 && *id == call && !*disabled => {
                        if let Some(e) = seen.get_mut(usize::from(*i)) {
                            e.0 += 1;
                            e.1 = Some(ri);
                        }
                    }
                    _ => count_refs(p, a, &mut |i| bump(&mut seen, i)),
                }
            }
        });
    }
    seen.into_iter()
        .map(|(k, r)| if k == 1 { r } else { None })
        .collect()
}

/// A reference that is not the one call: the subroutine stays.
fn bump(seen: &mut [(u32, Option<usize>)], i: usize) {
    if let Some(e) = seen.get_mut(i) {
        e.0 += 2;
    }
}

fn count_refs(p: &Program, e: ExprId, f: &mut impl FnMut(usize)) {
    match p.expr(e) {
        Expr::SubRef(SubIdx(i)) => f(usize::from(*i)),
        Expr::Value(_, args) => {
            for &a in args.iter() {
                count_refs(p, a, f);
            }
        }
        Expr::Player(x, _) => count_refs(p, *x, f),
        _ => {}
    }
}

/// The expressions a statement evaluates itself (not its nested blocks).
fn stmt_exprs(s: &Stmt) -> Vec<ExprId> {
    match s {
        Stmt::Action { args, .. } => args.to_vec(),
        Stmt::If { cond, elifs, .. } => std::iter::once(*cond)
            .chain(elifs.iter().map(|(c, _)| *c))
            .collect(),
        Stmt::While { cond, .. } => vec![*cond],
        Stmt::For {
            player,
            start,
            stop,
            step,
            ..
        } => player
            .iter()
            .copied()
            .chain([*start, *stop, *step])
            .collect(),
    }
}

fn walk(b: &[Stmt], f: &mut impl FnMut(&Stmt)) {
    for s in b {
        f(s);
        match s {
            Stmt::If {
                then, elifs, els, ..
            } => {
                walk(then, f);
                for (_, x) in elifs {
                    walk(x, f);
                }
                if let Some(x) = els {
                    walk(x, f);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => walk(body, f),
            Stmt::Action { .. } => {}
        }
    }
}

/// Writes the body of subroutine `s`, called once from rule `ci`, in place
/// of the call, if it may be; `None` if not, with the program unchanged
/// but for unused expressions.
fn try_one(p: &mut Program, kinds: &Kinds, s: SubIdx, ci: usize) -> Option<()> {
    let ri = sub_rule(p, s, ci)?;
    if !may_move(p, kinds, s, ri, ci) {
        return None;
    }
    let actions = p.rules[ri].actions.clone();
    let body = returns_out(p, &actions)?;
    let mut new_caller = p.rules[ci].clone();
    let at = splice(p, &mut new_caller.actions, s, &body)?;
    if !no_larger(p, ri, ci, &new_caller) {
        return None;
    }
    placed_at(p, ri, at);
    p.rules[ci].actions = new_caller.actions;
    Some(())
}

/// Notes the call at `at` for the statements of rule `ri`, which go in its
/// place ([`Program::in_place`]). An origin that another rule has too is
/// left out: it has callers of its own.
fn placed_at(p: &mut Program, ri: usize, at: Src) {
    if at.is_none() {
        return;
    }
    let calls: HashMap<usize, Src> = (p.in_place.iter())
        .filter_map(|&(from, to)| Some((from.index()?, to)))
        .collect();
    let mut own = HashMap::new();
    let mut others: HashSet<usize> = root(p, &calls, at)
        .and_then(Src::index)
        .into_iter()
        .collect();
    for (i, r) in p.rules.iter().enumerate() {
        walk(&r.actions, &mut |s| {
            let Some(from) = root(p, &calls, s.src()) else {
                return;
            };
            let Some(k) = from.index() else { return };
            if i == ri {
                own.insert(k, from);
            } else {
                others.insert(k);
            }
        });
    }
    let mut own: Vec<(usize, Src)> = (own.into_iter())
        .filter(|(k, _)| !others.contains(k))
        .collect();
    own.sort_unstable_by_key(|x| x.0);
    p.in_place
        .extend(own.into_iter().map(|(_, from)| (from, at)));
}

/// The outermost origin `src` is inlined or written in place into (itself
/// if none).
fn root(p: &Program, calls: &HashMap<usize, Src>, src: Src) -> Option<Src> {
    let mut at = src;
    while let Some(o) = p.origin_of(at) {
        let up = o
            .parent
            .or(*at.index().and_then(|k| calls.get(&k)).unwrap_or(&Src::NONE));
        if up.is_none() {
            return Some(at);
        }
        at = up;
    }
    None
}

/// The rule of subroutine `s`, when it has one rule and that is not the
/// caller `ci`.
fn sub_rule(p: &Program, s: SubIdx, ci: usize) -> Option<usize> {
    let mut defs = (p.rules.iter().enumerate())
        .filter(|(_, r)| matches!(r.event, EventHeader::Subroutine(t) if t == s))
        .map(|(ri, _)| ri);
    let ri = defs.next()?;
    (defs.next().is_none() && ri != ci).then_some(ri)
}

/// Whether the body of `s` (rule `ri`) means in the caller `ci` what it
/// means as a subroutine, but for its `Abort`s (see the module docs).
fn may_move(p: &Program, kinds: &Kinds, s: SubIdx, ri: usize, ci: usize) -> bool {
    let (sub_rule, caller) = (&p.rules[ri], &p.rules[ci]);
    if sub_rule.disabled
        || caller.disabled
        || !sub_rule.conditions.is_empty()
        || kinds.cyclic_sub(usize::from(s.0))
        || kinds.cond_ref_sub(usize::from(s.0))
        || !movable(p, &sub_rule.actions)
        // A counted jump keeps its body exactly as written, the caller's
        // and the body's.
        || crate::control::fixed_layout(&caller.actions)
        || crate::control::fixed_layout(&sub_rule.actions)
    {
        return false;
    }
    // What the body touches, through what it calls too.
    let mut t = super::touch::Touch::default();
    for x in &sub_rule.actions {
        t.union(&kinds.touches.touch(p, x));
    }
    events_fit(caller, t.events) && lasts_fit(p, kinds, s, caller, &sub_rule.actions, &t)
}

/// Whether `new_caller`, the caller `ci` with the body of rule `ri` in
/// place of its call, has no more elements than the two had, and is not
/// near the size limit.
fn no_larger(p: &Program, ri: usize, ci: usize, new_caller: &Rule) -> bool {
    let counter = Counter::new(p);
    let before = counter.rule(&p.rules[ci]).elements + counter.rule(&p.rules[ri]).elements;
    let after = counter.rule(new_caller).elements;
    // A rule near the size limit (W0503) grows no further: its size may
    // have been read in game (`#[allow(W0503)]`), or the author split it.
    after <= before && !may_exceed_limit(&Shape::of(p, new_caller))
}

/// Whether the `Last ...` values the body touches (`t`) mean the same in
/// place. The kinds that cross a call both ways (G1, G6) are not tracked.
/// For another kind the body must make it itself before any read of it,
/// in a statement of its own at its top level, and the caller (a rule,
/// not a subroutine, whose callers might read it after) must read it
/// nowhere else, through its calls too: then no read sees the value cross
/// the call that goes.
fn lasts_fit(
    p: &Program,
    kinds: &Kinds,
    s: SubIdx,
    caller: &Rule,
    body: &[Stmt],
    t: &Touch,
) -> bool {
    let kinds_touched = t.reads | t.creates;
    if kinds_touched == 0 {
        return true;
    }
    if matches!(caller.event, EventHeader::Subroutine(_)) {
        return false;
    }
    (0..MAX_KINDS).all(|k| {
        kinds_touched & (1u32 << k) == 0
            || (made_first(p, kinds, body, k) && !caller_reads(p, kinds, s, caller, 1u32 << k))
    })
}

/// Whether the first top-level statement of `body` that touches kind `k`
/// makes it, and does not read it.
fn made_first(p: &Program, kinds: &Kinds, body: &[Stmt], k: usize) -> bool {
    let bit = 1u32 << k;
    let first = body.iter().find(|x| {
        let tx = kinds.touches.touch(p, x);
        (tx.reads | tx.creates) & bit != 0
    });
    first.is_some_and(|x| {
        kinds.touches.creates_top(x) == Some(k) && kinds.touches.touch(p, x).reads & bit == 0
    })
}

/// Whether `caller` reads the kind `bit` anywhere but in its call of `s`
/// (the body that goes), its conditions included.
fn caller_reads(p: &Program, kinds: &Kinds, s: SubIdx, caller: &Rule, bit: u32) -> bool {
    let call = overrust_workshop::Special::get().call_subroutine;
    let is_the_call = |x: &Stmt| {
        matches!(x, Stmt::Action { id, args, .. } if *id == call
            && args.first().is_some_and(|a| matches!(p.expr(*a), Expr::SubRef(u) if *u == s)))
    };
    let mut read = false;
    walk(&caller.actions, &mut |x| {
        if is_the_call(x) {
        } else if !matches!(x, Stmt::If { .. } | Stmt::While { .. } | Stmt::For { .. }) {
            read |= kinds.touches.touch(p, x).reads & bit != 0;
        } else {
            // The statement's own conditions.
            read |= kinds.touches.touch(p, &shallow(x)).reads & bit != 0;
        }
    });
    read || caller.conditions.iter().any(|&c| {
        let probe = Stmt::While {
            cond: c,
            body: Vec::new(),
            src: overrust_workshop::ir::Src::NONE,
        };
        kinds.touches.touch(p, &probe).reads & bit != 0
    })
}

/// `s` without the statements in it: what it evaluates itself.
pub(crate) fn shallow(s: &Stmt) -> Stmt {
    match s {
        Stmt::If {
            cond, elifs, src, ..
        } => Stmt::If {
            cond: *cond,
            then: Vec::new(),
            elifs: elifs.iter().map(|(c, _)| (*c, Vec::new())).collect(),
            els: None,
            src: *src,
        },
        Stmt::While { cond, src, .. } => Stmt::While {
            cond: *cond,
            body: Vec::new(),
            src: *src,
        },
        Stmt::For {
            player,
            var,
            start,
            stop,
            step,
            src,
            ..
        } => Stmt::For {
            player: *player,
            var: *var,
            start: *start,
            stop: *stop,
            step: *step,
            body: Vec::new(),
            src: *src,
        },
        a => a.clone(),
    }
}

/// Whether the event values `events` mean in `caller`'s rule what they
/// mean in a subroutine it calls.
fn events_fit(caller: &Rule, events: u32) -> bool {
    if events == 0 {
        return true;
    }
    if events & EV_OTHER != 0 {
        return false;
    }
    match &caller.event {
        // The game refuses event values in a global rule (G8).
        EventHeader::Global(_) => false,
        EventHeader::Subroutine(_) => true,
        EventHeader::Player { event, .. } => {
            if events & EV_TESTED == 0 {
                return events & !EV_PLAYER == 0;
            }
            let ident = catalog().event(*event).ident;
            TESTED_EVENTS.contains(&ident)
                && TESTED_VALUES
                    .iter()
                    .filter(|(bit, _)| events & bit != 0)
                    .all(|(_, v)| {
                        overrust_workshop::check::events_of(v).is_some_and(|e| e.contains(&ident))
                    })
        }
    }
}

/// Whether the statements mean the same outside the subroutine, apart from
/// what [`returns_out`] rewrites (`Abort`, `Abort If`): no action whose scope is the subroutine itself
/// (`crate::control`): no `Loop`, `Loop If`, condition action or `Wait`
/// that tests the rule's conditions, and no `Break` or `Continue` outside
/// a loop of the body.
fn movable(p: &Program, b: &[Stmt]) -> bool {
    let c = Control::get();
    !c.any_in(p, b, false, &|sc| {
        matches!(
            sc,
            Scope::Restarts | Scope::RuleConditions | Scope::LoopJump
        )
    })
}

fn is_abort(s: &Stmt, which: overrust_catalog::ActionId) -> bool {
    matches!(s, Stmt::Action { id, disabled: false, .. } if *id == which)
}

/// Whether `b` holds an `Abort` or `Abort If` that runs.
fn aborts(b: &[Stmt]) -> bool {
    let c = Control::get();
    let mut hit = false;
    walk(b, &mut |s| {
        hit |= is_abort(s, c.abort) || is_abort(s, c.abort_if)
    });
    hit
}

/// Whether every path through `b` runs an `Abort`: one at its top level,
/// or an `If` with an `Else` all of whose branches always abort. (A loop
/// may not run; an `Abort If` may not abort.)
fn always_aborts(b: &[Stmt]) -> bool {
    let c = Control::get();
    b.iter().any(|s| match s {
        Stmt::Action { .. } => is_abort(s, c.abort),
        Stmt::If {
            then, elifs, els, ..
        } => {
            els.as_deref().is_some_and(always_aborts)
                && always_aborts(then)
                && elifs.iter().all(|(_, x)| always_aborts(x))
        }
        Stmt::While { .. } | Stmt::For { .. } => false,
    })
}

/// The body `b` as it runs in place of its call: every `Abort` returns to
/// the caller, so each path that reaches one ends there and every other
/// path runs to the end. Built from the structure of `b` (see
/// [`rewrite`]) and then checked path by path against `b` ([`same_paths`]);
/// `None` when it cannot be built without copying code, an `Abort` is in a
/// loop, or the check cannot prove it.
fn returns_out(p: &mut Program, b: &[Stmt]) -> Option<Vec<Stmt>> {
    if !aborts(b) {
        return Some(b.to_vec());
    }
    let out = rewrite(p, b, &[])?;
    same_paths(p, b, &out).then_some(out)
}

/// `b` followed by `k`, its `Abort`s rewritten: a path through `b` that
/// reaches an `Abort` ends there, and every other path goes on with `k`
/// (code that is already rewritten). `k` is placed at most once:
///
/// * a final `Abort` drops what follows it, `k` included;
/// * `Abort If(c)` becomes `If(Not c)` around the rest of `b` and `k`;
/// * an `If` one of whose branches may abort: the rest of `b` and `k` are
///   rewritten once, as the continuation, and go to the end of the one
///   branch that may end normally (an `Else` when the `If` has none), and
///   recursively to the normal ends inside it. A branch that always aborts
///   takes nothing. With two or more branches that may end normally and a
///   continuation that is not empty, `None`: it would be copied;
/// * a loop with an `Abort` in it: `None`.
fn rewrite(p: &mut Program, b: &[Stmt], k: &[Stmt]) -> Option<Vec<Stmt>> {
    let c = Control::get();
    let Some(i) = b.iter().position(|s| aborts(std::slice::from_ref(s))) else {
        return Some(b.iter().chain(k).cloned().collect());
    };
    let mut out = b[..i].to_vec();
    let s = &b[i];
    match s {
        Stmt::Action { .. } if is_abort(s, c.abort) => {}
        Stmt::Action { args, src, .. } => {
            // `Abort If(c)`: the rest runs when `c` is false.
            let cond = *args.first()?;
            let rest = rewrite(p, &b[i + 1..], k)?;
            if !rest.is_empty() {
                let sp = overrust_workshop::Special::get();
                let not = p.add(Expr::Value(sp.not, Box::new([cond])));
                out.push(Stmt::If {
                    cond: not,
                    then: rest,
                    elifs: Vec::new(),
                    els: None,
                    src: *src,
                });
            }
        }
        Stmt::If { .. } => {
            let after = rewrite(p, &b[i + 1..], k)?;
            out.push(rewrite_if(p, s, &after)?);
        }
        Stmt::While { .. } | Stmt::For { .. } => return None,
    }
    Some(out)
}

/// The `If` `s`, one of whose branches may abort, followed by `after`
/// (rewritten already): `after` goes to the end of the one branch that
/// may end normally (an `Else` when `s` has none), none to a branch that
/// always aborts. `None` when two or more may end normally and `after` is
/// not empty (it would be copied), or a branch cannot be rewritten.
fn rewrite_if(p: &mut Program, s: &Stmt, after: &[Stmt]) -> Option<Stmt> {
    let Stmt::If {
        cond,
        then,
        elifs,
        els,
        src,
    } = s
    else {
        return None;
    };
    let empty: Vec<Stmt> = Vec::new();
    let arms: Vec<&[Stmt]> = std::iter::once(&then[..])
        .chain(elifs.iter().map(|(_, x)| &x[..]))
        .chain(std::iter::once(els.as_deref().unwrap_or(&empty)))
        .collect();
    let open = arms.iter().filter(|x| !always_aborts(x)).count();
    if !after.is_empty() && open > 1 {
        return None;
    }
    let mut new = Vec::with_capacity(arms.len());
    for x in &arms {
        let cont: &[Stmt] = if always_aborts(x) { &[] } else { after };
        new.push(rewrite(p, x, cont)?);
    }
    let new_els = new.pop().expect("an else arm");
    let mut new = new.into_iter();
    let new_then = new.next().expect("a then arm");
    let new_elifs = elifs.iter().map(|(c, _)| *c).zip(new).collect();
    Some(Stmt::If {
        cond: *cond,
        then: new_then,
        elifs: new_elifs,
        els: (els.is_some() || !new_els.is_empty()).then_some(new_els),
        src: *src,
    })
}

/// The most conditions [`same_paths`] enumerates (`2^n` paths).
const MAX_PATH_CONDITIONS: u32 = 12;

/// What a path through a body does, in order: the conditions it evaluates
/// with their outcomes, and the other statements it runs (a loop as a
/// whole, since no loop holds an `Abort`).
#[derive(PartialEq, Debug)]
enum Step<'a> {
    Cond(ExprId, bool),
    Run(&'a Stmt),
}

/// Whether `rewritten`, run to its end, does on every path what `original`
/// does up to its first `Abort`: the same conditions, evaluated in the same
/// order with the same outcomes, and the same statements. A path is a
/// sequence of outcomes, the `n`-th condition evaluated taking the `n`-th
/// bit; every sequence of `n` bits for the `n` conditions of `original` is
/// tried (a path evaluates each at most once). `Abort If(c)` evaluates
/// `c`; an `If(Not c)` evaluates `c` and takes its branch when `c` is
/// false. False when either has more than [`MAX_PATH_CONDITIONS`]
/// conditions: not proved.
fn same_paths(p: &Program, original: &[Stmt], rewritten: &[Stmt]) -> bool {
    // Code after an `Abort` is dropped, its conditions with it: the paths
    // are those of the larger of the two.
    let n = conditions(original).max(conditions(rewritten));
    if n > MAX_PATH_CONDITIONS {
        return false;
    }
    (0..1u32 << n).all(|bits| {
        let (mut a, mut b) = (Path::new(p, bits), Path::new(p, bits));
        a.run(original);
        // The rewritten body never aborts, and does what the original did.
        !b.run(rewritten) && a.steps == b.steps
    })
}

/// The conditions of `b` outside loops: of `If`, `Else If` and `Abort If`.
fn conditions(b: &[Stmt]) -> u32 {
    let c = Control::get();
    b.iter()
        .map(|s| match s {
            Stmt::Action { .. } => u32::from(is_abort(s, c.abort_if)),
            Stmt::If {
                then, elifs, els, ..
            } => {
                1 + elifs.len() as u32
                    + conditions(then)
                    + elifs.iter().map(|(_, x)| conditions(x)).sum::<u32>()
                    + els.as_deref().map_or(0, conditions)
            }
            Stmt::While { .. } | Stmt::For { .. } => 0,
        })
        .sum()
}

/// One run of a body along a path (see [`same_paths`]).
struct Path<'a> {
    p: &'a Program,
    bits: u32,
    next: u32,
    steps: Vec<Step<'a>>,
}

impl<'a> Path<'a> {
    fn new(p: &'a Program, bits: u32) -> Self {
        Path {
            p,
            bits,
            next: 0,
            steps: Vec::new(),
        }
    }

    /// Evaluates condition `e`: its outcome, recorded. `Not c` is `c`
    /// evaluated, its outcome negated (so `Not(Not c)`, which the rewrite
    /// of `Abort If(Not c)` gives, is `c`).
    fn cond(&mut self, e: ExprId) -> bool {
        let sp = overrust_workshop::Special::get();
        let (mut base, mut negated) = (e, false);
        while let Expr::Value(v, args) = self.p.expr(base)
            && *v == sp.not
            && args.len() == 1
        {
            base = args[0];
            negated = !negated;
        }
        let bit = (self.bits >> self.next.min(31)) & 1 == 1;
        self.next += 1;
        self.steps.push(Step::Cond(base, bit));
        bit != negated
    }

    /// Runs `b`; whether it ran an `Abort`.
    fn run(&mut self, b: &'a [Stmt]) -> bool {
        let c = Control::get();
        for s in b {
            match s {
                Stmt::Action { args, .. } if is_abort(s, c.abort_if) => {
                    if let Some(&e) = args.first()
                        && self.cond(e)
                    {
                        return true;
                    }
                }
                Stmt::Action { .. } if is_abort(s, c.abort) => return true,
                Stmt::Action { .. } | Stmt::While { .. } | Stmt::For { .. } => {
                    self.steps.push(Step::Run(s));
                }
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    let arm = if self.cond(*cond) {
                        Some(then)
                    } else {
                        let mut taken = None;
                        for (e, x) in elifs {
                            if self.cond(*e) {
                                taken = Some(x);
                                break;
                            }
                        }
                        taken.or(els.as_ref())
                    };
                    if let Some(x) = arm
                        && self.run(x)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Replaces the call of `s` in `b` with `body`; the origin of the call, if
/// it was found.
fn splice(p: &Program, b: &mut Vec<Stmt>, s: SubIdx, body: &[Stmt]) -> Option<Src> {
    let call = overrust_workshop::Special::get().call_subroutine;
    for i in 0..b.len() {
        let hit = match &b[i] {
            Stmt::Action {
                id,
                args,
                disabled: false,
                ..
            } => {
                *id == call
                    && args
                        .first()
                        .is_some_and(|a| matches!(p.expr(*a), Expr::SubRef(t) if *t == s))
            }
            _ => false,
        };
        if hit {
            let at = b[i].src();
            b.splice(i..=i, body.iter().cloned());
            return Some(at);
        }
        let found = match &mut b[i] {
            Stmt::If {
                then, elifs, els, ..
            } => splice(p, then, s, body)
                .or_else(|| elifs.iter_mut().find_map(|(_, x)| splice(p, x, s, body)))
                .or_else(|| splice(p, els.as_mut()?, s, body)),
            Stmt::While { body: x, .. } | Stmt::For { body: x, .. } => splice(p, x, s, body),
            Stmt::Action { .. } => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Drops the rule and the name of `s`, whose one call [`try_one`] replaced,
/// and numbers the subroutines after it one lower.
fn apply(p: &mut Program, s: SubIdx) {
    let ri = p
        .rules
        .iter()
        .position(|r| matches!(r.event, EventHeader::Subroutine(t) if t == s))
        .expect("the subroutine's rule");
    p.rules.remove(ri);
    p.subroutine_names.remove(usize::from(s.0));
    for e in p.exprs.iter_mut() {
        if let Expr::SubRef(SubIdx(i)) = e
            && *i > s.0
        {
            *i -= 1;
        }
    }
    for r in p.rules.iter_mut() {
        if let EventHeader::Subroutine(SubIdx(i)) = &mut r.event
            && *i > s.0
        {
            *i -= 1;
        }
    }
}

#[cfg(test)]
mod tests;
