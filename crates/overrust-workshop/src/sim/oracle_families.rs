//! What each held oracle stand-in follows (`oracle.rs`): the audit of
//! every held value against every catalog action that changes it in game,
//! and the counters that move when one runs. A stand-in of a family is
//! drawn again when its family's counter moves, for the players the
//! action names or for the match, so that a program that sets a value
//! (`Set Status`, `Set Max Ammo`, `Destroy Effect`) does not read the
//! draw from before. Families are separate: `Set Max Health` does not
//! redraw `Max Ammo` or `Allowed Heroes`.

use super::oracle::players_in;
use super::value::Value;
use overrust_catalog::{ActionId, ValueId, catalog};
use std::collections::HashMap;
use std::sync::OnceLock;

/// What a held value follows: the actions (and world events) that change
/// it in game. Each family has its own counter, per player or for the
/// match, and a held stand-in of the family is drawn again when its
/// counter moves (`Sim::oracle_typed`). The audit of every held value
/// against every catalog action is [`FAMILY_OF`], [`AFFECTS`],
/// [`NOT_FOLLOWED`] and [`NO_ACTION`]; a test checks that they cover
/// every held value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    /// A player's maximum health of a type.
    Health,
    /// A player's maximum ammo.
    Ammo,
    /// The heroes a player may play.
    Heroes,
    /// A player's statuses.
    Status,
    /// A player's weapon.
    Weapon,
    /// A player's statistics: deaths, eliminations, final blows, stats,
    /// assists.
    Stats,
    /// Whether entities exist (match-wide).
    Entities,
    /// Which heroes are played (match-wide).
    Roster,
    /// The round, objectives, control points and flags (match-wide).
    Match,
}

/// Families, for the counters.
pub(crate) const FAMILIES: usize = 9;

impl Family {
    /// Counted per player (otherwise for the match).
    pub(crate) fn per_player(self) -> bool {
        matches!(
            self,
            Family::Health
                | Family::Ammo
                | Family::Heroes
                | Family::Status
                | Family::Weapon
                | Family::Stats
        )
    }
}

/// The family of each held value that an action can change.
pub(crate) const FAMILY_OF: &[(&str, Family)] = &[
    ("max_health_of_type", Family::Health),
    ("max_ammo", Family::Ammo),
    ("allowed_heroes", Family::Heroes),
    ("has_status", Family::Status),
    ("weapon", Family::Weapon),
    ("number_of_deaths", Family::Stats),
    ("number_of_eliminations", Family::Stats),
    ("number_of_final_blows", Family::Stats),
    ("player_stat", Family::Stats),
    ("player_hero_stat", Family::Stats),
    ("assist_count", Family::Stats),
    ("entity_exists", Family::Entities),
    ("is_hero_being_played", Family::Roster),
    ("match_round", Family::Match),
    ("is_team_on_offense", Family::Match),
    ("is_team_on_defense", Family::Match),
    ("is_control_mode_point_locked", Family::Match),
    ("control_mode_scoring_team", Family::Match),
    ("objective_index", Family::Match),
    ("objective_position", Family::Match),
    ("is_objective_complete", Family::Match),
    ("is_flag_at_base", Family::Match),
    ("is_flag_being_carried", Family::Match),
    ("is_ctf_mode_in_sudden_death", Family::Match),
    ("player_carrying_flag", Family::Match),
];

/// Held values no catalog action changes: what changes them in game is
/// play the simulator does not model (an Echo duplicating, a portrait on
/// fire), and they hold as their class says. Static values are here by
/// class: no action changes a map, a mode, slots, icons or hero lists.
pub(crate) const NO_ACTION: &[&str] = &[
    "is_duplicating",
    "hero_being_duplicated",
    "is_portrait_on_fire",
];

/// Whom an action's change reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// The players of its first argument.
    Players,
    /// The owner of the health pool its first argument names, if this run
    /// made it; otherwise every player.
    Pool,
    /// The match (a match-wide family).
    Match,
}

