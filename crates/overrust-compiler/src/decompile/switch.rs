//! OverPy's `switch` written back as a `match`.
//!
//! OverPy compiles a `switch` to a computed jump (see
//! `overpy/lower/jumps.rs`):
//!
//! ```text
//! If(True);
//!     Skip(Value In Array(Array(d, o1, ..., on),
//!          Add(1, Index Of Array Value(Array(v1, ..., vn), x))));
//!     ...case bodies, a top-level `Else` for each `break`...
//! End;
//! ```
//!
//! Each offset counts the actions after the `Skip`; `d` is the default's
//! (or the `End`'s, when there is none). A case runs from its offset to
//! the next top-level `Else` (falling through into the cases after it).
//!
//! The shape is taken only when it is exact: the values are constants,
//! every offset lands on a top-level statement, and the bodies hold no
//! other raw jump (`Skip`, `Skip If`, `Else`, `Else If`, `End`, `If`,
//! `While`, `For` as plain actions, at any depth) but those of a switch
//! nested in a case, which is a `match` of its own. Anything else keeps
//! the literal form. The `match` compiles to an `if`/`else if` chain testing
//! `x == v` in case order; `Index Of Array Value` finds the first equal
//! value, so the first matching case wins in both.

use super::*;

/// A recognised switch: the value tested, the cases in order (values that
/// share a body grouped) and the default.
pub(super) struct Switch<'s> {
    pub scrutinee: ExprId,
    pub arms: Vec<(Vec<ExprId>, &'s [Stmt])>,
    pub default: Option<&'s [Stmt]>,
}

