//! Variables one run of a subroutine keeps across a wait and another run
//! of it overwrites meanwhile (W0109, asked by the compiler before it
//! gives its locals their slots).
//!
//! A subroutine's locals are variables of the subroutine, one set for the
//! game or one for each player. Two runs of it on one set mix their values
//! when the second starts while the first waits. The rule, and what it
//! rests on (`docs/fidelity.md` where an entry is named):
//!
//! * A variable is **held** when some path reads it after a wait and does
//!   not write it in between. Between two actions with no wait no other
//!   rule runs (`sched.no-interleaving`, measured), so nothing else needs
//!   care.
//! * So is one the game reads by itself during the wait: in the condition
//!   of `Wait Until`, or in an argument that an action before the wait has
//!   it go on evaluating (a chase, a text, an effect, `Start Facing`,
//!   a damage modification and the like, by their re-evaluation option).
//!   The compiler says which arguments those are, as for W0114.
//!   That a stop may come before the wait is not looked at, nor what is
//!   read again after the body has ended.
//! * One every write sets to the same constant is not held, nor is one of
//!   a player's set that always holds the event player.
//! * A **run** of the subroutine is a rule that calls it, directly or
//!   through others, or a `Start Rule` of it or of one that calls it.
//!   Disabled rules, and subroutines nothing runs, run nothing.
//! * A rule never overlaps itself for one player, or for the game if it is
//!   global: while it is busy with a wait it is not started again (check
//!   T13 of `events.ovr`, in game 2026-12-01). It has one run for every
//!   player its filter lets in, and those do overlap.
//! * `Start Rule` keeps one run of its subroutine for each event player:
//!   another start restarts it or does nothing. Taken from its description
//!   in the game, as the simulator has it; whether the game keeps one for
//!   each event player or one in all is not measured. Such a run is no
//!   instance of the rule that starts it, and nothing measured says that it
//!   ends when its player stops matching that rule's filter: it is taken to
//!   be any player's.
//! * Rules whose team, slot or hero filters no player passes at once never
//!   share a player's set: a run ends when its player stops matching
//!   (`sched.filter-ends-instance`, measured). A team move starts a rule
//!   for any team once more, and the run before it stops, so the two do not
//!   overlap (check E13, in game 2026-12-22: one host, one move that could
//!   be read, a hero picked again some time before it).
//!
//! Conditions say nothing: they are checked when a rule starts, and a rule
//! that has started goes on when they turn false.

use super::facts::{self, Acts, EVENT, ExprFacts, RANDOM, UNKNOWN, VARS, Var, WORLD};
use super::flow::Graph;
use super::mixed::{Mixed, Recursion, mixed};
use crate::ir::{EventHeader, Expr, ExprId, Program, Rule, VarScope};
use crate::sim::Value;
use crate::sim::exec::{Ins, flatten};
use overrust_catalog::{ActionId, EventId, catalog};
use overrust_syntax::FxHashMap;

/// Which arguments of an action the game goes on evaluating after it ran.
pub type Reevaluated<'a> = &'a dyn Fn(ActionId, &[ExprId]) -> Vec<bool>;

/// The players a rule runs for: its filters, as written in Workshop text.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Who {
    Global,
    Players { team: Box<str>, player: Box<str> },
}

impl Who {
    /// The players of a run that `Start Rule` made for one of these.
    fn started(&self) -> Who {
        match self {
            Who::Global => Who::Global,
            Who::Players { .. } => Who::Players {
                team: "All".into(),
                player: "All".into(),
            },
        }
    }

    /// More than one player may pass (a slot holds one player of a team).
    fn many(&self) -> bool {
        match self {
            Who::Global => false,
            Who::Players { team, player } => &**team == "All" || !player.starts_with("Slot"),
        }
    }

    /// One player may pass both.
    fn meets(&self, other: &Who) -> bool {
        let (
            Who::Players {
                team: t1,
                player: p1,
            },
            Who::Players {
                team: t2,
                player: p2,
            },
        ) = (self, other)
        else {
            return false;
        };
        let open = |x: &str, y: &str| x == y || x == "All" || y == "All";
        open(t1, t2) && (open(p1, p2) || p1.starts_with("Slot") != p2.starts_with("Slot"))
    }
}

