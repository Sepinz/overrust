//! Work between waits (W0602): the most a rule can do in one tick.
//!
//! Computed on the structured statements: each block gives, over its
//! paths, the most work from its start to its first wait (`to_y`), from
//! its last wait to its end (`from_y`), between two waits inside it
//! (`inner`), and through it without waiting (`thru`). `NEG` means no such
//! path, `f64::INFINITY` a path whose length the analysis cannot bound.
//!
//! `Skip`, `Skip If` and a second `Else` in an `If` jump forward by
//! position, out of blocks and into them, and `Loop` and `Loop If` jump
//! back to the start of the list. Where they go is read from the rule's
//! graph ([`super::flow`]): the walk goes down the statements in the order
//! of the flattened list, and a jump leaves the work done so far at its
//! landing, to be joined with what reaches that place otherwise. What is
//! left at position 0 runs on from the start of the list
//! ([`Seg::restarted`]).
//! Units: an action is 1, a value 0.25, as `overrust cost` ranks work.

use super::facts::Var;
use super::{Body, Confidence, Ctx, Finding, loops};
use crate::ir::{EventHeader, Expr, ExprId, Src, Stmt, VarScope};
use crate::sim::exec::Ins;
use overrust_catalog::{ActionId, ValueId, catalog};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const NEG: f64 = f64::NEG_INFINITY;
const VALUE: f64 = 0.25;

/// The work of two parts of one path: none (`NEG`) if either has none,
/// also beside an unbounded one.
fn add(first: f64, second: f64) -> f64 {
    if first == NEG || second == NEG {
        NEG
    } else {
        first + second
    }
}

/// The heaviest stretch of a rule between two waits.
#[derive(Clone, Debug)]
pub struct Stretch {
    pub rule: usize,
    /// Work units; `f64::INFINITY` when a loop's length is not known.
    pub work: f64,
    /// The statement that does most of it.
    pub at: Src,
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    thru: f64,
    to_y: f64,
    from_y: f64,
    inner: f64,
}

impl Seg {
    /// No path gets here.
    const NONE: Seg = Seg {
        thru: NEG,
        to_y: NEG,
        from_y: NEG,
        inner: NEG,
    };

    /// Whether some path gets to the end of this.
    fn reached(self) -> bool {
        self.thru > NEG || self.from_y > NEG
    }

    fn plain(c: f64) -> Seg {
        Seg {
            thru: c,
            to_y: NEG,
            from_y: NEG,
            inner: NEG,
        }
    }

    fn wait(c: f64) -> Seg {
        Seg {
            thru: NEG,
            to_y: c,
            from_y: 0.0,
            inner: NEG,
        }
    }

    fn then(self, b: Seg) -> Seg {
        // Nothing runs after it; the stretches before its waits stand.
        if !self.reached() {
            return self;
        }
        Seg {
            thru: add(self.thru, b.thru),
            to_y: self.to_y.max(add(self.thru, b.to_y)),
            from_y: b.from_y.max(add(self.from_y, b.thru)),
            inner: self.inner.max(b.inner).max(add(self.from_y, b.to_y)),
        }
    }

    /// A whole list: `self` the paths to its end, `back` those that take a
    /// `Loop`, which run on from the start to the first wait or the end.
    fn restarted(self, back: Seg) -> Seg {
        let to_y = self.to_y.max(back.to_y);
        Seg {
            thru: self.thru,
            to_y,
            from_y: self.from_y.max(add(back.from_y, self.thru)),
            inner: self
                .inner
                .max(back.inner)
                .max(back.thru)
                .max(back.from_y)
                .max(add(back.from_y, to_y)),
        }
    }

    fn or(self, b: Seg) -> Seg {
        Seg {
            thru: self.thru.max(b.thru),
            to_y: self.to_y.max(b.to_y),
            from_y: self.from_y.max(b.from_y),
            inner: self.inner.max(b.inner),
        }
    }

