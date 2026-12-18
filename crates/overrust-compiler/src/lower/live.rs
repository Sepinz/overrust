//! Arguments the game keeps evaluating (C1).
//!
//! A HUD text, an effect, a chase or a `wait_until` condition is evaluated
//! again and again after its action runs, so its arguments must stay
//! expressions that read the current values. Two things serve that:
//!
//! * An inlined function in such an argument whose body can be written as
//!   one expression is lowered as one: `if c { return a; } b`,
//!   `return match o { .. };`, `let` of a pure value, `if`/`else` and
//!   `match`/`if let` tails become nested `If-Then-Else`, and the
//!   parameters are read in place (substituted), never copied to a
//!   variable. A random argument read twice is still drawn once into a
//!   variable, as everywhere.
//! * Where the value still needs actions before the action that holds it
//!   (a subroutine, a loop, a call with side effects), the lowering stays
//!   as it was and W0114 says the argument is computed once and will not
//!   update. `evaluate_once(..)`, a re-evaluation option that leaves the
//!   argument out and `#[allow(W0114)]` keep it quiet.

use super::Lowerer;
use super::structs::Val;
use crate::types::Type;
use overrust_catalog::{Func, catalog};
use overrust_syntax::ast::{Block, Else, ExprKind, MatchExprArm, Stmt, StmtKind};
use overrust_syntax::{DiagExt, Span};
use overrust_workshop::{Expr, ExprId};

/// The warning for an argument that is computed once.
pub(crate) const FROZEN: &str = "W0114";

