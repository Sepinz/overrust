//! The result of a function in an assignment to several players.
//!
//! In game, the value of `Set Player Variable` on several players is worked
//! out again for each of them, after the write to the one before (E16 and
//! E17, 2026-12-23). An inlined function leaves its result as an
//! expression, which would be worked out that often too; but a call gives
//! one value. So a result that could differ from player to player, one that
//! reads the variable written or is random, is kept in a local before the
//! assignment. What the source writes in the assignment itself stays there
//! (docs/language.md).
//!
//! The value is lowered before the target, so whether the target is one
//! player is read from the source: from its type, where that is known.

use super::stmt::{Nested, Place, PlaceBase};
use super::structs::{Leaf, Val};
use super::{Binding, ItemRef, Lowerer};
use crate::groups::claims::Claim;
use crate::types::{Opt, Type};
use overrust_syntax::ast::{ExprId as AstExpr, ExprKind, Ident};
use overrust_syntax::{DiagExt, Span, Sym};
use overrust_workshop::graph::{Look, any};
use overrust_workshop::{ExprId, VarIdx, VarScope};

/// The code of a write to what may be several players.
pub(crate) const SEVERAL: &str = "W0116";

/// Of the assignment being lowered, when the source declares its target one
/// player.
#[derive(Clone, Debug, Default)]
pub(crate) struct Claimed {
    /// The player variables it writes.
    vars: Vec<VarIdx>,
    /// The player, once the target is lowered.
    pub(crate) who: Option<ExprId>,
    /// Something in it is right for one player only.
    pub(crate) relied: bool,
}

impl Claimed {
    fn new(vars: Vec<VarIdx>, who: Option<ExprId>) -> Claimed {
        Claimed {
            vars,
            who,
            relied: false,
        }
    }
}

