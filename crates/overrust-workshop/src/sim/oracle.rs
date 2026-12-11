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
//!   no action sets any of them;
//! * [`Hold::PerPlayer`]: of each player argument and the hero it plays
//!   (maximum health of a type, maximum ammo, allowed heroes);
//! * [`Hold::Phase`]: the match's phases other than the game in progress
//!   (setup, assembling heroes, waiting for players, between rounds,
//!   match complete): false while `Is Game In Progress` is true, which in
//!   the simulator is throughout (the documentation's phases exclude one
//!   another; not measured);
//! * [`Hold::Match`]: the match's state (the round, objectives, sides,
//!   flags, sudden death): one draw for the match, held until an action
//!   changes the match (`held.rs`: the declare and restart actions draw it
//!   again). Play moves these in game (a round ends, a point is captured,
//!   a flag taken); the simulator models no such play, so they do not
//!   drift on their own;
//! * [`Hold::Slow`]: a player's state that play changes now and then
//!   (statistics, statuses, weapon, duplicating, a portrait on fire, and
//!   whether an untracked entity exists): drawn again every
//!   [`SLOW_TICKS`], each value at its own tick (the same tick for every
//!   player), unless `held.rs` settles or derives it;
//! * [`Hold::PerTick`]: may change every tick (where players are and look,
//!   what they press and use, health and ammo, time, load), as before.
//!
//! What actions do to held values, and the state some of them are
//! derived from, is `held.rs`.
//!
//! The class is the simulator's reading of the value's nature, not a
//! measurement; the value stays unknown (`oracle:<value>` in the ledger),
//! and the ledger does not say that a draw held: a rule gated on a held
//! stand-in fires, or not, for the whole run, by the seed. A value that
//! reads a player's position through an argument (a player, or players,
//! where a vector is expected) is drawn per tick whatever its class: the
//! hash sees the player, not where the player stands.
//!
//! Numbers are hashed as integers when they are whole, otherwise to about
//! 15 bits of mantissa, so a stand-in does not change with an argument's
//! last bits (the f32 audit found that the old hash, to 1e-6, drew other
//! stand-ins for differences in the last place); -0 hashes as 0. A coarser
//! hash still splits at its bucket edges.

use super::value::Value;
use overrust_catalog::{BaseTy, ValueId, catalog};
use std::sync::OnceLock;

/// How long a stand-in holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    Static,
    PerPlayer,
    Phase,
    Match,
    Slow,
    PerTick,
}

/// Ticks a [`Hold::Slow`] stand-in holds: about 5 seconds.
pub(crate) const SLOW_TICKS: u32 = 312;

/// Which draw of a [`Hold::Slow`] value holds at `tick`: each value's
/// draws change at its own ticks (so that slow values do not all change at
/// once), the same ticks for every player.
pub(crate) fn slow_epoch(v: ValueId, tick: u32) -> u32 {
    (tick + u32::from(v.0) % SLOW_TICKS) / SLOW_TICKS
}

/// The class of each value the simulator leaves to the oracle. No
/// wildcard: a test checks that every oracle value is listed.
fn class(ident: &str) -> Option<Hold> {
    use Hold::{Match, PerPlayer, PerTick, Phase, Slow, Static};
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
        | "current_map"
        | "current_game_mode"
        | "spawn_points" => Static,
        // Of the player and the hero played, until an action sets it.
        "max_health_of_type" | "max_ammo" | "allowed_heroes" => PerPlayer,
        // Not while the game is in progress.
        "is_in_setup"
        | "is_assembling_heroes"
        | "is_waiting_for_players"
        | "is_match_complete"
        | "is_between_rounds" => Phase,
        // The match's state: held until an action changes the match.
        "match_round"
        | "is_team_on_offense"
        | "is_team_on_defense"
        | "is_control_mode_point_locked"
        | "control_mode_scoring_team"
        | "objective_index"
        | "objective_position"
        | "is_objective_complete"
        | "is_flag_at_base"
        | "is_flag_being_carried"
        | "player_carrying_flag"
        | "is_ctf_mode_in_sudden_death" => Match,
        // A player's state, now and then: statistics, statuses.
        "number_of_deaths"
        | "number_of_eliminations"
        | "number_of_final_blows"
        | "player_stat"
        | "player_hero_stat"
        | "entity_exists"
        | "is_duplicating"
        | "hero_being_duplicated"
        | "is_portrait_on_fire"
        | "weapon"
        | "has_status" => Slow,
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

/// The players a value holds: itself, or those within an array.
pub(crate) fn players_in(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Player(p) => out.push(*p),
        Value::Array(a) => a.iter().for_each(|x| players_in(x, out)),
        _ => {}
    }
}

