//! The Workshop element catalog.
//!
//! The `.def` files in `/catalog` are embedded into the binary and parsed on
//! first use (a few hundred microseconds; every string is a zero-copy slice of
//! the embedded text). See `catalog/FORMAT.md` for the file format.

pub mod locale;
pub mod locale_settings;
mod parse;
pub mod probe;
mod ty;

pub use parse::{CatalogError, parse_catalog};
pub use ty::{BaseTy, Ty};

use overrust_syntax::FxHashMap;
use std::sync::OnceLock;

/// Tag bits on actions and values.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Tags(pub u8);

impl Tags {
    pub const FLOW: u8 = 1;
    pub const EXT: u8 = 2;
    pub const DEPRECATED: u8 = 4;
    pub const CTX: u8 = 8;
    pub const CONST: u8 = 16;
    pub const VARIADIC: u8 = 32;
    /// Every argument must be written as a literal (Workshop settings):
    /// no pass may replace one by a variable or other expression.
    pub const LITERAL: u8 = 64;
    /// Not an element of the game: a value only tests may use, answered
    /// by the simulator (`catalog/testing.def`). No language table names
    /// it, and the game refuses text that holds one.
    pub const TEST: u8 = 128;
    #[inline]
    pub fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: &'static str,
    pub ty: Ty,
    /// Default value as Workshop text, exactly as the in-game editor inserts it.
    pub default: Option<&'static str>,
}

/// An action or value.
#[derive(Clone, Debug)]
pub struct Func {
    pub ident: &'static str,
    pub wname: &'static str,
    /// `Ty::VOID` for actions.
    pub ret: Ty,
    pub params: Vec<Param>,
    pub tags: Tags,
    /// Line in the `.def` file, for diagnostics.
    pub line: u32,
}

impl Func {
    /// True for an action that keeps evaluating its arguments after it
    /// runs: anything with a `reevaluation` parameter, every `Create ...`
    /// (but `Create Dummy Bot`), `Chase ...` and `Start ...` (but
    /// `Start Rule`). Moving or merging an argument of one of these
    /// changes what it reads on later ticks.
    pub fn reevaluates(&self) -> bool {
        let id = self.ident;
        self.params.iter().any(|p| p.name == "reevaluation")
            || (id.starts_with("create_") && id != "create_dummy_bot")
            || id.starts_with("chase_")
            || (id.starts_with("start_") && id != "start_rule")
    }
}

#[derive(Clone, Debug)]
pub struct Variant {
    pub ident: &'static str,
    pub wname: &'static str,
    /// The variant the game holds this one as (`= Ident` in the catalog):
    /// it accepts this one's name and reads it back as that one's, so the
    /// two are one value in game (Balanced Overwatch modes, sitting
    /// 2026-12-06 row 2h).
    pub same: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub struct Enum {
    pub name: &'static str,
    pub variants: Vec<Variant>,
    by_ident: FxHashMap<&'static str, u16>,
    by_wname: FxHashMap<&'static str, u16>,
}

impl Enum {
    pub fn variant(&self, ident: &str) -> Option<u16> {
        self.by_ident.get(ident).copied()
    }
    /// The variant the game holds `v` as, if it is another one.
    pub fn same_as(&self, v: u16) -> Option<u16> {
        self.variants[v as usize].same.and_then(|i| self.variant(i))
    }
    pub fn variant_by_wname(&self, wname: &str) -> Option<u16> {
        self.by_wname.get(wname).copied().or_else(|| {
            // Workshop text is matched without regard to case
            // ("Replace existing throttle").
            self.by_wname
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(wname))
                .map(|(_, &v)| v)
        })
    }
}

