//! Subroutine parameters and results: the calling convention.
//!
//! The Workshop's `Call Subroutine` takes no arguments and returns
//! nothing; a subroutine runs in the caller's rule, with its event values,
//! until it ends or `Abort`s (which returns to the caller, check Q3).
//! OverRust passes values through variables:
//!
//! * Every parameter leaf and every result leaf is a variable that belongs
//!   to the subroutine alone (a *slot*): a local of the subroutine pinned
//!   for its whole body, so it is never shared with any other local or
//!   with the temporaries other rules use between their waits. Slots of a
//!   subroutine whose locals are player variables are player variables of
//!   the event player.
//! * The caller evaluates the arguments left to right, then writes the
//!   slots, then calls. An argument is first copied to a local when a later
//!   argument calls a subroutine (which runs before the slots are written)
//!   or when a slot written before it is one it reads (`f(b, a)` inside
//!   `f`).
//! * `return v` writes the result slots and `Abort`s; a final value writes
//!   them. A caller that uses the result copies it to a local right after
//!   the call, before anything else can call the subroutine again;
//!   `inline-locals` drops the copy where it is not needed.
//! * A parameter no call site needs costs nothing: one the body never
//!   names has no slot, and one every call passes the same literal (that
//!   the body never assigns) is that literal in the body.
//! * A call back into the subroutine's own recursion cycle saves what is
//!   live across it on a stack and restores it after (`spill.rs`, A3).
//!   Every other call keeps static slots. A live array value cannot be
//!   saved yet (E0464).

use super::stmt::{Place, PlaceBase};
use super::*;
use overrust_syntax::ast::{Arg, ExprId as AstExpr, ExprKind, StmtKind};

/// Owner ids of subroutine bodies: `SUB_OWNER_BASE + function index`,
/// known before any body is lowered (parameter slots belong to them).
pub const SUB_OWNER_BASE: u32 = 0x4000_0000;

/// Control flow after a subroutine call outside any loop, for E0464. Only
/// facts that hold on every path are recorded, so an empty one is the
/// cautious default: every later read counts.
///
/// Reads are named by their index in `sub_reads`, which records them in
/// the order they are lowered: unlike positions, these never tie.
#[derive(Clone, Debug, Default)]
pub struct CallFlow {
    /// A `return` always follows the call: reads recorded from this index
    /// on never run after it.
    pub exit: Option<usize>,
    /// Reads of the later arms of the `if`/`match` the call is in
    /// (`start..end`): they never run after it.
    pub skips: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct SubParam {
    pub ty: Type,
    /// One slot per leaf; `None` for a parameter the body never names.
    pub slots: Vec<Option<u32>>,
    /// The literal every call passes (bound in the body, no slot).
    pub konst: Option<ExprId>,
}

#[derive(Clone, Debug)]
pub struct SubSig {
    pub params: Vec<SubParam>,
    pub ret: Option<(Type, Vec<u32>)>,
}

impl SubSig {
    /// The parameter slots.
    pub fn slots(&self) -> Vec<u32> {
        self.params
            .iter()
            .flat_map(|p| p.slots.iter().flatten().copied())
            .collect()
    }
    pub fn takes_values(&self) -> bool {
        !self.params.is_empty() || self.ret.is_some()
    }
}

/// What the call sites pass for one parameter.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Passed {
    Nothing,
    Num(u64),
    Bool(bool),
    Varies,
}

impl Passed {
    /// What two sets of calls pass, taken together.
    pub(crate) fn merge(self, other: Passed) -> Passed {
        match (self, other) {
            (Passed::Nothing, p) | (p, Passed::Nothing) => p,
            (a, b) if a == b => a,
            _ => Passed::Varies,
        }
    }
}

impl<'a> Lowerer<'a> {
    /// Finds which functions call subroutines and what each call site
    /// passes each subroutine parameter.
    pub(crate) fn scan_sub_calls(&mut self) {
        self.check_param_names();
        self.compute_fn_calls_sub();
    }

    /// E0116: a function with two parameters of one name.
    fn check_param_names(&mut self) {
        for fi in 0..self.fns.len() {
            let f = self.fn_decl(fi);
            for (k, p) in f.params.iter().enumerate() {
                if f.params[..k].iter().any(|q| q.name.sym == p.name.sym) {
                    let n = self.name(p.name.sym).to_string();
                    self.err(
                        "E0116",
                        format!("parameter `{n}` is declared twice"),
                        p.name.span,
                    );
                }
            }
        }
    }

    fn literal_of(&self, e: AstExpr) -> Passed {
        match &self.ast.expr(e).kind {
            ExprKind::Num(n) => Passed::Num(n.to_bits()),
            ExprKind::Bool(b) => Passed::Bool(*b),
            ExprKind::Paren(x) => self.literal_of(*x),
            ExprKind::Unary {
                op: overrust_syntax::ast::UnOp::Neg,
                expr,
            } => match self.ast.expr(*expr).kind {
                ExprKind::Num(n) => Passed::Num((-n).to_bits()),
                _ => Passed::Varies,
            },
            _ => Passed::Varies,
        }
    }

    /// What a call of `fi` with `args` passes each parameter.
    pub(crate) fn passed_by(&self, fi: usize, args: &[Arg]) -> Vec<Passed> {
        let f = self.fn_decl(fi);
        let mut given: Vec<Option<AstExpr>> = vec![None; f.params.len()];
        let mut next = 0;
        for a in args {
            let idx = match a.name {
                Some(n) => f.params.iter().position(|p| p.name.sym == n.sym),
                None => {
                    while next < given.len() && given[next].is_some() {
                        next += 1;
                    }
                    (next < given.len()).then_some(next)
                }
            };
            if let Some(i) = idx {
                given[i] = Some(a.value);
            }
        }
        (f.params.iter().zip(given))
            .map(|(p, given)| match given.or(p.default) {
                Some(x) => self.literal_of(x),
                None => Passed::Varies,
            })
            .collect()
    }