/// What runs a subroutine: a rule, or a `Start Rule`.
#[derive(Clone, Debug)]
pub struct Run {
    /// The rule, or for a `Start Rule` the rule or subroutine it is in (the
    /// first of them): an index into the rules given.
    pub rule: usize,
    /// The subroutine a `Start Rule` starts.
    pub started: Option<usize>,
    /// The filters of the rules it comes from.
    from: Vec<Who>,
    /// It comes from a `left` rule: its player has no variables any more.
    left: bool,
}

impl Run {
    /// The players it may be running for: any, for one that `Start Rule`
    /// made for a player.
    fn who(&self) -> Vec<Who> {
        let started = self.started.is_some();
        (self.from.iter())
            .map(|w| if started { w.started() } else { w.clone() })
            .collect()
    }

    /// It overlaps itself: it runs for several players at once.
    pub(super) fn many(&self) -> bool {
        let who = self.who();
        who.len() > 1 || who.iter().any(Who::many)
    }

    /// Whether it is started for the player of one slot only, so that it
    /// overlaps itself only when the slot changes hands.
    pub fn one_slot(&self) -> bool {
        matches!(&self.from[..], [w @ Who::Players { .. }] if !w.many())
    }

    /// It has a player to keep variables on, whichever rule it comes from.
    pub(super) fn has_player(&self) -> bool {
        !self.left && !self.from.contains(&Who::Global)
    }

    /// It comes from global rules alone.
    pub(super) fn global_only(&self) -> bool {
        self.from.iter().all(|w| *w == Who::Global)
    }
}

/// A subroutine that holds variables another run of it overwrites.
#[derive(Clone, Debug)]
pub struct Shared {
    /// Its rule's index.
    pub rule: usize,
    /// The variables held.
    pub vars: Vec<(VarScope, u16)>,
    /// Those of them that an action has the game go on evaluating during a
    /// wait.
    pub reread: Vec<(VarScope, u16)>,
    /// Those of them that the body itself reads after a wait, or a `Wait
    /// Until` during it.
    pub read_after: Vec<(VarScope, u16)>,
    /// The runs that clash: one that overlaps itself, or two or more.
    pub runs: Vec<Run>,
    /// Every run has a player, so a set for each player (which `vars` are
    /// not yet) keeps different players apart.
    pub set_per_player_helps: bool,
    /// Every run comes from global rules: one of them can do it all.
    pub global_only: bool,
    /// Two of the runs may be of one player at once.
    pub same_player: bool,
}

/// What runs of subroutines share across a wait.
#[derive(Debug, Default)]
pub struct Overlaps {
    pub shared: Vec<Shared>,
    pub mixed: Vec<Mixed>,
    /// For `mixed`: recursions that clash, directly or through others.
    pub groups: Vec<Vec<usize>>,
    /// Every run there is, for `mixed`.
    pub runs: Vec<Run>,
}

/// The subroutines of `rules` (whose expressions are `p`'s) that hold
/// variables of their own which another run overwrites, and those of
/// `recursions` whose runs mix what they keep on a stack. `own` gives the
/// index of the rule a variable is a local or parameter of, `reevaluated`
/// the arguments of an action the game goes on evaluating.
pub fn overlaps(
    p: &Program,
    rules: &[Rule],
    own: &dyn Fn(VarScope, u16) -> Option<usize>,
    reevaluated: Reevaluated<'_>,
    recursions: &[Recursion],
) -> Overlaps {
    let mut bodies = Bodies::new(p, rules, reevaluated);
    let held = bodies.held(own);
    if held.is_empty() && recursions.is_empty() {
        return Overlaps::default();
    }
    bodies.flatten_rules(rules);
    let runs = bodies.runs(rules);
    let held = bodies.without_constants(held, &runs);
    let kinds = Kinds::of(&runs);
    let shared = (held.into_iter())
        .filter_map(|(rule, held)| {
            let (of, kind): (Vec<&Run>, Vec<usize>) = (runs.iter().zip(&kinds.kind))
                .filter(|((_, reach), _)| reach[rule])
                .map(|((r, _), &k)| (r, k))
                .unzip();
            clash(rule, held, &of, &kinds.meeting(&kind))
        })
        .collect();
    let (mixed, groups) = mixed(recursions, &runs, &kinds);
    Overlaps {
        shared,
        mixed,
        groups,
        runs: runs.into_iter().map(|(r, _)| r).collect(),
    }
}

