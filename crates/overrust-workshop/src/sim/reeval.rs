//! What the re-evaluation option of a creation action (`Create HUD Text`,
//! `Create Effect`, ...) changes that a player can see.
//!
//! The option names the parts of the entity the game keeps evaluating
//! after creating it (`Visible To and String`). A part whose arguments are
//! constant shows the same whether or not it is re-evaluated: that is the
//! assumption check A25 measures, and the `reevaluation` optimisation (O8)
//! drops such parts. The simulator does not show entities over time; it
//! records each creation with its arguments as evaluated once. So that a
//! comparison sees what a player would, a creation's effect carries the
//! parts it re-evaluates *that can change* (the option's parts less those
//! whose arguments are all constant), and two creations are compared on
//! that set rather than on the option's literal value.
//!
//! The part of each option and the parameters it covers are read from the
//! option's Workshop names. Where the game's own documentation is vague a
//! part is taken to cover every parameter it might (a `Position` part
//! covers an in-world text's scale too), so that a part is called constant
//! only when everything it could re-evaluate is.

use super::value::Value;
use crate::ir::{Expr, ExprId, Program};
use overrust_catalog::{ActionId, Tags, catalog};
use std::sync::OnceLock;

/// The parts of re-evaluation options, as bits.
pub const VISIBLE_TO: u32 = 1;
pub const STRING: u32 = 2;
pub const COLOR: u32 = 4;
pub const SORT_ORDER: u32 = 8;
pub const POSITION: u32 = 16;
pub const RADIUS: u32 = 32;
pub const VALUES: u32 = 64;

/// Workshop spelling of each part, longest first where one starts another.
const PARTS: &[(&str, u32)] = &[
    ("Visible To", VISIBLE_TO),
    ("Sort Order", SORT_ORDER),
    ("Position", POSITION),
    ("String", STRING),
    ("Color", COLOR),
    ("Values", VALUES),
    ("Radius", RADIUS),
];

/// Creation actions with a re-evaluation option: the action, its
/// `reevaluation` parameter, and the parameters each part covers.
/// A part and the parameters it covers.
type Cover = (u32, &'static [usize]);

const CREATIONS: &[(&str, usize, &[Cover])] = &[
    (
        "create_hud_text",
        9,
        &[
            (VISIBLE_TO, &[0]),
            (STRING, &[1, 2, 3]),
            (SORT_ORDER, &[5]),
            (COLOR, &[6, 7, 8]),
        ],
    ),
    (
        "create_in_world_text",
        5,
        &[
            (VISIBLE_TO, &[0]),
            (STRING, &[1]),
            (POSITION, &[2, 3]),
            (COLOR, &[6]),
        ],
    ),
    (
        "create_progress_bar_hud_text",
        7,
        &[(VISIBLE_TO, &[0]), (VALUES, &[1, 2, 4]), (COLOR, &[5, 6])],
    ),
    (
        "create_progress_bar_in_world_text",
        8,
        &[
            (VISIBLE_TO, &[0]),
            (VALUES, &[1, 2]),
            (POSITION, &[3, 4]),
            (COLOR, &[6, 7]),
        ],
    ),
    (
        "create_icon",
        3,
        &[(VISIBLE_TO, &[0]), (POSITION, &[1]), (COLOR, &[4])],
    ),
    (
        "create_effect",
        5,
        &[
            (VISIBLE_TO, &[0]),
            (COLOR, &[2]),
            (POSITION, &[3]),
            (RADIUS, &[4]),
        ],
    ),
    (
        // A beam has no radius: its `Radius` part goes with its positions.
        "create_beam_effect",
        5,
        &[
            (VISIBLE_TO, &[0]),
            (POSITION, &[2, 3]),
            (RADIUS, &[2, 3]),
            (COLOR, &[4]),
        ],
    ),
];

/// A creation action's re-evaluation: its `reevaluation` parameter and the
/// parameters each part covers.
#[derive(Clone, Copy, Debug)]
pub struct Creation {
    pub param: usize,
    pub parts: &'static [Cover],
}

fn table() -> &'static [Option<Creation>] {
    static T: OnceLock<Vec<Option<Creation>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![None; c.actions.len()];
        for &(ident, param, parts) in CREATIONS {
            let id = c.must_action(ident);
            debug_assert_eq!(c.action(id).params[param].name, "reevaluation");
            t[usize::from(id.0)] = Some(Creation { param, parts });
        }
        t
    })
}

/// The re-evaluation of creation action `id`, if it has one.
pub fn creation(id: ActionId) -> Option<Creation> {
    table().get(usize::from(id.0)).copied().flatten()
}

/// The parameters of creation action `id` that parts `bits` cover, in
/// order, each once.
pub(crate) fn params(id: ActionId, bits: u32) -> Vec<usize> {
    let mut out: Vec<usize> = creation(id)
        .map(|c| {
            c.parts
                .iter()
                .filter(|(bit, _)| bits & bit != 0)
                .flat_map(|(_, ps)| ps.iter().copied())
                .collect()
        })
        .unwrap_or_default();
    out.sort_unstable();
    out.dedup();
    out
}