    /// The body run `n` times (`None`: an unknown number, possibly 0).
    fn times(self, n: Option<f64>) -> Seg {
        let s = self;
        match n {
            Some(n) if n <= 0.0 => Seg::plain(0.0),
            Some(n) => Seg {
                thru: if s.thru == NEG { NEG } else { n * s.thru },
                to_y: s.to_y.max((n - 1.0) * s.thru.max(0.0) + s.to_y),
                from_y: s.from_y.max(s.from_y + (n - 1.0) * s.thru.max(0.0)),
                inner: if n >= 2.0 {
                    s.inner.max(s.from_y + (n - 2.0) * s.thru.max(0.0) + s.to_y)
                } else {
                    s.inner
                },
            },
            None => {
                let rep = if s.thru > NEG { f64::INFINITY } else { 0.0 };
                Seg {
                    thru: if s.thru > NEG { f64::INFINITY } else { 0.0 },
                    to_y: add(s.to_y, rep),
                    from_y: add(s.from_y, rep),
                    inner: s.inner.max(add(add(s.from_y, s.to_y), rep)),
                }
            }
        }
    }

    /// The body run any number of times up to `n` (`None`: any number).
    fn up_to(self, n: Option<f64>) -> Seg {
        match n {
            Some(n) if n > 0.0 => self.times(Some(n)).or(Seg::plain(0.0)),
            Some(_) => Seg::plain(0.0),
            None => self.times(None),
        }
    }

    fn most(self) -> f64 {
        self.thru
            .max(self.to_y)
            .max(self.from_y)
            .max(self.inner)
            .max(0.0)
    }
}

/// Work on its way to where a skip lands, by position in the flattened list.
type Landings = BTreeMap<usize, Seg>;

fn land(l: &mut Landings, at: usize, s: Seg) {
    if s.reached() {
        l.entry(at).and_modify(|x| *x = x.or(s)).or_insert(s);
    }
}

/// `s` joined with the skips that land at `at`.
fn arrive(l: &mut Landings, at: usize, s: Seg) -> Seg {
    l.remove(&at).map_or(s, |x| s.or(x))
}

/// One turn of a loop, measured from its start.
struct Turn {
    once: Seg,
    /// Skips out of the loop.
    out: Landings,
}

/// The action list being walked.
struct List<'c, 'p> {
    body: &'c Body<'p>,
    /// The rule's conditions hold at every action.
    held: bool,
    /// The loops measured so far, by the position their body starts at.
    turns: HashMap<usize, Rc<Turn>>,
}

/// A loop as [`W::looped`] runs it.
struct Loop<'s> {
    body: &'s [Stmt],
    /// The work of each turn's test, before its body.
    test: f64,
    /// Turns when entered at its head.
    turns: Option<f64>,
    /// Turns that may still follow the one a skip lands in.
    more: Option<f64>,
    /// The work of the test that ends it.
    tail: f64,
}

struct W<'a, 'p> {
    cx: &'a Ctx<'p>,
    /// Memoised subroutine bodies (`None` while being computed).
    subs: Vec<Option<Option<Seg>>>,
    /// Variables that only ever hold an array of players (every write sets
    /// one) in the rule being measured: a loop over one runs at most once
    /// per player.
    players: HashMap<Var, bool>,
    /// The same over every rule, for subroutines (measured once for all
    /// their callers).
    every: HashMap<Var, bool>,
    sets: PlayerSets,
    /// `Else`: as a bare action, a second one in an `If`, it goes to the `End`.
    els: ActionId,
    /// Whether jumps go where they land; if not they are ordinary actions.
    follow: bool,
}

/// The values that give an array of players, and the ones that keep their
/// first argument's elements (a subset, reordered).
struct PlayerSets {
    sets: [ValueId; 6],
    subsets: [ValueId; 2],
    count_of: ValueId,
}