/// The actions that change a held value's family in game. A modelled
/// death (`Damage` to 0, `Kill`, a world's death) moves the victim's and
/// the credited player's [`Family::Stats`] as well.
pub(crate) const AFFECTS: &[(&str, Family, Target)] = &[
    ("set_max_health", Family::Health, Target::Players),
    ("add_health_pool_to_player", Family::Health, Target::Players),
    (
        "remove_all_health_pools_from_player",
        Family::Health,
        Target::Players,
    ),
    (
        "remove_health_pool_from_player",
        Family::Health,
        Target::Pool,
    ),
    ("set_max_ammo", Family::Ammo, Target::Players),
    ("set_player_allowed_heroes", Family::Heroes, Target::Players),
    (
        "reset_player_hero_availability",
        Family::Heroes,
        Target::Players,
    ),
    ("set_status", Family::Status, Target::Players),
    ("clear_status", Family::Status, Target::Players),
    ("set_weapon", Family::Weapon, Target::Players),
    // A hero change changes the hero's maxima and weapon, and who plays
    // which hero.
    (
        "start_forcing_player_to_be_hero",
        Family::Health,
        Target::Players,
    ),
    (
        "start_forcing_player_to_be_hero",
        Family::Ammo,
        Target::Players,
    ),
    (
        "start_forcing_player_to_be_hero",
        Family::Weapon,
        Target::Players,
    ),
    (
        "start_forcing_player_to_be_hero",
        Family::Roster,
        Target::Match,
    ),
    (
        "stop_forcing_player_to_be_hero",
        Family::Health,
        Target::Players,
    ),
    (
        "stop_forcing_player_to_be_hero",
        Family::Ammo,
        Target::Players,
    ),
    (
        "stop_forcing_player_to_be_hero",
        Family::Weapon,
        Target::Players,
    ),
    (
        "stop_forcing_player_to_be_hero",
        Family::Roster,
        Target::Match,
    ),
    ("move_player_to_team", Family::Roster, Target::Match),
    ("remove_player", Family::Roster, Target::Match),
    ("create_dummy_bot", Family::Roster, Target::Match),
    ("destroy_dummy_bot", Family::Roster, Target::Match),
    ("destroy_all_dummy_bots", Family::Roster, Target::Match),
    ("set_player_score", Family::Stats, Target::Players),
    ("modify_player_score", Family::Stats, Target::Players),
    ("create_dummy_bot", Family::Entities, Target::Match),
    ("destroy_dummy_bot", Family::Entities, Target::Match),
    ("destroy_all_dummy_bots", Family::Entities, Target::Match),
    ("create_hud_text", Family::Entities, Target::Match),
    ("create_in_world_text", Family::Entities, Target::Match),
    (
        "create_progress_bar_hud_text",
        Family::Entities,
        Target::Match,
    ),
    (
        "create_progress_bar_in_world_text",
        Family::Entities,
        Target::Match,
    ),
    ("destroy_hud_text", Family::Entities, Target::Match),
    ("destroy_all_hud_text", Family::Entities, Target::Match),
    ("destroy_in_world_text", Family::Entities, Target::Match),
    ("destroy_all_in_world_text", Family::Entities, Target::Match),
    (
        "destroy_progress_bar_hud_text",
        Family::Entities,
        Target::Match,
    ),
    (
        "destroy_all_progress_bar_hud_text",
        Family::Entities,
        Target::Match,
    ),
    (
        "destroy_progress_bar_in_world_text",
        Family::Entities,
        Target::Match,
    ),
    (
        "destroy_all_progress_bar_in_world_text",
        Family::Entities,
        Target::Match,
    ),
    ("create_effect", Family::Entities, Target::Match),
    ("create_beam_effect", Family::Entities, Target::Match),
    ("create_icon", Family::Entities, Target::Match),
    ("create_projectile_effect", Family::Entities, Target::Match),
    ("destroy_effect", Family::Entities, Target::Match),
    ("destroy_all_effects", Family::Entities, Target::Match),
    ("destroy_icon", Family::Entities, Target::Match),
    ("destroy_all_icons", Family::Entities, Target::Match),
    ("declare_round_victory", Family::Match, Target::Match),
    ("declare_round_draw", Family::Match, Target::Match),
    ("declare_match_draw", Family::Match, Target::Match),
    ("declare_player_victory", Family::Match, Target::Match),
    ("declare_team_victory", Family::Match, Target::Match),
    ("go_to_assemble_heroes", Family::Match, Target::Match),
    ("restart_match", Family::Match, Target::Match),
    ("start_game_mode", Family::Match, Target::Match),
    ("return_to_lobby", Family::Match, Target::Match),
];