impl Decomp<'_> {
    /// The switch in the body of an `If(True)`, if `then` is one.
    pub(super) fn switch<'s>(&self, then: &'s [Stmt]) -> Option<Switch<'s>> {
        let (first, rest) = then.split_first()?;
        let (offsets, values, scrutinee) = self.jump_table(first)?;
        if !self.plain_cases(rest) {
            return None;
        }
        // Slot of each top-level statement, counted from the first action
        // after the `Skip`; the end of the body is the `End`.
        let mut starts = Vec::with_capacity(rest.len() + 1);
        let mut at = 0u32;
        for s in rest {
            starts.push(at);
            at += slots(s);
        }
        starts.push(at);
        let index = |o: u32| starts.iter().position(|&s| s == o);
        let body = |i: usize| -> &'s [Stmt] {
            let end = rest[i..]
                .iter()
                .position(|s| self.is_else(s))
                .map_or(rest.len(), |k| i + k);
            &rest[i..end]
        };
        let default = body(index(offsets[0])?);
        let default = (!default.is_empty()).then_some(default);
        let mut arms: Vec<(u32, Vec<ExprId>)> = Vec::new();
        for (&o, &v) in offsets[1..].iter().zip(&values) {
            index(o)?;
            match arms.iter_mut().find(|(k, _)| *k == o) {
                Some((_, vs)) => vs.push(v),
                None => arms.push((o, vec![v])),
            }
        }
        let arms = arms
            .into_iter()
            .map(|(o, vs)| (vs, body(index(o).unwrap_or(rest.len()))))
            // Without a default, an empty case does what no case does.
            .filter(|(_, b)| !b.is_empty() || default.is_some())
            .collect::<Vec<_>>();
        if arms.is_empty() && default.is_none() {
            return None;
        }
        Some(Switch {
            scrutinee,
            arms,
            default,
        })
    }

    /// `Skip(Value In Array(Array(offsets), Add(1, Index Of Array
    /// Value(Array(values), x))))`: the offsets, values and `x`.
    fn jump_table(&self, s: &Stmt) -> Option<(Vec<u32>, Vec<ExprId>, ExprId)> {
        let Stmt::Action {
            id,
            args,
            disabled: false,
            ..
        } = s
        else {
            return None;
        };
        if *id != self.sp.skip {
            return None;
        }
        let [table, k] = self.value_args(*args.first()?, self.sp.value_in_array)? else {
            return None;
        };
        let [one, found] = self.value_args(*k, self.sp.add)? else {
            return None;
        };
        if !matches!(self.prog.expr(*one), Expr::Num(n) if *n == 1.0) {
            return None;
        }
        let index_of = self.cat.value_by_ident("index_of_array_value")?;
        let [vals, x] = self.value_args(*found, index_of)? else {
            return None;
        };
        let offsets = self
            .value_args(*table, self.sp.array)?
            .iter()
            .map(|&o| match self.prog.expr(o) {
                Expr::Num(n) if *n >= 0.0 && n.fract() == 0.0 && *n < 65536.0 => Some(*n as u32),
                _ => None,
            })
            .collect::<Option<Vec<u32>>>()?;
        let values = self.value_args(*vals, self.sp.array)?.to_vec();
        if offsets.len() != values.len() + 1 || !values.iter().all(|&v| self.constant(v)) {
            return None;
        }
        Some((offsets, values, *x))
    }

    fn value_args(&self, e: ExprId, f: overrust_catalog::ValueId) -> Option<&[ExprId]> {
        match self.prog.expr(e) {
            Expr::Value(v, args) if *v == f => Some(args),
            _ => None,
        }
    }

    /// A value that is the same wherever and whenever it is evaluated.
    fn constant(&self, e: ExprId) -> bool {
        match self.prog.expr(e) {
            Expr::Num(_) | Expr::Literal(..) | Expr::Text(_) => true,
            Expr::Value(v, args) => {
                self.cat.value(*v).tags.has(Tags::CONST) && args.iter().all(|&a| self.constant(a))
            }
            _ => false,
        }
    }

    fn is_else(&self, s: &Stmt) -> bool {
        matches!(s, Stmt::Action { id, disabled: false, .. } if *id == self.sp.r#else)
    }

    /// The only raw jumps are top-level `Else`s.
    fn plain_cases(&self, rest: &[Stmt]) -> bool {
        rest.iter()
            .all(|s| self.is_else(s) || !self.has_raw_jump(std::slice::from_ref(s)))
    }

    fn has_raw_jump(&self, list: &[Stmt]) -> bool {
        let sp = self.sp;
        let jumps = [
            sp.skip,
            sp.skip_if,
            sp.r#else,
            sp.else_if,
            sp.end,
            sp.r#if,
            sp.r#while,
            sp.for_global_var,
            sp.for_player_var,
        ];
        list.iter().any(|s| match s {
            Stmt::Action { id, .. } => jumps.contains(id),
            // A switch inside a case: its jumps stay in its own `If`.
            s if self.switch_block(s).is_some() => false,
            Stmt::If {
                then, elifs, els, ..
            } => {
                self.has_raw_jump(then)
                    || elifs.iter().any(|(_, b)| self.has_raw_jump(b))
                    || els.as_deref().is_some_and(|b| self.has_raw_jump(b))
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => self.has_raw_jump(body),
        })
    }

    /// The switch `s` is, if it is an `If(True)` holding one.
    pub(super) fn switch_block<'s>(&self, s: &'s Stmt) -> Option<Switch<'s>> {
        match s {
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } if elifs.is_empty()
                && els.is_none()
                && matches!(self.prog.expr(*cond), Expr::Value(t, _) if *t == self.sp.r#true) =>
            {
                self.switch(then)
            }
            _ => None,
        }
    }

    /// The `match` for a recognised switch.
    pub(super) fn match_stmt(&mut self, sw: Switch<'_>) -> a::StmtKind {
        let scrutinee = self.expr(sw.scrutinee, None);
        let mut arms = Vec::with_capacity(sw.arms.len() + 1);
        for (values, body) in sw.arms {
            let patterns = values.iter().map(|&v| self.expr(v, None)).collect();
            arms.push(a::MatchArm {
                patterns,
                wildcard: false,
                body: self.block(body),
                span: D,
            });
        }
        if let Some(body) = sw.default {
            arms.push(a::MatchArm {
                patterns: Vec::new(),
                wildcard: true,
                body: self.block(body),
                span: D,
            });
        }
        a::StmtKind::Match { scrutinee, arms }
    }
}

/// Workshop action slots a statement takes (`If`, `Else If`, `Else`,
/// `End`, `While` and `For` included).
fn slots(s: &Stmt) -> u32 {
    let list = |b: &[Stmt]| b.iter().map(slots).sum::<u32>();
    match s {
        Stmt::Action { .. } => 1,
        Stmt::If {
            then, elifs, els, ..
        } => {
            2 + list(then)
                + elifs.iter().map(|(_, b)| 1 + list(b)).sum::<u32>()
                + els.as_deref().map_or(0, |b| 1 + list(b))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => 2 + list(body),
    }
}
