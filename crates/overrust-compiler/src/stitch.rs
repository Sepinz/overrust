//! A test's build: the mode as `compile` gives it, then the test's own
//! rules.
//!
//! The mode is compiled once, exactly as `overrust compile` compiles it,
//! and frozen. The test's build is compiled as before (the whole program
//! and the test), and only its own rules are kept: its copies of the
//! subroutines it calls and its rule, the last ones of that build. They are
//! copied onto the frozen mode with what is left there:
//!
//! * a variable the source declares (`global`, `player`, or a leaf of one)
//!   is the mode's variable of that name, so the test reads and writes
//!   what the mode does; one the mode does not have (a test-only package's,
//!   or one the mode never uses) gets a free slot, and its initial value
//!   is set at the start of the test (its rule, or a rule of the test's
//!   for player variables), not in the mode's rules. A list of the mode's
//!   that starts at 0 there, where no use tells that from an empty one, is
//!   set to `Empty Array` at the start of the test, if it still counts none;
//! * every other variable (the copies' parameters and locals, the test's
//!   locals, temporaries) gets a free slot of its own;
//! * the copies get the subroutine numbers after the mode's.
//!
//! The rules and subroutines of packages only tests use (helpers, which
//! `compile` never reads) are the test's too: they come along, before its
//! own. Initial values the test moves run first, in rules of the test's.
//!
//! Nothing the test adds can change the mode: it is not compiled again.
//! A test that does not fit in what the mode leaves is refused, saying how
//! much it needs.

use crate::lower::{TEST_RULE, VarInfo};
use overrust_catalog::catalog;
use overrust_syntax::{FxHashMap, Span};
use overrust_workshop::ir::{EventHeader, Rule, Src, Stmt, SubIdx};
use overrust_workshop::{Expr, ExprId, Program, Special, VarIdx, VarScope};

/// Most variables of each scope, and subroutines, the Workshop allows.
const MAX_VARS: usize = 128;
const MAX_SUBS: usize = 128;

const INIT_GLOBALS: &str = "OverRust: initialize globals";
const INIT_PLAYERS: &str = "OverRust: initialize player variables";

/// The test's build `from`, of which the last `tail` rules are the test's
/// own, onto the frozen `mode`. `users` are the variables the source
/// declares in `from` (globals, players). Errors say why the test cannot
/// run on this mode.
pub fn onto_mode(
    mode: Program,
    from: &Program,
    tail: usize,
    users: [&[VarInfo]; 2],
    mode_users: [Vec<bool>; 2],
    helper: impl Fn(Span) -> bool,
) -> Result<Program, String> {
    let Some(first) = from.rules.len().checked_sub(tail) else {
        return Err("the test's build has fewer rules than the mode".into());
    };
    let mut s = Stitch::new(mode, from, users, mode_users);
    let tail_rules: Vec<&Rule> = (from.rules[..first].iter())
        .filter(|r| r.origin.is_some_and(&helper))
        .chain(&from.rules[first..])
        .collect();
    for r in &tail_rules {
        if let EventHeader::Subroutine(SubIdx(i)) = r.event {
            s.tail_subs.push(i);
        }
    }
    s.plan_rules(&tail_rules)?;
    // The initial values of what only the test has.
    let inits = s.inits()?;
    s.allocate()?;
    let mut out_rules: Vec<Rule> = Vec::new();
    for (k, (name, what)) in [
        (INIT_GLOBALS, "globals"),
        (INIT_PLAYERS, "player variables"),
    ]
    .into_iter()
    .enumerate()
    {
        if inits[k].is_empty() {
            continue;
        }
        let r = from.rules.iter().find(|r| r.name == name).expect("planned");
        out_rules.push(Rule {
            name: format!("{TEST_RULE}initialize {what}"),
            event: r.event.clone(),
            conditions: Vec::new(),
            actions: inits[k].iter().map(|x| s.init(x)).collect(),
            disabled: false,
            origin: r.origin,
        });
    }
    for r in &tail_rules {
        let actions: Vec<Stmt> = r.actions.iter().map(|x| s.stmt(x)).collect();
        let event = match &r.event {
            EventHeader::Subroutine(SubIdx(i)) => EventHeader::Subroutine(s.sub(*i)),
            e => e.clone(),
        };
        let conditions = r.conditions.iter().map(|&c| s.expr(c)).collect();
        out_rules.push(Rule {
            name: r.name.clone(),
            event,
            conditions,
            actions,
            disabled: r.disabled,
            origin: r.origin,
        });
    }
    let mut p = s.to;
    p.rules.extend(out_rules);
    Ok(p)
}

