//! Work by construct class: what the simulator counts, per class, so that
//! each class can be priced by the in-game load harness (`verify/load/`).
//!
//! The class names ([`Class::name`]) are a contract with the harness and
//! with prices files (see `prices.rs`): do not rename them.
//!
//! The first four classes split all the work: every executed action-list
//! entry is one `action` (actions, and `If`, `Else`, `End`, loop heads),
//! every evaluated value is one `value` (in actions) or one
//! `condition_value` (in rule conditions), and every evaluation of a
//! rule's condition list is one `condition_check`. The other classes are
//! *surcharges*: a `Custom String` is also a value, a `Create Effect` also
//! an action. A price for a surcharge class is the extra load over the
//! generic class, so a total is the sum over every class.
//!
//! The last class, `reevaluation`, is work of its own that none of the
//! others counts: the values a game keeps evaluating after an action has
//! run (a HUD text's string, a chase's destination) on later ticks. It is
//! counted apart so that it can be priced apart (S7) and so that the
//! provisional tick budget, which knows only actions and values, does not
//! move with it.

use overrust_catalog::catalog;
use std::sync::OnceLock;

/// A class of work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    /// An action-list entry executed.
    Action,
    /// A value evaluated in an action, or anywhere but a rule condition.
    Value,
    /// A rule instance's condition list evaluated.
    ConditionCheck,
    /// A value evaluated in a rule condition.
    ConditionValue,
    /// A `Custom String` evaluated (a value too).
    CustomString,
    /// A `Call Subroutine` executed (an action too).
    CallSubroutine,
    /// A `Start Rule` executed (an action too).
    StartRule,
    /// A `Ray Cast Hit Position`, `Ray Cast Hit Normal` or
    /// `Ray Cast Hit Player` evaluated (a value too).
    Raycast,
    /// An array element visited by `Filtered Array`, `Mapped Array`,
    /// `Sorted Array`, `Is True For Any`, `Is True For All` (one per
    /// evaluation of the per-element value), `Array Contains`,
    /// `Index Of Array Value` (elements compared, up to the first match)
    /// or `Remove From Array` and the `Remove From Array By Value`
    /// modification (elements compared: all of them).
    ArrayElement,
    /// A `Nearest Walkable Position` evaluated (a value too).
    NearestWalkable,
    /// A `Create HUD Text`, `Create In-World Text`, `Create Progress Bar
    /// HUD Text`, `Create Progress Bar In-World Text`, `Create Effect`,
    /// `Create Beam Effect` or `Create Icon` executed (an action too).
    EntityCreate,
    /// A destroy action of those entities executed, one by one or all at
    /// once (`Destroy HUD Text`, `Destroy All Effects`, ...): one per
    /// action, however many entities it removes (an action too).
    EntityDestroy,
    /// A value re-evaluated on a tick after the action that asked for it:
    /// the changeable parts of a living text, effect or icon (`recurring.rs`)
    /// and the destination and rate (or duration) of a re-evaluating chase.
    /// Not a value too: work of its own. A surcharge inside (a `Custom
    /// String`, a ray cast) counts in its own class as well.
    Reevaluation,
}

/// Number of classes.
pub const CLASS_COUNT: usize = 13;

/// Every class, in report order.
pub const CLASSES: [Class; CLASS_COUNT] = [
    Class::Action,
    Class::Value,
    Class::ConditionCheck,
    Class::ConditionValue,
    Class::CustomString,
    Class::CallSubroutine,
    Class::StartRule,
    Class::Raycast,
    Class::ArrayElement,
    Class::NearestWalkable,
    Class::EntityCreate,
    Class::EntityDestroy,
    Class::Reevaluation,
];

impl Class {
    /// The class's name in reports and prices files.
    pub fn name(self) -> &'static str {
        match self {
            Class::Action => "action",
            Class::Value => "value",
            Class::ConditionCheck => "condition_check",
            Class::ConditionValue => "condition_value",
            Class::CustomString => "custom_string",
            Class::CallSubroutine => "call_subroutine",
            Class::StartRule => "start_rule",
            Class::Raycast => "raycast",
            Class::ArrayElement => "array_element",
            Class::NearestWalkable => "nearest_walkable",
            Class::EntityCreate => "entity_create",
            Class::EntityDestroy => "entity_destroy",
            Class::Reevaluation => "reevaluation",
        }
    }

    pub fn parse(name: &str) -> Option<Class> {
        CLASSES.into_iter().find(|c| c.name() == name)
    }

    /// A surcharge on `action` or `value` rather than work of its own.
    pub fn is_surcharge(self) -> bool {
        !self.is_generic() && self != Class::Reevaluation
    }

    /// One of the four classes that split the work of the rules' own
    /// runs (`action`, `value`, `condition_check`, `condition_value`).
    pub fn is_generic(self) -> bool {
        (self as usize) < 4
    }
}

/// Counts per class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work(pub [u64; CLASS_COUNT]);

