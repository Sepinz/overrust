//! Variables: values another rule changes during a wait (W0608), and
//! conditions no value of their variables can satisfy (W0609).

use super::facts::{self, EVENT, RANDOM, UNKNOWN, VARS, Var, WORLD};
use super::flow::Time;
use super::resources::Runs;
use super::{Confidence, Ctx, Finding};
use crate::graph::Memo;
use crate::ir::{EventHeader, Expr, ExprId, Src, VarScope};
use crate::sim::eval::{Op, ops};
use crate::sim::exec::Ins;
use crate::sim::{Evaluator, Value};

pub(super) fn check(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    races(cx, out);
    never_hold(cx, out);
}

// ---------------------------------------------------------------- W0608

/// Rules several instances of which can run at once: player events run
/// one instance per player, and so do the subroutines they call or start.
fn multi_instance(cx: &Ctx<'_>) -> Vec<bool> {
    let n = cx.p.rules.len();
    let mut multi: Vec<bool> =
        cx.p.rules
            .iter()
            .map(|r| matches!(r.event, EventHeader::Player { .. }))
            .collect();
    for _ in 0..n.min(256) {
        let mut changed = false;
        for r in 0..n {
            if !multi[r] {
                continue;
            }
            let Some(b) = &cx.bodies[r] else { continue };
            for ins in &b.ins {
                if let Ins::Act { id, args } = *ins
                    && (id == cx.a.call || id == cx.a.start_rule)
                    && let Some(t) = cx.sub_of(args)
                    && !multi[t]
                {
                    multi[t] = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    multi
}

/// Global variables as a bitset (indices under 128).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct State {
    /// Written by this run, and a wait has passed since.
    carried: u128,
    /// Written by this run since the last wait.
    fresh: u128,
}

fn bits(vars: &[Var]) -> u128 {
    vars.iter()
        .filter(|v| v.0 == VarScope::Global && v.1 < 128)
        .fold(0, |acc, v| acc | 1u128 << v.1)
}

/// Node `pc`'s global reads and writes as bitsets. `Modify` reads its
/// variable and writes it at once: it works on the current value, not on
/// a remembered one, so that read is left out.
fn node_bits(
    cx: &Ctx<'_>,
    r: usize,
    b: &super::Body<'_>,
    pc: usize,
    buf: &mut (Vec<Var>, Vec<Var>),
) -> (u128, u128) {
    cx.effect_into(r, pc, &mut buf.0, &mut buf.1);
    let (mut rd, wr) = (bits(&buf.0), bits(&buf.1));
    if let Ins::Act { id, args } = b.ins[pc]
        && (id == cx.a.mod_gv || id == cx.a.mod_pv)
    {
        buf.1.clear();
        facts::writes(cx.p, args, &mut buf.1);
        rd &= !bits(&buf.1);
    }
    (rd, wr)
}

/// A node's global reads and writes, as bitsets.
type Rw = (u128, u128);

/// The subroutine node `pc` calls, if it is a `Call Subroutine`.
fn called(cx: &Ctx<'_>, b: &super::Body<'_>, pc: usize) -> Option<usize> {
    match b.ins[pc] {
        Ins::Act { id, args } if id == cx.a.call => cx.sub_of(args),
        _ => None,
    }
}

/// For each subroutine, the global variables (a bitset) it can read before
/// giving them a value itself: of everything it reads, only these can be
/// its caller's values. A read after the subroutine's own write on every
/// path sees that write, and a wait between the two is the subroutine's
/// own W0608, found in its body. A write on only some paths, or one inside
/// a callee, does not count as given (a least fixed point over the calls).
fn exposed_reads(
    cx: &Ctx<'_>,
    effects: &mut dyn FnMut(usize, &super::Body<'_>) -> Vec<Rw>,
) -> Vec<u128> {
    let n = cx.p.rules.len();
    let subs: Vec<usize> = (0..n)
        .filter(|&r| {
            cx.bodies[r].is_some() && matches!(cx.p.rules[r].event, EventHeader::Subroutine(_))
        })
        .collect();
    let mut exposed = vec![0u128; n];
    for _ in 0..=n.min(256) {
        let mut changed = false;
        for &r in &subs {
            let Some(b) = &cx.bodies[r] else { continue };
            let fx = effects(r, b);
            let len = b.ins.len();
            // Variables given a value on every path to each node.
            let mut given: Vec<Option<u128>> = vec![None; len + 1];
            given[0] = Some(0);
            let mut work = vec![0usize];
            let mut e = 0u128;
            while let Some(pc) = work.pop() {
                let Some(mut g) = given[pc] else { continue };
                if pc < len {
                    let (rd, wr) = match called(cx, b, pc) {
                        Some(t) => (exposed[t], 0),
                        None => fx[pc],
                    };
                    e |= rd & !g;
                    g |= wr;
                }
                for &t in &b.g.succ[pc] {
                    let t = t as usize;
                    let merged = given[t].map_or(g, |o| o & g);
                    if given[t] != Some(merged) {
                        given[t] = Some(merged);
                        work.push(t);
                    }
                }
            }
            if e != exposed[r] {
                exposed[r] = e;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    exposed
}

fn races(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let multi = multi_instance(cx);
    // Without heuristics only rules several instances run are checked.
    if !cx.o.heuristics && !multi.iter().any(|&m| m) {
        return;
    }
    let n = cx.p.rules.len();
    // Each node's global reads and writes, as bitsets, made when needed.
    let mut effects: Vec<Option<Vec<(u128, u128)>>> = vec![None; n];
    let mut buf = (Vec::new(), Vec::new());
    let mut bits_of = |r: usize, b: &super::Body<'_>| {
        effects[r]
            .get_or_insert_with(|| {
                (0..b.ins.len())
                    .map(|pc| node_bits(cx, r, b, pc, &mut buf))
                    .collect()
            })
            .clone()
    };
    // A call reads of its caller's values only what the subroutine can
    // read before writing it.
    let exposed = exposed_reads(cx, &mut bits_of);
    // (rule, variable, node): reads of a value written before a wait.
    let mut hazards: Vec<(usize, u16, usize)> = Vec::new();
    for (r, body) in cx.bodies.iter().enumerate() {
        let Some(b) = body else { continue };
        // In a rule one instance runs, W0608 is only a heuristic; and a
        // rule that never waits carries nothing across a wait.
        if (!multi[r] && !cx.o.heuristics) || b.time.iter().all(|t| *t == Time::Plain) {
            continue;
        }
        let len = b.ins.len();
        let effects = bits_of(r, b);
        let mut state: Vec<Option<State>> = vec![None; len + 1];
        state[0] = Some(State::default());
        let mut work = vec![0usize];
        let mut flagged = 0u128;
        while let Some(pc) = work.pop() {
            let Some(mut s) = state[pc] else { continue };
            if pc < len {
                let (mut rd, wr) = effects[pc];
                if let Some(t) = called(cx, b, pc) {
                    rd = exposed[t];
                }
                let hit = rd & s.carried & !flagged;
                if hit != 0 {
                    for v in 0..128u16 {
                        if hit >> v & 1 == 1 {
                            hazards.push((r, v, pc));
                        }
                    }
                    flagged |= hit;
                }
                s.carried &= !wr;
                s.fresh |= wr;
                match b.time[pc] {
                    Time::Yield => {
                        s.carried |= s.fresh;
                        s.fresh = 0;
                    }
                    Time::Maybe => s.carried |= s.fresh,
                    Time::Plain => {}
                }
            }
            for &t in &b.g.succ[pc] {
                let t = t as usize;
                let merged = match state[t] {
                    None => s,
                    Some(o) => State {
                        carried: o.carried | s.carried,
                        fresh: o.fresh | s.fresh,
                    },
                };
                if state[t] != Some(merged) {
                    state[t] = Some(merged);
                    work.push(t);
                }
            }
        }
    }
    if hazards.is_empty() {
        return;
    }
    // Which rules (not subroutines: their writes count for their callers)
    // write each global variable.
    let places = cx.places();
    let mut writers: Vec<u128> = vec![0; n];
    for (r, body) in cx.bodies.iter().enumerate() {
        let Some(b) = body else { continue };
        if matches!(cx.p.rules[r].event, EventHeader::Subroutine(_)) {
            continue;
        }
        let effects = bits_of(r, b);
        // Writes in the first tick of a rule that runs once (setup, the
        // initializer) are over before any other rule's wait ends.
        let first_tick = b.g.reach(0, &|x| b.time[x] != Time::Plain);
        for (pc, &early) in first_tick.iter().enumerate().take(b.ins.len()) {
            if early && places.at(r, pc) == Runs::Once && b.time[pc] == Time::Plain {
                continue;
            }
            writers[r] |= effects[pc].1;
        }
    }
    {
        for (r, v, pc) in hazards {
            let var = (VarScope::Global, v);
            if !cx.is_user_var(var) {
                continue;
            }
            let others: Vec<usize> = (0..n)
                .filter(|&t| t != r && writers[t] >> v & 1 == 1)
                .collect();
            let (conf, why) = if multi[r] {
                (
                    Confidence::Possible,
                    "every player runs this rule, and another player's run can change it meanwhile"
                        .to_string(),
                )
            } else if let Some(&t) = others.first() {
                (
                    Confidence::Heuristic,
                    format!("rule `{}` can change it meanwhile", cx.rule_name(t)),
                )
            } else {
                continue;
            };
            let name = cx.var_name(var);
            let mut f = Finding::new(
                "W0608",
                conf,
                r,
                cx.src(r, pc),
                format!("`{name}` is read here after a wait, expecting the value this rule gave it before the wait"),
            )
            .note(why)
            .help(if multi[r] {
                format!("use a player variable (`Event Player.{}`) for a value each player keeps", short(&name))
            } else {
                "read the value again after the wait, or keep it in a variable only this rule writes".to_string()
            });
            for &t in others.iter().take(3) {
                f = f.related(t, Src::NONE, format!("`{}` writes it", cx.rule_name(t)));
            }
            out.push(f);
        }
    }
}

fn short(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

// ---------------------------------------------------------------- W0609

/// The values each variable can have, when every write of it is a
/// constant; `None` once a write is not.
struct Values {
    known: Vec<(Var, Vec<Value>)>,
    unknown: Vec<Var>,
}

impl Values {
    fn get(&self, v: Var) -> Option<&[Value]> {
        if self.unknown.contains(&v) {
            return None;
        }
        Some(
            self.known
                .iter()
                .find(|(k, _)| *k == v)
                .map_or(&[][..], |(_, vals)| vals.as_slice()),
        )
    }

    fn add(&mut self, v: Var, val: Option<Value>) {
        if self.unknown.contains(&v) {
            return;
        }
        let Some(val) = val else {
            self.unknown.push(v);
            return;
        };
        match self.known.iter_mut().find(|(k, _)| *k == v) {
            Some((_, list)) => {
                if !list.iter().any(|x| x.same(&val)) {
                    list.push(val);
                }
                if list.len() > 16 {
                    self.unknown.push(v);
                }
            }
            None => self.known.push((v, vec![val])),
        }
    }
}

/// A constant: no variables, game state, randomness, event or settings.
fn constant(cx: &Ctx<'_>, e: ExprId) -> bool {
    cx.f.flags(e) & (RANDOM | WORLD | VARS | EVENT | UNKNOWN) == 0
}

fn values(cx: &Ctx<'_>, ev: &mut Evaluator<'_>) -> Values {
    // A test may give these any value.
    let mut vals = Values {
        known: Vec::new(),
        unknown: cx.o.written_by_tests.clone(),
    };
    for b in cx.bodies.iter().flatten() {
        for ins in &b.ins {
            match *ins {
                Ins::For { player, var, .. } => {
                    let scope = if player.is_some() {
                        VarScope::Player
                    } else {
                        VarScope::Global
                    };
                    vals.add((scope, var.0), None);
                }
                Ins::Act { id, args } => {
                    let mut w = Vec::new();
                    facts::writes(cx.p, args, &mut w);
                    for v in w {
                        let set = id == cx.a.set_gv || id == cx.a.set_pv;
                        let value = args
                            .last()
                            .copied()
                            .filter(|&e| set && constant(cx, e) && worth_evaluating(cx, e));
                        let val = value.map(|e| ev.expr(e));
                        vals.add(v, val);
                    }
                }
                _ => {}
            }
        }
    }
    vals
}

/// Whether `e` takes a moment to evaluate, not time to a text that can be
/// exponentially larger than the program (`crate::graph`): one of more
/// values than a program may have elements is refused whatever it gives.
fn worth_evaluating(cx: &Ctx<'_>, e: ExprId) -> bool {
    cx.f.values(e) <= crate::count::ELEMENT_LIMIT
}

/// Conditions the value-set check can decide: variables, constants and
/// the event player only.
fn decidable(cx: &Ctx<'_>, e: ExprId) -> bool {
    let table = ops();
    let mut stack = vec![e];
    let mut been = Memo::default();
    while let Some(e) = stack.pop() {
        if !been.enter(e) {
            continue;
        }
        match cx.p.expr(e) {
            Expr::Value(v, args) => {
                let fl = cx.f.flags(e);
                if fl & (RANDOM | WORLD | UNKNOWN) != 0 {
                    return false;
                }
                let op = table[v.0 as usize];
                if fl & EVENT != 0 && matches!(op, Op::EventValue(_) | Op::Role(_)) {
                    return false;
                }
                stack.extend(args.iter().copied());
            }
            Expr::Player(p, _) => stack.push(*p),
            _ => {}
        }
    }
    true
}

/// Most combinations of variable values tried for one rule.
const COMBINATIONS: usize = 512;
/// Most tried in the whole program: past it, the remaining rules are not
/// checked (about 20 ms of evaluation at worst).
const PROGRAM_COMBINATIONS: usize = 20_000;

fn never_hold(cx: &Ctx<'_>, out: &mut Vec<Finding>) {
    let mut ev = Evaluator::new(cx.p);
    let vals = values(cx, &mut ev);
    let mut budget = PROGRAM_COMBINATIONS;
    let mut set = Vec::new();
    for (r, rule) in cx.p.rules.iter().enumerate() {
        if cx.bodies[r].is_none() || rule.conditions.is_empty() {
            continue;
        }
        if !rule
            .conditions
            .iter()
            .all(|&c| worth_evaluating(cx, c) && decidable(cx, c))
        {
            continue;
        }
        let mut vars = Vec::new();
        for &c in &rule.conditions {
            facts::reads(cx.p, c, &mut vars);
        }
        vars.sort_unstable();
        vars.dedup();
        let Some(sets) = vars
            .iter()
            .map(|&v| vals.get(v).map(|s| (v, s)))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        // Each variable is unset (its initial value) or one of its values.
        let total = sets
            .iter()
            .try_fold(1usize, |acc, (_, s)| acc.checked_mul(s.len() + 1));
        if total.is_none_or(|t| t > COMBINATIONS) {
            continue;
        }
        let total = total.unwrap_or(1);
        let Some(left) = budget.checked_sub(total) else {
            break;
        };
        budget = left;
        let mut possible = false;
        for k in 0..total {
            set.clear();
            let mut rest = k;
            for (v, s) in &sets {
                let pick = rest % (s.len() + 1);
                rest /= s.len() + 1;
                if pick > 0 {
                    set.push((v.0, v.1, s[pick - 1].clone()));
                }
            }
            let results = ev.with(&rule.conditions, &set);
            if results.iter().all(Value::truthy) {
                possible = true;
                break;
            }
        }
        if possible {
            continue;
        }
        let mut f = Finding::new(
            "W0609",
            Confidence::Proven,
            r,
            Src::NONE,
            "this rule's conditions can never all hold: the rule never runs".to_string(),
        );
        if sets.is_empty() {
            f = f.note("its conditions are false whatever happens");
        }
        for (v, s) in &sets {
            let mut shown: Vec<String> = vec!["its initial value (0)".to_string()];
            shown.extend(s.iter().map(|x| x.to_string()));
            f = f.note(format!(
                "`{}` is only ever {} (every action that sets it sets a constant)",
                cx.var_name(*v),
                shown.join(", ")
            ));
        }
        out.push(
            f.help("check the values the program gives these variables against the conditions"),
        );
    }
}