impl PlayerSets {
    fn new() -> PlayerSets {
        let c = catalog();
        PlayerSets {
            sets: [
                "all_players",
                "all_living_players",
                "all_dead_players",
                "players_on_hero",
                "players_within_radius",
                "players_in_view_angle",
            ]
            .map(|v| c.must_value(v)),
            subsets: ["filtered_array", "sorted_array"].map(|v| c.must_value(v)),
            count_of: c.must_value("count_of"),
        }
    }
}

/// Whether `e` is an array of players (at most one per player).
fn players_array(cx: &Ctx<'_>, sets: &PlayerSets, vars: &HashMap<Var, bool>, e: ExprId) -> bool {
    match cx.p.expr(e) {
        Expr::Value(v, _) if sets.sets.contains(v) => true,
        Expr::Value(v, args) if sets.subsets.contains(v) => args
            .first()
            .is_some_and(|&a| players_array(cx, sets, vars, a)),
        Expr::Global(v) => vars.get(&(VarScope::Global, v.0)) == Some(&true),
        Expr::Player(_, v) => vars.get(&(VarScope::Player, v.0)) == Some(&true),
        _ => false,
    }
}

/// The variables every write of which, in the bodies of `rules`, sets
/// an array of players. A stretch of work runs without a wait, so no
/// other rule runs in it: a rule's own writes and its subroutines' count.
fn player_vars(
    cx: &Ctx<'_>,
    sets: &PlayerSets,
    rules: impl Iterator<Item = usize>,
) -> HashMap<Var, bool> {
    let none = HashMap::new();
    let mut out: HashMap<Var, bool> = HashMap::new();
    for r in rules {
        let Some(b) = &cx.bodies[r] else { continue };
        for ins in &b.ins {
            let (mut reads, mut writes) = (Vec::new(), Vec::new());
            cx.node_vars(ins, &mut reads, &mut writes);
            let ok = match *ins {
                Ins::Act { id, args } if id == cx.a.set_gv || id == cx.a.set_pv => args
                    .last()
                    .is_some_and(|&v| players_array(cx, sets, &none, v)),
                _ => false,
            };
            for w in writes {
                *out.entry(w).or_insert(true) &= ok;
            }
        }
    }
    out
}

impl W<'_, '_> {
    fn values(&self, args: &[ExprId]) -> f64 {
        args.iter()
            .map(|&a| f64::from(self.cx.f.values(a)))
            .sum::<f64>()
            * VALUE
    }

    /// The action list of rule `r`, from its start to wherever it ends, and
    /// the walk's state for it.
    fn list<'c, 'p2>(&mut self, r: usize, body: &'c Body<'p2>) -> (Seg, List<'c, 'p2>) {
        let cx = self.cx;
        let mut l = List {
            body,
            held: loops::conditions_hold(cx, r, body),
            turns: HashMap::new(),
        };
        let (mut pc, mut to) = (0, Landings::new());
        let actions = &cx.p.rules[r].actions;
        let end = self.block(&mut l, actions, &mut pc, Seg::plain(0.0), &mut to);
        let mut seg = arrive(&mut to, pc, end);
        let back = to.remove(&0).unwrap_or(Seg::NONE);
        seg = seg.restarted(back);
        if !self.follow {
            // With `Loop` an ordinary action, the end runs into the start.
            if body.ins.iter().any(|i| cx.a.restarts(i)) {
                seg.inner = seg.inner.max(add(seg.from_y, seg.to_y));
            }
        } else {
            match loops::restarts(cx, r, body, l.held) {
                loops::Restarts::Never => {}
                loops::Restarts::ByTurns => {
                    let again = self.turns_in(body) * back.thru.max(0.0);
                    seg.inner = seg.most() + again;
                }
                loops::Restarts::WithoutEnd => seg.inner = f64::INFINITY,
            }
        }
        (seg, l)
    }

