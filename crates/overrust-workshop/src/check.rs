//! Checks the game makes when a mode is pasted, made before pasting.

use crate::ir::{EventHeader, Expr, ExprId, Program, Rule, Stmt};
use overrust_catalog::{ValueId, catalog};
use std::sync::OnceLock;

/// The values that belong to a player event. The game refuses a paste with
/// `Event Player` in an `Ongoing - Global` rule ("The 'Event Player' value
/// is not allowed inside a rule with an 'Ongoing - Global' event", seen
/// 2026-11-29); the others are assumed to be refused the same way.
pub const EVENT_VALUES: &[&str] = &[
    "event_player",
    "attacker",
    "victim",
    "healer",
    "healee",
    "event_damage",
    "event_healing",
    "event_was_critical_hit",
    "event_was_health_pack",
    "event_was_environment",
    "event_ability",
    "event_direction",
];

const DAMAGE: &[&str] = &[
    "player_dealt_damage",
    "player_took_damage",
    "player_died",
    "player_earned_elimination",
    "player_dealt_final_blow",
];
const HEALING: &[&str] = &["player_dealt_healing", "player_received_healing"];
const DAMAGE_KNOCKBACK: &[&str] = &[
    "player_dealt_damage",
    "player_took_damage",
    "player_died",
    "player_earned_elimination",
    "player_dealt_final_blow",
    "player_dealt_knockback",
    "player_received_knockback",
];
const ANY_HIT: &[&str] = &[
    "player_dealt_damage",
    "player_took_damage",
    "player_died",
    "player_earned_elimination",
    "player_dealt_final_blow",
    "player_dealt_healing",
    "player_received_healing",
    "player_dealt_knockback",
    "player_received_knockback",
];

/// The player events in which an event value has a meaning, for the values
/// tied to an event (all but `Event Player`, which every player rule has).
/// Elsewhere the simulator reads it as null, 0 or false.
pub fn events_of(ident: &str) -> Option<&'static [&'static str]> {
    Some(match ident {
        "attacker" | "victim" | "event_direction" => DAMAGE_KNOCKBACK,
        "healer" | "healee" | "event_healing" | "event_was_health_pack" => HEALING,
        "event_damage" | "event_was_critical_hit" | "event_was_environment" => DAMAGE,
        "event_ability" => ANY_HIT,
        _ => return None,
    })
}

fn event_values() -> &'static [ValueId] {
    static V: OnceLock<Vec<ValueId>> = OnceLock::new();
    V.get_or_init(|| {
        let c = catalog();
        EVENT_VALUES
            .iter()
            .filter_map(|n| c.value_by_ident(n))
            .collect()
    })
}

/// The event values a global rule uses, each once, in the order found. A
/// subroutine may use them: the game does not know who calls it.
pub fn event_values_in_global_rule(prog: &Program, rule: &Rule) -> Vec<ValueId> {
    let global = catalog().event_by_ident("ongoing_global");
    if !matches!(rule.event, EventHeader::Global(e) if Some(e) == global) {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut seen = vec![false; prog.exprs.len()];
    let mut todo: Vec<ExprId> = rule.conditions.clone();
    stmt_exprs(&rule.actions, &mut todo);
    while let Some(e) = todo.pop() {
        let i = e.0 as usize;
        if seen.get(i).copied().unwrap_or(true) {
            continue;
        }
        seen[i] = true;
        match prog.expr(e) {
            Expr::Value(v, args) => {
                if event_values().contains(v) && !found.contains(v) {
                    found.push(*v);
                }
                todo.extend(args.iter().copied());
            }
            Expr::Player(p, _) => todo.push(*p),
            _ => {}
        }
    }
    found
}

fn stmt_exprs(stmts: &[Stmt], out: &mut Vec<ExprId>) {
    for s in stmts {
        match s {
            Stmt::Action { args, .. } => out.extend(args.iter().copied()),
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                out.push(*cond);
                stmt_exprs(then, out);
                for (c, b) in elifs {
                    out.push(*c);
                    stmt_exprs(b, out);
                }
                if let Some(b) = els {
                    stmt_exprs(b, out);
                }
            }
            Stmt::While { cond, body, .. } => {
                out.push(*cond);
                stmt_exprs(body, out);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                out.extend(player.iter().copied());
                out.extend([*start, *stop, *step]);
                stmt_exprs(body, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_workshop;
    use overrust_syntax::Diagnostics;

    fn found(rules: &str) -> Vec<String> {
        let text =
            format!("variables\n{{\n\tglobal:\n\t\t0: a\n\tplayer:\n\t\t0: b\n}}\n\n{rules}");
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        p.rules
            .iter()
            .flat_map(|r| event_values_in_global_rule(&p, r))
            .map(|v| catalog().value(v).wname.to_string())
            .collect()
    }

    #[test]
    fn finds_event_values_in_global_rules_only() {
        let global = "rule(\"g\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\tIf(Global.a == 0);\n\t\t\tGlobal.a = Event Player.b;\n\t\tEnd;\n\t}\n}\n";
        assert_eq!(found(global), ["Event Player"]);
        let each = "rule(\"e\")\n{\n\tevent\n\t{\n\t\tOngoing - Each Player;\n\t\tAll;\n\t\tAll;\n\t}\n\n\tactions\n\t{\n\t\tGlobal.a = Event Player.b;\n\t}\n}\n";
        assert!(found(each).is_empty());
        let host = "rule(\"h\")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n\n\tactions\n\t{\n\t\tGlobal.a = Host Player.b;\n\t}\n}\n";
        assert!(found(host).is_empty());
    }
}
