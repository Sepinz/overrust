//! No array function with a per-element argument inside another's.
//!
//! The game refuses a paste in which `Filtered Array`, `Mapped Array`,
//! `Sorted Array`, `Is True For All` or `Is True For Any` stands inside the
//! per-element argument (the condition, mapping or rank) of another, at any
//! depth: "Cannot nest more than 1 level for some of the values in this
//! script" (sitting of 2026-12-09, `verify/struct-arrays.ow`). A function in
//! the array argument (`Filtered Array(Mapped Array(a, ..), ..)`) is fine
//! and is left alone, but a nest inside an array argument is refused too
//! (probes a1, a2 of 2026-12-10), so a nest is moved wherever it stands;
//! see `docs/qualification/phase2-nesting.md`.
//!
//! This pass runs last, on the final IR, whatever put the nesting there
//! (user code such as `a.any(|x| b.max_by(..) == x)`, struct-array
//! lowering, the optimiser). A per-element argument is evaluated once per
//! element, but a part of it that does not read the element (or its index)
//! has the same value every time, and no value has a side effect or an
//! error (check A5). So that part is evaluated into a temporary global
//! before the statement and read there:
//!
//! ```text
//! Is True For Any(a, b[Last Of(Sorted(..))] == Current Array Element)
//!   =>  _nest0 = b[Last Of(Sorted(..))];
//!       Is True For Any(a, _nest0 == Current Array Element)
//! ```
//!
//! The largest such part is taken, so the temporary replaces the whole
//! subexpression. Temporaries are free global slots, shared by all rules:
//! the assignment is the action just before its reader, so no other rule
//! runs between them.
//!
//! The pass also moves a value whose declared type does not fit the place it
//! stands in (`abs(vector as Number)` writes `Absolute Value(Vector(..))`,
//! which the game's import refuses; a variable has no declared type) into a
//! temporary the same way, and refuses (E0536) where it cannot.
//!
//! What cannot be moved is an error (E0535), never refused output:
//!
//! * an inner function that reads the outer element (or index) in its
//!   array argument: the Workshop's `Current Array Element` is always the
//!   innermost, and such a function cannot be moved out of the outer;
//! * an inner function that draws a random value: each element would draw
//!   its own, a temporary one for all;
//! * a place no action can come before, or that is evaluated again and
//!   again: a rule condition, a `while` condition, `Wait Until`, a `for`
//!   header, and the arguments of HUDs, effects and other actions that keep
//!   re-evaluating them (a temporary would be read after other rules have
//!   reused it);
//! * a rule whose `Skip` counts actions: inserting one would move where it
//!   lands;
//! * no free global slot.

use crate::hoist::{random_values, reads_local};
use crate::types::Type;
use overrust_catalog::{ActionId, ValueId, catalog};
use overrust_syntax::{Diagnostic, Diagnostics, FxHashMap, Span};
use overrust_workshop::check::{NestScan, lambda_context, lambda_functions};
use overrust_workshop::ir::{Expr, ExprId, Program, Rule, Stmt, VarIdx, VarScope};

/// The diagnostic code of a value of another type that cannot be moved.
pub const TYPE_CODE: &str = "E0536";

const TYPE_NOTE: &str = "the game checks the declared type of a value against the type its place takes, and refuses a mode that puts, say, a `Vector` where a `Number` goes, as `vector as Number` does; the compiler assigns such a value to a variable first, which needs an action before this one, and none can come before or run again with it here";

/// The diagnostic code of a nesting that cannot be moved out.
pub const CODE: &str = "E0535";
/// A part that reads `Local Player` would have to move into a temporary.
pub const LOCAL_CODE: &str = "E0548";

/// What an expression holds, for the pass.
#[derive(Clone, Copy, Default)]
struct Info {
    /// Holds an array function with a per-element argument.
    has_lambda: bool,
    /// Reads `Current Array Element` or `Index` of an array function
    /// outside it.
    free_ctx: bool,
    random: bool,
    /// Has an array function inside the per-element argument of another.
    nested: bool,
    /// Has a value in a place whose declared type is not the one the
    /// value has (an `as` cast puts one there).
    bad: bool,
}