    /// The most turns the `For` loops of a list can take between them,
    /// each inside the others.
    fn turns_in(&self, body: &Body<'_>) -> f64 {
        body.ins
            .iter()
            .filter_map(|i| match *i {
                Ins::For {
                    start, stop, step, ..
                } => Some(self.turns_of(start, stop, step).unwrap_or(f64::INFINITY)),
                _ => None,
            })
            .map(|n| n.max(1.0))
            .product()
    }

    /// The trip count of a `For`, where it has a bound.
    fn turns_of(&self, start: ExprId, stop: ExprId, step: ExprId) -> Option<f64> {
        let players = f64::from(self.cx.o.players);
        trips(self.cx, start, stop, step)
            .or_else(|| self.over_players(start, stop, step).then_some(players))
    }

    /// The work of rule `r` with no jump taken. Subroutines are measured
    /// again: what is memoised followed them.
    fn straight(&mut self, r: usize, body: &Body<'_>) -> f64 {
        let none = vec![None; self.subs.len()];
        let kept = std::mem::replace(&mut self.subs, none);
        self.follow = false;
        let work = self.list(r, body).0.most();
        self.follow = true;
        self.subs = kept;
        work
    }

    /// Whether this action may go elsewhere than to the next one, and the
    /// walk follows it there.
    fn jumps(&self, id: ActionId) -> bool {
        let a = self.cx.a;
        let all = [
            a.skip,
            a.skip_if,
            self.els,
            a.r#loop,
            a.loop_if,
            a.loop_if_false,
            a.loop_if_true,
        ];
        self.follow && all.contains(&id)
    }

    /// Sends the work `s`, done up to and with the jump before `next`, to
    /// where the jump goes; returns the work that goes on at `next`.
    fn jump(&self, l: &List<'_, '_>, next: usize, s: Seg, to: &mut Landings) -> Seg {
        if !s.reached() {
            return s;
        }
        let from = next - 1;
        let mut on = Seg::NONE;
        for &t in l.body.g.succ.get(from).into_iter().flatten() {
            let t = t as usize;
            if l.held && loops::condition_edge_never_taken(self.cx, l.body, from, t) {
                continue;
            }
            if t == next {
                on = s;
            } else {
                land(to, t, s);
            }
        }
        on
    }

    /// Walks `b`, which starts at position `pc`, after the work `s`; `pc`
    /// becomes the position after it.
    fn block(
        &mut self,
        l: &mut List<'_, '_>,
        b: &[Stmt],
        pc: &mut usize,
        s: Seg,
        to: &mut Landings,
    ) -> Seg {
        b.iter().fold(s, |s, x| self.stmt(l, x, pc, s, to))
    }

    fn stmt(
        &mut self,
        l: &mut List<'_, '_>,
        x: &Stmt,
        pc: &mut usize,
        s: Seg,
        to: &mut Landings,
    ) -> Seg {
        let s = arrive(to, *pc, s);
        match x {
            Stmt::Action { disabled: true, .. } => {
                *pc += 1;
                s
            }
            Stmt::Action { id, args, .. } => {
                *pc += 1;
                let s = s.then(self.action(*id, args));
                if self.jumps(*id) {
                    self.jump(l, *pc, s, to)
                } else {
                    s
                }
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                let mut head = 1.0 + self.values(&[*cond]);
                *pc += 1;
                let mut out = self.block(l, then, pc, s.then(Seg::plain(head)), to);
                // A skip to an `Else If` or `Else` goes on after the `End`.
                for (c, body) in elifs {
                    head += 1.0 + self.values(&[*c]);
                    out = arrive(to, *pc, out);
                    *pc += 1;
                    out = out.or(self.block(l, body, pc, s.then(Seg::plain(head)), to));
                }
                let last = match els {
                    Some(body) => {
                        out = arrive(to, *pc, out);
                        *pc += 1;
                        self.block(l, body, pc, s.then(Seg::plain(head + 1.0)), to)
                    }
                    None => s.then(Seg::plain(head)),
                };
                out = arrive(to, *pc, out.or(last));
                *pc += 1;
                out.then(Seg::plain(1.0))
            }
            Stmt::While { cond, body, .. } => {
                let test = 1.0 + self.values(&[*cond]);
                let lp = Loop {
                    body,
                    test,
                    turns: None,
                    more: None,
                    tail: test,
                };
                self.looped(l, &lp, pc, s, to)
            }
            Stmt::For {
                start,
                stop,
                step,
                body,
                ..
            } => {
                let turns = self.turns_of(*start, *stop, *step);
                let lp = Loop {
                    body,
                    test: 0.0,
                    turns,
                    more: turns.map(|n| self.more(*start, *stop, *step, n)),
                    tail: 0.0,
                };
                let head = 1.0 + self.values(&[*start, *stop, *step]);
                self.looped(l, &lp, pc, s.then(Seg::plain(head)), to)
            }
        }
    }

