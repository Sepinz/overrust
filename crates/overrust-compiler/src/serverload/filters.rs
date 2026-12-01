//! O3: hero, team and slot conditions of `Each Player` rules move into
//! the event filter (`--experimental event-filter`).
//!
//! ```text
//! Ongoing - Each Player; All; All          Ongoing - Each Player; Team 2; Ana
//! Hero Of(Event Player) == Hero(Ana);  =>  Global.x > 1;
//! Team Of(Event Player) == Team 2;
//! Global.x > 1;
//! ```
//!
//! The game then never checks the rule for players who do not match. A
//! condition and a filter agree whenever the player's hero, team and slot
//! do not change. When they do, a condition is checked again and starts the
//! rule on its turning true; whether a filter does the same, and whether it
//! stops a running instance when it stops matching, is check A22. The
//! rewrite is restricted so that the second half cannot matter: only rules
//! whose actions cannot be running when the player changes (no `Wait`,
//! `Wait Until` or `Loop`, here or in a subroutine they call) and that never
//! read their own conditions (`Abort If Condition Is False` and the like).
//! What remains assumed is that a player who comes to match the filter
//! starts the rule as the condition turning true would (hero filters work
//! for players who pick their hero after joining, which every player
//! does). The simulator models filters that way (`sim/filter.rs`).
//!
//! Only `Ongoing - Each Player` rules whose filters are both `All`, with no
//! random value in a condition (the conditions before the moved one would
//! no longer be evaluated for players the filter turns away), and one
//! condition of each kind at most: a hero or (else) a slot condition for
//! the player filter, a team condition for the team filter.

use crate::hoist::is_random;
use overrust_catalog::{ValueId, catalog};
use overrust_workshop::Special;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Rule, Stmt, SubIdx};

/// Rewrites `prog`; returns how many rules changed.
pub fn run(prog: &mut Program) -> usize {
    let each = catalog().event_by_ident("ongoing_each_player");
    let mut changed = 0;
    for ri in 0..prog.rules.len() {
        let r = &prog.rules[ri];
        let EventHeader::Player {
            event,
            team,
            player,
        } = &r.event
        else {
            continue;
        };
        if Some(*event) != each || &**team != "All" || &**player != "All" || r.disabled {
            continue;
        }
        let event = *event;
        if r.conditions.iter().any(|&c| is_random(prog, c))
            || !settled(prog, &r.actions, &mut Vec::new())
        {
            continue;
        }
        let Some((team, player, keep)) = plan(prog, r) else {
            continue;
        };
        let r = &mut prog.rules[ri];
        r.conditions = keep;
        r.event = EventHeader::Player {
            event,
            team: team.unwrap_or_else(|| "All".into()),
            player: player.unwrap_or_else(|| "All".into()),
        };
        changed += 1;
    }
    changed
}

/// The new team and player filters, and the conditions left.
type Plan = (Option<Box<str>>, Option<Box<str>>, Vec<ExprId>);

fn plan(p: &Program, r: &Rule) -> Option<Plan> {
    let kinds: Vec<Option<Kind>> = r.conditions.iter().map(|&c| kind(p, c)).collect();
    let only = |f: fn(&Kind) -> bool| -> Option<usize> {
        let mut at = kinds
            .iter()
            .enumerate()
            .filter(|(_, k)| k.as_ref().is_some_and(f));
        let first = at.next()?.0;
        at.next().is_none().then_some(first)
    };
    let team = only(|k| matches!(k, Kind::Team(_)));
    let player =
        only(|k| matches!(k, Kind::Hero(_))).or_else(|| only(|k| matches!(k, Kind::Slot(_))));
    if team.is_none() && player.is_none() {
        return None;
    }
    let text = |i: Option<usize>| -> Option<Box<str>> {
        Some(match kinds[i?].as_ref()? {
            Kind::Team(t) => format!("Team {t}").into(),
            Kind::Slot(s) => format!("Slot {s}").into(),
            Kind::Hero(h) => (*h).into(),
        })
    };
    let keep = r
        .conditions
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != team && Some(*i) != player)
        .map(|(_, &c)| c)
        .collect();
    Some((text(team), text(player), keep))
}