/// Actions with a re-evaluation option that is not a creation's: the parts
/// of the option's Workshop spelling and the parameters each covers.
/// (Creations are read from the simulator's table, `sim/reeval.rs`.)
type Part = (&'static str, &'static [&'static str]);
const OPTIONS: &[(&str, &[Part])] = &[
    (
        // A HUD option: its sort order and colours are not this action's.
        "set_objective_description",
        &[
            ("Visible To", &["visible_to"]),
            ("String", &["header"]),
            ("Sort Order", &[]),
            ("Color", &[]),
        ],
    ),
    (
        "chase_global_var_at_rate",
        &[("Destination", &["destination"]), ("Rate", &["rate"])],
    ),
    (
        "chase_player_var_at_rate",
        &[("Destination", &["destination"]), ("Rate", &["rate"])],
    ),
    (
        "chase_global_var_over_time",
        &[
            ("Destination", &["destination"]),
            ("Duration", &["duration"]),
        ],
    ),
    (
        "chase_player_var_over_time",
        &[
            ("Destination", &["destination"]),
            ("Duration", &["duration"]),
        ],
    ),
    (
        "start_facing",
        &[("Direction", &["direction"]), ("Turn Rate", &["turn_rate"])],
    ),
    (
        "start_accelerating",
        &[
            ("Direction", &["direction"]),
            ("Rate", &["rate"]),
            ("Max Speed", &["max_speed"]),
        ],
    ),
    (
        "start_throttle_in_direction",
        &[("Direction", &["direction"]), ("Magnitude", &["magnitude"])],
    ),
    (
        "start_damage_modification",
        &[
            ("Receivers", &["receivers"]),
            ("Damagers", &["damagers"]),
            ("Damage Percent", &["damage_percent"]),
        ],
    ),
    (
        "start_healing_modification",
        &[
            ("Receivers", &["receivers"]),
            ("Healers", &["healers"]),
            ("Healing Percent", &["healing_percent"]),
        ],
    ),
    (
        "start_assist",
        &[("Assisters", &["assisters"]), ("Targets", &["targets"])],
    ),
    (
        "create_projectile_effect",
        &[
            ("Visible To", &["visible_to"]),
            ("Friendly To", &["friendly_to"]),
            ("Position", &["position"]),
            ("Direction", &["direction"]),
            ("Size", &["oversize"]),
        ],
    ),
];

/// Actions whose `reevaluation` is a `Bool`: what `True` re-evaluates.
const SWITCHES: &[(&str, &[&str])] = &[
    ("add_health_pool_to_player", &["max_health"]),
    ("start_forcing_player_position", &["position"]),
    ("start_scaling_player", &["scale"]),
    ("start_scaling_barriers", &["scale"]),
    ("start_modifying_hero_voice_lines", &["pitch_scalar"]),
];

/// Whether the arguments of action `f` are kept live (see `live_args`).
pub(crate) fn keeps_live(f: &Func) -> bool {
    f.reevaluates() || f.ident == "wait_until"
}

/// For each parameter of live action `f`, whether the game evaluates it
/// again after the action runs, given the arguments `args` (by parameter;
/// a re-evaluation option that is not a constant counts as every part).
/// Without an option: `wait_until` its condition (the catalog's
/// `continue_condition`), and nothing for any other action (see below).
pub(crate) fn reevaluated(
    b: &overrust_workshop::build::Builder,
    f: &Func,
    args: &[ExprId],
) -> Vec<bool> {
    let n = f.params.len();
    let idx = |name: &str| f.params.iter().position(|p| p.name == name);
    let opt = idx("reevaluation");
    let mut out = vec![false; n];
    if f.ident == "wait_until" {
        if let Some(i) = idx("continue_condition") {
            out[i] = true;
        }
        return out;
    }
    let option = opt.and_then(|i| args.get(i)).map(|&e| b.get(e));
    // A `Bool` option.
    if let Some(&(_, ps)) = SWITCHES.iter().find(|s| s.0 == f.ident) {
        let off = matches!(option, Some(Expr::Value(v, a))
            if a.is_empty() && catalog().value(*v).ident == "false");
        for p in ps {
            if let Some(i) = idx(p) {
                out[i] = !off;
            }
        }
        return out;
    }
    let wname = match option {
        Some(Expr::Literal(en, v)) => Some(catalog().enum_(*en).variants[usize::from(*v)].wname),
        _ => None,
    };
    // A creation: the simulator's table of parts.
    if let Some(id) = catalog().action_by_ident(f.ident)
        && let Some(c) = overrust_workshop::sim::reeval::creation(id)
    {
        let bits = wname
            .and_then(overrust_workshop::sim::reeval::parts)
            .unwrap_or(u32::MAX);
        for (bit, ps) in c.parts {
            if bits & bit != 0 {
                for &p in ps.iter() {
                    out[p] = true;
                }
            }
        }
        return out;
    }
    if let Some(&(_, parts)) = OPTIONS.iter().find(|o| o.0 == f.ident) {
        let named = wname.and_then(|w| option_parts(parts, w));
        for (k, (_, ps)) in parts.iter().enumerate() {
            if named.as_ref().is_none_or(|on| on[k]) {
                for p in ps.iter() {
                    if let Some(i) = idx(p) {
                        out[i] = true;
                    }
                }
            }
        }
        return out;
    }
    // No option. Neither the catalog nor the simulator's table says that
    // any of these goes on evaluating an argument, so none is reported:
    // `create_projectile` and `create_homing_projectile` (fired once),
    // `start_damage_over_time`, `start_heal_over_time`,
    // `start_forcing_throttle`, `start_transforming_throttle`,
    // `start_camera`, `start_holding_button`, `start_forcing_dummy_bot_name`,
    // `start_forcing_player_to_be_hero`, `start_forcing_spawn_room`,
    // `start_forcing_player_outlines` and `start_game_mode`. Their
    // arguments are still lowered as live reads (`keeps_live`); only the
    // warning waits for a measurement.
    out
}

/// Which of `parts` an option spelled `wname` names (`None` for one with
/// a part not known here, or `"None"`: nothing).
fn option_parts(parts: &[Part], wname: &str) -> Option<Vec<bool>> {
    let mut on = vec![false; parts.len()];
    if wname == "None" {
        return Some(on);
    }
    let mut rest = wname.trim();
    while !rest.is_empty() {
        // The longest part that starts here (`Turn Rate` before `Rate`).
        let (k, name) = parts
            .iter()
            .enumerate()
            .filter(|(_, (n, _))| {
                rest.starts_with(n) && rest[n.len()..].chars().next().is_none_or(|c| c == ' ')
            })
            .max_by_key(|(_, (n, _))| n.len())
            .map(|(k, (n, _))| (k, *n))?;
        on[k] = true;
        rest = rest[name.len()..].trim_start();
        rest = rest.strip_prefix("and ").unwrap_or(rest).trim_start();
    }
    Some(on)
}

/// Whether a function body can be written as one expression: `let`s of a
/// value and `if c { return v; }` early returns, then a value (`v`,
/// `return v;`, an `if`/`else` of such bodies, an `if let` or a `match`
/// whose arms are each one value).
pub(crate) fn expressible(body: &Block) -> bool {
    value_block(&body.stmts)
}

fn value_block(stmts: &[Stmt]) -> bool {
    let Some((last, init)) = stmts.split_last() else {
        return false;
    };
    init.iter().all(prefix) && tail(last)
}

/// A statement before the value: a `let` with a value, or an `if` without
/// `else` whose block always returns a value.
fn prefix(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Let { init: Some(_), .. } => true,
        StmtKind::If {
            then,
            els: None,
            bind: None,
            pat: None,
            ..
        } => returns_block(&then.stmts),
        _ => false,
    }
}

/// The statement that gives the value.
fn tail(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Expr(_) | StmtKind::Return(Some(_)) => true,
        StmtKind::If {
            then,
            els: Some(els),
            bind: None,
            pat: None,
            ..
        } => {
            value_block(&then.stmts)
                && match els {
                    Else::Block(b) => value_block(&b.stmts),
                    Else::If(inner) => tail(inner),
                }
        }
        StmtKind::If {
            then,
            els: Some(Else::Block(b)),
            ..
        } => one_value(then).is_some() && one_value(b).is_some(),
        StmtKind::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|a| one_value(&a.body).is_some())
        }
        _ => false,
    }
}

