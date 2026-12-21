//! Scratch variables: a conservative static estimate of the variables a
//! program uses only as temporaries, so that a pool could share them
//! (F1a). Research only.
//!
//! A variable is *scratch* when every read of it is preceded, in the same
//! atomic stretch of the same rule run, by a write of it: actions between
//! two waits run with no other rule in between (the premise the local
//! allocator already rests on, `alloc.rs`), so its value never needs to
//! outlive the stretch. A stretch ends at `Wait`, `Wait Until`,
//! `Call Subroutine`, `Start Rule`, `Loop` and `Loop If`; after `Skip` or
//! `Skip If` nothing more of the rule is trusted. A variable is never
//! scratch when a rule condition, a reevaluating action (`Create ...`,
//! `Chase ...`, `Start ...`, a `reevaluation` parameter) or `Wait Until`
//! reads it, or when an action other than the set, modify and at-index
//! actions names it bare. A player variable counts only when it is read and
//! written on `Event Player`. Branches meet at the intersection of what
//! each wrote; a loop body is scanned twice (its second pass starts where
//! the first ended) and the loop is left with what every exit wrote.
//!
//! The pool such variables would need is bounded by the most scratch
//! variables any one rule writes: none is live where a rule yields, so the
//! rules' stretches never hold one at the same time.

use overrust_catalog::catalog;
use overrust_workshop::Special;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt, VarScope};
use std::collections::BTreeSet;

type Set = BTreeSet<u16>;

/// What one scope (global or player) gives.
#[derive(Default, Debug)]
pub struct Found {
    /// Variables some rule writes and that are never read stale.
    pub scratch: Set,
    /// The most of them any one rule writes: a bound on the shared pool.
    pub pool: usize,
}

#[derive(Clone, Default)]
struct State {
    g: Set,
    p: Set,
    /// After `Skip`: no read is trusted.
    poisoned: bool,
}

impl State {
    fn meet(&self, o: &State) -> State {
        State {
            g: self.g.intersection(&o.g).copied().collect(),
            p: self.p.intersection(&o.p).copied().collect(),
            poisoned: self.poisoned || o.poisoned,
        }
    }
}

#[derive(Default)]
struct Scan {
    bad_g: Set,
    bad_p: Set,
    written_g: Set,
    written_p: Set,
    rule_g: Set,
    rule_p: Set,
    /// Per loop being scanned: the states at its `Break`s and `Continue`s.
    exits: Vec<Vec<State>>,
}

fn is_event_player(p: &Program, e: ExprId) -> bool {
    matches!(p.expr(e), Expr::Value(v, a) if *v == Special::get().event_player && a.is_empty())
}

impl Scan {
    /// Notes the reads of `e`; with `stale`, every variable it names is
    /// read at a time the scan cannot place.
    fn read(&mut self, p: &Program, e: ExprId, st: &State, stale: bool) {
        match p.expr(e) {
            Expr::Global(v) | Expr::VarRef(VarScope::Global, v) => {
                if stale || st.poisoned || !st.g.contains(&v.0) {
                    self.bad_g.insert(v.0);
                }
            }
            Expr::VarRef(VarScope::Player, v) => {
                self.bad_p.insert(v.0);
            }
            Expr::Player(pl, v) => {
                let ok = !stale && !st.poisoned && is_event_player(p, *pl) && st.p.contains(&v.0);
                if !ok {
                    self.bad_p.insert(v.0);
                }
                self.read(p, *pl, st, stale);
            }
            Expr::Value(_, args) => {
                for &a in args.iter() {
                    self.read(p, a, st, stale);
                }
            }
            Expr::Num(_) | Expr::Literal(..) | Expr::Text(_) | Expr::SubRef(_) => {}
        }
    }

    fn write_g(&mut self, v: u16, st: &mut State) {
        st.g.insert(v);
        self.written_g.insert(v);
        self.rule_g.insert(v);
    }

    fn write_p(&mut self, p: &Program, pl: ExprId, v: u16, st: &mut State) {
        if is_event_player(p, pl) {
            st.p.insert(v);
            self.written_p.insert(v);
            self.rule_p.insert(v);
        } else {
            self.bad_p.insert(v);
        }
    }

    fn var_of(p: &Program, e: ExprId) -> Option<u16> {
        match p.expr(e) {
            Expr::VarRef(_, v) => Some(v.0),
            _ => None,
        }
    }

