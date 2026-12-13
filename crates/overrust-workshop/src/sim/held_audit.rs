//! The audit of every Workshop action against every held value
//! (`held.rs`): what each action that changes a held value does to it,
//! and, for every other catalog action, the review that found it changes
//! none, with the reason. A test checks that each catalog action is in
//! exactly one place.

use super::held::{Change, Lasts, Of, Range, SPECS, Source, To};
use overrust_catalog::catalog;

const POOLS: &str =
    "the world's Max Health does not count health pools either: the world ignores them";
const PHASES: &str = "the phases stay false: the simulator's game is always in progress";
const RESET: &str = "the counts and statistics are not reset";
const PRESENCE: &str = "the world keeps the player in the match: the world ignores it";
const UNFORCED: &str =
    "stopping a forced hero is not modelled: the scripted world keeps the forced hero";
const OVER_TIME: &str = "damage and healing over time are not modelled";

/// Every action that changes a held value in game, and what the simulator
/// does about it. Creating and destroying tracked entities (`entities.rs`)
/// changes `Entity Exists` (derived) and is not repeated here; nor are the
/// world's damage, healing and deaths (module docs).
pub(crate) const CHANGES: &[(&str, Of, Change)] = {
    use Change::{Derived, NotFollowed, Redraws, Sets};
    use Of::{MatchState, Phases, Statistics, Value as V};
    &[
        (
            "set_max_ammo",
            V("max_ammo"),
            Sets {
                to: To::Arg(2),
                key: Some(1),
                lasts: Lasts::SameHero,
            },
        ),
        (
            "set_player_allowed_heroes",
            V("allowed_heroes"),
            Sets {
                to: To::Heroes(1),
                key: None,
                lasts: Lasts::Always,
            },
        ),
        (
            "reset_player_hero_availability",
            V("allowed_heroes"),
            Sets {
                to: To::AllHeroes,
                key: None,
                lasts: Lasts::Always,
            },
        ),
        (
            "set_status",
            V("has_status"),
            Sets {
                to: To::True,
                key: Some(2),
                lasts: Lasts::Seconds(3),
            },
        ),
        (
            "clear_status",
            V("has_status"),
            Sets {
                to: To::False,
                key: Some(1),
                lasts: Lasts::Always,
            },
        ),
        (
            "set_weapon",
            V("weapon"),
            Sets {
                to: To::Arg(1),
                key: None,
                lasts: Lasts::SameHero,
            },
        ),
        ("set_max_health", V("max_health_of_type"), Derived),
        (
            "add_health_pool_to_player",
            V("max_health_of_type"),
            NotFollowed(POOLS),
        ),
        (
            "remove_health_pool_from_player",
            V("max_health_of_type"),
            NotFollowed(POOLS),
        ),
        (
            "remove_all_health_pools_from_player",
            V("max_health_of_type"),
            NotFollowed(POOLS),
        ),
        // The world models damage, healing and deaths (`world.rs`): the
        // statistics of the players involved follow them (`held.rs`).
        ("damage", Statistics, Derived),
        ("heal", Statistics, Derived),
        ("kill", Statistics, Derived),
        ("start_damage_over_time", Statistics, NotFollowed(OVER_TIME)),
        ("start_heal_over_time", Statistics, NotFollowed(OVER_TIME)),
        // The hero a player plays: modelled in the scripted world, ignored
        // in the others. These values are kept per hero, and a value an
        // action set ends when the hero changes.
        (
            "start_forcing_player_to_be_hero",
            V("max_health_of_type"),
            Derived,
        ),
        ("start_forcing_player_to_be_hero", V("max_ammo"), Derived),
        ("start_forcing_player_to_be_hero", V("weapon"), Derived),
        (
            "start_forcing_player_to_be_hero",
            V("is_duplicating"),
            Derived,
        ),
        (
            "start_forcing_player_to_be_hero",
            V("hero_being_duplicated"),
            Derived,
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("max_health_of_type"),
            NotFollowed(UNFORCED),
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("max_ammo"),
            NotFollowed(UNFORCED),
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("weapon"),
            NotFollowed(UNFORCED),
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("is_duplicating"),
            NotFollowed(UNFORCED),
        ),
        (
            "stop_forcing_player_to_be_hero",
            V("hero_being_duplicated"),
            NotFollowed(UNFORCED),
        ),
        // Who is in the match: modelled in the scripted and bot worlds.
        ("create_dummy_bot", V("entity_exists"), Derived),
        ("destroy_dummy_bot", V("entity_exists"), Derived),
        ("destroy_all_dummy_bots", V("entity_exists"), Derived),
        ("remove_player", V("entity_exists"), NotFollowed(PRESENCE)),
        // A player moved to another team may drop or pass on a flag; what
        // the game does is not known, so the flags are drawn again.
        ("move_player_to_team", V("is_flag_at_base"), Redraws),
        ("move_player_to_team", V("is_flag_being_carried"), Redraws),
        ("move_player_to_team", V("player_carrying_flag"), Redraws),
        ("declare_round_victory", MatchState, Redraws),
        ("declare_round_draw", MatchState, Redraws),
        ("declare_match_draw", MatchState, Redraws),
        ("declare_player_victory", MatchState, Redraws),
        ("declare_team_victory", MatchState, Redraws),
        ("go_to_assemble_heroes", MatchState, Redraws),
        ("restart_match", MatchState, Redraws),
        ("start_game_mode", MatchState, Redraws),
        ("return_to_lobby", MatchState, Redraws),
        ("restart_match", Statistics, NotFollowed(RESET)),
        ("start_game_mode", Statistics, NotFollowed(RESET)),
        ("return_to_lobby", Statistics, NotFollowed(RESET)),
        ("declare_round_victory", Phases, NotFollowed(PHASES)),
        ("declare_round_draw", Phases, NotFollowed(PHASES)),
        ("declare_match_draw", Phases, NotFollowed(PHASES)),
        ("declare_player_victory", Phases, NotFollowed(PHASES)),
        ("declare_team_victory", Phases, NotFollowed(PHASES)),
        ("go_to_assemble_heroes", Phases, NotFollowed(PHASES)),
        ("restart_match", Phases, NotFollowed(PHASES)),
        ("start_game_mode", Phases, NotFollowed(PHASES)),
        ("return_to_lobby", Phases, NotFollowed(PHASES)),
        (
            "enable_built_in_game_mode_completion",
            Phases,
            NotFollowed(PHASES),
        ),
        (
            "disable_built_in_game_mode_completion",
            Phases,
            NotFollowed(PHASES),
        ),
    ]
};

