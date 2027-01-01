//! Each hero's health pools, as the game showed them: `verify/heroes.ow`
//! (sitting row 2g, 2026-12-09, build 2.26.0.0 - 135905.1) read `Max
//! Health` and the health, armour and shield pools of all 55 heroes. The
//! table is `verify/heroes-observed.txt`, read here as data.
//!
//! What it settles: a player's maximum health is their hero's (the three
//! pools add up to it for every hero), and `Max Health Of Type` is the
//! hero's pool, scaled with `Set Max Health`. What it does not settle:
//! armour's damage reduction and the order in which damage takes the
//! pools. The simulator takes damage and healing from the total
//! (`fidelity::HEALTH_POOLS`).

use overrust_catalog::catalog;
use std::sync::OnceLock;

/// The observations, one line per hero: `hero | max | health | armour |
/// shields`.
const OBSERVED: &str = include_str!("../../../../verify/heroes-observed.txt");

/// The health, armour and shields of a hero without a reading (none, as
/// all 55 were read; a hero the catalog gains later): one 200-point pool.
pub(crate) const UNREAD: [f64; 3] = [200.0, 0.0, 0.0];

/// Health, armour and shields of each hero, by variant of the catalog's
/// `Hero` enum; `None` where no reading names it.
fn table() -> &'static [Option<[f64; 3]>] {
    static T: OnceLock<Vec<Option<[f64; 3]>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let hero = c.enum_by_name("Hero").expect("the catalog has a Hero enum");
        let variants = &c.enum_(hero).variants;
        let mut t = vec![None; variants.len()];
        for line in OBSERVED.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('|').map(str::trim).collect();
            let [name, max, health, armour, shields] = f[..] else {
                continue;
            };
            let num = |s: &str| s.parse::<f64>().ok();
            let (Some(max), Some(h), Some(a), Some(s)) =
                (num(max), num(health), num(armour), num(shields))
            else {
                continue;
            };
            debug_assert_eq!(h + a + s, max, "{name}: the pools do not add up");
            if let Some(k) = variants.iter().position(|v| v.wname == name) {
                t[k] = Some([h, a, s]);
            }
        }
        t
    })
}

/// The health, armour and shields of hero variant `hero`, and whether a
/// reading gave them.
pub(crate) fn pools(hero: u16) -> ([f64; 3], bool) {
    match table().get(usize::from(hero)).copied().flatten() {
        Some(p) => (p, true),
        None => (UNREAD, false),
    }
}

/// The variant of the hero the Workshop calls `name`.
pub(crate) fn variant_named(name: &str) -> Option<u16> {
    let c = catalog();
    let hero = c.enum_by_name("Hero")?;
    let k = c
        .enum_(hero)
        .variants
        .iter()
        .position(|v| v.wname == name)?;
    u16::try_from(k).ok()
}

/// The maximum health of hero variant `hero`: its three pools.
pub(crate) fn max_health(hero: u16) -> f64 {
    pools(hero).0.iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hero_of_the_catalog_has_a_reading() {
        let c = catalog();
        let hero = c.enum_by_name("Hero").unwrap();
        let variants = &c.enum_(hero).variants;
        let missing: Vec<&str> = (0..variants.len())
            .filter(|&k| !pools(k as u16).1)
            .map(|k| variants[k].wname)
            .collect();
        assert!(missing.is_empty(), "no reading: {missing:?}");
    }

    #[test]
    fn some_readings() {
        let c = catalog();
        let hero = c.enum_by_name("Hero").unwrap();
        let k = |name: &str| {
            c.enum_(hero)
                .variants
                .iter()
                .position(|v| v.wname == name)
                .unwrap() as u16
        };
        assert_eq!(pools(k("Ana")).0, [250.0, 0.0, 0.0]);
        assert_eq!(pools(k("Wrecking Ball")).0, [300.0, 125.0, 150.0]);
        assert_eq!(max_health(k("Roadhog")), 600.0);
        assert_eq!(max_health(k("Tracer")), 175.0);
        assert_eq!(pools(u16::MAX), (UNREAD, false));
    }
}