    /// What an action does by itself, wherever it goes next.
    fn action(&mut self, id: ActionId, args: &[ExprId]) -> Seg {
        let a = self.cx.a;
        let c = 1.0 + self.values(args);
        if id == a.wait {
            Seg::wait(c)
        } else if id == a.wait_until {
            Seg::plain(c).or(Seg::wait(c))
        } else if id == a.call {
            match self.cx.sub_of(args).and_then(|r| self.sub(r)) {
                Some(body) => Seg::plain(c).then(body),
                None => Seg::plain(c),
            }
        } else {
            Seg::plain(c)
        }
    }

    /// A loop whose head is at `pc`, after the work `s`.
    fn looped(
        &mut self,
        l: &mut List<'_, '_>,
        lp: &Loop<'_>,
        pc: &mut usize,
        s: Seg,
        to: &mut Landings,
    ) -> Seg {
        let first = *pc + 1;
        let end = first + lp.body.iter().map(length).sum::<usize>();
        *pc = end + 1;
        let turn = self.turn(l, lp, first, end);
        let less = |n: Option<f64>| n.map(|n| n - 1.0);
        let tail = Seg::plain(lp.tail);
        let mut after = s.then(turn.once.times(lp.turns)).then(tail);
        if lp.turns.is_none_or(|n| n > 0.0) {
            // Skipped out of on some turn, after any number of others.
            let before = s.then(turn.once.up_to(less(lp.turns)));
            for (&t, &out) in &turn.out {
                land(to, t, before.then(out));
            }
        }
        // Skipped into: the rest of that turn, then the turns still to come.
        let mut inside = to.split_off(&first);
        to.append(&mut inside.split_off(&(end + 1)));
        if inside.is_empty() {
            return after;
        }
        let mut at = first;
        let rest = self.block(l, lp.body, &mut at, Seg::NONE, &mut inside);
        let rest = arrive(&mut inside, end, rest).then(Seg::plain(1.0));
        for (t, out) in inside {
            land(to, t, out);
        }
        after = after.or(rest.then(turn.once.up_to(lp.more)).then(tail));
        if lp.more.is_none_or(|n| n > 0.0) {
            let before = rest.then(turn.once.up_to(less(lp.more)));
            for (&t, &out) in &turn.out {
                land(to, t, before.then(out));
            }
        }
        after
    }

    /// One turn of the loop whose body is at `first..end`, measured once.
    fn turn(&mut self, l: &mut List<'_, '_>, lp: &Loop<'_>, first: usize, end: usize) -> Rc<Turn> {
        if let Some(t) = l.turns.get(&first) {
            return Rc::clone(t);
        }
        let (mut pc, mut out) = (first, Landings::new());
        let once = self.block(l, lp.body, &mut pc, Seg::plain(lp.test), &mut out);
        let once = arrive(&mut out, end, once).then(Seg::plain(1.0));
        let t = Rc::new(Turn { once, out });
        l.turns.insert(first, Rc::clone(&t));
        t
    }