/// The runs by the players they may be for: runs for the same players meet
/// the same others. Rules may number thousands, their filters no more than
/// teams times slots and heroes.
pub(super) struct Kinds {
    /// By run: its kind.
    pub(super) kind: Vec<usize>,
    /// By kind, and by kind: two runs of them may be of one player.
    pub(super) meets: Vec<Vec<bool>>,
}

impl Kinds {
    fn of(runs: &[(Run, Vec<bool>)]) -> Kinds {
        let mut number: FxHashMap<Vec<Who>, usize> = FxHashMap::default();
        let mut kinds: Vec<Vec<Who>> = Vec::new();
        let kind = (runs.iter())
            .map(|(r, _)| {
                let mut who = r.who();
                who.sort_unstable();
                who.dedup();
                *number.entry(who).or_insert_with_key(|who| {
                    kinds.push(who.clone());
                    kinds.len() - 1
                })
            })
            .collect();
        let meet = |x: &[Who], y: &[Who]| x.iter().any(|x| y.iter().any(|y| x.meets(y)));
        let meets = (kinds.iter())
            .map(|x| kinds.iter().map(|y| meet(x, y)).collect())
            .collect();
        Kinds { kind, meets }
    }

    /// Of runs of these kinds: which may be of one player at once with
    /// another of them.
    pub(super) fn meeting(&self, runs: &[usize]) -> Vec<bool> {
        let mut count = vec![0usize; self.meets.len()];
        runs.iter().for_each(|&k| count[k] += 1);
        let meets: Vec<bool> = (0..count.len())
            .map(|k| {
                count[k] > 0
                    && (0..count.len()).any(|o| self.meets[k][o] && count[o] > usize::from(o == k))
            })
            .collect();
        runs.iter().map(|&k| meets[k]).collect()
    }

    /// By kind: a run of it may be of one player with one of `runs`.
    pub(super) fn met_by(&self, runs: &[usize]) -> Vec<bool> {
        let mut has = vec![false; self.meets.len()];
        runs.iter().for_each(|&i| has[self.kind[i]] = true);
        (self.meets.iter())
            .map(|meets| meets.iter().zip(&has).any(|(m, h)| *m && *h))
            .collect()
    }
}

/// `meeting`: by run of `of`, whether another of them may be of its player
/// at once.
fn clash(rule: usize, held: Vec<Held>, of: &[&Run], meeting: &[bool]) -> Option<Shared> {
    let same_player = meeting.contains(&true);
    let global = held.first()?.var.0 == VarScope::Global;
    let runs: Vec<Run> = if !global {
        (0..of.len())
            .filter(|&i| meeting[i])
            .map(|i| of[i].clone())
            .collect()
    } else if of.len() > 1 || of.iter().any(|r| r.many()) {
        of.iter().map(|&r| r.clone()).collect()
    } else {
        Vec::new()
    };
    let only = |f: fn(&Held) -> bool| held.iter().filter(|h| f(h)).map(|h| h.var).collect();
    (!runs.is_empty()).then(|| Shared {
        rule,
        vars: only(|_| true),
        reread: only(|h| h.reread),
        read_after: only(|h| h.read_after),
        set_per_player_helps: global && runs.iter().all(Run::has_player),
        global_only: runs.iter().all(Run::global_only),
        runs,
        same_player,
    })
}

/// A variable held across a wait, and by what: at least one is set.
#[derive(Clone, Copy)]
struct Held {
    var: Var,
    read_after: bool,
    reread: bool,
}

struct Bodies<'p> {
    p: &'p Program,
    reevaluated: Reevaluated<'p>,
    acts: &'static Acts,
    /// By rule: its actions; empty where it is disabled or not needed yet.
    ins: Vec<Vec<Ins<'p>>>,
    /// Subroutine slot to rule index, of the enabled ones.
    sub_rule: Vec<Option<usize>>,
    subs: Vec<usize>,
}

