//! Array methods on arrays of structs (Phase II A4).
//!
//! An array of structs is one Workshop array per leaf field ("columns"),
//! so no single array holds an element, and a closure binds only one
//! `Current Array Element`. Every method here therefore runs over the
//! array of indices `[0, 1, ..., n - 1]` (`Mapped Array(column 0,
//! Current Array Index)`). Inside a closure the element is an aggregate
//! whose fields read `Value In Array(column, Current Array Element)`.
//!
//! * An array result (`filter`, `sort_by`, `shuffled`, `slice`) is a
//!   selection of indices, held in a temporary where the context allows
//!   statements. Each column of the result is `Mapped Array(selection,
//!   Value In Array(column, Current Array Element))`.
//! * An element result (`first`, `last`, `random`, `find`, `min_by`,
//!   `max_by`) is one index `k`, with each field read as
//!   `Value In Array(column, k)`. When there is none (an empty array, or
//!   nothing matches), `k` is one past the end, where every field reads 0.
//!   Of several elements with the least or greatest key, `min_by` and
//!   `max_by` give the one the game's sort puts first or last; how it
//!   orders ties is not checked.
//! * `any`, `all`, `contains`, `index_of` and `map` (to a scalar) give
//!   ordinary values. Where the closure of `any`, `all` or `map` reads the
//!   first field only, the method runs over that field's column itself.
//!
//! A random selection (`random`, `shuffled`) has to be drawn once and
//! read by every column, so it is refused where no temporary can hold
//! it (a rule condition, or inside a closure).

use super::structs::{Leaf, Val};
use super::{Binding, Lowerer};
use crate::types::Type;
use overrust_syntax::ast::ExprId as AstExpr;
use overrust_syntax::ast::{Arg, ExprKind};
use overrust_syntax::{DiagExt, Span};
use overrust_workshop::{Expr, ExprId};

/// The methods [`Lowerer::struct_array_method`] hands to this module.
pub(crate) const METHODS: &[&str] = &[
    "filter", "sort_by", "shuffled", "slice", "first", "last", "random", "any", "all", "contains",
    "index_of", "map", "find", "min_by", "max_by", "sum", "sum_by",
];

/// The columns of an array of structs: one array value and its type per
/// leaf field.
struct Columns {
    at: Type,
    cols: Vec<(ExprId, Type)>,
    /// When the array is itself a selection of another (`a.filter(..)
    /// .sort_by(..)`): the indices it selects, and `cols` are the other
    /// array's columns. Methods then run over these indices instead of
    /// rebuilding the selection for every element.
    base: Option<ExprId>,
}