/// Held values the world's damage, healing and deaths draw again, for the
/// players involved: what they add is not modelled.
pub(crate) const BY_WORLD: [&str; 2] = ["player_stat", "player_hero_stat"];

/// Held values no action changes: play the simulator does not model
/// changes them.
pub(crate) const NO_ACTION: &[&str] = &["is_portrait_on_fire"];

/// Every other catalog action, reviewed against every held value and found
/// to change none in the simulator, by group, with the reason. Where the
/// game may change a held value and the simulator does not follow, the
/// reason says so (the qualification note lists these as limitations).
pub(crate) const REVIEWED: &[(&str, &[&str])] = &[
    (
        "control flow, waits, subroutines and rules: no game state",
        &[
            "wait",
            "wait_until",
            "abort",
            "abort_if",
            "abort_if_condition_is_false",
            "abort_if_condition_is_true",
            "loop",
            "loop_if",
            "loop_if_condition_is_false",
            "loop_if_condition_is_true",
            "skip",
            "skip_if",
            "if",
            "else_if",
            "else",
            "end",
            "while",
            "for_global_var",
            "for_player_var",
            "break",
            "continue",
            "call_subroutine",
            "start_rule",
        ],
    ),
    (
        "variables and chases: the workshop's own state",
        &[
            "set_global_var",
            "set_global_var_at_index",
            "modify_global_var",
            "modify_global_var_at_index",
            "chase_global_var_at_rate",
            "chase_global_var_over_time",
            "stop_chasing_global_var",
            "set_player_var",
            "set_player_var_at_index",
            "modify_player_var",
            "modify_player_var_at_index",
            "chase_player_var_at_rate",
            "chase_player_var_over_time",
            "stop_chasing_player_var",
        ],
    ),
    (
        "messages, texts, icons and effects, and the inspector: what players see; `Entity Exists` of the entities the simulator tracks follows their creation and destruction (`entities.rs`), and no other held value",
        &[
            "big_message",
            "small_message",
            "create_hud_text",
            "create_in_world_text",
            "create_progress_bar_hud_text",
            "create_progress_bar_in_world_text",
            "destroy_hud_text",
            "destroy_all_hud_text",
            "destroy_in_world_text",
            "destroy_all_in_world_text",
            "destroy_progress_bar_hud_text",
            "destroy_all_progress_bar_hud_text",
            "destroy_progress_bar_in_world_text",
            "destroy_all_progress_bar_in_world_text",
            "set_objective_description",
            "log_to_inspector",
            "enable_inspector_recording",
            "disable_inspector_recording",
            "communicate",
            "create_effect",
            "create_beam_effect",
            "play_effect",
            "create_icon",
            "destroy_effect",
            "destroy_all_effects",
            "destroy_icon",
            "destroy_all_icons",
        ],
    ),
    (
        "projectiles: one ends by itself, untracked; its `Entity Exists` is one held draw",
        &[
            "create_projectile",
            "create_homing_projectile",
            "create_projectile_effect",
        ],
    ),
    (
        "health and life, modelled by the world without a statistic: setting health is neither damage nor healing (assumed); what a death, resurrection or respawn clears in game (statuses, a set maximum, duplication) is not established and not modelled; not recorded as ignored, since the world runs these actions, and a held value read after one is still `oracle:<value>`",
        &[
            "resurrect",
            "respawn",
            "set_player_health",
            "stop_damage_over_time",
            "stop_all_damage_over_time",
            "stop_heal_over_time",
            "stop_all_heal_over_time",
        ],
    ),
    (
        "how much damage, healing and knockback amount to: a statistic grows by a drawn step whatever the amount (assumed), and the world credits no environmental kills",
        &[
            "start_damage_modification",
            "stop_damage_modification",
            "stop_all_damage_modifications",
            "start_healing_modification",
            "stop_healing_modification",
            "stop_all_healing_modifications",
            "set_environment_credit_player",
            "set_damage_dealt",
            "set_damage_received",
            "set_healing_dealt",
            "set_healing_received",
            "set_knockback_dealt",
            "set_knockback_received",
        ],
    ),
    (
        "assists: `Assist Count` is modelled (`entities.rs`); the assist statistics are drawn and do not follow them (not modelled; not recorded as ignored, since the world runs these actions, and a statistic read is still `oracle:<value>`)",
        &["start_assist", "stop_assist", "stop_all_assists"],
    ),
    (
        "movement, facing, camera and scale: values that change per tick",
        &[
            "set_invisible",
            "teleport",
            "apply_impulse",
            "set_move_speed",
            "set_gravity",
            "set_jump_vertical_speed",
            "set_aim_speed",
            "set_projectile_speed",
            "set_projectile_gravity",
            "set_facing",
            "start_facing",
            "stop_facing",
            "start_accelerating",
            "stop_accelerating",
            "start_forcing_player_position",
            "stop_forcing_player_position",
            "start_throttle_in_direction",
            "stop_throttle_in_direction",
            "start_forcing_throttle",
            "stop_forcing_throttle",
            "start_transforming_throttle",
            "stop_transforming_throttle",
            "start_camera",
            "stop_camera",
            "attach_players",
            "detach_players",
            "start_scaling_player",
            "stop_scaling_player",
            "start_scaling_barriers",
            "stop_scaling_barriers",
            "set_slow_motion",
            "disable_movement_collision_with_environment",
            "enable_movement_collision_with_environment",
            "disable_movement_collision_with_players",
            "enable_movement_collision_with_players",
        ],
    ),
    (
        "buttons, abilities, ultimate charge and ammunition: values that change per tick (`Max Ammo` is not the ammunition held)",
        &[
            "allow_button",
            "disallow_button",
            "press_button",
            "start_holding_button",
            "stop_holding_button",
            "cancel_primary_action",
            "set_ability_cooldown",
            "set_ability_charge",
            "set_ability_resource",
            "set_ability_1_enabled",
            "set_ability_2_enabled",
            "set_primary_fire_enabled",
            "set_secondary_fire_enabled",
            "set_ultimate_ability_enabled",
            "set_melee_enabled",
            "set_jump_enabled",
            "set_crouch_enabled",
            "set_reload_enabled",
            "set_ultimate_charge",
            "set_ammo",
        ],
    ),
    (
        "a bot's name, a hero preloaded, where and when players respawn: no held value",
        &[
            "start_forcing_dummy_bot_name",
            "stop_forcing_dummy_bot_name",
            "preload_hero",
            "set_respawn_max_time",
            "start_forcing_spawn_room",
            "stop_forcing_spawn_room",
            "disable_built_in_game_mode_respawning",
            "enable_built_in_game_mode_respawning",
        ],
    ),
    (
        "what players see and hear: no held value",
        &[
            "start_forcing_player_outlines",
            "stop_forcing_player_outlines",
            "start_modifying_hero_voice_lines",
            "stop_modifying_hero_voice_lines",
            "disable_nameplates",
            "enable_nameplates",
            "disable_death_spectate_all_players",
            "enable_death_spectate_all_players",
            "disable_death_spectate_target_hud",
            "enable_death_spectate_target_hud",
            "disable_game_mode_hud",
            "enable_game_mode_hud",
            "disable_game_mode_in_world_ui",
            "enable_game_mode_in_world_ui",
            "disable_hero_hud",
            "enable_hero_hud",
            "disable_kill_feed",
            "enable_kill_feed",
            "disable_messages",
            "enable_messages",
            "disable_scoreboard",
            "enable_scoreboard",
            "disable_text_chat",
            "enable_text_chat",
            "disable_voice_chat",
            "enable_voice_chat",
            "disable_built_in_game_mode_announcer",
            "enable_built_in_game_mode_announcer",
            "disable_built_in_game_mode_music",
            "enable_built_in_game_mode_music",
        ],
    ),
    (
        "the mode's own scoring, the match time and scores: in game they change the match's state only through play (a capture, time running out, a score limit), which the simulator does not model; the match's state holds until an action changes the match (not modelled, except that `Set Match Time` is followed: `Match Time` counts down from it, `world.match-time`. The score actions are run by the scripted world and recorded as ignored in the others (`SCRIPTED_ONLY`); `Pause Match Time` and `Unpause Match Time` are recorded as ignored (`IGNORED`); the scoring toggles are neither run nor recorded. In every world a match value read afterwards, other than `Match Time` after a `Set Match Time`, is still `oracle:<value>`)",
        &[
            "disable_built_in_game_mode_scoring",
            "enable_built_in_game_mode_scoring",
            "pause_match_time",
            "unpause_match_time",
            "set_match_time",
            "modify_player_score",
            "set_player_score",
            "modify_team_score",
            "set_team_score",
        ],
    ),
];