/// The parts a re-evaluation option names, from its Workshop spelling
/// (`Visible To Sort Order and String`); `None` for a spelling with a part
/// not known here.
pub fn parts(wname: &str) -> Option<u32> {
    if wname == "None" {
        return Some(0);
    }
    let mut rest = wname.trim();
    let mut bits = 0;
    while !rest.is_empty() {
        let (name, bit) = PARTS.iter().find(|(n, _)| rest.starts_with(n))?;
        bits |= bit;
        rest = rest[name.len()..].trim_start();
        rest = rest.strip_prefix("and ").unwrap_or(rest).trim_start();
    }
    Some(bits)
}

/// Whether an argument is constant: the same value whenever and for
/// whomever it is evaluated. Literals, and values the catalog marks pure
/// (`const`) that read no context, of constant arguments.
fn constant(prog: &Program, e: ExprId) -> bool {
    match prog.expr(e) {
        Expr::Num(_) | Expr::Text(_) | Expr::Literal(..) => true,
        Expr::Value(v, args) => {
            let tags = catalog().value(*v).tags;
            tags.has(Tags::CONST) && !tags.has(Tags::CTX) && args.iter().all(|&a| constant(prog, a))
        }
        _ => false,
    }
}

/// For a creation, its `reevaluation` parameter and the parts of `option`
/// that can change what is seen: those not all of whose arguments are
/// constant. A missing argument counts as one that can change.
pub(crate) fn seen(
    prog: &Program,
    id: ActionId,
    args: &[ExprId],
    option: &Value,
) -> Option<(usize, u32)> {
    let c = creation(id)?;
    let Value::Enum(e, k) = option else {
        return None;
    };
    let wname = catalog().enum_(*e).variants.get(usize::from(*k))?.wname;
    let named = parts(wname)?;
    let mut bits = 0;
    for &(bit, params) in c.parts {
        let fixed = params
            .iter()
            .all(|&i| args.get(i).is_some_and(|&a| constant(prog, a)));
        if named & bit != 0 && !fixed {
            bits |= bit;
        }
    }
    Some((c.param, bits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_of_every_creation_is_read() {
        let c = catalog();
        for &(ident, param, cover) in CREATIONS {
            let f = c.action(c.must_action(ident));
            assert_eq!(f.params[param].name, "reevaluation", "{ident}");
            let overrust_catalog::BaseTy::Literal(en) = f.params[param].ty.base else {
                panic!("{ident}: the option is not an enum");
            };
            let e = c.enum_(en);
            let known: u32 = cover.iter().map(|p| p.0).fold(0, |a, b| a | b);
            for v in &e.variants {
                let bits = parts(v.wname).unwrap_or_else(|| panic!("{ident}: {}", v.wname));
                assert_eq!(
                    bits & !known,
                    0,
                    "{ident}: {} names a part it has not",
                    v.wname
                );
            }
        }
        assert_eq!(
            parts("Visible To Sort Order String and Color"),
            Some(VISIBLE_TO | SORT_ORDER | STRING | COLOR)
        );
        assert_eq!(parts("None"), Some(0));
        assert_eq!(parts("Direction and Turn Rate"), None);
    }

    /// Each part covers the parameters the Workshop names for it, read
    /// from the catalog's parameter names rather than from this table: a
    /// wrong index here would otherwise pass the simulator, which uses the
    /// same table. Where a part covers more than its own name (an in-world
    /// text's scale, a progress bar's sort order, a beam's radius), the
    /// extra parameter is listed: covering more only keeps re-evaluation.
    #[test]
    fn each_part_covers_the_parameters_named_for_it() {
        let c = catalog();
        let names = |ident: &str| -> Vec<&str> {
            let f = c.action(c.must_action(ident));
            f.params.iter().map(|p| p.name).collect()
        };
        let mut seen = Vec::new();
        for &(ident, _, cover) in CREATIONS {
            let n = names(ident);
            for &(part, idx) in cover {
                for &i in idx {
                    let name = n[i];
                    let ok = match part {
                        VISIBLE_TO => name == "visible_to",
                        STRING => ["header", "subheader", "text", "string"]
                            .iter()
                            .any(|k| name.contains(k)),
                        SORT_ORDER => name == "sort_order",
                        COLOR => name.contains("color"),
                        POSITION => ["position", "scale", "start", "end"]
                            .iter()
                            .any(|k| name.contains(k)),
                        RADIUS => name == "radius" || ident == "create_beam_effect",
                        VALUES => {
                            name.contains("value")
                                || name.contains("percent")
                                || name.contains("text")
                                || name == "sort_order"
                        }
                        _ => false,
                    };
                    assert!(
                        ok,
                        "{ident}: part {part} covers parameter {i} `{name}`: {n:?}"
                    );
                    seen.push(format!("{ident} {part} {name}"));
                }
            }
            // Every colour, position and visibility parameter is covered.
            for (i, name) in n.iter().enumerate() {
                if name.contains("color") || *name == "visible_to" || name.contains("position") {
                    assert!(
                        cover.iter().any(|(_, idx)| idx.contains(&i)),
                        "{ident}: `{name}` ({i}) is covered by no part"
                    );
                }
            }
        }
        assert!(!seen.is_empty());
    }
}