impl Lowerer<'_> {
    /// `recv.m(args)` for an array of structs, `m` one of [`METHODS`].
    pub(crate) fn struct_array_closure_method(
        &mut self,
        recv: AstExpr,
        m: &str,
        args: &[Arg],
        span: Span,
    ) -> Option<Val> {
        let want = match m {
            "first" | "last" | "random" | "shuffled" | "sum" => 0,
            "slice" => 2,
            _ => 1,
        };
        if args.len() != want {
            let s = if want == 1 { "" } else { "s" };
            self.err("E0463", format!("`.{m}()` takes {want} argument{s}"), span);
            return None;
        }
        if matches!(m, "sum" | "sum_by") && !self.sum_allowed(m, span) {
            return None;
        }
        let c = self.columns(recv)?;
        if c.cols.is_empty() {
            return None;
        }
        match m {
            "sum" => {
                self.err("E0335", "an array of structs has no `.sum()`", span)
                    .with_help("add up one field: `.sum_by(|z| z.field)`");
                return None;
            }
            "sum_by" => return self.struct_sum_by(recv, &c, args[0].value),
            _ => {}
        }
        let idx = self.indices(&c);
        match m {
            "filter" => {
                let (p, _) = self.struct_closure(args[0].value, &c, Some(Type::BOOL));
                let sel = self.b.value(self.sp.filtered_array, &[idx, p]);
                Some(self.selection(&c, sel))
            }
            "sort_by" => {
                let (k, _) = self.struct_closure(args[0].value, &c, Some(Type::NUMBER));
                let sel = self.b.value(self.sp.sorted_array, &[idx, k]);
                Some(self.selection(&c, sel))
            }
            "shuffled" => {
                let f = self.cat.value_by_ident("randomized_array")?;
                let sel = self.b.value(f, &[idx]);
                let sel = self.drawn_once(sel, m, span)?;
                Some(self.selection(&c, sel))
            }
            "slice" => {
                let (start, st) = self.expr(args[0].value, Some(Type::NUMBER));
                self.check_assign(Type::NUMBER, st, self.span_of(args[0].value));
                let (count, ct) = self.expr(args[1].value, Some(Type::NUMBER));
                self.check_assign(Type::NUMBER, ct, self.span_of(args[1].value));
                let f = self.cat.value_by_ident("array_slice")?;
                let sel = self.b.value(f, &[idx, start, count]);
                Some(self.selection(&c, sel))
            }
            "first" | "last" => {
                let of = if m == "first" {
                    self.sp.first_of
                } else {
                    self.sp.last_of
                };
                Some(match c.base {
                    Some(b) => {
                        let k = self.b.value(of, &[b]);
                        let k = self.or_past_end(&c, b, k);
                        self.element(&c, k)
                    }
                    // `First Of`/`Last Of` each field: 0 when empty.
                    None => {
                        let leaves = c
                            .cols
                            .iter()
                            .map(|&(col, t)| Leaf::V(self.b.value(of, &[col]), t.elem()))
                            .collect();
                        Val::A(c.at.elem(), leaves)
                    }
                })
            }
            "find" | "min_by" | "max_by" => {
                let sel = if m == "find" {
                    let (p, _) = self.struct_closure(args[0].value, &c, Some(Type::BOOL));
                    self.b.value(self.sp.filtered_array, &[idx, p])
                } else {
                    let (k, _) = self.struct_closure(args[0].value, &c, Some(Type::NUMBER));
                    self.b.value(self.sp.sorted_array, &[idx, k])
                };
                let sel = self.snapshot(sel, Type::NUMBER.array());
                let of = if m == "max_by" {
                    self.sp.last_of
                } else {
                    self.sp.first_of
                };
                let k = self.b.value(of, &[sel]);
                let k = self.or_past_end(&c, sel, k);
                Some(self.element(&c, k))
            }
            "random" => {
                let mut k = self.b.value(self.sp.random_value_in_array, &[idx]);
                if let Some(b) = c.base {
                    k = self.or_past_end(&c, b, k);
                }
                let k = self.drawn_once(k, m, span)?;
                Some(self.element(&c, k))
            }
            "any" | "all" => {
                let (p, _) = self.struct_closure(args[0].value, &c, Some(Type::BOOL));
                let f = if m == "any" {
                    self.sp.is_true_for_any
                } else {
                    self.sp.is_true_for_all
                };
                let (over, p) = self.over_first_column(&c, p).unwrap_or((idx, p));
                Some(Val::S(self.b.value(f, &[over, p]), Type::BOOL))
            }
            "contains" | "index_of" => {
                let eq = self.equals_element(&c, args[0].value)?;
                if m == "contains" {
                    let any = self.b.value(self.sp.is_true_for_any, &[idx, eq]);
                    return Some(Val::S(any, Type::BOOL));
                }
                // The first matching index, or -1 (as for plain arrays).
                let hits = self.b.value(self.sp.filtered_array, &[idx, eq]);
                let hits = self.snapshot(hits, Type::NUMBER.array());
                let n = self.b.value(self.sp.count_of, &[hits]);
                let zero = self.b.num(0.0);
                let some = self.b.compare(n, "Gt", zero);
                let mut first = self.b.value(self.sp.first_of, &[hits]);
                // Of a selection: the position of that index in it.
                if let Some(b) = c.base {
                    let f = self.cat.value_by_ident("index_of_array_value")?;
                    first = self.b.value(f, &[b, first]);
                }
                let none = self.b.num(-1.0);
                let r = self.b.value(self.sp.if_then_else, &[some, first, none]);
                Some(Val::S(r, Type::NUMBER))
            }
            "map" => {
                let to_struct = match &self.ast.expr(args[0].value).kind {
                    ExprKind::Lambda { body, .. } => self.peek_struct(*body).is_some(),
                    _ => false,
                };
                if to_struct {
                    self.err(
                        "E0335",
                        "`.map()` on an array of structs must give a value that is not a struct",
                        self.span_of(args[0].value),
                    )
                    .with_help(
                        "map to one field (`|z| z.radius`), or build the new array in a `for` loop",
                    );
                    return None;
                }
                let (v, t) = self.struct_closure(args[0].value, &c, None);
                let (over, v) = self.over_first_column(&c, v).unwrap_or((idx, v));
                let r = self.b.value(self.sp.mapped_array, &[over, v]);
                Some(Val::S(r, t.array()))
            }
            _ => None,
        }
    }

    /// `recv.sum_by(f)`: a loop over the elements (see `sum.rs`), each bound
    /// as the aggregate of its fields read from the columns at `k`, the
    /// loop's position or, of a selection, the index it holds there.
    fn struct_sum_by(&mut self, recv: AstExpr, c: &Columns, f: AstExpr) -> Option<Val> {
        let mut cols = Vec::with_capacity(c.cols.len());
        for &(col, t) in &c.cols {
            let col = if self.sum_reads_in_place(recv, col, Some(f)) {
                col
            } else {
                self.force_snapshot(col, t)
            };
            cols.push((col, t));
        }
        let base = match c.base {
            Some(b) if self.sum_reads_in_place(recv, b, Some(f)) => Some(b),
            Some(b) => Some(self.force_snapshot(b, Type::NUMBER.array())),
            None => None,
        };
        let sp = self.sp;
        let at = c.at;
        let count = self.b.value(sp.count_of, &[base.unwrap_or(cols[0].0)]);
        let (e, t) = self.sum_loop(count, |l, ir| {
            let k = match base {
                Some(b) => l.b.value(sp.value_in_array, &[b, ir]),
                None => ir,
            };
            let leaves = cols
                .iter()
                .map(|&(col, t)| Leaf::V(l.b.value(sp.value_in_array, &[col, k]), t.elem()))
                .collect();
            l.sum_closure(f, at, |l, params, body| {
                l.push_scope();
                if let Some(p) = params.first()
                    && p.sym != l.sym.underscore
                {
                    let a = l.new_agg(at.elem(), leaves, true);
                    l.bind_at(*p, Binding::Agg(a), true);
                }
                if let Some(p) = params.get(1) {
                    l.bind_at(*p, Binding::Value(ir, Type::NUMBER), true);
                }
                let r = l.sum_term(body);
                l.drop_scope();
                r
            })
        })?;
        Some(Val::S(e, t))
    }

    /// The columns of `recv`, an array of structs.
    fn columns(&mut self, recv: AstExpr) -> Option<Columns> {
        let (at, leaves) = self.agg(recv, None)?;
        let cols: Vec<(ExprId, Type)> = leaves
            .iter()
            .map(|l| (self.leaf_read(l), self.leaf_ty(l)))
            .collect();
        let picks: Option<Vec<(ExprId, ExprId)>> =
            cols.iter().map(|&(e, _)| self.selected(e)).collect();
        if let Some(picks) = picks
            && let Some(&(base, _)) = picks.first()
            && picks.iter().all(|&(b, _)| b == base)
        {
            let cols = picks
                .iter()
                .zip(&cols)
                .map(|(&(_, c), &(_, t))| (c, t))
                .collect();
            return Some(Columns {
                at,
                cols,
                base: Some(base),
            });
        }
        Some(Columns {
            at,
            cols,
            base: None,
        })
    }

    /// `Mapped Array(sel, Value In Array(col, Current Array Element))`, a
    /// column of a [`Self::selection`]: `(sel, col)`.
    fn selected(&self, e: ExprId) -> Option<(ExprId, ExprId)> {
        let Expr::Value(f, a) = self.b.get(e) else {
            return None;
        };
        let (&[sel, v], true) = (&a[..], *f == self.sp.mapped_array) else {
            return None;
        };
        let Expr::Value(g, b) = self.b.get(v) else {
            return None;
        };
        let (&[col, k], true) = (&b[..], *g == self.sp.value_in_array) else {
            return None;
        };
        matches!(self.b.get(k), Expr::Value(h, x) if *h == self.sp.current_array_element && x.is_empty())
            .then_some((sel, col))
    }

    /// The indices of the elements in the columns: `[0, 1, ..., n - 1]`,
    /// or the selection's.
    fn indices(&mut self, c: &Columns) -> ExprId {
        if let Some(b) = c.base {
            return b;
        }
        let i = self.b.value0(self.sp.current_array_index);
        self.b.value(self.sp.mapped_array, &[c.cols[0].0, i])
    }

    /// The first column and a closure's value `p` over its elements, if all
    /// `p` reads of the element is that column: `Value In Array(col, Current
    /// Array Element)` becomes `Current Array Element`. The indices are those
    /// of the first column ([`Self::indices`]), so the elements visited are
    /// the same ones. A closure's index parameter is `Current Array Index`,
    /// which is the same over the column. `None`:
    /// - for a selection, whose indices are not all of the column's;
    /// - for another column: a write past the end (`zones[9].size = 1`) can
    ///   leave the columns of different lengths;
    /// - for a random column, which two fields given the same expression
    ///   share and each read of a field draws for itself;
    /// - for a column that may hold arrays: how the game walks those is not
    ///   measured.
    fn over_first_column(&mut self, c: &Columns, p: ExprId) -> Option<(ExprId, ExprId)> {
        let (col, t) = c.cols[0];
        let reads = c.base.is_none()
            && !t.elem().is_array_like()
            && !crate::opt::nondeterministic(&self.b, col)
            && self.reads_only_column(col, p);
        reads.then(|| (col, self.element_for_read(col, p)))
    }

    /// Whether every use of `Current Array Element` in `e` reads `col`, and
    /// no other array closure is inside, whose element is its own.
    fn reads_only_column(&self, col: ExprId, e: ExprId) -> bool {
        match self.b.get(e) {
            Expr::Value(f, a) => {
                self.column_read(e) == Some(col)
                    || *f != self.sp.current_array_element
                        && !super::call::is_lambda_value(self.sp, *f)
                        && a.iter().all(|&x| self.reads_only_column(col, x))
            }
            Expr::Player(p, _) => self.reads_only_column(col, *p),
            _ => true,
        }
    }

    /// `col` of `Value In Array(col, Current Array Element)`.
    fn column_read(&self, e: ExprId) -> Option<ExprId> {
        let Expr::Value(f, a) = self.b.get(e) else {
            return None;
        };
        let (&[col, k], true) = (&a[..], *f == self.sp.value_in_array) else {
            return None;
        };
        matches!(self.b.get(k), Expr::Value(h, _) if *h == self.sp.current_array_element)
            .then_some(col)
    }

    /// `e` with each read of the column `col` as `Current Array Element`.
    fn element_for_read(&mut self, col: ExprId, e: ExprId) -> ExprId {
        if self.column_read(e) == Some(col) {
            return self.b.value0(self.sp.current_array_element);
        }
        match self.b.get(e).clone() {
            Expr::Value(f, a) => {
                let new: Vec<ExprId> = a.iter().map(|&x| self.element_for_read(col, x)).collect();
                if new[..] == a[..] {
                    e
                } else {
                    self.b.value(f, &new)
                }
            }
            Expr::Player(p, v) => {
                let p = self.element_for_read(col, p);
                self.b.add(Expr::Player(p, v))
            }
            _ => e,
        }
    }

    /// The elements at the indices `sel` selects, as an array of structs.
    fn selection(&mut self, c: &Columns, sel: ExprId) -> Val {
        let sel = self.snapshot(sel, Type::NUMBER.array());
        let leaves = c
            .cols
            .iter()
            .map(|&(col, t)| {
                let e = self.b.value0(self.sp.current_array_element);
                let v = self.b.value(self.sp.value_in_array, &[col, e]);
                Leaf::V(self.b.value(self.sp.mapped_array, &[sel, v]), t)
            })
            .collect();
        Val::A(c.at, leaves)
    }

    /// `k`, an index into the columns taken from the selection `base`, or
    /// one past their end when `base` is empty: the element read there is
    /// 0 in every field, as an empty array's is. (A read past the end gives
    /// 0, check A6. A negative index is unmeasured.)
    fn or_past_end(&mut self, c: &Columns, base: ExprId, k: ExprId) -> ExprId {
        let n = self.b.value(self.sp.count_of, &[base]);
        let zero = self.b.num(0.0);
        let some = self.b.compare(n, "Gt", zero);
        let end = self.b.value(self.sp.count_of, &[c.cols[0].0]);
        self.b.value(self.sp.if_then_else, &[some, k, end])
    }

    /// The element at index `k` of the columns.
    fn element(&mut self, c: &Columns, k: ExprId) -> Val {
        let leaves = c
            .cols
            .iter()
            .map(|&(col, t)| Leaf::V(self.b.value(self.sp.value_in_array, &[col, k]), t.elem()))
            .collect();
        Val::A(c.at.elem(), leaves)
    }

    /// A random draw every column must read the same: held in a temporary,
    /// refused where none can be written.
    fn drawn_once(&mut self, e: ExprId, m: &str, span: Span) -> Option<ExprId> {
        if self.in_condition || self.lambda_depth > 0 {
            self.err(
                "E0335",
                format!("`.{m}()` on an array of structs cannot be used here"),
                span,
            )
            .with_note("its random choice must be made once and read for every field, which needs a statement before this one")
            .with_help(format!("store the result in a `let` first (`let x = arr.{m}();`)"));
            return None;
        }
        Some(self.force_snapshot(e, Type::NUMBER.array()))
    }

    /// `Current Array Element` (an index) is the element `x`: every field
    /// equal. `x` is evaluated outside the closure's element.
    fn equals_element(&mut self, c: &Columns, x: AstExpr) -> Option<ExprId> {
        let (xt, xl) = self.agg(x, Some(c.at.elem()))?;
        if !self.check_assign(c.at.elem(), xt, self.span_of(x)) {
            return None;
        }
        if self.holds_enum(c.at.elem()) {
            self.refuse_enum_compare(c.at.elem(), "cannot search an array of", self.span_of(x));
            return None;
        }
        let mut acc: Option<ExprId> = None;
        for (&(col, t), l) in c.cols.iter().zip(&xl) {
            let v = self.leaf_read(l);
            let v = self.snapshot(v, t.elem());
            let e = self.b.value0(self.sp.current_array_element);
            let field = self.b.value(self.sp.value_in_array, &[col, e]);
            let eq = self.b.compare(field, "Eq", v);
            acc = Some(match acc {
                None => eq,
                Some(p) => self.b.value(self.sp.and, &[p, eq]),
            });
        }
        acc
    }

    /// A closure over the elements of an array of structs: its first
    /// parameter is the element, read field by field at `Current Array
    /// Element` (an index), and its second the index.
    fn struct_closure(
        &mut self,
        arg: AstExpr,
        c: &Columns,
        expected: Option<Type>,
    ) -> (ExprId, Type) {
        // A closure parameter of the enclosing function, passed on.
        if let Some(info) = self.closure_for_array(arg, c.at) {
            let span = self.span_of(arg);
            return self.lower_closure_for_array(&info, span, |l, params, body| {
                l.struct_closure_with(params, body, c, expected)
            });
        }
        let ExprKind::Lambda { params, body } = &self.ast.expr(arg).kind else {
            self.err(
                "E0335",
                "a method of an array of structs takes a closure (`|z| ...`)",
                self.span_of(arg),
            );
            return (self.b.null(), Type::ERROR);
        };
        if params.len() > 2 {
            self.err(
                "E0452",
                "array closures take at most two parameters: `|element, index|`",
                self.span_of(arg),
            );
        }
        self.struct_closure_with(params, *body, c, expected)
    }

    /// [`Self::struct_closure`] with the closure's parameters and body.
    fn struct_closure_with(
        &mut self,
        params: &[overrust_syntax::ast::Ident],
        body: AstExpr,
        c: &Columns,
        expected: Option<Type>,
    ) -> (ExprId, Type) {
        self.lambda_depth += 1;
        self.push_scope();
        let depth = self.lambda_depth;
        if let Some(p) = params.first()
            && p.sym != self.sym.underscore
        {
            let leaves = c
                .cols
                .iter()
                .map(|&(col, t)| {
                    let e = self.b.value0(self.sp.current_array_element);
                    Leaf::V(self.b.value(self.sp.value_in_array, &[col, e]), t.elem())
                })
                .collect();
            let a = self.new_agg(c.at.elem(), leaves, true);
            self.agg_binds[a as usize].lambda = depth;
            self.bind_at(*p, Binding::Agg(a), true);
        }
        if let Some(p) = params.get(1) {
            self.bind_at(
                *p,
                Binding::Lambda {
                    depth,
                    index: true,
                    ty: Type::NUMBER,
                },
                true,
            );
        }
        let saved = std::mem::replace(&mut self.in_condition, true);
        let (v, t) = self.expr(body, expected);
        if let Some(want) = expected {
            self.check_assign(want, t, self.span_of(body));
        }
        self.in_condition = saved;
        self.drop_scope();
        self.lambda_depth -= 1;
        (v, t)
    }
}
