//! Constants written without their value: `Team 1` (as the game writes
//! teams), or `White`, `Interact` and `Kings Row` (as older exports wrote
//! `Color(White)`, `Button(Interact)` and `Map(Kings Row)`, W0707). Each is
//! read as the value holding it.
//!
//! A name of one kind is read as that kind. Four names belong to two:
//! `Team 1` and `Team 2` (a team or a colour), `Practice Range` and
//! `Junkenstein's Revenge` (a map or a game mode). For those, in order:
//!
//! 1. where the place expects a kind of constant, only that kind
//!    (`Hero Icon String(Ana)`, `Map(..)` places), as always;
//! 2. as an operand of a comparison, the kind of the other operand where
//!    that is known: `Practice Range == Current Game Mode` is a game mode,
//!    `Team 1 == Color(Red)` a colour;
//! 3. a team name is a team, the form the game writes, and the one the
//!    compiler writes: it writes a team bare and every other kind inside
//!    its value, so `If(Team 1 == Global.t)` reads back;
//! 4. else E0700 where the place expects a value of another type (a Bool):
//!    which kind was meant is not known. Where it expects none, the first
//!    kind (a map), as before.

use super::{Parser, R};
use crate::ir::{Expr, ExprId};
use crate::read::Reader;
use overrust_catalog::{BaseTy, EnumId, Ty, ValueId};
use overrust_syntax::{Diagnostic, Span};

/// A name of two kinds read in a place that does not tell which, waiting
/// for the comparison it may be an operand of.
pub(super) struct Pending {
    /// The value it was read as for now (`chosen`).
    at: ExprId,
    sp: Span,
    /// As written, for the messages.
    text: String,
    /// The kinds it may be: an index in [`Parser::constant_kinds`] and
    /// the variant.
    kinds: Vec<(usize, u16)>,
    chosen: (usize, u16),
    /// The place expects a value of a type no constant has: unless a
    /// comparison decides, it is an error.
    strict: bool,
}

