//! Writes to a player variable of several players at once.
//!
//! In game, `Set Player Variable(players, n, E)` with several players works
//! `E` out again for each of them, in order, and sees what it already wrote
//! to the earlier ones (E16, 2026-12-23: from 100 / 200 / 400, `E` being
//! `players.n + 5`, the players got 410 / 410 / 405). So a value that reads
//! `n` is not the same there as in a statement before, and no pass may move
//! one in. A value that does not read `n` is the same for every player.
//!
//! Read in game: a whole variable and an element, `E` reading the variable
//! through the group. A value that names one player, and the value of a
//! `Modify`, were not read; they are taken to be worked out again too.

use overrust_catalog::{ActionId, Ty, catalog};
use overrust_syntax::FxHashMap;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt, VarScope};
use std::collections::HashSet;
use std::sync::OnceLock;

/// What the source says of the targets of player assignments.
#[derive(Default)]
pub struct Targets {
    /// One player, by its type.
    one: HashSet<ExprId>,
    /// Perhaps several, somewhere in the program: never `one`.
    several: HashSet<ExprId>,
}

impl Targets {
    pub(crate) fn new(one: HashSet<ExprId>, several: HashSet<ExprId>) -> Targets {
        Targets { one, several }
    }

    /// Whether `e` is known to be one player. An expression the source did
    /// not assign to, or a pass made since, is not.
    pub(crate) fn one(&self, e: ExprId) -> bool {
        self.one.contains(&e) && !self.several.contains(&e)
    }

    /// `now` stands where `was` did, with a variable replaced by its value.
    /// The value may be written to elsewhere under a name that says less of
    /// it, so what is not known here is known nowhere.
    pub(crate) fn renamed(&mut self, was: ExprId, now: ExprId) {
        if self.one(was) {
            self.one.insert(now);
        } else {
            self.several.insert(now);
        }
    }

    /// What folding made of each target says the same of it: `gs[0]` is
    /// `First Of(gs)` after.
    pub(crate) fn folded(&mut self, folds: &FxHashMap<ExprId, ExprId>) {
        for set in [&mut self.one, &mut self.several] {
            let now: Vec<ExprId> = set.iter().filter_map(|e| folds.get(e).copied()).collect();
            set.extend(now);
        }
    }
}

fn writes() -> &'static [ActionId; 4] {
    static W: OnceLock<[ActionId; 4]> = OnceLock::new();
    W.get_or_init(|| {
        [
            "set_player_var",
            "set_player_var_at_index",
            "modify_player_var",
            "modify_player_var_at_index",
        ]
        .map(|n| {
            catalog()
                .action_by_ident(n)
                .unwrap_or_else(|| panic!("action {n}"))
        })
    })
}

/// The players and the variable `s` assigns to, if it assigns to a player
/// variable.
pub(crate) fn target(p: &Program, s: &Stmt) -> Option<(ExprId, u16)> {
    let Stmt::Action { id, args, .. } = s else {
        return None;
    };
    if !writes().contains(id) {
        return None;
    }
    match p.expr(*args.get(1)?) {
        Expr::VarRef(VarScope::Player, v) => Some((args[0], v.0)),
        _ => None,
    }
}

/// Whether `e` is a value of the game that is one player (`Event Player`,
/// `Host Player`), not a variable or an array, which may hold several.
pub(crate) fn one_by_kind(p: &Program, e: ExprId) -> bool {
    matches!(p.expr(e), Expr::Value(v, _) if catalog().value(*v).ret == Ty::PLAYER)
}

/// The variable `s` writes to what may be several players: a value that
/// reads it must not be moved into `s`. `one`: whether an expression is
/// otherwise known to be one player.
pub(crate) fn rereads(p: &Program, s: &Stmt, one: impl Fn(ExprId) -> bool) -> Option<u16> {
    target(p, s)
        .filter(|&(who, _)| !one_by_kind(p, who) && !one(who))
        .map(|(_, v)| v)
}
