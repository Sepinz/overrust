//! Calls: catalog actions/values, user functions (inlined), subroutines,
//! methods and array closures.

use super::strings::Piece;
use super::*;
use crate::defaults::lower_default;
use overrust_catalog::{BaseTy, Func, Tags, ValueId};
use overrust_syntax::ast::{Arg, ExprId as AstExpr, ExprKind};

/// Method names that map to differently named catalog elements.
const METHOD_ALIASES: &[(&str, &str)] = &[
    ("len", "count_of"),
    ("count", "count_of"),
    ("contains", "array_contains"),
    ("index_of", "index_of_array_value"),
    ("first", "first_of"),
    ("last", "last_of"),
    ("random", "random_value_in_array"),
    ("shuffled", "randomized_array"),
    ("slice", "array_slice"),
    ("with", "append_to_array"),
    ("without", "remove_from_array"),
    ("filter", "filtered_array"),
    ("map", "mapped_array"),
    ("sort_by", "sorted_array"),
    ("sorted", "sorted_array"),
    ("all", "is_true_for_all"),
    ("any", "is_true_for_any"),
    ("position", "position_of"),
    ("facing", "facing_direction_of"),
    ("velocity", "velocity_of"),
    ("speed", "speed_of"),
    ("hero", "hero_of"),
    ("team", "team_of"),
    ("slot", "slot_of"),
    ("score", "score_of"),
    ("magnitude", "magnitude_of"),
    ("distance_to", "distance_between"),
    ("direction_to", "direction_towards"),
    ("dot", "dot_product"),
    ("cross", "cross_product"),
    ("abs", "abs"),
];

/// Characters of an `assert` message kept in the Inspector log.
const MAX_ASSERT_MESSAGE: usize = 80;

/// Values whose second argument is evaluated per array element.
pub(super) fn is_lambda_value(sp: &Special, v: ValueId) -> bool {
    v == sp.filtered_array
        || v == sp.mapped_array
        || v == sp.sorted_array
        || v == sp.is_true_for_all
        || v == sp.is_true_for_any
}

/// The receiver of a method call: a value, or (for `&mut self`) the
/// expression whose places the method writes.
pub enum Recv {
    Val(Val),
    Place(AstExpr),
}

#[derive(Clone, Copy)]
pub enum Callee {
    Action(overrust_catalog::ActionId),
    Value(ValueId),
}

impl<'a> Lowerer<'a> {
    /// `f(args)` — returns `None` after reporting an error.
    pub fn call_expr(
        &mut self,
        callee: AstExpr,
        args: &[Arg],
        span: Span,
        stmt: bool,
        expected: Option<Type>,
    ) -> Option<(ExprId, Type)> {
        if let ExprKind::Path(segs) = &self.ast.expr(callee).kind
            && let Some(fi) = self.path_fn(segs)
        {
            self.set_targs(callee);
            self.call_expected = expected;
            let v = self.user_call_val(fi, None, args, span, stmt)?;
            return Some(self.scalar(v, span));
        }
        if let Some(r) = self.try_closure_call(callee, args, span, stmt) {
            return r;
        }
        if let ExprKind::Name(name) = self.ast.expr(callee).kind
            && self.lookup(name.sym).is_none()
            && let Some(ItemRef::Fn(fi)) = self.item(&name).copied()
        {
            self.note_item(name.span, ItemRef::Fn(fi));
            self.set_targs(callee);
            self.call_expected = expected;
            let v = self.user_call_val(fi as usize, None, args, span, stmt)?;
            return Some(self.scalar(v, span));
        }
        if let ExprKind::Name(name) = self.ast.expr(callee).kind
            && self.name(name.sym) == "Some"
            && self.lookup(name.sym).is_none()
            && self.item(&name).is_none()
        {
            return Some(self.some_value(args, span, expected));
        }
        self.call_expr_other(callee, args, span, stmt)
    }

    /// A call that may produce a struct: of a user function or method.
    pub(crate) fn call_val(&mut self, callee: AstExpr, args: &[Arg], span: Span) -> Option<Val> {
        if let Some(r) = self.try_closure_call(callee, args, span, false) {
            return r.map(|(e, t)| Val::S(e, t));
        }
        match &self.ast.expr(callee).kind {
            ExprKind::Path(segs) => {
                if let Some(fi) = self.path_fn(segs) {
                    self.set_targs(callee);
                    return self.user_call_val(fi, None, args, span, false);
                }
                let n: Vec<&str> = segs.iter().map(|s| self.name(s.sym)).collect();
                let n = n.join("::");
                self.err("E0443", format!("cannot find function `{n}`"), span);
                None
            }
            ExprKind::Name(name) if self.lookup(name.sym).is_none() => {
                match self.item(name).copied() {
                    Some(ItemRef::Fn(fi)) => {
                        self.note_item(name.span, ItemRef::Fn(fi));
                        self.set_targs(callee);
                        self.user_call_val(fi as usize, None, args, span, false)
                    }
                    _ => self
                        .call_expr_other(callee, args, span, false)
                        .map(|(e, t)| Val::S(e, t)),
                }
            }
            _ => self
                .call_expr_other(callee, args, span, false)
                .map(|(e, t)| Val::S(e, t)),
        }
    }

    /// E0510 where `head` of a path that names nothing is an item of the
    /// package's own that has the name of a package, which it hides in
    /// paths (`s::f()` with a `struct s`): says so. Returns whether it is.
    pub(super) fn hides_a_package(&mut self, head: Ident) -> bool {
        let n = self.name(head.sym).to_string();
        let Some(reach) = self.package_reach(head) else {
            return false;
        };
        let what = match self.item(&head) {
            Some(ItemRef::Global(_)) => "global variable",
            Some(ItemRef::Player(_)) => "player variable",
            Some(ItemRef::StructVar(_)) => "variable",
            Some(ItemRef::Const(_)) => "constant",
            Some(ItemRef::Enum(_)) => "enum",
            Some(ItemRef::Fn(_)) => "function",
            Some(ItemRef::Struct(i)) if self.structs[*i as usize].is_enum => "enum",
            Some(ItemRef::Struct(_)) => "struct",
            Some(ItemRef::Trait(_)) => "trait",
            None => return false,
        };
        if let Err(note) = reach {
            // Not a dependency here: as when no item has the name.
            let from_program = self.ast.packages.of(head.span) == 0;
            let d = self
                .err("E0510", format!("no package named `{n}`"), head.span)
                .with_note(note);
            if from_program {
                d.help.push(format!("add it to `overrust.toml` to use it here: `overrust add <git url or path> --name {n}`"));
            }
            return true;
        }
        self.err(
            "E0510",
            format!("`{n}` here is the {what} `{n}`, not the package `{n}`"),
            head.span,
        )
        .with_note(format!(
            "an item named as a package hides that package in paths (`{n}::...`) where the item is declared"
        ))
        .with_help(format!(
            "rename the {what}, or give the package another name in `overrust.toml`"
        ));
        true
    }

    /// Whether a package of the build is named as `head`: `Ok` when the
    /// package `head` is written in depends on it (an item of that name
    /// hides it there), `Err` with a note saying who depends on it when
    /// it does not. `None` when no package is so named.
    pub(super) fn package_reach(&self, head: Ident) -> Option<Result<(), String>> {
        let n = self.name(head.sym);
        let pk = &self.ast.packages;
        let owner = pk.names.iter().skip(1).position(|p| p == n)? + 1;
        let from = usize::from(pk.of(head.span));
        let depends = |q: usize| pk.deps.get(q).is_some_and(|d| d.iter().any(|p| p == n));
        if depends(from) {
            return Some(Ok(()));
        }
        let user = if from == 0 {
            "the program".to_string()
        } else {
            format!("`{}`", pk.names[from])
        };
        let needs: Vec<&str> = (0..pk.names.len())
            .filter(|&q| q != owner && depends(q))
            .map(|q| {
                if q == 0 {
                    "the program"
                } else {
                    pk.names[q].as_str()
                }
            })
            .collect();
        Some(Err(format!(
            "{user} does not depend on `{n}`; {} does",
            needs.join(", ")
        )))
    }

    /// The note for E0412 when `en`, an enum, is named as a package: it
    /// hides it ([`Self::package_reach`]), or the package is not a
    /// dependency here.
    pub(super) fn enum_package_note(&self, en: Ident) -> Option<String> {
        let e = self.name(en.sym);
        Some(match self.package_reach(en)? {
            Ok(()) => format!(
                "the enum `{e}` hides the package `{e}` in paths where the enum is declared: rename one, or give the package another name in `overrust.toml`"
            ),
            Err(note) => note,
        })
    }

