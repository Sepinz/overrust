//! What source code may do, judged on the syntax tree before it is
//! lowered.
//!
//! Lowering sometimes has to choose a form before it lowers the code that
//! decides whether the form is safe: whether an expression function's
//! argument can be put where the parameter is read, or whether `for x in
//! arr` may read `arr` live. These answers are cautious: "may emit" and
//! "may write" are true whenever they cannot be ruled out.

use super::{ItemRef, Lowerer};
use overrust_syntax::Sym;
use overrust_syntax::ast::{
    Block, Else, ExprId as AstExpr, ExprKind, FnDecl, ForBind, ItemKind, Stmt, StmtKind,
};

impl Lowerer<'_> {
    /// The declaration of user function `fi` (a method's too).
    pub(crate) fn decl_of(&self, fi: usize) -> Option<&overrust_syntax::ast::FnDecl> {
        match &self.fn_item(fi).kind {
            ItemKind::Fn(f) => Some(f),
            _ => None,
        }
    }

    /// The user function `e` calls directly, if it calls one: a function,
    /// `Type::f(..)`, or a method of a struct.
    pub(crate) fn callee_of(&self, e: AstExpr) -> Option<usize> {
        let id = match &self.ast.expr(e).kind {
            ExprKind::Call { callee, .. } => match &self.ast.expr(*callee).kind {
                ExprKind::Name(i) => *i,
                ExprKind::Path(segs) => return self.path_fn(segs),
                _ => return None,
            },
            ExprKind::MethodCall { recv, method, .. } => {
                if let Some(rt) = self.peek_struct(*recv)
                    && rt.depth == 0
                {
                    return self.method_of(rt, method.sym);
                }
                *method
            }
            _ => return None,
        };
        match self.item(&id) {
            Some(ItemRef::Fn(fi)) => Some(usize::from(*fi)),
            _ => None,
        }
    }

    /// Whether calling `fi` may run actions before the expression it is
    /// in: it has statements, is a subroutine, or calls such a function.
    pub(crate) fn fn_emits(&self, fi: usize) -> bool {
        self.fn_emits_in(fi, &mut Vec::new())
    }

    fn fn_emits_in(&self, fi: usize, seen: &mut Vec<usize>) -> bool {
        if seen.contains(&fi) {
            return true;
        }
        // Remembered: a function called from many places would otherwise
        // be walked once per path to it, twice as often per level.
        if let Some(&e) = self.emits_memo.borrow().get(&fi) {
            return e;
        }
        let e = self.fn_emits_walk(fi, seen, true);
        self.emits_memo.borrow_mut().insert(fi, e);
        e
    }

    /// [`Self::fn_emits`] for a call that passes `closures` to its closure
    /// parameters: a function that only calls closures that run nothing
    /// first emits nothing of its own.
    pub(crate) fn fn_emits_with(&self, fi: usize, closures: &[Option<u32>]) -> bool {
        let pure = closures
            .iter()
            .flatten()
            .all(|&c| !self.closures[c as usize].may_emit);
        if pure && self.calls_own_closure(fi) {
            return self.fn_emits_walk(fi, &mut Vec::new(), false);
        }
        self.fn_emits(fi)
    }

    fn fn_emits_walk(&self, fi: usize, seen: &mut Vec<usize>, own_closure: bool) -> bool {
        seen.push(fi);
        let Some(f) = self.decl_of(fi) else {
            return true;
        };
        if self.fns[fi].sub.is_some() {
            return true;
        }
        // Only a single expression (or `if c { a } else { b }`) emits
        // nothing of its own.
        let expression = f.body.stmts.len() == 1
            && f.ret.is_some()
            && (matches!(f.body.stmts[0].kind, StmtKind::Expr(_))
                || super::call::is_value_tail(&f.body.stmts[0]));
        // A `?` emits the test that leaves the function. A closure
        // parameter called directly runs whatever the closure's body does.
        !expression
            || (own_closure && self.calls_own_closure(fi))
            || self.block_any(&f.body, &mut |l, e| {
                matches!(l.ast.expr(e).kind, ExprKind::Try(_)) || l.call_emits(e, &mut seen.clone())
            })
    }

    /// Whether the body of user function `fi` contains a closure.
    pub(crate) fn fn_has_closure(&self, fi: usize) -> bool {
        self.decl_of(fi).is_some_and(|f| {
            self.block_any(&f.body, &mut |l, x| {
                matches!(l.ast.expr(x).kind, ExprKind::Lambda { .. })
            })
        })
    }

    /// Whether the lowered value `e` reads the element or index of the
    /// closure being lowered.
    pub(crate) fn reads_closure_element(&self, e: overrust_workshop::ExprId) -> bool {
        use overrust_workshop::Expr;
        match self.b.get(e) {
            Expr::Value(v, args) => {
                *v == self.sp.current_array_element
                    || *v == self.sp.current_array_index
                    || args.iter().any(|&a| self.reads_closure_element(a))
            }
            Expr::Player(p, _) => self.reads_closure_element(*p),
            _ => false,
        }
    }

    /// Whether evaluating the expression may run actions first: it calls a
    /// function that does.
    pub(crate) fn expr_emits(&self, e: AstExpr) -> bool {
        self.expr_any(e, &mut |l, x| l.call_emits(x, &mut Vec::new()))
    }

    /// Whether evaluating `e` has an effect (D1, for W0102): it calls a
    /// subroutine or a function that runs an action, writes a variable
    /// (through `&mut` too), loops, or calls a closure. Unlike
    /// [`Self::expr_emits`], which lowering asks, the temporaries a `let`
    /// lowers to and the `Set` of a `return` are not effects: a function
    /// that only computes its result has none however many statements it
    /// takes. Cautious: an assignment or a loop counts, even of a local.
    pub(crate) fn expr_acts(&self, e: AstExpr) -> bool {
        self.expr_acts_in(e, &mut Vec::new())
    }

    fn expr_acts_in(&self, e: AstExpr, seen: &mut Vec<usize>) -> bool {
        self.expr_any(e, &mut |l, x| {
            l.is_closure_call(x) || l.user_callees(x).into_iter().any(|fi| l.fn_acts(fi, seen))
        })
    }

    /// [`Self::expr_acts`] of calling user function `fi`. A function met
    /// again in one question answers no: the walk that met it first sees
    /// all it does.
    fn fn_acts(&self, fi: usize, seen: &mut Vec<usize>) -> bool {
        if seen.contains(&fi) {
            return false;
        }
        seen.push(fi);
        let Some(f) = self.decl_of(fi) else {
            return true;
        };
        self.fns[fi].sub.is_some()
            || self.calls_own_closure(fi)
            || self.stmts_act(&f.body.stmts, true, seen)
    }

    /// Whether running `stmts` has an effect; `tail`: their last gives the
    /// function's value.
    fn stmts_act(&self, stmts: &[Stmt], tail: bool, seen: &mut Vec<usize>) -> bool {
        let last = stmts.len().saturating_sub(1);
        stmts
            .iter()
            .enumerate()
            .any(|(i, s)| self.stmt_acts(s, tail && i == last, seen))
    }

    fn stmt_acts(&self, s: &Stmt, tail: bool, seen: &mut Vec<usize>) -> bool {
        match &s.kind {
            StmtKind::Let { init, .. } => init.is_some_and(|e| self.expr_acts_in(e, seen)),
            StmtKind::Return(e) => e.is_some_and(|e| self.expr_acts_in(e, seen)),
            StmtKind::Expr(e) if tail => self.expr_acts_in(*e, seen),
            StmtKind::LetElse { init, els, .. } => {
                self.expr_acts_in(*init, seen) || self.stmts_act(&els.stmts, false, seen)
            }
            StmtKind::If {
                cond, then, els, ..
            } => {
                self.expr_acts_in(*cond, seen)
                    || self.stmts_act(&then.stmts, tail, seen)
                    || match els {
                        Some(Else::Block(b)) => self.stmts_act(&b.stmts, tail, seen),
                        Some(Else::If(s)) => self.stmt_acts(s, tail, seen),
                        None => false,
                    }
            }
            StmtKind::Match { scrutinee, arms } => {
                self.expr_acts_in(*scrutinee, seen)
                    || arms
                        .iter()
                        .any(|a| self.stmts_act(&a.body.stmts, tail, seen))
            }
            StmtKind::Block(b) => self.stmts_act(&b.stmts, tail, seen),
            StmtKind::Break | StmtKind::Continue => false,
            // An action or any other statement whose value is dropped, an
            // assignment, a loop.
            StmtKind::Expr(_)
            | StmtKind::Assign { .. }
            | StmtKind::While { .. }
            | StmtKind::For { .. }
            | StmtKind::Loop { .. } => true,
        }
    }

    /// Whether `e` calls a closure parameter in scope (`pred(x)`), which
    /// may run anything.
    pub(crate) fn is_closure_call(&self, e: AstExpr) -> bool {
        matches!(&self.ast.expr(e).kind, ExprKind::Call { callee, .. }
            if matches!(&self.ast.expr(*callee).kind, ExprKind::Name(i)
                if matches!(self.lookup(i.sym), Some(super::Binding::Closure(_)))))
    }

    fn call_emits(&self, e: AstExpr, seen: &mut Vec<usize>) -> bool {
        self.callee_of(e)
            .is_some_and(|fi| self.fn_emits_in(fi, seen))
    }

    /// Whether running `b` may wait (`wait`, `wait_until`, a subroutine,
    /// or a function that does), so that other rules run in between and
    /// may change any global or player variable.
    pub(crate) fn block_may_wait(&self, b: &Block) -> bool {
        let mut seen = Vec::new();
        self.block_any(b, &mut |l, e| l.expr_waits(e, &mut seen))
    }

    fn expr_waits(&self, e: AstExpr, seen: &mut Vec<usize>) -> bool {
        // An action is the same called as `wait(1)` or as `(1).wait()`.
        let action = match &self.ast.expr(e).kind {
            ExprKind::Call { callee, .. } => match &self.ast.expr(*callee).kind {
                ExprKind::Name(i) => Some(i.sym),
                _ => None,
            },
            ExprKind::MethodCall { method, .. } => Some(method.sym),
            _ => None,
        };
        if action.is_some_and(|a| matches!(self.name(a), "wait" | "wait_until" | "call_subroutine"))
        {
            return true;
        }
        let fis = self.user_callees(e);
        if !fis.is_empty() {
            return fis.into_iter().any(|fi| {
                if seen.contains(&fi) {
                    return false;
                }
                seen.push(fi);
                self.fns[fi].sub.is_some()
                    || self.calls_own_closure(fi)
                    || self
                        .decl_of(fi)
                        .is_some_and(|f| self.call_any(f, &mut |l, x| l.expr_waits(x, seen)))
            });
        }
        self.is_closure_call(e)
    }

    /// Whether running `b` may change the variable `sym` names: it assigns
    /// it or an element of it, pushes or removes on it, or calls a function
    /// that does (a function can reach only globals and player variables).
    pub(crate) fn block_may_write(&self, b: &Block, sym: Sym) -> bool {
        self.block_writes(b, sym, &mut Vec::new())
    }

    fn block_writes(&self, b: &Block, sym: Sym, seen: &mut Vec<usize>) -> bool {
        self.stmts_write(&b.stmts, sym, seen)
    }

    fn stmts_write(&self, stmts: &[Stmt], sym: Sym, seen: &mut Vec<usize>) -> bool {
        stmts.iter().any(|s| match &s.kind {
            StmtKind::Assign { target, value, .. } => {
                self.roots_include(*target, sym)
                    || self.expr_calls_writer(*target, sym, seen)
                    || self.expr_calls_writer(*value, sym, seen)
            }
            StmtKind::Expr(e) => {
                let mutates = matches!(
                    &self.ast.expr(*e).kind,
                    ExprKind::MethodCall { recv, method, .. }
                        if self.roots_include(*recv, sym)
                            && (matches!(self.name(method.sym), "push" | "remove" | "remove_at")
                                || self.mut_self(*e))
                );
                mutates || self.expr_calls_writer(*e, sym, seen)
            }
            StmtKind::Let { init, .. } => {
                init.is_some_and(|e| self.expr_calls_writer(e, sym, seen))
            }
            StmtKind::Return(e) => e.is_some_and(|e| self.expr_calls_writer(e, sym, seen)),
            StmtKind::LetElse { init, els, .. } => {
                self.expr_calls_writer(*init, sym, seen) || self.block_writes(els, sym, seen)
            }
            StmtKind::If {
                cond, then, els, ..
            } => {
                self.expr_calls_writer(*cond, sym, seen)
                    || self.block_writes(then, sym, seen)
                    || match els {
                        Some(Else::Block(b)) => self.block_writes(b, sym, seen),
                        Some(Else::If(s)) => {
                            self.stmts_write(std::slice::from_ref(&**s), sym, seen)
                        }
                        None => false,
                    }
            }
            StmtKind::While { cond, body } => {
                self.expr_calls_writer(*cond, sym, seen) || self.block_writes(body, sym, seen)
            }
            StmtKind::For {
                var,
                bind,
                iter,
                step,
                body,
            } => {
                var.sym == sym
                    || matches!(bind, ForBind::Player(p) if self.expr_calls_writer(*p, sym, seen))
                    || self.expr_calls_writer(*iter, sym, seen)
                    || step.is_some_and(|e| self.expr_calls_writer(e, sym, seen))
                    || self.block_writes(body, sym, seen)
            }
            StmtKind::Loop { body } | StmtKind::Block(body) => self.block_writes(body, sym, seen),
            StmtKind::Match { scrutinee, arms } => {
                self.expr_calls_writer(*scrutinee, sym, seen)
                    || arms.iter().any(|a| self.block_writes(&a.body, sym, seen))
            }
            StmtKind::Break | StmtKind::Continue => false,
        })
    }

    /// Whether `e` calls a function whose body may write `sym`.
    pub(crate) fn expr_calls_writer(&self, e: AstExpr, sym: Sym, seen: &mut Vec<usize>) -> bool {
        self.expr_any(e, &mut |l, x| {
            l.is_closure_call(x)
                || l.var_action_names(x, sym)
                || l.user_callees(x).into_iter().any(|fi| {
                    if seen.contains(&fi) {
                        return false;
                    }
                    seen.push(fi);
                    l.fns[fi].sub.is_some()
                        || l.calls_own_closure(fi)
                        || l.decl_of(fi).is_some_and(|f| {
                            let mut defaults = f.params.iter().filter_map(|p| p.default);
                            defaults.any(|d| l.expr_calls_writer(d, sym, seen))
                                || l.block_writes(&f.body, sym, seen)
                        })
                })
        })
    }

    /// Whether `e` calls a catalog action that writes a variable it is
    /// given by name (`set_global_var`, `modify_player_var`, `chase_*_var_*`,
    /// the `For` forms) and names `sym` in its arguments.
    fn var_action_names(&self, e: AstExpr, sym: Sym) -> bool {
        // A catalog action is the same called as `f(a, b)` or as
        // `a.f(b)`: the receiver is its first argument.
        let (name, recv, args) = match &self.ast.expr(e).kind {
            ExprKind::Call { callee, args } => {
                let ExprKind::Name(i) = &self.ast.expr(*callee).kind else {
                    return false;
                };
                if self.callee_of(e).is_some() {
                    return false;
                }
                (i.sym, None, args)
            }
            ExprKind::MethodCall { recv, method, args } => (method.sym, Some(*recv), args),
            _ => return false,
        };
        let Some(a) = self.cat.action_by_ident(self.name(name)) else {
            return false;
        };
        let names = |x: AstExpr| {
            self.expr_any(
                x,
                &mut |l, y| matches!(&l.ast.expr(y).kind, ExprKind::Name(n) if n.sym == sym),
            )
        };
        self.cat
            .action(a)
            .params
            .iter()
            .any(|p| p.ty.base == overrust_catalog::BaseTy::Var)
            && (recv.is_some_and(names) || args.iter().any(|a| names(a.value)))
    }

    /// The functions of the program `e` may call. A method call may call
    /// any method of its name, of any struct: which struct the receiver
    /// has depends on names the analysis (which runs before the scope is
    /// lowered) cannot bind exactly, a local shadowed by another type or a
    /// parameter of a called function. So the answer is the union of them
    /// all, and the call writes, waits or loops if any of them does.
    fn user_callees(&self, e: AstExpr) -> Vec<usize> {
        match &self.ast.expr(e).kind {
            ExprKind::MethodCall { .. } => self.callees_of(e),
            // `Self::m(..)` is the method of the impl the code belongs to,
            // which is not the impl being lowered when the code is a called
            // body (`cur_impl`): every method of that name. So is
            // `Type::m(..)` where `Type` is not a plain struct name.
            ExprKind::Call { callee, .. } => match &self.ast.expr(*callee).kind {
                ExprKind::Path(segs) if segs.len() == 2 && !self.is_struct_name(&segs[0]) => {
                    let m = segs[1].sym;
                    self.all_methods_named(m)
                }
                _ => self.callee_of(e).into_iter().collect(),
            },
            _ => self.callee_of(e).into_iter().collect(),
        }
    }

    /// Whether `id` names a struct item (not `Self`, an enum or anything
    /// that depends on where the code is lowered).
    fn is_struct_name(&self, id: &overrust_syntax::ast::Ident) -> bool {
        self.name(id.sym) != "Self" && matches!(self.item(id), Some(ItemRef::Struct(_)))
    }

    /// Whether the variable `sym` may be what `e` assigns or mutates:
    /// `a` for `a`, `a[i]`, `(a)`; for `p.v` both `v` (a player variable)
    /// and whatever `p` is rooted in (a struct). Which of the two it is
    /// depends on the type `p` has where the code is lowered, so both count.
    fn roots_include(&self, e: AstExpr, sym: Sym) -> bool {
        match &self.ast.expr(e).kind {
            ExprKind::Name(i) => i.sym == sym,
            ExprKind::Paren(x) => self.roots_include(*x, sym),
            ExprKind::Index { base, .. } => self.roots_include(*base, sym),
            ExprKind::Field { base, field } => field.sym == sym || self.roots_include(*base, sym),
            _ => false,
        }
    }

    /// Whether method call `e` calls a `&mut self` method.
    fn mut_self(&self, e: AstExpr) -> bool {
        self.user_callees(e)
            .into_iter()
            .filter_map(|fi| self.decl_of(fi))
            .filter_map(|f| f.params.first())
            .any(|p| p.receiver == Some(overrust_syntax::ast::Receiver::RefMut))
    }

    /// The variable an assignment target or receiver is rooted in:
    /// `a` for `a`, `a[i][j]`, `a.f` (a struct) and `(a)`; `v` for `p.v`.
    pub(crate) fn root_sym(&self, e: AstExpr) -> Option<Sym> {
        match &self.ast.expr(e).kind {
            ExprKind::Name(i) => Some(i.sym),
            ExprKind::Paren(x) => self.root_sym(*x),
            ExprKind::Index { base, .. } => self.root_sym(*base),
            ExprKind::Field { base, .. } if self.peek_struct(*base).is_some() => {
                self.root_sym(*base)
            }
            ExprKind::Field { field, .. } => Some(field.sym),
            _ => None,
        }
    }

    /// Whether `f` holds for `e` or any expression inside it.
    pub(crate) fn expr_any(&self, e: AstExpr, f: &mut dyn FnMut(&Self, AstExpr) -> bool) -> bool {
        if f(self, e) {
            return true;
        }
        let sub = |x: AstExpr, f: &mut dyn FnMut(&Self, AstExpr) -> bool| self.expr_any(x, f);
        match &self.ast.expr(e).kind {
            ExprKind::Name(_)
            | ExprKind::Path(_)
            | ExprKind::Num(_)
            | ExprKind::Str(_)
            | ExprKind::Bool(_)
            | ExprKind::Null
            | ExprKind::Error => false,
            ExprKind::Call { callee, args } => {
                sub(*callee, f) || args.iter().any(|a| sub(a.value, f))
            }
            ExprKind::MethodCall { recv, args, .. } => {
                sub(*recv, f) || args.iter().any(|a| sub(a.value, f))
            }
            ExprKind::Macro { args, .. } => args.iter().any(|a| sub(a.value, f)),
            ExprKind::Field { base, .. } => sub(*base, f),
            ExprKind::Index { base, index } => sub(*base, f) || sub(*index, f),
            ExprKind::Unary { expr, .. }
            | ExprKind::Paren(expr)
            | ExprKind::Try(expr)
            | ExprKind::Cast { expr, .. } => sub(*expr, f),
            ExprKind::Binary { lhs, rhs, .. } => sub(*lhs, f) || sub(*rhs, f),
            ExprKind::Range { lo, hi, .. } => sub(*lo, f) || sub(*hi, f),
            ExprKind::Array(xs) => xs.iter().any(|&x| sub(x, f)),
            ExprKind::If {
                cond, then, els, ..
            } => sub(*cond, f) || sub(*then, f) || sub(*els, f),
            ExprKind::Match { scrutinee, arms } => {
                sub(*scrutinee, f)
                    || arms
                        .iter()
                        .any(|a| a.patterns.iter().any(|&p| sub(p, f)) || sub(a.value, f))
            }
            ExprKind::Lambda { body, .. } => sub(*body, f),
            ExprKind::Struct { fields, base, .. } => {
                fields.iter().any(|x| sub(x.value, f)) || base.is_some_and(|b| sub(b, f))
            }
        }
    }

    /// Whether `f` holds for an expression a call of `decl` may evaluate:
    /// in its body, or a parameter's default. Every default counts, also
    /// one this call gives a value for.
    fn call_any(&self, decl: &FnDecl, f: &mut dyn FnMut(&Self, AstExpr) -> bool) -> bool {
        let mut defaults = decl.params.iter().filter_map(|p| p.default);
        defaults.any(|d| self.expr_any(d, f)) || self.block_any(&decl.body, f)
    }

    /// Whether `f` holds for an expression anywhere in `b`.
    pub(crate) fn block_any(&self, b: &Block, f: &mut dyn FnMut(&Self, AstExpr) -> bool) -> bool {
        self.stmts_any(&b.stmts, f)
    }

    /// [`Self::block_any`] for a run of statements.
    pub(crate) fn stmts_any(
        &self,
        stmts: &[Stmt],
        f: &mut dyn FnMut(&Self, AstExpr) -> bool,
    ) -> bool {
        stmts.iter().any(|s| self.stmt_any(&s.kind, f))
    }

    /// Whether `s` holds a `?` anywhere: a function whose body does returns
    /// early, as with `return`.
    pub(crate) fn has_try(&self, s: &StmtKind) -> bool {
        self.stmt_any(s, &mut |l, e| {
            matches!(l.ast.expr(e).kind, ExprKind::Try(_))
        })
    }

    fn stmt_any(&self, s: &StmtKind, f: &mut dyn FnMut(&Self, AstExpr) -> bool) -> bool {
        match s {
            StmtKind::Let { init, .. } => init.is_some_and(|e| self.expr_any(e, f)),
            StmtKind::Assign { target, value, .. } => {
                self.expr_any(*target, f) || self.expr_any(*value, f)
            }
            StmtKind::Expr(e) => self.expr_any(*e, f),
            StmtKind::Return(e) => e.is_some_and(|e| self.expr_any(e, f)),
            StmtKind::LetElse { init, els, .. } => {
                self.expr_any(*init, f) || self.block_any(els, f)
            }
            StmtKind::If {
                cond, then, els, ..
            } => {
                self.expr_any(*cond, f)
                    || self.block_any(then, f)
                    || match els {
                        Some(Else::Block(b)) => self.block_any(b, f),
                        Some(Else::If(s)) => self.stmt_any(&s.kind, f),
                        None => false,
                    }
            }
            StmtKind::While { cond, body } => self.expr_any(*cond, f) || self.block_any(body, f),
            StmtKind::For {
                var: _,
                bind,
                iter,
                step,
                body,
            } => {
                matches!(bind, ForBind::Player(p) if self.expr_any(*p, f))
                    || self.expr_any(*iter, f)
                    || step.is_some_and(|e| self.expr_any(e, f))
                    || self.block_any(body, f)
            }
            StmtKind::Loop { body } | StmtKind::Block(body) => self.block_any(body, f),
            StmtKind::Match { scrutinee, arms } => {
                self.expr_any(*scrutinee, f) || arms.iter().any(|a| self.block_any(&a.body, f))
            }
            StmtKind::Break | StmtKind::Continue => false,
        }
    }
}