/// Actions that change a held value in game but that the simulator does
/// not follow, and why.
pub(crate) const NOT_FOLLOWED: &[(&str, &str)] = &[
    (
        "declare_round_victory",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "declare_round_draw",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "declare_match_draw",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "declare_player_victory",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "declare_team_victory",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "go_to_assemble_heroes",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "restart_match",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "start_game_mode",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "return_to_lobby",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "enable_built_in_game_mode_completion",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "disable_built_in_game_mode_completion",
        "the phases stay false: the simulator's game is always in progress",
    ),
    (
        "start_assist",
        "an assist counts only at a kill, which moves the statistics",
    ),
    (
        "stop_assist",
        "an assist counts only at a kill, which moves the statistics",
    ),
    (
        "stop_all_assists",
        "an assist counts only at a kill, which moves the statistics",
    ),
];

/// The family of a held value, if an action can change it.
pub(crate) fn family(v: ValueId) -> Option<Family> {
    static T: OnceLock<Vec<Option<Family>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![None; c.values.len()];
        for &(ident, f) in FAMILY_OF {
            if let Some(v) = c.value_by_ident(ident) {
                t[usize::from(v.0)] = Some(f);
            }
        }
        t
    })
    .get(usize::from(v.0))
    .copied()
    .flatten()
}

/// The families an action changes, and whom.
pub(crate) fn affects(id: ActionId) -> &'static [(Family, Target)] {
    static T: OnceLock<Vec<Vec<(Family, Target)>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![Vec::new(); c.actions.len()];
        for &(ident, f, to) in AFFECTS {
            if let Some(id) = c.action_by_ident(ident) {
                t[usize::from(id.0)].push((f, to));
            }
        }
        t
    })
    .get(usize::from(id.0))
    .map_or(&[], Vec::as_slice)
}

/// How often each family moved: per player and for the match. Every
/// counting mode runs the same actions, so the counters, and the draws,
/// are the same in each.
#[derive(Clone, Debug, Default)]
pub(crate) struct Moved {
    pub players: Vec<[u32; FAMILIES]>,
    pub matchwide: [u32; FAMILIES],
    /// The players each health pool made in this run was added to.
    pools: HashMap<u64, Vec<usize>>,
    /// Per player, whether `Set Player Allowed Heroes` restricted the
    /// heroes since the start or the last `Reset Player Hero
    /// Availability`.
    heroes_set: Vec<bool>,
}

impl Moved {
    pub(crate) fn new(players: usize) -> Moved {
        Moved {
            players: vec![[0; FAMILIES]; players],
            heroes_set: vec![false; players],
            ..Moved::default()
        }
    }

    fn bump(&mut self, f: Family, p: usize) {
        if let Some(c) = self.players.get_mut(p) {
            c[f as usize] += 1;
        }
    }

    /// An action ran with these arguments; `made` is the handle of what
    /// it created, if anything.
    pub(crate) fn action(&mut self, id: ActionId, args: &[Value], made: Option<u64>) {
        let mut first = Vec::new();
        if let Some(a) = args.first() {
            players_in(a, &mut first);
        }
        let first: Vec<usize> = first.into_iter().map(usize::from).collect();
        match catalog().action(id).ident {
            "add_health_pool_to_player" => {
                if let Some(h) = made {
                    self.pools.insert(h, first.clone());
                }
            }
            i @ ("set_player_allowed_heroes" | "reset_player_hero_availability") => {
                for &p in &first {
                    if let Some(s) = self.heroes_set.get_mut(p) {
                        *s = i == "set_player_allowed_heroes";
                    }
                }
            }
            _ => {}
        }
        for &(f, to) in affects(id) {
            match to {
                Target::Players => first.iter().for_each(|&p| self.bump(f, p)),
                Target::Pool => {
                    let owners = match args.first() {
                        Some(Value::Opaque(h)) => self.pools.get(h).cloned(),
                        _ => None,
                    };
                    match owners {
                        Some(ps) => ps.iter().for_each(|&p| self.bump(f, p)),
                        None => (0..self.players.len()).for_each(|p| self.bump(f, p)),
                    }
                }
                Target::Match => self.matchwide[f as usize] += 1,
            }
        }
    }

