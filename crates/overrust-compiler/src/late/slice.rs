//! The rules a program's late rules depend on.
//!
//! Profiling the late code over 60 seconds simulates the whole program,
//! early rules and all, though the late rules' counts depend on few of
//! them. A program of thousands of rules costs thousands of rules' checks a
//! tick for 3,750 ticks, three times (the profile and the two decisions
//! measured), to price one loop. [`of`] finds the rules whose behaviour the
//! counts of some rules (the `roots`) can depend on, and [`without`] gives
//! the program with the others disabled: the roots run in it as they do in
//! the whole program, and the work of the rules that differ between two
//! decisions is the same.
//!
//! The rules are those that, transitively:
//!
//! * write a variable that one of them reads (a condition, a loop bound,
//!   an argument), a variable being its scope and index, whatever the
//!   element; or take one as the target of an action that is not an
//!   assignment (a chase), or call or start one of them or are called by
//!   one;
//! * may change the world, if one of them reads the world or is started by
//!   a world event: every rule with an action that is not harmless;
//! * draw random numbers, if one of them does: the draws are one sequence.
//!
//! What the sliced rules cannot see, they cannot depend on: nothing else
//! writes a variable they read, changes the world they read or moves the
//! random generator under them. The scripted world (players joining, dying)
//! is the same in both programs.

use super::{Var, VarSet, effects_of, reads_of, subroutine_rules};
use crate::hoist::{is_random, reads_world, rule_effects};
use overrust_catalog::catalog;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Rule, Stmt, SubIdx};

/// What the closure needs to know of a rule.
#[derive(Default)]
struct Facts {
    reads: VarSet,
    writes: VarSet,
    calls: Vec<SubIdx>,
    reads_world: bool,
    random: bool,
    changes_world: bool,
    by_event: bool,
}

/// Every top-level expression of the actions.
fn exprs(stmts: &[Stmt], out: &mut Vec<ExprId>) {
    for s in stmts {
        match s {
            Stmt::Action { args, .. } => out.extend(args.iter().copied()),
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                out.push(*cond);
                exprs(then, out);
                for (c, b) in elifs {
                    out.push(*c);
                    exprs(b, out);
                }
                if let Some(b) = els {
                    exprs(b, out);
                }
            }
            Stmt::While { cond, body, .. } => {
                out.push(*cond);
                exprs(body, out);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                out.extend(player.iter().copied());
                out.extend([*start, *stop, *step]);
                exprs(body, out);
            }
        }
    }
}

fn facts(p: &Program, r: &Rule, each_player: Option<overrust_catalog::EventId>) -> Facts {
    let mut f = Facts::default();
    let mut es: Vec<ExprId> = r.conditions.clone();
    exprs(&r.actions, &mut es);
    for &e in &es {
        f.reads.extend(reads_of(p, e));
        f.reads_world |= reads_world(p, e);
        f.random |= is_random(p, e);
        // The variable named by an action that is not an assignment (a
        // chase moves it over time).
        if let Expr::VarRef(sc, v) = p.expr(e) {
            f.writes.insert((*sc, v.0));
        }
    }
    let (writes, world) = rule_effects(p, r);
    f.writes.extend(writes);
    f.changes_world = world;
    let stmts: Vec<&Stmt> = r.actions.iter().collect();
    f.calls = effects_of(p, &stmts).1;
    f.by_event = match &r.event {
        EventHeader::Player { event, .. } => Some(*event) != each_player,
        _ => false,
    };
    f
}

/// The rules that the counts of `roots` (indices into `p.rules`) depend on,
/// the roots included.
pub fn of(p: &Program, roots: &[usize]) -> Vec<bool> {
    let each = catalog().event_by_ident("ongoing_each_player");
    let all: Vec<Facts> = p.rules.iter().map(|r| facts(p, r, each)).collect();
    let subs = subroutine_rules(p);
    let mut keep = vec![false; p.rules.len()];
    for &i in roots {
        if let Some(k) = keep.get_mut(i) {
            *k = !p.rules[i].disabled;
        }
    }
    loop {
        let mut vars = VarSet::default();
        let (mut world, mut random) = (false, false);
        let mut called: Vec<SubIdx> = Vec::new();
        for (i, f) in all.iter().enumerate().filter(|(i, _)| keep[*i]) {
            vars.extend(f.reads.iter().copied());
            world |= f.reads_world || f.by_event;
            random |= f.random;
            called.extend(f.calls.iter().copied());
            if let EventHeader::Subroutine(s) = p.rules[i].event {
                called.push(s);
            }
        }
        let callees: Vec<usize> = called.iter().filter_map(|s| subs.get(s).copied()).collect();
        let kept_subs: Vec<SubIdx> = subs
            .iter()
            .filter(|(_, i)| keep[**i])
            .map(|(&s, _)| s)
            .collect();
        let mut grew = false;
        for (j, f) in all.iter().enumerate() {
            if keep[j] || p.rules[j].disabled {
                continue;
            }
            let wanted = callees.contains(&j)
                || f.writes.iter().any(|v: &Var| vars.contains(v))
                || (world && f.changes_world)
                || (random && f.random)
                || f.calls.iter().any(|s| kept_subs.contains(s));
            if wanted {
                keep[j] = true;
                grew = true;
            }
        }
        if !grew {
            return keep;
        }
    }
}

/// `p` with the rules that `keep` does not name disabled.
pub fn without(p: &Program, keep: &[bool]) -> Program {
    let mut q = p.clone();
    for (r, &k) in q.rules.iter_mut().zip(keep) {
        r.disabled |= !k;
    }
    q
}

/// How many rules `keep` names that are not disabled.
pub fn size(p: &Program, keep: &[bool]) -> usize {
    p.rules
        .iter()
        .zip(keep)
        .filter(|(r, k)| **k && !r.disabled)
        .count()
}