struct Stitch<'a> {
    to: Program,
    from: &'a Program,
    /// The test build's slots that hold a declared variable, by scope.
    user: [Vec<bool>; 2],
    /// The mode's slots that hold a declared variable, by scope: only
    /// these are shared by name, never a name the compiler made.
    mode_user: [Vec<bool>; 2],
    /// Slots of `from`, by scope, to slots of `to`.
    map: [FxHashMap<u16, u16>; 2],
    /// Slots of `from` the test's rules use, in the order met.
    used: [Vec<u16>; 2],
    /// Declared variables of `from` that `to` has not: their initial
    /// values move into the test.
    fresh_users: [Vec<u16>; 2],
    /// The subroutines of `from` that are the test's (its copies).
    tail_subs: Vec<u8>,
    /// How many subroutines the mode has: the copies come after.
    mode_subs: usize,
    exprs: FxHashMap<u32, ExprId>,
    origins: FxHashMap<u32, Src>,
}

fn scope_ix(s: VarScope) -> usize {
    match s {
        VarScope::Global => 0,
        VarScope::Player => 1,
    }
}

impl<'a> Stitch<'a> {
    fn new(
        to: Program,
        from: &'a Program,
        users: [&[VarInfo]; 2],
        mode_user: [Vec<bool>; 2],
    ) -> Self {
        let user = users.map(|list| {
            let mut v = vec![false; MAX_VARS * 2];
            for g in list {
                if let Some(x) = v.get_mut(usize::from(g.idx.0)) {
                    *x = true;
                }
            }
            v
        });
        let mode_subs = to.subroutine_names.len();
        Stitch {
            to,
            from,
            user,
            mode_user,
            map: Default::default(),
            used: Default::default(),
            fresh_users: Default::default(),
            tail_subs: Vec::new(),
            mode_subs,
            exprs: FxHashMap::default(),
            origins: FxHashMap::default(),
        }
    }

    fn names(p: &Program, sc: usize) -> &Vec<Option<String>> {
        if sc == 0 {
            &p.global_names
        } else {
            &p.player_names
        }
    }

    fn note(&mut self, sc: usize, i: u16) {
        if !self.used[sc].contains(&i) {
            self.used[sc].push(i);
        }
    }

    // ------------------------------------------------------------ planning

    fn plan_rules(&mut self, rules: &[&Rule]) -> Result<(), String> {
        for r in rules {
            for &c in &r.conditions {
                self.plan_expr(c)?;
            }
            for s in &r.actions {
                self.plan_stmt(s)?;
            }
        }
        Ok(())
    }

    fn plan_stmt(&mut self, s: &Stmt) -> Result<(), String> {
        match s {
            Stmt::Action { args, .. } => {
                for &a in args.iter() {
                    self.plan_expr(a)?;
                }
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                self.plan_expr(*cond)?;
                for x in then {
                    self.plan_stmt(x)?;
                }
                for (c, b) in elifs {
                    self.plan_expr(*c)?;
                    for x in b {
                        self.plan_stmt(x)?;
                    }
                }
                for x in els.iter().flatten() {
                    self.plan_stmt(x)?;
                }
            }
            Stmt::While { cond, body, .. } => {
                self.plan_expr(*cond)?;
                for x in body {
                    self.plan_stmt(x)?;
                }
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
                let sc = if let Some(p) = player {
                    self.plan_expr(*p)?;
                    1
                } else {
                    0
                };
                self.note(sc, var.0);
                for &e in [start, stop, step] {
                    self.plan_expr(e)?;
                }
                for x in body {
                    self.plan_stmt(x)?;
                }
            }
        }
        Ok(())
    }

    fn plan_expr(&mut self, e: ExprId) -> Result<(), String> {
        match self.from.expr(e) {
            Expr::Value(_, args) => {
                for &a in args.iter() {
                    self.plan_expr(a)?;
                }
            }
            Expr::Global(v) => self.note(0, v.0),
            Expr::Player(p, v) => {
                self.plan_expr(*p)?;
                self.note(1, v.0);
            }
            Expr::VarRef(sc, v) => self.note(scope_ix(*sc), v.0),
            Expr::SubRef(SubIdx(i)) => {
                self.sub_target(*i)?;
            }
            Expr::Num(_) | Expr::Literal(..) | Expr::Text(_) => {}
        }
        Ok(())
    }