/// Whether an argument reads a player's position: a player, or players,
/// where the value expects a vector.
pub(crate) fn reads_position(v: ValueId, args: &[Value]) -> bool {
    fn names_a_player(v: &Value) -> bool {
        match v {
            Value::Player(_) => true,
            Value::Array(a) => a.iter().any(names_a_player),
            _ => false,
        }
    }
    let f = catalog().value(v);
    f.params
        .iter()
        .zip(args)
        .any(|(p, a)| p.ty.base == BaseTy::Vector && names_a_player(a))
}

fn mix(h: &mut u64, x: u64) {
    *h = (*h ^ x).wrapping_mul(0x0100_0000_01b3).rotate_left(29);
}

/// Hashes an argument for the oracle: as [`Value::hash_into`], but whole
/// numbers exactly and others to about 15 bits of mantissa; -0 as 0.
pub(crate) fn key(v: &Value, h: &mut u64) {
    fn num(h: &mut u64, n: f64) {
        // Values are 32-bit numbers with NaN and infinities made 0
        // (`value.rs`); the guards keep the hash total regardless.
        let n = if n == 0.0 || n.is_nan() { 0.0 } else { n };
        // Whole: a round trip through an integer (no call to `trunc`).
        if n.abs() < 9.0e15 && (n as i64) as f64 == n {
            mix(h, 1);
            mix(h, n as i64 as u64);
        } else if (n as f32).is_finite() {
            mix(h, 2);
            mix(h, u64::from((n as f32).to_bits() >> 8));
        } else {
            mix(h, 3);
            mix(h, n.to_bits() >> 37);
        }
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

/// Heroes the catalog gained after the simulator's fixed-seed results were
/// set, by variant name. The catalog keeps heroes in alphabetical order, so
/// a new one shifts the variant index of every later hero; anything the
/// simulator draws or hashes from a hero uses [`hero_key`] and
/// [`older_heroes`] instead of the index, so a program that never names
/// them draws what it drew before. Add a name here when a hero is added.
const NEWER_HEROES: &[&str] = &["Hudson"];

/// The variant indices of [`NEWER_HEROES`], and of the other heroes in order.
fn hero_split(hero_enum: overrust_catalog::EnumId) -> &'static (Vec<u16>, Vec<u16>) {
    static T: OnceLock<(Vec<u16>, Vec<u16>)> = OnceLock::new();
    T.get_or_init(|| {
        let vs = &catalog().enum_(hero_enum).variants;
        let newer = (0..vs.len() as u16)
            .filter(|&k| NEWER_HEROES.contains(&vs[k as usize].ident))
            .collect();
        let older = (0..vs.len() as u16)
            .filter(|&k| !NEWER_HEROES.contains(&vs[k as usize].ident))
            .collect();
        (newer, older)
    })
}

/// The heroes that are not in [`NEWER_HEROES`], as variant indices in order.
pub(crate) fn older_heroes(hero_enum: overrust_catalog::EnumId) -> &'static [u16] {
    &hero_split(hero_enum).1
}

/// A hero's key for hashing and drawing: its index among the older heroes
/// (what its variant index was before they were added), and for a newer
/// hero a key past every older one. `v` is not a hero's index when `e` is
/// not the hero enum: it is returned as it is.
pub(crate) fn hero_key(
    e: overrust_catalog::EnumId,
    hero_enum: overrust_catalog::EnumId,
    v: u16,
) -> u64 {
    if e != hero_enum {
        return u64::from(v);
    }
    let (newer, _) = hero_split(hero_enum);
    match newer.iter().position(|&n| n == v) {
        Some(i) => 0x1_0000 + i as u64,
        None => u64::from(v) - newer.iter().filter(|&&n| n < v).count() as u64,
    }
}

