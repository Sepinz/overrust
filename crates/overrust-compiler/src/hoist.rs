//! Hoisting: loop-invariant code motion and common subexpressions, priced
//! by the optimisation goal.
//!
//! An expression that a loop evaluates on every iteration without anything
//! in the loop changing its inputs can be evaluated once, before the loop,
//! into a temporary variable. An expression that several statements
//! evaluate can be evaluated once, before the first. Both are the same
//! move: evaluate `e` into a temporary before a range of statements and
//! read the temporary at every occurrence in the range.
//!
//! The move costs a `Set Global Variable` (elements, and one action each
//! time the range is entered) and saves `values(e) - 1` value evaluations
//! per occurrence evaluated, plus `expr(e) - 2` elements per occurrence. It
//! pays in elements only for repeated, large expressions; in work it pays
//! when the occurrences run more often than the range is entered, as in a
//! loop. The simulator's profile says how often each runs, and the goal
//! (`crate::goal`) sets the exchange rate; a move is made only when it
//! improves `elements + rate * work`. Over several scenarios the profile is
//! an envelope, and a move must pay in every scenario. An occurrence
//! evaluated once each time its statement is entered, with nothing before
//! it in the range that can end the rule or the iteration, runs exactly as
//! often as the assignment in every scenario, so the two are weighed per
//! entry, at the scenario with the most entries if that costs work and the
//! fewest if it saves. Other occurrences (in a branch or a loop) are
//! credited at their statement's fewest runs. When one of the occurrences
//! is in a branch of an `If-Then-Else`, none is weighed per entry: the
//! branch is evaluated only when taken, which the profile does not count.
//! Such a move is priced at the most entries against the fewest runs, so
//! the copies in branches are credited at their statement's runs, which
//! can be more than they run (a known over-estimate, kept as it was).
//!
//! The move is safe when nothing in the range can change the value:
//!
//! * no wait, `Wait Until`, subroutine call or `Loop` in the range, so no
//!   other rule runs inside it (check A1) and the temporary can be shared
//!   by every rule;
//! * no assignment in the range to a variable the expression reads;
//! * if the expression reads the world (positions, players, ...), every
//!   action in the range is an assignment, a flow action or a message;
//! * no randomness, and no `Current Array Element`/`Index` of a lambda
//!   outside the expression. Lambda bodies are left alone: they run once
//!   per element, a count the profile does not give.
//!
//! Values have no side effects and no errors (division by zero is 0, check
//! A5), so evaluating an expression the range would have skipped is
//! harmless; the profile charges for it.

use crate::goal::Goal;
use overrust_catalog::{ActionId, Tags, ValueId, catalog};
use overrust_syntax::FxHashMap;
use overrust_syntax::intern::FxBuild;

type FxHashSet<T> = std::collections::HashSet<T, FxBuild>;
use overrust_workshop::count::Counter;
use overrust_workshop::graph::Memo;
use overrust_workshop::ir::{Expr, ExprId, Program, Rule, Stmt, VarIdx, VarScope};
use overrust_workshop::sim::Profile;
use std::sync::OnceLock;

/// Simulated actions one value evaluation is worth: the exchange rate
/// between the simulator's two counts, until the server-load calibration
/// (`verify/runtime/`) measures it.
pub const VALUE_WEIGHT: f64 = 0.25;

/// Most temporaries the pass adds to a program.
const MAX_TEMPS: usize = 8;

/// Global variable slots the pass never takes: with fewer than this many
/// free besides the temporaries, it hoists less (or not at all).
const RESERVE: usize = 1;

/// The score of a move out of a loop that costs elements, when a probe
/// takes them all: positive, and below any move that saves elements.
const PROBE_SCORE: f64 = 1e-6;

/// Value evaluations a loop with constant bounds saves per entry for which
/// a move out of it is taken without a profile: the work that repays two
/// elements at the default rate over the profile's 5 seconds, a rule
/// entered about once a second.
const TRIP_BREAK_EVEN: f64 = 20.0;

struct Ids {
    assigns: Vec<ActionId>,
    barriers: Vec<ActionId>,
    harmless: Vec<ActionId>,
    /// Actions that end the rule or the iteration, or skip the actions
    /// after them: statements after one may run fewer times than those
    /// before it.
    exits: Vec<ActionId>,
    lambdas: Vec<ValueId>,
    lambda_ctx: Vec<ValueId>,
    random: Vec<ValueId>,
    /// Values the game accepts only in a visual or HUD action (`Local
    /// Player`: "Local values may only be used in visual or HUD actions"):
    /// no variable can hold them, so no pass may move one out of the
    /// action that reads it.
    local: Vec<ValueId>,
    /// The game's own strings (`String("Hello")`), written in the
    /// language of whoever the text is evaluated for (row 2j of the locale
    /// sitting): an expression reading one stays where it is evaluated, so
    /// a text chosen per player (`crate::viewer`) is not computed once,
    /// on the server, for everyone.
    viewer: Vec<ValueId>,
    var_reads: Vec<ValueId>,
    /// Actions that keep re-evaluating their arguments (HUDs, effects,
    /// chases, ...): a temporary read there would be read again later,
    /// after other rules have reused it.
    reevaluate: FxHashSet<ActionId>,
    set_global: ActionId,
    if_then_else: ValueId,
}

fn ids() -> &'static Ids {
    static I: OnceLock<Ids> = OnceLock::new();
    I.get_or_init(|| {
        let c = catalog();
        let a = |n: &str| c.action_by_ident(n).unwrap_or_else(|| panic!("action {n}"));
        let v = |n: &str| c.must_value(n);
        Ids {
            assigns: [
                "set_global_var",
                "set_player_var",
                "set_global_var_at_index",
                "set_player_var_at_index",
                "modify_global_var",
                "modify_player_var",
                "modify_global_var_at_index",
                "modify_player_var_at_index",
            ]
            .map(a)
            .to_vec(),
            barriers: [
                "wait",
                "wait_until",
                "call_subroutine",
                "loop",
                "loop_if",
                "loop_if_condition_is_true",
                "loop_if_condition_is_false",
            ]
            .map(a)
            .to_vec(),
            harmless: [
                "abort",
                "abort_if",
                "abort_if_condition_is_false",
                "abort_if_condition_is_true",
                "break",
                "continue",
                "small_message",
                "big_message",
                "log_to_inspector",
                "play_effect",
            ]
            .map(a)
            .to_vec(),
            exits: [
                "abort",
                "abort_if",
                "abort_if_condition_is_false",
                "abort_if_condition_is_true",
                "break",
                "continue",
                // Jump over the actions after them.
                "skip",
                "skip_if",
            ]
            .map(a)
            .to_vec(),
            lambdas: [
                "filtered_array",
                "mapped_array",
                "sorted_array",
                "is_true_for_all",
                "is_true_for_any",
            ]
            .map(v)
            .to_vec(),
            lambda_ctx: ["current_array_element", "current_array_index"]
                .map(v)
                .to_vec(),
            random: [
                "random_integer",
                "random_real",
                "random_value_in_array",
                "randomized_array",
            ]
            .map(v)
            .to_vec(),
            local: ["local_player"].map(v).to_vec(),
            viewer: ["string"].map(v).to_vec(),
            var_reads: ["global_var", "player_var"].map(v).to_vec(),
            reevaluate: c
                .actions
                .iter()
                .enumerate()
                .filter(|(_, f)| f.reevaluates())
                .map(|(i, _)| ActionId(i as u16))
                .collect(),
            set_global: a("set_global_var"),
            if_then_else: v("if_then_else"),
        }
    })
}

