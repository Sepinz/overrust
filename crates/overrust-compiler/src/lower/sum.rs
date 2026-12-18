//! `sum` and `sum_by` (Phase II A4).
//!
//! The Workshop has no element that adds up an array, and `Mapped Array`
//! cannot carry a running total from one element to the next, so a sum is
//! a loop over the indices, adding into a temporary:
//!
//! ```text
//! _sum = 0;
//! for _i in 0..Count Of(a) { _sum = _sum + a[_i] }
//! ```
//!
//! The total is built in index order, one `+` at a time, so the result of
//! floating-point sums does not depend on the game's evaluation order. An
//! empty array gives 0.
//!
//! `sum_by(|x, i| expr)` binds `x` to the element read in the loop
//! (`Value In Array(a, _i)`, or each field of a struct element read from
//! its column), so the closure body is an ordinary expression of the loop
//! body, not an argument of an array function. It may itself use array
//! functions, and nothing nests inside another's argument.
//!
//! A loop is a statement, so it cannot go where only an expression can: a
//! rule or `while` condition, a closure of an array function, or an
//! argument the game keeps evaluating (a HUD text, an effect position).
//! There `sum` is refused (E0537) rather than computed once and left
//! stale.

use super::stmt::{Place, PlaceBase};
use super::{Binding, Lowerer};
use crate::types::Type;
use overrust_syntax::ast::ExprId as AstExpr;
use overrust_syntax::ast::{Arg, ExprKind, Ident};
use overrust_syntax::{DiagExt, Span};
use overrust_workshop::{Expr, ExprId, Stmt};

/// Elements a bare `sum()` adds per loop iteration (see `sum_lanes`).
const SUM_LANES: u32 = 2;

