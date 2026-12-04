//! The oracle's stand-ins: how long a drawn value holds, and what a list
//! stand-in holds (S2, "stable oracle values" and "oracle lists keep their
//! length").
//!
//! A value the simulator does not model is drawn from a hash of the value,
//! its arguments and the seed (`Sim::oracle_typed`). Before, the tick and
//! the event player were hashed too, so every stand-in changed every tick:
//! `Current Map` was another map each tick, and a test could pass by a
//! lucky draw. Now each value has a [`Hold`], from what the value is:
//!
//! * [`Hold::Static`]: a function of its arguments and the match's
//!   settings (map, mode, slots, hero lists, icons, angles of a direction);
//! * [`Hold::PerHero`]: of the hero each player argument plays (a hero's
//!   maximum health of a type, its maximum ammo);
//! * [`Hold::Slow`]: changes now and then (statistics, the match's phase,
//!   objectives, flags, statuses): drawn again every [`SLOW_TICKS`];
//! * [`Hold::PerTick`]: may change every tick (where players are and look,
//!   what they press and use, health and ammo, time, load), as before.
//!
//! The class is the simulator's reading of the value's nature, not a
//! measurement; the value stays unknown (`oracle:<value>` in the ledger).
//! A value that reads a player's position through an argument (a player
//! where a vector is expected) is drawn per tick whatever its class: the
//! hash sees the player, not where the player stands.
//!
//! Numbers are hashed to about 15 bits of mantissa, so a stand-in does not
//! change with an argument's last bits (the f32 audit found that the old
//! hash, to 1e-6, drew other stand-ins for differences in the last place).
//! A coarser hash still splits at its bucket edges.

use super::value::Value;
use overrust_catalog::{BaseTy, ValueId, catalog};
use std::sync::OnceLock;

/// How long a stand-in holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    Static,
    PerHero,
    Slow,
    PerTick,
}

/// Ticks a [`Hold::Slow`] stand-in holds: about 5 seconds.
pub(crate) const SLOW_TICKS: u32 = 312;

/// The class of each value the simulator leaves to the oracle. No
/// wildcard: a test checks that every oracle value is listed.
fn class(ident: &str) -> Option<Hold> {
    use Hold::{PerHero, PerTick, Slow, Static};
    Some(match ident {
        // Functions of their arguments and of the match's settings.
        "direction_from_angles"
        | "horizontal_angle_from_direction"
        | "vertical_angle_from_direction"
        | "nearest_walkable_position"
        | "number_of_slots"
        | "input_binding_string"
        | "hero_icon_string"
        | "ability_icon_string"
        | "icon_string"
        | "all_heroes"
        | "all_tank_heroes"
        | "all_damage_heroes"
        | "all_support_heroes"
        | "allowed_heroes"
        | "current_map"
        | "current_game_mode"
        | "spawn_points" => Static,
        // Of the hero played.
        "max_health_of_type" | "max_ammo" => PerHero,
        // Now and then: statistics, the match, objectives, statuses.
        "player_carrying_flag"
        | "number_of_deaths"
        | "number_of_eliminations"
        | "number_of_final_blows"
        | "player_stat"
        | "player_hero_stat"
        | "assist_count"
        | "entity_exists"
        | "is_hero_being_played"
        | "is_duplicating"
        | "hero_being_duplicated"
        | "is_portrait_on_fire"
        | "weapon"
        | "has_status"
        | "is_in_setup"
        | "is_assembling_heroes"
        | "is_waiting_for_players"
        | "is_match_complete"
        | "is_between_rounds"
        | "match_round"
        | "is_team_on_offense"
        | "is_team_on_defense"
        | "is_control_mode_point_locked"
        | "control_mode_scoring_team"
        | "objective_index"
        | "objective_position"
        | "is_objective_complete"
        | "is_flag_at_base"
        | "is_flag_being_carried"
        | "is_ctf_mode_in_sudden_death" => Slow,
        // Where players are, look and move; what they press and use;
        // health, ammo, charge; time and load; what moves on the map.
        "horizontal_angle_towards"
        | "vertical_angle_towards"
        | "world_vector_of"
        | "local_vector_of"
        | "ray_cast_hit_position"
        | "ray_cast_hit_normal"
        | "ray_cast_hit_player"
        | "is_in_line_of_sight"
        | "players_in_view_angle"
        | "is_in_view_angle"
        | "player_closest_to_reticle"
        | "eye_position"
        | "facing_direction_of"
        | "horizontal_facing_angle_of"
        | "vertical_facing_angle_of"
        | "throttle_of"
        | "velocity_of"
        | "speed_of"
        | "speed_of_in_direction"
        | "horizontal_speed_of"
        | "vertical_speed_of"
        | "altitude_of"
        | "local_player"
        | "is_on_ground"
        | "is_in_air"
        | "is_on_wall"
        | "is_standing"
        | "is_crouching"
        | "is_jumping"
        | "is_moving"
        | "is_meleeing"
        | "is_reloading"
        | "is_firing_primary"
        | "is_firing_secondary"
        | "is_using_ability_1"
        | "is_using_ability_2"
        | "is_using_ultimate"
        | "is_in_alternate_form"
        | "is_communicating"
        | "is_communicating_any"
        | "is_communicating_any_emote"
        | "is_communicating_any_spray"
        | "is_communicating_any_voice_line"
        | "health_of_type"
        | "ultimate_charge_percent"
        | "ability_cooldown"
        | "ability_charge"
        | "ability_resource"
        | "ammo"
        | "damage_over_time_count"
        | "heal_over_time_count"
        | "match_time"
        | "server_load"
        | "server_load_average"
        | "server_load_peak"
        | "control_mode_scoring_percentage"
        | "payload_position"
        | "payload_progress_percentage"
        | "point_capture_percentage"
        | "flag_position" => PerTick,
        _ => return None,
    })
}