#[derive(Clone, Debug)]
pub struct Event {
    pub ident: &'static str,
    pub wname: &'static str,
    /// Player events take a team and a player/slot/hero filter.
    pub player: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ActionId(pub u16);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ValueId(pub u16);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EnumId(pub u16);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EventId(pub u16);

#[derive(Default, Debug)]
pub struct Catalog {
    pub actions: Vec<Func>,
    pub values: Vec<Func>,
    pub enums: Vec<Enum>,
    pub events: Vec<Event>,
    action_by_ident: FxHashMap<&'static str, ActionId>,
    value_by_ident: FxHashMap<&'static str, ValueId>,
    action_by_wname: FxHashMap<&'static str, ActionId>,
    value_by_wname: FxHashMap<&'static str, ValueId>,
    enum_by_name: FxHashMap<&'static str, EnumId>,
    event_by_ident: FxHashMap<&'static str, EventId>,
    event_by_wname: FxHashMap<&'static str, EventId>,
    /// The Workshop extension a variant needs (`# ext:` in the sources).
    extensions: FxHashMap<(u16, u16), &'static str>,
}

impl Catalog {
    pub fn action(&self, id: ActionId) -> &Func {
        &self.actions[id.0 as usize]
    }
    pub fn value(&self, id: ValueId) -> &Func {
        &self.values[id.0 as usize]
    }
    pub fn enum_(&self, id: EnumId) -> &Enum {
        &self.enums[id.0 as usize]
    }
    /// The Workshop extension variant `v` of enum `e` needs, if any.
    pub fn extension_of(&self, e: EnumId, v: u16) -> Option<&'static str> {
        self.extensions.get(&(e.0, v)).copied()
    }
    pub fn event(&self, id: EventId) -> &Event {
        &self.events[id.0 as usize]
    }
    pub fn action_by_ident(&self, s: &str) -> Option<ActionId> {
        self.action_by_ident.get(s).copied()
    }
    pub fn value_by_ident(&self, s: &str) -> Option<ValueId> {
        self.value_by_ident.get(s).copied()
    }
    pub fn action_by_wname(&self, s: &str) -> Option<ActionId> {
        self.action_by_wname.get(s).copied()
    }
    pub fn value_by_wname(&self, s: &str) -> Option<ValueId> {
        self.value_by_wname.get(s).copied()
    }
    pub fn enum_by_name(&self, s: &str) -> Option<EnumId> {
        self.enum_by_name.get(s).copied()
    }
    pub fn event_by_ident(&self, s: &str) -> Option<EventId> {
        self.event_by_ident.get(s).copied()
    }
    /// Workshop text is matched without regard to case, as the game reads
    /// it (check Q5).
    pub fn event_by_wname(&self, s: &str) -> Option<EventId> {
        self.event_by_wname.get(s).copied().or_else(|| {
            self.event_by_wname
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(s))
                .map(|(_, &v)| v)
        })
    }

    /// Looks up a required built-in value, panicking with a clear message if the
    /// catalog is missing it (this is a build-time invariant checked by tests).
    pub fn must_value(&self, ident: &str) -> ValueId {
        self.value_by_ident(ident)
            .unwrap_or_else(|| panic!("catalog is missing value `{ident}`"))
    }
    pub fn must_action(&self, ident: &str) -> ActionId {
        self.action_by_ident(ident)
            .unwrap_or_else(|| panic!("catalog is missing action `{ident}`"))
    }

    pub(crate) fn index(&mut self) -> Result<(), CatalogError> {
        fn dup(kind: &str, name: &str) -> CatalogError {
            CatalogError {
                file: "",
                line: 0,
                message: format!("duplicate {kind} `{name}`"),
            }
        }
        for (i, f) in self.actions.iter().enumerate() {
            let id = ActionId(i as u16);
            if self.action_by_ident.insert(f.ident, id).is_some() {
                return Err(dup("action ident", f.ident));
            }
            if self.action_by_wname.insert(f.wname, id).is_some() {
                return Err(dup("action name", f.wname));
            }
        }
        for (i, f) in self.values.iter().enumerate() {
            let id = ValueId(i as u16);
            if self.value_by_ident.insert(f.ident, id).is_some() {
                return Err(dup("value ident", f.ident));
            }
            if self.value_by_wname.insert(f.wname, id).is_some() {
                return Err(dup("value name", f.wname));
            }
        }
        for (i, e) in self.events.iter().enumerate() {
            let id = EventId(i as u16);
            if self.event_by_ident.insert(e.ident, id).is_some() {
                return Err(dup("event ident", e.ident));
            }
            self.event_by_wname.insert(e.wname, id);
        }
        for (i, e) in self.enums.iter_mut().enumerate() {
            self.enum_by_name.insert(e.name, EnumId(i as u16));
            e.by_ident.clear();
            e.by_wname.clear();
            for (j, v) in e.variants.iter().enumerate() {
                if e.by_ident.insert(v.ident, j as u16).is_some() {
                    return Err(dup(&format!("variant in enum {}", e.name), v.ident));
                }
                e.by_wname.insert(v.wname, j as u16);
            }
        }
        Ok(())
    }
}

/// The embedded catalog sources, in load order.
pub const SOURCES: &[(&str, &str)] = &[
    ("enums.def", include_str!("../../../catalog/enums.def")),
    ("values.def", include_str!("../../../catalog/values.def")),
    ("actions.def", include_str!("../../../catalog/actions.def")),
    // Last, so the game's elements keep their numbers.
    ("testing.def", include_str!("../../../catalog/testing.def")),
];