    /// A modelled death: the victim's statistics move, and those of the
    /// player credited.
    pub(crate) fn died(&mut self, victim: usize, by: Option<usize>) {
        self.bump(Family::Stats, victim);
        if let Some(k) = by.filter(|&k| k != victim) {
            self.bump(Family::Stats, k);
        }
    }

    /// Whether the heroes player `p` may play were restricted.
    pub(crate) fn heroes_set(&self, p: usize) -> bool {
        self.heroes_set.get(p).copied().unwrap_or(false)
    }

    /// The counter of family `f` for player `p`, or the match's.
    pub(crate) fn of(&self, f: Family, p: Option<usize>) -> u32 {
        if f.per_player() {
            p.and_then(|p| self.players.get(p))
                .map_or(0, |c| c[f as usize])
        } else {
            self.matchwide[f as usize]
        }
    }
}

/// The audit as `docs/fidelity.md` lists it.
pub(crate) fn describe(s: &mut String) {
    use std::fmt::Write as _;
    let c = catalog();
    let value = |i: &'static str| c.value_by_ident(i).map_or(i, |v| c.value(v).wname);
    let action = |i: &'static str| c.action_by_ident(i).map_or(i, |a| c.action(a).wname);
    let _ = writeln!(
        s,
        "\nWhat a held stand-in follows: it is drawn again when an action that changes its value in game runs (for the players of the action's first argument, or for the match), or when a modelled death moves a player's statistics (the victim's and the credited player's). `Remove Health Pool From Player` reaches the pool's owner when this run made the pool, otherwise every player.\n"
    );
    let _ = writeln!(s, "| Family | Values | Actions |\n|---|---|---|");
    for f in [
        Family::Health,
        Family::Ammo,
        Family::Heroes,
        Family::Status,
        Family::Weapon,
        Family::Stats,
        Family::Entities,
        Family::Roster,
        Family::Match,
    ] {
        let vs: Vec<String> = FAMILY_OF
            .iter()
            .filter(|&&(_, g)| g == f)
            .map(|&(i, _)| format!("`{}`", value(i)))
            .collect();
        let mut seen = Vec::new();
        let acts: Vec<String> = AFFECTS
            .iter()
            .filter(|&&(i, g, _)| {
                g == f && !seen.contains(&i) && {
                    seen.push(i);
                    true
                }
            })
            .map(|&(i, _, _)| format!("`{}`", action(i)))
            .collect();
        let whom = if f.per_player() {
            "per player"
        } else {
            "the match"
        };
        let _ = writeln!(
            s,
            "| {f:?} ({whom}) | {} | {} |",
            vs.join(", "),
            acts.join(", ")
        );
    }
    let none: Vec<String> = NO_ACTION
        .iter()
        .map(|&i| format!("`{}`", value(i)))
        .collect();
    let _ = writeln!(
        s,
        "\nHeld values no action changes (play the simulator does not model changes them): {}; and every static value.\n",
        none.join(", ")
    );
    let _ = writeln!(
        s,
        "Actions that change a held value in game but are not followed:\n"
    );
    for &(i, why) in NOT_FOLLOWED {
        let _ = writeln!(s, "* `{}`: {why}.", action(i));
    }
}

#[cfg(test)]
mod tests {
    use super::super::eval::{Op, ops};
    use super::super::oracle::{Hold, hold};
    use super::*;