impl Lowerer<'_> {
    /// Whether the variable `src` still holds what an option test read from
    /// it while `stmts` run, and a name `bound` standing for that value
    /// can read `src` directly instead of a copy of it.
    ///
    /// Cautious: false whenever `stmts` may write `src` or `bound` (an
    /// assignment, an element or field of either, a call of a function
    /// that does, a subroutine or a closure), may wait (so that other rules
    /// run and write a global or player variable), may start another rule,
    /// or hold a loop.
    pub(crate) fn keeps_variable(&self, stmts: &[Stmt], src: Sym, bound: Sym) -> bool {
        !self.stmts_write(stmts, src, &mut Vec::new())
            && !self.stmts_write(stmts, bound, &mut Vec::new())
            && !self.stmts_any(stmts, &mut |l, e| l.expr_waits(e, &mut Vec::new()))
            && !self.stmts_any(stmts, &mut |l, e| l.expr_runs_rules(e))
            && !self.stmts_loop(stmts, &mut Vec::new())
    }

    /// [`Self::keeps_variable`] for the value `e`: it calls no function of
    /// the program or closure, waits for nothing and changes no array.
    pub(crate) fn expr_keeps_variable(&self, e: AstExpr) -> bool {
        !self.expr_any(e, &mut |l, x| {
            !l.user_callees(x).is_empty()
                || l.opaque_call(x)
                || l.is_closure_call(x)
                || l.expr_waits(x, &mut Vec::new())
                || l.expr_runs_rules(x)
                || matches!(&l.ast.expr(x).kind, ExprKind::MethodCall { method, .. }
                    if matches!(l.name(method.sym), "push" | "remove" | "remove_at"))
                || l.mutates_receiver(x)
        })
    }

    /// Whether `e` does what the analysis cannot follow: a catalog action
    /// that keeps reading its arguments after it runs (`create_hud_text`,
    /// `chase_*`, `start_*`, anything with a reevaluation parameter), one
    /// that writes a variable given to it by name, or a method call that
    /// is not resolved to a method (the struct it is called on is bound
    /// inside the scope, or inside a function) and whose name is a method
    /// of some struct, which may write, wait or loop.
    fn opaque_call(&self, e: AstExpr) -> bool {
        match &self.ast.expr(e).kind {
            ExprKind::Call { callee, .. } => {
                let ExprKind::Name(i) = &self.ast.expr(*callee).kind else {
                    return false;
                };
                self.callee_of(e).is_none()
                    && self.cat.action_by_ident(self.name(i.sym)).is_some_and(|a| {
                        let f = self.cat.action(a);
                        f.reevaluates()
                            || f.params
                                .iter()
                                .any(|p| p.ty.base == overrust_catalog::BaseTy::Var)
                    })
            }
            ExprKind::MethodCall { method, .. } => self
                .cat
                .action_by_ident(self.name(method.sym))
                .is_some_and(|a| {
                    let f = self.cat.action(a);
                    f.reevaluates()
                        || f.params
                            .iter()
                            .any(|p| p.ty.base == overrust_catalog::BaseTy::Var)
                        || matches!(
                            f.ident,
                            "wait" | "wait_until" | "start_rule" | "call_subroutine"
                        )
                }),
            _ => false,
        }
    }

    /// Whether `e` is a call that starts a rule or calls a subroutine.
    fn expr_runs_rules(&self, e: AstExpr) -> bool {
        match &self.ast.expr(e).kind {
            ExprKind::Call { callee, .. } => {
                matches!(&self.ast.expr(*callee).kind, ExprKind::Name(i)
                    if matches!(self.name(i.sym), "start_rule" | "call_subroutine"))
            }
            ExprKind::MethodCall { method, .. } => {
                matches!(self.name(method.sym), "start_rule" | "call_subroutine")
            }
            _ => false,
        }
    }

    /// Whether `stmts` hold a loop or an opaque call (see [`Self::opaque_call`]),
    /// or call a function that does.
    fn stmts_loop(&self, stmts: &[Stmt], seen: &mut Vec<usize>) -> bool {
        let own = stmts.iter().any(|s| match &s.kind {
            StmtKind::While { .. } | StmtKind::For { .. } | StmtKind::Loop { .. } => true,
            StmtKind::Block(b) | StmtKind::LetElse { els: b, .. } => {
                self.stmts_loop(&b.stmts, &mut seen.clone())
            }
            StmtKind::If { then, els, .. } => {
                self.stmts_loop(&then.stmts, &mut seen.clone())
                    || match els {
                        Some(Else::Block(b)) => self.stmts_loop(&b.stmts, &mut seen.clone()),
                        Some(Else::If(s)) => {
                            self.stmts_loop(std::slice::from_ref(&**s), &mut seen.clone())
                        }
                        None => false,
                    }
            }
            StmtKind::Match { arms, .. } => arms
                .iter()
                .any(|a| self.stmts_loop(&a.body.stmts, &mut seen.clone())),
            _ => false,
        });
        own || self.stmts_any(stmts, &mut |l, e| {
            l.opaque_call(e)
                || l.user_callees(e).into_iter().any(|fi| {
                    if seen.contains(&fi) {
                        return false;
                    }
                    seen.push(fi);
                    l.decl_of(fi)
                        .is_none_or(|f| l.stmts_loop(&f.body.stmts, seen))
                })
        })
    }
}