    /// The mode's subroutine a call of the test's rules names: its own
    /// copy's (numbered after the mode's) or one the mode has by name.
    fn sub_target(&self, i: u8) -> Result<u8, String> {
        if let Some(k) = self.tail_subs.iter().position(|&s| s == i) {
            return Ok((self.mode_subs + k) as u8);
        }
        let name = self
            .from
            .subroutine_names
            .get(usize::from(i))
            .cloned()
            .flatten();
        let found = name.as_ref().and_then(|n| {
            self.to.subroutine_names[..self.mode_subs]
                .iter()
                .position(|m| m.as_ref() == Some(n))
        });
        match found {
            Some(j) => Ok(j as u8),
            None => Err(format!(
                "the test calls the subroutine `{}`, which the mode as compiled does not have",
                name.unwrap_or_default()
            )),
        }
    }

    /// The top-level statements of the test build's rules of initial
    /// values that set a declared variable the mode does not have.
    fn inits(&mut self) -> Result<[Vec<Stmt>; 2], String> {
        // Which declared variables the mode lacks, from what the test's
        // rules use.
        for sc in 0..2 {
            for &i in &self.used[sc].clone() {
                if self.user[sc][usize::from(i)] && self.mode_slot(sc, i).is_none() {
                    self.fresh_users[sc].push(i);
                }
            }
        }
        let mut out: [Vec<Stmt>; 2] = Default::default();
        for (k, name) in [INIT_GLOBALS, INIT_PLAYERS].into_iter().enumerate() {
            let Some(r) = self.from.rules.iter().find(|r| r.name == name) else {
                continue;
            };
            for s in &r.actions {
                if self.sets_fresh(s) || self.list_start(s).is_some() {
                    out[k].push(s.clone());
                }
            }
        }
        // An initial value may name more: plan it too. One that calls a
        // subroutine would need the mode's build of that call.
        for s in out.iter().flatten() {
            if calls(self.from, s) {
                return Err(
                    "the initial value of a variable only the test uses calls a subroutine".into(),
                );
            }
        }
        let stmts: Vec<Stmt> = out.iter().flatten().cloned().collect();
        for s in &stmts {
            self.plan_stmt(s)?;
        }
        // Variables only those initial values name are declared ones the
        // mode may lack too.
        for sc in 0..2 {
            for &i in &self.used[sc].clone() {
                if self.user[sc][usize::from(i)]
                    && self.mode_slot(sc, i).is_none()
                    && !self.fresh_users[sc].contains(&i)
                {
                    self.fresh_users[sc].push(i);
                }
            }
        }
        Ok(out)
    }

    /// Whether `s` sets one of [`Self::fresh_users`].
    fn sets_fresh(&self, s: &Stmt) -> bool {
        (self.set_target(s)).is_some_and(|(sc, v)| self.fresh_users[sc].contains(&v))
    }

    /// The list that `s` sets to `Empty Array`, if the test uses it and the
    /// mode has it but leaves it at 0 (`lower/list_start.rs`).
    fn list_start(&self, s: &Stmt) -> Option<(usize, u16)> {
        let (sc, v) = self.set_target(s)?;
        if !is_empty_array(self.from, s) || !self.used[sc].contains(&v) {
            return None;
        }
        let slot = self.mode_slot(sc, v)?;
        let name = [INIT_GLOBALS, INIT_PLAYERS][sc];
        let started = (self.to.rules.iter())
            .filter(|r| r.name == name)
            .flat_map(|r| &r.actions)
            .any(|m| is_empty_array(&self.to, m) && target_in(&self.to, m) == Some((sc, slot)));
        (!started).then_some((sc, v))
    }

    /// An initial value the test sets, onto the mode. A list of the mode's
    /// may have been given elements by then: only one that counts none is set.
    fn init(&mut self, s: &Stmt) -> Stmt {
        let of_mode = self.list_start(s).is_some();
        let set = self.stmt(s);
        let read = match &set {
            Stmt::Action { args, .. } if of_mode => match args[..] {
                [var, _] => match self.to.expr(var) {
                    Expr::VarRef(_, v) => Expr::Global(*v),
                    _ => return set,
                },
                [who, var, _] => match self.to.expr(var) {
                    Expr::VarRef(_, v) => Expr::Player(who, *v),
                    _ => return set,
                },
                _ => return set,
            },
            _ => return set,
        };
        let sp = Special::get();
        let read = self.to.add(read);
        let count = self.to.add(Expr::Value(sp.count_of, [read].into()));
        let zero = self.to.add(Expr::Num(0.0));
        let eq = catalog()
            .enum_(sp.operator)
            .variant_by_wname("==")
            .expect("Operator");
        let eq = self.to.add(Expr::Literal(sp.operator, eq));
        let cond = self
            .to
            .add(Expr::Value(sp.compare, [count, eq, zero].into()));
        Stmt::If {
            cond,
            then: vec![set],
            elifs: Vec::new(),
            els: None,
            src: Src::NONE,
        }
    }

