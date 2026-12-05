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
    fn held(&mut self, name: Ident, v: ExprId, o: Opt) -> (Binding, ExprId) {
        let l = self.new_local(name.sym, o.inner());
        self.write_local(l, v);
        (Binding::Local(l), self.read_local(l))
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
        let (bound, held) = self.held(name, v, o);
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
        let (bound, held) = self.held(name, v, o);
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