    fn call_expr_other(
        &mut self,
        callee: AstExpr,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<(ExprId, Type)> {
        if self.ast.turbofish.contains_key(&callee) {
            let n = match &self.ast.expr(callee).kind {
                ExprKind::Name(id) => self.name(id.sym).to_string(),
                _ => "this function".to_string(),
            };
            self.err(
                "E0538",
                format!("`{n}` takes no type arguments"),
                self.span_of(callee),
            )
            .with_note("only a function declared with type parameters (`fn f<T>(..)`) takes them");
        }
        let ExprKind::Name(name) = self.ast.expr(callee).kind else {
            // `kit::f()` with no package `kit`: the paths that name a
            // package were resolved before lowering.
            if let ExprKind::Path(segs) = &self.ast.expr(callee).kind
                && segs.len() == 2
                && self
                    .name(segs[0].sym)
                    .starts_with(|c: char| c.is_ascii_lowercase())
            {
                if self.hides_a_package(segs[0]) {
                    return None;
                }
                let n = self.name(segs[0].sym).to_string();
                self.err("E0510", format!("no package named `{n}`"), segs[0].span)
                    .with_help(format!(
                        "add it to `overrust.toml` with `overrust add <git url or path> --name {n}`"
                    ));
                return None;
            }
            self.err(
                "E0440",
                "only named functions can be called",
                self.span_of(callee),
            );
            return None;
        };
        if self.lookup(name.sym).is_some() {
            let n = self.name(name.sym).to_string();
            self.err(
                "E0441",
                format!("`{n}` is a variable, not a function"),
                name.span,
            );
            return None;
        }
        if let Some(r) = self.item(&name) {
            let _ = r;
            let n = self.name(name.sym).to_string();
            self.err("E0442", format!("`{n}` is not a function"), name.span);
            return None;
        }
        let n = self.name(name.sym).to_string();
        if matches!(n.as_str(), "assert" | "assert_eq") {
            self.assert_call(&n, args, span, stmt);
            return Some((self.b.null(), Type::VOID));
        }
        let callee = self.resolve_catalog(&n, stmt);
        match callee {
            Some(c) => {
                self.note_callee(name.span, c);
                self.catalog_call(c, None, args, span, name.span, stmt)
            }
            None => {
                self.unknown_function(&n, name.span, stmt);
                None
            }
        }
    }

    /// `assert(cond)`, `assert(cond, "message")`, `assert_eq(a, b)` and
    /// `assert_eq(a, b, "message")`, in a test: when the check fails, the
    /// test logs [`super::TEST_FAILED`] and the message to the Inspector
    /// and ends. The message defaults to the check's source text;
    /// `assert_eq` adds both values.
    fn assert_call(&mut self, n: &str, args: &[Arg], span: Span, stmt: bool) {
        let eq = n == "assert_eq";
        let want = if eq { 2 } else { 1 };
        if !self.in_test {
            self.err(
                "E0474",
                format!("`{n}` can only be used in a `#[test]` function"),
                span,
            )
            .with_help("tests are `#[test] fn name() { ... }`, run by `overrust test`");
        }
        if !stmt || self.in_condition {
            self.err(
                "E0475",
                format!("`{n}` is a statement and produces no value"),
                span,
            );
            return;
        }
        if args.len() < want || args.len() > want + 1 || args.iter().any(|a| a.name.is_some()) {
            let usage = if eq {
                "assert_eq(a, b)` or `assert_eq(a, b, \"message\")"
            } else {
                "assert(condition)` or `assert(condition, \"message\")"
            };
            self.err("E0448", format!("use `{usage}`"), span);
            return;
        }
        let message = match args.get(want) {
            Some(a) => match self.ast.expr(a.value).kind {
                ExprKind::Str(s) => self.name(s).to_string(),
                _ => {
                    self.err(
                        "E0431",
                        format!("the message of `{n}` must be a string literal"),
                        self.span_of(a.value),
                    );
                    return;
                }
            },
            None => {
                let text = |l: &Self, a: &Arg| {
                    let s = l.sm.snippet(l.span_of(a.value));
                    s.split_whitespace().collect::<Vec<_>>().join(" ")
                };
                if eq {
                    format!("{} == {}", text(self, &args[0]), text(self, &args[1]))
                } else {
                    text(self, &args[0])
                }
            }
        };
        // Custom strings give `{`, `}` meaning; keep the message plain.
        let message: String = message
            .chars()
            .map(|c| match c {
                '{' => '(',
                '}' => ')',
                c => c,
            })
            .take(MAX_ASSERT_MESSAGE)
            .collect();
        let mut pieces = vec![Piece::Text(format!("{}{message}", super::TEST_FAILED))];
        let failed = if eq {
            let (a, at) = self.expr(args[0].value, None);
            let (b, _) = self.expr(args[1].value, Some(at));
            pieces.push(Piece::Text(" (".into()));
            pieces.push(Piece::Arg(a));
            pieces.push(Piece::Text(" != ".into()));
            pieces.push(Piece::Arg(b));
            pieces.push(Piece::Text(")".into()));
            self.b.compare(a, "Ne", b)
        } else {
            let (c, ct) = self.expr(args[0].value, Some(Type::BOOL));
            self.expect_bool(ct, self.span_of(args[0].value));
            self.b.value(self.sp.not, &[c])
        };
        let text = self.build_string(pieces);
        let Some(log) = self.cat.action_by_ident("log_to_inspector") else {
            return;
        };
        let mut then = vec![action(log, &[text]), action(self.sp.abort, &[])];
        // The log and the abort are the assert's own: they map to its line.
        for s in &mut then {
            s.stamp(self.cur_src);
        }
        self.emit(Stmt::If {
            cond: failed,
            then,
            elifs: Vec::new(),
            els: None,
            src: Src::NONE,
        });
    }

    fn resolve_catalog(&self, n: &str, stmt: bool) -> Option<Callee> {
        let a = self.cat.action_by_ident(n);
        let v = self.cat.value_by_ident(n);
        match (stmt, a, v) {
            (true, Some(a), _) => Some(Callee::Action(a)),
            (_, _, Some(v)) => Some(Callee::Value(v)),
            (false, Some(a), None) => Some(Callee::Action(a)),
            _ => None,
        }
    }

    fn unknown_function(&mut self, n: &str, span: Span, stmt: bool) {
        let mut cands: Vec<&str> = self.cat.values.iter().map(|f| f.ident).collect();
        if stmt {
            cands.extend(self.cat.actions.iter().map(|f| f.ident));
        }
        let user: Vec<String> = self
            .items
            .iter()
            .filter(|(_, r)| matches!(r, ItemRef::Fn(_)))
            .map(|((_, k), _)| self.name(*k).to_string())
            .collect();
        cands.extend(user.iter().map(String::as_str));
        // A Workshop or OverPy spelling that reads alike is the surest
        // answer (`getAllPlayers`, `All Players`); a near miss of the names
        // here comes next, then a near miss of those spellings.
        let exact = aliases::alias_of_exact(self.cat, n, stmt);
        let s = exact
            .map(str::to_string)
            .or_else(|| suggest(n, cands).map(str::to_string))
            .or_else(|| aliases::alias_of(self.cat, n, stmt).map(str::to_string));
        let d = self
            .err("E0443", format!("cannot find function `{n}`"), span)
            .with_label("not found");
        if let Some(s) = s {
            d.did_you_mean(&s);
        }
    }

    /// `recv.method(args)`
    pub fn method_call(
        &mut self,
        recv: AstExpr,
        method: Ident,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<(ExprId, Type)> {
        if self.peek_struct(recv).is_some() {
            let v = self.method_call_val(recv, method, args, span, stmt)?;
            return Some(self.scalar(v, span));
        }
        if self.is_plain_method(method.sym)
            && let Some(r) = self.plain_method_call(recv, method, args, span, stmt)
        {
            return r;
        }
        let m = self.name(method.sym).to_string();
        if matches!(m.as_str(), "is_some" | "is_none" | "unwrap_or") && self.item(&method).is_none()
        {
            return Some(self.option_method(recv, &m, args, span));
        }
        // Array mutation methods (statements on a place).
        if stmt && matches!(m.as_str(), "push" | "remove" | "remove_at") {
            if self.captured_write(recv, args, span) {
                return Some((self.b.null(), Type::VOID));
            }
            self.for_target(recv, |l| l.array_mutation(recv, &m, args, span));
            return Some((self.b.null(), Type::VOID));
        }
        if let Some(ItemRef::Fn(fi)) = self.item(&method).copied()
            && self.fns[fi as usize].sub.is_none()
        {
            self.note_item(method.span, ItemRef::Fn(fi));
            let r = self.recv_expr(recv, None);
            let v = self.user_call_val(
                fi as usize,
                Some(Recv::Val(Val::S(r.0, r.1))),
                args,
                span,
                stmt,
            )?;
            return Some(self.scalar(v, span));
        }
        if matches!(m.as_str(), "sum" | "sum_by") {
            return self.sum_method(recv, &m, args, span);
        }
        if matches!(m.as_str(), "find" | "min_by" | "max_by") {
            return self.pick_method(recv, &m, args, span, method.span, stmt);
        }
        let alias = METHOD_ALIASES
            .iter()
            .find(|(a, _)| *a == m)
            .map(|(_, t)| *t);
        let mut candidates: Vec<String> = Vec::new();
        if let Some(a) = alias {
            candidates.push(a.to_string());
        }
        candidates.push(m.clone());
        candidates.push(format!("{m}_of"));
        for c in &candidates {
            if let Some(callee) = self.resolve_catalog(c, stmt) {
                let f = match callee {
                    Callee::Action(a) => self.cat.action(a),
                    Callee::Value(v) => self.cat.value(v),
                };
                if f.params.is_empty() {
                    continue;
                }
                let expected = Type::from_catalog(f.params[0].ty);
                self.note_callee(method.span, callee);
                let r = self.recv_expr(recv, Some(expected));
                let arr_ty = r.1;
                let out = self.catalog_call(
                    callee,
                    Some((r, self.span_of(recv))),
                    args,
                    span,
                    method.span,
                    stmt,
                );
                if matches!(m.as_str(), "with" | "without") {
                    return out.map(|(e, t)| (self.one_element_arg(e, arr_ty), t));
                }
                return out;
            }
        }
        let (_, rt) = self.recv_expr(recv, None);
        let ts = self.ty_str(rt);
        let mut cands: Vec<&str> = METHOD_ALIASES.iter().map(|(a, _)| *a).collect();
        cands.extend(
            self.cat
                .values
                .iter()
                .filter(|f| !f.params.is_empty())
                .map(|f| f.ident),
        );
        let s = suggest(&m, cands).map(str::to_string);
        let d = self.err(
            "E0444",
            format!("no method `{m}` on type `{ts}`"),
            method.span,
        );
        if let Some(s) = s {
            d.help.push(format!("did you mean `.{s}()`?"));
        }
        None
    }

    /// `a.find(|x| ..)`, `a.min_by(|x| ..)` and `a.max_by(|x| ..)` on a
    /// plain array: `First Of(Filtered Array(a, ..))`, and `First Of` or
    /// `Last Of` of `Sorted Array(a, ..)`. On an empty array, or when
    /// nothing matches, they give what `First Of` of an empty array gives,
    /// `x[0]` of it (check A4), as `first()` does. Which of several
    /// elements with the least or greatest key is given depends on how the
    /// game orders ties, which is not checked.
    fn pick_method(
        &mut self,
        recv: AstExpr,
        m: &str,
        args: &[Arg],
        span: Span,
        name_span: Span,
        stmt: bool,
    ) -> Option<(ExprId, Type)> {
        // The catalog would fill a missing condition with its default.
        if args.len() != 1 {
            self.err("E0463", format!("`.{m}()` takes 1 argument"), span);
            return None;
        }
        let (by, of) = match m {
            "find" => ("filtered_array", self.sp.first_of),
            "min_by" => ("sorted_array", self.sp.first_of),
            _ => ("sorted_array", self.sp.last_of),
        };
        let callee = Callee::Value(self.cat.value_by_ident(by)?);
        let expected =
            Type::from_catalog(self.cat.value(self.cat.value_by_ident(by)?).params[0].ty);
        let r = self.expr(recv, Some(expected));
        let (sel, t) = self.catalog_call(
            callee,
            Some((r, self.span_of(recv))),
            args,
            span,
            name_span,
            stmt,
        )?;
        Some((self.b.value(of, &[sel]), t.elem()))
    }

    /// `recv.method(args)` where it may produce a struct: a method of the
    /// receiver's struct, an array-of-structs method, or a free function
    /// called as a method.
    pub(crate) fn method_call_val(
        &mut self,
        recv: AstExpr,
        method: Ident,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<Val> {
        if let Some(rt) = self.peek_struct(recv) {
            let m = self.name(method.sym).to_string();
            if rt.depth > 0 {
                if matches!(m.as_str(), "push" | "remove_at") {
                    return self.for_target(recv, |l| {
                        l.struct_array_method(recv, rt, &m, args, span, stmt)
                    });
                }
                return self.struct_array_method(recv, rt, &m, args, span, stmt);
            }
            let Some(fi) = self.method_of(rt, method.sym) else {
                let s = self.ty_str(rt);
                let cands: Vec<String> = self
                    .struct_of(rt)
                    .map(|d| {
                        d.methods
                            .iter()
                            .map(|(n, _)| self.name(*n).to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                let sug = suggest(&m, cands.iter().map(String::as_str)).map(str::to_string);
                let d = self.err(
                    "E0444",
                    format!("no method `{m}` on type `{s}`"),
                    method.span,
                );
                match sug {
                    Some(sug) => d.help.push(format!("did you mean `.{sug}()`?")),
                    None => d.help.push(format!(
                        "declare it in `impl {s} {{ fn {m}(&self) {{ ... }} }}`"
                    )),
                }
                self.val(recv, None);
                return None;
            };
            self.note_item(method.span, ItemRef::Fn(fi as u16));
            let takes_self = self.fn_decl(fi).params.first().and_then(|p| p.receiver);
            let r = match takes_self {
                Some(Receiver::RefMut) => Recv::Place(recv),
                Some(_) => Recv::Val(self.val(recv, Some(rt))),
                None => {
                    let s = self.ty_str(rt);
                    self.err(
                        "E0444",
                        format!("`{m}` is an associated function of `{s}`, not a method"),
                        method.span,
                    )
                    .with_help(format!("call it as `{s}::{m}(...)`"));
                    return None;
                }
            };
            return self.user_call_val(fi, Some(r), args, span, stmt);
        }
        if let Some(ItemRef::Fn(fi)) = self.item(&method).copied()
            && self.fns[fi as usize].sub.is_none()
        {
            self.note_item(method.span, ItemRef::Fn(fi));
            let r = self.val(recv, None);
            return self.user_call_val(fi as usize, Some(Recv::Val(r)), args, span, stmt);
        }
        self.method_call(recv, method, args, span, stmt)
            .map(|(e, t)| Val::S(e, t))
    }

    /// Lowers a call to a catalog action or value.
    fn catalog_call(
        &mut self,
        callee: Callee,
        recv: Option<((ExprId, Type), Span)>,
        args: &[Arg],
        span: Span,
        name_span: Span,
        stmt: bool,
    ) -> Option<(ExprId, Type)> {
        let (f, is_action): (&'static Func, bool) = match callee {
            Callee::Action(a) => (self.cat.action(a), true),
            Callee::Value(v) => (self.cat.value(v), false),
        };
        if is_action && !stmt {
            self.err(
                "E0445",
                format!("`{}` is an action and does not produce a value", f.ident),
                name_span,
            );
            return None;
        }
        if is_action && self.in_condition {
            self.err(
                "E0446",
                format!("action `{}` cannot be used in a condition", f.ident),
                name_span,
            );
            return None;
        }
        if f.tags.has(Tags::TEST) && !self.in_test {
            self.err(
                "E0474",
                format!("`{}` can only be used in a `#[test]` function", f.ident),
                name_span,
            )
            .with_help("it reads the simulator, which only `overrust test` runs; the game has no such value");
        }
        let value_id = match callee {
            Callee::Value(v) => Some(v),
            _ => None,
        };
        let lambda = value_id.is_some_and(|v| is_lambda_value(self.sp, v));
        let variadic = f.tags.has(Tags::VARIADIC);

        // Assign arguments to parameter slots.
        let n = f.params.len();
        let mut slots: Vec<Option<(ExprId, Type)>> = vec![None; n];
        let mut extra: Vec<(ExprId, Type)> = Vec::new();
        let mut next = 0usize;
        let recv_span = recv.map_or(Span::DUMMY, |r| r.1);
        let recv = recv.map(|r| r.0);
        if let Some(r) = recv
            && n > 0
        {
            // The receiver is the first argument, and is checked as one.
            if f.params[0].ty.base != BaseTy::Var {
                let expected = Type::from_catalog(f.params[0].ty);
                self.check_arg(f, 0, expected, r.1, r.0, recv_span);
            }
            slots[0] = Some(r);
            next = 1;
        }
        let mut arr_ty = recv.map(|r| r.1);
        // The source of each argument given (`custom_string` reads its
        // text, and names the arguments its placeholders leave out).
        let mut srcs: Vec<Option<AstExpr>> = vec![None; f.params.len()];
        // The game keeps evaluating these arguments: nothing in them is
        // copied to a temporary (see `live_args`).
        let live = is_action && reevaluates(f);
        if live {
            self.live_args += 1;
        }
        // Live arguments whose values need actions run first (W0114).
        let mut frozen: Vec<(usize, Span)> = Vec::new();
        for a in args {
            let idx = match a.name {
                Some(nm) => {
                    let pn = self.name(nm.sym).to_string();
                    match f.params.iter().position(|p| p.name == pn) {
                        Some(i) => i,
                        None => {
                            let cands: Vec<&str> = f.params.iter().map(|p| p.name).collect();
                            let s = suggest(&pn, cands).map(str::to_string);
                            let list = f
                                .params
                                .iter()
                                .map(|p| p.name)
                                .collect::<Vec<_>>()
                                .join(", ");
                            let d = self
                                .err(
                                    "E0447",
                                    format!("`{}` has no parameter named `{pn}`", f.ident),
                                    nm.span,
                                )
                                .with_note(format!("parameters: {list}"));
                            if let Some(s) = s {
                                d.help.push(format!("did you mean `{s}`?"));
                            }
                            continue;
                        }
                    }
                }
                None => {
                    while next < n && slots[next].is_some() {
                        next += 1;
                    }
                    if next >= n {
                        if variadic {
                            let elem_expected = arr_ty.map(Type::elem);
                            let mut m = self.mark();
                            let v = self.expr(a.value, elem_expected);
                            if !reevaluates(f) {
                                self.settle_slots(&mut m, &mut slots, &mut extra);
                            }
                            extra.push(v);
                        } else {
                            let sig = format!("signature: {}", self.signature(f));
                            let sp = self.span_of(a.value);
                            self.err(
                                "E0448",
                                format!(
                                    "`{}` takes {} argument{}",
                                    f.ident,
                                    n,
                                    if n == 1 { "" } else { "s" }
                                ),
                                sp,
                            )
                            .with_label("unexpected argument")
                            .with_note(sig);
                        }
                        continue;
                    }
                    next
                }
            };
            if slots[idx].is_some() {
                self.err(
                    "E0449",
                    format!("parameter `{}` given more than once", f.params[idx].name),
                    self.span_of(a.value),
                );
                continue;
            }
            let p = &f.params[idx];
            let mut m = self.mark();
            let lowered = if lambda && idx == 1 {
                self.lambda_arg(a.value, arr_ty.unwrap_or(Type::ANY.array()))
            } else if p.ty.base == BaseTy::Var {
                self.var_arg(f, idx, a.value)
            } else {
                let expected = Type::from_catalog(p.ty);
                let (e, t) = self.expr(a.value, Some(expected));
                self.check_arg(f, idx, expected, t, e, self.span_of(a.value));
                (e, t)
            };
            if idx == 0 {
                arr_ty = Some(lowered.1);
            }
            if let Some(s) = srcs.get_mut(idx) {
                *s = Some(a.value);
            }
            if live && self.frozen_by(lowered.0, self.stmts_since(&m)) {
                frozen.push((idx, self.span_of(a.value)));
            }
            // Arguments are evaluated left to right, except where the game
            // keeps evaluating them: there they stay live reads.
            if !reevaluates(f) {
                self.settle_slots(&mut m, &mut slots, &mut extra);
            }
            slots[idx] = Some(lowered);
        }
        if live {
            self.live_args -= 1;
        }
        let mut out: Vec<ExprId> = Vec::with_capacity(n + extra.len());
        let mut tys: Vec<Type> = Vec::with_capacity(n);
        for (i, slot) in slots.into_iter().enumerate() {
            match slot {
                Some((e, t)) => {
                    out.push(e);
                    tys.push(t);
                }
                None => {
                    let p = &f.params[i];
                    match p.default.and_then(|d| lower_default(&mut self.b, d, p.ty)) {
                        Some(e) => {
                            out.push(e);
                            tys.push(Type::from_catalog(p.ty));
                        }
                        None => {
                            let sig = format!("signature: {}", self.signature(f));
                            self.err(
                                "E0450",
                                format!("missing argument `{}` for `{}`", p.name, f.ident),
                                span,
                            )
                            .with_note(sig);
                            out.push(self.b.null());
                            tys.push(Type::ERROR);
                        }
                    }
                }
            }
        }
        out.extend(extra.iter().map(|x| x.0));
        if live {
            self.warn_frozen(f, &out, &frozen);
        }
        if let Some(d) = crate::refused::refused(
            self.cat,
            &self.b,
            f,
            crate::refused::Args {
                exprs: &out,
                given: &[],
            },
            span,
        ) {
            self.diags.push(d);
        }
        match callee {
            Callee::Action(a) => {
                self.note_control(a);
                if a == self.sp.wait || f.ident == "wait_until" || a == self.sp.call_subroutine {
                    self.mark_yield();
                }
                if reevaluates(f) {
                    let later = !out.iter().any(|&e| self.never_reevaluates(e));
                    for &e in &out {
                        self.pin_locals_in(e, later);
                    }
                }
                self.emit(action(a, &out));
                Some((self.b.null(), Type::VOID))
            }
            Callee::Value(v) if v == self.sp.custom_string => {
                Some((self.custom_string_call(&srcs, &out, span), Type::STRING))
            }
            // `Number(..)` and `Team(..)` take only a constant written in
            // place, and the game writes that constant bare (`Team(All)`
            // reads back as `All Teams`; `Number(Global.x)` and
            // `Team(All Teams)` are refused, sitting 2026-12-06 row 2h): the
            // argument is the value.
            Callee::Value(v) if matches!(f.ident, "number" | "team") && out.len() == 1 => {
                let ret = self.refine_return(v, f, &tys, &extra);
                Some((out[0], ret))
            }
            Callee::Value(v) => {
                self.check_event_value(f, name_span);
                let ret = self.refine_return(v, f, &tys, &extra);
                let sum = v == self.sp.add || v == self.sp.subtract;
                if sum && ret == Type::NUMBER && tys.contains(&Type::VECTOR) {
                    self.vector_sums.insert(span);
                }
                if f.ident == "index_of_array_value" && out.len() == 2 {
                    let (hay, needle) = (tys[0], tys[1]);
                    // An array of arrays: the needle must be one of its rows.
                    if hay.depth >= 2 && !self.check_assign(hay.elem(), needle, span) {
                        return None;
                    }
                    // Searching for an array means searching for a row,
                    // whatever the haystack's static type (`[Any]` too).
                    if hay.depth >= 2 || needle.depth >= 1 {
                        let at = self.index_of_row(out[0], out[1], needle, span)?;
                        return Some((at, ret));
                    }
                    // An `Any` needle in an `[Any]`: a row at run time would
                    // be searched flat by the game.
                    if hay.depth == 1 && hay.elem().is_any() && needle.is_any() && !hay.is_error() {
                        self.warn(
                            "W0439",
                            "`index_of` of an `Any` in an array of `Any`: if both are arrays when the program runs, the game searches the rows laid end to end, not for an equal row",
                            span,
                        )
                        .with_help("give the needle (or the array) a type that says it is an array, so each row is compared whole: `[[Number]]` and `[Number]`");
                    }
                }
                Some((self.b.value(v, &out), ret))
            }
        }
    }

    /// Whether `e` reads the element or index of the closure being lowered:
    /// a `Current Array Element` or `Current Array Index` that is not inside
    /// a closure of `e`'s own (those read their own element).
    fn reads_enclosing_element(&self, e: ExprId) -> bool {
        use overrust_workshop::Expr;
        match self.b.get(e) {
            Expr::Value(v, args) => {
                if *v == self.sp.current_array_element || *v == self.sp.current_array_index {
                    return true;
                }
                // The array of a closure value is read here, its closure
                // (the second argument) in its own element.
                let own = if is_lambda_value(self.sp, *v) {
                    1
                } else {
                    args.len()
                };
                args.iter()
                    .take(own)
                    .any(|&a| self.reads_enclosing_element(a))
            }
            Expr::Player(p, _) => self.reads_enclosing_element(*p),
            _ => false,
        }
    }

    /// `Index Of Array Value(rows, row)` on an array of arrays: the position
    /// of the first row equal to `row`, or -1.
    ///
    /// The game's own value does not search rows. It looks for the first
    /// element of `row` in the rows laid end to end and gives the position
    /// in that flat list: `[5, 6]` in `[[1, 2, 3], [5, 6]]` is 3, and in
    /// `[[1, 2], [6, 5]]` 3 as well, though there is no such row (n-ledger.ow
    /// R4a to R4h, 2026-12-12, game 2.26.0.0). `Array Contains` does compare
    /// whole rows, so each row is asked in turn: `Index Of Array Value(
    /// Mapped Array(rows, Array Contains(Array(Current Array Element),
    /// row)), True)`. The row is read for every element, so it is copied
    /// first when it is an expression that gives another value each time or
    /// reads another closure's element (E0549).
    fn index_of_row(
        &mut self,
        rows: ExprId,
        row: ExprId,
        row_ty: Type,
        span: Span,
    ) -> Option<ExprId> {
        if self.reads_enclosing_element(row) {
            self.err(
                "E0549",
                "`index_of` on an array of arrays cannot search for the element of an enclosing closure",
                span,
            )
            .with_note(
                "the game's `Index Of Array Value` looks for a row's first element in the rows laid end to end, so a row is found by asking each row in a closure of its own, which would name its own element",
            )
            .with_help("search with a `for` loop over the rows, or give the row a name outside the closure");
            return None;
        }
        let row = self.snapshot(row, row_ty);
        if crate::opt::nondeterministic(&self.b, row) {
            self.err(
                "E0549",
                "`index_of` on an array of arrays cannot search for a value drawn here",
                span,
            )
            .with_note("each row is compared in turn, and a draw would be made again for each")
            .with_help("store the draw in a `let` first (`let r = ..; rows.index_of(r)`)");
            return None;
        }
        let contains = self.cat.value_by_ident("array_contains")?;
        let index_of = self.cat.value_by_ident("index_of_array_value")?;
        let element = self.b.value0(self.sp.current_array_element);
        let one_row = self.b.value(self.sp.array, &[element]);
        let same = self.b.value(contains, &[one_row, row]);
        let asked = self.b.value(self.sp.mapped_array, &[rows, same]);
        let yes = self.b.bool(true);
        Some(self.b.value(index_of, &[asked, yes]))
    }

    /// `custom_string("{0} of {1}", a, b)`: the game's own placeholders,
    /// filled from the arguments, as a text the string builder writes
    /// (split at the length limit, other braces kept). Its first argument
    /// must be written as a text: the game takes no other.
    /// `custom_string("{0} of {1}", a, b)`: the game's own Custom String,
    /// with its own rules: `{0}`, `{1}` and `{2}` show the arguments, and
    /// every other brace is text (no `{{` escapes, unlike `format!`). Each
    /// argument is evaluated once: one shown twice that changes each time
    /// it is read is drawn once, into a temporary.
    fn custom_string_call(
        &mut self,
        srcs: &[Option<AstExpr>],
        out: &[ExprId],
        span: Span,
    ) -> ExprId {
        use super::strings::Piece;
        let first = srcs.first().copied().flatten();
        let text = match first.map(|a| &self.ast.expr(a).kind) {
            Some(overrust_syntax::ast::ExprKind::Str(sym)) => self.name(*sym).to_string(),
            _ => {
                let sp = first.map_or(span, |a| self.span_of(a));
                self.err(
                    "E0451",
                    "argument `string` of `custom_string` must be a text, written as one",
                    sp,
                )
                .with_help("build a text from values with `format!(\"{} of {}\", a, b)`");
                return self.b.null();
            }
        };
        let c: Vec<char> = text.chars().collect();
        let mut pieces = Vec::new();
        // Which argument (0 to 2) each `Piece::Arg` shows.
        let mut shows: Vec<(usize, usize)> = Vec::new();
        let mut buf = String::new();
        let mut i = 0;
        while i < c.len() {
            let slot = (i + 2 < c.len() && c[i] == '{' && c[i + 2] == '}')
                .then(|| c[i + 1].to_digit(10))
                .flatten()
                .filter(|&d| d <= 2)
                .map(|d| d as usize);
            match slot {
                Some(d) => {
                    if !buf.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut buf)));
                    }
                    shows.push((pieces.len(), d));
                    let arg = out.get(d + 1).copied().unwrap_or_else(|| self.b.null());
                    pieces.push(Piece::Arg(arg));
                    i += 3;
                }
                None => {
                    buf.push(c[i]);
                    i += 1;
                }
            }
        }
        if !buf.is_empty() {
            pieces.push(Piece::Text(buf));
        }
        let given = |d: usize| srcs.get(d + 1).copied().flatten();
        let text_span = first.map_or(span, |a| self.span_of(a));
        for d in 0..3 {
            let at: Vec<usize> = shows.iter().filter(|s| s.1 == d).map(|s| s.0).collect();
            match (at.is_empty(), given(d)) {
                (true, Some(a)) => {
                    let sp = self.span_of(a);
                    self.err("E0435", "argument never shown by the text", sp)
                        .with_help(format!("show it with `{{{d}}}`, or remove it"));
                }
                (false, None) => {
                    self.err(
                        "E0433",
                        format!(
                            "the text shows `{{{d}}}`, but argument {} is not given",
                            d + 1
                        ),
                        text_span,
                    )
                    .with_note("the game shows a missing argument as 0");
                }
                _ => {}
            }
            if at.len() > 1
                && let Some(&e) = out.get(d + 1)
                && crate::opt::nondeterministic(&self.b, e)
            {
                let n = self.int.intern("_arg");
                let l = self.new_local(n, Type::ANY);
                self.write_local(l, e);
                let t = self.read_local(l);
                for k in at {
                    pieces[k] = Piece::Arg(t);
                }
            }
        }
        self.build_string(pieces)
    }

    /// The defaults of the parameters a call of `fi` leaves out, after
    /// the arguments it gives (taken left to right, `call_args`), in
    /// parameter order. What a default does changes no value taken before
    /// it: each is settled where it was taken. Subroutine calls do the
    /// same (`sub_call`).
    fn take_defaults(
        &mut self,
        fi: usize,
        vals: &mut [Option<(Val, Span)>],
        recv: bool,
        span: Span,
    ) {
        let f = self.fn_decl(fi);
        let given = self.mark();
        let mut marks: Vec<(usize, super::order::Mark)> = Vec::new();
        for (i, p) in f.params.iter().enumerate() {
            let Some(d) = p.default else { continue };
            let closure = p.ty.as_ref().is_some_and(super::closure::is_fn_type);
            if vals[i].is_some() || closure || (i == 0 && recv) {
                continue;
            }
            let declared = p.ty.as_ref().map(|t| self.resolve_type(t));
            // The function is on the stack meanwhile: a default that calls
            // it (`fn f(x = f())`) is a recursive call, not an endless one.
            self.inline_stack.push(fi);
            let v = self.val(d, declared);
            self.inline_stack.pop();
            vals[i] = Some((v, span));
            marks.push((i, self.mark()));
        }
        if marks.is_empty() {
            return;
        }
        // Latest mark first: settling inserts statements at a mark, which
        // moves every later one.
        for (i, mut m) in marks.iter().rev().copied() {
            if let Some((v, sp)) = vals[i].take() {
                vals[i] = Some((self.settle_val(&mut m, v), sp));
            }
        }
        let mut m = given;
        for (i, slot) in vals.iter_mut().enumerate() {
            if marks.iter().any(|&(k, _)| k == i) {
                continue;
            }
            if let Some((v, sp)) = slot.take() {
                *slot = Some((self.settle_val(&mut m, v), sp));
            }
        }
    }

    pub fn signature(&self, f: &Func) -> String {
        let ps: Vec<String> = f
            .params
            .iter()
            .map(|p| {
                let t = self.ty_str(Type::from_catalog(p.ty));
                match p.default {
                    Some(_) => format!("{}: {t} = ..", p.name),
                    None => format!("{}: {t}", p.name),
                }
            })
            .collect();
        let ret = if f.ret == overrust_catalog::Ty::VOID {
            String::new()
        } else {
            format!(" -> {}", self.ty_str(Type::from_catalog(f.ret)))
        };
        format!("{}({}){ret}", f.ident, ps.join(", "))
    }

    fn check_arg(
        &mut self,
        f: &Func,
        idx: usize,
        expected: Type,
        actual: Type,
        e: ExprId,
        span: Span,
    ) {
        // A constant-only slot takes the constant itself: `x as Any` must
        // not smuggle in a value (`Hero(Ana)` where `Ana` is required),
        // nor may an `if`, a `match` or a variable choose between
        // constants: the game has no value of these types, so an
        // `If-Then-Else` of them is not a valid argument (folding would
        // hide that only when optimising).
        let constant = matches!(self.b.get(e), Expr::Literal(..) | Expr::Text(_));
        if let Base::Literal(_) = expected.base
            && expected.depth == 0
            && (actual.is_any() || actual == expected)
            && !actual.is_error()
            && !constant
        {
            let p = &f.params[idx];
            let es = self.ty_str(expected);
            self.err(
                "E0451",
                format!(
                    "argument `{}` of `{}` must be a `{es}` constant, written as one",
                    p.name, f.ident
                ),
                span,
            );
            return;
        }
        // A constant that reached the slot through a parameter typed `Any`
        // (std's shape helpers take catalog options that way, as option
        // types cannot be parameter types, E0301) must be of the slot's own
        // option type, as a typed argument must be (`Type::accepts`): a
        // `BeamEffect` in `Create Effect` would paste as an option of
        // unknown effect.
        if let Base::Literal(want) = expected.base
            && expected.depth == 0
            && actual.is_any()
            && !actual.is_error()
            && let Expr::Literal(got, _) = self.b.get(e)
            && got.0 != want
        {
            let p = &f.params[idx];
            let es = self.ty_str(expected);
            let gs = self.ty_str(Type::of(Base::Literal(got.0)));
            self.err(
                "E0451",
                format!(
                    "argument `{}` of `{}` must be a `{es}` constant, found `{gs}`",
                    p.name, f.ident
                ),
                span,
            );
            return;
        }
        // An option where an array function takes any value: appending
        // one, or searching for one, would put or look for Null in the
        // array, which waits on the in-game check, as arrays of options do.
        if expected.is_any()
            && actual.option().is_some()
            && f.params.iter().any(|q| Type::from_catalog(q.ty).depth > 0)
        {
            let p = &f.params[idx];
            let as_ = self.ty_str(actual);
            self.err(
                "E0490",
                format!(
                    "argument `{}` of `{}` cannot be an `{as_}` yet",
                    p.name, f.ident
                ),
                span,
            )
            .with_note(
                "how the game keeps Null in an array (appending, searching, filtering) \
                 waits on the in-game check (`verify/nulls.ow`)",
            )
            .with_help("take the player out first with `if let Some(x) = ...` and pass `x`");
            return;
        }
        // The Workshop uses a player's position wherever a vector is
        // expected (its own defaults put `Event Player` in vector slots).
        if expected.accepts(actual) || (expected == Type::VECTOR && actual == Type::PLAYER) {
            return;
        }
        let p = &f.params[idx];
        let (es, as_) = (self.ty_str(expected), self.ty_str(actual));
        let msg = if let Base::Literal(_) = expected.base {
            format!(
                "argument `{}` of `{}` must be a `{es}` constant, found `{as_}`",
                p.name, f.ident
            )
        } else {
            format!(
                "mismatched types for argument `{}` of `{}`: expected `{es}`, found `{as_}`",
                p.name, f.ident
            )
        };
        let hint = match expected.base {
            Base::Literal(e) if e == self.sp.localized_string.0 => {
                Some(
                    "write one of the game's strings here, e.g. `\"{0} - {1}\"` or                      `LocalizedString::Victory`; it cannot be stored in a variable first"
                        .into(),
                )
            }
            Base::Literal(e) => {
                let en = &self.cat.enums[e as usize];
                Some(format!(
                    "write e.g. `{}::{}`",
                    en.name,
                    en.variants.first().map(|v| v.ident).unwrap_or("Variant")
                ))
            }
            _ => super::option::unwrap_help(expected, actual).map(str::to_string),
        };
        let d = self.err("E0451", msg, span);
        if let Some(h) = hint {
            d.help.push(h);
        }
    }

    /// Refines generic `Array<Any>` / `Any` return types from argument types.
    fn refine_return(&self, v: ValueId, f: &Func, tys: &[Type], extra: &[(ExprId, Type)]) -> Type {
        let sp = self.sp;
        let ret = Type::from_catalog(f.ret);
        let arg0 = tys.first().copied().unwrap_or(Type::ANY);
        let names = |s: &str| self.cat.value_by_ident(s) == Some(v);
        if (v == sp.filtered_array
            || v == sp.sorted_array
            || names("randomized_array")
            || names("remove_from_array")
            || names("array_slice"))
            && arg0.depth > 0
        {
            return arg0;
        }
        if v == sp.append_to_array && arg0.depth > 0 {
            return arg0;
        }
        if v == sp.mapped_array {
            return tys.get(1).copied().unwrap_or(Type::ANY).array();
        }
        if v == sp.first_of || v == sp.last_of || v == sp.random_value_in_array {
            return arg0.elem();
        }
        if v == sp.array {
            let mut t = arg0;
            for (_, et) in extra {
                if *et != t {
                    t = Type::ANY;
                }
            }
            return t.array();
        }
        if (v == sp.add || v == sp.subtract || v == sp.multiply || v == sp.divide) && tys.len() == 2
        {
            let other = match (tys[0] == Type::VECTOR, tys[1] == Type::VECTOR) {
                (true, _) => Some(tys[1]),
                (_, true) => Some(tys[0]),
                _ => None,
            };
            if let Some(other) = other {
                return if v == sp.add || v == sp.subtract {
                    vector_sum_type(other)
                } else {
                    Type::VECTOR
                };
            }
            if tys[0] == Type::NUMBER && tys[1] == Type::NUMBER {
                return Type::NUMBER;
            }
        }
        if (v == sp.min || v == sp.max) && tys.len() == 2 {
            return Type::NUMBER;
        }
        ret
    }

    /// A closure argument of an array value: binds the parameter(s) to
    /// `Current Array Element` / `Current Array Index`.
    fn lambda_arg(&mut self, arg: AstExpr, arr_ty: Type) -> (ExprId, Type) {
        // A closure parameter of the enclosing function, passed on.
        if let Some(info) = self.closure_for_array(arg, arr_ty) {
            let span = self.span_of(arg);
            return self.lower_closure_for_array(&info, span, |l, params, body| {
                l.lambda_with(params, body, arr_ty)
            });
        }
        let ExprKind::Lambda { params, body } = &self.ast.expr(arg).kind else {
            // A plain expression (may use `current_array_element` directly).
            self.lambda_depth += 1;
            let r = self.expr(arg, None);
            self.lambda_depth -= 1;
            return r;
        };
        if params.len() > 2 {
            self.err(
                "E0452",
                "array closures take at most two parameters: `|element, index|`",
                self.span_of(arg),
            );
        }
        self.lambda_with(params, *body, arr_ty)
    }

    /// An array closure with the given parameters and body.
    pub(crate) fn lambda_with(
        &mut self,
        params: &[overrust_syntax::ast::Ident],
        body: AstExpr,
        arr_ty: Type,
    ) -> (ExprId, Type) {
        self.lambda_depth += 1;
        self.push_scope();
        let depth = self.lambda_depth;
        if let Some(p) = params.first()
            && p.sym != self.sym.underscore
        {
            self.bind_at(
                *p,
                Binding::Lambda {
                    depth,
                    index: false,
                    ty: arr_ty.elem(),
                },
                true,
            );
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
        let r = self.expr(body, None);
        self.in_condition = saved;
        // Closure scopes hold no locals; drop without touching live ranges.
        self.drop_scope();
        self.lambda_depth -= 1;
        r
    }

    /// A bare variable/subroutine name argument (`Var` parameter).
    fn var_arg(&mut self, f: &Func, idx: usize, arg: AstExpr) -> (ExprId, Type) {
        let sp_ = self.span_of(arg);
        let ExprKind::Name(id) = self.ast.expr(arg).kind else {
            self.err(
                "E0453",
                format!(
                    "argument `{}` of `{}` must be a variable name",
                    f.params[idx].name, f.ident
                ),
                sp_,
            );
            return (self.b.null(), Type::ERROR);
        };
        if let Some((b, decl)) = self.lookup_decl(id.sym) {
            self.read_decls.extend(decl);
            self.note_binding(id, b, decl);
        } else if let Some(r) = self.item(&id).copied() {
            self.note_item(id.span, r);
        }
        let player_family = f.wname.contains("Player Variable");
        if f.ident == "call_subroutine" || f.ident == "start_rule" {
            if let Some(ItemRef::Fn(fi)) = self.item(&id).copied()
                && self.fns[fi as usize].sub.is_some()
            {
                self.note_sub_call(fi as usize, None);
                let fi = self.own_copy(fi as usize, sp_);
                let Some(s) = self.fns[fi].sub else {
                    return (self.b.null(), Type::ERROR);
                };
                let takes = self.sub_sigs[fi].as_ref().is_some_and(|g| g.takes_values());
                if takes {
                    let n = self.name(id.sym).to_string();
                    self.err(
                        "E0465",
                        format!("`{}` cannot run `{n}`, which takes arguments or returns a value", f.ident),
                        sp_,
                    )
                    .with_note("its parameters and result live in variables that only a direct call sets and reads")
                    .with_help(if f.ident == "start_rule" {
                        format!("start a subroutine without parameters that calls `{n}(...)`")
                    } else {
                        format!("call it directly: `{n}(...)`")
                    });
                    return (self.b.null(), Type::ERROR);
                }
                return (self.b.add(Expr::SubRef(s)), Type::VOID);
            }
            let n = self.name(id.sym).to_string();
            self.err("E0454", format!("`{n}` is not a subroutine"), sp_)
                .with_help("declare it with `#[subroutine] fn ...`");
            return (self.b.null(), Type::ERROR);
        }
        if let Some(Binding::Local(l)) = self.lookup(id.sym) {
            let local = &self.locals[l as usize];
            let scope = local.scope;
            let ty = local.ty;
            if (scope == VarScope::Player) != player_family {
                let n = self.name(id.sym).to_string();
                self.err(
                    "E0455",
                    format!(
                        "local `{n}` is stored in a {} variable here; use the {} form of `{}`",
                        if scope == VarScope::Player {
                            "player"
                        } else {
                            "global"
                        },
                        if scope == VarScope::Player {
                            "player"
                        } else {
                            "global"
                        },
                        f.ident
                    ),
                    sp_,
                );
            }
            let v = self.local_var(l);
            return (self.b.add(Expr::VarRef(scope, v)), ty);
        }
        match self.item(&id).copied() {
            Some(ItemRef::Global(g)) if !player_family => {
                let g = &self.globals[g as usize];
                let (idx, ty) = (g.idx, g.ty);
                (self.b.add(Expr::VarRef(VarScope::Global, idx)), ty)
            }
            Some(ItemRef::Player(p)) if player_family => {
                let p = &self.players[p as usize];
                let (idx, ty) = (p.idx, p.ty);
                (self.b.add(Expr::VarRef(VarScope::Player, idx)), ty)
            }
            _ => {
                let n = self.name(id.sym).to_string();
                let kind = if player_family { "player" } else { "global" };
                self.err("E0456", format!("`{n}` is not a {kind} variable"), sp_);
                (self.b.null(), Type::ERROR)
            }
        }
    }

    /// Calls a user function: a subroutine call or an inline expansion.
    pub fn user_call(
        &mut self,
        fi: usize,
        recv: Option<(ExprId, Type)>,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<(ExprId, Type)> {
        let recv = recv.map(|(e, t)| Recv::Val(Val::S(e, t)));
        let v = self.user_call_val(fi, recv, args, span, stmt)?;
        Some(self.scalar(v, span))
    }

    /// Calls a user function, which may take and return structs.
    pub(crate) fn user_call_val(
        &mut self,
        fi: usize,
        recv: Option<Recv>,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<Val> {
        let v = self.worked_out_once(|l| l.lower_user_call(fi, recv, args, span, stmt))?;
        Some(self.one_result(v))
    }

    fn lower_user_call(
        &mut self,
        fi: usize,
        recv: Option<Recv>,
        args: &[Arg],
        span: Span,
        stmt: bool,
    ) -> Option<Val> {
        let f = self.fn_decl(fi);
        let targs = self.pending_targs.take();
        let struct_targs = self.pending_struct_targs.take();
        let expected = self.call_expected.take();
        if !self.in_test && self.fn_item(fi).attr(self.sym.test).is_some() {
            let n = self.name(f.name.sym).to_string();
            let msg = format!("`{n}` is a test: only `overrust test` runs it");
            self.err("E0477", msg, span)
                .with_help("move what both need into a function without `#[test]`");
            return None;
        }
        self.note_call(fi);
        if self.fns[fi].sub.is_some() {
            if targs.is_some() {
                let n = self.name(f.name.sym).to_string();
                self.err("E0538", format!("`{n}` takes no type arguments"), span);
            }
            let recv = match recv {
                Some(Recv::Val(v)) => Some(v),
                Some(Recv::Place(e)) => Some(self.val(e, None)),
                None => None,
            };
            return self.sub_call(fi, recv, args, span, stmt);
        }
        self.inlined += 1;
        if self.inlined > super::MAX_INLINED {
            if self.inlined == super::MAX_INLINED + 1 {
                self.err(
                    "E0501",
                    format!(
                        "the program inlines over {} function calls, too many to fit the \
                         Workshop's element limit",
                        super::MAX_INLINED
                    ),
                    span,
                )
                .with_help("make a function that is called from many places a `#[subroutine]`");
            }
            return None;
        }
        if self.inline_stack.contains(&fi) {
            let n = self.name(f.name.sym).to_string();
            if self.has_closure_param(fi) {
                self.err(
                    "E0534",
                    format!("recursive call to `{n}`, which takes a closure"),
                    span,
                )
                .with_note("a function with a closure parameter is always inlined, and an inlined function cannot call itself")
                .with_help("use a loop, or take no closure");
                return None;
            }
            self.err("E0459", format!("recursive call to `{n}`"), span)
                .with_note("functions are inlined; recursion is not supported")
                .with_help("make it a `#[subroutine]` (see E0464 for what recursion allows), or use a loop");
            return None;
        }
        // `&mut self` binds the receiver's places; anything else is a value.
        let mut recv_places: Option<(Type, Vec<super::stmt::Place>)> = None;
        let recv_val = match recv {
            Some(Recv::Place(e)) => {
                let named = target_root(self.ast, e);
                match if named { self.place_leaves(e) } else { None } {
                    Some(p) => {
                        if self.closure_body > 0
                            && p.1
                                .iter()
                                .any(|pl| matches!(pl.base, super::stmt::PlaceBase::Local(_)))
                        {
                            self.mark_read(e);
                            for a in args {
                                self.mark_read(a.value);
                            }
                            self.err(
                                "E0533",
                                "a closure cannot change a variable it captures",
                                self.span_of(e),
                            )
                            .with_note("a closure reads the locals of the code that passes it, and this method takes `&mut self`")
                            .with_help("do the change in the function that takes the closure, or keep the value in a `global`");
                            return None;
                        }
                        recv_places = Some(p)
                    }
                    None => {
                        self.err(
                            "E0337",
                            "this method takes `&mut self`, so it must be called on a variable",
                            self.span_of(e),
                        )
                        .with_help("store the value in a `let` first");
                        return None;
                    }
                }
                None
            }
            Some(Recv::Val(v)) => Some(v),
            None => None,
        };
        let recv_ty = match (&recv_places, &recv_val) {
            (Some((t, _)), _) => Some(*t),
            (None, Some(v)) => Some(v.ty()),
            _ => None,
        };
        // Evaluate arguments in the caller's scope. A `&mut self` receiver
        // holds the first parameter: a placeholder stands for it.
        let recv_val = match (&recv_places, recv_val) {
            (Some(_), _) => Some(Val::S(self.b.null(), Type::ERROR)),
            (None, v) => v,
        };
        let recv_bases: Vec<super::stmt::PlaceBase> = recv_places
            .as_ref()
            .map_or_else(Vec::new, |(_, p)| p.iter().map(|pl| pl.base).collect());
        let (mut vals, closure_args) = self.call_args(
            fi,
            recv_val,
            args,
            span,
            super::generics::CallTypes {
                targs,
                struct_targs,
                recv_ty,
                expected,
            },
        );
        let env = self.inferred_env.take();
        let inst = self.inferred_self.take();
        if !recv_bases.is_empty() {
            let guard = self.receiver_vars(&recv_bases);
            for &ci in closure_args.iter().flatten() {
                self.closures[ci as usize]
                    .guard
                    .extend(guard.iter().copied());
            }
        }
        let expr_fn = f.body.stmts.len() == 1
            && (matches!(
                f.body.stmts[0].kind,
                overrust_syntax::ast::StmtKind::Expr(_)
            ) || is_value_tail(&f.body.stmts[0]))
            && f.ret.is_some();
        if !expr_fn && self.in_condition {
            let n = self.name(f.name.sym).to_string();
            self.err(
                "E0460",
                format!("`{n}` contains statements and cannot be used in a condition or closure"),
                span,
            )
            .with_help("only single-expression functions can be used here");
            return None;
        }
        // An expression function's parameters are read where they are
        // used. That is right only when nothing runs between the call and
        // the read: not when the body calls a function with statements
        // (they run first), and not when the argument reads a closure's
        // element and the body has a closure of its own (the element would
        // be that closure's).
        // In an argument the game keeps evaluating, a body that can be
        // written as one expression is one, and its parameters are read
        // where they are used (C1, `live.rs`).
        let live = self.live_args > 0
            && !self.in_condition
            && self.lambda_depth == 0
            && recv_places.is_none()
            && !self.has_closure_param(fi)
            && !self.fn_calls_sub.get(fi).copied().unwrap_or(false);
        // A body that needs actions first (a call with side effects, a
        // `?`, a subroutine) keeps the lowering it has elsewhere: its lets
        // and parameters must be read before those actions run.
        let live_emits = live && self.live_emits(fi);
        let live_body =
            live && !expr_fn && !live_emits && f.ret.is_some() && super::live::expressible(&f.body);
        let body_emits = if live && expr_fn {
            live_emits
        } else {
            expr_fn && self.fn_emits_with(fi, &closure_args)
        };
        let expr_fn = expr_fn || live_body;
        let body_closure = expr_fn && self.lambda_depth > 0 && self.fn_has_closure(fi);
        // Bind parameters in a fresh lexical scope (callee cannot see caller locals).
        // The caller's scopes are kept where a closure passed to this call
        // can find them.
        // A generic function is lowered with its type parameters bound; it
        // does not see the caller's.
        let saved_tenv = std::mem::replace(&mut self.tenv, env.unwrap_or_default());
        let caller_scopes = self.take_scopes();
        self.closure_scopes.push(caller_scopes);
        // The budget is per call that takes a closure and is not inside
        // another such call: its closures' bodies, and what they inline,
        // count together; a plain helper's several calls count apart.
        let takes_closure = self.has_closure_param(fi);
        if takes_closure {
            if self.closure_active == 0 {
                self.closure_expansions = 0;
            }
            self.closure_active += 1;
        }
        let saved_loop = std::mem::replace(&mut self.loop_depth, 0);
        self.outer_loops += saved_loop;
        let saved_closure_body = std::mem::replace(&mut self.closure_body, 0);

        let saved_impl = std::mem::replace(&mut self.cur_impl, inst.or(self.fns[fi].of_struct));
        self.push_scope();
        self.take_defaults(fi, &mut vals, recv_places.is_some(), span);
        for (i, p) in f.params.iter().enumerate() {
            if let Some(t) = p.ty.as_ref()
                && super::closure::is_fn_type(t)
            {
                let ci = match closure_args[i] {
                    Some(ci) => ci,
                    None => {
                        let pn = self.name(p.name.sym).to_string();
                        let n = self.name(f.name.sym).to_string();
                        self.err("E0450", format!("missing argument `{pn}` for `{n}`"), span);
                        self.closure_missing(t)
                    }
                };
                self.bind_at(p.name, Binding::Closure(ci), true);
                continue;
            }
            let declared = match p.receiver {
                Some(_) => self.self_type(),
                None => p.ty.as_ref().map(|t| self.resolve_type(t)),
            };
            if i == 0
                && let Some((pt, places)) = recv_places.take()
            {
                let leaves = places.into_iter().map(Leaf::P).collect();
                let a = self.new_agg(pt, leaves, false);
                self.bind_at(p.name, Binding::Agg(a), true);
                continue;
            }
            let (v, arg_span) = match vals[i].take() {
                Some(v) => v,
                None => match p.default {
                    // Defaults are evaluated without caller locals.
                    // The function is on the stack meanwhile: a default that calls
                    // it (`fn f(x = f())`) is a recursive call, not an endless one.
                    Some(d) => {
                        self.inline_stack.push(fi);
                        let v = self.val(d, declared);
                        self.inline_stack.pop();
                        (v, span)
                    }
                    None => {
                        let pn = self.name(p.name.sym).to_string();
                        let n = self.name(f.name.sym).to_string();
                        self.err("E0450", format!("missing argument `{pn}` for `{n}`"), span);
                        (Val::S(self.b.null(), Type::ERROR), span)
                    }
                },
            };
            let no_locals = self.in_condition || self.lambda_depth > 0;
            // The body runs statements before it reads the parameter: the
            // argument is kept from the call.
            let late = body_emits && !no_locals;
            match v {
                Val::S(e, t) => {
                    let ty = declared.unwrap_or(t);
                    // An expression function reads its parameters where
                    // they are used; a random argument read twice would be
                    // two draws. Outside conditions and closures it is
                    // drawn once into a local.
                    let twice = expr_fn
                        && crate::opt::nondeterministic(&self.b, e)
                        && super::order::reads_in_block(self.ast, &f.body, p.name.sym) > 1;
                    if twice && no_locals {
                        let pn = self.name(p.name.sym).to_string();
                        let n = self.name(f.name.sym).to_string();
                        self.err(
                            "E0460",
                            format!("`{n}` reads `{pn}` more than once, so a random argument would be drawn each time"),
                            span,
                        )
                        .with_help("draw the value once into a variable, outside the condition or closure");
                    }
                    if body_closure && self.reads_closure_element(e) {
                        let pn = self.name(p.name.sym).to_string();
                        let n = self.name(f.name.sym).to_string();
                        self.err(
                            "E0406",
                            format!("the argument for `{pn}` would read the element of the closure inside `{n}`, not this closure's"),
                            arg_span,
                        )
                        .with_help("loop over the array with `for` and call the function there");
                    }
                    // In a live argument, a value that is not a plain read
                    // and is read more than once is computed once (W0114):
                    // substituting it would multiply its cost (`live.rs`).
                    let costly = live_body
                        && !no_locals
                        && self.must_copy(e, self.uses(&f.body.stmts, p.name.sym).whole, true);
                    let by_value = if twice || late || costly {
                        no_locals
                    } else {
                        expr_fn
                    };
                    if by_value || crate::opt::is_constant(&self.b, e) {
                        self.bind_value(p.name, e, ty, true);
                    } else {
                        let l = self.new_local(p.name.sym, ty);
                        self.write_local(l, e);
                        self.bind_at(p.name, Binding::Local(l), true);
                    }
                }
                Val::A(t, leaves) => {
                    let ty = declared.unwrap_or(t);
                    let readonly = p.receiver == Some(Receiver::Ref);
                    if body_closure && leaves.iter().any(|l| self.leaf_reads_closure(l)) {
                        let pn = self.name(p.name.sym).to_string();
                        let n = self.name(f.name.sym).to_string();
                        self.err(
                            "E0406",
                            format!("the argument for `{pn}` would read the element of the closure inside `{n}`, not this closure's"),
                            arg_span,
                        )
                        .with_help("loop over the array with `for` and call the function there");
                    }
                    let in_place = expr_fn && !late;
                    // Bound in place, a random field read more than once is
                    // drawn once (as a random scalar argument is), and in a
                    // live argument so is a field that is not a plain read.
                    let leaves = if in_place && !no_locals {
                        self.live_copies(p.name.sym, &f.body.stmts, ty, leaves, live_body)
                    } else {
                        leaves
                    };
                    let leaves = self.bind_struct_param(
                        p.name.sym,
                        &f.body,
                        leaves,
                        readonly,
                        in_place,
                        !no_locals && !in_place,
                    );
                    let a = self.new_agg(ty, leaves, readonly);
                    self.bind_at(p.name, Binding::Agg(a), true);
                }
            }
        }
        self.inline_stack.push(fi);
        let saved_item = self.cur_item.replace(self.fns[fi].item);
        let saved_live = std::mem::replace(&mut self.live_base, self.live_args);
        // The body's statements are inlined into the current statement.
        let saved_frame = std::mem::replace(&mut self.frame, self.cur_src);
        let ret_ty = f.ret.as_ref().map(|t| self.resolve_type(t));
        let mut result = Val::S(self.b.null(), Type::VOID);
        let stmts = &f.body.stmts;
        let early = !live_body
            && stmts.iter().enumerate().any(|(i, s)| {
                let tail = i + 1 == stmts.len()
                    && matches!(s.kind, overrust_syntax::ast::StmtKind::Return(_));
                (!tail && returns(s)) || self.has_try(&s.kind)
            });
        let saved_exit = self.fn_exit.take();
        let saved_exit_agg = self.fn_exit_agg.take();
        if live_body {
            result = self.live_body(stmts, ret_ty);
        } else if early {
            result = self.early_body(stmts, ret_ty);
        } else {
            for (i, s) in stmts.iter().enumerate() {
                let last = i + 1 == stmts.len();
                // A tail value is lowered here, not by `stmt`: it comes
                // from this statement too.
                let at = self.origin_at(s.span);
                let outer = std::mem::replace(&mut self.cur_src, at);
                match &s.kind {
                    overrust_syntax::ast::StmtKind::Expr(e) if last && ret_ty.is_some() => {
                        result = self.val(*e, ret_ty);
                    }
                    overrust_syntax::ast::StmtKind::Return(Some(e)) if last => {
                        result = self.val(*e, ret_ty);
                    }
                    // `if c { a } else { b }` as the final value.
                    overrust_syntax::ast::StmtKind::If { .. }
                        if last && ret_ty.is_some() && is_value_if(s) =>
                    {
                        result = self.value_if_val(s, ret_ty);
                    }
                    // `match x { .. }` as the final value.
                    overrust_syntax::ast::StmtKind::Match { .. }
                        if last && ret_ty.is_some_and(|t| !t.is_struct()) && is_value_match(s) =>
                    {
                        let (e, t) = self.match_tail(s, ret_ty);
                        result = Val::S(e, t);
                    }
                    overrust_syntax::ast::StmtKind::Return(None) => {}
                    _ => self.stmt(s),
                }
                self.cur_src = outer;
            }
        }
        self.fn_exit = saved_exit;
        self.fn_exit_agg = saved_exit_agg;
        if let Some(rt) = ret_ty {
            let sp = stmts.last().map(|s| s.span).unwrap_or(span);
            if result.ty() == Type::VOID {
                let n = self.name(f.name.sym).to_string();
                let d = self.err(
                    "E0462",
                    format!("`{n}` must end with a value of type `{}`", self.ty_str(rt)),
                    sp,
                );
                if rt.is_struct() && stmts.last().is_some_and(is_value_match) {
                    d.help.push(STRUCT_TAIL_MATCH.into());
                }
            } else if result.ty() != Type::ERROR {
                // An error value stays one: retyped, it would be reported
                // again where it is used (E0313).
                self.check_val(rt, &result, sp);
                result = match result {
                    Val::S(e, _) => Val::S(e, rt),
                    Val::A(_, l) => Val::A(rt, l),
                };
            }
        }
        self.inline_stack.pop();
        self.cur_item = saved_item;
        self.live_base = saved_live;
        self.frame = saved_frame;
        // Close the callee scope (ends parameter live ranges).
        self.pop_scope();
        let caller_scopes = self
            .closure_scopes
            .pop()
            .expect("pushed with the callee's scope");
        self.put_scopes(caller_scopes);
        self.loop_depth = saved_loop;
        self.outer_loops -= saved_loop;
        self.pass_control(fi);
        self.closure_body = saved_closure_body;
        if takes_closure {
            self.closure_active -= 1;
        }
        self.cur_impl = saved_impl;
        self.tenv = saved_tenv;
        Some(result)
    }

    /// The leaves an inlined struct parameter is bound to. A leaf the body
    /// may write, or a computed one, is copied to a local (a call takes
    /// its arguments by value); a constant, or a caller's local the body
    /// cannot write, is used where it is. `&self` reads the receiver in
    /// place, but for the computed fields of one made at the call.
    ///
    /// `in_place` reads every leaf where it is (an expression function
    /// whose body runs nothing first). Otherwise, when `pin` is set, a
    /// read-only leaf at a computed index or player keeps that index or
    /// player from the call.
    fn bind_struct_param(
        &mut self,
        name: Sym,
        body: &overrust_syntax::ast::Block,
        leaves: Vec<Leaf>,
        readonly: bool,
        in_place: bool,
        pin: bool,
    ) -> Vec<Leaf> {
        if in_place {
            return leaves;
        }
        if readonly {
            if !pin {
                return leaves;
            }
            return leaves
                .into_iter()
                .map(|l| match l {
                    Leaf::P(p) => Leaf::P(self.pin_place(name, p)),
                    // A receiver made at the call (`Num { v: n * 2 }.f()`)
                    // has the value of the call, whatever the body does
                    // to `n` before it reads the field. A caller's local is
                    // not the body's to change, nor a closure's (E0533).
                    Leaf::V(e, _) if self.keeps_value(e) => l,
                    Leaf::V(e, t) => {
                        let id = self.new_local(name, t);
                        self.write_local(id, e);
                        Leaf::P(super::stmt::Place {
                            base: super::stmt::PlaceBase::Local(id),
                            index: None,
                            ty: t,
                        })
                    }
                })
                .collect();
        }
        let written = self.assigns_in(body, name);
        let mut out = Vec::with_capacity(leaves.len());
        for l in leaves {
            let keep = match l {
                Leaf::V(e, _) => crate::opt::is_constant(&self.b, e) && !written,
                Leaf::P(p) => {
                    !written
                        && p.index.is_none()
                        && matches!(p.base, super::stmt::PlaceBase::Local(_))
                }
            };
            if keep {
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

    /// `p` with its index and player copied to locals unless they keep
    /// their value.
    fn pin_place(&mut self, name: Sym, p: super::stmt::Place) -> super::stmt::Place {
        let mut p = p;
        if let Some(i) = p.index
            && !self.keeps_value(i)
        {
            let id = self.new_local(name, Type::NUMBER);
            self.write_local(id, i);
            p.index = Some(self.read_local(id));
        }
        if let super::stmt::PlaceBase::Player(pl, v) = p.base
            && !self.keeps_value(pl)
        {
            let id = self.new_local(name, Type::PLAYER);
            self.write_local(id, pl);
            let kept = self.read_local(id);
            self.same_target(pl, kept);
            p.base = super::stmt::PlaceBase::Player(kept, v);
        }
        p
    }

    /// Whether a leaf reads the element or index of the closure being
    /// lowered.
    pub(crate) fn leaf_reads_closure(&self, l: &Leaf) -> bool {
        match l {
            Leaf::V(e, _) => self.reads_closure_element(*e),
            Leaf::P(p) => {
                p.index.is_some_and(|i| self.reads_closure_element(i))
                    || matches!(p.base, super::stmt::PlaceBase::Player(pl, _)
                        if self.reads_closure_element(pl))
            }
        }
    }

    /// The body of an inlined function that returns early, wrapped in a
    /// `While(True)` that runs once: `return` is a `Break` (after storing
    /// the result in a local). Returns the result as the tail would.
    fn early_body(&mut self, stmts: &[overrust_syntax::ast::Stmt], ret_ty: Option<Type>) -> Val {
        use overrust_syntax::ast::StmtKind;
        let agg_ret = ret_ty.filter(|t| t.is_struct());
        let ret = ret_ty.filter(|t| !t.is_struct()).map(|rt| {
            let n = self.int.intern("_ret");
            (self.new_local(n, rt), rt)
        });
        let agg_slots = agg_ret.map(|rt| {
            let n = self.int.intern("_ret");
            let tys = self.leaf_types(rt);
            let ids: Vec<u32> = tys.into_iter().map(|t| self.new_local(n, t)).collect();
            (rt, ids)
        });
        self.fn_exit = Some(ret);
        self.fn_exit_agg = agg_slots.clone();
        self.blocks.push(Vec::new());
        let mut ends_with_value = false;
        for (i, s) in stmts.iter().enumerate() {
            let last = i + 1 == stmts.len();
            let at = self.origin_at(s.span);
            let outer = std::mem::replace(&mut self.cur_src, at);
            let tail = match &s.kind {
                StmtKind::Expr(e) if last && ret_ty.is_some() => Some(self.val(*e, ret_ty)),
                StmtKind::If { .. } if last && ret_ty.is_some() && is_value_if(s) => {
                    Some(self.value_if_val(s, ret_ty))
                }
                StmtKind::Match { .. }
                    if last && ret_ty.is_some_and(|t| !t.is_struct()) && is_value_match(s) =>
                {
                    let (e, t) = self.match_tail(s, ret_ty);
                    Some(Val::S(e, t))
                }
                _ => None,
            };
            match tail {
                Some(v) => {
                    if let Some(rt) = ret_ty {
                        self.check_val(rt, &v, s.span);
                    }
                    self.store_exit(v, s.span);
                    ends_with_value = true;
                }
                None => {
                    if last && matches!(s.kind, StmtKind::Return(Some(_))) {
                        ends_with_value = true;
                    }
                    self.stmt(s);
                }
            }
            self.cur_src = outer;
        }
        let ends_in_break = matches!(
            self.blocks.last().and_then(|b| b.last()),
            Some(Stmt::Action { id, .. }) if *id == self.sp.r#break
        );
        if !ends_in_break {
            self.emit(action(self.sp.r#break, &[]));
        }
        let body = self.blocks.pop().unwrap_or_default();
        let cond = self.b.bool(true);
        self.emit(Stmt::While {
            cond,
            body,
            src: Src::NONE,
        });
        if !ends_with_value {
            return Val::S(self.b.null(), Type::VOID);
        }
        if let Some((l, rt)) = ret {
            return Val::S(self.read_local(l), rt);
        }
        if let Some((rt, ids)) = agg_slots {
            let tys = self.leaf_types(rt);
            let leaves = ids
                .into_iter()
                .zip(tys)
                .map(|(id, t)| {
                    Leaf::P(super::stmt::Place {
                        base: super::stmt::PlaceBase::Local(id),
                        index: None,
                        ty: t,
                    })
                })
                .collect();
            return Val::A(rt, leaves);
        }
        Val::S(self.b.null(), Type::VOID)
    }

    /// Stores the result of an early-returning inlined function.
    pub(crate) fn store_exit(&mut self, v: Val, span: Span) {
        if let Some((_, ids)) = self.fn_exit_agg.clone() {
            let leaves = self.leaves(v);
            if leaves.len() != ids.len() {
                return;
            }
            let places: Vec<super::stmt::Place> = ids
                .iter()
                .zip(&leaves)
                .map(|(&id, l)| super::stmt::Place {
                    base: super::stmt::PlaceBase::Local(id),
                    index: None,
                    ty: self.leaf_ty(l),
                })
                .collect();
            self.store_leaves(&places, &leaves, span);
            return;
        }
        if let Some(Some((l, _))) = self.fn_exit {
            let (e, _) = self.scalar(v, span);
            self.write_local(l, e);
        }
    }

    /// `if c { a } else if d { b } else { e }` as a value, a struct one too.
    pub(crate) fn value_if_val(
        &mut self,
        s: &overrust_syntax::ast::Stmt,
        expected: Option<Type>,
    ) -> Val {
        if !expected.is_some_and(|t| t.is_struct()) {
            let (e, t) = self.if_value(s, expected);
            return Val::S(e, t);
        }
        use overrust_syntax::ast::{Else, StmtKind};
        let StmtKind::If {
            cond, then, els, ..
        } = &s.kind
        else {
            unreachable!("value ifs")
        };
        let single = |b: &overrust_syntax::ast::Block| match &b.stmts[0].kind {
            StmtKind::Expr(e) => *e,
            _ => unreachable!("value ifs"),
        };
        let (c, ct) = self.expr(*cond, Some(Type::BOOL));
        self.expect_bool(ct, self.span_of(*cond));
        let c = if crate::opt::nondeterministic(&self.b, c) {
            self.force_snapshot(c, Type::BOOL)
        } else {
            c
        };
        // Each branch's statements run only when it is taken.
        let m = self.mark();
        let a = self.val(single(then), expected);
        let then_stmts = self.take_since(&m);
        let b = match els {
            Some(Else::Block(b)) => self.val(single(b), expected),
            Some(Else::If(inner)) => self.value_if_val(inner, expected),
            None => unreachable!("value ifs have an else"),
        };
        let else_stmts = self.take_since(&m);
        let (Val::A(t, al), Val::A(ft, bl)) = (a, b) else {
            return Val::S(self.b.null(), Type::ERROR);
        };
        if !t.accepts(ft) || al.len() != bl.len() {
            // The branches are different structs: an error, not a zip of
            // leaves that do not match.
            self.check_assign(t, ft, s.span);
            return Val::S(self.b.null(), Type::ERROR);
        }
        Val::A(
            t,
            self.branch_leaves(m, c, (then_stmts, al), (else_stmts, bl)),
        )
    }
}

/// True if `s` contains a `return` (not counting closures: they hold none).
fn returns(s: &overrust_syntax::ast::Stmt) -> bool {
    use overrust_syntax::ast::{Else, StmtKind};
    let block = |b: &overrust_syntax::ast::Block| b.stmts.iter().any(returns);
    match &s.kind {
        StmtKind::Return(_) => true,
        StmtKind::If { then, els, .. } => {
            block(then)
                || match els {
                    Some(Else::Block(b)) => block(b),
                    Some(Else::If(inner)) => returns(inner),
                    None => false,
                }
        }
        StmtKind::While { body, .. } | StmtKind::For { body, .. } | StmtKind::Loop { body } => {
            block(body)
        }
        StmtKind::Match { arms, .. } => arms.iter().any(|a| block(&a.body)),
        StmtKind::Block(b) | StmtKind::LetElse { els: b, .. } => block(b),
        _ => false,
    }
}

impl<'a> Lowerer<'a> {
    /// `arr.push(x)`, `arr.remove(x)`, `arr.remove_at(i)` on a variable.
    fn array_mutation(&mut self, recv: AstExpr, m: &str, args: &[Arg], span: Span) {
        let m_name = m;
        let op = match m {
            "push" => "AppendToArray",
            "remove" => "RemoveFromArrayByValue",
            _ => "RemoveFromArrayByIndex",
        };
        if args.len() != 1 {
            self.err(
                "E0463",
                format!("`.{m}()` takes exactly one argument"),
                span,
            );
            return;
        }
        let opid = self.sp.operation;
        let Some(vi) = self.cat.enum_(opid).variant(op) else {
            return;
        };
        // The receiver is evaluated first, then the argument; the change
        // applies to the array as it is after the argument ran.
        if let Some((inner, index)) = self.nested_index(recv) {
            let Some(mut n) = self.nested_target(inner, index, &mut []) else {
                return;
            };
            let mut m = self.mark();
            let (v, vt) = self.expr(args[0].value, None);
            self.settle_nested(&mut m, &mut n);
            let target_ty = n.last_ty();
            if !self.array_receiver(m_name, target_ty, self.span_of(recv)) {
                return;
            }
            self.check_element(op, target_ty, vt, self.span_of(args[0].value));
            let (place, rows) = self.nested_open(&n);
            let lit = self.b.literal(opid, vi);
            let v = self.one_element(op, target_ty, v);
            self.modify_place(&place, lit, v);
            self.nested_close(rows);
            return;
        }
        let Some(mut place) = self.place(recv) else {
            return;
        };
        let mut m = self.mark();
        let (v, vt) = self.expr(args[0].value, None);
        self.settle_place(&mut m, &mut place);
        if !self.array_receiver(m_name, place.ty, self.span_of(recv)) {
            return;
        }
        self.check_element(op, place.ty, vt, self.span_of(args[0].value));
        let lit = self.b.literal(opid, vi);
        let v = self.one_element(op, place.ty, v);
        self.modify_place(&place, lit, v);
    }

    /// The receiver of `push`, `remove` and `remove_at` must be an array:
    /// the same check a catalog method makes of its first argument.
    fn array_receiver(&mut self, m: &str, ty: Type, span: Span) -> bool {
        if ty.depth >= 1 || ty.is_any() || ty.is_error() {
            return true;
        }
        let ts = self.ty_str(ty);
        self.err("E0444", format!("no method `{m}` on type `{ts}`"), span)
            .with_note("it changes an array, and this is not one");
        false
    }

    /// `Append To Array` and `Remove From Array By Value` take an array
    /// argument as its elements: an array pushed onto an array of arrays
    /// is wrapped, so it is one element, as `Vec::push` adds one.
    /// `push` and `remove` take one element of the array's type, as
    /// `Vec::push` does: `nums.push("ten")` on an `Array<Number>` is E0313.
    fn check_element(&mut self, op: &str, arr_ty: Type, vt: Type, span: Span) {
        if op != "RemoveFromArrayByIndex" && arr_ty.depth >= 1 {
            self.check_assign(arr_ty.elem(), vt, span);
        }
    }

    /// `a.with(row)` / `a.without(row)` on an array of arrays: the row is
    /// one element (as `one_element` makes it for `push` and `remove`).
    fn one_element_arg(&mut self, e: ExprId, arr_ty: Type) -> ExprId {
        if arr_ty.depth < 2 {
            return e;
        }
        let Expr::Value(f, args) = self.b.get(e).clone() else {
            return e;
        };
        let [a, v] = args[..] else {
            return e;
        };
        let wrapped = self.b.value(self.sp.array, &[v]);
        self.b.value(f, &[a, wrapped])
    }

    pub(crate) fn one_element(&mut self, op: &str, arr_ty: Type, v: ExprId) -> ExprId {
        if op != "RemoveFromArrayByIndex" && arr_ty.depth >= 2 {
            self.b.value(self.sp.array, &[v])
        } else {
            v
        }
    }
}

impl Lowerer<'_> {
    /// [`Self::settle`] for every argument lowered so far.
    fn settle_slots(
        &mut self,
        m: &mut super::order::Mark,
        slots: &mut [Option<(ExprId, Type)>],
        extra: &mut [(ExprId, Type)],
    ) {
        for v in slots.iter_mut().flatten() {
            v.0 = self.settle(m, v.0, v.1);
        }
        self.settle_all(m, extra);
    }
}

impl Lowerer<'_> {
    /// Whether `e` is the `None` of a reevaluation argument.
    fn never_reevaluates(&self, e: ExprId) -> bool {
        matches!(self.b.get(e), Expr::Literal(en, v) if {
            let en = self.cat.enum_(*en);
            en.name.contains("Reevaluation") && en.variants[usize::from(*v)].wname == "None"
        })
    }
}

/// The type of a vector plus or minus a value of type `other`. With a
/// number (or a Bool) the game gives a number, the vector counted as 0
/// (num-a.ow Q1, 2026-12-13); with an `Any` it may be either.
pub(super) fn vector_sum_type(other: Type) -> Type {
    if other.is_any() {
        Type::ANY
    } else if other.is_numeric() || other == Type::BOOL {
        Type::NUMBER
    } else {
        Type::VECTOR
    }
}

/// True for actions whose arguments the game may re-evaluate after the
/// action ran (HUDs, in-world text, effects, beams, chase/start actions),
/// and `wait_until`, whose condition it evaluates until it holds.
fn reevaluates(f: &overrust_catalog::Func) -> bool {
    super::live::keeps_live(f)
}

/// Whether `e` is a variable, or a field or element of one: something
/// `&mut self` can write.
fn target_root(ast: &overrust_syntax::ast::Ast, e: AstExpr) -> bool {
    use overrust_syntax::ast::ExprKind;
    match &ast.expr(e).kind {
        ExprKind::Name(_) => true,
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } | ExprKind::Paren(base) => {
            target_root(ast, *base)
        }
        _ => false,
    }
}

/// True if `s` is an `if` whose every branch is a single expression and
/// which has a final `else`, so it can be used as a value.
pub(crate) fn is_value_if(s: &overrust_syntax::ast::Stmt) -> bool {
    use overrust_syntax::ast::{Else, StmtKind};
    let single = |b: &overrust_syntax::ast::Block| matches!(b.stmts.as_slice(), [x] if matches!(x.kind, StmtKind::Expr(_)));
    match &s.kind {
        StmtKind::If {
            then,
            els,
            bind: None,
            pat: None,
            ..
        } => {
            single(then)
                && match els {
                    Some(Else::Block(b)) => single(b),
                    Some(Else::If(inner)) => is_value_if(inner),
                    None => false,
                }
        }
        _ => false,
    }
}

/// True if `s` is a `match` whose every arm is a single expression, so it
/// can end a function as its value (like [`is_value_if`]); whether it
/// covers every case is checked when it is lowered (E0489).
pub(crate) fn is_value_match(s: &overrust_syntax::ast::Stmt) -> bool {
    use overrust_syntax::ast::StmtKind;
    match &s.kind {
        StmtKind::Match { arms, .. } => !arms.is_empty()
            && arms.iter().all(
                |a| matches!(a.body.stmts.as_slice(), [x] if matches!(x.kind, StmtKind::Expr(_))),
            ),
        _ => false,
    }
}

/// Help for a function returning a struct that ends with a `match`.
pub(crate) const STRUCT_TAIL_MATCH: &str = "a function returning a struct cannot end with a `match` yet: end it with `if .. else if .. else` instead";

/// An `if` or a `match` that can end a function as its value.
pub(crate) fn is_value_tail(s: &overrust_syntax::ast::Stmt) -> bool {
    is_value_if(s) || is_value_match(s)
}

impl Lowerer<'_> {
    /// Lowers a `match` accepted by [`is_value_match`] as a `match`
    /// expression.
    pub(crate) fn match_tail(
        &mut self,
        s: &overrust_syntax::ast::Stmt,
        expected: Option<Type>,
    ) -> (ExprId, Type) {
        use overrust_syntax::ast::{MatchExprArm, StmtKind};
        let StmtKind::Match { scrutinee, arms } = &s.kind else {
            unreachable!("checked by is_value_match")
        };
        let arms: Vec<MatchExprArm> = arms
            .iter()
            .map(|a| MatchExprArm {
                patterns: a.patterns.clone(),
                wildcard: a.wildcard,
                value: match a.body.stmts[0].kind {
                    StmtKind::Expr(e) => e,
                    _ => unreachable!("checked by is_value_match"),
                },
                span: a.span,
            })
            .collect();
        self.match_value(*scrutinee, &arms, expected, s.span)
    }

    /// Lowers an `if` accepted by [`is_value_if`] to `If-Then-Else`, or, when
    /// a branch has statements, to an `If` that computes it into a local.
    fn if_value(
        &mut self,
        s: &overrust_syntax::ast::Stmt,
        expected: Option<Type>,
    ) -> (ExprId, Type) {
        use overrust_syntax::ast::{Else, StmtKind};
        let branch = |b: &overrust_syntax::ast::Block| match b.stmts[0].kind {
            StmtKind::Expr(e) => e,
            _ => unreachable!("checked by is_value_if"),
        };
        let StmtKind::If {
            cond, then, els, ..
        } = &s.kind
        else {
            unreachable!("checked by is_value_if")
        };
        let (c, ct) = self.expr(*cond, Some(Type::BOOL));
        self.expect_bool(ct, self.span_of(*cond));
        // Each branch's statements run only when it is taken.
        let m = self.mark();
        let (t, tt) = self.expr(branch(then), expected);
        let then_stmts = self.take_since(&m);
        let (f, ft, fspan) = match els {
            Some(Else::Block(b)) => {
                let e = branch(b);
                let (f, ft) = self.expr(e, expected.or(Some(tt)));
                (f, ft, self.span_of(e))
            }
            Some(Else::If(inner)) => {
                let (f, ft) = self.if_value(inner, expected.or(Some(tt)));
                (f, ft, inner.span)
            }
            None => unreachable!("checked by is_value_if"),
        };
        let else_stmts = self.take_since(&m);
        let ty = self.unify(tt, ft, fspan);
        let v = self.branch_value(m, vec![(c, then_stmts, t)], (else_stmts, f), ty);
        (v, ty)
    }
}

impl Lowerer<'_> {
    /// A value of a player event used where the event does not give it:
    /// E0504 in a global rule (the game refuses the paste), W0508 in a
    /// player rule of another event (it reads as null, 0 or false).
    fn check_event_value(&mut self, f: &'static Func, span: Span) {
        use overrust_workshop::check::{EVENT_VALUES, events_of};
        let Some(ev) = self.rule_event else { return };
        if !EVENT_VALUES.contains(&f.ident) {
            return;
        }
        let event = self.cat.event(ev);
        if event.ident == "ongoing_global" {
            let why = if f.ident == "event_player" {
                "a global rule has no event player".to_string()
            } else {
                "it has a value only in some player events".to_string()
            };
            self.err(
                "E0504",
                format!("`{}` is not allowed in a global rule: {why}", f.ident),
                span,
            )
            .with_note(
                "the game refuses to paste a mode that uses it in an `Ongoing - Global` rule",
            )
            .with_help("use a player rule (`on each_player(...)`), or pass the player in");
            return;
        }
        let Some(defined) = events_of(f.ident) else {
            return;
        };
        if defined.contains(&event.ident) {
            return;
        }
        let reads = match f.ret.base {
            overrust_catalog::BaseTy::Number => "0",
            overrust_catalog::BaseTy::Bool => "false",
            _ => "null",
        };
        let names: Vec<_> = defined.iter().map(|e| on_name(e)).collect();
        self.warn(
            "W0508",
            format!(
                "`{}` has no value in an `on {}` rule: it reads as {reads}",
                f.ident,
                on_name(event.ident)
            ),
            span,
        )
        .with_note(format!(
            "it has a value in {}",
            names
                .iter()
                .map(|n| format!("`on {n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
}

/// An event as written after `on`: `player_joined_match` is `joined`.
fn on_name(ident: &str) -> &str {
    match ident {
        "player_earned_elimination" => return "elimination",
        "player_dealt_final_blow" => return "final_blow",
        _ => {}
    }
    let s = ident.strip_prefix("ongoing_").unwrap_or(ident);
    let s = s.strip_prefix("player_").unwrap_or(s);
    s.strip_suffix("_match").unwrap_or(s)
}
