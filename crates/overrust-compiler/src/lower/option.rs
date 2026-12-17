//! `Option<T>`: a `T`, or nothing.
//!
//! `Some(x)` is the value of `x` and `None` is Null, so an option costs
//! nothing at run time. That is sound only for a `T` none of whose values
//! the game takes for Null: `Null == 0` and `Null == False` are both true
//! (checked in game, Q4), so numbers, booleans and enums are refused.
//! Other types wait on the in-game Null readings (`verify/nulls.ow`); a
//! player that is in the game is never Null, so `Option<Player>` is
//! admitted.

use super::*;
use crate::types::Opt;
use overrust_syntax::ast::{Arg, Block, Else, ExprId as AstExpr, StmtKind};

/// Help for passing an option where what it holds is expected.
pub(crate) fn unwrap_help(expected: Type, actual: Type) -> Option<&'static str> {
    let o = actual.option()?;
    (o != Opt::Any && expected.accepts(o.inner())).then_some(
        "an `Option` may hold nothing: take its value with `if let Some(x) = ...`, \
         `let Some(x) = ... else { return; };` or `.unwrap_or(default)`",
    )
}

/// Whether every way through `b` leaves it: a `return`, `break` or
/// `continue` that runs, or an `if` whose every branch does.
fn diverges(b: &Block) -> bool {
    b.stmts.iter().any(|s| {
        !s.disabled
            && match &s.kind {
                StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue => true,
                StmtKind::Block(b) => diverges(b),
                StmtKind::If {
                    then,
                    els: Some(els),
                    ..
                } => {
                    diverges(then)
                        && match els {
                            Else::Block(b) => diverges(b),
                            Else::If(s) => diverges(&Block {
                                stmts: vec![(**s).clone()],
                                span: s.span,
                            }),
                        }
                }
                _ => false,
            }
    })
}

