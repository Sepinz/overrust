//! Other spellings of a built-in function, for "did you mean": a program
//! written from the Workshop's menus or from OverPy uses `Teleport` or
//! `getAllPlayers`, and the name here is `teleport` or `all_players`.

use crate::overpy::names::{Elem, names};
use overrust_catalog::Catalog;
use overrust_syntax::diag::suggest;
use std::sync::OnceLock;

/// A name without case, spaces or underscores: `Get All Players`,
/// `getAllPlayers` and `get_all_players` read alike.
pub(crate) fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '_' && !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

type Spellings = Vec<(String, &'static str)>;

/// Every Workshop and OverPy spelling of the functions a call of this kind
/// may name (values only unless `stmt`), squashed, with the function's name.
/// Built once: a program may have many unknown names.
fn spellings(cat: &Catalog, stmt: bool) -> &'static Spellings {
    static T: OnceLock<[Spellings; 2]> = OnceLock::new();
    let t = T.get_or_init(|| [build(cat, false), build(cat, true)]);
    &t[usize::from(stmt)]
}

fn build(cat: &Catalog, stmt: bool) -> Spellings {
    let mut out: Spellings = Vec::new();
    let funcs = cat
        .values
        .iter()
        .chain(cat.actions.iter().filter(|_| stmt))
        .map(|f| (squash(f.wname), f.ident));
    out.extend(funcs);
    for (opy, list) in &names().free {
        for f in list {
            let ident = match f.elem {
                Elem::Value(v) => cat.value(v).ident,
                Elem::Action(a) if stmt => cat.action(a).ident,
                Elem::Action(_) => continue,
            };
            out.push((squash(opy), ident));
        }
    }
    out
}

/// Another name of a built-in function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    /// How it is written: `AllPlayers` (the Workshop's name without its
    /// spaces) or `getAllPlayers` (OverPy's).
    pub name: String,
    /// The function's name here.
    pub ident: &'static str,
    /// Where the name is from: `Workshop` or `OverPy`.
    pub source: &'static str,
}

/// The aliases of every built-in function, sorted by name without regard to
/// case, for completion.
pub fn aliases(cat: &Catalog) -> &'static [Alias] {
    static T: OnceLock<Vec<Alias>> = OnceLock::new();
    T.get_or_init(|| {
        let mut out = Vec::new();
        for f in cat.values.iter().chain(&cat.actions) {
            let name: String = f.wname.chars().filter(|c| !c.is_whitespace()).collect();
            if !name.eq_ignore_ascii_case(f.ident) && name.chars().all(|c| c.is_alphanumeric()) {
                out.push(Alias {
                    name,
                    ident: f.ident,
                    source: "Workshop",
                });
            }
        }
        for (opy, list) in &names().free {
            for f in list {
                let ident = match f.elem {
                    Elem::Value(v) => cat.value(v).ident,
                    Elem::Action(a) => cat.action(a).ident,
                };
                if !opy.eq_ignore_ascii_case(ident) && opy.chars().all(|c| c.is_alphanumeric()) {
                    out.push(Alias {
                        name: (*opy).to_string(),
                        ident,
                        source: "OverPy",
                    });
                }
            }
        }
        out.sort_by_cached_key(|a| (a.name.to_ascii_lowercase(), a.name.clone(), a.ident));
        out.dedup();
        out
    })
}

/// The function whose Workshop or OverPy spelling reads like `name`.
/// Several may (an action and a value of one name, or an OverPy name that
/// means another): the smallest function name is the answer every run,
/// whatever order the tables are walked in.
pub(crate) fn alias_of_exact(cat: &Catalog, name: &str, stmt: bool) -> Option<&'static str> {
    let want = squash(name);
    spellings(cat, stmt)
        .iter()
        .filter(|(s, _)| *s == want)
        .map(|(_, i)| *i)
        .min()
}

/// The function whose Workshop or OverPy spelling is nearest to `name`.
pub(crate) fn alias_of(cat: &Catalog, name: &str, stmt: bool) -> Option<&'static str> {
    let want = squash(name);
    let all = spellings(cat, stmt);
    let near = suggest(&want, all.iter().map(|(s, _)| s.as_str()))?;
    all.iter().filter(|(s, _)| s == near).map(|(_, i)| *i).min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_catalog::catalog;

    #[test]
    fn squashing_reads_the_three_spellings_alike() {
        assert_eq!(squash("Get All Players"), "getallplayers");
        assert_eq!(squash("getAllPlayers"), "getallplayers");
        assert_eq!(squash("get_all_players"), "getallplayers");
    }

    #[test]
    fn the_alias_list_has_both_sources() {
        let list = aliases(catalog());
        let has = |n: &str, i: &str, s: &str| {
            list.iter()
                .any(|a| a.name == n && a.ident == i && a.source == s)
        };
        assert!(has("getAllPlayers", "all_players", "OverPy"));
        assert!(has("AllPlayers", "all_players", "Workshop"));
        // A name that differs from the function's only by case adds nothing.
        assert!(!list.iter().any(|a| a.name.eq_ignore_ascii_case(a.ident)));
        assert!(
            list.windows(2)
                .all(|w| w[0].name.to_ascii_lowercase() <= w[1].name.to_ascii_lowercase())
        );
    }

    #[test]
    fn workshop_and_overpy_names_find_the_function() {
        let c = catalog();
        // The Workshop's own name, spelled as an identifier.
        assert_eq!(alias_of_exact(c, "AllPlayers", false), Some("all_players"));
        assert_eq!(alias_of_exact(c, "Teleport", true), Some("teleport"));
        // OverPy's name.
        assert_eq!(
            alias_of_exact(c, "getAllPlayers", false),
            Some("all_players")
        );
        // Near miss of an OverPy name.
        assert_eq!(alias_of(c, "getAllPlayrs", false), Some("all_players"));
        // An action is no answer where a value is wanted.
        assert_ne!(alias_of(c, "wait", false), Some("wait"));
    }
}