    /// Turns that may follow the one a skip lands in, of a `For` of `turns`:
    /// its variable was not set to the start, so it holds a value of an
    /// earlier run of the loop or the 0 of a variable never set.
    fn more(&self, start: ExprId, stop: ExprId, step: ExprId, turns: f64) -> f64 {
        let num = |e: ExprId| super::facts::number(self.cx.p, e);
        let from_unset = match (num(start), num(stop), num(step)) {
            (Some(_), Some(b), Some(k)) if k != 0.0 => (b / k).ceil(),
            _ => 0.0,
        };
        (turns.max(from_unset) - 1.0).max(0.0)
    }

    /// The top-level statement that does the most by itself. A `Skip If` and
    /// what it skips are one statement, as the `If` they stand for.
    fn heaviest(&mut self, l: &mut List<'_, '_>, b: &[Stmt]) -> Src {
        let mut best = (f64::NEG_INFINITY, Src::NONE);
        let (mut i, mut pc) = (0, 0);
        while let Some(x) = b.get(i) {
            let n = self.skipped(x, &b[i + 1..]);
            let part = &b[i..=i + n];
            let mut to = Landings::new();
            let end = self.block(l, part, &mut pc, Seg::plain(0.0), &mut to);
            let work = to.values().fold(end, |a, &s| a.or(s)).most();
            if work >= best.0 {
                best = (work, x.src());
            }
            i += n + 1;
        }
        best.1
    }

    /// How many whole statements of `rest` a `Skip If` before them skips (0:
    /// not one, or it lands inside a statement or past the end, where it
    /// stands for an `Abort If`).
    fn skipped(&self, x: &Stmt, rest: &[Stmt]) -> usize {
        let count = match x {
            Stmt::Action {
                id,
                args,
                disabled: false,
                ..
            } if *id == self.cx.a.skip_if => args
                .get(1)
                .and_then(|&e| super::facts::number(self.cx.p, e)),
            _ => None,
        };
        let Some(count) = count else { return 0 };
        let (count, mut at) = (count.max(0.0) as usize, 0);
        for (i, s) in rest.iter().enumerate() {
            if at >= count {
                return if at == count { i } else { 0 };
            }
            at += length(s);
        }
        if at == count { rest.len() } else { 0 }
    }

    /// `For` from 0 to the count of an array of players, by 1.
    fn over_players(&self, start: ExprId, stop: ExprId, step: ExprId) -> bool {
        let p = self.cx.p;
        matches!(p.expr(start), Expr::Num(n) if *n == 0.0)
            && matches!(p.expr(step), Expr::Num(n) if *n == 1.0)
            && matches!(p.expr(stop), Expr::Value(v, a) if *v == self.sets.count_of
                && a.first().is_some_and(|&a| players_array(self.cx, &self.sets, &self.players, a)))
    }

    fn sub(&mut self, r: usize) -> Option<Seg> {
        match self.subs[r] {
            Some(memo) => memo,
            None => {
                // Recursion: counted once.
                self.subs[r] = Some(None);
                let cx = self.cx;
                let body = cx.bodies[r].as_ref()?;
                let own = std::mem::replace(&mut self.players, self.every.clone());
                let (seg, _) = self.list(r, body);
                self.players = own;
                self.subs[r] = Some(Some(seg));
                Some(seg)
            }
        }
    }
}