/// What a range of statements may do to an expression's inputs.
#[derive(Default, Clone)]
struct Effects {
    writes: FxHashSet<(VarScope, u16)>,
    /// A wait, call or `Loop`: the range cannot be hoisted over.
    barrier: bool,
    /// An action that may change what the world reads.
    world: bool,
    /// An action that may end the rule or the iteration (`Abort`,
    /// `Break`, ...): later statements may run fewer times.
    exits: bool,
}

fn effects(p: &Program, s: &Stmt, out: &mut Effects) {
    let ids = ids();
    match s {
        Stmt::Action { disabled: true, .. } => {}
        Stmt::Action { id, args, .. } => {
            out.exits |= ids.exits.contains(id);
            if let Some(k) = ids.assigns.iter().position(|a| a == id) {
                match args.get(k % 2).map(|&a| p.expr(a)) {
                    Some(Expr::VarRef(sc, v)) => {
                        out.writes.insert((*sc, v.0));
                    }
                    _ => out.barrier = true,
                }
            } else if ids.barriers.contains(id) {
                out.barrier = true;
            } else if !ids.harmless.contains(id) {
                out.world = true;
            }
        }
        Stmt::If {
            then, elifs, els, ..
        } => {
            for b in std::iter::once(then)
                .chain(elifs.iter().map(|(_, b)| b))
                .chain(els.iter())
            {
                b.iter().for_each(|s| effects(p, s, out));
            }
        }
        Stmt::While { body, .. } => body.iter().for_each(|s| effects(p, s, out)),
        Stmt::For {
            player, var, body, ..
        } => {
            let scope = if player.is_some() {
                VarScope::Player
            } else {
                VarScope::Global
            };
            out.writes.insert((scope, var.0));
            body.iter().for_each(|s| effects(p, s, out));
        }
    }
}

/// The variables `stmts` write, a `For`'s counter included.
pub(crate) fn writes_of<'a>(
    p: &Program,
    stmts: impl Iterator<Item = &'a Stmt>,
) -> FxHashSet<(VarScope, u16)> {
    let mut fx = Effects::default();
    stmts.for_each(|s| effects(p, s, &mut fx));
    fx.writes
}

/// Facts about an expression, computed once per expression.
#[derive(Clone, Copy, Default)]
struct Shape {
    /// Values the simulator evaluates (tree size).
    values: u64,
    /// Uses a lambda's element or index that the expression does not bind.
    free_ctx: bool,
    random: bool,
    /// Reads a local value (see `Ids::local`).
    local: bool,
    /// Reads a game string (see `Ids::viewer`).
    viewer: bool,
    world: bool,
}

#[derive(Default)]
struct Facts {
    shapes: FxHashMap<ExprId, Shape>,
    reads: FxHashMap<ExprId, Vec<(VarScope, u16)>>,
}

impl Facts {
    fn shape(&mut self, p: &Program, e: ExprId) -> Shape {
        if let Some(s) = self.shapes.get(&e) {
            return *s;
        }
        let ids = ids();
        let s = match p.expr(e).clone() {
            Expr::Value(v, args) => {
                let f = catalog().value(v);
                let mut s = Shape {
                    values: 1,
                    free_ctx: ids.lambda_ctx.contains(&v),
                    random: ids.random.contains(&v),
                    local: ids.local.contains(&v),
                    viewer: ids.viewer.contains(&v),
                    world: !f.tags.has(Tags::CONST)
                        && !f.tags.has(Tags::CTX)
                        && !ids.var_reads.contains(&v),
                };
                let lambda = ids.lambdas.contains(&v);
                for (i, &a) in args.iter().enumerate() {
                    let k = self.shape(p, a);
                    s.values = s.values.saturating_add(k.values);
                    // A lambda binds the element in its body.
                    s.free_ctx |= k.free_ctx && !(lambda && i > 0);
                    s.random |= k.random;
                    s.local |= k.local;
                    s.viewer |= k.viewer;
                    s.world |= k.world;
                }
                s
            }
            Expr::Player(pl, _) => {
                let k = self.shape(p, pl);
                Shape {
                    values: k.values.saturating_add(1),
                    ..k
                }
            }
            _ => Shape {
                values: 1,
                ..Shape::default()
            },
        };
        self.shapes.insert(e, s);
        s
    }

    fn reads(&mut self, p: &Program, e: ExprId) -> Vec<(VarScope, u16)> {
        if let Some(r) = self.reads.get(&e) {
            return r.clone();
        }
        let mut out = Vec::new();
        match p.expr(e).clone() {
            Expr::Global(v) => out.push((VarScope::Global, v.0)),
            Expr::Player(pl, v) => {
                out.push((VarScope::Player, v.0));
                out.extend(self.reads(p, pl));
            }
            Expr::VarRef(sc, v) => out.push((sc, v.0)),
            Expr::Value(_, args) => {
                for a in args.iter() {
                    out.extend(self.reads(p, *a));
                }
            }
            _ => {}
        }
        // Each variable once: an operand read twice reads the same ones.
        out.sort_unstable();
        out.dedup();
        self.reads.insert(e, out.clone());
        out
    }
}

/// Run counts of a statement from the profile.
#[derive(Clone, Default)]
struct Runs {
    /// Entries, fewest in any scenario (what evaluations inside count).
    runs: u64,
    /// Entries, most in any scenario (what a hoisted assignment costs).
    entries: u64,
    /// Loop iterations (`End` runs); 0 for other statements.
    iters: u64,
    kids: Vec<Vec<Runs>>,
}

fn runs_block(stmts: &[Stmt], counts: &[u64], at: &mut usize) -> Vec<Runs> {
    stmts.iter().map(|s| runs_stmt(s, counts, at)).collect()
}