    fn set_target(&self, s: &Stmt) -> Option<(usize, u16)> {
        target_in(self.from, s)
    }

    /// The mode's slot of the declared variable `i` of `from`: the
    /// declared variable of the mode with its name.
    fn mode_slot(&self, sc: usize, i: u16) -> Option<u16> {
        let name = Self::names(self.from, sc).get(usize::from(i))?.as_ref()?;
        let declared = &self.mode_user[sc];
        Self::names(&self.to, sc)
            .iter()
            .enumerate()
            .position(|(j, n)| n.as_ref() == Some(name) && declared.get(j) == Some(&true))
            .map(|j| j as u16)
    }

    /// Gives every slot the test's rules use one of the mode's.
    fn allocate(&mut self) -> Result<(), String> {
        let subs_left = MAX_SUBS.saturating_sub(self.to.subroutine_names.len());
        if self.tail_subs.len() > subs_left {
            return Err(format!(
                "the test does not fit on the mode: it needs {} of its own, \
                 and the mode leaves {subs_left} of the Workshop's {MAX_SUBS}",
                count(self.tail_subs.len(), "subroutine")
            ));
        }
        for sc in 0..2 {
            let mut fresh: Vec<u16> = Vec::new();
            for &i in &self.used[sc] {
                let shared = if self.user[sc][usize::from(i)] {
                    self.mode_slot(sc, i)
                } else {
                    None
                };
                match shared {
                    Some(j) => {
                        self.map[sc].insert(i, j);
                    }
                    None => fresh.push(i),
                }
            }
            let names = Self::names(&self.to, sc);
            let free: Vec<u16> = (0..MAX_VARS as u16)
                .filter(|&j| names.get(usize::from(j)).is_none_or(|n| n.is_none()))
                .collect();
            if fresh.len() > free.len() {
                let what = if sc == 0 { "global" } else { "player" };
                return Err(format!(
                    "the test does not fit on the mode: it needs {} of its own, \
                     and the mode leaves {} of the Workshop's {MAX_VARS}",
                    count(fresh.len(), &format!("{what} variable")),
                    free.len()
                ));
            }
            for (&i, &j) in fresh.iter().zip(&free) {
                let base = Self::names(self.from, sc)
                    .get(usize::from(i))
                    .cloned()
                    .flatten()
                    .unwrap_or_else(|| format!("_t{i}"));
                let name = self.unique(sc, &base);
                let names = if sc == 0 {
                    &mut self.to.global_names
                } else {
                    &mut self.to.player_names
                };
                if names.len() <= usize::from(j) {
                    names.resize(usize::from(j) + 1, None);
                }
                names[usize::from(j)] = Some(name);
                self.map[sc].insert(i, j);
            }
        }
        let names: Vec<Option<String>> = self
            .tail_subs
            .iter()
            .map(|&i| {
                self.from
                    .subroutine_names
                    .get(usize::from(i))
                    .cloned()
                    .flatten()
            })
            .collect();
        for n in names {
            let n = n.map(|n| {
                let mut c = n.clone();
                let mut k = 1;
                while self
                    .to
                    .subroutine_names
                    .iter()
                    .any(|m| m.as_ref() == Some(&c))
                {
                    c = format!("{n}_{k}");
                    k += 1;
                }
                c
            });
            self.to.subroutine_names.push(n);
        }
        Ok(())
    }

    /// `base`, or `base_1`, `base_2`, ...: a name no variable of the scope
    /// has in the mode.
    fn unique(&self, sc: usize, base: &str) -> String {
        let taken = |n: &str| {
            Self::names(&self.to, sc)
                .iter()
                .any(|m| m.as_deref() == Some(n))
        };
        if !taken(base) {
            return base.to_string();
        }
        (1..)
            .map(|k| format!("{base}_{k}"))
            .find(|n| !taken(n))
            .expect("names are not exhausted")
    }

    // ------------------------------------------------------------- copying

    fn var(&self, sc: usize, i: u16) -> VarIdx {
        VarIdx(self.map[sc][&i])
    }

    fn sub(&self, i: u8) -> SubIdx {
        SubIdx(self.sub_target(i).expect("planned"))
    }