/// A block that always returns a value: a [`value_block`] whose values are
/// all `return`s.
fn returns_block(stmts: &[Stmt]) -> bool {
    let Some((last, init)) = stmts.split_last() else {
        return false;
    };
    init.iter().all(prefix)
        && match &last.kind {
            StmtKind::Return(Some(_)) => true,
            StmtKind::If {
                then,
                els: Some(els),
                bind: None,
                pat: None,
                ..
            } => {
                returns_block(&then.stmts)
                    && match els {
                        Else::Block(b) => returns_block(&b.stmts),
                        Else::If(inner) => returns_block(std::slice::from_ref(&**inner)),
                    }
            }
            _ => false,
        }
}

/// The value of a block that is one value (`{ v }` or `{ return v; }`).
fn one_value(b: &Block) -> Option<overrust_syntax::ast::ExprId> {
    match b.stmts.as_slice() {
        [s] => match s.kind {
            StmtKind::Expr(e) | StmtKind::Return(Some(e)) => Some(e),
            _ => None,
        },
        _ => None,
    }
}

impl Lowerer<'_> {
    /// Whether inlining `fi` in a live argument, as [`expressible`] lets
    /// it be, may still run actions first: it is a subroutine, a body that
    /// is not one expression, a `?`, or a call to such a function.
    pub(crate) fn live_emits(&self, fi: usize) -> bool {
        self.live_emits_in(fi, &mut Vec::new())
    }

    fn live_emits_in(&self, fi: usize, seen: &mut Vec<usize>) -> bool {
        if seen.contains(&fi) || self.fns[fi].sub.is_some() || self.calls_own_closure(fi) {
            return true;
        }
        let Some(f) = self.decl_of(fi) else {
            return true;
        };
        let expression = f.body.stmts.len() == 1
            && (matches!(f.body.stmts[0].kind, StmtKind::Expr(_))
                || super::call::is_value_tail(&f.body.stmts[0]));
        if f.ret.is_none() || !(expression || expressible(&f.body)) {
            return true;
        }
        seen.push(fi);
        let emits = self.block_any(&f.body, &mut |l, e| {
            matches!(l.ast.expr(e).kind, ExprKind::Try(_))
                || l.callee_of(e)
                    .is_some_and(|g| l.live_emits_in(g, &mut seen.clone()))
        });
        seen.pop();
        emits
    }

    /// The value of an [`expressible`] body, lowered as one expression.
    pub(crate) fn live_body(&mut self, stmts: &[Stmt], ret: Option<Type>) -> Val {
        match stmts {
            [] => Val::S(self.b.null(), Type::ERROR),
            [last] => self.live_tail(last, ret),
            [first, rest @ ..] => {
                let at = self.origin_at(first.span);
                let outer = std::mem::replace(&mut self.cur_src, at);
                let v = match &first.kind {
                    StmtKind::Let {
                        name,
                        ty,
                        init: Some(init),
                        ..
                    } => {
                        let declared = ty.as_ref().map(|t| self.resolve_type(t));
                        let v = self.val(*init, declared);
                        if let Some(t) = declared {
                            self.check_val(t, &v, first.span);
                        }
                        self.push_scope();
                        self.bind_live(*name, v, declared, rest);
                        let r = self.live_body(rest, ret);
                        self.pop_scope();
                        r
                    }
                    StmtKind::If { cond, then, .. } => {
                        let (c, ct) = self.expr(*cond, Some(Type::BOOL));
                        self.expect_bool(ct, self.span_of(*cond));
                        let m = self.mark();
                        self.push_scope();
                        let a = self.live_body(&then.stmts, ret);
                        self.pop_scope();
                        let then_stmts = self.take_since(&m);
                        let b = self.live_body(rest, ret);
                        let else_stmts = self.take_since(&m);
                        self.live_choice(m, c, (then_stmts, a), (else_stmts, b), ret, first.span)
                    }
                    _ => unreachable!("checked by expressible"),
                };
                self.cur_src = outer;
                v
            }
        }
    }

    /// The statement that gives an [`expressible`] body's value.
    fn live_tail(&mut self, s: &Stmt, ret: Option<Type>) -> Val {
        let at = self.origin_at(s.span);
        let outer = std::mem::replace(&mut self.cur_src, at);
        let agg = ret.is_some_and(|t| t.is_struct());
        let v = match &s.kind {
            StmtKind::Expr(e) | StmtKind::Return(Some(e)) => {
                let v = self.val(*e, ret);
                if let Some(t) = ret {
                    self.check_val(t, &v, self.span_of(*e));
                }
                v
            }
            StmtKind::If {
                cond,
                then,
                els: Some(els),
                bind: None,
                pat: None,
            } => {
                let (c, ct) = self.expr(*cond, Some(Type::BOOL));
                self.expect_bool(ct, self.span_of(*cond));
                let m = self.mark();
                self.push_scope();
                let a = self.live_body(&then.stmts, ret);
                self.pop_scope();
                let then_stmts = self.take_since(&m);
                self.push_scope();
                let b = match els {
                    Else::Block(b) => self.live_body(&b.stmts, ret),
                    Else::If(inner) => self.live_tail(inner, ret),
                };
                self.pop_scope();
                let else_stmts = self.take_since(&m);
                self.live_choice(m, c, (then_stmts, a), (else_stmts, b), ret, s.span)
            }
            // A `match` or an `if let` does not produce a struct value in
            // this release (E0335, as in an expression).
            StmtKind::Match { .. } if agg => self.refuse_struct_tail(
                s,
                "a `match` cannot produce a struct value yet",
                "use `if` / `else`, or a `match` statement that assigns a variable",
            ),
            StmtKind::If { .. } if agg => self.refuse_struct_tail(
                s,
                "an `if let` cannot produce a struct value yet",
                "use an `if let` statement that assigns a variable",
            ),
            StmtKind::If {
                cond,
                then,
                els: Some(Else::Block(b)),
                bind,
                pat,
            } => {
                let (Some(t), Some(e)) = (one_value(then), one_value(b)) else {
                    unreachable!("checked by expressible")
                };
                let (v, ty) = match (bind, pat) {
                    (Some(name), _) => self.if_let_value(*name, *cond, t, e, ret, s.span),
                    (None, Some(p)) => self.enum_if_let_value(*p, *cond, t, e, ret, s.span),
                    (None, None) => unreachable!("an if without a pattern is matched above"),
                };
                Val::S(v, ty)
            }
            StmtKind::Match { scrutinee, arms } => {
                let arms: Vec<MatchExprArm> = arms
                    .iter()
                    .map(|a| MatchExprArm {
                        patterns: a.patterns.clone(),
                        wildcard: a.wildcard,
                        value: one_value(&a.body).expect("checked by expressible"),
                        span: a.span,
                    })
                    .collect();
                let (v, ty) = self.match_value(*scrutinee, &arms, ret, s.span);
                Val::S(v, ty)
            }
            _ => unreachable!("checked by expressible"),
        };
        self.cur_src = outer;
        v
    }

    /// E0335 for a tail `s` that would give a struct through a `match` or
    /// an `if let`. It is not lowered, so the names it reads are counted
    /// as read: an unused-variable warning (W0108) would be false.
    fn refuse_struct_tail(&mut self, s: &Stmt, msg: &str, help: &str) -> Val {
        self.err("E0335", msg, s.span).with_help(help);
        let mut names = Vec::new();
        self.stmts_any(std::slice::from_ref(s), &mut |l, e| {
            match &l.ast.expr(e).kind {
                ExprKind::Name(i) => names.push(i.sym),
                ExprKind::Path(segs) if segs.len() == 1 => names.push(segs[0].sym),
                _ => {}
            }
            false
        });
        for n in names {
            if let Some((_, decl)) = self.lookup_decl(n) {
                self.read_decls.extend(decl);
            }
        }
        Val::S(self.b.null(), Type::ERROR)
    }

    /// `c ? a : b` for values of an [`expressible`] body (field by field
    /// for a struct); a branch's statements run only when it is taken.
    fn live_choice(
        &mut self,
        m: super::order::Mark,
        c: ExprId,
        a: (Vec<overrust_workshop::Stmt>, Val),
        b: (Vec<overrust_workshop::Stmt>, Val),
        ret: Option<Type>,
        span: Span,
    ) -> Val {
        let ty = match ret {
            Some(t) => t,
            None => {
                let (at, bt) = (a.1.ty(), b.1.ty());
                self.unify(at, bt, span)
            }
        };
        match (a.1, b.1) {
            (Val::S(x, _), Val::S(y, _)) => {
                Val::S(self.branch_value(m, vec![(c, a.0, x)], (b.0, y), ty), ty)
            }
            (Val::A(_, xl), Val::A(_, yl)) if xl.len() == yl.len() => {
                Val::A(ty, self.branch_leaves(m, c, (a.0, xl), (b.0, yl)))
            }
            // The branches disagree: an error was reported for one.
            _ => Val::S(self.b.null(), Type::ERROR),
        }
    }

    /// Binds `let name = v` in an [`expressible`] body: in place, as a
    /// parameter is, unless [`Self::live_copies`] says a part must be
    /// computed once (then that part is drawn into a local, and W0114 says
    /// the argument does not update).
    fn bind_live(
        &mut self,
        name: overrust_syntax::ast::Ident,
        v: Val,
        declared: Option<Type>,
        rest: &[Stmt],
    ) {
        match v {
            Val::S(e, t) => {
                let ty = declared.unwrap_or(t);
                let reads = self.uses(rest, name.sym).whole;
                if self.must_copy(e, reads, true) {
                    let l = self.new_local(name.sym, ty);
                    self.write_local(l, e);
                    self.bind_at(name, super::Binding::Local(l), false);
                } else {
                    self.bind_value(name, e, ty, false);
                }
            }
            Val::A(t, leaves) => {
                let ty = declared.unwrap_or(t);
                let leaves = self.live_copies(name.sym, rest, ty, leaves, true);
                let a = self.new_agg(ty, leaves, true);
                self.bind_at(name, super::Binding::Agg(a), false);
            }
        }
    }

    /// Whether a value read `reads` times where it is substituted must be
    /// computed once into a local instead: a random value read more than
    /// once (each read would draw again), and, where `budget` holds (the
    /// lets and parameters of an [`expressible`] body in a live argument),
    /// any value that is not a plain read read more than once, so that
    /// substitution never multiplies a computation (ADV-4).
    pub(crate) fn must_copy(&self, e: ExprId, reads: usize, budget: bool) -> bool {
        reads > 1 && (crate::opt::nondeterministic(&self.b, e) || (budget && !self.plain(e)))
    }

    /// The leaves of a struct `name` bound in place for a body `stmts`,
    /// with each leaf that [`Self::must_copy`] picks (by the reads of its
    /// field) drawn once into a local.
    pub(crate) fn live_copies(
        &mut self,
        name: overrust_syntax::Sym,
        stmts: &[Stmt],
        ty: Type,
        leaves: Vec<super::structs::Leaf>,
        budget: bool,
    ) -> Vec<super::structs::Leaf> {
        use super::structs::Leaf;
        let uses = self.uses(stmts, name);
        let paths = self.leaf_paths(ty);
        let mut out = Vec::with_capacity(leaves.len());
        for (k, l) in leaves.into_iter().enumerate() {
            let field = paths.get(k).and_then(|p| p.0.first().copied());
            let reads = uses.whole + field.map_or(0, |f| uses.field(f));
            let copy = match &l {
                Leaf::V(e, _) => self.must_copy(*e, reads, budget),
                Leaf::P(p) => p.index.is_some_and(|i| self.must_copy(i, reads, budget)),
            };
            if !copy {
                out.push(l);
                continue;
            }
            let t = self.leaf_ty(&l);
            let v = self.leaf_read(&l);
            let id = self.new_local(name, t);
            self.write_local(id, v);
            out.push(Leaf::P(super::stmt::Place {
                base: super::stmt::PlaceBase::Local(id),
                index: None,
                ty: t,
            }));
        }
        out
    }

    /// Whether `e` is a plain read: a constant, a variable (of a plain
    /// player), or a value with no arguments that is not random. Reading
    /// it again costs no more than reading a copy of it.
    pub(crate) fn plain(&self, e: ExprId) -> bool {
        match self.b.get(e) {
            Expr::Global(_) => true,
            Expr::Player(p, _) => self.plain(*p),
            Expr::Value(_, args) if args.is_empty() => !crate::opt::nondeterministic(&self.b, e),
            _ => crate::opt::is_constant(&self.b, e),
        }
    }

    /// How often `stmts` read `name` once substituted: `name.f` counts
    /// for field `f`, any other read for every field. A `match` or
    /// `if let` on `name` reads it once per arm test and again for what
    /// it binds, so it counts as many reads. Shadowing is not followed:
    /// a shadowed name counts too, which only makes copies likelier.
    pub(crate) fn uses(&self, stmts: &[Stmt], name: overrust_syntax::Sym) -> Uses {
        let mut u = Uses::default();
        let is_name = |l: &Self, e: overrust_syntax::ast::ExprId| match &l.ast.expr(e).kind {
            ExprKind::Name(i) => i.sym == name,
            ExprKind::Path(segs) => segs.len() == 1 && segs[0].sym == name,
            ExprKind::Paren(x) => {
                matches!(&l.ast.expr(*x).kind, ExprKind::Name(i) if i.sym == name)
            }
            _ => false,
        };
        self.stmts_any(stmts, &mut |l, e| {
            match &l.ast.expr(e).kind {
                ExprKind::Field { base, field } if is_name(l, *base) => {
                    // Its base is visited next and counted as a whole read.
                    u.whole = u.whole.wrapping_sub(1);
                    u.add_field(field.sym);
                }
                ExprKind::Match { scrutinee, arms } if is_name(l, *scrutinee) => {
                    u.whole += arms.len() + 1;
                }
                _ if is_name(l, e) => u.whole = u.whole.wrapping_add(1),
                _ => {}
            }
            false
        });
        self.stmt_scrutinees(stmts, &mut |l, e, arms| {
            if is_name(l, e) {
                u.whole += arms + 1;
            }
        });
        u
    }

    /// Calls `f` with the scrutinee of every `match` and `if let`
    /// statement in `stmts`, and its number of arms.
    fn stmt_scrutinees(
        &self,
        stmts: &[Stmt],
        f: &mut dyn FnMut(&Self, overrust_syntax::ast::ExprId, usize),
    ) {
        for s in stmts {
            match &s.kind {
                StmtKind::Match { scrutinee, arms } => {
                    f(self, *scrutinee, arms.len());
                    for a in arms {
                        self.stmt_scrutinees(&a.body.stmts, f);
                    }
                }
                StmtKind::If {
                    cond,
                    then,
                    els,
                    bind,
                    pat,
                } => {
                    if bind.is_some() || pat.is_some() {
                        f(self, *cond, 2);
                    }
                    self.stmt_scrutinees(&then.stmts, f);
                    match els {
                        Some(Else::Block(b)) => self.stmt_scrutinees(&b.stmts, f),
                        Some(Else::If(inner)) => {
                            self.stmt_scrutinees(std::slice::from_ref(&**inner), f)
                        }
                        None => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether the value `e` of a live argument reads a variable that the
    /// statements `stmts`, run before its action, write: it is computed
    /// once and will not update. What `evaluate_once(..)` holds is not
    /// counted: the author asked for one value there.
    /// Only the compiler's own variables count (locals, temporaries, a
    /// subroutine's parameters and result): a variable the program
    /// declares stays a live read whatever wrote it first.
    pub(crate) fn frozen_by(&self, e: ExprId, stmts: &[overrust_workshop::Stmt]) -> bool {
        use overrust_workshop::VarScope;
        let written: Vec<_> = self
            .vars_written(stmts)
            .into_iter()
            .filter(|&(scope, v)| {
                let declared = match scope {
                    VarScope::Global => &self.globals,
                    VarScope::Player => &self.players,
                };
                !declared.iter().any(|d| d.idx == v)
            })
            .collect();
        self.reads_any(e, &written)
    }

    fn reads_any(
        &self,
        e: ExprId,
        vars: &[(overrust_workshop::VarScope, overrust_workshop::VarIdx)],
    ) -> bool {
        use overrust_workshop::VarScope;
        match self.b.get(e) {
            Expr::Global(v) => vars.contains(&(VarScope::Global, *v)),
            Expr::Player(p, v) => {
                vars.contains(&(VarScope::Player, *v)) || self.reads_any(*p, vars)
            }
            Expr::Value(v, args) => {
                catalog().value(*v).ident != "evaluate_once"
                    && args.iter().any(|&a| self.reads_any(a, vars))
            }
            _ => false,
        }
    }

    /// W0114 for the arguments of live action `f` (by parameter, with
    /// their source spans) whose values `frozen` found computed once,
    /// where the game re-evaluates that parameter.
    pub(crate) fn warn_frozen(&mut self, f: &Func, out: &[ExprId], frozen: &[(usize, Span)]) {
        if frozen.is_empty() {
            return;
        }
        let live = reevaluated(&self.b, f, out);
        for &(i, span) in frozen {
            if !live.get(i).copied().unwrap_or(false) || self.allowed(FROZEN, span) {
                continue;
            }
            let p = f.params[i].name;
            self.warn(
                FROZEN,
                format!(
                    "the `{p}` argument of `{}` uses a value computed once, when the action runs: it will not update",
                    f.ident
                ),
                span,
            )
            .with_note(format!(
                "the game keeps evaluating `{p}`, but its value needs actions that run before `{}` (a subroutine, a loop, a `let mut`, a call that changes a variable), so it reads what they computed then",
                f.ident
            ))
            .with_help("compute it into a variable that a rule keeps up to date, or write it as an expression (a function whose body is one `if`/`match` value); wrap it in `evaluate_once(..)` if one value is meant");
        }
    }

    /// Whether the scrutinee `e` of a `match` or `if let` may be copied
    /// into a local, to be computed once rather than once per arm: not in
    /// a condition or a closure (no statement can run there), nor in an
    /// argument the game keeps evaluating, where the copy would freeze it,
    /// unless it is random (each arm would draw its own value; the copy
    /// then makes W0114 say it does not update).
    pub(crate) fn may_copy_scrutinee(&self, e: ExprId) -> bool {
        !self.in_condition
            && self.lambda_depth == 0
            && (self.live_args == 0 || crate::opt::nondeterministic(&self.b, e))
    }

    /// Whether `#[allow(code)]` on an item holding `span` silences it.
    fn allowed(&self, code: &str, span: Span) -> bool {
        self.allows
            .iter()
            .any(|&(sp, c)| c == code && sp.lo <= span.lo && span.lo < sp.hi)
    }
}

/// The reads [`Lowerer::uses`] counts.
#[derive(Default)]
pub(crate) struct Uses {
    /// Reads of the whole value (every field).
    pub(crate) whole: usize,
    /// Reads of one field, by its name.
    fields: Vec<(overrust_syntax::Sym, usize)>,
}

impl Uses {
    fn add_field(&mut self, f: overrust_syntax::Sym) {
        match self.fields.iter_mut().find(|x| x.0 == f) {
            Some(x) => x.1 += 1,
            None => self.fields.push((f, 1)),
        }
    }

    pub(crate) fn field(&self, f: overrust_syntax::Sym) -> usize {
        self.fields.iter().find(|x| x.0 == f).map_or(0, |x| x.1)
    }
}
