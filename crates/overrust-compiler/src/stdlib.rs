//! The standard library: OverRust modules built into the compiler, so they
//! work offline and in the browser and always match the compiler reading
//! them. A module is loaded only when a program mentions it
//! (`use std::math::clamp;` or `std::math::clamp(x, 0, 1)`), and like any
//! package it costs nothing the program does not reach.

use overrust_syntax::ast::{Ast, ExprKind, ItemKind};
use overrust_syntax::{Interner, Span};

/// Every module: its name and its source.
pub const MODULES: &[(&str, &str)] = &[
    ("array", include_str!("../std/array.ovr")),
    ("entity", include_str!("../std/entity.ovr")),
    ("hud", include_str!("../std/hud.ovr")),
    ("math", include_str!("../std/math.ovr")),
    ("modifiers", include_str!("../std/modifiers.ovr")),
    ("players", include_str!("../std/players.ovr")),
    ("round", include_str!("../std/round.ovr")),
    ("stats", include_str!("../std/stats.ovr")),
    ("timer", include_str!("../std/timer.ovr")),
    ("ui", include_str!("../std/ui.ovr")),
    ("vec", include_str!("../std/vec.ovr")),
    ("zone", include_str!("../std/zone.ovr")),
];

/// The source of `std::name`.
pub fn source(name: &str) -> Option<&'static str> {
    MODULES.iter().find(|(m, _)| *m == name).map(|(_, s)| *s)
}

/// Standard modules named by `use std::m` or a path `std::m::x` in the
/// items from `from` on, and in every expression `read` takes.
pub fn mentioned(
    ast: &Ast,
    int: &Interner,
    from: usize,
    read: impl Fn(Span) -> bool,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut note = |first: &str, second: Option<&str>| {
        if first == "std"
            && let Some(m) = second
            && !out.iter().any(|o| o == m)
        {
            out.push(m.to_string());
        }
    };
    for it in &ast.items[from.min(ast.items.len())..] {
        if let ItemKind::Use(u) = &it.kind {
            note(
                int.resolve(u.path[0].sym),
                u.path.get(1).map(|s| int.resolve(s.sym)),
            );
        }
    }
    for e in &ast.exprs {
        if let ExprKind::Path(segs) = &e.kind
            && read(e.span)
        {
            note(
                int.resolve(segs[0].sym),
                segs.get(1).map(|s| int.resolve(s.sym)),
            );
        }
    }
    out
}