fn runs_stmt(s: &Stmt, counts: &[u64], at: &mut usize) -> Runs {
    let c = |i: usize| counts.get(i).copied().unwrap_or(0);
    let head = *at;
    match s {
        // A disabled action has its place in the profile, never entered.
        Stmt::Action { disabled: true, .. } => {
            *at += 1;
            Runs::default()
        }
        Stmt::Action { .. } => {
            *at += 1;
            Runs {
                runs: c(head),
                entries: c(head),
                ..Runs::default()
            }
        }
        Stmt::If {
            then, elifs, els, ..
        } => {
            *at += 1;
            let mut kids = vec![runs_block(then, counts, at)];
            for (_, b) in elifs {
                *at += 1;
                kids.push(runs_block(b, counts, at));
            }
            if let Some(b) = els {
                *at += 1;
                kids.push(runs_block(b, counts, at));
            }
            *at += 1;
            Runs {
                runs: c(head),
                entries: c(head),
                iters: 0,
                kids,
            }
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => {
            *at += 1;
            let kids = vec![runs_block(body, counts, at)];
            let end = c(*at);
            *at += 1;
            let runs = match s {
                Stmt::While { .. } => c(head).saturating_sub(end),
                _ => c(head),
            };
            Runs {
                runs,
                entries: runs,
                iters: end,
                kids,
            }
        }
    }
}

/// Runs from the fewest counts, with entries from the most.
fn with_entries(low: Vec<Runs>, high: &[Runs]) -> Vec<Runs> {
    low.into_iter()
        .zip(high)
        .map(|(mut l, h)| {
            l.entries = h.entries.max(l.runs);
            l.kids = std::mem::take(&mut l.kids)
                .into_iter()
                .zip(&h.kids)
                .map(|(lk, hk)| with_entries(lk, hk))
                .collect();
            l
        })
        .collect()
}

/// The occurrences of a hoistable expression that one operand of a
/// statement evaluates alike.
#[derive(Clone, Copy)]
struct Occ {
    stmt: usize,
    /// How many there are. Equal expressions share one node, so a node can
    /// stand for far more occurrences than the program has nodes: they are
    /// counted, never listed.
    n: u64,
    evals: u64,
    /// Inside a loop of the statement: evaluated per iteration.
    looped: bool,
    /// Evaluated exactly once each time its statement is entered: not in
    /// a branch or a loop of it.
    straight: bool,
    /// In a branch of an `If-Then-Else`: evaluated only when it is taken.
    branch: bool,
    /// Loops of the statement that enclose it (a `While` or `For`'s own
    /// header counts as inside it).
    depth: u32,
    /// Iterations per entry of the statement, where the loops enclosing it
    /// have constant bounds (a `While` counts once).
    trips: u64,
}

/// Iterations of a `For` with constant bounds; 1 when they are not.
fn constant_trips(p: &Program, start: ExprId, stop: ExprId, step: ExprId) -> u64 {
    match (p.expr(start), p.expr(stop), p.expr(step)) {
        (Expr::Num(a), Expr::Num(b), Expr::Num(c)) if *c > 0.0 && b > a => {
            ((b - a) / c).ceil().clamp(1.0, 1e6) as u64
        }
        _ => 1,
    }
}

/// Collects the occurrences in statement `idx` of a block: every
/// expression node outside lambda bodies, with how often it is evaluated.
#[allow(clippy::too_many_arguments)] // the walk's state, passed down as it is
fn occurrences(
    p: &Program,
    s: &Stmt,
    r: &Runs,
    idx: usize,
    looped: bool,
    straight: bool,
    (depth, trips): (u32, u64),
    tally: &mut Tally,
    out: &mut Vec<(ExprId, Occ)>,
) {
    let add = |e: ExprId,
               evals: u64,
               looped: bool,
               straight: bool,
               (depth, trips): (u32, u64),
               tally: &mut Tally,
               out: &mut Vec<(ExprId, Occ)>| {
        tally.each(p, e, &mut |x, branch, n| {
            // Leaves (numbers, variables, constants) are never worth a
            // temporary.
            if !matches!(p.expr(x), Expr::Value(_, a) if !a.is_empty())
                && !matches!(p.expr(x), Expr::Player(..))
            {
                return;
            }
            out.push((
                x,
                Occ {
                    stmt: idx,
                    n,
                    evals,
                    looped,
                    straight: straight && !looped && !branch,
                    branch,
                    depth,
                    trips,
                },
            ))
        });
    };
    match s {
        Stmt::Action { disabled: true, .. } => {}
        Stmt::Action { id, .. } if ids().reevaluate.contains(id) => {}
        Stmt::Action { args, .. } => args
            .iter()
            .for_each(|&a| add(a, r.runs, looped, straight, (depth, trips), tally, out)),
        Stmt::If {
            cond,
            then,
            elifs,
            els,
            ..
        } => {
            add(*cond, r.runs, looped, straight, (depth, trips), tally, out);
            let blocks = std::iter::once(then)
                .chain(elifs.iter().map(|(_, b)| b))
                .chain(els.iter());
            for (k, b) in blocks.enumerate() {
                let rk = r.kids.get(k);
                for (i, s) in b.iter().enumerate() {
                    let ri = rk.and_then(|v| v.get(i)).cloned().unwrap_or_default();
                    occurrences(p, s, &ri, idx, looped, false, (depth, trips), tally, out);
                }
            }
            for (c, _) in elifs {
                add(*c, r.runs, looped, false, (depth, trips), tally, out);
            }
        }
        Stmt::While { cond, body, .. } => {
            add(
                *cond,
                r.runs + r.iters,
                true,
                false,
                (depth + 1, trips),
                tally,
                out,
            );
            body_occ(p, body, r, idx, (depth + 1, trips), tally, out);
        }
        Stmt::For {
            player,
            start,
            stop,
            step,
            body,
            ..
        } => {
            for &e in player.iter().chain([start]) {
                add(e, r.runs, looped, straight, (depth, trips), tally, out);
            }
            let inner = (depth + 1, trips * constant_trips(p, *start, *stop, *step));
            // The simulator re-evaluates the stop and the step on every
            // iteration (an open question for the game).
            for &e in [stop, step] {
                add(e, r.runs + r.iters, true, false, inner, tally, out);
            }
            body_occ(p, body, r, idx, inner, tally, out);
        }
    }
}

fn body_occ(
    p: &Program,
    body: &[Stmt],
    r: &Runs,
    idx: usize,
    inside: (u32, u64),
    tally: &mut Tally,
    out: &mut Vec<(ExprId, Occ)>,
) {
    let rk = r.kids.first();
    for (i, s) in body.iter().enumerate() {
        let ri = rk.and_then(|v| v.get(i)).cloned().unwrap_or_default();
        occurrences(p, s, &ri, idx, true, false, inside, tally, out);
    }
}

/// Counts how often each node below an expression occurs in it, in time
/// to the nodes and not to the occurrences: `f(f(f(x)))` with an `f` that
/// reads its argument twice has 4 nodes and 15 occurrences.
#[derive(Default)]
struct Tally {
    /// For each expression: the occurrences evaluated always, and those in
    /// a branch of an `If-Then-Else`. All zero between calls.
    counts: Vec<[u64; 2]>,
    seen: Vec<bool>,
    /// The nodes below the expression, each after its operands.
    order: Vec<ExprId>,
}

impl Tally {
    /// Calls `f` with each node of `e`, not entering lambda bodies, whether
    /// it is below a branch of an `If-Then-Else` (evaluated only when
    /// taken), and how many times it occurs so.
    fn each(&mut self, p: &Program, e: ExprId, f: &mut dyn FnMut(ExprId, bool, u64)) {
        if self.seen.len() < p.exprs.len() {
            self.seen.resize(p.exprs.len(), false);
            self.counts.resize(p.exprs.len(), [0; 2]);
        }
        self.visit(p, e);
        self.counts[e.0 as usize][0] = 1;
        // Every parent comes before its operands: its count is complete.
        while let Some(x) = self.order.pop() {
            self.seen[x.0 as usize] = false;
            let [always, taken] = std::mem::take(&mut self.counts[x.0 as usize]);
            if always > 0 {
                f(x, false, always);
            }
            if taken > 0 {
                f(x, true, taken);
            }
            operands(p, x, &mut |a, branch| {
                let to = &mut self.counts[a.0 as usize];
                if branch {
                    to[1] = to[1].saturating_add(always.saturating_add(taken));
                } else {
                    to[0] = to[0].saturating_add(always);
                    to[1] = to[1].saturating_add(taken);
                }
            });
        }
    }

    fn visit(&mut self, p: &Program, e: ExprId) {
        if std::mem::replace(&mut self.seen[e.0 as usize], true) {
            return;
        }
        operands(p, e, &mut |a, _| self.visit(p, a));
        self.order.push(e);
    }
}

/// Calls `f` on the operands of `e` that are evaluated once with it: not a
/// lambda's body, nor a setting's arguments, which must stay literals. With
/// each, whether it is a branch of an `If-Then-Else`.
fn operands(p: &Program, e: ExprId, f: &mut dyn FnMut(ExprId, bool)) {
    match p.expr(e) {
        Expr::Value(v, _) if catalog().value(*v).tags.has(Tags::LITERAL) => {}
        Expr::Value(v, args) => {
            let lambda = ids().lambdas.contains(v);
            let choice = *v == ids().if_then_else;
            for (i, &a) in args.iter().enumerate() {
                if !(lambda && i > 0) {
                    f(a, choice && i > 0);
                }
            }
        }
        Expr::Player(pl, _) => f(*pl, false),
        _ => {}
    }
}

/// Replacing one expression by another throughout a block.
struct Replace {
    target: ExprId,
    with: ExprId,
    /// Whether a node holds `target` where [`replace`] looks: one that does
    /// not is kept as it is, so it need not be rebuilt.
    holds: FxHashMap<ExprId, bool>,
    /// What each node rebuilt became: a node shared by many places stays
    /// shared, so its copies are still seen as one expression by the next
    /// move, and the program grows by its nodes and not by its text.
    done: FxHashMap<ExprId, ExprId>,
}

impl Replace {
    fn new(target: ExprId, with: ExprId) -> Replace {
        Replace {
            target,
            with,
            holds: FxHashMap::default(),
            done: FxHashMap::default(),
        }
    }

    fn holds(&mut self, p: &Program, e: ExprId) -> bool {
        if e == self.target {
            return true;
        }
        if let Some(&h) = self.holds.get(&e) {
            return h;
        }
        let h = match p.expr(e) {
            Expr::Value(v, _) if catalog().value(*v).tags.has(Tags::LITERAL) => false,
            Expr::Value(v, args) => {
                let lambda = ids().lambdas.contains(v);
                args.iter()
                    .enumerate()
                    .any(|(i, &a)| !(lambda && i > 0) && self.holds(p, a))
            }
            Expr::Player(pl, _) => self.holds(p, *pl),
            _ => false,
        };
        self.holds.insert(e, h);
        h
    }
}

/// Replaces `rp.target` by `rp.with` in `e`, not entering lambda bodies.
fn replace(p: &mut Program, e: ExprId, rp: &mut Replace) -> ExprId {
    let (target, with) = (rp.target, rp.with);
    if e == target {
        return with;
    }
    if !rp.holds(p, e) {
        return e;
    }
    if let Some(&n) = rp.done.get(&e) {
        return n;
    }
    let new = match p.expr(e).clone() {
        Expr::Value(v, _) if catalog().value(v).tags.has(Tags::LITERAL) => e,
        Expr::Value(v, args) => {
            let lambda = ids().lambdas.contains(&v);
            let new: Vec<ExprId> = args
                .iter()
                .enumerate()
                .map(|(i, &a)| {
                    if lambda && i > 0 {
                        a
                    } else {
                        replace(p, a, rp)
                    }
                })
                .collect();
            if new[..] == args[..] {
                e
            } else {
                p.add(Expr::Value(v, new.into()))
            }
        }
        Expr::Player(pl, v) => {
            let n = replace(p, pl, rp);
            if n == pl {
                e
            } else {
                p.add(Expr::Player(n, v))
            }
        }
        _ => e,
    };
    rp.done.insert(e, new);
    new
}

/// Replaces in `s`; whether anything changed.
fn replace_stmt(p: &mut Program, s: &mut Stmt, rp: &mut Replace) -> bool {
    let mut changed = false;
    let mut r = |p: &mut Program, e: &mut ExprId, rp: &mut Replace| {
        let n = replace(p, *e, rp);
        changed |= n != *e;
        *e = n;
    };
    let kids = |p: &mut Program, b: &mut [Stmt], rp: &mut Replace| {
        b.iter_mut().fold(false, |c, s| replace_stmt(p, s, rp) | c)
    };
    let mut nested = false;
    match s {
        Stmt::Action { id, .. } if ids().reevaluate.contains(id) => {}
        Stmt::Action { args, .. } => args.iter_mut().for_each(|a| r(p, a, rp)),
        Stmt::If {
            cond,
            then,
            elifs,
            els,
            ..
        } => {
            r(p, cond, rp);
            nested |= kids(p, then, rp);
            for (c, b) in elifs.iter_mut() {
                r(p, c, rp);
                nested |= kids(p, b, rp);
            }
            if let Some(b) = els {
                nested |= kids(p, b, rp);
            }
        }
        Stmt::While { cond, body, .. } => {
            r(p, cond, rp);
            nested |= kids(p, body, rp);
        }
        Stmt::For {
            player,
            start,
            stop,
            step,
            body,
            ..
        } => {
            if let Some(pl) = player {
                r(p, pl, rp);
            }
            r(p, start, rp);
            r(p, stop, rp);
            r(p, step, rp);
            nested |= kids(p, body, rp);
        }
    }
    changed | nested
}

/// The best move in a block: `(expr, first, last, score, d_elements, hot)`.
type Move = (ExprId, usize, usize, f64, f64, bool);

/// A temporary held in one block: its slot (an index into the pass's
/// temporaries) and the statements from its assignment to its last read.
type Held = (usize, usize, usize);

struct Pass {
    rate: f64,
    seconds: f64,
    temps: Vec<u16>,
    /// For each temporary: how many enclosing statements it is live
    /// across (a temporary read in a statement is live over the whole
    /// statement, nested blocks included), and whether any move used it.
    live: Vec<u32>,
    taken: Vec<bool>,
    hoisted: u32,
    facts: Facts,
    tally: Tally,
    /// Saw a move out of a loop that costs elements: only the work it
    /// saves could justify it, which needs a profile.
    wants_profile: bool,
    /// With a profile: the moves weighed whose code the profile never ran
    /// (see [`Hoisted::blind`]): the rule of each, the pair (rule,
    /// expression) once.
    blind: Vec<usize>,
    blind_seen: FxHashSet<(usize, ExprId)>,
    /// The rule being hoisted.
    rule: usize,
    /// Measuring what the profile could change (`at_stake`): every move
    /// out of a loop that is safe is made, whatever it costs, and `stake`
    /// adds up the elements those moves cost.
    probe: bool,
    stake: u32,
    /// Some move a probe made is out of a loop likely to run often (see
    /// [`Pass::hot`]).
    hot: bool,
    /// Loops around the block being hoisted.
    loops: u32,
    /// Blocks of the rule around the block being hoisted (0: the rule's
    /// own actions), and whether the rule's action it is under never ran.
    nest: u32,
    top_unseen: bool,
}

/// The effects of a block's statements, indexed so that what a range of
/// them may do is found without merging them: a candidate's range can
/// span most of a long rule.
struct Spans {
    /// Barriers and world actions before each statement (prefix counts).
    barriers: Vec<u32>,
    world: Vec<u32>,
    /// Statements that may end the rule or the iteration, likewise.
    exits: Vec<u32>,
    /// The statements writing each variable, in order.
    writes: FxHashMap<(VarScope, u16), Vec<usize>>,
}

impl Spans {
    fn new(scans: &[Scan]) -> Spans {
        let mut barriers = Vec::with_capacity(scans.len() + 1);
        let mut world = Vec::with_capacity(scans.len() + 1);
        let mut exits = Vec::with_capacity(scans.len() + 1);
        let (mut b, mut w, mut x) = (0, 0, 0);
        let mut writes: FxHashMap<(VarScope, u16), Vec<usize>> = FxHashMap::default();
        for (i, sc) in scans.iter().enumerate() {
            barriers.push(b);
            world.push(w);
            exits.push(x);
            b += u32::from(sc.fx.barrier);
            w += u32::from(sc.fx.world);
            x += u32::from(sc.fx.exits);
            for &v in &sc.fx.writes {
                writes.entry(v).or_default().push(i);
            }
        }
        barriers.push(b);
        world.push(w);
        exits.push(x);
        Spans {
            barriers,
            world,
            exits,
            writes,
        }
    }

    /// Whether a statement in `first..=last` writes `v`.
    fn writes(&self, v: (VarScope, u16), first: usize, last: usize) -> bool {
        self.writes.get(&v).is_some_and(|at| {
            let k = at.partition_point(|&i| i < first);
            at.get(k).is_some_and(|&i| i <= last)
        })
    }
}

/// What [`Pass::best`] needs of one statement of a block: its effects and
/// its occurrences. Kept while a block is hoisted, and redone only for the
/// statements a move changes.
struct Scan {
    fx: Effects,
    occ: Vec<(ExprId, Occ)>,
}

impl Scan {
    fn of(p: &Program, s: &Stmt, r: &Runs, tally: &mut Tally) -> Scan {
        let mut fx = Effects::default();
        effects(p, s, &mut fx);
        let mut occ = Vec::new();
        // The statement's index is set when the scans are grouped: moves
        // insert statements before it.
        occurrences(p, s, r, 0, false, true, (0, 1), tally, &mut occ);
        Scan { fx, occ }
    }
}

impl Pass {
    /// Finds the most valuable hoist in a block, given its statements'
    /// scans and runs.
    fn best(
        &mut self,
        p: &Program,
        stmts: &[Stmt],
        scans: &[Scan],
        runs: &[Runs],
        held: &[Held],
    ) -> Option<Move> {
        let counter = Counter::new(p);
        // The occurrences of each expression together, in the program's
        // expression order (deterministic); the sort is stable, so each
        // group stays in statement order.
        let mut occs: Vec<(ExprId, Occ)> = Vec::new();
        for (i, sc) in scans.iter().enumerate() {
            occs.extend(sc.occ.iter().map(|&(e, o)| (e, Occ { stmt: i, ..o })));
        }
        occs.sort_by_key(|(e, _)| e.0);
        // What a range of statements may do: only a candidate needs it.
        let mut spans: Option<Spans> = None;
        let mut best: Option<Move> = None;
        let mut at = 0;
        while at < occs.len() {
            let e = occs[at].0;
            let end = at + occs[at..].iter().take_while(|(x, _)| *x == e).count();
            let list = &occs[at..end];
            at = end;
            // One occurrence outside a loop runs at most once per entry:
            // moving it costs two elements and saves no work.
            let times = |of: &dyn Fn(&Occ) -> bool| {
                let n = |t: u64, (_, o): &(ExprId, Occ)| t.saturating_add(o.n);
                list.iter().filter(|(_, o)| of(o)).fold(0, n)
            };
            let all = times(&|_| true);
            if all < 2 && !list[0].1.looped {
                continue;
            }
            let sh = self.facts.shape(p, e);
            if sh.values < 2 || sh.free_ctx || sh.random || sh.local || sh.viewer {
                continue;
            }
            let c = counter.expr(e);
            if c < 3 {
                continue;
            }
            let first = list.iter().map(|(_, o)| o.stmt).min().unwrap_or(0);
            let last = list.iter().map(|(_, o)| o.stmt).max().unwrap_or(0);
            // A statement the profile has not seen is not priced.
            let Some(&Runs {
                runs: fewest,
                entries: most,
                ..
            }) = runs.get(first)
            else {
                continue;
            };
            // An occurrence evaluated once per entry of its statement, with
            // nothing before it in the range that can end the rule or the
            // iteration, runs exactly as often as the assignment, in every
            // scenario: it is credited in the same scenario as the
            // assignment is charged. The others are credited at their
            // fewest evaluations.
            // A copy in an `If-Then-Else` branch may run less often than its
            // statement, which the profile does not count: then no copy is
            // weighed per entry, and the move is priced as before.
            let spans = &*spans.get_or_insert_with(|| Spans::new(scans));
            let branched = list.iter().any(|(_, o)| o.branch);
            let exact =
                |o: &Occ| !branched && o.straight && spans.exits[o.stmt] == spans.exits[first];
            let k_exact = times(&exact) as f64;
            let others: u64 = list
                .iter()
                .filter(|(_, o)| !exact(o))
                .fold(0, |t, (_, o)| t.saturating_add(o.evals.saturating_mul(o.n)));
            let k = all as f64;
            let d_elements = f64::from(c) - k * f64::from(c - 2);
            let v = sh.values as f64;
            // Work per entry: the assignment, less the exact occurrences.
            // Its worst scenario is the one with the most entries if it
            // costs, the fewest if it saves.
            let per_entry = 1.0 + v * VALUE_WEIGHT - k_exact * (v - 1.0) * VALUE_WEIGHT;
            let worst = if per_entry >= 0.0 { most } else { fewest };
            let d_work = (worst as f64 * per_entry - others as f64 * (v - 1.0) * VALUE_WEIGHT)
                / self.seconds;
            let needs_work = d_elements > 0.0 && list.iter().any(|(_, o)| o.looped);
            // A probe takes the moves that cost elements after those that
            // save them.
            let score = if self.probe && needs_work {
                PROBE_SCORE
            } else {
                -(d_elements + self.rate * d_work)
            };
            // Code the profile never ran has no work in it, so a move out
            // of it that costs elements and is paid for by the work it
            // saves is declined as if the code were cold, which it may
            // not be (it may start after the profile ends). (A move that
            // saves elements and costs work is made at no cost there:
            // it can only be dropped for a few elements, which is not
            // worth a longer profile.) Only
            // under an action of the rule that never ran (a branch not
            // taken, in an action that ran, is not late), and in a loop
            // that runs often enough per entry to repay the move (`counted`):
            // the work a move out of another could save is too little to
            // look for.
            if self.rate > 0.0
                && most == 0
                && (self.nest == 0 || self.top_unseen)
                && needs_work
                && self.counted(list, v)
                && !self.blind_seen.contains(&(self.rule, e))
                && self.slot_for(p, stmts, held, e, first, last).is_some()
                && self.safe(p, e, sh, spans, first, last)
            {
                self.blind_seen.insert((self.rule, e));
                self.blind.push(self.rule);
            }
            if score <= 1e-9 || best.is_some_and(|b| b.3 >= score) {
                if needs_work && self.rate == 0.0 && !self.wants_profile {
                    self.wants_profile = self.safe(p, e, sh, spans, first, last);
                }
                continue;
            }
            if self.slot_for(p, stmts, held, e, first, last).is_some()
                && self.safe(p, e, sh, spans, first, last)
            {
                best = Some((
                    e,
                    first,
                    last,
                    score,
                    d_elements,
                    needs_work && self.hot(list, v),
                ));
            }
        }
        best
    }

    /// Whether a move out of a loop is one of those that decide the work
    /// and not the size, by what is known without running the program: its
    /// copies sit two loops deep or more (a rule-level `While` counts), or
    /// the loops around the copies have constant bounds and run it often
    /// enough per entry to repay the assignment (`TRIP_BREAK_EVEN`
    /// evaluations saved). Whether a rule runs for each player is not
    /// asked: most OverPy rules do, and a loop that runs once per player
    /// is not hot unless it is nested or repeated, which the first test
    /// sees.
    fn hot(&self, list: &[(ExprId, Occ)], values: f64) -> bool {
        let depth = list.iter().map(|(_, o)| o.depth).max().unwrap_or(0);
        let trips = list.iter().map(|(_, o)| o.trips).max().unwrap_or(1);
        self.loops + depth >= 2 || trips as f64 * (values - 1.0) >= TRIP_BREAK_EVEN
    }

    /// Whether the loops around the copies have constant bounds and run
    /// them often enough per entry to repay the move (`TRIP_BREAK_EVEN`
    /// evaluations saved): the half of [`Pass::hot`] that does not rest on
    /// loops of unknown length. A longer profile is worth its time for
    /// that, and not for a loop nested in a rule-level loop that may run
    /// once.
    fn counted(&self, list: &[(ExprId, Occ)], values: f64) -> bool {
        let trips = list.iter().map(|(_, o)| o.trips).max().unwrap_or(1);
        trips as f64 * (values - 1.0) >= TRIP_BREAK_EVEN
    }

    /// A temporary free over the statements `first..=last` of the current
    /// block: not live across an enclosing statement, and not held by a
    /// move whose statements overlap. The lowest one, so the pool stays
    /// as small as it can.
    ///
    /// A move may also share the slot of a temporary it overlaps in one
    /// statement, when each writes the slot only after the other's last
    /// read:
    ///
    /// * the old temporary dies in the move: assigned before `first`, and
    ///   every read of it from `first` on is inside the moved expression
    ///   `e`, which the new assignment evaluates before it writes the slot;
    /// * the new one dies in the old one's assignment: that assignment is
    ///   the last statement of the move (`last`), so the new temporary is
    ///   read there only by the expression the old one is computed from.
    ///
    /// The larger expression is moved first, so the first case arises
    /// when a smaller one is moved later and the second when the smaller
    /// one is read outside the larger; a three-level chain does not always
    /// fit one slot.
    fn slot_for(
        &self,
        p: &Program,
        stmts: &[Stmt],
        held: &[Held],
        e: ExprId,
        first: usize,
        last: usize,
    ) -> Option<usize> {
        (0..self.temps.len()).find(|&t| {
            self.live[t] == 0
                && held
                    .iter()
                    .filter(|&&(slot, a, b)| slot == t && a <= last && first <= b)
                    .all(|&(_, a, b)| {
                        a == last
                            || (a < first
                                && stmts[first..=b.min(stmts.len() - 1)]
                                    .iter()
                                    .all(|s| !reads_outside(p, s, self.temps[t], e)))
                    })
        })
    }

    /// Nothing in the range can change `e`'s value (see the module docs).
    fn safe(
        &mut self,
        p: &Program,
        e: ExprId,
        sh: Shape,
        spans: &Spans,
        first: usize,
        last: usize,
    ) -> bool {
        let barrier = spans.barriers[last + 1] > spans.barriers[first];
        let world = spans.world[last + 1] > spans.world[first];
        if barrier || (sh.world && world) {
            return false;
        }
        !self
            .facts
            .reads(p, e)
            .iter()
            .any(|&r| spans.writes(r, first, last))
    }

    fn block(&mut self, p: &mut Program, stmts: &mut Vec<Stmt>, runs: &mut Vec<Runs>) {
        runs.resize(stmts.len(), Runs::default());
        let mut held: Vec<Held> = Vec::new();
        let mut scans: Vec<Scan> = if self.live.contains(&0) {
            stmts
                .iter()
                .zip(runs.iter())
                .map(|(s, r)| Scan::of(p, s, r, &mut self.tally))
                .collect()
        } else {
            Vec::new()
        };
        // Hoist at this level until nothing pays.
        while !scans.is_empty() {
            let Some((e, first, last, _, cost, hot)) = self.best(p, stmts, &scans, runs, &held)
            else {
                break;
            };
            let Some(slot) = self.slot_for(p, stmts, &held, e, first, last) else {
                break;
            };
            // The temporaries that die in this move end at its assignment.
            let dying: Vec<usize> = (0..held.len())
                .filter(|&k| held[k].0 == slot && held[k].1 < first && first <= held[k].2)
                .collect();
            self.taken[slot] = true;
            if self.probe && cost > 0.0 {
                self.stake += cost as u32;
                self.hot |= hot;
            }
            let t = self.temps[slot];
            self.hoisted += 1;
            let read = p.add(Expr::Global(VarIdx(t)));
            let mut rp = Replace::new(e, read);
            let changed: Vec<bool> = stmts[first..=last]
                .iter_mut()
                .map(|s| replace_stmt(p, s, &mut rp))
                .collect();
            let target = p.add(Expr::VarRef(VarScope::Global, VarIdx(t)));
            // The computation comes from the first statement that used it.
            let src = stmts[first].src();
            // The assignment goes in before `first`: the moves held so far
            // shift with the statements they cover.
            for h in &mut held {
                if first <= h.1 {
                    h.1 += 1;
                }
                if first <= h.2 {
                    h.2 += 1;
                }
            }
            for k in dying {
                held[k].2 = first;
            }
            held.push((slot, first, last + 1));
            stmts.insert(
                first,
                Stmt::Action {
                    id: ids().set_global,
                    args: Box::new([target, e]),
                    disabled: false,
                    comment: None,
                    src,
                },
            );
            let (low, high) = runs.get(first).map_or((0, 0), |r| (r.runs, r.entries));
            runs.insert(
                first,
                Runs {
                    runs: low,
                    entries: high,
                    ..Runs::default()
                },
            );
            // Only the assignment and the statements that read `e` changed.
            for (k, _) in changed.iter().enumerate().filter(|c| *c.1) {
                let at = first + k;
                scans[at] = Scan::of(p, &stmts[at + 1], &runs[at + 1], &mut self.tally);
            }
            let assignment = Scan::of(p, &stmts[first], &runs[first], &mut self.tally);
            scans.insert(first, assignment);
        }
        // Then inside nested blocks, with the temporaries held across the
        // (a loop's body has one more loop around it)
        // statement still live: they may be read anywhere below.
        for (i, (s, r)) in stmts.iter_mut().zip(runs.iter_mut()).enumerate() {
            let across: Vec<usize> = held
                .iter()
                .filter(|h| h.1 <= i && i <= h.2)
                .map(|h| h.0)
                .collect();
            let s_is_loop = matches!(s, Stmt::While { .. } | Stmt::For { .. });
            let kids: Vec<&mut Vec<Stmt>> = match s {
                Stmt::Action { .. } => Vec::new(),
                Stmt::If {
                    then, elifs, els, ..
                } => std::iter::once(then)
                    .chain(elifs.iter_mut().map(|(_, b)| b))
                    .chain(els.iter_mut())
                    .collect(),
                Stmt::While { body, .. } | Stmt::For { body, .. } => vec![body],
            };
            if r.kids.len() < kids.len() {
                r.kids.resize(kids.len(), Vec::new());
            }
            for &t in &across {
                self.live[t] += 1;
            }
            let looping = u32::from(s_is_loop);
            self.loops += looping;
            if self.nest == 0 {
                self.top_unseen = r.entries == 0;
            }
            self.nest += 1;
            for (b, rk) in kids.into_iter().zip(r.kids.iter_mut()) {
                self.block(p, b, rk);
            }
            self.nest -= 1;
            self.loops -= looping;
            for &t in &across {
                self.live[t] -= 1;
            }
        }
    }
}

/// Whether `s` reads the global `t` anywhere `replace` of `skip` would not
/// remove the read: not inside an occurrence of `skip` it would replace.
fn reads_outside(p: &Program, s: &Stmt, t: u16, skip: ExprId) -> bool {
    let reads = |e: ExprId| expr_reads(p, e, t, skip, false);
    let all = |b: &[Stmt]| b.iter().any(|s| reads_outside(p, s, t, skip));
    match s {
        Stmt::Action { disabled: true, .. } => false,
        Stmt::Action { id, args, .. } => {
            let keep = ids().reevaluate.contains(id);
            args.iter().any(|&a| expr_reads(p, a, t, skip, keep))
        }
        Stmt::If {
            cond,
            then,
            elifs,
            els,
            ..
        } => {
            reads(*cond)
                || all(then)
                || elifs.iter().any(|(c, b)| reads(*c) || all(b))
                || els.as_deref().is_some_and(all)
        }
        Stmt::While { cond, body, .. } => reads(*cond) || all(body),
        Stmt::For {
            player,
            start,
            stop,
            step,
            body,
            ..
        } => {
            player.is_some_and(reads) || reads(*start) || reads(*stop) || reads(*step) || all(body)
        }
    }
}

/// Whether `e` reads global `t`, other than inside `skip` where `replace`
/// would replace it (`kept`: it would not, in a lambda body or an action
/// that keeps re-evaluating its arguments).
fn expr_reads(p: &Program, e: ExprId, t: u16, skip: ExprId, kept: bool) -> bool {
    expr_reads_in(p, e, t, skip, kept, &mut Memo::default())
}

fn expr_reads_in(
    p: &Program,
    e: ExprId,
    t: u16,
    skip: ExprId,
    kept: bool,
    been: &mut Memo<(ExprId, bool)>,
) -> bool {
    if e == skip && !kept {
        return false;
    }
    // A read found before ended the walk.
    if !been.enter((e, kept)) {
        return false;
    }
    match p.expr(e) {
        Expr::Global(v) => v.0 == t,
        Expr::Value(v, args) => {
            let lambda = ids().lambdas.contains(v);
            args.iter()
                .enumerate()
                .any(|(i, &a)| expr_reads_in(p, a, t, skip, kept || (lambda && i > 0), been))
        }
        Expr::Player(pl, _) => expr_reads_in(p, *pl, t, skip, kept, been),
        _ => false,
    }
}

/// Free global variable slots for temporaries.
///
/// The pass leaves [`RESERVE`] slots free: a program near the limit keeps
/// room for the user's next variable (and the game's own, for the
/// Workshop's count is a hard error), and the user sees how much is left.
fn free_globals(p: &Program, n: usize) -> Vec<u16> {
    let free: Vec<u16> = (0..128u16)
        .filter(|&i| {
            p.global_names
                .get(usize::from(i))
                .is_none_or(|x| x.is_none())
        })
        .collect();
    let spare = free.len().saturating_sub(RESERVE);
    free.into_iter().take(n.min(spare)).collect()
}

/// What [`hoist`] did.
#[derive(Clone, Debug, Default)]
pub struct Hoisted {
    pub moved: u32,
    /// Without a profile: a move out of a loop was possible that costs
    /// elements, so only the work it saves could justify it. Every other
    /// move is decided by elements: outside loops an occurrence runs at
    /// most as often as the range is entered, so a move that saves
    /// elements costs at most one action per entry.
    pub wants_profile: bool,
    /// With a profile: the moves that would be priced by the work in code
    /// the profile never ran (it counted no entry, in any scenario, of the
    /// rule's action they are under), weighed at no work, as cold code. One
    /// entry for each, the index of its rule. Whether the code is cold is
    /// not known: it may start after the profile's last second, which a
    /// longer profile would show.
    pub blind: Vec<usize>,
    /// The elements the moves that need the work they save would cost; set
    /// only by [`at_stake`].
    pub stake: u32,
    pub hot: bool,
}

/// Hoists what pays under `goal`, given the program's profile. Without
/// one, only moves that save elements are made.
pub fn hoist(p: &mut Program, profile: Option<&Profile>, goal: Goal) -> Hoisted {
    run(p, profile, goal, false)
}

/// What a probe found: see [`at_stake`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Stake {
    /// Elements the moves out of loops would cost together.
    pub elements: u32,
    /// Some of them are out of a loop that is likely to run often: its work
    /// may matter more than the elements, whatever they are.
    pub hot: bool,
}