    /// What the call sites of each subroutine pass each parameter, as far
    /// as the names show (see `callers.rs`).
    pub(crate) fn passed_literals(&self) -> Vec<Vec<Passed>> {
        let mut out: Vec<Vec<Passed>> = (0..self.fns.len())
            .map(|fi| vec![Passed::Nothing; self.fn_decl(fi).params.len()])
            .collect();
        if self.fns.iter().all(|f| f.sub.is_none()) {
            return out;
        }
        for e in self.all_exprs() {
            match &self.ast.expr(e).kind {
                ExprKind::Call { args, .. } => {
                    for fi in self.callees_of(e) {
                        if self.fns[fi].sub.is_some() {
                            for (slot, p) in out[fi].iter_mut().zip(self.passed_by(fi, args)) {
                                *slot = slot.merge(p);
                            }
                        }
                    }
                }
                ExprKind::MethodCall { .. } => {
                    for fi in self.callees_of(e) {
                        out[fi].fill(Passed::Varies);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Creates the slots of every subroutine's parameters and result.
    pub(crate) fn declare_sub_sigs(&mut self, calls: &super::callers::Calls) {
        self.sub_sigs = vec![None; self.fns.len()];
        for (fi, passed) in calls.passed.iter().enumerate() {
            if self.fns[fi].sub.is_none() {
                continue;
            }
            let scope = self.sub_scope(fi);
            let owner = SUB_OWNER_BASE + fi as u32;
            self.sub_sigs[fi] = Some(self.sub_sig(fi, passed, scope, owner, ""));
        }
    }

    /// The parameter and result slots of subroutine `fi`, in `scope` and
    /// owned by `owner`; a parameter every call passes the same literal
    /// (`passed`) is that literal. Their names start with the function's
    /// and `tag`.
    fn sub_sig(
        &mut self,
        fi: usize,
        passed: &[Passed],
        scope: VarScope,
        owner: u32,
        tag: &str,
    ) -> SubSig {
        let f = self.fn_decl(fi);
        self.cur_impl = self.fns[fi].of_struct;
        let fname = format!("{}{tag}", self.name(f.name.sym));
        let mut params = Vec::new();
        for (i, p) in f.params.iter().enumerate() {
            let ty = match (p.receiver, &p.ty) {
                (Some(r), _) => {
                    if r == Receiver::RefMut {
                        self.err(
                            "E0337",
                            "a `#[subroutine]` method cannot take `&mut self`",
                            p.name.span,
                        )
                        .with_note("a subroutine works on a copy of its arguments")
                        .with_help("take `self` and return the new value, or remove `#[subroutine]` to inline the method");
                    }
                    self.cur_impl
                        .map_or(Type::ERROR, |s| Type::of(Base::Struct(s)))
                }
                (None, Some(t)) if super::closure::is_fn_type(t) => Type::ERROR,
                (None, Some(t)) => self.resolve_type(t),
                (None, None) => Type::ANY,
            };
            // `format!("{n}")` reads `n` without a name expression.
            let in_format = self.in_format_string(&f.body, p.name.sym);
            let named = in_format || super::scan::mentions(self.ast, &f.body, p.name.sym);
            let konst = match passed[i] {
                _ if ty.is_struct() || !named => None,
                _ if self.assigns_in(&f.body, p.name.sym) => None,
                Passed::Num(bits) => Some(self.b.num(f64::from_bits(bits))),
                Passed::Bool(b) => Some(self.b.bool(b)),
                _ => None,
            };
            // A struct parameter whose body reads only some fields
            // needs slots for those leaves only.
            let used = if ty.is_struct() && !in_format {
                super::scan::used_paths(self.ast, &f.body, p.name.sym)
            } else {
                None
            };
            let slots = if !named || konst.is_some() {
                vec![None; self.leaf_types(ty).len()]
            } else {
                let pname = self.name(p.name.sym).to_string();
                self.leaf_paths(ty)
                    .into_iter()
                    .map(|(path, lt)| {
                        if let Some(u) = &used
                            && !u.iter().any(|q| path.starts_with(q))
                        {
                            return None;
                        }
                        let mut n = format!("{fname}_{pname}");
                        for s in &path {
                            n.push('_');
                            n.push_str(self.name(*s));
                        }
                        let sym = self.int.intern(&n);
                        Some(self.new_slot(sym, lt, scope, owner))
                    })
                    .collect()
            };
            params.push(SubParam { ty, slots, konst });
        }
        let ret = f.ret.as_ref().map(|t| {
            let ty = self.resolve_type(t);
            let slots = self
                .leaf_paths(ty)
                .into_iter()
                .map(|(path, lt)| {
                    let mut n = format!("{fname}_ret");
                    for s in &path {
                        n.push('_');
                        n.push_str(self.name(*s));
                    }
                    let sym = self.int.intern(&n);
                    self.new_slot(sym, lt, scope, owner)
                })
                .collect();
            (ty, slots)
        });
        self.cur_impl = None;
        SubSig { params, ret }
    }

    /// The subroutine a call of `fi` runs. Where there is no player to
    /// keep anything on (a `left` rule, the initial value of a global, a
    /// test, and what those run), it is a copy of `fi` that keeps its
    /// parameters, result and locals in global variables, made at the
    /// first such call. The other rules go on running `fi` itself, with
    /// their player's own.
    pub(crate) fn own_copy(&mut self, fi: usize, span: Span) -> usize {
        if self.testing {
            return self.test_copy(fi, span);
        }
        if !self.apart {
            return fi;
        }
        // Run by an initial value: directly, or from a copy one runs.
        let init = !self.in_test
            && match self.cur_sub {
                Some(c) => self.fns[c].for_init,
                None => self.root & super::callers::root::ASIDE != 0,
            };
        if !self.fns[fi].player_code || self.fns[fi].left_code {
            // Only code with no player runs `fi` itself.
            self.fns[fi].for_init |= init;
            return fi;
        }
        if let Some(copy) = self.fns[fi].left_copy {
            self.fns[copy].for_init |= init;
            return copy;
        }
        if self.subroutine_names.len() >= self.room {
            let n = self.name(self.fn_decl(fi).name.sym).to_string();
            self.err(
                "E0309",
                format!("too many subroutines (the Workshop allows {MAX_SUBROUTINES})"),
                span,
            )
            .with_note(format!("this call runs a copy of `{n}` of its own: here (a `left` rule, the initial value of a global, a test) there is no player to keep its locals on"));
            return fi;
        }
        let copy = self.fns.len();
        let sub = SubIdx(self.subroutine_names.len() as u8);
        let name = self.left_name(fi);
        self.subroutine_names.push(Some(name));
        let f = &self.fns[fi];
        self.fns.push(FnInfo {
            item: f.item,
            inner: f.inner,
            of_struct: f.of_struct,
            self_ty: f.self_ty,
            impl_at: f.impl_at,
            sub: Some(sub),
            ctx: Context::Player,
            mixed: false,
            left_code: true,
            player_code: false,
            left_copy: None,
            copy_of: Some(fi),
            runs_on_left: f.runs_on_left,
            test_copy: None,
            for_test: false,
            for_init: false,
        });
        self.fns[fi].left_copy = Some(copy);
        self.fns[copy].for_init = init;
        let mut sig = self.sub_sigs[fi].clone();
        let slots = sig.iter_mut().flat_map(|s| {
            let params = s
                .params
                .iter_mut()
                .flat_map(|p| p.slots.iter_mut().flatten());
            params.chain(s.ret.iter_mut().flat_map(|r| r.1.iter_mut()))
        });
        for slot in slots {
            let (name, ty) = (
                self.locals[*slot as usize].name,
                self.locals[*slot as usize].ty,
            );
            *slot = self.new_slot(name, ty, VarScope::Global, SUB_OWNER_BASE + copy as u32);
        }
        self.sub_sigs.push(sig);
        copy
    }

    /// The copy of `fi` the test being run calls, and what it runs calls:
    /// made at the first call, its parameters, result and locals global
    /// variables of its own, every parameter passed. So the test's calls
    /// change nothing the mode's calls decided: the mode in the test's
    /// build is the mode `compile` gives.
    fn test_copy(&mut self, fi: usize, span: Span) -> usize {
        if self.fns[fi].for_test {
            return fi;
        }
        let fi = self.fns[fi].copy_of.unwrap_or(fi);
        if let Some(copy) = self.fns[fi].test_copy {
            return copy;
        }
        if self.subroutine_names.len() >= self.room {
            let n = self.name(self.fn_decl(fi).name.sym).to_string();
            self.err(
                "E0309",
                format!("too many subroutines (the Workshop allows {MAX_SUBROUTINES})"),
                span,
            )
            .with_note(format!("the test calls a copy of `{n}` of its own, so that its calls leave the mode as it is"));
            return fi;
        }
        let copy = self.fns.len();
        let sub = SubIdx(self.subroutine_names.len() as u8);
        let name = self.copy_name(fi, "test");
        self.subroutine_names.push(Some(name));
        let f = &self.fns[fi];
        let ctx = f.ctx;
        self.fns.push(FnInfo {
            item: f.item,
            inner: f.inner,
            of_struct: f.of_struct,
            self_ty: f.self_ty,
            impl_at: f.impl_at,
            sub: Some(sub),
            ctx,
            mixed: false,
            left_code: true,
            player_code: false,
            left_copy: None,
            copy_of: Some(fi),
            runs_on_left: false,
            test_copy: None,
            for_test: true,
            for_init: false,
        });
        self.fns[fi].test_copy = Some(copy);
        let passed = vec![Passed::Varies; self.fn_decl(fi).params.len()];
        let owner = SUB_OWNER_BASE + copy as u32;
        // Made while a body is lowered: what the signature sets for itself
        // (`Self`) is put back for that body.
        let saved_impl = self.cur_impl;
        let sig = self.sub_sig(fi, &passed, VarScope::Global, owner, "_test");
        self.cur_impl = saved_impl;
        self.sub_sigs.push(Some(sig));
        copy
    }

    /// A subroutine name for the copy of `fi`: `name_left` (`name_global`
    /// if no `left` rule runs it), cut to what a Workshop name may hold and
    /// numbered if it is taken.
    fn left_name(&self, fi: usize) -> String {
        let kind = if self.fns[fi].runs_on_left {
            "left"
        } else {
            "global"
        };
        self.copy_name(fi, kind)
    }

    /// `name_kind` for a copy of `fi`, cut to what a Workshop name may hold
    /// and numbered if it is taken.
    fn copy_name(&self, fi: usize, kind: &str) -> String {
        let of = self.fns[fi]
            .sub
            .and_then(|s| self.subroutine_names[s.0 as usize].as_deref())
            .unwrap_or("sub");
        (1..)
            .map(|k| {
                let end = if k == 1 {
                    format!("_{kind}")
                } else {
                    format!("_{kind}{k}")
                };
                let keep = MAX_NAME_LEN - end.len();
                format!("{}{end}", of.chars().take(keep).collect::<String>())
            })
            .find(|n| !self.subroutine_names.iter().flatten().any(|s| s == n))
            .unwrap_or_default()
    }

    fn new_slot(&mut self, name: Sym, ty: Type, scope: VarScope, owner: u32) -> u32 {
        self.locals.push(Local {
            name,
            ty,
            scope,
            owner,
            start: 0,
            end: 1,
            ephemeral: false,
            apart: self.testing,
            call_yield: false,
            conv: true,
            reeval: false,
            pinned: true,
            removed: false,
            counts_up: false,
            alias: None,
        });
        self.locals.len() as u32 - 1
    }

    /// `Set Variable` of a subroutine's slot, from a caller (the slot's
    /// live range is the subroutine's).
    /// Writes a parameter slot. `f(n - 1)` inside `f` is one Modify, as
    /// `n = n - 1` is.
    fn write_slot(&mut self, slot: u32, value: ExprId, ty: Type) {
        let v = self.local_var(slot);
        let scope = self.locals[slot as usize].scope;
        if (ty.is_numeric() || Type::VECTOR.accepts(ty)) && !ty.is_error() {
            let cur = match scope {
                VarScope::Global => self.b.add(Expr::Global(v)),
                VarScope::Player => {
                    let ep = self.b.value0(self.sp.event_player);
                    self.b.add(Expr::Player(ep, v))
                }
            };
            if let Some((opname, rhs)) = self.modify_op(cur, value) {
                let op = self.operation(opname);
                let r = self.b.add(Expr::VarRef(scope, v));
                let stmt = match scope {
                    VarScope::Global => action(self.sp.modify_global_var, &[r, op, rhs]),
                    VarScope::Player => {
                        let ep = self.b.value0(self.sp.event_player);
                        action(self.sp.modify_player_var, &[ep, r, op, rhs])
                    }
                };
                self.emit(stmt);
                return;
            }
        }
        let stmt = match scope {
            VarScope::Global => {
                let r = self.b.add(Expr::VarRef(VarScope::Global, v));
                action(self.sp.set_global_var, &[r, value])
            }
            VarScope::Player => {
                let ep = self.b.value0(self.sp.event_player);
                let r = self.b.add(Expr::VarRef(VarScope::Player, v));
                action(self.sp.set_player_var, &[ep, r, value])
            }
        };
        self.emit(stmt);
    }

    fn read_slot(&mut self, slot: u32) -> ExprId {
        if self.locals[slot as usize].owner == self.owner {
            return self.read_local(slot);
        }
        let v = self.local_var(slot);
        match self.locals[slot as usize].scope {
            VarScope::Global => self.b.add(Expr::Global(v)),
            VarScope::Player => {
                let ep = self.b.value0(self.sp.event_player);
                self.b.add(Expr::Player(ep, v))
            }
        }
    }

    /// E0466: a subroutine call where the Workshop may not evaluate it.
    pub(crate) fn conditional_sub_call(&mut self, span: Span) {
        self.err(
            "E0466",
            "a subroutine call cannot be evaluated conditionally here",
            span,
        )
        .with_note("the call is an action, so it runs before the expression it is in, whatever the condition")
        .with_help("call it in a statement first (`let v = f();`), or use an `if` statement");
    }

    /// Evaluates the arguments of a call to `fi`, left to right, matching
    /// them to parameters (`None` where the default applies).
    pub(crate) fn call_args(
        &mut self,
        fi: usize,
        recv: Option<Val>,
        args: &[Arg],
        span: Span,
        ct: super::generics::CallTypes,
    ) -> CallArgs {
        let f = self.fn_decl(fi);
        // Type arguments: what the call writes, then what its arguments give.
        let mut infer = self.begin_infer(fi, ct, span);
        let mut vals: Vec<Option<(Val, Span)>> = vec![None; f.params.len()];
        // The closures given to closure parameters, by parameter.
        let mut closures: Vec<Option<u32>> = vec![None; f.params.len()];
        let mut next = 0;
        if let Some(v) = recv
            && !vals.is_empty()
        {
            // The receiver is the first argument, and is checked as one.
            if let Some(t) = f.params[0].ty.as_ref()
                && !super::closure::is_fn_type(t)
            {
                let saved_impl = self.cur_impl;
                self.cur_impl = self.fns[fi].of_struct;
                let expected = match &infer {
                    Some(inf) => self.expected_param(inf, t),
                    None => Some(self.resolve_type(t)),
                };
                self.cur_impl = saved_impl;
                if let Some(et) = expected {
                    self.check_val(et, &v, span);
                }
                if let Some(inf) = infer.as_mut() {
                    self.infer_from(t, v.ty(), inf);
                }
            }
            let rest = self.value_args(args);
            let h = self.hazard(&rest);
            let v = self.copy_val_before(v, h);
            vals[0] = Some((v, f.name.span));
            next = 1;
        }
        // Parameter types may name `Self`.
        let saved_impl = self.cur_impl;
        for (k, a) in args.iter().enumerate() {
            let idx = match a.name {
                Some(nm) => match f.params.iter().position(|p| p.name.sym == nm.sym) {
                    Some(i) => {
                        self.note_named_arg(nm, f.params[i].name.span);
                        i
                    }
                    None => {
                        let pn = self.name(nm.sym).to_string();
                        self.err("E0447", format!("no parameter named `{pn}`"), nm.span);
                        continue;
                    }
                },
                None => {
                    while next < vals.len() && vals[next].is_some() {
                        next += 1;
                    }
                    if next >= vals.len() {
                        let n = self.name(f.name.sym).to_string();
                        self.err(
                            "E0448",
                            format!("`{n}` takes {} arguments", f.params.len()),
                            self.span_of(a.value),
                        );
                        continue;
                    }
                    next
                }
            };
            if vals[idx].is_some() {
                let pn = self.name(f.params[idx].name.sym).to_string();
                self.err(
                    "E0449",
                    format!("parameter `{pn}` given more than once"),
                    self.span_of(a.value),
                );
                continue;
            }
            self.cur_impl = self.fns[fi].of_struct;
            if let Some(t) = f.params[idx].ty.as_ref()
                && super::closure::is_fn_type(t)
            {
                // A closure is not evaluated here: it is substituted where
                // the function calls it.
                let ci = self.closure_arg(a.value, t, saved_impl);
                self.cur_impl = saved_impl;
                closures[idx] = Some(ci);
                vals[idx] = Some((Val::S(self.b.null(), Type::ERROR), self.span_of(a.value)));
                continue;
            }
            let expected = match (&infer, f.params[idx].ty.as_ref()) {
                (Some(inf), Some(t)) => self.expected_param(inf, t),
                (None, Some(t)) => Some(self.resolve_type(t)),
                // `Type::method(x)`: `x` is the receiver.
                (_, None) if f.params[idx].receiver.is_some() => self.plain_self_type(fi),
                _ => None,
            };
            self.cur_impl = saved_impl;
            let mut m = self.mark();
            let v = self.val(a.value, expected);
            if let Some(et) = expected {
                self.check_val(et, &v, self.span_of(a.value));
            }
            if let (Some(inf), Some(t)) = (infer.as_mut(), f.params[idx].ty.as_ref()) {
                self.infer_from(t, v.ty(), inf);
            }
            // Arguments are evaluated left to right: what this one's
            // statements change, the earlier ones read before them.
            for slot in vals.iter_mut() {
                if let Some((w, sp)) = slot.take() {
                    *slot = Some((self.settle_val(&mut m, w), sp));
                }
            }
            let rest = self.value_args(&args[k + 1..]);
            let h = self.hazard(&rest);
            let v = self.copy_val_before(v, h);
            vals[idx] = Some((v, self.span_of(a.value)));
        }
        if let Some(inf) = infer {
            self.finish_infer(fi, inf, span);
        }
        (vals, closures)
    }

    /// The type `self` has in `fi`, when it is one fixed type: an `impl`
    /// of a built-in type or of a struct with no type parameters.
    fn plain_self_type(&self, fi: usize) -> Option<Type> {
        if let Some(t) = self.fns[fi].self_ty {
            return Some(t);
        }
        let s = self.fns[fi].of_struct?;
        self.impl_params(fi)
            .is_empty()
            .then(|| Type::of(Base::Struct(s)))
    }

    /// The arguments that are evaluated where the call is: not a closure,
    /// which is lowered where the function calls it.
    fn value_args(&self, args: &[Arg]) -> Vec<AstExpr> {
        args.iter()
            .map(|a| a.value)
            .filter(|&v| match &self.ast.expr(v).kind {
                ExprKind::Lambda { .. } => false,
                ExprKind::Name(n) => !matches!(self.lookup(n.sym), Some(Binding::Closure(_))),
                _ => true,
            })
            .collect()
    }

    /// A call of subroutine `fi`: writes the parameter slots, calls, and
    /// (for a value) copies the result out.
    pub(crate) fn sub_call(
        &mut self,
        fi: usize,
        recv: Option<Val>,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<Val> {
        self.note_sub_call(fi, recv.is_none().then_some(args));
        let fi = self.own_copy(fi, span);
        let f = self.fn_decl(fi);
        let sub = self.fns[fi].sub?;
        let n = self.name(f.name.sym).to_string();
        let sig = self.sub_sigs.get(fi).cloned().flatten()?;
        if self.in_condition {
            self.err(
                "E0457",
                format!("`{n}` is a subroutine and cannot be called in a condition or closure"),
                span,
            )
            .with_note("the Workshop evaluates conditions and closures without running actions")
            .with_help("call it in a statement before (`let v = f();`), or in the loop body");
            return None;
        }
        if !stmt && sig.ret.is_none() {
            self.err("E0457", format!("subroutine `{n}` returns no value"), span)
                .with_help(format!("declare its result type: `fn {n}(...) -> Type`"));
            return None;
        }
        let (vals, _) = self.call_args(fi, recv, args, span, Default::default());
        // Defaults are evaluated without the caller's locals, after the
        // arguments given: what a default does (`acc += 1`) cannot change
        // a value taken before it, which is settled where it was taken.
        let given = self.mark();
        let mut marks: Vec<super::order::Mark> = Vec::new();
        let mut writes: Vec<(u32, ExprId, Type, usize)> = Vec::new();
        for (i, p) in f.params.iter().enumerate() {
            let param = &sig.params[i];
            let (v, at) = match &vals[i] {
                Some((v, _)) => (v.clone(), None),
                None => match p.default {
                    Some(d) => {
                        let saved = self.take_scopes();
                        self.push_scope();
                        let v = self.val(d, Some(param.ty));
                        self.put_scopes(saved);
                        marks.push(self.mark());
                        (v, Some(marks.len() - 1))
                    }
                    None => {
                        let pn = self.name(p.name.sym).to_string();
                        self.err("E0450", format!("missing argument `{pn}` for `{n}`"), span);
                        continue;
                    }
                },
            };
            if param.konst.is_some() {
                continue;
            }
            let leaves = self.leaves(v);
            if leaves.len() != param.slots.len() {
                continue;
            }
            for (l, slot) in leaves.iter().zip(&param.slots) {
                if let Some(s) = slot {
                    let t = self.leaf_ty(l);
                    let e = self.leaf_read(l);
                    writes.push((*s, e, t, at.map_or(0, |k| k + 1)));
                }
            }
        }
        marks.insert(0, given);
        // Latest mark first: settling at a mark inserts statements there,
        // which moves every later mark.
        let mut order: Vec<usize> = (0..writes.len()).collect();
        order.sort_by_key(|&k| std::cmp::Reverse(writes[k].3));
        for k in order {
            let (_, e, t, at) = writes[k];
            writes[k].1 = self.settle(&mut marks[at], e, t);
        }
        let mut writes: Vec<(u32, ExprId, Type)> =
            writes.into_iter().map(|(s, e, t, _)| (s, e, t)).collect();
        // A value reading a slot written before it is read first
        // (`f(b, a)` inside `f`).
        for k in 1..writes.len() {
            let reads_earlier = (0..k).any(|j| {
                let s = writes[j].0;
                let var = (self.locals[s as usize].scope, self.local_var(s));
                self.reads_var(writes[k].1, var)
            });
            if reads_earlier {
                writes[k].1 = self.force_snapshot(writes[k].1, writes[k].2);
            }
        }
        let first = self.pos;
        let before = self.blocks.last().map_or(0, Vec::len);
        let any_writes = !writes.is_empty();
        for (s, e, t) in writes {
            self.write_slot(s, e, t);
        }
        // In a subroutine, the call may re-enter its own cycle (known once
        // every body is lowered): mark where a spill would push (before
        // the argument writes, which may write the caller's own
        // parameters) and pop (after the call).
        let in_sub = self.cur_sub.is_some();
        let mut push_marked = false;
        if in_sub
            && any_writes
            && let Some(s) = self.blocks.last_mut().and_then(|b| b.get_mut(before))
        {
            super::spill::mark(s, self.sub_calls.len(), "p");
            push_marked = true;
        }
        let r = self.b.add(Expr::SubRef(sub));
        self.mark_call();
        let ci = self.sub_calls.len();
        self.call_span.push((first, self.pos + 1));
        let outer = self.loop_starts.first().copied();
        if outer.is_none()
            && let Some(f) = self.flow_frames.last_mut()
        {
            f.push(self.sub_calls.len());
        }
        self.sub_calls.push((self.owner, self.pos, fi, span, outer));
        self.sub_flow.push(CallFlow::default());
        let mut call = action(self.sp.call_subroutine, &[r]);
        if in_sub {
            super::spill::mark(&mut call, ci, if push_marked { "c" } else { "pc" });
        }
        self.emit(call);
        let Some((rt, slots)) = sig.ret else {
            return Some(Val::S(self.b.null(), Type::VOID));
        };
        if stmt {
            // The result is not used.
            return Some(Val::S(self.b.null(), Type::VOID));
        }
        // Copied now: the next call of the subroutine overwrites it.
        let tys = self.leaf_types(rt);
        let mut leaves = Vec::with_capacity(slots.len());
        let tmp = self.int.intern(&format!("_{n}"));
        for (s, t) in slots.into_iter().zip(tys) {
            let v = self.read_slot(s);
            let l = self.new_local(tmp, t);
            self.write_local(l, v);
            leaves.push(Leaf::P(Place {
                base: PlaceBase::Local(l),
                index: None,
                ty: t,
            }));
        }
        self.call_span[ci].1 = self.pos;
        Some(if rt.is_struct() {
            Val::A(rt, leaves)
        } else {
            let e = self.leaf_read(&leaves[0]);
            Val::S(e, rt)
        })
    }

    // ---------------------------------------------------------- callee side

    /// Lowers the subroutines from index `next` on, and gives the index
    /// after the last.
    pub(crate) fn lower_subroutines(&mut self, mut next: usize) -> usize {
        // Lowering one may make the copy of another, which comes last.
        while next < self.fns.len() {
            let fi = next;
            next += 1;
            let Some(sub) = self.fns[fi].sub else {
                continue;
            };
            let item = self.fn_item(fi);
            let f = self.fn_decl(fi);
            let ctx = self.fns[fi].ctx;
            self.cur_item = Some(self.fns[fi].item);
            self.begin_body(ctx);
            self.local_scope = self.sub_scope(fi);
            self.apart = self.fns[fi].left_code;
            self.testing = self.fns[fi].for_test;
            self.owner = SUB_OWNER_BASE + fi as u32;
            let fname = match self.fns[fi].copy_of.is_some() {
                true => self.subroutine_names[sub.0 as usize]
                    .clone()
                    .unwrap_or_default(),
                false => self.name(f.name.sym).to_string(),
            };
            self.owners
                .insert(self.owner, (format!("fn {fname}"), item.span));
            self.in_subroutine = true;
            self.cur_sub = Some(fi);
            self.cur_impl = self.fns[fi].of_struct;
            self.rule_event = None;
            let first = self.locals.len();
            self.bind_sub_params(fi);
            self.sub_body(fi);
            let actions = self.end_body();
            self.in_subroutine = false;
            self.cur_sub = None;
            self.cur_impl = None;
            self.sub_checks.push((fi, first, self.locals.len()));
            let disabled = item.attr(self.sym.disabled).is_some();
            if f.body.stmts.is_empty() && !disabled {
                // Declared with no rule, as the game's own exports have
                // them (a live mode calls one, 2026-10-30): calling it does
                // nothing either way, and no rule costs no elements.
                continue;
            }
            let name = self.subroutine_names[sub.0 as usize]
                .clone()
                .unwrap_or_else(|| self.name(f.name.sym).to_string());
            self.rules.push(Rule {
                name,
                event: EventHeader::Subroutine(sub),
                conditions: Vec::new(),
                actions,
                disabled,
                origin: Some(item.span),
            });
        }
        self.cur_item = None;
        self.testing = false;
        next
    }

    fn bind_sub_params(&mut self, fi: usize) {
        let f = self.fn_decl(fi);
        let Some(sig) = self.sub_sigs[fi].clone() else {
            return;
        };
        for (p, sp) in f.params.iter().zip(&sig.params) {
            // E0534 was reported for the declaration: no more errors for
            // the body's calls of it.
            if let Some(t) = p.ty.as_ref()
                && super::closure::is_fn_type(t)
            {
                let ci = self.closure_missing(t);
                self.bind_at(p.name, Binding::Closure(ci), true);
                continue;
            }
            if let Some(k) = sp.konst {
                self.bind_value(p.name, k, sp.ty, true);
                continue;
            }
            let tys = self.leaf_types(sp.ty);
            let leaves: Vec<Leaf> = sp
                .slots
                .iter()
                .zip(&tys)
                .map(|(s, &t)| match s {
                    Some(s) => Leaf::P(Place {
                        base: PlaceBase::Local(*s),
                        index: None,
                        ty: t,
                    }),
                    None => Leaf::V(self.b.null(), t),
                })
                .collect();
            if sp.ty.is_struct() {
                let a = self.new_agg(sp.ty, leaves, p.receiver == Some(Receiver::Ref));
                self.bind_at(p.name, Binding::Agg(a), true);
            } else {
                match leaves[0] {
                    Leaf::P(Place {
                        base: PlaceBase::Local(s),
                        ..
                    }) => self.bind_at(p.name, Binding::Local(s), true),
                    _ => {
                        let null = self.b.null();
                        self.bind_value(p.name, null, sp.ty, true)
                    }
                }
            }
        }
    }

    /// A subroutine's body; its final value (if it returns one) is stored
    /// in the result slots.
    fn sub_body(&mut self, fi: usize) {
        let f = self.fn_decl(fi);
        let ret = self.sub_sigs[fi].as_ref().and_then(|s| s.ret.clone());
        let stmts = &f.body.stmts;
        let mut ends_with_value = false;
        for (i, s) in stmts.iter().enumerate() {
            let last = i + 1 == stmts.len();
            let at = self.origin_at(s.span);
            let outer = std::mem::replace(&mut self.cur_src, at);
            match (&s.kind, &ret) {
                (StmtKind::Expr(e), Some((rt, _))) if last => {
                    let v = self.val(*e, Some(*rt));
                    self.check_val(*rt, &v, self.span_of(*e));
                    self.store_result(v, s.span);
                    ends_with_value = true;
                }
                (StmtKind::Return(Some(e)), Some((rt, _))) if last => {
                    let v = self.val(*e, Some(*rt));
                    self.check_val(*rt, &v, self.span_of(*e));
                    // The end of the body: no `Abort` needed.
                    self.store_result(v, s.span);
                    ends_with_value = true;
                }
                (StmtKind::If { .. }, Some((rt, _))) if last && super::call::is_value_if(s) => {
                    let v = self.value_if_val(s, Some(*rt));
                    self.check_val(*rt, &v, s.span);
                    self.store_result(v, s.span);
                    ends_with_value = true;
                }
                (StmtKind::Match { .. }, Some((rt, _)))
                    if last && !rt.is_struct() && super::call::is_value_match(s) =>
                {
                    let (e, t) = self.match_tail(s, Some(*rt));
                    let v = Val::S(e, t);
                    self.check_val(*rt, &v, s.span);
                    self.store_result(v, s.span);
                    ends_with_value = true;
                }
                _ => {
                    if last && super::scan::always_returns(s) {
                        ends_with_value = true;
                    }
                    self.stmt(s);
                }
            }
            self.cur_src = outer;
        }
        if let Some((rt, _)) = ret
            && !ends_with_value
        {
            let n = self.name(f.name.sym).to_string();
            let t = self.ty_str(rt);
            let sp = stmts.last().map_or(f.name.span, |s| s.span);
            let d = self.err(
                "E0462",
                format!("`{n}` must end with a value of type `{t}`"),
                sp,
            );
            if rt.is_struct() && stmts.last().is_some_and(super::call::is_value_match) {
                d.help.push(super::call::STRUCT_TAIL_MATCH.into());
            }
        }
    }

    /// Stores a result in the current subroutine's result slots.
    pub(crate) fn store_result(&mut self, v: Val, span: Span) {
        let Some((_, slots)) = self
            .cur_sub
            .and_then(|fi| self.sub_sigs[fi].as_ref())
            .and_then(|s| s.ret.clone())
        else {
            return;
        };
        let leaves = self.leaves(v);
        if leaves.len() != slots.len() {
            return;
        }
        let places: Vec<Place> = slots
            .iter()
            .zip(&leaves)
            .map(|(&s, l)| Place {
                base: PlaceBase::Local(s),
                index: None,
                ty: self.leaf_ty(l),
            })
            .collect();
        self.store_leaves(&places, &leaves, span);
    }

    /// `return v` in a subroutine.
    pub(crate) fn sub_return(&mut self, v: Option<AstExpr>, span: Span) {
        let ret = self
            .cur_sub
            .and_then(|fi| self.sub_sigs[fi].as_ref())
            .and_then(|s| s.ret.clone());
        match (v, ret) {
            (Some(e), Some((rt, _))) => {
                let val = self.val(e, Some(rt));
                self.check_val(rt, &val, self.span_of(e));
                self.store_result(val, span);
            }
            (None, Some((rt, _))) => {
                let t = self.ty_str(rt);
                self.err(
                    "E0462",
                    format!("`return` needs a value of type `{t}`"),
                    span,
                );
            }
            (Some(e), None) => {
                self.err(
                    "E0473",
                    "rules and subroutines cannot return a value",
                    self.span_of(e),
                )
                .with_help("declare the subroutine's result type: `fn name(...) -> Type`");
            }
            (None, None) => {}
        }
        self.emit(action(self.sp.abort, &[]));
    }

    /// Settles which subroutine calls are waits, once every body is
    /// lowered: a call is one if the subroutine may wait, that is, it
    /// waits, calls one that may, or is recursive (a cycle has no bound on
    /// its slots). Locals live only across calls that are not stay
    /// ephemeral. Then runs the checks that depend on it (W0106, and the
    /// parameters W0109 looks at). Returns `reach[a][b]`: subroutine `a`
    /// calls `b`, directly or not.
    pub(crate) fn settle_calls(&mut self) -> Vec<Vec<bool>> {
        let n = self.fns.len();
        let sub_of = |o: u32| -> Option<usize> {
            (o >= SUB_OWNER_BASE)
                .then(|| (o - SUB_OWNER_BASE) as usize)
                .filter(|&f| f < n)
        };
        let mut reach = vec![vec![false; n]; n];
        for &(o, _, g, _, _) in &self.sub_calls {
            if let Some(f) = sub_of(o) {
                reach[f][g] = true;
            }
        }
        // Transitive closure (Warshall).
        for k in 0..n {
            let via = reach[k].clone();
            for row in reach.iter_mut() {
                if row[k] {
                    for (r, &v) in row.iter_mut().zip(&via) {
                        *r |= v;
                    }
                }
            }
        }
        let mut waits = vec![false; n];
        for &(o, _) in &self.all_yields {
            if let Some(f) = sub_of(o) {
                waits[f] = true;
            }
        }
        // Subroutines that really wait (a `wait`, or a call of one that
        // does): what concurrent runs can interleave on. A recursion cycle
        // with no wait runs atomically, as its spills assume (A3).
        let really: Vec<bool> = (0..n)
            .map(|f| waits[f] || (0..n).any(|g| reach[f][g] && waits[g]))
            .collect();
        let mut real: Vec<(u32, u32)> = self.all_yields.clone();
        real.extend(
            (self.sub_calls.iter())
                .filter(|c| really[c.2])
                .map(|c| (c.0, c.1)),
        );
        real.sort_unstable();
        real.dedup();
        self.real_wait_points = real;
        self.really_waits = really;
        for (f, w) in waits.iter_mut().enumerate() {
            *w |= reach[f][f];
        }
        let may_wait: Vec<bool> = (0..n)
            .map(|f| waits[f] || (0..n).any(|g| reach[f][g] && waits[g]))
            .collect();
        // Every wait, by owner and position.
        let mut at: Vec<(u32, u32)> = self.all_yields.clone();
        at.extend(
            (self.sub_calls.iter())
                .filter(|c| may_wait[c.2])
                .map(|c| (c.0, c.1)),
        );
        at.sort_unstable();
        at.dedup();
        self.wait_points = at;
        for i in 0..self.locals.len() {
            let l = &self.locals[i];
            if l.call_yield {
                let wait = self.waits_within(l.owner, l.start, l.end);
                let l = &mut self.locals[i];
                l.ephemeral = !wait;
                l.call_yield = false;
            }
        }
        self.nonwaiting_calls = (self.sub_calls.iter().zip(&self.call_span))
            .filter(|(c, _)| !may_wait[c.2])
            .map(|(c, &(lo, hi))| (c.0, lo, hi, SUB_OWNER_BASE + c.2 as u32))
            .collect();
        // The parameters and results of a subroutine that never waits are
        // live only during a call, which the allocator keeps clear of
        // the caller's locals: they join the subroutine's ephemeral
        // locals, live for its whole body.
        for fi in (0..n).filter(|&f| !may_wait[f]) {
            let Some(sig) = &self.sub_sigs[fi] else {
                continue;
            };
            let slots: Vec<u32> = (sig.params.iter())
                .flat_map(|p| p.slots.iter().flatten().copied())
                .chain(sig.ret.iter().flat_map(|(_, v)| v.iter().copied()))
                .collect();
            for s in slots {
                let l = &mut self.locals[s as usize];
                if l.conv && !l.reeval {
                    l.pinned = false;
                    l.ephemeral = true;
                    (l.start, l.end) = (0, u32::MAX);
                }
            }
        }
        for (fi, first, last) in std::mem::take(&mut self.sub_checks) {
            let span = self.fn_decl(fi).name.span;
            if self.fns[fi].mixed {
                self.warn_shared_locals(first..last, fi, span);
            } else if self.fns[fi].left_code && self.fns[fi].runs_on_left {
                self.warn_left_locals(SUB_OWNER_BASE + fi as u32, Some(fi), span);
            } else {
                let waiting = self.params_across_waits(fi);
                if !waiting.is_empty() {
                    self.waiting_params.push((fi, waiting));
                }
            }
        }
        for (owner, span) in self.left_owners.clone() {
            self.warn_left_locals(owner, None, span);
        }
        reach
    }

    /// The locals among `ids` that live across a wait, as "`name`".
    fn locals_across_waits(&self, ids: std::ops::Range<usize>) -> Vec<String> {
        ids.filter(|&i| !self.locals[i].ephemeral && self.crosses_wait(i))
            .map(|i| format!("`{}`", self.name(self.locals[i].name)))
            .collect()
    }

    /// Whether local `i` is read on both sides of a real wait.
    fn crosses_wait(&self, i: usize) -> bool {
        let l = &self.locals[i];
        // A range ends two past the statement that reads last (the
        // allocator's margin), one past it for a loop's next turn. A wait
        // that is that statement, or follows it, is not crossed.
        let margin = match () {
            () if l.reeval => 0,
            () if self.loop_kept.contains(&(i as u32)) => 1,
            () => 2,
        };
        let end = l.end.saturating_sub(margin);
        !l.removed && self.real_waits_within(l.owner, l.start, end)
    }

    /// W0112: a `left` rule (or the subroutine `fi` that one runs), whose
    /// body is `owner`, keeps its locals in global variables. One read
    /// after a wait, or for as long as a text, an effect or a chase reads
    /// it again, is shared by the players who leave meanwhile.
    fn warn_left_locals(&mut self, owner: u32, fi: Option<usize>, span: Span) {
        let params: Vec<(u32, Sym)> = fi
            .and_then(|fi| Some((self.fn_decl(fi), self.sub_sigs[fi].as_ref()?)))
            .map(|(f, sig)| {
                let named = f.params.iter().zip(&sig.params);
                named
                    .flat_map(|(p, sp)| sp.slots.iter().flatten().map(|&s| (s, p.name.sym)))
                    .collect()
            })
            .unwrap_or_default();
        let results: Vec<u32> = fi
            .and_then(|fi| self.sub_sigs[fi].as_ref()?.ret.clone())
            .map_or(Vec::new(), |r| r.1);
        let mut shared: Vec<String> = Vec::new();
        for (i, l) in self.locals.iter().enumerate() {
            let id = i as u32;
            let param = params.iter().find(|p| p.0 == id);
            let later = (self.read_later.contains(&id) && !l.removed)
                || ((param.is_some() || !l.ephemeral) && self.crosses_wait(i));
            if l.owner != owner || results.contains(&id) || !later {
                continue;
            }
            let n = format!("`{}`", self.name(param.map_or(l.name, |p| p.1)));
            if !shared.contains(&n) {
                shared.push(n);
            }
        }
        if shared.is_empty() {
            return;
        }
        let what = if fi.is_some() {
            "this subroutine runs in a `left` rule, where its locals are global variables"
        } else {
            "the locals of a `left` rule are global variables"
        };
        let (are, them) = if shared.len() == 1 {
            ("is", "it")
        } else {
            ("are", "them")
        };
        let mut d = self
            .warn(
                "W0112",
                format!(
                    "{what}, and {} {are} read again later (after a wait, or by a text, an effect or a chase): players who leave meanwhile share {them}",
                    shared.join(", "),
                ),
                span,
            )
            .clone();
        d = d.with_note("a player who has left has no player variables to keep them in");
        if fi.is_some() {
            d = d.with_note(
                "other rules that run it are not affected: they keep their player's own",
            );
        }
        d = d.with_help("do the work before the first wait, or raise a global flag and let a global rule wait and do it");
        if let Some(last) = self.diags.list.last_mut() {
            *last = d;
        }
    }

    /// Whether a wait (or a call of a subroutine that may wait) of `owner`
    /// falls in `[start, end)`. Valid after [`Self::settle_calls`].
    fn waits_within(&self, owner: u32, start: u32, end: u32) -> bool {
        let i = self.wait_points.partition_point(|&p| p < (owner, start));
        (self.wait_points.get(i)).is_some_and(|&(o, y)| o == owner && y < end)
    }

    /// Whether a real wait (not only a recursive call) of `owner` falls in
    /// `[start, end)`: where another rule can run in between.
    fn real_waits_within(&self, owner: u32, start: u32, end: u32) -> bool {
        let w = &self.real_wait_points;
        let i = w.partition_point(|&p| p < (owner, start));
        (w.get(i)).is_some_and(|&(o, y)| o == owner && y < end)
    }

    /// A subroutine called from player and global rules keeps its locals
    /// in global variables; one that lives across a wait is then shared by
    /// every player running the subroutine at the same time. Its parameter
    /// and result slots are too.
    /// The parameters of subroutine `fi` live across a wait in its body,
    /// as "`name`".
    fn params_across_waits(&self, fi: usize) -> Vec<String> {
        let Some(sig) = &self.sub_sigs[fi] else {
            return Vec::new();
        };
        let f = self.fn_decl(fi);
        let mut out = Vec::new();
        for (p, sp) in f.params.iter().zip(&sig.params) {
            let crosses = sp.slots.iter().flatten().any(|&s| {
                let l = &self.locals[s as usize];
                self.real_waits_within(l.owner, l.start, l.end)
            });
            if crosses {
                out.push(format!("`{}`", self.name(p.name.sym)));
            }
        }
        out
    }

    /// W0109: a subroutine that reads a parameter after a wait, called
    /// from more than one rule. Two rules running it at once (for the same
    /// player, if it is per player) share the parameter's variable.
    fn warn_waiting_params(&mut self, reach: &[Vec<bool>]) {
        let n = self.fns.len();
        for (fi, names) in std::mem::take(&mut self.waiting_params) {
            // Calls from its own recursion cycle re-enter it (E0464); they
            // are not other rules.
            let in_cycle = |o: u32| {
                o >= SUB_OWNER_BASE && ((o - SUB_OWNER_BASE) as usize) < n && {
                    let g = (o - SUB_OWNER_BASE) as usize;
                    g == fi || reach[fi][g]
                }
            };
            let mut owners: Vec<u32> = (self.sub_calls.iter())
                .filter(|c| c.2 == fi && !in_cycle(c.0))
                .map(|c| c.0)
                .collect();
            owners.sort_unstable();
            owners.dedup();
            if owners.len() < 2 {
                continue;
            }
            let f = self.fn_decl(fi);
            let (n, span) = (self.name(f.name.sym).to_string(), f.name.span);
            let one = names.len() == 1;
            self.warn(
                "W0109",
                format!(
                    "`{n}` reads {} after a wait and is called from {} rules: a call made during the wait overwrites {}",
                    names.join(", "),
                    owners.len(),
                    if one { "it" } else { "them" }
                ),
                span,
            )
            .with_note("a subroutine's parameters are variables of its own (per player for `#[subroutine(player)]`), not of each call")
            .with_help("make sure only one rule runs it at a time, or read the parameters before the first wait");
        }
    }

    fn warn_shared_locals(&mut self, locals: std::ops::Range<usize>, fi: usize, span: Span) {
        let mut shared = self.locals_across_waits(locals);
        shared.extend(self.params_across_waits(fi));
        if shared.is_empty() {
            return;
        }
        self.warn(
            "W0106",
            format!(
                "this subroutine is called from player and global rules, so its locals are global variables, and {} {} across a wait: players running it at once share {}",
                shared.join(", "),
                if shared.len() == 1 { "lives" } else { "live" },
                if shared.len() == 1 { "it" } else { "them" }
            ),
            span,
        )
        .with_help(
            "finish with them before the first wait, or work them out again after it; or give the global rules a subroutine of their own and mark this one `#[subroutine(player)]`, which keeps the locals per player (a global rule has none: E0504); or mark it `#[subroutine(global)]` if only one caller runs it at a time",
        );
    }

    /// E0464: in a cycle of subroutine calls, a variable of a subroutine
    /// that is live across a call back into the cycle would be overwritten
    /// by the inner run (slots are static; there is no call stack).
    /// Whether local `id` is read after the call statement at `y + 1`
    /// (the argument reads before it do not count), or anywhere in the
    /// loop around it, which runs again after the call.
    fn read_after(&self, id: u32, y: u32, outer: Option<u32>, flow: &CallFlow) -> bool {
        if let Some(ls) = outer {
            // The loop runs again: any read in it, or after it, counts.
            let from = ls.min(y + 1);
            return self.sub_reads.iter().any(|&(l, r)| l == id && r >= from);
        }
        self.sub_reads.iter().enumerate().any(|(i, &(l, r))| {
            l == id
                && r > y
                && flow.exit.is_none_or(|x| i < x)
                && !flow.skips.iter().any(|&(a, b)| a <= i && i < b)
        })
    }

    /// After an `if` or `match`: arm `k` holds the calls from `calls[k]`
    /// on, and its reads end at `ends[k]` (an index into `sub_reads`). The
    /// later arms never run after a call in an earlier one.
    pub(crate) fn skip_other_arms(&mut self, calls: &[usize], ends: &[usize]) {
        let Some(&last) = ends.last() else {
            return;
        };
        if calls.len() != ends.len() {
            return;
        }
        let total = self.sub_calls.len();
        for k in 0..calls.len() {
            if ends[k] >= last {
                continue;
            }
            let to = calls.get(k + 1).copied().unwrap_or(total);
            for i in calls[k]..to {
                if self.sub_calls[i].4.is_none() {
                    self.sub_flow[i].skips.push((ends[k], last));
                }
            }
        }
    }

    /// `reach[a][b]`: subroutine `a` calls `b`, directly or not (from
    /// [`Self::settle_calls`]).
    /// Re-entering calls save what is live across them (A3, `spill.rs`);
    /// E0464 remains for live array values, which a stack of single values
    /// cannot hold yet. Returns the spills: call index and the locals it
    /// saves, in push order.
    pub(crate) fn check_recursion(&mut self, reach: &[Vec<bool>]) -> Vec<(usize, Vec<u32>)> {
        let n = self.fns.len();
        let sub_of = |o: u32| -> Option<usize> {
            (o >= SUB_OWNER_BASE)
                .then(|| (o - SUB_OWNER_BASE) as usize)
                .filter(|&f| f < n)
        };
        self.warn_waiting_params(reach);
        let ret_slots: Vec<u32> = (self.sub_sigs.iter().flatten())
            .flat_map(|s| s.ret.iter().flat_map(|(_, v)| v.clone()))
            .collect();
        let mut done: Vec<u32> = Vec::new();
        let mut spills = Vec::new();
        let calls = self.sub_calls.clone();
        let flows = self.sub_flow.clone();
        for (ci, (o, y, g, span, outer)) in calls.into_iter().enumerate() {
            let Some(f) = sub_of(o) else { continue };
            // The call re-enters `f` when `g` leads back to it.
            if !(g == f || reach[g][f]) {
                continue;
            }
            let live: Vec<u32> = (self.locals.iter().enumerate())
                .map(|(id, l)| (id as u32, l))
                .filter(|&(id, l)| {
                    l.owner == o
                        && !l.removed
                        && !ret_slots.contains(&id)
                        && y >= l.start
                        && self.read_after(id, y, outer, &flows[ci])
                })
                .map(|(id, _)| id)
                .collect();
            if live.is_empty() {
                continue;
            }
            let arrays: Vec<u32> = (live.iter().copied())
                .filter(|&id| self.locals[id as usize].ty.depth > 0)
                .collect();
            if arrays.is_empty() {
                spills.push((ci, live));
                continue;
            }
            let live: Vec<u32> = arrays.into_iter().filter(|id| !done.contains(id)).collect();
            if live.is_empty() {
                continue;
            }
            done.extend(&live);
            let (fname, gname) = (
                self.name(self.fn_decl(f).name.sym).to_string(),
                self.name(self.fn_decl(g).name.sym).to_string(),
            );
            // Parameter slots are named `{fname}_{param}`: show the param.
            let prefix = format!("{fname}_");
            // Temporaries the compiler made (`_t`, `_arg`) hold copies of
            // what is named; they are named only when nothing else is.
            let mut names: Vec<String> = live
                .iter()
                .map(|&id| {
                    let n = self.name(self.locals[id as usize].name);
                    n.strip_prefix(&prefix).unwrap_or(n).to_string()
                })
                .collect();
            let temp = |n: &String| n == "_t" || n == "_arg";
            if names.iter().any(|n| !temp(n)) {
                names.retain(|n| !temp(n));
            }
            let names: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
            let what = if g == f {
                format!("this recursive call to `{gname}`")
            } else {
                format!("this call to `{gname}`, which calls `{fname}` again,")
            };
            self.err(
                "E0464",
                format!(
                    "{} {} live across {what} and would be overwritten: array values are not saved",
                    names.join(", "),
                    if names.len() == 1 { "is" } else { "are" },
                ),
                span,
            )
            .with_note("values live across a re-entering call are saved on a stack, but an array value is not yet: the game's limit on arrays nested in an array is not measured")
            .with_help("use the array before the call, pass it on as an argument, or keep it in a global or player variable");
        }
        self.warn_waiting_spills(&spills, reach);
        spills
    }

    /// W0110: a recursion that saves values on the stack and waits while
    /// they are saved, entered from more than one rule. Runs that overlap
    /// push and pop in between each other's frames (one stack per scope;
    /// per player for player subroutines).
    fn warn_waiting_spills(&mut self, spills: &[(usize, Vec<u32>)], reach: &[Vec<bool>]) {
        let n = self.fns.len();
        let sub_of = |o: u32| {
            (o >= SUB_OWNER_BASE)
                .then(|| (o - SUB_OWNER_BASE) as usize)
                .filter(|&f| f < n)
        };
        // Each waiting cycle that spills: a member, the stack's scope, and
        // the callers that enter it from outside.
        let mut cycles: Vec<(usize, VarScope, Vec<u32>)> = Vec::new();
        for (ci, locals) in spills {
            let (o, _, g, _, _) = self.sub_calls[*ci];
            if !self.really_waits.get(g).copied().unwrap_or(false) {
                continue;
            }
            let Some(f) = sub_of(o) else { continue };
            let in_cycle = |h: usize| h == f || (reach[f][h] && reach[h][f]);
            if cycles.iter().any(|c| in_cycle(c.0)) {
                continue;
            }
            let mut entries: Vec<u32> = (self.sub_calls.iter())
                .filter(|c| in_cycle(c.2) && sub_of(c.0).is_none_or(|h| !in_cycle(h)))
                .map(|c| c.0)
                .collect();
            entries.sort_unstable();
            entries.dedup();
            let scope = self.locals[locals[0] as usize].scope;
            cycles.push((f, scope, entries));
        }
        for (f, scope, _) in &cycles {
            // Every rule that runs a waiting, spilling recursion on this
            // stack.
            let mut all: Vec<u32> = (cycles.iter())
                .filter(|c| c.1 == *scope)
                .flat_map(|c| c.2.iter().copied())
                .collect();
            all.sort_unstable();
            all.dedup();
            if all.len() < 2 {
                continue;
            }
            let fd = self.fn_decl(*f);
            let (name, span) = (self.name(fd.name.sym).to_string(), fd.name.span);
            self.warn(
                "W0110",
                format!(
                    "`{name}` saves values on the stack across a recursive call that waits, and {} callers start recursion that does: runs that overlap mix their saved values",
                    all.len()
                ),
                span,
            )
            .with_note("recursive calls keep the caller's values on one stack (per player for `#[subroutine(player)]`)")
            .with_help("make sure only one rule runs it at a time, or wait only outside the recursion");
        }
    }
}

/// What [`Lowerer::call_args`] gives: each parameter's argument, and the
/// closure given to each closure parameter.
pub(crate) type CallArgs = (Vec<Option<(Val, Span)>>, Vec<Option<u32>>);