/// Constants an earlier release knew and the game refuses, with why: a
/// program using one is told so, rather than that the name is unknown.
pub const REMOVED_VARIANTS: &[(&str, &str, &str)] = &[(
    "Statistic",
    "MeleeFinalBlows",
    "the game's editor does not offer it and refuses a paste with it \
     (statistic sitting 2026-12-08)",
)];

/// Why `Enum::Variant` was removed, if it was ([`REMOVED_VARIANTS`]).
pub fn removed_variant(en: &str, var: &str) -> Option<&'static str> {
    REMOVED_VARIANTS
        .iter()
        .find(|(e, v, _)| *e == en && *v == var)
        .map(|r| r.2)
}

/// The global catalog, parsed on first use.
pub fn catalog() -> &'static Catalog {
    static CAT: OnceLock<Catalog> = OnceLock::new();
    CAT.get_or_init(|| match parse_catalog(SOURCES) {
        Ok(c) => c,
        Err(e) => panic!("built-in catalog is invalid: {e}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_parses() {
        let c = catalog();
        assert!(c.values.len() > 200, "values: {}", c.values.len());
        assert!(c.actions.len() > 150, "actions: {}", c.actions.len());
        assert!(c.events.len() > 10);
        assert!(c.enum_by_name("Hero").is_some());
    }

    /// Regression: continuation lines once leaked `|` into parameter names.
    #[test]
    fn parameter_names_are_identifiers() {
        let c = catalog();
        let mut bad = Vec::new();
        for f in c.actions.iter().chain(c.values.iter()) {
            for p in &f.params {
                let ok = p
                    .name
                    .starts_with(|ch: char| ch.is_ascii_lowercase() || ch == '_')
                    && p.name
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
                if !ok {
                    bad.push(format!("{}.{}", f.ident, p.name));
                }
            }
        }
        assert!(bad.is_empty(), "malformed parameter names: {bad:?}");
    }

    /// A constant's default is written as the game writes the constant:
    /// the decompiler leaves out an argument whose text is the default.
    #[test]
    fn constant_defaults_are_spelled_as_their_variant() {
        let c = catalog();
        let mut bad = Vec::new();
        for f in c.actions.iter().chain(c.values.iter()) {
            for p in &f.params {
                let (BaseTy::Literal(e), Some(d)) = (p.ty.base, p.default) else {
                    continue;
                };
                if !c.enum_(e).variants.iter().any(|v| v.wname == d) {
                    bad.push(format!("{}.{} = {d}", f.ident, p.name));
                }
            }
        }
        assert!(bad.is_empty(), "defaults not spelled as a variant: {bad:?}");
    }

    #[test]
    fn every_enum_reference_resolves() {
        // parse_catalog already validates this; re-check a few well-known ones.
        let c = catalog();
        for name in [
            "Hero", "Map", "GameMode", "Color", "Button", "Team", "Operator",
        ] {
            assert!(c.enum_by_name(name).is_some(), "missing enum {name}");
        }
    }

    #[test]
    fn compiler_required_elements_exist() {
        let c = catalog();
        for v in [
            "add",
            "subtract",
            "multiply",
            "divide",
            "modulo",
            "raise_to_power",
            "compare",
            "and",
            "or",
            "not",
            "true",
            "false",
            "null",
            "global_var",
            "player_var",
            "value_in_array",
            "array",
            "empty_array",
            "if_then_else",
            "vector",
            "custom_string",
            "current_array_element",
            "current_array_index",
            "event_player",
            "filtered_array",
            "mapped_array",
            "sorted_array",
            "is_true_for_all",
            "is_true_for_any",
            "hero",
            "color",
            "button",
            "team",
        ] {
            assert!(c.value_by_ident(v).is_some(), "missing value `{v}`");
        }
        for a in [
            "wait",
            "abort",
            "loop",
            "if",
            "else_if",
            "else",
            "end",
            "while",
            "break",
            "continue",
            "call_subroutine",
            "start_rule",
            "set_global_var",
            "set_player_var",
            "set_global_var_at_index",
            "set_player_var_at_index",
            "modify_global_var",
            "modify_player_var",
            "for_global_var",
            "for_player_var",
            "skip",
            "skip_if",
        ] {
            assert!(c.action_by_ident(a).is_some(), "missing action `{a}`");
        }
    }
}