/// The class of a value; values the simulator models but sends to the
/// oracle in some cases (`Players Within Radius` with a line-of-sight
/// check) are drawn per tick, as before.
pub(crate) fn hold(v: ValueId) -> Hold {
    static T: OnceLock<Vec<Hold>> = OnceLock::new();
    let t = T.get_or_init(|| {
        let c = catalog();
        (0..c.values.len())
            .map(|i| class(c.value(ValueId(i as u16)).ident).unwrap_or(Hold::PerTick))
            .collect()
    });
    t.get(usize::from(v.0)).copied().unwrap_or(Hold::PerTick)
}

/// Every value the simulator leaves to the oracle, with its class, in
/// catalog order.
pub(crate) fn oracle_values() -> Vec<(ValueId, Hold)> {
    let c = catalog();
    (0..c.values.len())
        .map(|i| ValueId(i as u16))
        .filter_map(|v| class(c.value(v).ident).map(|h| (v, h)))
        .collect()
}

/// Whether an argument reads a player's position: a player where the
/// value expects a vector.
pub(crate) fn reads_position(v: ValueId, args: &[Value]) -> bool {
    let f = catalog().value(v);
    f.params
        .iter()
        .zip(args)
        .any(|(p, a)| p.ty.base == BaseTy::Vector && matches!(a, Value::Player(_)))
}

fn mix(h: &mut u64, x: u64) {
    *h = (*h ^ x).wrapping_mul(0x0100_0000_01b3).rotate_left(29);
}

/// Hashes an argument for the oracle: as [`Value::hash_into`], but
/// numbers to about 15 bits of mantissa.
pub(crate) fn key(v: &Value, h: &mut u64) {
    fn num(h: &mut u64, n: f64) {
        mix(h, u64::from((n as f32).to_bits() >> 8));
    }
    match v {
        Value::Num(n) => num(h, *n),
        Value::Vector(c) => {
            mix(h, 4);
            c.iter().for_each(|x| num(h, *x));
        }
        Value::Array(a) => {
            mix(h, 6 + a.len() as u64);
            a.iter().for_each(|x| key(x, h));
        }
        other => other.hash_into(h),
    }
}

/// splitmix64's finaliser: every bit of the result depends on every bit
/// of `h`.
pub(crate) fn finish(mut h: u64) -> u64 {
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// A list stand-in that keeps a list's shape, so `Count Of` and loops see
/// elements. Hero lists hold heroes: every hero for `All Heroes` and
/// `Allowed Heroes`, and for the role lists a split of every hero into
/// three roles fixed for the run (by the seed; which hero has which role
/// is not known to the simulator). Other lists hold 1 to 8 opaque
/// elements.
pub(crate) fn list(v: ValueId, h: u64, seed: u64, hero_enum: overrust_catalog::EnumId) -> Value {
    let f = catalog().value(v);
    if f.ret.base == BaseTy::Hero {
        let n = catalog().enum_(hero_enum).variants.len() as u16;
        let role = match f.ident {
            "all_tank_heroes" => Some(0),
            "all_damage_heroes" => Some(1),
            "all_support_heroes" => Some(2),
            _ => None,
        };
        let heroes = (0..n)
            .filter(|&k| role.is_none_or(|r| finish(seed ^ (u64::from(k) + 1)) % 3 == r))
            .map(|k| Value::Enum(hero_enum, k))
            .collect();
        return Value::array(heroes);
    }
    let len = 1 + h % 8;
    Value::array(
        (0..len)
            .map(|i| Value::Opaque(finish(h ^ (i + 1))))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::eval::{Op, ops};
    use super::*;

    #[test]
    fn every_oracle_value_has_a_class() {
        let c = catalog();
        for (i, op) in ops().iter().enumerate() {
            let f = c.value(ValueId(i as u16));
            if matches!(op, Op::Oracle) {
                assert!(class(f.ident).is_some(), "{} has no class", f.ident);
            }
        }
    }

    #[test]
    fn every_class_names_an_oracle_value() {
        let c = catalog();
        let mut n = 0;
        for (i, op) in ops().iter().enumerate() {
            let f = c.value(ValueId(i as u16));
            if class(f.ident).is_some() {
                assert!(matches!(op, Op::Oracle), "{} is modelled", f.ident);
                n += 1;
            }
        }
        assert_eq!(n, 109);
    }

    #[test]
    fn numbers_hash_alike_to_the_last_bits() {
        let k = |n: f64| {
            let mut h = 0;
            key(&Value::Num(n), &mut h);
            h
        };
        assert_eq!(k(1000.0), k(1000.0 + 6e-5));
        assert_ne!(k(1000.0), k(1001.0));
    }
}
