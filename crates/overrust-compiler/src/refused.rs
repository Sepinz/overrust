//! Arguments the game refuses though their type fits: checked for every
//! front end that lowers a catalog call (OverRust and OverPy alike).

use overrust_catalog::{Catalog, Func};
use overrust_syntax::{Diagnostic, Span};
use overrust_workshop::ExprId;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::Expr;

/// The hero statistics: Player Stat refused each of them (sitting
/// 2026-12-06, row 2h), and Player Hero Stat reads them.
pub const HERO_STATISTICS: &[&str] = &[
    "Healing Received",
    "Melee Final Blows",
    "Self Healing",
    "Shots Fired",
    "Shots Hit",
    "Shots Missed",
    "Critical Hits",
    "Critical Hit Accuracy",
    "Scoped Accuracy",
    "Scoped Critical Hit Accuracy",
    "Scoped Critical Hit Kills",
    "Scoped Critical Hits",
    "Scoped Hits",
    "Scoped Shots",
];

/// The arguments of one call, in catalog order, and which were written.
pub struct Args<'a> {
    pub exprs: &'a [ExprId],
    /// Whether each argument was written in the source; empty when all
    /// were. OverPy fills a left-out argument with OverPy's own default,
    /// which is not checked: it is OverPy's choice, not the program's.
    pub given: &'a [bool],
}

/// The error for a call of `f` that the game refuses, if any. Only a
/// literal constant is checked: one held in a variable is not known here.
pub fn refused(
    cat: &Catalog,
    b: &Builder,
    f: &Func,
    args: Args<'_>,
    span: Span,
) -> Option<Diagnostic> {
    explosion_sound(cat, b, f, &args, span).or_else(|| player_stat(cat, b, f, &args, span))
}

/// The constant at parameter `name`, as its enum and variant.
fn literal<'c>(
    cat: &'c Catalog,
    b: &Builder,
    f: &Func,
    args: &Args<'_>,
    name: &str,
) -> Option<(&'c str, overrust_catalog::EnumId, u16)> {
    let k = f.params.iter().position(|p| p.name == name)?;
    if args.given.get(k) == Some(&false) {
        return None;
    }
    let &Expr::Literal(e, v) = b.get(*args.exprs.get(k)?) else {
        return None;
    };
    Some((cat.enum_(e).variants.get(usize::from(v))?.wname, e, v))
}

/// A projectile's explosion sound must be one the game took: the three
/// plain explosion sounds, or a hero sound of the Explosion Sounds
/// extension.
fn explosion_sound(
    cat: &Catalog,
    b: &Builder,
    f: &Func,
    args: &Args<'_>,
    span: Span,
) -> Option<Diagnostic> {
    if !matches!(f.ident, "create_projectile" | "create_homing_projectile") {
        return None;
    }
    let (w, e, v) = literal(cat, b, f, args, "explosion_sound_effect")?;
    let plain = matches!(
        w,
        "Explosion Sound" | "Ring Explosion Sound" | "Buff Explosion Sound"
    );
    if plain || cat.extension_of(e, v) == Some("Explosion Sounds") {
        return None;
    }
    Some(
        Diagnostic::error(
            "E0494",
            format!("`{w}` is not an explosion sound: the game refuses it as a projectile's sound"),
            span,
        )
        .with_help(
            "use `PlayEffect::ExplosionSound`, `RingExplosionSound`, `BuffExplosionSound`, \
             or a hero sound of the Explosion Sounds extension",
        ),
    )
}

/// Player Stat takes only the player statistics.
fn player_stat(
    cat: &Catalog,
    b: &Builder,
    f: &Func,
    args: &Args<'_>,
    span: Span,
) -> Option<Diagnostic> {
    if f.ident != "player_stat" {
        return None;
    }
    let (w, _, _) = literal(cat, b, f, args, "stat")?;
    if !HERO_STATISTICS.contains(&w) {
        return None;
    }
    Some(
        Diagnostic::error(
            "E0495",
            format!("`{w}` is a hero statistic: the game refuses it in `player_stat`"),
            span,
        )
        .with_help("read it for one hero: `player_hero_stat(player, hero, Statistic::..)`"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_catalog::catalog;

    #[test]
    fn hero_statistics_are_statistics() {
        let c = catalog();
        let e = c.enum_(c.enum_by_name("Statistic").unwrap());
        for w in HERO_STATISTICS {
            assert!(e.variants.iter().any(|v| v.wname == *w), "{w}");
        }
    }
}