/// Why a nesting cannot be moved out.
enum Refusal {
    ReadsElement,
    Random,
    /// A part to move into a variable reads `Local Player`, which the game
    /// accepts only in a visual or HUD action.
    Local,
    Place(&'static str),
    CountedJumps,
    NoSlot,
    /// A value of another type, where it cannot be moved: it reads the
    /// element of a per-element argument.
    BadType,
    /// A value of another type, in a place no temporary can be assigned
    /// before.
    TypePlace(&'static str),
    TypeJumps,
}

struct Unnest<'a> {
    p: &'a mut Program,
    info: FxHashMap<ExprId, Info>,
    random: &'static [ValueId],
    set_global: ActionId,
    wait_until: ActionId,
    /// Free global slots.
    free: Vec<u16>,
    /// Slots used by the statement being rewritten, and most of any.
    used: usize,
    peak: usize,
    /// `peak` when the statement being rewritten began.
    start_peak: usize,
    /// Assignments to place before the statement: slot and value.
    pre: Vec<(u16, ExprId)>,
    /// Slot of each value assigned for the statement.
    lifted: FxHashMap<ExprId, u16>,
    /// What [`Unnest::top`] and [`Unnest::slot`] made of each expression of
    /// the statement: one that is written twice stays one expression, and
    /// takes one temporary. One that draws is not kept: it draws at each.
    tops: FxHashMap<ExprId, ExprId>,
    slots: FxHashMap<ExprId, ExprId>,
    refused: Option<Refusal>,
    moved: usize,
    /// Also fix a value of a type its place does not take (OverRust
    /// source; Workshop and OverPy input is as the game or OverPy wrote it).
    types: bool,
}

/// Moves every array function out of the per-element argument of another,
/// or reports E0535 where that cannot be done. Returns how many values it
/// moved into temporaries.
pub fn unnest(p: &mut Program, diags: &mut Diagnostics, types: bool) -> usize {
    let c = catalog();
    // A test's build may have more (`lower::TEST_ROOM`).
    let free: Vec<u16> = (0..p.global_names.len().max(128) as u16)
        .filter(|&i| {
            p.global_names
                .get(usize::from(i))
                .is_none_or(|x| x.is_none())
        })
        .collect();
    let mut u = Unnest {
        info: FxHashMap::default(),
        random: random_values(),
        set_global: c.action_by_ident("set_global_var").expect("set_global_var"),
        wait_until: c.action_by_ident("wait_until").expect("wait_until"),
        free,
        used: 0,
        peak: 0,
        start_peak: 0,
        pre: Vec::new(),
        lifted: FxHashMap::default(),
        tops: FxHashMap::default(),
        slots: FxHashMap::default(),
        refused: None,
        moved: 0,
        types,
        p,
    };
    let mut rules = std::mem::take(&mut u.p.rules);
    for r in &mut rules {
        u.rule(r, diags);
    }
    u.p.rules = rules;
    let peak = u.peak;
    let slots: Vec<u16> = u.free[..peak].to_vec();
    let moved = u.moved;
    for t in slots {
        let i = usize::from(t);
        if p.global_names.len() <= i {
            p.global_names.resize(i + 1, None);
        }
        // A user variable may already be called `_nestN`.
        let mut name = format!("_nest{t}");
        let mut k = 2;
        while p.global_names.iter().flatten().any(|n| *n == name) {
            name = format!("_nest{t}_{k}");
            k += 1;
        }
        p.global_names[i] = Some(name);
    }
    moved
}

/// The final check: nothing is left nested. A failure is a compiler bug
/// (a debug assertion), reported as E0535 so no refused output is written.
/// A program the pass has refused (or any program with an error) is not
/// checked: it leaves the nesting where it is and writes no output.
pub fn verify(p: &Program, diags: &mut Diagnostics) {
    if diags.has_errors() {
        return;
    }
    let mut scan = NestScan::for_program(p);
    for r in &p.rules {
        let left = scan.rule(p, r);
        debug_assert!(
            left.is_empty(),
            "rule `{}` still nests an array function in another's per-element argument",
            r.name
        );
        if !left.is_empty() {
            diags.push(
                Diagnostic::error(
                    CODE,
                    format!(
                        "internal error: rule `{}` still has an array function inside the closure of another",
                        r.name
                    ),
                    r.origin.unwrap_or(Span::DUMMY),
                )
                .with_note("the game refuses such a paste (\"Cannot nest more than 1 level\")"),
            );
        }
    }
}

pub(crate) fn param_ty(params: &[overrust_catalog::Param], k: usize) -> Option<Type> {
    params.get(k).map(|p| Type::from_catalog(p.ty))
}

/// What `e` holds, memoised in `memo`: [`Unnest::info`] with the parts of
/// the pass it reads borrowed on their own, so no expression is copied to
/// be read while the memo is written.
fn info_of(
    p: &Program,
    types: bool,
    random: &[ValueId],
    memo: &mut FxHashMap<ExprId, Info>,
    e: ExprId,
) -> Info {
    if let Some(i) = memo.get(&e) {
        return *i;
    }
    let i = match p.expr(e) {
        Expr::Value(v, args) => {
            let lambda = lambda_functions().contains(v);
            let params = &catalog().value(*v).params;
            let mut i = Info {
                has_lambda: lambda,
                free_ctx: lambda_context().contains(v),
                random: random.contains(v),
                nested: false,
                bad: false,
            };
            for (k, &a) in args.iter().enumerate() {
                let c = info_of(p, types, random, memo, a);
                let slot = lambda && k >= 1;
                i.has_lambda |= c.has_lambda;
                i.random |= c.random;
                // A per-element argument binds the element.
                i.free_ctx |= c.free_ctx && !slot;
                i.nested |= c.nested || (slot && c.has_lambda);
                i.bad |= c.bad || pair_of(p, types, param_ty(params, k), a);
            }
            i
        }
        Expr::Player(pl, _) => {
            let mut i = info_of(p, types, random, memo, *pl);
            // The player a variable is read from is a player.
            i.bad |= pair_of(p, types, Some(Type::PLAYER), *pl);
            i
        }
        _ => Info::default(),
    };
    memo.insert(e, i);
    i
}

/// [`Unnest::pair`].
pub(crate) fn pair_of(p: &Program, types: bool, slot: Option<Type>, arg: ExprId) -> bool {
    let (true, Some(slot)) = (types, slot) else {
        return false;
    };
    let sp = overrust_workshop::Special::get();
    let is = |v| matches!(p.expr(arg), Expr::Value(w, _) if *w == v);
    let literal = matches!(p.expr(arg), Expr::Num(_));
    let ret = match p.expr(arg) {
        // A literal is a `Number` however the program came by it: `(2 + 0)
        // as Any` is folded to `2` before this pass runs.
        Expr::Num(_) => Type::NUMBER,
        Expr::Value(w, _) => Type::from_catalog(catalog().value(*w).ret),
        _ => return false,
    };
    match slot {
        Type::NUMBER => is(sp.null) || matches!(ret, Type::VECTOR | Type::STRING),
        Type::STRING => literal,
        Type::VECTOR => {
            literal
                || [sp.r#true, sp.r#false, sp.custom_string, sp.string]
                    .into_iter()
                    .any(is)
        }
        Type::BOOL => ret == Type::VECTOR,
        _ => false,
    }
}

impl Unnest<'_> {
    fn info(&mut self, e: ExprId) -> Info {
        info_of(self.p, self.types, self.random, &mut self.info, e)
    }

    /// A condition needs work: that, or a type that is not `Bool`.
    fn cond_needs(&mut self, e: ExprId) -> bool {
        self.needs(e) || self.mismatch(Some(Type::BOOL), e)
    }

    /// `e` needs work: a nest to move out or a value of another type.
    fn needs(&mut self, e: ExprId) -> bool {
        let i = self.info(e);
        i.nested || i.bad
    }

    /// Whether `arg`, a value or a number literal, is of a pair of types
    /// the game has been seen to refuse in a place (a variable has no
    /// declared type, so a value read from one is always accepted): a
    /// `Vector` or a `String` where a `Number` goes
    /// (`Absolute Value(Vector(..))`, verify/numerics.ow line 183, sitting
    /// of 2026-12-09, and probes t1 and t4 of 2026-12-10), and a `Number`
    /// literal where a `String` goes (`String Replace(.., 2)`, refused
    /// 2026-12-10: "Encountered a value of an incompatible type"; the probe
    /// of the same day imported `2 + 0`, `Update Every Frame(2)`, a variable
    /// holding 2 and `Custom String("{0}", 2)` there, so only a bare
    /// literal is moved). On 2026-12-31 it refused a `Number` literal where a
    /// `Vector` goes (`Distance Between(0, ..)`), a `Vector` where a `Bool`
    /// goes (`Not(Vector(0, 0, 1))`) and `Null` where a `Number` goes
    /// (`Vector(Null, False, 6)`; it named no error at `Vector(True, False, 6)`
    /// two lines above, so it took that if it reads from the top). Later that
    /// day, one paste each, it refused `True` and a text as the first position
    /// of `Distance Between`, and took `Null` there and `True` as the X of
    /// `Vector`. That other places of the same type refuse the same, and that
    /// `False` is as `True`, is inferred. Every other pair
    /// is left as written: the game imported a `Vector` or a `String` where
    /// an array goes and a `Number` where a `Bool` goes (verify/render.ow),
    /// and a Bool or an array where a `Number` goes, a Vector through a
    /// value declared `Any`, a Number or a Bool where an array goes, a
    /// Number as a condition (probes t2, t3, t5 to t8, t10, t11); moving
    /// pairs on a guess cost elements and variables in the migrated OverPy
    /// corpus (docs/qualification/phase2-nesting.md).
    fn pair(&self, slot: Option<Type>, arg: ExprId) -> bool {
        pair_of(self.p, self.types, slot, arg)
    }

    fn mismatch(&self, slot: Option<Type>, arg: ExprId) -> bool {
        self.pair(slot, arg)
    }

    /// `e` for a slot of `param`: moved into a temporary if its declared
    /// type does not fit. In a per-element argument that is possible only
    /// for a part that does not read the element or draw.
    fn fit(&mut self, param: Option<Type>, e: ExprId, in_slot: bool) -> ExprId {
        if !self.mismatch(param, e) {
            return e;
        }
        if in_slot {
            let i = self.info(e);
            if i.free_ctx || i.random {
                self.refuse(Refusal::BadType);
                return e;
            }
        }
        self.lift(e)
    }

    /// Refuses a place no temporary can be assigned before.
    fn place(&mut self, place: &'static str, exprs: &[ExprId]) {
        let nest = exprs.iter().any(|&e| self.info(e).nested);
        self.refuse(if nest {
            Refusal::Place(place)
        } else {
            Refusal::TypePlace(place)
        });
    }

    /// Refuses a rule that skips by counting actions.
    fn jumps(&mut self, exprs: &[ExprId]) {
        let nest = exprs.iter().any(|&e| self.info(e).nested);
        self.refuse(if nest {
            Refusal::CountedJumps
        } else {
            Refusal::TypeJumps
        });
    }

    fn refuse(&mut self, r: Refusal) {
        self.refused.get_or_insert(r);
    }

    /// `e`, in a place outside every per-element argument, with each
    /// nesting moved out into the temporaries in `pre`.
    fn top(&mut self, e: ExprId) -> ExprId {
        if !self.needs(e) {
            return e;
        }
        if let Some(&n) = self.tops.get(&e) {
            return n;
        }
        let n = self.top_anew(e);
        if !self.info(e).random {
            self.tops.insert(e, n);
        }
        n
    }

    fn top_anew(&mut self, e: ExprId) -> ExprId {
        match self.p.expr(e).clone() {
            Expr::Value(v, args) => {
                let lambda = lambda_functions().contains(&v);
                let params = &catalog().value(v).params;
                let new: Vec<ExprId> = args
                    .iter()
                    .enumerate()
                    .map(|(k, &a)| {
                        let in_slot = lambda && k >= 1;
                        let n = if in_slot { self.slot(a) } else { self.top(a) };
                        self.fit(param_ty(params, k), n, in_slot)
                    })
                    .collect();
                if *args == *new {
                    e
                } else {
                    self.p.add(Expr::Value(v, new.into()))
                }
            }
            Expr::Player(pl, var) => {
                let n = self.top(pl);
                let n = self.fit(Some(Type::PLAYER), n, false);
                if n == pl {
                    e
                } else {
                    self.p.add(Expr::Player(n, var))
                }
            }
            _ => e,
        }
    }

    /// `e`, in a per-element argument, with each array function in it
    /// replaced by a read of a temporary, the largest part that does not
    /// read the element at a time.
    fn slot(&mut self, e: ExprId) -> ExprId {
        let i = self.info(e);
        if !i.has_lambda && !i.bad {
            return e;
        }
        if let Some(&n) = self.slots.get(&e) {
            return n;
        }
        let n = self.slot_anew(e, i);
        if !i.random {
            self.slots.insert(e, n);
        }
        n
    }

    fn slot_anew(&mut self, e: ExprId, i: Info) -> ExprId {
        if !i.free_ctx && !i.random {
            let v = self.top(e);
            // A part with only a type to fix keeps its place, its own
            // arguments moved.
            return if i.has_lambda { self.lift(v) } else { v };
        }
        match self.p.expr(e).clone() {
            Expr::Value(v, args) => {
                if lambda_functions().contains(&v) {
                    // This function itself reads the element, or draws.
                    self.refuse(if i.free_ctx {
                        Refusal::ReadsElement
                    } else {
                        Refusal::Random
                    });
                    return e;
                }
                let params = &catalog().value(v).params;
                let new: Vec<ExprId> = args
                    .iter()
                    .enumerate()
                    .map(|(k, &a)| {
                        let n = self.slot(a);
                        self.fit(param_ty(params, k), n, true)
                    })
                    .collect();
                if *args == *new {
                    e
                } else {
                    self.p.add(Expr::Value(v, new.into()))
                }
            }
            Expr::Player(pl, var) => {
                let n = self.slot(pl);
                let n = self.fit(Some(Type::PLAYER), n, true);
                if n == pl {
                    e
                } else {
                    self.p.add(Expr::Player(n, var))
                }
            }
            _ => e,
        }
    }

    /// A read of a temporary that holds `v`, assigned before the statement.
    fn lift(&mut self, v: ExprId) -> ExprId {
        // A local value may not be stored in a variable.
        if reads_local(self.p, v) {
            self.refuse(Refusal::Local);
            return v;
        }
        // A random value is drawn at each of its uses.
        let kept = self.lifted.get(&v).copied();
        let t = if let Some(t) = kept.filter(|_| !self.info(v).random) {
            t
        } else {
            let Some(&t) = self.free.get(self.used) else {
                self.refuse(Refusal::NoSlot);
                return v;
            };
            self.used += 1;
            self.peak = self.peak.max(self.used);
            self.pre.push((t, v));
            self.lifted.insert(v, t);
            self.moved += 1;
            t
        };
        self.p.add(Expr::Global(VarIdx(t)))
    }

    fn begin(&mut self) {
        self.start_peak = self.peak;
        self.used = 0;
        self.pre.clear();
        self.lifted.clear();
        self.tops.clear();
        self.slots.clear();
        self.refused = None;
    }

    /// The assignments gathered for the statement just rewritten.
    fn assignments(&mut self, src: overrust_workshop::Src, disabled: bool) -> Vec<Stmt> {
        let pre = std::mem::take(&mut self.pre);
        pre.into_iter()
            .map(|(t, v)| {
                let target = self.p.add(Expr::VarRef(VarScope::Global, VarIdx(t)));
                Stmt::Action {
                    id: self.set_global,
                    args: Box::new([target, v]),
                    disabled,
                    comment: None,
                    src,
                }
            })
            .collect()
    }

    fn rule(&mut self, r: &mut Rule, diags: &mut Diagnostics) {
        let rule_span = r.origin.unwrap_or(Span::DUMMY);
        self.begin();
        if r.conditions.iter().any(|&c| self.cond_needs(c)) {
            let c = r.conditions.clone();
            self.place("a rule condition", &c);
            self.report(rule_span, &r.name, diags);
        }
        let jumps = overrust_workshop::Special::get().counted_jumps(&r.actions);
        let actions = std::mem::take(&mut r.actions);
        r.actions = self.block(actions, rule_span, &r.name, jumps, diags);
    }

    fn block(
        &mut self,
        stmts: Vec<Stmt>,
        span: Span,
        rule: &str,
        jumps: bool,
        diags: &mut Diagnostics,
    ) -> Vec<Stmt> {
        let mut out = Vec::with_capacity(stmts.len());
        for s in stmts {
            let at = self.span_of(s.src(), span);
            self.stmt(s, at, rule, jumps, diags, &mut out);
        }
        out
    }

    fn span_of(&self, src: overrust_workshop::Src, default: Span) -> Span {
        self.p.origin_of(src).map_or(default, |o| o.span)
    }

    fn stmt(
        &mut self,
        s: Stmt,
        at: Span,
        rule: &str,
        jumps: bool,
        diags: &mut Diagnostics,
        out: &mut Vec<Stmt>,
    ) {
        match s {
            Stmt::Action {
                id,
                args,
                disabled,
                comment,
                src,
            } => {
                let ptys = &catalog().action(id).params;
                let wrong = args
                    .iter()
                    .enumerate()
                    .any(|(k, &a)| self.mismatch(param_ty(ptys, k), a));
                if !wrong && !args.iter().any(|&a| self.needs(a)) {
                    out.push(Stmt::Action {
                        id,
                        args,
                        disabled,
                        comment,
                        src,
                    });
                    return;
                }
                self.begin();
                if catalog().action(id).reevaluates() {
                    self.place("an action that keeps evaluating its arguments", &args);
                } else if id == self.wait_until {
                    self.place("a `wait_until` condition", &args);
                } else if jumps {
                    self.jumps(&args);
                }
                let new: Vec<ExprId> = args
                    .iter()
                    .enumerate()
                    .map(|(k, &a)| {
                        let n = self.top(a);
                        self.fit(param_ty(ptys, k), n, false)
                    })
                    .collect();
                if self.report(at, rule, diags) {
                    out.push(Stmt::Action {
                        id,
                        args,
                        disabled,
                        comment,
                        src,
                    });
                    return;
                }
                out.extend(self.assignments(src, disabled));
                out.push(Stmt::Action {
                    id,
                    args: new.into(),
                    disabled,
                    comment,
                    src,
                });
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                src,
            } => {
                let any = self.cond_needs(cond) || elifs.iter().any(|(c, _)| self.cond_needs(*c));
                let (mut cond, mut elifs) = (cond, elifs);
                if any {
                    self.begin();
                    if jumps {
                        let all: Vec<ExprId> = std::iter::once(cond)
                            .chain(elifs.iter().map(|(c, _)| *c))
                            .collect();
                        self.jumps(&all);
                    }
                    // Every condition is evaluated in turn with nothing
                    // run between them, so all can be assigned first.
                    let nc = self.top(cond);
                    let nc = self.fit(Some(Type::BOOL), nc, false);
                    let ne = elifs
                        .iter()
                        .map(|(c, _)| {
                            let n = self.top(*c);
                            self.fit(Some(Type::BOOL), n, false)
                        })
                        .collect::<Vec<ExprId>>();
                    if !self.report(at, rule, diags) {
                        out.extend(self.assignments(src, false));
                        cond = nc;
                        for ((c, _), n) in elifs.iter_mut().zip(ne) {
                            *c = n;
                        }
                    }
                }
                let then = self.block(then, at, rule, jumps, diags);
                let elifs = elifs
                    .into_iter()
                    .map(|(c, b)| (c, self.block(b, at, rule, jumps, diags)))
                    .collect();
                let els = els.map(|b| self.block(b, at, rule, jumps, diags));
                out.push(Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    src,
                });
            }
            Stmt::While { cond, body, src } => {
                if self.cond_needs(cond) {
                    self.begin();
                    self.place("a `while` condition", &[cond]);
                    self.report(at, rule, diags);
                }
                let body = self.block(body, at, rule, jumps, diags);
                out.push(Stmt::While { cond, body, src });
            }
            Stmt::For {
                player,
                var,
                start,
                stop,
                step,
                body,
                src,
            } => {
                let head = player.is_some_and(|e| self.needs(e))
                    || [start, stop, step]
                        .into_iter()
                        .any(|e| self.needs(e) || self.mismatch(Some(Type::NUMBER), e));
                if head {
                    self.begin();
                    let head: Vec<ExprId> =
                        player.iter().copied().chain([start, stop, step]).collect();
                    self.place("the range of a `for` loop", &head);
                    self.report(at, rule, diags);
                }
                let body = self.block(body, at, rule, jumps, diags);
                out.push(Stmt::For {
                    player,
                    var,
                    start,
                    stop,
                    step,
                    body,
                    src,
                });
            }
        }
    }

