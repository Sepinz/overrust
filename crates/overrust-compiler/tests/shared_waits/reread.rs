//! What the game goes on evaluating while a subroutine waits: chases,
//! texts, effects and `start_..` actions.

use super::*;

/// Every player's `mine` chases that player's number: `q` is read again
/// each tick of the wait.
fn chasing(how: &str) -> String {
    format!(
        "#[subroutine(global)] fn slow() {{
            let q = slot_of(event_player()) + 1;
            chase_player_var_at_rate(event_player(), mine, q, 100, ChaseRateReevaluation::{how});
            wait(1);
            stop_chasing_player_var(event_player(), mine);
        }}
        rule \"each\" {EACH} {{ slow(); check(event_player().mine, slot_of(event_player()) + 1); }}"
    )
}

#[test]
fn a_chase_reads_its_destination_during_the_wait() {
    let d = hazard(&chasing("DestinationAndRate"), &["q"]);
    assert!(
        d.message.contains("reads `q` during a wait"),
        "{}",
        d.message
    );
    assert!(
        d.notes.join("\n").contains("goes on evaluating"),
        "{:?}",
        d.notes
    );
    assert!(helps(&d, "`None`"), "{:?}", d.help);
}

#[test]
fn a_chase_that_is_not_re_evaluated() {
    safe(&chasing("None"));
}

/// Nothing shows that a chase keeps what `evaluate_once` gave: in the
/// simulator it does not.
#[test]
fn evaluate_once_in_a_chase() {
    let once = chasing("DestinationAndRate").replace("mine, q,", "mine, evaluate_once(q),");
    hazard(&once, &["q"]);
}

/// What `action` (with `q` in it) makes of a body that waits after it.
fn warns_of_q(action: &str) -> bool {
    let s = run(&format!(
        "#[subroutine(global)] fn slow() {{
            let q = slot_of(event_player()) + 1;
            {action}
            wait(1);
        }}
        rule \"each\" {EACH} {{ slow(); }}"
    ));
    s.w0109.iter().any(|d| d.message.contains("`q`"))
}

/// The parts an option names are read again, the others are not.
#[test]
fn every_kind_of_action_that_is_re_evaluated() {
    let me = "event_player()";
    for (action, again) in [
        (
            format!(
                "start_facing({me}, vector(q, 0, 0), 100, Relative::ToWorld, FacingReevaluation::DirectionAndTurnRate);"
            ),
            true,
        ),
        (
            format!(
                "start_facing({me}, vector(q, 0, 0), 100, Relative::ToWorld, FacingReevaluation::None);"
            ),
            false,
        ),
        (
            format!(
                "start_throttle_in_direction({me}, vector(1, 0, 0), q, Relative::ToWorld, ThrottleBehavior::ReplaceExistingThrottle, ThrottleReevaluation::DirectionAndMagnitude);"
            ),
            true,
        ),
        (
            format!(
                "start_throttle_in_direction({me}, vector(1, 0, 0), q, Relative::ToWorld, ThrottleBehavior::ReplaceExistingThrottle, ThrottleReevaluation::None);"
            ),
            false,
        ),
        (
            format!("create_hud_text({me}, q, reevaluation: HudReevaluation::VisibleToAndString);"),
            true,
        ),
        (
            format!("create_hud_text({me}, q, reevaluation: HudReevaluation::VisibleTo);"),
            false,
        ),
        (
            format!(
                "create_hud_text({me}, evaluate_once(q), reevaluation: HudReevaluation::VisibleToAndString);"
            ),
            false,
        ),
        (
            format!(
                "create_effect({me}, Effect::Sphere, Color::White, vector(q, 0, 0), 1, EffectReevaluation::VisibleToPositionAndRadius);"
            ),
            true,
        ),
        (
            format!(
                "create_effect({me}, Effect::Sphere, Color::White, vector(q, 0, 0), 1, EffectReevaluation::VisibleTo);"
            ),
            false,
        ),
        (format!("start_scaling_player({me}, q, true);"), true),
        (format!("start_scaling_player({me}, q, false);"), false),
        (format!("small_message({me}, q);"), false),
    ] {
        assert_eq!(warns_of_q(&action), again, "{action}");
    }
}

/// Only a wait of the body itself counts: what goes on reading a local
/// after the subroutine has ended is a limit the docs state.
#[test]
fn a_chase_started_after_the_last_wait() {
    let src = chasing("DestinationAndRate");
    let (wait, rest) = ("wait(1);", "stop_chasing_player_var(event_player(), mine);");
    let last = src.replace(rest, "").replace(wait, "");
    let last = last.replace("let q", "wait(0.1); let q");
    assert!(run(&last).w0109.is_empty());
}
