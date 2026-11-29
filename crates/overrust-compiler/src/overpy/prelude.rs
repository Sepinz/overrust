//! OverPy's built-in helper functions that are not Workshop elements,
//! written as OverPy macros. Each is our own text, written from OverPy's
//! documentation (its README's "Other functions") and the Workshop code
//! OverPy 9.7 produces for a call (`bench/opy_eval.js`), so that a call
//! compiles to the same elements; `bench/opy_snippets.py` checks this.
//! User macros of the same name win.
//!
//! Three documented helpers are not here: `debug`, `arrayToString`
//! and `buttonToString` are debugging aids whose output
//! OverPy builds from long element chains of its own design. They are
//! refused with a diagnostic (E0971) instead of being approximated.

use super::ast::Item;
use super::lex::{Mode, lex};
use super::parse::parse;
use overrust_syntax::Diagnostics;

const MACROS: &[&str] = &[
    "macro getRealPlayersInRadius(position, radius, team=Team.ALL, los=LosCheck.OFF): \
     [p for p in getPlayersInRadius(position, radius, team, los) if p.isAlive() and p.hasSpawned()]",
    "macro getRealClosestPlayer(position, team=Team.ALL): \
     sorted([p for p in getLivingPlayers(team) if p.hasSpawned()], lambda p: distance(p, position))[0]",
    "macro Player.getRealPlayerClosestToReticle(team=Team.ALL): \
     sorted([p for p in getLivingPlayers(team) if p.hasSpawned() and p != self], \
     lambda p: angleBetweenVectors(self.getFacingDirection(), p - self.getEyePosition()))[0]",
    // The hero an Echo is duplicating, else the player's own.
    "macro Player.getEffectiveHero(): self.getHeroOfDuplication()[0] or self.getHero()[0]",
    // -1, 0 or 1: the product overflows to ±infinity for any non-zero
    // number, and dividing back gives ±(a large constant) / 10 (OverPy's
    // own construction, reproduced so the elements are the same).
    "macro getSign(value): value * 999999999999 * 999999999999 / 999999999999 / 10",
    // Is the sphere at `center` of `radius` within the cone from `start`
    // along `direction`?
    "macro lineIntersectsSphere(start, direction, center, radius): \
     angleBetweenVectors(start, direction) <= asinDeg(radius / distance(start, center))",
    "macro Array.reverse(): sorted(self, lambda e, i: -1 * i)",
    "macro Array.unique(): [e for e in self.filter(lambda e, i: self.index(e) == i)]",
    "macro timeToString(time): \
     \"{}:{}:{}\".format(floor(time / 3600), (time % 3600 / 60 + 100).substring(true, 2), \
     (time % 60 + 100).substring(true, 9999))",
    // ln(x) ≈ n (x^(1/n) - 1) for a large n.
    "macro log(value): 10000 * (value ** 0.0001 - 1)",
    // HSL to RGB: channel n is l - a max(-1, min(k - 3, 9 - k, 1)) with
    // k = (n + h / 30) mod 12 and a = s min(l, 1 - l).
    "macro hsl(h, s, l, a=255): rgb(\
     (l - s * min(l, 1 - l) * max(min(min((0 + h / 30) % 12 - 3, 9 - (0 + h / 30) % 12), 1), -1)) * 255, \
     (l - s * min(l, 1 - l) * max(min(min((8 + h / 30) % 12 - 3, 9 - (8 + h / 30) % 12), 1), -1)) * 255, \
     (l - s * min(l, 1 - l) * max(min(min((4 + h / 30) % 12 - 3, 9 - (4 + h / 30) % 12), 1), -1)) * 255, \
     a)",
    "macro rgba(r, g, b, a): rgb(r, g, b, a)",
    // Documented as `Opposite Team Of(Team Of(p))`; OverPy 9.7 itself
    // fails on the method form (observed: "Unknown function '$self'").
    "macro Player.getOppositeTeam(): getOppositeTeam(self.getTeam())",
];

/// OverPy's documented helpers this front end refuses (see above).
pub const UNSUPPORTED: &[(&str, &str)] = &[
    (
        "debug",
        "show the value with `hudText(getAllPlayers(), \"{}\".format(value))`",
    ),
    (
        "arrayToString",
        "format the elements you need, e.g. `\"{}, {}\".format(a[0], a[1])`",
    ),
    ("buttonToString", "use `inputBindingString(button)`"),
];

/// `print(value)`: a HUD text on the left, padded with em spaces (125
/// before the placeholder, 45 in the subheader), as OverPy 9.7 writes it
/// (observed).
fn print_macro() -> String {
    let em = |n| "\u{2003}".repeat(n);
    format!(
        "macro print(value): hudText(getAllPlayers(), value, \"{}{{0}}\".format(\"{}\"), null, \
         HudPosition.LEFT, -9999, Color.ORANGE, null, null, HudReeval.VISIBILITY_AND_STRING, \
         SpecVisibility.DEFAULT)",
        em(125),
        em(45)
    )
}

fn sources() -> Vec<String> {
    let mut v: Vec<String> = MACROS.iter().map(|s| s.to_string()).collect();
    v.push(print_macro());
    v
}

/// The prelude macros.
pub fn macros() -> Vec<Item> {
    // The prelude is fixed text: any diagnostic here is a bug, caught by
    // the test below.
    let mut d = Diagnostics::default();
    sources()
        .iter()
        .flat_map(|src| parse(&lex(src, 0, Mode::File, &mut d), &mut d))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prelude_parses() {
        let mut d = Diagnostics::default();
        let all = sources();
        for src in &all {
            let items = parse(&lex(src, 0, Mode::File, &mut d), &mut d);
            assert_eq!(items.len(), 1, "{src}");
        }
        assert!(!d.has_errors(), "{d:?}");
        assert_eq!(macros().len(), all.len());
    }
}
