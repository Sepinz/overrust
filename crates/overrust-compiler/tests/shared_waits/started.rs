//! Runs that `start_rule` makes, and the filters of the rules around them.

use super::*;

/// A bot that is Ana, then Mercy a second later.
const HEROES: &str = "rule \"bot\" {
        create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(0, 0, 0), vector(0, 0, 1));
        wait(1.5);
        start_forcing_player_to_be_hero(players_in_slot(3, Team::Team2), Hero::Mercy);
    }";
const ANA: &str = "on each_player(team: Team2, player: Ana)";
const MERCY: &str = "on each_player(team: Team2, player: Mercy)";

/// A started run is no instance of the rule that starts it: nothing
/// measured says that it ends when its player stops matching that rule's
/// filter, and in the simulator it goes on.
#[test]
fn a_started_run_outlives_its_starters_filter() {
    let src = format!(
        "#[subroutine(player)] fn slow() {{ let kept = feed; wait(3); check(kept, ran + 1); }}
        rule \"ana\" {ANA} {{ feed = 1; start_rule(slow, StartRuleBehavior::DoNothing); }}
        rule \"mercy\" {MERCY} {{ feed = 2; slow(); }} {HEROES}"
    );
    goes_wrong(run_scripted(&src), &src, &["kept"]);
}

/// Two rules' own runs do end: Ana's is over when Mercy's begins.
#[test]
fn a_change_of_hero_ends_the_rules_run() {
    let src = format!(
        "#[subroutine(player)] fn slow() {{ let kept = feed; wait(3); check(kept, feed); }}
        rule \"ana\" {ANA} {{ feed = 1; slow(); }}
        rule \"mercy\" {MERCY} {{ feed = 2; slow(); }} {HEROES}"
    );
    goes_right(run_scripted(&src), &src);
}

/// Rules with different filters that start one subroutine: one run for
/// each player, restarted or left alone, so a set for each player is safe.
#[test]
fn rules_with_different_filters_start_one_subroutine() {
    let src = format!(
        "#[subroutine(player)] fn slow() {{ let kept = feed; wait(3); check(kept, feed); }}
        rule \"ana\" {ANA} {{ feed = 1; start_rule(slow, StartRuleBehavior::RestartRule); }}
        rule \"mercy\" {MERCY} {{ feed = 2; start_rule(slow, StartRuleBehavior::RestartRule); }} {HEROES}"
    );
    goes_right(run_scripted(&src), &src);
}

/// With one global set, even a rule for one slot clashes with itself: the
/// run it started goes on when another player takes the slot.
#[test]
fn a_slots_started_run_outlives_its_player() {
    let src = "#[subroutine(global)] fn slow() { let kept = feed; wait(3); check(kept, ran + 1); }
        rule \"slot\" on each_player(team: Team2, player: Slot3) {
            feed += 1; start_rule(slow, StartRuleBehavior::DoNothing);
        }
        rule \"bots\" {
            create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(0, 0, 0), vector(0, 0, 1));
            wait(1);
            move_player_to_team(players_in_slot(3, Team::Team2), Team::Team1, 4);
            wait(0.5);
            create_dummy_bot(Hero::Ana, Team::Team2, 3, vector(0, 0, 0), vector(0, 0, 1));
        }";
    let d = goes_wrong(run_scripted(src), src, &["kept"]);
    assert_eq!(
        d.message,
        "`slow` reads `kept` after a wait, and `start_rule(slow, ..)` in rule \"slot\" can overlap itself: if another player takes the slot during the wait, their run overwrites it"
    );
}