impl Lowerer<'_> {
    /// Whether a loop can be emitted here; reports E0537 if not.
    pub(crate) fn sum_allowed(&mut self, m: &str, span: Span) -> bool {
        let in_const = self
            .consts
            .iter()
            .any(|c| matches!(c.1, super::ConstState::InProgress));
        // The helper it runs in: one whose statements run before a live
        // action (`live_outer`), or one inlined as an expression inside a
        // live argument (entered with `live_args` above 0).
        let inside = (self.live_base > 0)
            .then(|| self.inline_stack.last().copied())
            .flatten();
        let helper = self
            .live_outer
            .flatten()
            .or(inside)
            .and_then(|fi| self.decl_of(fi))
            .map(|f| format!(" (it runs in `{}`)", self.name(f.name.sym)));
        let why = if in_const {
            "a constant, which is computed at compile time".to_string()
        } else if self.live_args > 0 || self.live_outer.is_some() {
            format!(
                "an argument the game keeps evaluating (a HUD text, an effect, `wait_until`){}: the loop would run once and leave the value stale",
                helper.unwrap_or_default()
            )
        } else if self.in_condition || self.lambda_depth > 0 {
            "a rule or `while` condition, an `else if`, or the closure of an array function: no statement can run before it".to_string()
        } else {
            return true;
        };
        let call = if m == "sum" {
            "arr.sum()"
        } else {
            "arr.sum_by(|x| ..)"
        };
        let d = self
            .err("E0537", format!("`.{m}()` is a loop, and cannot run in {why}"), span)
            .with_note("the Workshop has no element that adds up an array, so the sum is a loop that adds into a temporary");
        if in_const {
            d.help.push("a sum of a literal array of numbers is folded (`[4, 5, 6].sum()` is 15); otherwise use a `global` and sum it in a rule".into());
        } else {
            d.help.push(format!(
                "compute it in a `let` before the statement (`let total = {call};`) and use `total` here"
            ));
        }
        false
    }

    /// `a.sum()` and `a.sum_by(|x, i| ..)` on a plain array.
    pub(crate) fn sum_method(
        &mut self,
        recv: AstExpr,
        m: &str,
        args: &[Arg],
        span: Span,
    ) -> Option<(ExprId, Type)> {
        let want = usize::from(m == "sum_by");
        if args.len() != want {
            let s = if want == 1 { "" } else { "s" };
            self.err("E0463", format!("`.{m}()` takes {want} argument{s}"), span);
            return None;
        }
        let (arr, at) = self.expr(recv, None);
        if at.is_error() {
            return None;
        }
        if !at.is_array_like() {
            let s = self.ty_str(at);
            self.err("E0444", format!("no method `{m}` on type `{s}`"), span);
            return None;
        }
        if m == "sum" {
            if !self.check_assign(Type::NUMBER.array(), at, self.span_of(recv))
                || !self.literal_is_numbers(recv)
            {
                return None;
            }
            // A literal array of numbers is added up now, in 32 bits and
            // in index order, as the loop would.
            if let Some(total) = self.folded_sum(arr) {
                return Some((self.b.num(total), Type::NUMBER));
            }
        }
        if !self.sum_allowed(m, span) {
            return None;
        }
        let body = args.first().map(|a| a.value);
        let arr = if self.sum_reads_in_place(recv, arr, body) {
            arr
        } else {
            self.force_snapshot(arr, at)
        };
        let sp = self.sp;
        let count = self.b.value(sp.count_of, &[arr]);
        let Some(f) = body else {
            // Two elements an iteration: the loop's own cost is paid half
            // as often (docs/qualification/phase2-A4-sum.md). A read past
            // the end gives 0 (check A6), which adds nothing, so an odd
            // length needs no tail. A closure's term is not 0 there, so
            // `sum_by` does one element an iteration.
            return self.sum_lanes(count, SUM_LANES, |l, ir| {
                Some(l.b.value(sp.value_in_array, &[arr, ir]))
            });
        };
        self.sum_loop(count, |l, ir| {
            let elem = l.b.value(sp.value_in_array, &[arr, ir]);
            l.sum_closure(f, at, |l, params, body| {
                l.push_scope();
                if let Some(p) = params.first()
                    && p.sym != l.sym.underscore
                {
                    l.bind_at(*p, Binding::Value(elem, at.elem()), true);
                }
                if let Some(p) = params.get(1) {
                    l.bind_at(*p, Binding::Value(ir, Type::NUMBER), true);
                }
                let r = l.sum_term(body);
                l.drop_scope();
                r
            })
        })
    }

    /// `[..]` with an element that is not a number (`"a"`, `null`, `true`)
    /// is refused: its elements are `Any`, which would pass the type check.
    pub(crate) fn literal_is_numbers(&mut self, recv: AstExpr) -> bool {
        let ExprKind::Array(xs) = &self.ast.expr(recv).kind else {
            return true;
        };
        let bad = xs.iter().copied().find(|&x| {
            matches!(
                self.ast.expr(x).kind,
                ExprKind::Str(_) | ExprKind::Null | ExprKind::Bool(_)
            )
        });
        if let Some(x) = bad {
            self.err(
                "E0313",
                "mismatched types: `.sum()` adds up numbers, and this element is not one",
                self.span_of(x),
            );
            return false;
        }
        true
    }

    /// The total of `arr` when it is a literal array of number literals.
    fn folded_sum(&self, arr: ExprId) -> Option<f64> {
        let Expr::Value(f, args) = self.b.get(arr) else {
            return None;
        };
        if *f == self.sp.empty_array && args.is_empty() {
            return Some(0.0);
        }
        if *f != self.sp.array {
            return None;
        }
        // Nothing above the number the game may hold at its ceiling is
        // added at compile time, operand, partial sum or total
        // (`opt::CEILING`): it is left to the loop, which the game runs.
        let ceiling = crate::opt::CEILING;
        let mut total = 0.0f32;
        for &a in args.iter() {
            let Expr::Num(n) = self.b.get(a) else {
                return None;
            };
            if !n.is_finite() || n.abs() > ceiling {
                return None;
            }
            total += *n as f32;
            if f64::from(total).abs() > ceiling {
                return None;
            }
        }
        Some(f64::from(total))
    }

    /// May the loop read `arr` where it is, rather than from a copy? Not
    /// when it is computed (read again at every step), nor when the closure
    /// could change it.
    pub(crate) fn sum_reads_in_place(
        &self,
        recv: AstExpr,
        arr: ExprId,
        closure: Option<AstExpr>,
    ) -> bool {
        if !crate::opt::is_stable_read(&self.b, arr) {
            return false;
        }
        let Some(f) = closure else {
            return true;
        };
        // A closure that is a parameter of the enclosing function has its
        // body elsewhere: take a copy.
        let ExprKind::Lambda { body, .. } = self.ast.expr(f).kind else {
            return false;
        };
        // `zones.filter(..)` reads `zones`.
        let mut root = recv;
        while let ExprKind::MethodCall { recv: r, .. } = self.ast.expr(root).kind {
            root = r;
        }
        match self.root_sym(root) {
            Some(sym) => !self.expr_calls_writer(body, sym, &mut Vec::new()),
            None => false,
        }
    }

    /// The body of a `sum_by` closure, which must give a number.
    pub(crate) fn sum_term(&mut self, body: AstExpr) -> (ExprId, Type) {
        if matches!(
            self.ast.expr(body).kind,
            ExprKind::Null | ExprKind::Str(_) | ExprKind::Bool(_)
        ) {
            self.err(
                "E0313",
                "mismatched types: `.sum_by()` adds up numbers, and this closure gives something else",
                self.span_of(body),
            );
            return (self.b.null(), Type::ERROR);
        }
        let (v, t) = self.expr(body, Some(Type::NUMBER));
        self.check_assign(Type::NUMBER, t, self.span_of(body));
        (v, t)
    }

    /// Lowers the closure argument `arg` of `sum_by` with `lower`: a
    /// literal, or a closure parameter of the enclosing function.
    pub(crate) fn sum_closure<F>(&mut self, arg: AstExpr, arr_ty: Type, lower: F) -> Option<ExprId>
    where
        F: FnOnce(&mut Self, &[Ident], AstExpr) -> (ExprId, Type),
    {
        if let Some(info) = self.closure_for_array(arg, arr_ty) {
            let span = self.span_of(arg);
            return Some(self.lower_closure_for_array(&info, span, lower).0);
        }
        let ExprKind::Lambda { params, body } = &self.ast.expr(arg).kind else {
            self.err(
                "E0335",
                "`.sum_by()` takes a closure (`|x| ...`)",
                self.span_of(arg),
            );
            return None;
        };
        if params.len() > 2 {
            self.err(
                "E0452",
                "array closures take at most two parameters: `|element, index|`",
                self.span_of(arg),
            );
        }
        Some(lower(self, params, *body).0)
    }

    /// `_sum = 0; for _i in 0..count { _sum += term(_i) }`, giving `_sum`.
    /// `term` lowers one element's number, given the loop index; what it
    /// emits goes into the loop body.
    pub(crate) fn sum_loop<F>(&mut self, count: ExprId, term: F) -> Option<(ExprId, Type)>
    where
        F: FnOnce(&mut Self, ExprId) -> Option<ExprId>,
    {
        let mut term = Some(term);
        self.sum_lanes(count, 1, |l, ir| term.take().and_then(|t| t(l, ir)))
    }

    /// [`Self::sum_loop`] taking `lanes` elements an iteration: `_i` steps
    /// by `lanes` and the body adds `term(_i)`, `term(_i + 1)`, ... one
    /// after the other, so the total is still built in index order. The
    /// last iteration may read past the end; the caller must be one whose
    /// term is 0 there.
    pub(crate) fn sum_lanes<F>(
        &mut self,
        count: ExprId,
        lanes: u32,
        mut term: F,
    ) -> Option<(ExprId, Type)>
    where
        F: FnMut(&mut Self, ExprId) -> Option<ExprId>,
    {
        let acc_name = self.int.intern("__sum");
        let acc = self.new_local(acc_name, Type::NUMBER);
        let zero = self.b.num(0.0);
        self.write_local(acc, zero);
        self.begin_loop();
        let idx_name = self.int.intern("__i");
        let i = self.new_local(idx_name, Type::NUMBER);
        let ir = self.read_local(i);
        let start = self.b.num(0.0);
        let step = self.b.num(f64::from(lanes));
        self.blocks.push(Vec::new());
        self.flow_frames.push(Vec::new());
        self.push_scope();
        let mut ok = true;
        for lane in 0..lanes {
            let at = if lane == 0 {
                ir
            } else {
                let k = self.b.num(f64::from(lane));
                self.b.value(self.sp.add, &[ir, k])
            };
            let Some(t) = term(self, at) else {
                ok = false;
                break;
            };
            // One `Modify` (`_sum += t`) reads the total itself: it is a
            // value cheaper per element than `_sum = _sum + t` (measured,
            // docs/qualification/phase2-A4-sum.md).
            self.touch_local(acc);
            let place = Place {
                base: PlaceBase::Local(acc),
                index: None,
                ty: Type::NUMBER,
            };
            let add = self.operation("Add");
            self.modify_place(&place, add, t);
        }
        self.pop_scope();
        let open = self.flow_frames.pop().unwrap_or_default();
        if let Some(f) = self.flow_frames.last_mut() {
            f.extend(open);
        }
        let body = self.blocks.pop().unwrap_or_default();
        self.touch_local(i);
        let (player, var) = self.for_var(i);
        self.emit(Stmt::For {
            player,
            var,
            start,
            stop: count,
            step,
            body,
            src: overrust_workshop::Src::NONE,
        });
        self.end_loop();
        if !ok {
            return None;
        }
        Some((self.read_local(acc), Type::NUMBER))
    }
}