impl Lowerer<'_> {
    /// E0419: player variable `name` read on a value of type `t` that is
    /// not a player (an option among them).
    pub(crate) fn expect_player_base(&mut self, t: Type, name: &str, span: Span) {
        if Type::PLAYER.accepts(t) {
            return;
        }
        let s = self.ty_str(t);
        let d = self.err(
            "E0419",
            format!("player variable `{name}` accessed on a value of type `{s}`"),
            span,
        );
        if let Some(h) = unwrap_help(Type::PLAYER, t) {
            d.help.push(h.into());
        }
    }

    /// `Option<inner>` written in the source.
    pub(crate) fn resolve_option(&mut self, inner: &overrust_syntax::ast::Type) -> Type {
        let t = self.resolve_type(inner);
        if t.is_error() {
            return Type::ERROR;
        }
        if let Some(o) = Opt::of(t) {
            return Type::of(Base::Option(o));
        }
        self.option_refused(t, inner.span);
        Type::ERROR
    }

    /// E0490: `Option<t>` cannot be represented.
    fn option_refused(&mut self, t: Type, span: Span) {
        let s = self.ty_str(t);
        let (msg, note, help) = match (t.base, t.depth) {
            (_, 1..) => (
                format!("`Option<{s}>` is not supported"),
                "an array is not one value that can be Null",
                "use an empty array for none",
            ),
            (Base::Struct(_), _) => (
                format!("`Option<{s}>` is not supported"),
                "a struct is not one value that can be Null",
                "keep a `Bool` field that says whether it is set",
            ),
            (Base::Number | Base::Bool | Base::Enum(_) | Base::Literal(_) | Base::Any, _) => (
                format!("`Option<{s}>` cannot tell `Some` of 0 or `false` from `None`"),
                "in the game Null is equal to 0 and to False, so `None` would be a value",
                "keep a separate `Bool` that says whether there is one, or a value \
                 the program never uses (such as -1)",
            ),
            (Base::Option(_), _) => (
                format!("`Option<{s}>` cannot tell `Some(None)` from `None`"),
                "both are Null in the game",
                "use one `Option`",
            ),
            _ => (
                format!("`Option<{s}>` is not supported yet"),
                "it waits on the in-game check of which of its values read as Null \
                 (`verify/nulls.ow`)",
                "use `Option<Player>`, or keep a separate `Bool` that says whether \
                 there is one",
            ),
        };
        self.err("E0490", msg, span).with_note(note).with_help(help);
    }

    /// `[Option<T>]` written in the source: refused until the in-game Null
    /// readings say how the game treats Null elements.
    pub(crate) fn resolve_array(&mut self, inner: &overrust_syntax::ast::Type) -> Type {
        let t = self.resolve_type(inner);
        if t.option().is_some() {
            let s = self.ty_str(t);
            self.err("E0490", format!("`[{s}]` is not supported yet"), inner.span)
                .with_note(
                    "how the game keeps Null in an array (appending, searching, filtering)                      waits on the in-game check (`verify/nulls.ow`)",
                )
                .with_help("keep the players in a `[Player]` and leave out the ones there are none of");
            return Type::ERROR;
        }
        t.array()
    }

    /// `None`: Null, an option of whatever is expected.
    pub(crate) fn none_value(&mut self, expected: Option<Type>) -> (ExprId, Type) {
        let t = expected
            .filter(|t| t.option().is_some())
            .unwrap_or(Type::of(Base::Option(Opt::Any)));
        (self.b.null(), t)
    }

    /// `Some(x)`: the value of `x`.
    pub(crate) fn some_value(
        &mut self,
        args: &[Arg],
        span: Span,
        expected: Option<Type>,
    ) -> (ExprId, Type) {
        let [arg] = args else {
            self.err("E0442", "`Some` takes one argument", span)
                .with_help("e.g. `Some(event_player())`");
            for a in args {
                self.expr(a.value, None);
            }
            return (self.b.null(), Type::ERROR);
        };
        let want = expected.and_then(Type::option).map(Opt::inner);
        let (v, t) = self.expr(arg.value, want);
        if t.is_error() {
            return (v, Type::ERROR);
        }
        // An untyped value (a catalog `Any`) takes the expected option.
        if t.is_any()
            && let Some(e) = expected.filter(|e| e.option().is_some())
        {
            return (v, e);
        }
        match Opt::of(t) {
            Some(o) => (v, Type::of(Base::Option(o))),
            None => {
                self.option_refused(t, self.span_of(arg.value));
                (v, Type::ERROR)
            }
        }
    }

    /// Lowers `e`, which must be an option: its value and what it holds.
    fn option_of(&mut self, e: AstExpr, what: &str) -> Option<(ExprId, Opt)> {
        let (v, t) = self.expr(e, None);
        if t.is_error() {
            return None;
        }
        if t.option() == Some(Opt::Any) {
            self.err(
                "E0493",
                format!("{what} of an option whose type is not known"),
                self.span_of(e),
            )
            .with_help("declare what it holds, e.g. `let x: Option<Player> = None;`");
            return None;
        }
        if let Some(o) = t.option() {
            return Some((v, o));
        }
        let s = self.ty_str(t);
        self.err(
            "E0491",
            format!("{what} needs an `Option`, found `{s}`"),
            self.span_of(e),
        )
        .with_help("declare it as `Option<T>`, and write `Some(x)` or `None` for its values");
        None
    }

    /// `is_some`, `is_none` and `unwrap_or` of an option.
    pub(crate) fn option_method(
        &mut self,
        recv: AstExpr,
        m: &str,
        args: &[Arg],
        span: Span,
    ) -> (ExprId, Type) {
        let what = format!("`{m}`");
        let Some((v, o)) = self.option_of(recv, &what) else {
            for a in args {
                self.expr(a.value, None);
            }
            return (self.b.null(), Type::ERROR);
        };
        let null = self.b.null();
        match (m, args) {
            ("is_some", []) => (self.b.compare(v, "Ne", null), Type::BOOL),
            ("is_none", []) => (self.b.compare(v, "Eq", null), Type::BOOL),
            ("unwrap_or", [d]) => {
                let inner = o.inner();
                let ot = Type::of(Base::Option(o));
                // Read before the default is evaluated, which may change it.
                let h = self.hazard(&[d.value]);
                let v = self.copy_before(v, ot, h);
                // Read twice, tested then taken: a copy, where one can be
                // stored. In a condition or a closure none can, and a
                // value that changes each time it is read would differ.
                let v = if crate::opt::is_stable_read(&self.b, v) {
                    v
                } else {
                    self.snapshot(v, Type::of(Base::Option(o)))
                };
                if !crate::opt::is_stable_read(&self.b, v)
                    && crate::opt::nondeterministic(&self.b, v)
                {
                    self.err(
                        "E0491",
                        "`unwrap_or` of a value that changes each time it is read, where it cannot be stored first",
                        self.span_of(recv),
                    )
                    .with_help("store it in a `let` before the condition or closure");
                }
                let mut m = self.mark();
                let (dv, dt) = self.expr(d.value, Some(inner));
                let v = self.settle(&mut m, v, ot);
                self.check_assign(inner, dt, self.span_of(d.value));
                let some = self.b.compare(v, "Ne", null);
                let ite = self.sp.if_then_else;
                (self.b.value(ite, &[some, v, dv]), inner)
            }
            _ => {
                let n = if m == "unwrap_or" { 1 } else { 0 };
                self.err(
                    "E0442",
                    format!("`{m}` takes {n} argument{}", if n == 1 { "" } else { "s" }),
                    span,
                );
                (self.b.null(), Type::ERROR)
            }
        }
    }

    /// Where `name` reads the value an option holds, for the code after
    /// the test that it holds one, and the value to test: a copy, taken
    /// before the test (a `T`, where the option's own variable is not).
    ///
    /// With `direct`, no copy is made: the name reads the source `v`
    /// itself (see [`Self::direct_source`]).
    fn held(&mut self, name: Ident, v: ExprId, o: Opt, direct: bool) -> (Binding, ExprId) {
        if direct {
            return (Binding::Value(v, o.inner()), v);
        }
        let l = self.new_local(name.sym, o.inner());
        self.write_local(l, v);
        (Binding::Local(l), self.read_local(l))
    }

    /// The variable an option test reads, when its name can read it
    /// instead of a copy (B2): `src` is a plain name of a global, player
    /// variable or local, lowered to `v`, in a statement or value that the
    /// game does not evaluate again. Whether the code it names it in may
    /// change the variable is then [`Self::keeps_variable`]'s to say.
    ///
    /// A name that stands for another value (an inlined parameter, a
    /// closure's element, another direct name) is never taken: it may read
    /// a variable the body writes under its own name.
    fn direct_source(&self, src: AstExpr, v: ExprId) -> Option<overrust_syntax::Sym> {
        if self.in_condition
            || self.lambda_depth > 0
            || self.live_args > 0
            || !crate::opt::is_stable_read(&self.b, v)
            || crate::opt::is_constant(&self.b, v)
        {
            return None;
        }
        self.plain_variable(src)
    }

    /// The variable `e` names, if it is a plain name (in parentheses or
    /// not) of a global, player variable or local.
    pub(crate) fn plain_variable(&self, e: AstExpr) -> Option<overrust_syntax::Sym> {
        let mut e = e;
        while let ExprKind::Paren(x) = self.ast.expr(e).kind {
            e = x;
        }
        let ExprKind::Name(id) = self.ast.expr(e).kind else {
            return None;
        };
        match self.lookup(id.sym) {
            Some(Binding::Local(_)) => Some(id.sym),
            Some(_) => None,
            None => matches!(
                self.item(&id),
                Some(ItemRef::Global(_) | ItemRef::Player(_))
            )
            .then_some(id.sym),
        }
    }

    /// The arms of a `match` on an option: for each arm, `Some(Some(x))`
    /// for `Some(x)`, `Some(None)` for `None` and `None` for `_`. An arm
    /// with any other pattern is reported and left out.
    fn option_arms<'a, A>(
        &mut self,
        arms: &'a [A],
        parts: impl Fn(&'a A) -> (&'a [AstExpr], bool, Span),
    ) -> Vec<(usize, Option<Option<Ident>>)> {
        let mut out = Vec::new();
        let (mut some, mut none) = (false, false);
        for (i, arm) in arms.iter().enumerate() {
            let (pats, wildcard, span) = parts(arm);
            if wildcard {
                if some && none {
                    self.warn(
                        "W0104",
                        "unreachable match arm: `Some` and `None` are both matched above",
                        span,
                    );
                }
                if i + 1 != arms.len() {
                    self.warn("W0104", "unreachable match arms after `_`", span);
                }
                out.push((i, None));
                break;
            }
            let [p] = pats else {
                self.err(
                    "E0483",
                    "an arm of a `match` on an option takes one pattern",
                    span,
                )
                .with_help("write `Some(x) => ..`, `None => ..` and `_ => ..` as separate arms");
                continue;
            };
            let Some(pat) = self.option_pattern(*p) else {
                continue;
            };
            let seen = if pat.is_some() { &mut some } else { &mut none };
            if *seen {
                self.warn(
                    "W0104",
                    "unreachable match arm: this case is matched above",
                    span,
                );
                continue;
            }
            *seen = true;
            out.push((i, Some(pat)));
        }
        out
    }

    /// `Some(x)` or `None` written as a pattern of a `match` on an option.
    fn option_pattern(&mut self, p: AstExpr) -> Option<Option<Ident>> {
        let kind = self.ast.expr(p).kind.clone();
        match kind {
            ExprKind::Name(n) if self.name(n.sym) == "None" => return Some(None),
            ExprKind::Call { callee, args } => {
                if let ExprKind::Name(c) = self.ast.expr(callee).kind
                    && self.name(c.sym) == "Some"
                    && let [a] = &args[..]
                    && a.name.is_none()
                    && let ExprKind::Name(b) = self.ast.expr(a.value).kind
                {
                    return Some(Some(b));
                }
            }
            _ => {}
        }
        self.err(
            "E0483",
            "a pattern of a `match` on an option is `Some(name)` or `None`",
            self.span_of(p),
        )
        .with_help("match what it holds inside the arm: `Some(x) => if x == .. { .. }`");
        None
    }

    /// The value an option is tested by in a `match`, and where the name
    /// of its `Some` arm reads what it holds: a copy when one can be made,
    /// so the name keeps the value whatever the arms do to the option; the
    /// variable itself when `direct` (its arm cannot change it).
    fn option_scrutinee(
        &mut self,
        s: ExprId,
        o: Opt,
        bind: Option<Ident>,
        direct: bool,
        span: Span,
    ) -> (ExprId, Option<Binding>) {
        let ot = Type::of(Base::Option(o));
        let stable = crate::opt::is_stable_read(&self.b, s) || crate::opt::is_constant(&self.b, s);
        if !self.in_condition && self.lambda_depth == 0 {
            if let Some(name) = bind {
                let (b, held) = self.held(name, s, o, direct);
                return (held, Some(b));
            }
            if stable {
                return (s, None);
            }
            let n = self.int.intern("_match");
            let t = self.new_local(n, ot);
            self.write_local(t, s);
            return (self.read_local(t), None);
        }
        if !stable && crate::opt::nondeterministic(&self.b, s) {
            self.err(
                "E0488",
                "a `match` on a random value cannot be used here",
                span,
            )
            .with_note("each arm would draw its own value")
            .with_help("store the value in a `let` first");
        }
        (s, bind.map(|_| Binding::Value(s, o.inner())))
    }

    /// The option `match` scrutinee `s` (of type `st`), or none after
    /// E0493 when what it holds is not known.
    fn known_option(&mut self, st: Type, span: Span) -> Option<Opt> {
        let o = st.option()?;
        if o == Opt::Any {
            self.err(
                "E0493",
                "`match` of an option whose type is not known",
                span,
            )
            .with_help("declare what it holds, e.g. `let x: Option<Player> = None;`");
        }
        Some(o)
    }

    /// `match` on an option, as a statement. `None` when the scrutinee is
    /// not an option (the caller lowers it as an ordinary `match`).
    pub(crate) fn option_match_stmt(
        &mut self,
        s: ExprId,
        st: Type,
        scrutinee: AstExpr,
        arms: &[overrust_syntax::ast::MatchArm],
        span: Span,
    ) -> Option<()> {
        let o = self.known_option(st, self.span_of(scrutinee))?;
        let cases = self.option_arms(arms, |a| (&a.patterns[..], a.wildcard, a.span));
        let bind = cases.iter().find_map(|c| c.1.flatten());
        let direct = bind.is_some_and(|n| {
            self.direct_source(scrutinee, s).is_some_and(|src| {
                cases.iter().all(|&(i, c)| {
                    c != Some(Some(n)) || self.keeps_variable(&arms[i].body.stmts, src, n.sym)
                })
            })
        });
        self.push_scope();
        let (test, bound) = if o == Opt::Any {
            (s, bind.map(|_| Binding::Value(s, Type::ERROR)))
        } else {
            self.option_scrutinee(s, o, bind, direct, span)
        };
        let null = self.b.null();
        let mut branches: Vec<(ExprId, Vec<Stmt>)> = Vec::new();
        let mut default = None;
        let (mut calls, mut ends) = (Vec::new(), Vec::new());
        for &(i, case) in &cases {
            let body = &arms[i].body;
            calls.push(self.sub_calls.len());
            match case {
                None => default = Some(self.sub_block(body)),
                Some(name) => {
                    let c = self
                        .b
                        .compare(test, if name.is_some() { "Ne" } else { "Eq" }, null);
                    self.note_cond_here(c);
                    self.push_scope();
                    if let (Some(n), Some(b)) = (name, bound) {
                        self.bind_at(n, b, false);
                    }
                    let b = self.sub_block(body);
                    self.pop_scope();
                    branches.push((c, b));
                }
            }
            ends.push(self.sub_reads.len());
        }
        self.skip_other_arms(&calls, &ends);
        // Both cases named: the second is taken when the first is not.
        if branches.len() == 2 && default.is_none() {
            default = branches.pop().map(|b| b.1);
        }
        if o != Opt::Any {
            if default.is_none() && !branches.is_empty() {
                let missing: Vec<String> = [
                    (
                        cases.iter().any(|c| matches!(c.1, Some(Some(_)))),
                        "Some(..)",
                    ),
                    (cases.iter().any(|c| matches!(c.1, Some(None))), "None"),
                ]
                .into_iter()
                .filter(|(named, _)| !named)
                .map(|(_, n)| n.to_string())
                .collect();
                self.warn_unmatched(&missing, span);
            }
            if branches.is_empty() {
                match default {
                    Some(d) => d.into_iter().for_each(|st| self.emit(st)),
                    // Arms refused above are not an empty match.
                    None if arms.is_empty() => {
                        self.warn("W0105", "empty match", span);
                    }
                    None => {}
                }
            } else {
                let (c, then) = branches.remove(0);
                self.emit(Stmt::If {
                    cond: c,
                    then,
                    elifs: branches,
                    els: default,
                    src: Src::NONE,
                });
            }
        }
        self.pop_scope();
        Some(())
    }

    /// `match` on an option, used as a value. `None` when the scrutinee is
    /// not an option.
    #[allow(clippy::too_many_arguments)] // the match's parts, and whether its arms are structs
    pub(crate) fn option_match_val(
        &mut self,
        s: ExprId,
        st: Type,
        scrutinee: AstExpr,
        arms: &[overrust_syntax::ast::MatchExprArm],
        expected: Option<Type>,
        span: Span,
        agg: bool,
    ) -> Option<Val> {
        let o = self.known_option(st, self.span_of(scrutinee))?;
        if let Some(a) = arms.iter().find(|a| self.calls_sub(a.value)) {
            self.conditional_sub_call(self.span_of(a.value));
        }
        let cases: Vec<_> = self
            .option_arms(arms, |a| (&a.patterns[..], a.wildcard, a.span))
            .into_iter()
            .map(|(i, c)| (c, arms[i].value))
            .collect();
        Some(self.option_value(s, scrutinee, o, &cases, expected, span, agg))
    }

    /// `if let Some(name) = cond { then } else { els }` used as a value.
    #[allow(clippy::too_many_arguments)] // the match's parts, and whether its arms are structs
    pub(crate) fn if_let_val(
        &mut self,
        name: Ident,
        cond: AstExpr,
        then: AstExpr,
        els: AstExpr,
        expected: Option<Type>,
        span: Span,
        agg: bool,
    ) -> Val {
        if self.calls_sub(then) || self.calls_sub(els) {
            self.conditional_sub_call(span);
        }
        let (s, o) = match self.option_of(cond, "`if let Some(..)`") {
            Some(v) => v,
            // Still checked, for their own mistakes.
            None => (self.b.null(), Opt::Any),
        };
        self.option_value(
            s,
            cond,
            o,
            &[(Some(Some(name)), then), (None, els)],
            expected,
            span,
            agg,
        )
    }

    /// The value chosen by testing option `s` (holding `o`): each case is
    /// `Some(Some(x))` for `Some(x)`, `Some(None)` for `None` and `None`
    /// for `_`, with its value. With `o` unknown (an error was reported),
    /// the values are checked and the result is an error.
    #[allow(clippy::too_many_arguments)] // the match's parts, and whether its arms are structs
    fn option_value(
        &mut self,
        s: ExprId,
        scrutinee: AstExpr,
        o: Opt,
        cases: &[(Option<Option<Ident>>, AstExpr)],
        expected: Option<Type>,
        span: Span,
        agg: bool,
    ) -> Val {
        let bind = cases.iter().find_map(|c| c.0.flatten());
        // A value cannot assign: its calls, waits and array changes are
        // all that can change the variable.
        let direct = bind.is_some_and(|n| {
            self.direct_source(scrutinee, s).is_some()
                && cases
                    .iter()
                    .all(|&(c, value)| c != Some(Some(n)) || self.expr_keeps_variable(value))
        });
        let (test, bound) = if o == Opt::Any {
            (s, bind.map(|_| Binding::Value(s, Type::ERROR)))
        } else {
            self.option_scrutinee(s, o, bind, direct, span)
        };
        let null = self.b.null();
        let m = self.mark();
        let mut ty: Option<Type> = None;
        let mut branches: Vec<(ExprId, Vec<Stmt>, Val)> = Vec::new();
        let mut default = None;
        for &(case, value) in cases {
            self.push_scope();
            if let (Some(Some(n)), Some(b)) = (case, bound) {
                self.bind_at(n, b, false);
            }
            let v = self.arm_val(value, expected.or(ty), agg);
            let vt = v.ty();
            self.pop_scope();
            let stmts = self.take_since(&m);
            ty = Some(match ty {
                None => vt,
                Some(t) => self.unify(t, vt, self.span_of(value)),
            });
            match case {
                None => default = Some((stmts, v)),
                Some(name) => {
                    let c = self
                        .b
                        .compare(test, if name.is_some() { "Ne" } else { "Eq" }, null);
                    branches.push((c, stmts, v));
                }
            }
        }
        if o == Opt::Any {
            return Val::S(self.b.null(), Type::ERROR);
        }
        let default = match default {
            Some(d) => d,
            None if branches.len() == 2 => {
                let (_, stmts, v) = branches.pop().expect("two arms");
                (stmts, v)
            }
            None => {
                let named_some = cases.iter().any(|c| matches!(c.0, Some(Some(_))));
                let missing = if named_some { "`None`" } else { "`Some(..)`" };
                self.err("E0489", "a `match` used as a value needs a `_` arm", span)
                    .with_help(format!(
                        "add an arm for {missing}, or `_ => value` as the last arm"
                    ));
                return Val::S(self.b.null(), Type::ERROR);
            }
        };
        let ty = ty.unwrap_or(Type::ERROR);
        if branches.is_empty() {
            let (stmts, v) = default;
            self.restore(stmts);
            return v;
        }
        self.branch_val(m, branches, default, ty)
    }

    /// `e?`: what option `e` holds, taken into a copy. When it holds
    /// nothing, a rule stops (`Abort`), an inlined function that returns
    /// an option returns `None` (`Break` out of its run-once loop) and a
    /// subroutine that returns one returns `None` (`Abort`).
    pub(crate) fn try_value(&mut self, inner: AstExpr, span: Span) -> (ExprId, Type) {
        let Some((v, o)) = self.option_of(inner, "`?`") else {
            return (self.b.null(), Type::ERROR);
        };
        let held = o.inner();
        if self.in_condition || self.lambda_depth > 0 {
            self.err(
                "E0496",
                "`?` cannot be used in a condition or a closure",
                span,
            )
            .with_note("leaving the rule or function there would need an action")
            .with_help("take the value first: `let Some(x) = e else { return; };`");
            return (v, held);
        }
        // In an inlined function's own statements, which run once, `?` is
        // fine wherever its call stands.
        if self.live_args > self.live_base {
            self.err(
                "E0496",
                "`?` cannot be used in an argument the game re-evaluates",
                span,
            )
            .with_note("the test runs once, but the argument is read again on every update")
            .with_help("take the value first: `let Some(x) = e else { return; };`");
            return (v, held);
        }
        let null = self.b.null();
        // Where `?` leaves to, and what it stores on the way.
        let leave: Vec<Stmt> = if !self.inline_stack.is_empty() {
            match self.fn_exit {
                Some(Some((l, rt))) if rt.option().is_some() && self.fn_exit_agg.is_none() => {
                    if self.loop_depth > 0 {
                        self.err(
                            "E0461",
                            "`?` inside a loop of an inlined function is not supported",
                            span,
                        )
                        .with_note("the Workshop's `Break` leaves only the innermost loop")
                        .with_help(
                            "set a flag and `break`, or make the function a `#[subroutine]`",
                        );
                        return (v, held);
                    }
                    self.blocks.push(Vec::new());
                    self.write_local(l, null);
                    self.emit(action(self.sp.r#break, &[]));
                    self.blocks.pop().unwrap_or_default()
                }
                _ => {
                    self.try_outside_option(span);
                    return (v, held);
                }
            }
        } else if self.in_subroutine && self.cur_sub.is_some() {
            let ret = self
                .cur_sub
                .and_then(|fi| self.sub_sigs[fi].as_ref())
                .and_then(|s| s.ret.clone());
            match ret {
                Some((rt, _)) if rt.option().is_some() => {
                    self.blocks.push(Vec::new());
                    self.store_result(Val::S(null, rt), span);
                    self.emit(action(self.sp.abort, &[]));
                    self.blocks.pop().unwrap_or_default()
                }
                _ => {
                    self.try_outside_option(span);
                    return (v, held);
                }
            }
        } else {
            self.blocks.push(Vec::new());
            self.emit(action(self.sp.abort, &[]));
            self.blocks.pop().unwrap_or_default()
        };
        let v = self.force_snapshot(v, Type::of(Base::Option(o)));
        let c = self.b.compare(v, "Eq", null);
        if self.cur_sub.is_some() {
            self.note_sub_reads(c);
            self.noted_conds.insert(c);
        }
        self.emit(Stmt::If {
            cond: c,
            then: leave,
            elifs: Vec::new(),
            els: None,
            src: Src::NONE,
        });
        (v, held)
    }

    /// E0496: `?` in a function that does not return an option.
    fn try_outside_option(&mut self, span: Span) {
        self.err("E0496", "`?` in a function that does not return an `Option`", span)
            .with_note("`?` returns `None` from the function when the option holds nothing")
            .with_help("declare the function `-> Option<T>`, or take the value with `let Some(x) = e else { return; };`");
    }

    /// `if let Some(name) = cond { then } else ...`.
    pub(crate) fn if_let(&mut self, name: Ident, cond: AstExpr, then: &Block, els: Option<&Else>) {
        let Some((v, o)) = self.option_of(cond, "`if let Some(..)`") else {
            // Still checked, for their own mistakes; nothing is emitted.
            self.push_scope();
            let null = self.b.null();
            self.bind_at(name, Binding::Value(null, Type::ERROR), false);
            self.sub_block(then);
            self.pop_scope();
            match els {
                Some(Else::Block(b)) => {
                    self.sub_block(b);
                }
                Some(Else::If(s)) => {
                    self.blocks.push(Vec::new());
                    self.stmt(s);
                    self.blocks.pop();
                }
                None => {}
            }
            return;
        };
        // The binding lives in `then` only; a copy is made before the test.
        let direct = self
            .direct_source(cond, v)
            .is_some_and(|src| self.keeps_variable(&then.stmts, src, name.sym));
        let (bound, held) = self.held(name, v, o, direct);
        self.push_scope();
        self.bind_at(name, bound, false);
        let null = self.b.null();
        let c = self.b.compare(held, "Ne", null);
        if self.cur_sub.is_some() {
            self.note_sub_reads(c);
            self.noted_conds.insert(c);
        }
        let arms = [self.sub_calls.len(), 0];
        let then = self.sub_block(then);
        self.pop_scope();
        let mut ends = [self.sub_reads.len(), 0];
        let mut arms = arms;
        arms[1] = self.sub_calls.len();
        let els = els.map(|e| match e {
            Else::Block(b) => self.sub_block(b),
            Else::If(s) => {
                self.blocks.push(Vec::new());
                self.push_scope();
                self.stmt(s);
                self.pop_scope();
                self.blocks.pop().unwrap_or_default()
            }
        });
        ends[1] = self.sub_reads.len();
        let n = if els.is_some() { 2 } else { 1 };
        self.skip_other_arms(&arms[..n], &ends[..n]);
        self.emit(Stmt::If {
            cond: c,
            then,
            elifs: Vec::new(),
            els,
            src: Src::NONE,
        });
    }

    /// `let Some(name) = init else { els };`: `name` is bound after it.
    pub(crate) fn let_else(&mut self, name: Ident, init: AstExpr, els: &Block, span: Span) {
        let rest_keeps = self.let_rest.take() == Some(true);
        if self.in_condition {
            self.err("E0474", "`let` is not allowed here", span);
            return;
        }
        if !diverges(els) {
            self.err(
                "E0492",
                "the `else` of `let Some(..) = .. else` must not finish",
                els.span,
            )
            .with_note("after it, the name is bound only when there was a value")
            .with_help("end it with `return`, `break` or `continue`");
        }
        let Some((v, o)) = self.option_of(init, "`let Some(..)`") else {
            self.sub_block(els);
            let null = self.b.null();
            self.bind_at(name, Binding::Value(null, Type::ERROR), false);
            return;
        };
        // The rest of the block is where the name is read (see `block`).
        let direct = rest_keeps && self.direct_source(init, v).is_some();
        let (bound, held) = self.held(name, v, o, direct);
        let null = self.b.null();
        let c = self.b.compare(held, "Eq", null);
        if self.cur_sub.is_some() {
            self.note_sub_reads(c);
            self.noted_conds.insert(c);
        }
        let calls = self.sub_calls.len();
        let body = self.sub_block(els);
        let end = self.sub_reads.len();
        self.skip_other_arms(&[calls], &[end]);
        self.emit(Stmt::If {
            cond: c,
            then: body,
            elifs: Vec::new(),
            els: None,
            src: Src::NONE,
        });
        self.bind_at(name, bound, false);
    }
}