/// The elements that the moves out of loops, which [`hoist`] makes only for
/// the work they save, would cost together: all that a profile can change
/// in the program's size. Hoists `p` as it would with every such move made,
/// so `p` is changed: give it a copy.
pub fn at_stake(p: &mut Program, goal: Goal) -> Stake {
    let done = run(p, None, goal, true);
    Stake {
        elements: done.stake,
        hot: done.hot,
    }
}

fn run(p: &mut Program, profile: Option<&Profile>, goal: Goal, probe: bool) -> Hoisted {
    let temps = free_globals(p, MAX_TEMPS);
    let mut pass = Pass {
        wants_profile: false,
        blind: Vec::new(),
        blind_seen: FxHashSet::default(),
        rule: 0,
        probe,
        stake: 0,
        hot: false,
        loops: 0,
        nest: 0,
        top_unseen: false,
        rate: if profile.is_some() { goal.rate() } else { 0.0 },
        seconds: profile.map_or(1.0, |pr| pr.seconds.max(1e-9)),
        temps,
        live: Vec::new(),
        taken: Vec::new(),
        hoisted: 0,
        facts: Facts::default(),
        tally: Tally::default(),
    };
    if pass.temps.is_empty() {
        return Hoisted::default();
    }
    pass.live = vec![0; pass.temps.len()];
    pass.taken = vec![false; pass.temps.len()];
    let mut rules = std::mem::take(&mut p.rules);
    for (i, r) in rules.iter_mut().enumerate() {
        // A rule that jumps by counting actions keeps its layout.
        if r.disabled || overrust_workshop::Special::get().counted_jumps(&r.actions) {
            continue;
        }
        let high = profile
            .and_then(|pr| pr.counts.get(i))
            .map_or(&[][..], |c| &c[..]);
        let low = profile
            .and_then(|pr| pr.low.get(i))
            .map_or(&[][..], |c| &c[..]);
        let high = runs_block(&r.actions, high, &mut 0);
        let low = runs_block(&r.actions, low, &mut 0);
        let mut runs = with_entries(low, &high);
        pass.rule = i;
        pass.block(p, &mut r.actions, &mut runs);
    }
    p.rules = rules;
    for (&t, _) in pass
        .temps
        .iter()
        .zip(&pass.taken)
        .filter(|(_, used)| **used)
    {
        let i = usize::from(t);
        if p.global_names.len() <= i {
            p.global_names.resize(i + 1, None);
        }
        // A user variable may already be called `_hoistN`: two variables
        // of one name would be one variable to the game.
        let mut name = format!("_hoist{t}");
        let mut k = 2;
        while p.global_names.iter().flatten().any(|n| *n == name) {
            name = format!("_hoist{t}_{k}");
            k += 1;
        }
        p.global_names[i] = Some(name);
    }
    Hoisted {
        moved: pass.hoisted,
        wants_profile: pass.wants_profile,
        blind: pass.blind,
        stake: pass.stake,
        hot: pass.hot,
    }
}