/// How many actions a statement is in the flattened list, which is what a
/// skip counts (`sim::exec::flatten`).
fn length(s: &Stmt) -> usize {
    let all = |b: &[Stmt]| b.iter().map(length).sum::<usize>();
    match s {
        Stmt::Action { .. } => 1,
        Stmt::If {
            then, elifs, els, ..
        } => {
            2 + all(then)
                + elifs.iter().map(|(_, b)| 1 + all(b)).sum::<usize>()
                + els.as_ref().map_or(0, |b| 1 + all(b))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => 2 + all(body),
    }
}

/// The trip count of a `For` with constant start, stop and step; `None`
/// otherwise. (A body that writes the loop variable changes it: W0602 is
/// a heuristic, and such a loop is rare enough not to be modelled.)
fn trips(cx: &Ctx<'_>, start: ExprId, stop: ExprId, step: ExprId) -> Option<f64> {
    let num = |e: ExprId| match cx.p.expr(e) {
        Expr::Num(n) => Some(*n),
        _ => None,
    };
    let (a, b, s) = (num(start)?, num(stop)?, num(step)?);
    if s > 0.0 {
        Some(((b - a) / s).ceil().max(0.0))
    } else if s < 0.0 {
        Some(((a - b) / -s).ceil().max(0.0))
    } else {
        Some(0.0)
    }
}

/// Whether W0601 is reported in rule `r` or a subroutine it calls.
fn names_a_loop(cx: &Ctx<'_>, found: &[Finding], r: usize) -> bool {
    let (mut todo, mut seen) = (vec![r], vec![false; cx.p.rules.len()]);
    while let Some(x) = todo.pop() {
        if std::mem::replace(&mut seen[x], true) {
            continue;
        }
        if found.iter().any(|f| f.code == "W0601" && f.rule == x) {
            return true;
        }
        for ins in cx.bodies[x].iter().flat_map(|b| &b.ins) {
            if let Ins::Act { id, args } = *ins
                && id == cx.a.call
            {
                todo.extend(cx.sub_of(args));
            }
        }
    }
    false
}

pub(super) fn check(cx: &Ctx<'_>, out: &mut Vec<Finding>) -> Vec<Stretch> {
    let sets = PlayerSets::new();
    let is_sub = |r: usize| matches!(cx.p.rules[r].event, EventHeader::Subroutine(_));
    let every = player_vars(cx, &sets, 0..cx.p.rules.len());
    let in_subs = player_vars(cx, &sets, (0..cx.p.rules.len()).filter(|&r| is_sub(r)));
    let mut w = W {
        cx,
        subs: vec![None; cx.p.rules.len()],
        players: HashMap::new(),
        every,
        sets,
        els: crate::Special::get().r#else,
        follow: true,
    };
    let mut stretches = Vec::new();
    for (r, rule) in cx.p.rules.iter().enumerate() {
        if rule.disabled || matches!(rule.event, EventHeader::Subroutine(_)) {
            continue;
        }
        let mut own = player_vars(cx, &w.sets, std::iter::once(r));
        for (&v, &ok) in &in_subs {
            *own.entry(v).or_insert(true) &= ok;
        }
        w.players = own;
        let Some(body) = &cx.bodies[r] else { continue };
        let (seg, mut list) = w.list(r, body);
        let mut work = seg.most();
        let at = w.heaviest(&mut list, &rule.actions);
        // Following a jump can leave the work without a bound that no W0601
        // names (a `For` of unknown length whose wait a `Skip` goes past):
        // the paths that take no jump still do what they do.
        if work.is_infinite() && !names_a_loop(cx, out, r) {
            let straight = w.straight(r, body);
            if straight.is_finite() {
                work = straight;
            }
        }
        stretches.push(Stretch { rule: r, work, at });
        if work.is_finite() && work > cx.o.tick_budget {
            out.push(
                Finding::new(
                    "W0602",
                    Confidence::Heuristic,
                    r,
                    at,
                    format!(
                        "this rule can do about {:.0} units of work between two waits (budget {:.0})",
                        work, cx.o.tick_budget
                    ),
                )
                .note("an action is 1 unit and a value 0.25; loops count by their trip count")
                .note("the game's own limit is not measured yet (verify/load.ow will price it)")
                .help("spread the work over ticks: wait every few iterations of the heaviest loop"),
            );
        }
    }
    stretches.sort_by(|a, b| b.work.total_cmp(&a.work));
    stretches
}

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;
