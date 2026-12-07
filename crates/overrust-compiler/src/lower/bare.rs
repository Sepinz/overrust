//! A constant-only enum (`HudLocation::Left`, `Icon::ArrowDown`) has no
//! value in the game: it may stand only where an action or value asks for
//! that enum by name. Anywhere else (an `Any` argument, a variable, an
//! array, a comparison, `If-Then-Else`, a custom string's argument) its
//! text would not read back, in the game or in `overrust`.
//!
//! The check runs on each statement as it is emitted, so every way a
//! constant can reach a value (a call argument, `as Any`, a user function,
//! an assignment, an array literal, `==`, `format!`, an `if` or `match`
//! value) is caught in one place.

use super::Lowerer;
use crate::types::{Base, Type};
use overrust_catalog::Func;
use overrust_syntax::Span;
use overrust_workshop::{Expr, ExprId, Stmt};
use std::collections::HashSet;

impl Lowerer<'_> {
    /// Reports the first constant-only enum constant in `s` that stands
    /// where a value is taken (E0451). Nested blocks were checked when
    /// their own statements were emitted.
    pub(crate) fn check_bare_constants(&mut self, s: &Stmt) {
        let seen = &mut HashSet::new();
        let found = match s {
            Stmt::Action { id, args, .. } => {
                let f = self.cat.action(*id);
                self.bare_in_args(f, args, seen)
            }
            Stmt::If { cond, elifs, .. } => self.bare_in(*cond, false, seen).or_else(|| {
                elifs
                    .iter()
                    .find_map(|(c, _)| self.bare_in(*c, false, seen))
            }),
            Stmt::While { cond, .. } => self.bare_in(*cond, false, seen),
            Stmt::For {
                player,
                start,
                stop,
                step,
                ..
            } => player
                .iter()
                .chain([start, stop, step])
                .find_map(|&e| self.bare_in(e, false, seen)),
        };
        if let Some(e) = found {
            // A variable's initial value has no statement of its own.
            let span = self.b.prog.origin_of(self.cur_src).map(|o| o.span);
            self.report_bare(e, span.or(self.item_at).unwrap_or(Span::new(0, 0)));
        }
    }

    /// [`Self::check_bare_constants`] for a rule's conditions.
    pub(crate) fn check_bare_conditions(&mut self, conds: &[ExprId], span: Span) {
        let seen = &mut HashSet::new();
        if let Some(e) = conds.iter().find_map(|&c| self.bare_in(c, false, seen)) {
            self.report_bare(e, span);
        }
    }

    /// The first constant in `e` that stands where a value is taken;
    /// `named` says whether `e` itself is in a slot asking for its enum.
    /// A value already looked through (`seen`) holds none: expressions
    /// are shared, and walking each use again could take exponential time.
    fn bare_in(&self, e: ExprId, named: bool, seen: &mut HashSet<ExprId>) -> Option<ExprId> {
        match self.b.get(e) {
            Expr::Literal(eid, _) => {
                let bare = !named && *eid != self.sp.localized_string;
                bare.then_some(e)
            }
            Expr::Value(v, args) => {
                if !seen.insert(e) {
                    return None;
                }
                let f = self.cat.value(*v);
                self.bare_in_args(f, args, seen)
            }
            Expr::Player(p, _) => self.bare_in(*p, false, seen),
            Expr::Num(_) | Expr::Text(_) | Expr::Global(_) | Expr::VarRef(..) | Expr::SubRef(_) => {
                None
            }
        }
    }

    fn bare_in_args(
        &self,
        f: &Func,
        args: &[ExprId],
        seen: &mut HashSet<ExprId>,
    ) -> Option<ExprId> {
        args.iter().enumerate().find_map(|(i, &a)| {
            let named = f.params.get(i).is_some_and(|p| {
                let t = Type::from_catalog(p.ty);
                matches!(t.base, Base::Literal(_))
            });
            self.bare_in(a, named, seen)
        })
    }

    fn report_bare(&mut self, e: ExprId, span: Span) {
        let Expr::Literal(eid, v) = *self.b.get(e) else {
            return;
        };
        // An argument that must be the constant itself was already
        // refused where it stands (E0451 from the argument check).
        let inside = |d: &overrust_syntax::Diagnostic| {
            d.code == "E0451" && d.span.lo >= span.lo && d.span.hi <= span.hi
        };
        if self.diags.list.iter().any(inside) {
            return;
        }
        let en = self.cat.enum_(eid);
        let name = format!("{}::{}", en.name, en.variants[v as usize].ident);
        let d = self.err(
            "E0451",
            format!(
                "`{name}` is used as a value, but the game has no value of `{}`",
                en.name
            ),
            span,
        );
        d.notes.push(
            "such a constant is written only where an action or value asks for it by name; \
             in a variable, an array, a comparison, an `if`, `format!` or an `Any` argument \
             its text would not read back"
                .into(),
        );
        d.help
            .push("pass the constant directly to the argument that takes it".into());
    }
}