impl Work {
    #[inline]
    pub fn get(&self, c: Class) -> u64 {
        self.0[c as usize]
    }

    #[inline]
    pub fn set(&mut self, c: Class, n: u64) {
        self.0[c as usize] = n;
    }

    /// The counts with the condition classes replaced by another
    /// condition model's.
    pub fn with_conditions(mut self, c: CondWork) -> Work {
        self.set(Class::ConditionCheck, c.checks);
        self.set(Class::ConditionValue, c.values);
        self
    }
}

/// Condition checks and the values they evaluated, under one condition
/// model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CondWork {
    pub checks: u64,
    pub values: u64,
}

/// How often the game evaluates rule conditions, for counting work. The
/// simulator always evaluates them every tick (behaviour never depends on
/// the model); the models only change what is counted. The default is
/// `OnChangeStrict`, the model the v0.9 load sitting supports (A18: no
/// load from a condition on a global never written; A19s: none from one
/// rewritten with the same value; A19n: a new value every tick re-checks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConditionModel {
    /// Every rule instance's conditions every tick: what the simulator
    /// does, and the counting before S3.
    EveryTick,
    /// An instance's conditions only when an input may have changed since
    /// its previous check: a variable it reads was written (even with the
    /// same value), it reads a volatile value, or an event-driven input
    /// changed. What a Blizzard developer described (unverified).
    OnChange,
    /// As `OnChange`, but a write counts only when it changed the value:
    /// the default.
    #[default]
    OnChangeStrict,
}

impl ConditionModel {
    pub fn name(self) -> &'static str {
        match self {
            ConditionModel::EveryTick => "every-tick",
            ConditionModel::OnChange => "on-change",
            ConditionModel::OnChangeStrict => "on-change-strict",
        }
    }

    pub fn parse(s: &str) -> Option<ConditionModel> {
        [
            ConditionModel::EveryTick,
            ConditionModel::OnChange,
            ConditionModel::OnChangeStrict,
        ]
        .into_iter()
        .find(|m| m.name() == s)
    }
}

/// The surcharge class of each action, by `ActionId`.
pub(crate) fn action_classes() -> &'static [Option<Class>] {
    static T: OnceLock<Vec<Option<Class>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![None; c.actions.len()];
        let mut put = |ident: &str, class| {
            if let Some(id) = c.action_by_ident(ident) {
                t[usize::from(id.0)] = Some(class);
            }
        };
        put("call_subroutine", Class::CallSubroutine);
        put("start_rule", Class::StartRule);
        for a in ENTITY_CREATES {
            put(a, Class::EntityCreate);
        }
        for a in ENTITY_DESTROYS {
            put(a, Class::EntityDestroy);
        }
        t
    })
}

/// Actions of class `entity_create`.
pub const ENTITY_CREATES: &[&str] = &[
    "create_hud_text",
    "create_in_world_text",
    "create_progress_bar_hud_text",
    "create_progress_bar_in_world_text",
    "create_effect",
    "create_beam_effect",
    "create_icon",
];

/// Actions of class `entity_destroy`.
pub const ENTITY_DESTROYS: &[&str] = &[
    "destroy_hud_text",
    "destroy_all_hud_text",
    "destroy_in_world_text",
    "destroy_all_in_world_text",
    "destroy_progress_bar_hud_text",
    "destroy_all_progress_bar_hud_text",
    "destroy_progress_bar_in_world_text",
    "destroy_all_progress_bar_in_world_text",
    "destroy_effect",
    "destroy_all_effects",
    "destroy_icon",
    "destroy_all_icons",
];

/// The surcharge class of each unmodelled (oracle) value, by `ValueId`.
pub(crate) fn oracle_classes() -> &'static [Option<Class>] {
    static T: OnceLock<Vec<Option<Class>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![None; c.values.len()];
        for (ident, class) in [
            ("ray_cast_hit_position", Class::Raycast),
            ("ray_cast_hit_normal", Class::Raycast),
            ("ray_cast_hit_player", Class::Raycast),
            ("nearest_walkable_position", Class::NearestWalkable),
        ] {
            t[usize::from(c.must_value(ident).0)] = Some(class);
        }
        t
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_tables_resolve() {
        for c in CLASSES {
            assert_eq!(Class::parse(c.name()), Some(c));
        }
        assert_eq!(CLASSES.len(), CLASS_COUNT);
        let cat = catalog();
        for a in ENTITY_CREATES.iter().chain(ENTITY_DESTROYS) {
            assert!(cat.action_by_ident(a).is_some(), "{a}");
        }
        let n = action_classes().iter().filter(|c| c.is_some()).count();
        assert_eq!(n, 2 + ENTITY_CREATES.len() + ENTITY_DESTROYS.len());
        assert_eq!(oracle_classes().iter().filter(|c| c.is_some()).count(), 4);
        for m in ["every-tick", "on-change", "on-change-strict"] {
            assert_eq!(ConditionModel::parse(m).map(|m| m.name()), Some(m));
        }
    }
}