    fn expr(&mut self, e: ExprId) -> ExprId {
        if let Some(&x) = self.exprs.get(&e.0) {
            return x;
        }
        let new = match self.from.expr(e).clone() {
            Expr::Value(v, args) => {
                let args: Box<[ExprId]> = args.iter().map(|&a| self.expr(a)).collect();
                Expr::Value(v, args)
            }
            Expr::Global(v) => Expr::Global(self.var(0, v.0)),
            Expr::Player(p, v) => {
                let p = self.expr(p);
                Expr::Player(p, self.var(1, v.0))
            }
            Expr::VarRef(sc, v) => Expr::VarRef(sc, self.var(scope_ix(sc), v.0)),
            Expr::SubRef(SubIdx(i)) => Expr::SubRef(self.sub(i)),
            x @ (Expr::Num(_) | Expr::Literal(..) | Expr::Text(_)) => x,
        };
        let id = self.to.add(new);
        self.exprs.insert(e.0, id);
        id
    }

    fn src(&mut self, s: Src) -> Src {
        let Some(i) = s.index() else {
            return Src::NONE;
        };
        if let Some(&x) = self.origins.get(&(i as u32)) {
            return x;
        }
        let o = self.from.origins[i];
        let parent = self.src(o.parent);
        let new = self.to.origin(o.span, parent);
        self.origins.insert(i as u32, new);
        new
    }

    fn block(&mut self, b: &[Stmt]) -> Vec<Stmt> {
        b.iter().map(|s| self.stmt(s)).collect()
    }

    fn stmt(&mut self, s: &Stmt) -> Stmt {
        match s {
            Stmt::Action {
                id,
                args,
                disabled,
                comment,
                src,
            } => Stmt::Action {
                id: *id,
                args: args.iter().map(|&a| self.expr(a)).collect(),
                disabled: *disabled,
                comment: comment.clone(),
                src: self.src(*src),
            },
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                src,
            } => Stmt::If {
                cond: self.expr(*cond),
                then: self.block(then),
                elifs: elifs
                    .iter()
                    .map(|(c, b)| (self.expr(*c), self.block(b)))
                    .collect(),
                els: els.as_ref().map(|b| self.block(b)),
                src: self.src(*src),
            },
            Stmt::While { cond, body, src } => Stmt::While {
                cond: self.expr(*cond),
                body: self.block(body),
                src: self.src(*src),
            },
            Stmt::For {
                player,
                var,
                start,
                stop,
                step,
                body,
                src,
            } => {
                let sc = usize::from(player.is_some());
                Stmt::For {
                    player: player.map(|p| self.expr(p)),
                    var: self.var(sc, var.0),
                    start: self.expr(*start),
                    stop: self.expr(*stop),
                    step: self.expr(*step),
                    body: self.block(body),
                    src: self.src(*src),
                }
            }
        }
    }
}

/// Whether `s` names a subroutine (calls or starts one).
fn calls(p: &Program, s: &Stmt) -> bool {
    fn expr(p: &Program, e: ExprId) -> bool {
        match p.expr(e) {
            Expr::SubRef(_) => true,
            Expr::Value(_, args) => args.iter().any(|&a| expr(p, a)),
            Expr::Player(x, _) => expr(p, *x),
            _ => false,
        }
    }
    let block = |b: &[Stmt]| b.iter().any(|x| calls(p, x));
    match s {
        Stmt::Action { args, .. } => args.iter().any(|&a| expr(p, a)),
        Stmt::If {
            cond,
            then,
            elifs,
            els,
            ..
        } => {
            expr(p, *cond)
                || block(then)
                || elifs.iter().any(|(c, b)| expr(p, *c) || block(b))
                || els.as_deref().is_some_and(block)
        }
        Stmt::While { cond, body, .. } => expr(p, *cond) || block(body),
        Stmt::For {
            start,
            stop,
            step,
            body,
            ..
        } => expr(p, *start) || expr(p, *stop) || expr(p, *step) || block(body),
    }
}

/// `1 subroutine`, `2 subroutines`.
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// The variable `s` sets as a whole or in part, by scope and slot.
fn target_in(p: &Program, s: &Stmt) -> Option<(usize, u16)> {
    let Stmt::Action { args, .. } = s else {
        return None;
    };
    // `Set Global Variable(var, value)`, `Set Player Variable(player, var, value)`.
    args.iter().take(2).find_map(|&a| match p.expr(a) {
        Expr::VarRef(sc, v) => Some((scope_ix(*sc), v.0)),
        _ => None,
    })
}

/// Whether `s` sets a whole variable to `Empty Array`.
fn is_empty_array(p: &Program, s: &Stmt) -> bool {
    let sp = Special::get();
    matches!(s, Stmt::Action { id, args, .. }
        if [sp.set_global_var, sp.set_player_var].contains(id)
            && args.last().is_some_and(|&v| matches!(p.expr(v), Expr::Value(f, _) if *f == sp.empty_array)))
}