impl<'p> Bodies<'p> {
    fn new(p: &'p Program, rules: &'p [Rule], reevaluated: Reevaluated<'p>) -> Bodies<'p> {
        let mut b = Bodies {
            p,
            reevaluated,
            acts: Acts::get(),
            ins: vec![Vec::new(); rules.len()],
            sub_rule: vec![None; 256],
            subs: Vec::new(),
        };
        for (i, r) in rules.iter().enumerate() {
            if let (EventHeader::Subroutine(s), false) = (&r.event, r.disabled) {
                b.sub_rule[usize::from(s.0)] = Some(i);
                b.subs.push(i);
                b.ins[i] = list(r);
            }
        }
        b
    }

    /// Adds the rules that are no subroutines.
    fn flatten_rules(&mut self, rules: &'p [Rule]) {
        for (i, r) in rules.iter().enumerate() {
            if !r.disabled && !matches!(r.event, EventHeader::Subroutine(_)) {
                self.ins[i] = list(r);
            }
        }
    }

    /// The subroutine that `ins` runs with action `by`.
    fn target(&self, ins: &Ins<'_>, by: ActionId) -> Option<usize> {
        let Ins::Act { id, args } = *ins else {
            return None;
        };
        match args.first().map(|&e| self.p.expr(e)) {
            Some(Expr::SubRef(s)) if id == by => {
                self.sub_rule.get(usize::from(s.0)).copied().flatten()
            }
            _ => None,
        }
    }

    /// Whether `ins` waits by itself.
    fn is_wait(&self, ins: &Ins<'_>) -> bool {
        matches!(*ins, Ins::Act { id, .. } if id == self.acts.wait || id == self.acts.wait_until)
    }

    /// By rule: the subroutine waits, or calls one that does.
    fn may_wait(&self) -> Vec<bool> {
        let mut waits = vec![false; self.ins.len()];
        for &r in &self.subs {
            waits[r] = self.ins[r].iter().any(|i| self.is_wait(i));
        }
        loop {
            let mut changed = false;
            for &r in &self.subs {
                let calls = |i: &Ins<'_>| self.target(i, self.acts.call).is_some_and(|t| waits[t]);
                if !waits[r] && self.ins[r].iter().any(calls) {
                    waits[r] = true;
                    changed = true;
                }
            }
            if !changed {
                return waits;
            }
        }
    }

    /// The subroutines that hold variables of their own, and those.
    fn held(&self, own: &dyn Fn(VarScope, u16) -> Option<usize>) -> Vec<(usize, Vec<Held>)> {
        let waits = self.may_wait();
        let mut out = Vec::new();
        for &r in self.subs.iter().filter(|&&r| waits[r]) {
            let vars = self.held_in(r, &waits, &|v| own(v.0, v.1) == Some(r));
            if !vars.is_empty() {
                out.push((r, vars));
            }
        }
        out
    }

    /// The variables of subroutine `r` (those `own` accepts) that are live
    /// after some wait that can be reached, or read by the game during one.
    fn held_in(&self, r: usize, waits: &[bool], own: &dyn Fn(Var) -> bool) -> Vec<Held> {
        let ins = &self.ins[r];
        let uses = self.uses(r, own);
        if uses.vars.is_empty() {
            return Vec::new();
        }
        let sp = crate::Special::get();
        let constant = |e: ExprId| match self.p.expr(e) {
            Expr::Num(x) => Some(Value::Num(*x)),
            Expr::Value(v, _) if *v == sp.r#true => Some(Value::Bool(true)),
            Expr::Value(v, _) if *v == sp.r#false => Some(Value::Bool(false)),
            _ => None,
        };
        let g = Graph::build(ins, self.p, &constant);
        let live = uses.live(&g);
        let reached = g.reach(0, &|_| false);
        let waits_at = |pc: usize| {
            let calls = self
                .target(&ins[pc], self.acts.call)
                .is_some_and(|t| waits[t]);
            calls || self.is_wait(&ins[pc])
        };
        let mut held: Vec<Held> = (uses.vars.iter())
            .map(|&var| Held {
                var,
                read_after: false,
                reread: false,
            })
            .collect();
        for pc in (0..ins.len()).filter(|&pc| reached[pc]) {
            if waits_at(pc) {
                for (b, h) in held.iter_mut().enumerate() {
                    h.read_after |= g.succ[pc].iter().any(|&t| bit(&live[t as usize], b));
                }
            }
            let again = self.read_again(&ins[pc]);
            if !held.iter().any(|h| again.contains(&h.var)) {
                continue;
            }
            let from = g.reach(pc, &|_| false);
            if (0..ins.len()).any(|to| from[to] && waits_at(to)) {
                let own_wait = self.is_wait(&ins[pc]);
                for h in held.iter_mut().filter(|h| again.contains(&h.var)) {
                    h.read_after |= own_wait;
                    h.reread |= !own_wait;
                }
            }
        }
        held.retain(|h| h.read_after || h.reread);
        held
    }

    /// The variables the game goes on reading once `i` has run. A text, an
    /// effect or an icon that a creation action of `sim/reeval.rs` makes
    /// keeps what `Evaluate Once` gave then (seen in game). That any other
    /// action does is not known: a chase, a `Start ..` action, `Set
    /// Objective Description`, `Create Projectile Effect`.
    fn read_again(&self, i: &Ins<'_>) -> Vec<Var> {
        let mut out = Vec::new();
        let Ins::Act { id, args } = *i else {
            return out;
        };
        let again = (self.reevaluated)(id, args);
        let once = (crate::sim::reeval::creation(id))
            .and_then(|_| catalog().value_by_ident("evaluate_once"));
        let mut todo: Vec<ExprId> = (args.iter().zip(again))
            .filter(|(_, again)| *again)
            .map(|(&e, _)| e)
            .collect();
        while let Some(e) = todo.pop() {
            match self.p.expr(e) {
                Expr::Value(v, _) if Some(*v) == once => {}
                Expr::Value(_, args) => todo.extend(args.iter().copied()),
                Expr::Global(v) => out.push((VarScope::Global, v.0)),
                Expr::Player(of, v) => {
                    out.push((VarScope::Player, v.0));
                    todo.push(*of);
                }
                _ => {}
            }
        }
        out
    }

    /// What each instruction of subroutine `r` reads and writes of the
    /// variables `own` accepts.
    fn uses(&self, r: usize, own: &dyn Fn(Var) -> bool) -> Uses {
        let ins = &self.ins[r];
        let mut number: FxHashMap<Var, usize> = FxHashMap::default();
        let mut vars: Vec<Var> = Vec::new();
        let mut reads: Vec<Vec<usize>> = Vec::with_capacity(ins.len());
        let mut found = Vec::new();
        for i in ins {
            found.clear();
            self.reads(ins, i, &mut found);
            let mut now = Vec::new();
            for &v in found.iter().filter(|&&v| own(v)) {
                now.push(*number.entry(v).or_insert_with(|| {
                    vars.push(v);
                    vars.len() - 1
                }));
            }
            reads.push(now);
        }
        let sets = (ins.iter())
            .map(|i| self.sets(i).and_then(|v| number.get(&v).copied()))
            .collect();
        let again = (ins.iter())
            .map(|i| (self.target(i, self.acts.call)).is_some_and(|t| self.reach(t)[r]))
            .collect();
        Uses {
            vars,
            reads,
            sets,
            again,
        }
    }

    /// The variables `i` reads. The `End` of a `For` reads what the loop
    /// goes on by.
    fn reads(&self, ins: &[Ins<'_>], i: &Ins<'_>, out: &mut Vec<Var>) {
        let all = |es: &[ExprId], out: &mut Vec<Var>| {
            es.iter().for_each(|&e| facts::reads(self.p, e, out));
        };
        match *i {
            Ins::If { cond, .. } | Ins::ElseIf { cond, .. } | Ins::While { cond, .. } => {
                all(&[cond], out)
            }
            Ins::For {
                start, stop, step, ..
            } => all(&[start, stop, step], out),
            Ins::Act { args, .. } => all(args, out),
            Ins::End { back: Some(h) } => {
                if let Ins::For { stop, step, .. } = ins[h] {
                    all(&[stop, step], out);
                    out.extend(for_var(&ins[h]));
                }
            }
            _ => {}
        }
    }

    /// The variable `i` writes whole, whatever it held before.
    fn sets(&self, i: &Ins<'_>) -> Option<Var> {
        match *i {
            Ins::Act { id, args } => self.set_to(id, args).map(|(v, _)| v),
            _ => for_var(i),
        }
    }

    /// `Set Global Variable` and `Set Player Variable`: what they set, and
    /// to what.
    fn set_to(&self, id: ActionId, args: &[ExprId]) -> Option<(Var, ExprId)> {
        let at = match id {
            x if x == self.acts.set_gv => 0,
            x if x == self.acts.set_pv => 1,
            _ => return None,
        };
        match self.p.expr(*args.get(at)?) {
            Expr::VarRef(s, v) => Some(((*s, v.0), *args.get(at + 1)?)),
            _ => None,
        }
    }

    /// `held` without the variables every write in what `runs` run sets to
    /// one value that is the same for every run on their set.
    fn without_constants(
        &self,
        held: Vec<(usize, Vec<Held>)>,
        runs: &[(Run, Vec<bool>)],
    ) -> Vec<(usize, Vec<Held>)> {
        // The one value written so far; `None` once there are two.
        let mut value: FxHashMap<Var, Option<ExprId>> = FxHashMap::default();
        let mut wrote = |v: Var, to: Option<ExprId>| {
            value
                .entry(v)
                .and_modify(|x| {
                    if *x != to {
                        *x = None;
                    }
                })
                .or_insert(to);
        };
        let mut found = Vec::new();
        let ran = (0..self.ins.len()).filter(|&r| runs.iter().any(|(_, reach)| reach[r]));
        for i in ran.flat_map(|r| &self.ins[r]) {
            match *i {
                Ins::Act { id, args } => {
                    if let Some((v, to)) = self.set_to(id, args) {
                        wrote(v, Some(to));
                        continue;
                    }
                    found.clear();
                    facts::writes(self.p, args, &mut found);
                    found.iter().for_each(|&v| wrote(v, None));
                }
                _ => for_var(i).into_iter().for_each(|v| wrote(v, None)),
            }
        }
        let f = ExprFacts::new(self.p);
        let same = |v: Var| {
            let to = value.get(&v).copied().flatten();
            to.is_some_and(|e| self.same_for_all(&f, e, v.0))
        };
        held.into_iter()
            .map(|(r, vars)| (r, vars.into_iter().filter(|h| !same(h.var)).collect()))
            .filter(|(_, vars): &(usize, Vec<Held>)| !vars.is_empty())
            .collect()
    }

    /// Whether `e` is one value for every run on a set of `scope`.
    fn same_for_all(&self, f: &ExprFacts, e: ExprId, scope: VarScope) -> bool {
        if f.flags(e) & (RANDOM | WORLD | VARS | UNKNOWN) != 0 {
            return false;
        }
        f.flags(e) & EVENT == 0 || (scope == VarScope::Player && self.only_event_player(f, e))
    }

    /// Whether `Event Player` is the only event value in `e`.
    fn only_event_player(&self, f: &ExprFacts, e: ExprId) -> bool {
        match self.p.expr(e) {
            _ if f.flags(e) & EVENT == 0 => true,
            Expr::Value(v, args) if args.is_empty() => *v == crate::Special::get().event_player,
            Expr::Value(_, args) => args.iter().all(|&x| self.only_event_player(f, x)),
            _ => false,
        }
    }

    /// Every run there is, with the rules it runs (itself and what it
    /// calls).
    fn runs(&self, rules: &[Rule]) -> Vec<(Run, Vec<bool>)> {
        let mut out: Vec<(Run, Vec<bool>)> = Vec::new();
        let left: Option<EventId> = catalog().event_by_ident("player_left_match");
        for (i, r) in rules.iter().enumerate() {
            let who = match &r.event {
                EventHeader::Global(_) => Who::Global,
                EventHeader::Player { team, player, .. } => Who::Players {
                    team: team.clone(),
                    player: player.clone(),
                },
                EventHeader::Subroutine(_) => continue,
            };
            let runs_some = |x: &Ins<'_>| {
                let by = [self.acts.call, self.acts.start_rule];
                by.iter().any(|&b| self.target(x, b).is_some())
            };
            if self.ins[i].iter().any(runs_some) {
                let run = Run {
                    rule: i,
                    started: None,
                    from: vec![who],
                    left: matches!(&r.event, EventHeader::Player { event, .. } if Some(*event) == left),
                };
                out.push((run, self.reach(i)));
            }
        }
        // What `Start Rule` starts, which may start more.
        loop {
            let mut changed = false;
            let mut k = 0;
            while k < out.len() {
                for (by, sub) in self.started_in(&out[k].1) {
                    let at = (out.iter()).position(|(r, _)| r.started == Some(sub));
                    let at = at.unwrap_or_else(|| {
                        let run = Run {
                            rule: by,
                            started: Some(sub),
                            from: Vec::new(),
                            left: false,
                        };
                        out.push((run, self.reach(sub)));
                        out.len() - 1
                    });
                    if out[k].0.left && !out[at].0.left {
                        out[at].0.left = true;
                        changed = true;
                    }
                    for w in out[k].0.from.clone() {
                        if !out[at].0.from.contains(&w) {
                            out[at].0.from.push(w);
                            changed = true;
                        }
                    }
                }
                k += 1;
            }
            if !changed {
                return out;
            }
        }
    }

    /// The `Start Rule`s in the rules `of`: where, and what they start.
    fn started_in(&self, of: &[bool]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for r in (0..of.len()).filter(|&r| of[r]) {
            let subs = (self.ins[r].iter()).filter_map(|i| self.target(i, self.acts.start_rule));
            out.extend(subs.map(|s| (r, s)));
        }
        out
    }

    /// `from` and every subroutine it calls, directly or not.
    fn reach(&self, from: usize) -> Vec<bool> {
        let mut seen = vec![false; self.ins.len()];
        seen[from] = true;
        let mut todo = vec![from];
        while let Some(r) = todo.pop() {
            for t in (self.ins[r].iter()).filter_map(|i| self.target(i, self.acts.call)) {
                if !std::mem::replace(&mut seen[t], true) {
                    todo.push(t);
                }
            }
        }
        seen
    }
}

/// The variables a body reads, numbered, and by instruction the numbers it
/// reads and the one it writes whole.
struct Uses {
    vars: Vec<Var>,
    reads: Vec<Vec<usize>>,
    sets: Vec<Option<usize>>,
    /// The instruction calls the body again, which reads what it was given.
    again: Vec<bool>,
}

impl Uses {
    /// By instruction: the variables live before it, a bit for each.
    fn live(&self, g: &Graph) -> Vec<Vec<u64>> {
        let words = self.vars.len().div_ceil(64);
        let mut live = vec![vec![0u64; words]; self.reads.len() + 1];
        loop {
            let mut changed = false;
            for pc in (0..self.reads.len()).rev() {
                let mut now = vec![0u64; words];
                for &t in &g.succ[pc] {
                    for (n, x) in now.iter_mut().zip(&live[t as usize]) {
                        *n |= x;
                    }
                }
                if self.again[pc] {
                    for (n, x) in now.iter_mut().zip(&live[0]) {
                        *n |= x;
                    }
                }
                if let Some(b) = self.sets[pc] {
                    now[b / 64] &= !(1 << (b % 64));
                }
                for &b in &self.reads[pc] {
                    now[b / 64] |= 1 << (b % 64);
                }
                if now != live[pc] {
                    live[pc] = now;
                    changed = true;
                }
            }
            if !changed {
                return live;
            }
        }
    }
}

fn bit(set: &[u64], b: usize) -> bool {
    set[b / 64] & (1 << (b % 64)) != 0
}

fn list(r: &Rule) -> Vec<Ins<'_>> {
    let sp = crate::Special::get();
    flatten(&r.actions, sp.r#break, sp.r#continue).0
}

/// The variable a `For` counts in.
fn for_var(i: &Ins<'_>) -> Option<Var> {
    match i {
        Ins::For { player, var, .. } => Some(match player {
            Some(_) => (VarScope::Player, var.0),
            None => (VarScope::Global, var.0),
        }),
        _ => None,
    }
}