impl Lowerer<'_> {
    /// Runs `f`, which lowers an assignment to `target`: a call in its
    /// value or an index, outside any closure, gives one value to all the
    /// players `target` names.
    pub(crate) fn for_target<T>(&mut self, target: AstExpr, f: impl FnOnce(&mut Self) -> T) -> T {
        let (vars, claimed) = self.written_vars(target);
        let outer = std::mem::replace(&mut self.group_target, vars);
        let outer_claimed = std::mem::replace(&mut self.claimed, claimed);
        let r = f(self);
        self.group_target = outer;
        let claimed = std::mem::replace(&mut self.claimed, outer_claimed);
        if let (true, Some(who)) = (claimed.relied, claimed.who) {
            let span = self.span_of(target);
            self.claims.push(Claim { who, span });
        }
        r
    }

    /// Runs `f`, which lowers a part that is worked out once: the players of
    /// a target, or a function's arguments and body.
    pub(crate) fn worked_out_once<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::take(&mut self.group_target);
        let claimed = std::mem::take(&mut self.claimed);
        let r = f(self);
        self.group_target = outer;
        self.claimed = claimed;
        r
    }

    /// The player variables an assignment to `target` writes: on what may
    /// be several players, or on what the source declares one.
    fn written_vars(&self, target: AstExpr) -> (Vec<VarIdx>, Claimed) {
        let mut e = target;
        loop {
            match &self.ast.expr(e).kind {
                ExprKind::Paren(x) | ExprKind::Index { base: x, .. } => e = *x,
                ExprKind::Field { base, field } if self.peek_struct(*base).is_none() => {
                    let vars = match self.item(field) {
                        Some(ItemRef::Player(p)) => vec![self.players[*p as usize].idx],
                        Some(ItemRef::StructVar(k)) => self.struct_vars[*k as usize].leaves.clone(),
                        _ => Vec::new(),
                    };
                    return if self.player_type(*base) == Some(Type::PLAYER) {
                        (Vec::new(), Claimed::new(vars, None))
                    } else {
                        (vars, Claimed::default())
                    };
                }
                ExprKind::Field { base, .. } => e = *base,
                ExprKind::Name(id) => return self.bound_vars(id.sym),
                _ => return Default::default(),
            }
        }
    }

    /// The same for a name: `self` in a `&mut self` method called on a
    /// struct of players.
    fn bound_vars(&self, name: Sym) -> (Vec<VarIdx>, Claimed) {
        let Some((Binding::Agg(agg), _)) = self.lookup_decl(name) else {
            return Default::default();
        };
        let leaves = self.agg_binds[agg as usize].leaves.iter();
        let players = leaves.filter_map(|l| match l {
            Leaf::P(p) => match p.base {
                PlaceBase::Player(pl, v) => Some((pl, v)),
                _ => None,
            },
            Leaf::V(..) => None,
        });
        let (several, one): (Vec<_>, Vec<_>) =
            players.partition(|(pl, _)| self.maybe_groups.contains(pl));
        let vars = |of: &[(ExprId, VarIdx)]| of.iter().map(|x| x.1).collect();
        (
            vars(&several),
            Claimed::new(vars(&one), one.first().map(|x| x.0)),
        )
    }

    /// `g.rows[i][j] = v` goes through a copy of the row, which is one value:
    /// written on several players, it would give all of them the first
    /// player's row. An error where the target is several players for sure, a
    /// warning where it may be.
    pub(crate) fn check_group_row(&mut self, n: &Nested, target: AstExpr, span: Span) {
        if !n.copies_a_players_row() {
            return;
        }
        if self.group_target.is_empty() {
            self.claimed.relied |= !self.claimed.vars.is_empty();
            return;
        }
        let note = "the Workshop sets one level of an array element only, so the row is copied, \
                    changed and stored back; read from several players, it is the first one's row";
        let written = self
            .target_players(target)
            .and_then(|e| self.player_type(e));
        if written.is_some_and(|t| t.depth > 0) {
            self.err(
                "E0550",
                "an element of a row cannot be written on several players at once",
                span,
            )
            .with_note(note)
            .with_help("write it for each player: `for p in players { p.rows[i][j] = ..; }`");
        } else if !self.allowed(SEVERAL, span) {
            self.warn(
                SEVERAL,
                "an element of a row is written on what may be several players: all of them would \
                 get the first player's row",
                span,
            )
            .with_note(note)
            .with_help(
                "for one player, give it the type `Player` (`let p: Player = ..`, `x as Player`); \
                 for several, write it for each in a `for` loop",
            );
        }
    }

    /// The players `target` names, if it is a player variable of some.
    fn target_players(&self, target: AstExpr) -> Option<AstExpr> {
        let mut e = target;
        loop {
            match &self.ast.expr(e).kind {
                ExprKind::Field { base, .. } if self.peek_struct(*base).is_none() => {
                    return Some(*base);
                }
                ExprKind::Paren(x)
                | ExprKind::Index { base: x, .. }
                | ExprKind::Field { base: x, .. } => e = *x,
                _ => return None,
            }
        }
    }

    /// The type of the players `e` names, where the source shows it. Where
    /// a choice has several values it is one player only if each is.
    fn player_type(&self, e: AstExpr) -> Option<Type> {
        match &self.ast.expr(e).kind {
            ExprKind::Paren(x) => self.player_type(*x),
            // A name the pattern binds is not in scope here.
            ExprKind::If {
                bind: None,
                pat: None,
                then,
                els,
                ..
            } => self.common_type(&[*then, *els]),
            ExprKind::If { .. } => None,
            ExprKind::Match { arms, .. } => {
                if arms.iter().any(|arm| self.binds_names(&arm.patterns)) {
                    return None;
                }
                let values: Vec<AstExpr> = arms.iter().map(|arm| arm.value).collect();
                self.common_type(&values)
            }
            ExprKind::Array(xs) => self.common_type(xs).map(Type::array),
            ExprKind::Index { base, .. } => self.player_type(*base).map(Type::elem),
            _ => self
                .place_type(e)
                .or_else(|| self.peek_type(e))
                .or_else(|| self.catalog_type(e)),
        }
    }

    /// Whether a pattern may bind a name: any that takes something apart.
    fn binds_names(&self, patterns: &[AstExpr]) -> bool {
        patterns.iter().any(|&p| {
            matches!(
                self.ast.expr(p).kind,
                ExprKind::Call { .. } | ExprKind::Struct { .. }
            )
        })
    }

    fn common_type(&self, values: &[AstExpr]) -> Option<Type> {
        let (first, rest) = values.split_first()?;
        let t = self.player_type(*first)?;
        rest.iter()
            .all(|&v| self.player_type(v) == Some(t))
            .then_some(t)
    }

    /// The type of a value of the game: `attacker`, `host_player()`,
    /// `players.first()`.
    fn catalog_type(&self, e: AstExpr) -> Option<Type> {
        let named = |id: &Ident| {
            if self.item(id).is_some() || self.lookup(id.sym).is_some() {
                return None;
            }
            let v = self.cat.value_by_ident(self.name(id.sym))?;
            Some(Type::from_catalog(self.cat.value(v).ret))
        };
        match &self.ast.expr(e).kind {
            ExprKind::Name(id) => named(id),
            ExprKind::Call { callee, .. } => match &self.ast.expr(*callee).kind {
                ExprKind::Name(id) => named(id),
                _ => None,
            },
            ExprKind::MethodCall { method, .. } if self.item(method).is_some() => None,
            ExprKind::MethodCall { recv, method, args } => match self.name(method.sym) {
                "first"
                | "last"
                | "random"
                | "find"
                | "min_by"
                | "max_by"
                | "first_of"
                | "last_of"
                | "random_value_in_array" => self.player_type(*recv).map(Type::elem),
                "filter" | "sort_by" | "shuffled" | "slice" => self.player_type(*recv),
                "unwrap_or" => {
                    let of = self.place_type(*recv).or_else(|| self.peek_type(*recv));
                    let holds = of?.option()?;
                    let other = self.player_type(args.first()?.value)?;
                    (holds == Opt::Player).then_some(other)
                }
                _ => named(method),
            },
            _ => None,
        }
    }

    /// A function's result, kept where it could differ from player to
    /// player in the assignment being lowered.
    pub(crate) fn one_result(&mut self, v: Val) -> Val {
        match v {
            Val::S(e, t) => Val::S(self.one_value(e, t), t),
            Val::A(t, leaves)
                if !(self.group_target.is_empty() && self.claimed.vars.is_empty()) =>
            {
                Val::A(t, leaves.into_iter().map(|l| self.one_leaf(l)).collect())
            }
            Val::A(..) => v,
        }
    }

    fn one_leaf(&mut self, l: Leaf) -> Leaf {
        let (e, t) = (self.leaf_read(&l), self.leaf_ty(&l));
        let kept = self.one_value(e, t);
        if kept == e { l } else { Leaf::V(kept, t) }
    }

    /// The same for a single value, such as a closure's result.
    pub(crate) fn one_value(&mut self, e: ExprId, t: Type) -> ExprId {
        if self.in_condition || self.lambda_depth > 0 {
            return e;
        }
        if !self.differs_by_player(e, &self.group_target) {
            self.claimed.relied |= self.differs_by_player(e, &self.claimed.vars);
            return e;
        }
        self.force_snapshot(e, t)
    }

    /// Notes that `v`, assigned to `place`, is right for one player only: it
    /// reads something of the player written, which on several players is
    /// one value for all, or the variable written, which the write to the
    /// player before has changed.
    pub(crate) fn rely_on_one(&mut self, place: &Place, v: ExprId) {
        let PlaceBase::Player(who, var) = place.base else {
            return;
        };
        if self.claimed.vars.is_empty() || self.claimed.relied {
            return;
        }
        let same = self.b.get(who).clone();
        let of_who = any(&self.b.prog, v, |e, node| {
            Look::found(e == who || *node == same)
        });
        self.claimed.relied = of_who || self.reads_var(v, (VarScope::Player, var));
    }

    /// Whether `e` reads what is written on several players, or is random
    /// there.
    fn differs_by_player(&self, e: ExprId, vars: &[VarIdx]) -> bool {
        let reads = |&v: &VarIdx| self.reads_var(e, (VarScope::Player, v));
        !vars.is_empty() && (crate::opt::nondeterministic(&self.b, e) || vars.iter().any(reads))
    }
}
