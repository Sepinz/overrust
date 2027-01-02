//! W0117: a list literal of values of several types.
//!
//! `[host_player(), all_players()]` is an `[Any]`, and what is read from it
//! fits everywhere, so a group of players passed for one without a word
//! (1.0 audit, A2). Where the source says `Any` itself, that is its choice.
//! Where it says what the list holds (`let xs: [Number] = [1, "x"]`), an
//! element of another type is an error, as it is in a list of one type.

use super::Lowerer;
use crate::types::{Base, Type};
use overrust_syntax::ast::ExprId as AstExpr;
use overrust_syntax::{DiagExt, Span};
use overrust_workshop::ExprId;

/// The code of a list of several types.
pub(crate) const CODE: &str = "W0117";

/// A list literal of several types.
#[derive(Clone, Debug)]
pub(crate) struct Mixed {
    /// The first two types that differ.
    pair: (Type, Type),
    /// The elements' types, with where they stand.
    elems: Vec<(Type, Span)>,
}

impl Lowerer<'_> {
    /// Notes the list at `span`, whose elements `done` are of the types
    /// `pair` if they are `mixed`.
    pub(crate) fn note_mixed(
        &mut self,
        span: Span,
        pair: Option<(Type, Type)>,
        expected: Option<Type>,
        elems: &[AstExpr],
        done: &[(ExprId, Type)],
    ) {
        // `Any` is what the source asks for, of the lists in this one too.
        if expected.is_some_and(|t| t.base == Base::Any) {
            self.mixed.retain(|s, _| s.lo < span.lo || span.hi < s.hi);
            return;
        }
        let Some(pair) = pair else {
            return;
        };
        let elems = elems.iter().zip(done);
        let elems = elems.map(|(&e, d)| (d.1, self.span_of(e))).collect();
        self.mixed.insert(span, Mixed { pair, elems });
    }

    /// Whether every element of the list literal at `span`, if one of
    /// several types stands there, fits `expected`; says which does not.
    pub(crate) fn check_mixed(&mut self, expected: Type, span: Span) -> bool {
        if expected.depth == 0 && expected.base != Base::Players {
            if expected.is_any() {
                self.mixed.remove(&span);
            }
            return true;
        }
        let Some(m) = self.mixed.remove(&span) else {
            return true;
        };
        let one = if expected.depth == 0 {
            Type::PLAYER
        } else {
            expected.elem()
        };
        let Some(&(t, at)) = m.elems.iter().find(|(t, _)| !one.accepts(*t)) else {
            return true;
        };
        let (es, ts) = (self.ty_str(one), self.ty_str(t));
        let all = self.ty_str(expected);
        self.err(
            "E0313",
            format!("mismatched types: expected `{es}`, found `{ts}`"),
            at,
        )
        .with_note(format!("the list is given where `{all}` is expected"));
        false
    }

    /// Says W0117 of the lists nothing said the type of.
    pub(crate) fn warn_mixed_lists(&mut self) {
        let mut lists: Vec<(Span, Mixed)> = std::mem::take(&mut self.mixed).into_iter().collect();
        lists.sort_unstable_by_key(|(s, _)| (s.lo, s.hi));
        for (span, m) in lists {
            if self.allowed(CODE, span) {
                continue;
            }
            let (a, b) = (self.ty_str(m.pair.0), self.ty_str(m.pair.1));
            self.warn(
                CODE,
                format!("this list holds values of several types: `{a}` and `{b}`"),
                span,
            )
            .with_note(
                "it is taken for `[Any]`, so nothing checks that what is read from it is of the \
                 type its place needs",
            )
            .with_help(
                "where that is meant, say so: `let xs: [Any] = [..]`, or `[..] as [Any]`; else keep \
                 the values in a struct",
            );
        }
    }
}
