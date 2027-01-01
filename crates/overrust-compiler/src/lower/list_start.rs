//! The start of a list declared without a value.
//!
//! A variable starts at 0 in the Workshop, not as an array: 5 appended to one
//! never set makes `[0, 5]` (E34, read in game 2026-12-31). A `global xs:
//! [Number];` is an empty list in the source, so it is set to `Empty Array`
//! at the start, before the initial values the program gives.
//!
//! Only where the 0 could show: counting a 0 gives 0, reading an element of
//! it gives 0, and a write at an index or of the whole variable leaves
//! nothing of it, so a list used in no other way is left as it is. Nor where
//! the same rule assigned the whole list before: it holds that value then.

use super::{INIT_GLOBALS, INIT_PLAYERS, ItemRef, Lowerer, action};
use crate::types::Type;
use overrust_syntax::Span;
use overrust_syntax::ast::ItemKind;
use overrust_syntax::intern::FxBuild;
use overrust_workshop::graph::Memo;
use overrust_workshop::ir::{Expr, ExprId, Program, Rule, Stmt, VarScope};
use overrust_workshop::special::Special;
use std::collections::HashSet;

type Var = (VarScope, u16);

/// The lists whose value, if it were 0, could be told from an empty array.
#[derive(Default)]
struct Shown {
    lists: HashSet<Var, FxBuild>,
    vars: HashSet<Var, FxBuild>,
    /// Lists assigned as a whole by a statement that ran before the one looked
    /// at, whichever way the rule went: they no longer hold the 0 they
    /// started as. Of a player's, the event player's only.
    set: Vec<Var>,
    /// The rule can jump over statements, so none is known to have run.
    jumps: bool,
    been: Memo<ExprId>,
}

impl Shown {
    fn rule(&mut self, p: &Program, r: &Rule) {
        self.jumps = jumps(&r.actions);
        r.conditions.iter().for_each(|&c| self.value(p, c));
        self.body(p, &r.actions);
    }

    /// The statements of one block; what it assigns is known to its end only.
    fn body(&mut self, p: &Program, stmts: &[Stmt]) {
        let before = self.set.len();
        for s in stmts {
            self.stmt(p, s);
        }
        if self.set.len() > before {
            self.set.truncate(before);
            // A value passed over because its list was set is looked at again.
            self.been = Memo::default();
        }
    }

    fn stmt(&mut self, p: &Program, s: &Stmt) {
        match s {
            Stmt::Action { id, args, .. } => {
                let sp = Special::get();
                let modified = [sp.modify_global_var, sp.modify_player_var].contains(id);
                for &a in args.iter() {
                    self.value(p, a);
                }
                let Some(v) = written(p, args) else {
                    return;
                };
                if modified {
                    self.show(v.0, v.1);
                } else if [sp.set_global_var, sp.set_player_var].contains(id)
                    && v.1
                    && !self.jumps
                    && self.lists.contains(&v.0)
                {
                    self.set.push(v.0);
                }
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                self.value(p, *cond);
                self.body(p, then);
                for (c, body) in elifs {
                    self.value(p, *c);
                    self.body(p, body);
                }
                els.iter().for_each(|b| self.body(p, b));
            }
            Stmt::While { cond, body, .. } => {
                self.value(p, *cond);
                self.body(p, body);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                let parts = player.iter().chain([start, stop, step]);
                parts.for_each(|&e| self.value(p, e));
                self.body(p, body);
            }
        }
    }

    /// `v` is used as a whole; `own`: a global, or the event player's.
    fn show(&mut self, v: Var, own: bool) {
        if self.lists.contains(&v) && !(own && self.set.contains(&v)) {
            self.vars.insert(v);
        }
    }