/// [`hero_key`] for any enum value: a hero's key, or the variant index.
pub(crate) fn enum_key(e: overrust_catalog::EnumId, v: u16) -> u64 {
    static HERO: OnceLock<Option<overrust_catalog::EnumId>> = OnceLock::new();
    match HERO.get_or_init(|| catalog().enum_by_name("Hero")) {
        Some(h) => hero_key(e, *h, v),
        None => u64::from(v),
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
/// elements. Every shape is an assumption, not a game fact. Hero lists
/// hold heroes: every hero for `All Heroes`, and for `Allowed Heroes`
/// until an action sets it (`held.rs`); the role lists split every hero
/// into three roles fixed for the run (by the seed; which hero has which role, and whether a hero has
/// one, is not known to the simulator). Other lists hold 1 to 8 opaque
/// elements (8 is arbitrary).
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
            .filter(|&k| {
                role.is_none_or(|r| finish(seed ^ (hero_key(hero_enum, hero_enum, k) + 1)) % 3 == r)
            })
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

    /// Hudson sits in the middle of the alphabetical hero list, but no
    /// older hero's key moves: results for programs that never name him
    /// stay as they were.
    #[test]
    fn a_newer_hero_does_not_move_the_keys_of_the_others() {
        let c = catalog();
        let e = c.enum_by_name("Hero").unwrap();
        let en = c.enum_(e);
        let hudson = en.variant("Hudson").unwrap();
        assert!(usize::from(hudson) + 1 < en.variants.len(), "not last");
        assert!(hero_key(e, e, hudson) >= 0x1_0000);
        assert!(!older_heroes(e).contains(&hudson));
        assert_eq!(older_heroes(e).len() + 1, en.variants.len());
        for (rank, &k) in older_heroes(e).iter().enumerate() {
            assert_eq!(
                hero_key(e, e, k),
                rank as u64,
                "{}",
                en.variants[usize::from(k)].ident
            );
        }
        // Another enum's value is its own index.
        let t = c.enum_by_name("Team").unwrap();
        assert_eq!(hero_key(t, e, 2), 2);
    }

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
        assert_eq!(n, 107);
    }

    #[test]
    fn a_slow_draw_holds_for_its_ticks_and_values_change_apart() {
        let c = catalog();
        let a = c.value_by_ident("has_status").unwrap();
        let b = c.value_by_ident("number_of_deaths").unwrap();
        let edge = |v: ValueId| {
            (1..=SLOW_TICKS)
                .find(|&t| slow_epoch(v, t) != slow_epoch(v, t - 1))
                .unwrap()
        };
        let (ea, eb) = (edge(a), edge(b));
        assert_ne!(ea, eb);
        // One draw for SLOW_TICKS ticks from each edge.
        for t in ea..ea + SLOW_TICKS {
            assert_eq!(slow_epoch(a, t), slow_epoch(a, ea));
        }
        assert_ne!(slow_epoch(a, ea + SLOW_TICKS), slow_epoch(a, ea));
    }

    #[test]
    fn numbers_hash_whole_values_exactly_and_minus_zero_as_zero() {
        let k = |n: f64| {
            let mut h = 0;
            key(&Value::Num(n), &mut h);
            h
        };
        assert_eq!(k(0.0), k(-0.0));
        assert_eq!(k(f64::NAN), k(0.0));
        // Whole numbers past 2^16 stay apart (a bucket of 15 bits would
        // join them).
        assert_ne!(k(70000.0), k(70001.0));
        assert_ne!(k(1.0e7), k(1.0e7 + 1.0));
        // Fractions within a bucket hash alike; across its edge they do
        // not: the bucket of 1000.25 spans 1000.25 to 1000.265625.
        assert_eq!(k(1000.25), k(1000.26));
        assert_ne!(k(1000.25), k(1000.2499));
        // Beyond 32-bit range: total, and apart from the largest f32.
        assert_ne!(k(1.0e39), k(2.0e39));
        assert_eq!(k(f64::INFINITY), k(f64::INFINITY));
    }

    #[test]
    fn numbers_hash_alike_to_the_last_bits() {
        let k = |n: f64| {
            let mut h = 0;
            key(&Value::Num(n), &mut h);
            h
        };
        assert_eq!(k(1000.5), k(1000.5 + 6e-5));
        assert_ne!(k(1000.5), k(1001.5));
    }
}
