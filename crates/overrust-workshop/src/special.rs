//! Catalog ids of elements the compiler and emitter treat specially.
//! Resolved once; a missing element is a catalog bug caught by tests.

use overrust_catalog::{ActionId, EnumId, ValueId, catalog};
use std::sync::OnceLock;

macro_rules! special {
    (values { $($v:ident),* $(,)? } actions { $($a:ident),* $(,)? } enums { $($e:ident = $en:literal),* $(,)? }) => {
        #[derive(Debug)]
        pub struct Special {
            $(pub $v: ValueId,)*
            $(pub $a: ActionId,)*
            $(pub $e: EnumId,)*
        }
        impl Special {
            fn load() -> Special {
                let c = catalog();
                Special {
                    $($v: c.must_value(stringify!($v).trim_start_matches("r#")),)*
                    $($a: c.must_action(stringify!($a).trim_start_matches("r#")),)*
                    $($e: c.enum_by_name($en).unwrap_or_else(|| panic!("catalog is missing enum {}", $en)),)*
                }
            }
        }
    };
}

special! {
    values {
        add, subtract, multiply, divide, modulo, raise_to_power, compare, and, or, not,
        r#true, r#false, null, value_in_array, array, empty_array, if_then_else, vector,
        custom_string, string, current_array_element, current_array_index, event_player,
        filtered_array, mapped_array, sorted_array, is_true_for_all, is_true_for_any,
        hero, color, button, team, map, game_mode, global_var, player_var, count_of,
        append_to_array, up, down, left, right, forward, backward, abs, min, max,
        number, all_players, evaluate_once, workshop_setting_integer, workshop_setting_real,
        workshop_setting_combo, first_of, last_of, random_integer, random_real,
        random_value_in_array, is_alive, is_dead, entity_exists,
    }
    actions {
        wait, abort, abort_if, r#loop, loop_if, skip, skip_if, r#if, else_if, r#else, end,
        r#while, r#break, r#continue, call_subroutine, start_rule, set_global_var,
        set_player_var, set_global_var_at_index, set_player_var_at_index, modify_global_var,
        modify_player_var, modify_global_var_at_index, modify_player_var_at_index,
        for_global_var, for_player_var,
    }
    enums {
        operator = "Operator", operation = "Operation", wait_behavior = "WaitBehavior",
        start_rule_behavior = "StartRuleBehavior", hero_enum = "Hero", color_enum = "Color",
        button_enum = "Button", team_enum = "Team", map_enum = "Map", game_mode_enum = "GameMode",
        localized_string = "LocalizedString",
    }
}

impl Special {
    pub fn get() -> &'static Special {
        static S: OnceLock<Special> = OnceLock::new();
        S.get_or_init(Special::load)
    }

    /// The infix spelling of a binary value, if it has one. For `Compare`
    /// the operator is its middle argument and this returns `""`.
    pub fn binary_op(&self, v: ValueId) -> Option<&'static str> {
        Some(match v {
            v if v == self.add => "+",
            v if v == self.subtract => "-",
            v if v == self.multiply => "*",
            v if v == self.divide => "/",
            v if v == self.modulo => "%",
            v if v == self.raise_to_power => "^",
            v if v == self.and => "&&",
            v if v == self.or => "||",
            v if v == self.compare => "",
            _ => return None,
        })
    }

    /// Infix compound-assignment spelling of an `Operation` variant index.
    pub fn modify_infix(&self, variant: u16) -> Option<&'static str> {
        let e = catalog().enum_(self.operation);
        Some(match e.variants.get(variant as usize)?.ident {
            "Add" => "+=",
            "Subtract" => "-=",
            "Multiply" => "*=",
            "Divide" => "/=",
            "Modulo" => "%=",
            "RaiseToPower" => "^=",
            // `min=` / `max=` are OverPy syntax; the game's own infix forms
            // are not confirmed, so Min/Max use the function-call form.
            _ => return None,
        })
    }
}

impl Special {
    /// Whether `stmts` jump by counting actions: a `Skip`, a `Skip If`, or
    /// an `Else` that is a bare action (one more `Else` in an `If` that
    /// already has one, as OverPy's `switch` writes). Such an action list
    /// must keep its exact layout: adding, removing or moving any action
    /// would move where the jump lands.
    pub fn counted_jumps(&self, stmts: &[crate::ir::Stmt]) -> bool {
        use crate::ir::Stmt;
        stmts.iter().any(|s| match s {
            Stmt::Action { id, .. } => {
                *id == self.skip || *id == self.skip_if || *id == self.r#else
            }
            Stmt::If {
                then, elifs, els, ..
            } => {
                self.counted_jumps(then)
                    || elifs.iter().any(|(_, b)| self.counted_jumps(b))
                    || els.as_ref().is_some_and(|b| self.counted_jumps(b))
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => self.counted_jumps(body),
        })
    }
}