/// The values that draw a random number.
pub(crate) fn random_values() -> &'static [ValueId] {
    &ids().random
}

/// Whether an expression reads a local value (`Local Player`), which the
/// game accepts only in a visual or HUD action: it must stay in the action
/// that reads it, never be assigned to a variable.
pub(crate) fn reads_local(p: &Program, e: ExprId) -> bool {
    Facts::default().shape(p, e).local
}

/// Whether an expression reads the world (a position, a player, ...): not
/// a variable, a constant or arithmetic on them.
pub(crate) fn reads_world(p: &Program, e: ExprId) -> bool {
    Facts::default().shape(p, e).world
}

/// The variables the actions of a rule write, and whether one of them may
/// change what the world reads.
pub(crate) fn rule_effects(p: &Program, r: &Rule) -> (FxHashSet<(VarScope, u16)>, bool) {
    let mut fx = Effects::default();
    r.actions.iter().for_each(|s| effects(p, s, &mut fx));
    (fx.writes, fx.world)
}

/// Whether evaluating an expression draws random values.
pub(crate) fn is_random(p: &Program, e: ExprId) -> bool {
    Facts::default().shape(p, e).random
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(barrier: bool, world: bool, writes: &[u16]) -> Scan {
        Scan {
            fx: Effects {
                writes: writes.iter().map(|&v| (VarScope::Global, v)).collect(),
                barrier,
                world,
                exits: false,
            },
            occ: Vec::new(),
        }
    }

    /// A range's effects, read from the index, are those of merging its
    /// statements' effects.
    #[test]
    fn spans_answer_like_merging_the_range() {
        let scans = [
            scan(false, false, &[1]),
            scan(false, true, &[]),
            scan(false, false, &[2, 1]),
            scan(true, false, &[]),
            scan(false, false, &[3]),
        ];
        let sp = Spans::new(&scans);
        for first in 0..scans.len() {
            for last in first..scans.len() {
                let r = &scans[first..=last];
                let barrier = sp.barriers[last + 1] > sp.barriers[first];
                let world = sp.world[last + 1] > sp.world[first];
                assert_eq!(barrier, r.iter().any(|s| s.fx.barrier));
                assert_eq!(world, r.iter().any(|s| s.fx.world));
                for v in 0..5 {
                    let v = (VarScope::Global, v);
                    let merged = r.iter().any(|s| s.fx.writes.contains(&v));
                    assert_eq!(sp.writes(v, first, last), merged, "{v:?} {first}..={last}");
                }
            }
        }
    }

    /// A node without the target is kept, not rebuilt; one with it is
    /// rebuilt with the replacement.
    #[test]
    fn replace_keeps_nodes_without_the_target() {
        let mut p = Program::default();
        let add = catalog().value_by_wname("Add").expect("Add");
        let a = p.add(Expr::Global(VarIdx(1)));
        let b = p.add(Expr::Global(VarIdx(2)));
        let t = p.add(Expr::Value(add, Box::new([a, b])));
        let other = p.add(Expr::Value(add, Box::new([b, b])));
        let both = p.add(Expr::Value(add, Box::new([t, other])));
        let with = p.add(Expr::Global(VarIdx(9)));
        let mut rp = Replace::new(t, with);
        let n = p.exprs.len();
        assert_eq!(replace(&mut p, other, &mut rp), other);
        assert_eq!(p.exprs.len(), n);
        let r = replace(&mut p, both, &mut rp);
        assert_eq!(p.expr(r), &Expr::Value(add, Box::new([with, other])));
    }

    /// Deterministic noise.
    fn next(seed: &mut u64) -> usize {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (*seed >> 33) as usize
    }

    /// Expressions over a few variables that share their parts, those of
    /// `If-Then-Else` and of filters included.
    fn shared(seed: u64) -> (Program, ExprId) {
        let mut p = Program::default();
        let id = |n: &str| catalog().value_by_wname(n).expect("a value");
        let (add, choice, filter) = (id("Add"), id("If-Then-Else"), id("Filtered Array"));
        let mut s = seed;
        let mut es: Vec<ExprId> = (0..3).map(|i| p.add(Expr::Global(VarIdx(i)))).collect();
        for _ in 0..12 {
            let mut pick = || es[es.len() - 1 - next(&mut s) % es.len().min(4)];
            let (x, y, z) = (pick(), pick(), pick());
            let e = match next(&mut s) % 4 {
                0 => Expr::Value(choice, Box::new([x, y, z])),
                1 => Expr::Value(filter, Box::new([x, y])),
                2 => Expr::Player(x, VarIdx(1)),
                _ => Expr::Value(add, Box::new([x, y])),
            };
            es.push(p.add(e));
        }
        (p, es[es.len() - 1])
    }

    /// The occurrences counted over the graph are those a walk of the
    /// written expression meets.
    #[test]
    fn a_tally_counts_what_a_walk_of_the_text_meets() {
        type Met = FxHashMap<(ExprId, bool), u64>;
        fn walk(p: &Program, e: ExprId, branch: bool, met: &mut Met) {
            *met.entry((e, branch)).or_default() += 1;
            operands(p, e, &mut |x, b| walk(p, x, branch || b, met));
        }
        let mut tally = Tally::default();
        for seed in 0..200 {
            let (p, e) = shared(seed);
            let (mut met, mut counted) = (Met::default(), Met::default());
            walk(&p, e, false, &mut met);
            tally.each(&p, e, &mut |x, b, n| {
                assert!(counted.insert((x, b), n).is_none(), "each node once");
            });
            assert_eq!(met, counted, "seed {seed}");
        }
    }

    /// What two places share they still share once a part is replaced, and
    /// the program grows by one node a level.
    #[test]
    fn replace_keeps_what_is_shared() {
        let mut p = Program::default();
        let add = catalog().value_by_wname("Add").expect("Add");
        let leaf = p.add(Expr::Global(VarIdx(1)));
        let with = p.add(Expr::Global(VarIdx(9)));
        let top = (0..60).fold(leaf, |e, _| p.add(Expr::Value(add, Box::new([e, e]))));
        let n = p.exprs.len();
        let new = replace(&mut p, top, &mut Replace::new(leaf, with));
        assert_eq!(p.exprs.len(), n + 60);
        let Expr::Value(_, a) = p.expr(new) else {
            panic!("an Add")
        };
        assert_eq!(a[0], a[1]);
    }
}