/// The audit as `docs/fidelity.md` lists it.
pub(crate) fn describe(s: &mut String) {
    use std::fmt::Write as _;
    let c = catalog();
    let value = |i: &str| {
        c.value_by_ident(i)
            .map_or_else(|| i.to_string(), |v| c.value(v).wname.to_string())
    };
    let action = |i: &str| {
        c.action_by_ident(i)
            .map_or_else(|| i.to_string(), |a| c.action(a).wname.to_string())
    };
    let _ = writeln!(
        s,
        "\nWhat each held value is kept for, the numbers a draw takes (bounds are arbitrary unless the definition gives them), and where it comes from (`sim/held.rs`). A value is kept for each player it names, each entity, or the match, and for each variant (a status, a clip); an action reaches only the values its row below names, for the players of its first argument, or the match.\n"
    );
    let _ = writeln!(
        s,
        "| Value | Kept for | Numbers | Per hero | Source |\n|---|---|---|---|---|"
    );
    for sp in SPECS {
        let range = match sp.range {
            Range::Any => "-".to_string(),
            Range::Whole(a, b) => format!("whole, {a} to {b}"),
        };
        let source = match sp.source {
            Source::Drawn => "drawn".to_string(),
            Source::Derived => "derived".to_string(),
            Source::Joint(g) => format!("drawn with {g:?}"),
        };
        let hero = if sp.per_hero { "yes" } else { "-" };
        let _ = writeln!(
            s,
            "| `{}` | {:?} | {range} | {hero} | {source} |",
            value(sp.value),
            sp.scope
        );
    }
    let _ = writeln!(s, "\n| Action | Value | Change |\n|---|---|---|");
    for &(a, of, change) in CHANGES {
        let of = match of {
            Of::Value(v) => format!("`{}`", value(v)),
            Of::MatchState => "the round, objectives, sides and flags".to_string(),
            Of::Statistics => "the counts and statistics".to_string(),
            Of::Phases => "the phases".to_string(),
        };
        let change = match change {
            Change::Sets { to, key, lasts } => {
                let to = match to {
                    To::Arg(i) | To::Heroes(i) => format!("argument {}", i + 1),
                    To::AllHeroes => "every hero".to_string(),
                    To::True => "true".to_string(),
                    To::False => "false".to_string(),
                };
                let key = key.map_or(String::new(), |k| format!(", for argument {}", k + 1));
                let lasts = match lasts {
                    Lasts::Always => "until set again".to_string(),
                    Lasts::SameHero => "until the hero changes".to_string(),
                    Lasts::Seconds(i) => {
                        format!("for argument {} seconds, then false until set again", i + 1)
                    }
                };
                format!("sets it to {to}{key}, {lasts}")
            }
            Change::Redraws => "drawn again (the result is not known)".to_string(),
            Change::Derived => {
                "follows the modelled state it is kept by (the hero played, `Max Health`, who is in the match)".to_string()
            }
            Change::NotFollowed(why) => format!("not followed, recorded as ignored: {why}"),
        };
        let _ = writeln!(s, "| `{}` | {of} | {change} |", action(a));
    }
    let world: Vec<String> = BY_WORLD
        .iter()
        .map(|&i| format!("`{}`", value(i)))
        .collect();
    let none: Vec<String> = NO_ACTION
        .iter()
        .map(|&i| format!("`{}`", value(i)))
        .collect();
    let _ = writeln!(
        s,
        "\nCreating and destroying the entities the simulator tracks changes `Entity Exists`. A death the world makes adds one death to the victim and (assumed) one elimination and one final blow to the player credited; the world's damage, healing and deaths draw {} again for the players involved, every statistic (which ones move is not modelled). `Set Player Allowed Heroes` leaving out the hero a player plays is recorded as ignored: the game would change the hero. Held values no action changes (play the simulator does not model changes them): {}; and every static value.",
        world.join(" and "),
        none.join(", ")
    );
    let _ = writeln!(
        s,
        "\nEvery other action was reviewed against every held value and changes none in the simulator:\n"
    );
    for (why, list) in REVIEWED {
        let names: Vec<String> = list.iter().map(|&i| format!("`{}`", action(i))).collect();
        let _ = writeln!(s, "* {}: {why}.", names.join(", "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every catalog action is audited (a row of [`CHANGES`]) or reviewed
    /// (in [`REVIEWED`]), never both, and each name is a catalog action:
    /// an action added to the catalog fails here until someone reviews it.
    #[test]
    fn every_catalog_action_is_audited_or_reviewed_once() {
        let c = catalog();
        let mut seen = vec![0u8; c.actions.len()];
        let mut audited = vec![false; c.actions.len()];
        for &(a, _, _) in CHANGES {
            let id = c.action_by_ident(a).unwrap_or_else(|| panic!("{a}"));
            audited[usize::from(id.0)] = true;
        }
        for (k, a) in audited.iter().enumerate() {
            seen[k] += u8::from(*a);
        }
        for (_, list) in REVIEWED {
            for &a in *list {
                let id = c.action_by_ident(a).unwrap_or_else(|| panic!("{a}"));
                seen[usize::from(id.0)] += 1;
            }
        }
        for (k, n) in seen.iter().enumerate() {
            let ident = c.action(overrust_catalog::ActionId(k as u16)).ident;
            assert_eq!(*n, 1, "{ident} is in {n} places");
        }
    }
}