    /// `e` is used as a whole.
    fn value(&mut self, p: &Program, e: ExprId) {
        match p.expr(e) {
            Expr::Global(v) => self.show((VarScope::Global, v.0), true),
            Expr::Player(who, v) => {
                self.show((VarScope::Player, v.0), is_event_player(p, *who));
                self.value(p, *who);
            }
            Expr::Value(f, args) if !args.is_empty() && self.been.enter(e) => {
                let sp = Special::get();
                let same = [sp.count_of, sp.value_in_array, sp.first_of, sp.last_of].contains(f);
                for (i, &a) in args.iter().enumerate() {
                    match p.expr(a) {
                        Expr::Global(_) if same && i == 0 => {}
                        Expr::Player(who, _) if same && i == 0 => self.value(p, *who),
                        _ => self.value(p, a),
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_event_player(p: &Program, e: ExprId) -> bool {
    matches!(p.expr(e), Expr::Value(f, _) if *f == Special::get().event_player)
}

/// The variable an action writes, and whether it is a global or the event
/// player's.
fn written(p: &Program, args: &[ExprId]) -> Option<(Var, bool)> {
    match (p.expr(*args.first()?), args.get(1).map(|&a| p.expr(a))) {
        (Expr::VarRef(VarScope::Global, v), _) => Some(((VarScope::Global, v.0), true)),
        (_, Some(Expr::VarRef(VarScope::Player, v))) => {
            Some(((VarScope::Player, v.0), is_event_player(p, args[0])))
        }
        _ => None,
    }
}

/// Whether `Skip` or `Skip If` is among the statements.
fn jumps(stmts: &[Stmt]) -> bool {
    let sp = Special::get();
    stmts.iter().any(|s| match s {
        Stmt::Action { id, .. } => [sp.skip, sp.skip_if].contains(id),
        Stmt::If {
            then, elifs, els, ..
        } => {
            jumps(then)
                || elifs.iter().any(|(_, b)| jumps(b))
                || els.as_ref().is_some_and(|b| jumps(b))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => jumps(body),
    })
}

impl Lowerer<'_> {
    /// Sets each list declared without a value to `Empty Array` where a 0
    /// could show, before the program's own initial values.
    pub(crate) fn start_lists(&mut self) {
        let lists = self.lists_without_value();
        if lists.is_empty() {
            return;
        }
        let mut shown = Shown {
            lists: lists.iter().map(|&(.., v)| v).collect(),
            ..Shown::default()
        };
        for r in &self.rules {
            shown.rule(&self.b.prog, r);
        }
        let mut starts = [Vec::new(), Vec::new()];
        for (item, span, (scope, v)) in lists {
            if !shown.vars.contains(&(scope, v)) {
                continue;
            }
            self.cur_item = Some(item);
            let src = self.origin_at(span);
            let var = self
                .b
                .add(Expr::VarRef(scope, overrust_workshop::VarIdx(v)));
            let empty = self.b.value0(self.sp.empty_array);
            let mut set = match scope {
                VarScope::Global => action(self.sp.set_global_var, &[var, empty]),
                VarScope::Player => {
                    let ep = self.b.value0(self.sp.event_player);
                    action(self.sp.set_player_var, &[ep, var, empty])
                }
            };
            set.stamp(src);
            starts[usize::from(scope == VarScope::Player)].push(set);
        }
        self.cur_item = None;
        let [globals, players] = starts;
        self.before_inits(false, players);
        self.before_inits(true, globals);
    }

    /// The variables that hold a list and are declared without a value, in
    /// the order of the source. A packed struct is written whole at the start
    /// (`init_packed_zero`).
    fn lists_without_value(&self) -> Vec<(usize, Span, Var)> {
        let mut out = Vec::new();
        for (at, item) in self.ast.items.iter().enumerate() {
            let (ItemKind::Global(d) | ItemKind::Player(d)) = &item.kind else {
                continue;
            };
            if d.init.is_some() {
                continue;
            }
            let of: Vec<(VarScope, u16, Type)> = match self.item(&d.name) {
                Some(ItemRef::Global(i)) => {
                    let v = &self.globals[*i as usize];
                    vec![(VarScope::Global, v.idx.0, v.ty)]
                }
                Some(ItemRef::Player(i)) => {
                    let v = &self.players[*i as usize];
                    vec![(VarScope::Player, v.idx.0, v.ty)]
                }
                Some(ItemRef::StructVar(k)) if !self.struct_vars[*k as usize].packed => {
                    let sv = &self.struct_vars[*k as usize];
                    let scope = match sv.global {
                        true => VarScope::Global,
                        false => VarScope::Player,
                    };
                    let tys = self.leaf_types(sv.ty);
                    (sv.leaves.iter().zip(tys))
                        .map(|(v, t)| (scope, v.0, t))
                        .collect()
                }
                _ => continue,
            };
            let lists = of.into_iter().filter(|(.., t)| t.depth > 0);
            out.extend(lists.map(|(scope, v, _)| (at, item.span, (scope, v))));
        }
        out
    }

    /// Puts `starts` first in the rule of the globals' or the players' initial
    /// values, which is made if there is none.
    fn before_inits(&mut self, global: bool, starts: Vec<Stmt>) {
        if starts.is_empty() {
            return;
        }
        let name = if global { INIT_GLOBALS } else { INIT_PLAYERS };
        // Both come before every rule of the program, the globals' first.
        let own = (self.rules.iter().take(2)).position(|r| r.origin.is_none() && r.name == name);
        if let Some(at) = own {
            self.rules[at].actions.splice(0..0, starts);
            return;
        }
        let after_globals = !global
            && (self.rules.first()).is_some_and(|r| r.origin.is_none() && r.name == INIT_GLOBALS);
        let rule = self.init_rule(global, starts);
        self.rules.insert(usize::from(after_globals), rule);
        if let Some(n) = &mut self.mode_rules {
            *n += 1;
        }
    }
}