/// A condition the filter can stand for.
enum Kind {
    /// `Hero Of(Event Player) == Hero(X)`: the hero's Workshop name.
    Hero(&'static str),
    /// `Team Of(Event Player) == Team n`, n 1 or 2.
    Team(u16),
    /// `Slot Of(Event Player) == n`, n 0 to 11.
    Slot(u8),
}

fn kind(p: &Program, c: ExprId) -> Option<Kind> {
    let sp = Special::get();
    let cat = catalog();
    let Expr::Value(v, args) = p.expr(c) else {
        return None;
    };
    let [l, op, r] = args[..] else { return None };
    let Expr::Literal(oe, ov) = p.expr(op) else {
        return None;
    };
    if *v != sp.compare
        || *oe != sp.operator
        || cat.enum_(sp.operator).variant_by_wname("==") != Some(*ov)
    {
        return None;
    }
    for (of, lit) in [(l, r), (r, l)] {
        let Some(q) = of_event_player(p, of) else {
            continue;
        };
        let name = cat.value(q).ident;
        let k = match name {
            "hero_of" => enum_literal(p, lit, sp.hero, sp.hero_enum)
                .map(|h| Kind::Hero(cat.enum_(sp.hero_enum).variants[usize::from(h)].wname)),
            "team_of" => enum_literal(p, lit, sp.team, sp.team_enum)
                .filter(|&t| t == 1 || t == 2)
                .map(Kind::Team),
            "slot_of" => match p.expr(lit) {
                Expr::Num(n) if n.fract() == 0.0 && (0.0..=11.0).contains(n) => {
                    Some(Kind::Slot(*n as u8))
                }
                _ => None,
            },
            _ => None,
        };
        if k.is_some() {
            return k;
        }
    }
    None
}

/// `Hero Of`, `Team Of` or `Slot Of` of `Event Player`: which.
fn of_event_player(p: &Program, e: ExprId) -> Option<ValueId> {
    let sp = Special::get();
    let Expr::Value(v, args) = p.expr(e) else {
        return None;
    };
    let ident = catalog().value(*v).ident;
    if !matches!(ident, "hero_of" | "team_of" | "slot_of") {
        return None;
    }
    let [a] = args[..] else { return None };
    matches!(p.expr(a), Expr::Value(ep, x) if *ep == sp.event_player && x.is_empty()).then_some(*v)
}

/// An enum constant written bare (`Team 1`) or through its value
/// (`Hero(Ana)`): its variant.
fn enum_literal(
    p: &Program,
    e: ExprId,
    value: ValueId,
    en: overrust_catalog::EnumId,
) -> Option<u16> {
    match p.expr(e) {
        Expr::Literal(x, k) if *x == en => Some(*k),
        Expr::Value(v, args) if *v == value => match args[..] {
            [a] => match p.expr(a) {
                Expr::Literal(x, k) if *x == en => Some(*k),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// Actions that can change a player's hero, team or slot. With a
/// condition, the rest of an action list runs after such a change; with a
/// filter, the game may end the rule instance at once (unverified, A22),
/// so a rule that can make its own player stop matching is left alone.
/// Whoever the action targets: the compiler does not prove it is someone
/// else.
pub(crate) const CHANGES_FILTER: &[&str] = &[
    "start_forcing_player_to_be_hero",
    "stop_forcing_player_to_be_hero",
    "set_player_allowed_heroes",
    "reset_player_hero_availability",
    "move_player_to_team",
    "create_dummy_bot",
    "destroy_dummy_bot",
    "destroy_all_dummy_bots",
];

/// Whether actions always finish in the tick they start, never read the
/// rule's conditions and never change a player's hero, team or slot: no
/// wait, no loop, no condition-reading action, nothing of
/// [`CHANGES_FILTER`], here or in the subroutines they call.
pub(crate) fn settled(p: &Program, stmts: &[Stmt], seen: &mut Vec<SubIdx>) -> bool {
    let sp = Special::get();
    let cat = catalog();
    stmts.iter().all(|s| match s {
        Stmt::Action {
            id, args, disabled, ..
        } => {
            if *disabled {
                return true;
            }
            let ident = cat.action(*id).ident;
            if matches!(
                ident,
                "wait"
                    | "wait_until"
                    | "loop"
                    | "loop_if"
                    | "loop_if_condition_is_false"
                    | "loop_if_condition_is_true"
                    | "abort_if_condition_is_false"
                    | "abort_if_condition_is_true"
            ) || CHANGES_FILTER.contains(&ident)
            {
                return false;
            }
            if *id == sp.call_subroutine {
                let Some(Expr::SubRef(s)) = args.first().map(|&a| p.expr(a)) else {
                    return false;
                };
                if seen.contains(s) {
                    return true;
                }
                seen.push(*s);
                return p
                    .rules
                    .iter()
                    .filter(|r| r.event == EventHeader::Subroutine(*s))
                    .all(|r| settled(p, &r.actions, seen));
            }
            true
        }
        Stmt::If {
            then, elifs, els, ..
        } => {
            settled(p, then, seen)
                && elifs.iter().all(|(_, b)| settled(p, b, seen))
                && els.as_deref().is_none_or(|b| settled(p, b, seen))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => settled(p, body, seen),
    })
}

#[cfg(test)]
mod tests {
    use super::CHANGES_FILTER;
    use overrust_catalog::catalog;

    #[test]
    fn every_filter_changing_action_is_in_the_catalog() {
        for ident in CHANGES_FILTER {
            assert!(catalog().action_by_ident(ident).is_some(), "{ident}");
        }
    }
}