    fn action(
        &mut self,
        p: &Program,
        id: overrust_catalog::ActionId,
        args: &[ExprId],
        st: &mut State,
    ) {
        let sp = Special::get();
        let f = catalog().action(id);
        let yields = [
            sp.wait,
            sp.call_subroutine,
            sp.start_rule,
            sp.r#loop,
            sp.loop_if,
        ]
        .contains(&id)
            || f.ident == "wait_until";
        if f.reevaluates() || f.ident == "wait_until" {
            args.iter().for_each(|&a| self.read(p, a, st, true));
        } else if id == sp.set_global_var {
            self.read(p, args[1], st, false);
            if let Some(v) = Self::var_of(p, args[0]) {
                self.write_g(v, st);
            }
        } else if id == sp.set_player_var {
            self.read(p, args[0], st, false);
            self.read(p, args[2], st, false);
            if let Some(v) = Self::var_of(p, args[1]) {
                self.write_p(p, args[0], v, st);
            }
        } else if [
            sp.modify_global_var,
            sp.set_global_var_at_index,
            sp.modify_global_var_at_index,
        ]
        .contains(&id)
        {
            // The variable is read (in part) and then written.
            args[1..].iter().for_each(|&a| self.read(p, a, st, false));
            if let Some(v) = Self::var_of(p, args[0]) {
                if st.poisoned || !st.g.contains(&v) {
                    self.bad_g.insert(v);
                }
                self.write_g(v, st);
            }
        } else if [
            sp.modify_player_var,
            sp.set_player_var_at_index,
            sp.modify_player_var_at_index,
        ]
        .contains(&id)
        {
            self.read(p, args[0], st, false);
            args[2..].iter().for_each(|&a| self.read(p, a, st, false));
            if let Some(v) = Self::var_of(p, args[1]) {
                let ok = !st.poisoned && is_event_player(p, args[0]) && st.p.contains(&v);
                if !ok {
                    self.bad_p.insert(v);
                }
                self.write_p(p, args[0], v, st);
            }
        } else {
            // Any other bare variable name is an unknown use.
            args.iter().for_each(|&a| self.read(p, a, st, false));
        }
        if yields {
            st.g.clear();
            st.p.clear();
        }
        if id == sp.skip || id == sp.skip_if {
            st.poisoned = true;
        }
        if (id == sp.r#break || id == sp.r#continue)
            && let Some(top) = self.exits.last_mut()
        {
            top.push(st.clone());
        }
    }

    fn stmts(&mut self, p: &Program, body: &[Stmt], st: &mut State) {
        for s in body {
            match s {
                Stmt::Action { disabled: true, .. } => {}
                Stmt::Action { id, args, .. } => self.action(p, *id, args, st),
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    self.read(p, *cond, st, false);
                    let mut t = st.clone();
                    self.stmts(p, then, &mut t);
                    let mut out = t;
                    for (c, b) in elifs {
                        self.read(p, *c, st, false);
                        let mut e = st.clone();
                        self.stmts(p, b, &mut e);
                        out = out.meet(&e);
                    }
                    let mut e = st.clone();
                    if let Some(b) = els {
                        self.stmts(p, b, &mut e);
                    }
                    *st = out.meet(&e);
                }
                Stmt::While { cond, body, .. } => {
                    let end = self.looped(p, body, st, &[*cond], None);
                    *st = end;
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
                    if let Some(pl) = player {
                        self.read(p, *pl, st, false);
                    }
                    for &e in [start, stop, step] {
                        self.read(p, e, st, false);
                    }
                    match player {
                        Some(pl) => self.write_p(p, *pl, var.0, st),
                        None => self.write_g(var.0, st),
                    }
                    let counter = match player {
                        Some(pl) => Some((Some(*pl), var.0)),
                        None => Some((None, var.0)),
                    };
                    let end = self.looped(p, body, st, &[*stop, *step], counter);
                    *st = end;
                }
            }
        }
    }

    /// Scans a loop body twice; `heads` are read before every pass, and a
    /// `For` counter is read and written between passes. Returns the state
    /// after the loop.
    fn looped(
        &mut self,
        p: &Program,
        body: &[Stmt],
        st: &State,
        heads: &[ExprId],
        counter: Option<(Option<ExprId>, u16)>,
    ) -> State {
        heads.iter().for_each(|&h| self.read(p, h, st, false));
        let mut out = st.clone();
        let mut cur = st.clone();
        for _ in 0..2 {
            self.exits.push(Vec::new());
            self.stmts(p, body, &mut cur);
            let exits = self.exits.pop().unwrap_or_default();
            for e in &exits {
                heads.iter().for_each(|&h| self.read(p, h, e, false));
                out = out.meet(e);
            }
            heads.iter().for_each(|&h| self.read(p, h, &cur, false));
            if let Some((pl, v)) = counter {
                match pl {
                    Some(pl) => {
                        if !(is_event_player(p, pl) && cur.p.contains(&v)) {
                            self.bad_p.insert(v);
                        }
                        self.write_p(p, pl, v, &mut cur);
                    }
                    None => {
                        if !cur.g.contains(&v) {
                            self.bad_g.insert(v);
                        }
                        self.write_g(v, &mut cur);
                    }
                }
            }
            out = out.meet(&cur);
        }
        out
    }
}

/// The scratch globals and player variables of `p`.
pub fn find(p: &Program) -> (Found, Found) {
    let mut s = Scan::default();
    let mut per_rule: Vec<(Set, Set)> = Vec::new();
    for r in &p.rules {
        if r.disabled {
            continue;
        }
        let st = State::default();
        for &c in &r.conditions {
            s.read(p, c, &st, true);
        }
        s.rule_g.clear();
        s.rule_p.clear();
        let mut st = State::default();
        s.stmts(p, &r.actions, &mut st);
        per_rule.push((std::mem::take(&mut s.rule_g), std::mem::take(&mut s.rule_p)));
    }
    let sg: Set = s.written_g.difference(&s.bad_g).copied().collect();
    let sp: Set = s.written_p.difference(&s.bad_p).copied().collect();
    let pool = |pick: fn(&(Set, Set)) -> &Set, set: &Set| {
        per_rule
            .iter()
            .map(|r| pick(r).intersection(set).count())
            .max()
            .unwrap_or(0)
    };
    let g = Found {
        pool: pool(|r| &r.0, &sg),
        scratch: sg,
    };
    let pl = Found {
        pool: pool(|r| &r.1, &sp),
        scratch: sp,
    };
    (g, pl)
}