    #[test]
    fn every_held_value_is_audited_once() {
        let c = catalog();
        for (i, op) in ops().iter().enumerate() {
            let v = ValueId(i as u16);
            if !matches!(op, Op::Oracle) {
                continue;
            }
            let ident = c.value(v).ident;
            let listed = FAMILY_OF.iter().filter(|&&(x, _)| x == ident).count()
                + NO_ACTION.iter().filter(|&&x| x == ident).count();
            match hold(v) {
                Hold::PerPlayer | Hold::Slow => assert_eq!(listed, 1, "{ident}"),
                // Static: no action changes it; phases: not followed.
                Hold::Static | Hold::Phase | Hold::PerTick => assert_eq!(listed, 0, "{ident}"),
            }
        }
    }

    #[test]
    fn the_audit_names_catalog_actions_and_every_family_is_used() {
        let c = catalog();
        for &(i, _, _) in AFFECTS {
            assert!(c.action_by_ident(i).is_some(), "{i}");
        }
        for &(i, _) in NOT_FOLLOWED {
            assert!(c.action_by_ident(i).is_some(), "{i}");
        }
        for &(i, f) in FAMILY_OF {
            let v = c.value_by_ident(i).unwrap_or_else(|| panic!("{i}"));
            assert_eq!(family(v), Some(f));
        }
        for f in 0..FAMILIES {
            assert!(FAMILY_OF.iter().any(|&(_, g)| g as usize == f), "{f}");
            assert!(AFFECTS.iter().any(|&(_, g, _)| g as usize == f), "{f}");
        }
    }

    fn act(ident: &str) -> ActionId {
        catalog().action_by_ident(ident).unwrap()
    }

    #[test]
    fn families_move_apart() {
        let mut m = Moved::new(3);
        m.action(act("set_max_health"), &[Value::Player(1)], None);
        // Health moved for player 1 only; ammo and heroes did not.
        assert_eq!(m.of(Family::Health, Some(1)), 1);
        assert_eq!(m.of(Family::Health, Some(0)), 0);
        assert_eq!(m.of(Family::Ammo, Some(1)), 0);
        assert_eq!(m.of(Family::Heroes, Some(1)), 0);
        // An array of players: each moves.
        let both = Value::array(vec![Value::Player(0), Value::Player(2)]);
        m.action(act("set_status"), &[both], None);
        assert_eq!([0, 1, 2].map(|p| m.of(Family::Status, Some(p))), [1, 0, 1]);
        // Match-wide families take no player.
        m.action(act("destroy_effect"), &[Value::Opaque(9)], None);
        assert_eq!(m.of(Family::Entities, None), 1);
        assert_eq!(m.of(Family::Entities, Some(2)), 1);
    }

    #[test]
    fn a_removed_pool_reaches_its_owner_or_else_everyone_but_only_for_health() {
        let mut m = Moved::new(3);
        m.action(
            act("add_health_pool_to_player"),
            &[Value::Player(2)],
            Some(77),
        );
        m.action(
            act("remove_health_pool_from_player"),
            &[Value::Opaque(77)],
            None,
        );
        assert_eq!([0, 1, 2].map(|p| m.of(Family::Health, Some(p))), [0, 0, 2]);
        // A pool this run did not make: every player's health family.
        m.action(
            act("remove_health_pool_from_player"),
            &[Value::Opaque(5)],
            None,
        );
        assert_eq!([0, 1, 2].map(|p| m.of(Family::Health, Some(p))), [1, 1, 3]);
        for f in [Family::Ammo, Family::Heroes, Family::Status, Family::Stats] {
            assert_eq!([0, 1, 2].map(|p| m.of(f, Some(p))), [0, 0, 0], "{f:?}");
        }
    }

    #[test]
    fn a_death_moves_the_victims_and_the_killers_statistics() {
        let mut m = Moved::new(3);
        m.died(0, Some(1));
        m.died(2, Some(2));
        m.died(2, None);
        assert_eq!([0, 1, 2].map(|p| m.of(Family::Stats, Some(p))), [1, 1, 2]);
        assert_eq!(m.of(Family::Health, Some(0)), 0);
    }
}
