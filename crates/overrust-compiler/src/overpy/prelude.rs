//! OverPy's built-in helper functions that are not Workshop elements,
//! written as OverPy macros. Each is our own text, written from the
//! Workshop code OverPy 9.7 produces for it (`bench/opy_eval.js`), so a
//! call compiles to the same elements. User macros of the same name win.

use super::ast::{Expr, Item};
use super::lex::{Mode, lex};
use super::parse::{parse, parse_expr};
use overrust_syntax::Diagnostics;

/// (macro source, defaults of its trailing parameters).
const MACROS: &[(&str, &[&str])] = &[
    (
        "macro getRealPlayersInRadius(position, radius, team, los): \
         [p for p in getPlayersInRadius(position, radius, team, los) if p.isAlive() and p.hasSpawned()]",
        &["Team.ALL", "LosCheck.OFF"],
    ),
    (
        "macro getRealClosestPlayer(position, team): \
         sorted([p for p in getLivingPlayers(team) if p.hasSpawned()], lambda p: distance(p, position))[0]",
        &["Team.ALL"],
    ),
    (
        "macro Player.getRealPlayerClosestToReticle(team): \
         sorted([p for p in getLivingPlayers(team) if p.hasSpawned() and p != self], \
         lambda p: angleBetweenVectors(self.getFacingDirection(), p - self.getEyePosition()))[0]",
        &["Team.ALL"],
    ),
];

/// The prelude macros, with the default argument of each trailing
/// parameter.
pub fn macros() -> Vec<(Item, Vec<Expr>)> {
    // The prelude is fixed text: any diagnostic here is a bug, caught by
    // the test below.
    let mut d = Diagnostics::default();
    MACROS
        .iter()
        .flat_map(|(src, defaults)| {
            let toks = lex(src, 0, Mode::File, &mut d);
            let defaults: Vec<Expr> = defaults
                .iter()
                .filter_map(|t| parse_expr(&lex(t, 0, Mode::Define, &mut d), &mut d))
                .collect();
            parse(&toks, &mut d)
                .into_iter()
                .map(move |it| (it, defaults.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prelude_parses() {
        let mut d = Diagnostics::default();
        for (src, defaults) in MACROS {
            let toks = lex(src, 0, Mode::File, &mut d);
            let items = parse(&toks, &mut d);
            assert_eq!(items.len(), 1, "{src}");
            for t in *defaults {
                assert!(
                    parse_expr(&lex(t, 0, Mode::Define, &mut d), &mut d).is_some(),
                    "{t}"
                );
            }
        }
        assert!(!d.has_errors(), "{d:?}");
        assert_eq!(macros().len(), MACROS.len());
    }
}