    /// Reports the refusal, if there is one; true if there was.
    fn report(&mut self, at: Span, rule: &str, diags: &mut Diagnostics) -> bool {
        let Some(r) = self.refused.take() else {
            return false;
        };
        // The statement stays as it was: its temporaries are not used.
        self.peak = self.start_peak;
        self.moved -= self.pre.len();
        self.pre.clear();
        let code = match r {
            Refusal::NoSlot => "E0500",
            Refusal::BadType | Refusal::TypePlace(_) | Refusal::TypeJumps => TYPE_CODE,
            Refusal::Local => LOCAL_CODE,
            _ => CODE,
        };
        let (msg, note, help) = match r {
            Refusal::ReadsElement => (
                "an array operation inside the closure of another reads the outer element".to_string(),
                "the Workshop does not allow an array function with a condition, mapping or rank inside another's (\"Cannot nest more than 1 level\"), and its `Current Array Element` is always the innermost one",
                "compute the inner value first, in a `let` before the statement, or use a loop",
            ),
            Refusal::Random => (
                "an array operation that draws a random value inside the closure of another".to_string(),
                "the Workshop does not allow an array function with a condition, mapping or rank inside another's, so it would be drawn once instead of once per element",
                "draw it first, in a `let` before the statement",
            ),
            Refusal::Local => (
                "a value that must move into a temporary reads `Local Player`".to_string(),
                "the game accepts a local value only inside a visual or HUD action (\"Local values may only be used in visual or HUD actions\"), never in a variable, and the compiler moves this part into a temporary global to satisfy the game's nesting or type checks",
                "write the closure so the part that reads `local_player()` is not inside another array operation or a place of the wrong type",
            ),
            Refusal::Place(place) => (
                format!("an array operation inside the closure of another, in {place}"),
                "the Workshop does not allow an array function with a condition, mapping or rank inside another's (\"Cannot nest more than 1 level\"); the compiler computes it first into a temporary, which needs an action before this one, and none can come before or run again with it here",
                "compute the inner value first, in a `let` before the statement",
            ),
            Refusal::CountedJumps => (
                "an array operation inside the closure of another, in a rule that skips by counting actions".to_string(),
                "the compiler computes the inner one first into a temporary, which adds an action and moves where the `skip` lands",
                "compute the inner value first, in a variable set before the statement",
            ),
            Refusal::BadType => (
                "a value of another type cannot be put where it is: it reads the element of a closure".to_string(),
                "the game checks the declared type of a value against the type its place takes, and refuses a mode that puts, say, a `Vector` where a `Number` goes, as `vector as Number` does; the compiler assigns such a value to a variable first, which a part that reads `Current Array Element` cannot be",
                "compute the value first, in a `let` before the statement, and cast the variable",
            ),
            Refusal::TypePlace(place) => (
                format!("a value of another type cannot be put where it is, in {place}"),
                TYPE_NOTE,
                "compute the value first, in a `let` before the statement",
            ),
            Refusal::TypeJumps => (
                "a value of another type cannot be put where it is, in a rule that skips by counting actions".to_string(),
                "the compiler assigns it to a variable first, which adds an action and moves where the `skip` lands",
                "compute the value first, in a variable set before the statement",
            ),
            Refusal::NoSlot => (
                "out of variables: no global slot is free for moving an array operation out of the closure of another".to_string(),
                "the compiler computes it first into a temporary global",
                "use fewer global variables",
            ),
        };
        diags.push(
            Diagnostic::error(code, format!("{msg} (rule `{rule}`)"), at)
                .with_note(note)
                .with_help(help),
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_workshop::check::nested_lambda_count;
    use overrust_workshop::sim::{Config, simulate};
    use overrust_workshop::{EmitOptions, parse_workshop};

    const A: &str = "Global.a";
    const B: &str = "Global.b";

    fn program(actions: &str, conditions: &str) -> Program {
        let text = format!(
            "variables\n{{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: result\n\t\t3: other\n}}\n\n\
             rule(\"setup\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n\
             \t\tGlobal.a = Array(1, 2, 3, 4, 5);\n\t\tGlobal.b = Array(2, 4);\n\t}}\n}}\n\n\
             rule(\"probe\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n{conditions}\
             \tactions\n\t{{\n\t\tWait(0.1, Ignore Condition);\n{actions}\t}}\n}}\n"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}\n{text}", d.list);
        p
    }

    fn actions(lines: &[&str]) -> String {
        lines.iter().map(|l| format!("\t\t{l}\n")).collect()
    }

    fn run(p: &mut Program) -> (Diagnostics, usize) {
        let mut d = Diagnostics::new();
        let n = unnest(p, &mut d, true);
        (d, n)
    }

    fn text(p: &Program) -> String {
        overrust_workshop::emit::emit_checked(p, EmitOptions::default()).0
    }

    fn globals(p: &Program) -> Vec<(String, String)> {
        let cfg = Config {
            ticks: 120,
            ..Config::default()
        };
        simulate(p, &cfg)
            .globals
            .into_iter()
            .filter(|(n, _)| !n.starts_with("_nest"))
            .map(|(n, v)| (n, v.to_string()))
            .collect()
    }

    /// The program after the pass, which must hold nothing nested and
    /// leave every variable the program has as it was.
    fn unnested(actions_text: &str, conditions: &str) -> (Program, usize) {
        let mut p = program(actions_text, conditions);
        let before = globals(&p);
        let (d, n) = run(&mut p);
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(nested_lambda_count(&p), 0, "{}", text(&p));
        assert_eq!(globals(&p), before);
        (p, n)
    }

    #[test]
    fn an_inner_function_that_ignores_the_outer_element_is_computed_first() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0));"
        );
        let p0 = program(&actions(&[&line]), "");
        assert_eq!(nested_lambda_count(&p0), 1);
        let (p, n) = unnested(&actions(&[&line]), "");
        assert_eq!(n, 1);
        let t = text(&p);
        // The largest part that ignores the element, the comparison too,
        // is assigned in the action just before the reader.
        assert!(
            t.contains("Global._nest4 = Count Of(Filtered Array(Global.b"),
            "{t}"
        );
        assert!(t.contains("Filtered Array(Global.a, Global._nest4)"), "{t}");
        let globals = globals(&p);
        assert!(
            globals.contains(&("result".into(), "5".into())),
            "{globals:?}"
        );
    }

    #[test]
    fn the_largest_part_that_ignores_the_element_is_moved() {
        // The index expression is moved whole, not just its function.
        let line = format!(
            "Global.result = Is True For Any({A}, {B}[Last Of(Sorted Array(Mapped Array({B}, Current Array Index), {B}[Current Array Element]))] == Current Array Element);"
        );
        let (p, n) = unnested(&actions(&[&line]), "");
        assert_eq!(n, 1);
        let t = text(&p);
        assert!(
            t.contains("Is True For Any(Global.a, Global._nest4 == Current Array Element)"),
            "{t}"
        );
    }

    #[test]
    fn one_inner_value_read_twice_is_computed_once() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Last Of(Sorted Array({B}, Current Array Element)) > Current Array Element && Last Of(Sorted Array({B}, Current Array Element)) < Current Array Element + 3));"
        );
        let (_, n) = unnested(&actions(&[&line]), "");
        assert_eq!(n, 1);
    }

    #[test]
    fn a_function_in_the_array_argument_is_not_moved() {
        let line = format!(
            "Global.result = Count Of(Filtered Array(Filtered Array(Mapped Array({A}, Current Array Index), Current Array Element > 1), Current Array Element < 4));"
        );
        let mut p = program(&actions(&[&line]), "");
        let before = text(&p);
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 0);
        assert_eq!(text(&p), before);
    }

    #[test]
    fn a_nest_inside_the_array_argument_of_another_is_moved() {
        let line = format!(
            "Global.result = Count Of(Filtered Array(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0), Current Array Element > 1));"
        );
        let (_, n) = unnested(&actions(&[&line]), "");
        assert_eq!(n, 1);
    }

    #[test]
    fn three_deep_moves_the_inner_ones_first() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Is True For Any({B}, Count Of(Filtered Array({A}, Current Array Element > 4)) > 0)));"
        );
        let (p, n) = unnested(&actions(&[&line]), "");
        // The whole `Is True For Any` is one part; it holds one function in
        // its own per-element argument, moved first.
        assert_eq!(n, 2);
        let t = text(&p);
        let first = t.find("Global._nest4 =").expect("inner");
        let second = t.find("Global._nest5 =").expect("outer");
        assert!(first < second, "{t}");
    }

    #[test]
    fn if_and_else_if_conditions_are_assigned_before_the_if() {
        let c1 = format!("Is True For Any({A}, Is True For Any({B}, Current Array Element > 9))");
        let c2 = format!("Is True For Any({A}, Is True For Any({B}, Current Array Element > 3))");
        let lines = [
            format!("If({c1});"),
            "\tGlobal.result = 1;".to_string(),
            format!("Else If({c2});"),
            "\tGlobal.result = 2;".to_string(),
            "End;".to_string(),
        ];
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (p, n) = unnested(&actions(&refs), "");
        assert_eq!(n, 2);
        let t = text(&p);
        assert!(
            t.find("Global._nest4 =").unwrap() < t.find("If(").unwrap(),
            "{t}"
        );
        assert!(
            t.find("Global._nest5 =").unwrap() < t.find("If(").unwrap(),
            "{t}"
        );
    }

    #[test]
    fn a_nest_in_a_body_is_assigned_in_the_body() {
        let c = format!("Is True For Any({A}, Is True For Any({B}, Current Array Element > 3))");
        let lines = [
            "If(Global.other == 0);".to_string(),
            format!("\tGlobal.result = {c};"),
            "End;".to_string(),
        ];
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (p, _) = unnested(&actions(&refs), "");
        let t = text(&p);
        assert!(
            t.find("If(").unwrap() < t.find("Global._nest4 =").unwrap(),
            "{t}"
        );
    }

    #[test]
    fn slots_are_shared_by_statements_and_named() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0))"
        );
        let l1 = format!("Global.result = {c};");
        let l2 = format!("Global.other = {c} + 1;");
        let (p, _) = unnested(&actions(&[&l1, &l2]), "");
        let t = text(&p);
        assert!(t.contains("4: _nest4"), "{t}");
        assert!(!t.contains("_nest5"), "{t}");
    }

    fn refused(actions_text: &str, conditions: &str) -> String {
        let mut p = program(actions_text, conditions);
        let (d, _) = run(&mut p);
        let e: Vec<_> = d
            .list
            .iter()
            .filter(|d| d.code == CODE || d.code == TYPE_CODE || d.code == LOCAL_CODE)
            .collect();
        assert_eq!(e.len(), 1, "{:?}", d.list);
        e[0].message.clone()
    }

    #[test]
    fn an_inner_function_that_reads_the_outer_element_is_refused() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Is True For Any(Array(Current Array Element, 9), Current Array Element == 3)));"
        );
        let m = refused(&actions(&[&line]), "");
        assert!(m.contains("reads the outer element"), "{m}");
    }

    #[test]
    fn an_inner_function_that_draws_a_random_value_is_refused() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Count Of(Filtered Array(Randomized Array({B}), Current Array Element > 2)) > 0));"
        );
        let m = refused(&actions(&[&line]), "");
        assert!(m.contains("random"), "{m}");
    }

    #[test]
    fn a_draw_outside_the_inner_function_stays_per_element() {
        // The draw is made for each element still; only the function
        // inside it, which draws nothing, is moved.
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Random Value In Array(Filtered Array({B}, Current Array Element > 1)) > 2));"
        );
        let mut p = program(&actions(&[&line]), "");
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        assert_eq!(nested_lambda_count(&p), 0);
        let t = text(&p);
        assert!(t.contains("Random Value In Array(Global._nest4)"), "{t}");
    }

    #[test]
    fn places_without_an_action_before_them_are_refused() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0)) < 3"
        );
        let m = refused("", &format!("\tconditions\n\t{{\n\t\t{c};\n\t}}\n\n"));
        assert!(m.contains("a rule condition"), "{m}");
        let m = refused(
            &actions(&[
                &format!("While({c});"),
                "\tWait(0.25, Ignore Condition);",
                "End;",
            ]),
            "",
        );
        assert!(m.contains("`while` condition"), "{m}");
        let m = refused(&actions(&[&format!("Wait Until({c}, 3);")]), "");
        assert!(m.contains("wait_until"), "{m}");
        let hud = format!(
            "Create HUD Text(All Players(All Teams), Custom String(\"{{0}}\", {c}), Null, Null, Top, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility);"
        );
        let m = refused(&actions(&[&hud]), "");
        assert!(m.contains("keeps evaluating"), "{m}");
    }

    #[test]
    fn a_rule_that_skips_by_counting_is_refused() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0))"
        );
        let l = format!("Global.result = {c};");
        let m = refused(&actions(&["Skip(1);", &l]), "");
        assert!(m.contains("skips by counting"), "{m}");
    }

    #[test]
    fn a_user_variable_called_nest_keeps_its_name() {
        let text_in = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\t\t2: result\n\t\t4: _nest4\n}\n\n\
             rule(\"probe\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\
             \t\tGlobal.result = Count Of(Filtered Array(Global.a, Count Of(Filtered Array(Global.b, Current Array Element > 2)) > 0));\n\t}\n}\n";
        let mut d = Diagnostics::new();
        let mut p = parse_workshop(text_in, 0, &mut d);
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        assert_eq!(p.global_names[4].as_deref(), Some("_nest4"));
        assert_eq!(p.global_names[3].as_deref(), Some("_nest3"));
    }

    #[test]
    fn the_final_check_reports_what_is_left() {
        let line = format!(
            "Global.result = Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0));"
        );
        let p = program(&actions(&[&line]), "");
        let mut d = Diagnostics::new();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| verify(&p, &mut d)));
        // A debug build asserts; a release build reports E0535.
        if cfg!(debug_assertions) {
            assert!(r.is_err());
        } else {
            assert!(d.list.iter().any(|d| d.code == CODE));
        }
    }

    #[test]
    fn an_else_if_condition_sees_what_was_set_before_the_if() {
        let c = format!("Is True For Any({A}, Is True For Any({B}, Current Array Element > 5))");
        let lines = [
            "Global.b = Array(7);".to_string(),
            "If(Global.other == 1);".to_string(),
            "\tGlobal.result = 1;".to_string(),
            format!("Else If({c});"),
            "\tGlobal.result = 2;".to_string(),
            "End;".to_string(),
        ];
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (p, _) = unnested(&actions(&refs), "");
        assert!(globals(&p).contains(&("result".into(), "2".into())));
        let t = text(&p);
        assert!(
            t.find("Global.b = Array(7)").unwrap() < t.find("Global._nest4 =").unwrap(),
            "{t}"
        );
    }

    #[test]
    fn a_statement_after_a_wait_reads_state_changed_across_the_wait() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0))"
        );
        let l = format!("Global.result = {c};");
        let (p, _) = unnested(
            &actions(&["Wait(0.5, Ignore Condition);", "Global.b = Array(1);", &l]),
            "",
        );
        assert!(globals(&p).contains(&("result".into(), "0".into())));
    }

    #[test]
    fn a_for_range_with_a_nest_is_refused() {
        let c = format!(
            "Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Current Array Element > 2)) > 0))"
        );
        let m = refused(
            &actions(&[&format!("For Global Variable(other, 0, {c}, 1);"), "End;"]),
            "",
        );
        assert!(m.contains("`for` loop"), "{m}");
    }

    #[test]
    fn no_free_global_slot_is_e0500() {
        let names: String = (0..128).map(|i| format!("\t\t{i}: v{i}\n")).collect();
        let text_in = format!(
            "variables\n{{\n\tglobal:\n{names}}}\n\nrule(\"probe\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n\
             \t\tGlobal.v2 = Count Of(Filtered Array(Global.v0, Count Of(Filtered Array(Global.v1, Current Array Element > 2)) > 0));\n\t}}\n}}\n"
        );
        let mut d = Diagnostics::new();
        let mut p = parse_workshop(&text_in, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let (d, _) = run(&mut p);
        assert!(d.list.iter().any(|d| d.code == "E0500"), "{:?}", d.list);
    }

    #[test]
    fn a_nest_through_a_player_variable_is_moved() {
        let text_in = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: result\n\n\tplayer:\n\t\t0: x\n}\n\n\
             rule(\"probe\")\n{\n\tevent\n\t{\n\t\tOngoing - Each Player;\n\t\tAll;\n\t\tAll;\n\t}\n\n\tactions\n\t{\n\
             \t\tGlobal.result = Count Of(Filtered Array(Global.a, Count Of(Filtered Array(Event Player.x, Current Array Element > 0)) > 0));\n\t}\n}\n";
        let mut d = Diagnostics::new();
        let mut p = parse_workshop(text_in, 0, &mut d);
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        assert_eq!(nested_lambda_count(&p), 0);
        assert!(text(&p).contains("Filtered Array(Event Player.x"));
    }

    #[test]
    fn a_vector_where_a_number_goes_is_assigned_to_a_variable_first() {
        let l = "Global.result = Absolute Value(Vector(Global.other, 4, 0));";
        let mut p = program(&actions(&[l]), "");
        let before = globals(&p);
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        let t = text(&p);
        assert!(
            t.contains("Global._nest4 = Vector(Global.other, 4, 0);"),
            "{t}"
        );
        assert!(
            t.contains("Global.result = Absolute Value(Global._nest4);"),
            "{t}"
        );
        assert_eq!(globals(&p), before);
    }

    #[test]
    fn values_of_the_right_type_and_a_player_for_a_vector_are_left_alone() {
        let l1 = "Global.result = Absolute Value(Global.other);";
        let l2 = "Global.result = Distance Between(Event Player, Vector(1, 2, 3));";
        let mut p = program(&actions(&[l1, l2]), "");
        let before = text(&p);
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 0);
        assert_eq!(text(&p), before);
    }

    #[test]
    fn a_pair_that_is_not_the_refused_one_is_left_in_a_condition() {
        let lines = ["If(2);", "	Global.result = 1;", "End;"];
        let mut p = program(&actions(&lines), "");
        let before = text(&p);
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 0, "{:?}", d.list);
        assert_eq!(text(&p), before);
    }

    /// Refused as `Not(Vector(0, 0, 1))` on 2026-12-31.
    #[test]
    fn a_vector_as_a_condition_is_assigned_to_a_variable_first() {
        let lines = ["If(Vector(1, 2, 3));", "	Global.result = 1;", "End;"];
        let mut p = program(&actions(&lines), "");
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 1, "{:?}", d.list);
        assert!(!text(&p).contains("If(Vector("), "{}", text(&p));
    }

    #[test]
    fn a_wrongly_typed_value_with_no_action_before_it_is_refused() {
        let v = "Absolute Value(Vector(Global.other, 4, 0)) > 2";
        let m = refused(
            "",
            &format!(
                "	conditions
	{{
		{v};
	}}

"
            ),
        );
        assert!(
            m.contains("another type") && m.contains("a rule condition"),
            "{m}"
        );
        let m = refused(&actions(&[&format!("Wait Until({v}, 3);")]), "");
        assert!(m.contains("another type"), "{m}");
    }

    #[test]
    fn a_wrongly_typed_value_that_reads_the_element_is_refused() {
        let l = format!(
            "Global.result = Count Of(Filtered Array({A}, Absolute Value(Vector(Current Array Element, 0, 0)) > 2));"
        );
        let m = refused(&actions(&[&l]), "");
        assert!(m.contains("reads the element"), "{m}");
    }

    #[test]
    fn a_wrongly_typed_value_that_ignores_the_element_is_moved_out_of_the_closure() {
        let l = format!(
            "Global.result = Count Of(Filtered Array({A}, Absolute Value(Vector(Global.other, 0, 0)) < Current Array Element));"
        );
        let mut p = program(&actions(&[&l]), "");
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        assert!(text(&p).contains("Global._nest4 = Vector(Global.other, 0, 0);"));
    }

    #[test]
    fn the_pairs_the_game_has_imported_are_left_alone() {
        // verify/render.ow, row 2k: a Vector or a String where an array
        // goes, a Number where a Bool goes.
        let l1 = "Global.result = First Of(Up);";
        let l2 = "Global.result = Mapped Array(Input Binding String(Button(Jump)), Current Array Element);";
        let l3 = "Global.result = Or(Count Of(Global.a), 0);";
        let l4 = "Global.result = If-Then-Else(Count Of(Global.a), 1, 2);";
        let mut p = program(&actions(&[l1, l2, l3, l4]), "");
        let before = text(&p);
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 0, "{:?}", d.list);
        assert_eq!(text(&p), before);
    }

    #[test]
    fn an_unknown_pair_is_left_where_it_is() {
        let l = "Global.result = Absolute Value(Empty Array);";
        let mut p = program(&actions(&[l]), "");
        let before = text(&p);
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 0, "{:?}", d.list);
        assert_eq!(text(&p), before);
    }

    #[test]
    fn a_number_where_a_string_goes_is_assigned_to_a_variable_first() {
        // Only a bare literal: the probe of 2026-12-10 imported a Number
        // value there (`2 + 0`, `Update Every Frame(2)`, a variable).
        let v = "2";
        let l = format!(
            "Global.result = String Replace(Custom String(\"a\"), Custom String(\"b\"), {v});"
        );
        let mut p = program(&actions(&[&l]), "");
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{v}: {:?}", d.list);
        let t = text(&p);
        assert!(t.contains(&format!("Global._nest4 = {v};")), "{t}");
        assert!(t.contains(", Global._nest4);"), "{t}");
    }

    #[test]
    fn a_number_value_in_a_string_place_is_left_alone() {
        for v in ["Absolute Value(Global.other)", "Update Every Frame(2)"] {
            let l = format!(
                "Global.result = String Replace(Custom String(\"a\"), Custom String(\"b\"), {v});"
            );
            let mut p = program(&actions(&[&l]), "");
            let before = text(&p);
            let (d, n) = run(&mut p);
            assert!(d.list.is_empty() && n == 0, "{v}: {:?}", d.list);
            assert_eq!(text(&p), before);
        }
    }

    #[test]
    fn a_string_or_a_variable_in_a_string_place_is_left_alone() {
        let l1 = "Global.result = String Replace(Custom String(\"a\"), Custom String(\"b\"), Global.other);";
        let l2 = "Global.result = String Replace(Custom String(\"a\"), Custom String(\"b\"), Custom String(\"c\"));";
        let mut p = program(&actions(&[l1, l2]), "");
        let before = text(&p);
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 0, "{:?}", d.list);
        assert_eq!(text(&p), before);
    }

    #[test]
    fn a_number_in_a_string_place_that_keeps_re_evaluating_is_refused() {
        let l = "Wait Until(String Replace(Custom String(\"a\"), Custom String(\"b\"), 2) == Custom String(\"a\"), 3);";
        let m = refused(&actions(&[l]), "");
        assert!(m.contains("another type"), "{m}");
    }

    #[test]
    fn a_part_that_reads_a_local_value_is_never_moved_into_a_variable() {
        let l = format!(
            "Global.result = Count Of(Filtered Array({A}, Count Of(Filtered Array({B}, Local Player.x > 1)) > Current Array Element));"
        );
        let m = refused(&actions(&[&l]), "");
        assert!(m.contains("Local Player"), "{m}");
        let (d, _) = outcome(&actions(&[&l]), "");
        assert!(d.list.iter().any(|x| x.code == LOCAL_CODE), "{:?}", d.list);
        // The same nest on a value that is not local is moved.
        let l = l.replace("Local Player.x", "Event Player.x");
        let mut p = program(&actions(&[&l]), "");
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
    }

    /// The diagnostics of the pass over a program, and its text after.
    fn outcome(actions_text: &str, conditions: &str) -> (Diagnostics, String) {
        let mut p = program(actions_text, conditions);
        let (d, _) = run(&mut p);
        (d, text(&p))
    }

    const HARD: &str = "Absolute Value(Vector(5, 0, 0))";
    const SOFT: &str = "Absolute Value(Empty Array)";

    fn only(d: &Diagnostics, code: &str) -> bool {
        !d.list.is_empty() && d.list.iter().all(|d| d.code == code)
    }

    #[test]
    fn a_hard_pair_where_nothing_can_come_first_is_an_error_and_any_other_pair_is_left_alone() {
        let hud = |v: &str| {
            format!(
                "Create HUD Text(All Players(All Teams), Custom String(\"{{0}}\", {v}), Null, Null, Top, 0, Color(White), Color(White), Color(White), Visible To and String, Default Visibility);"
            )
        };
        let cond = |v: &str| format!("\tconditions\n\t{{\n\t\t{v} > 2;\n\t}}\n\n");
        let w = |v: &str| format!("While({v} > 2);");
        for (hard, soft, label) in [
            (hud(HARD), hud(SOFT), "hud"),
            (w(HARD), w(SOFT), "while"),
            (
                format!("Wait Until({HARD} > 2, 3);"),
                format!("Wait Until({SOFT} > 2, 3);"),
                "until",
            ),
            (
                format!("For Global Variable(other, 0, {HARD}, 1);"),
                format!("For Global Variable(other, 0, {SOFT}, 1);"),
                "for",
            ),
        ] {
            let end = |l: &str| {
                if label == "while" || label == "for" {
                    actions(&[l, "End;"])
                } else {
                    actions(&[l])
                }
            };
            let (d, _) = outcome(&end(&hard), "");
            assert!(only(&d, TYPE_CODE), "{label} hard: {:?}", d.list);
            let before = text(&program(&end(&soft), ""));
            let (d, after) = outcome(&end(&soft), "");
            assert!(d.list.is_empty(), "{label} other pair: {:?}", d.list);
            assert_eq!(after, before, "{label}: left where it is");
        }
        let (d, _) = outcome("", &cond(HARD));
        assert!(only(&d, TYPE_CODE), "{:?}", d.list);
        let (d, _) = outcome("", &cond(SOFT));
        assert!(d.list.is_empty(), "{:?}", d.list);
    }

    #[test]
    fn a_rule_that_skips_by_counting_is_an_error_for_the_refused_pair_only() {
        let l = |v: &str| format!("Global.result = {v};");
        let (d, _) = outcome(&actions(&["Skip(1);", &l(HARD)]), "");
        assert!(only(&d, TYPE_CODE), "{:?}", d.list);
        let (d, t) = outcome(&actions(&["Skip(1);", &l(SOFT)]), "");
        assert!(d.list.is_empty() && !t.contains("_nest"), "{:?}", d.list);
    }

    #[test]
    fn a_bool_where_a_number_goes_is_left_where_it_is_and_a_string_is_moved() {
        let mut p = program(
            &actions(&["Global.result = Absolute Value(Custom String(\"5\"));"]),
            "",
        );
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        let mut p = program(&actions(&["Global.result = Absolute Value(1 == 1);"]), "");
        let before = text(&p);
        let (d, n) = run(&mut p);
        assert!(d.list.is_empty() && n == 0, "{:?}", d.list);
        assert_eq!(text(&p), before);
    }

    #[test]
    fn an_else_if_condition_with_the_refused_pair_is_assigned_before_the_if() {
        let lines = [
            "If(Global.other == 1);",
            "	Global.result = 1;",
            "Else If(Absolute Value(Vector(5, 0, 0)) > 2);",
            "	Global.result = 2;",
            "End;",
        ];
        let mut p = program(&actions(&lines), "");
        let (d, n) = run(&mut p);
        assert!(!d.has_errors() && n == 1, "{:?}", d.list);
        let t = text(&p);
        assert!(
            t.find("Global._nest4 = Vector").unwrap() < t.find("If(").unwrap(),
            "{t}"
        );
        assert!(t.contains("Absolute Value(Global._nest4) > 2"), "{t}");
    }

    #[test]
    fn a_type_that_does_not_fit_in_a_part_that_reads_the_element_is_an_error_for_the_refused_pair_only()
     {
        let l = |v: &str| {
            format!("Global.result = Count Of(Filtered Array({A}, {v} < Current Array Element));")
        };
        let hard = "Absolute Value(Vector(Current Array Element, 0, 0))";
        let soft = "Absolute Value(Array(Current Array Element))";
        let (d, _) = outcome(&actions(&[&l(hard)]), "");
        assert!(only(&d, TYPE_CODE), "{:?}", d.list);
        let (d, _) = outcome(&actions(&[&l(soft)]), "");
        assert!(d.list.is_empty(), "{:?}", d.list);
    }

    #[test]
    fn a_pass_without_types_leaves_a_mismatch_alone() {
        let mut p = program(&actions(&[&format!("Global.result = {HARD};")]), "");
        let before = text(&p);
        let mut d = Diagnostics::new();
        let n = unnest(&mut p, &mut d, false);
        assert!(d.list.is_empty() && n == 0);
        assert_eq!(text(&p), before);
    }

    #[test]
    fn the_player_a_variable_is_read_from_is_looked_at_but_only_the_refused_pair_moves() {
        let mut p = program(&actions(&["Global.result = Event Player.x;"]), "");
        let count = catalog().must_value("count_of");
        let a = p.add(Expr::Global(VarIdx(0)));
        let bad = p.add(Expr::Value(count, Box::new([a])));
        for e in &mut p.exprs {
            if let Expr::Player(pl, _) = e {
                *pl = bad;
            }
        }
        let (d, n) = run(&mut p);
        // A Number where a Player goes is not the refused pair.
        assert!(d.list.is_empty() && n == 0, "{:?}", d.list);
    }

    fn probe(id: &str) -> Program {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../verify/nesting")
            .join(format!("{id}.ow"));
        let mut d = Diagnostics::new();
        parse_workshop(&std::fs::read_to_string(path).unwrap(), 0, &mut d)
    }

    /// The `t` probes, written as OverRust writes them: t1 to t4 are moved
    /// (the refused pair, and three unknown ones), the rest are not (a
    /// value declared `Any` is not checked; the other pairs are those the
    /// compiler takes as accepted).
    #[test]
    fn the_type_probes_are_moved_or_not_as_the_table_says() {
        // Only t1 and t4, the refused pairs, are moved.
        for id in ["t1", "t4"] {
            let mut p = probe(id);
            let (d, n) = run(&mut p);
            assert!(!d.has_errors() && n == 1, "{id}: {:?}", d.list);
        }
        for id in ["t2", "t3", "t5", "t6", "t7", "t8", "t9", "t10", "t11"] {
            let mut p = probe(id);
            let before = text(&p);
            let (d, n) = run(&mut p);
            assert!(d.list.is_empty() && n == 0, "{id}: {:?}", d.list);
            assert_eq!(text(&p), before, "{id}");
        }
    }
}