impl<'d> Parser<'_, 'd> {
    /// The values that hold the constants a program may write bare, with
    /// their enums. Only the first (teams) is written bare by the game.
    pub(super) fn constant_kinds(&self) -> [(ValueId, EnumId); 6] {
        let s = self.special();
        [
            (s.team, s.team_enum),
            (s.color, s.color_enum),
            (s.button, s.button_enum),
            (s.hero, s.hero_enum),
            (s.map, s.map_enum),
            (s.game_mode, s.game_mode_enum),
        ]
    }

    /// The kind of constant whose value has type `t`.
    fn kind_of_type(&self, t: BaseTy) -> Option<usize> {
        self.constant_kinds()
            .iter()
            .position(|(w, _)| self.cat.value(*w).ret.base == t)
    }

    /// The kind of constant a place of type `ty` expects, if it expects one.
    fn place_kind(&self, ty: Option<Ty>) -> Option<usize> {
        wanted_kind(ty).and_then(|t| self.kind_of_type(t))
    }

    /// The kind of constant `e` is a value of, where that is known: a value
    /// that returns one, not a name still waiting for its kind.
    fn kind_of(&self, e: ExprId) -> Option<usize> {
        if self.pending.iter().any(|p| p.at == e) {
            return None;
        }
        match self.b.get(e) {
            Expr::Value(v, _) => {
                let r = self.cat.value(*v).ret;
                (r.depth == 0).then(|| self.kind_of_type(r.base)).flatten()
            }
            _ => None,
        }
    }

    /// A constant written without its value, in English.
    pub(super) fn bare_constant(&mut self, name: &str, ty: Option<Ty>, sp: Span) -> R<ExprId> {
        let kinds: Vec<(usize, u16)> = self
            .constant_kinds()
            .into_iter()
            .enumerate()
            .filter_map(|(i, (_, e))| Some((i, self.cat.enum_(e).variant_by_wname(name)?)))
            .collect();
        self.read_constant(kinds, ty, sp, name)
    }

    /// The name at the current token in another language, which no value
    /// of the place's kind (if it has one) names as long: `None` if a
    /// value's name is at least as long. The longest name wins, whatever
    /// its class (as English joins words while they begin any name):
    /// `Team 1` is the constant, not the value `Team` followed by `1`.
    pub(super) fn constant_in(
        &mut self,
        rd: &'d Reader,
        value: Option<usize>,
        ty: Option<Ty>,
    ) -> Option<R<ExprId>> {
        let place = self.place_kind(ty);
        let found: Vec<(usize, usize, &'d [u16])> = self
            .constant_kinds()
            .into_iter()
            .enumerate()
            .filter(|(i, _)| place.is_none_or(|k| k == *i))
            .filter_map(|(i, (_, e))| {
                let (n, ids) = self.longest(|k| rd.variant(e, k))?;
                Some((i, n, ids))
            })
            .collect();
        let n = found.iter().map(|f| f.1).max()?;
        if value.is_some_and(|v| v >= n) {
            return None;
        }
        let found: Vec<_> = found.into_iter().filter(|f| f.1 == n).collect();
        let first = *found.iter().find(|f| f.0 == 0).unwrap_or(&found[0]);
        let cat = self.cat;
        let e = self.constant_kinds()[first.0].1;
        let text = {
            let at = self.lx.pos;
            let (a, b) = (self.lx.toks[at], self.lx.toks[at + n - 1]);
            self.lx.src[a.lo as usize..b.hi as usize].to_string()
        };
        let taken = self.take(n, first.2, |v| cat.enum_(e).variants[v as usize].wname);
        Some(taken.and_then(|(v, sp)| {
            // The other kinds, where the name is one variant of each.
            let mut kinds = vec![(first.0, v)];
            kinds.extend(
                found
                    .iter()
                    .filter(|f| f.0 != first.0 && f.2.len() == 1)
                    .map(|f| (f.0, f.2[0])),
            );
            self.read_constant(kinds, ty, sp, &text)
        }))
    }

    /// Reads constant `text`, which may be any of `kinds`, where a value of
    /// `ty` is expected (see the module).
    fn read_constant(
        &mut self,
        kinds: Vec<(usize, u16)>,
        ty: Option<Ty>,
        sp: Span,
        text: &str,
    ) -> R<ExprId> {
        let kinds: Vec<(usize, u16)> = match self.place_kind(ty) {
            Some(k) => kinds.into_iter().filter(|c| c.0 == k).collect(),
            None => kinds,
        };
        let Some(&first) = kinds.first() else {
            return Err(self.error_at(sp, format!("unknown value `{text}`")));
        };
        if kinds.len() == 1 {
            if first.0 > 0 {
                self.warn_bare(first, sp, text);
            }
            return Ok(self.constant(first));
        }
        let team = kinds.iter().find(|c| c.0 == 0).copied();
        let chosen = team.unwrap_or(first);
        let at = self.constant(chosen);
        self.pending.push(Pending {
            at,
            sp,
            text: text.to_string(),
            kinds,
            chosen,
            strict: team.is_none() && wanted_kind(ty).is_some(),
        });
        Ok(at)
    }

    /// The value holding constant `(kind, variant)`.
    fn constant(&mut self, (i, v): (usize, u16)) -> ExprId {
        let (wrap, e) = self.constant_kinds()[i];
        let lit = self.b.literal(e, v);
        self.b.value(wrap, &[lit])
    }

    /// W0707 for a constant of a kind the game does not write bare.
    fn warn_bare(&mut self, (i, v): (usize, u16), sp: Span, text: &str) {
        self.rule_bare.insert(sp.lo);
        let (wrap, e) = self.constant_kinds()[i];
        let mut w = self.cat.value(wrap).wname;
        let mut name = text;
        if let Some(rd) = self.rd {
            w = rd.lang().value(wrap).unwrap_or(w);
            name = rd.lang().variant(e, v);
        }
        self.diags.push(Diagnostic::warning(
            "W0707",
            format!(
                "`{name}` without `{w}(...)`, as older exports wrote it: read as `{w}({name})`"
            ),
            sp,
        ));
    }

    /// The operands of a comparison, with a name of two kinds among them
    /// read as the kind of the other where that is known.
    pub(super) fn compared(&mut self, l: ExprId, r: ExprId) -> (ExprId, ExprId) {
        let l = self.settle_by(l, r);
        let r = self.settle_by(r, l);
        (l, r)
    }

    fn settle_by(&mut self, e: ExprId, other: ExprId) -> ExprId {
        let Some(k) = self.kind_of(other) else {
            return e;
        };
        // The latest: the provisional values of one name are one node.
        let Some(at) = self.pending.iter().rposition(|p| p.at == e) else {
            return e;
        };
        let Some(&c) = self.pending[at].kinds.iter().find(|c| c.0 == k) else {
            return e;
        };
        let p = self.pending.remove(at);
        if c.0 > 0 {
            self.warn_bare(c, p.sp, &p.text);
        }
        self.constant(c)
    }

    /// Decides the names read since `mark` that no comparison decided
    /// (rules 3 and 4 of the module).
    pub(super) fn settle_from(&mut self, mark: usize) {
        let rest = self.pending.split_off(mark.min(self.pending.len()));
        for p in rest {
            if p.strict {
                let names: Vec<String> = p
                    .kinds
                    .iter()
                    .map(|&(i, _)| {
                        let w = self.cat.value(self.constant_kinds()[i].0).wname;
                        format!("`{w}({})`", p.text)
                    })
                    .collect();
                let msg = format!(
                    "unknown value `{}`: it names constants of {} kinds here; write {}",
                    p.text,
                    names.len(),
                    names.join(" or ")
                );
                let _ = self.error_at(p.sp, msg);
            } else if p.chosen.0 > 0 {
                self.warn_bare(p.chosen, p.sp, &p.text);
            }
        }
    }
}

/// The type a place expects, where it can tell kinds of constants apart.
fn wanted_kind(ty: Option<Ty>) -> Option<BaseTy> {
    ty.filter(|t| t.depth == 0 && t.base != BaseTy::Any)
        .map(|t| t.base)
}
