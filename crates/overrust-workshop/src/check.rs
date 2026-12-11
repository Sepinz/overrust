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

/// The array functions whose second argument runs once per element, with
/// `Current Array Element` and `Current Array Index` bound to it.
pub const LAMBDA_FUNCTIONS: &[&str] = &[
    "filtered_array",
    "mapped_array",
    "sorted_array",
    "is_true_for_all",
    "is_true_for_any",
];

/// The values a per-element argument reads its element and index with.
pub const LAMBDA_CONTEXT: &[&str] = &["current_array_element", "current_array_index"];

fn ids_of(names: &[&str]) -> Vec<ValueId> {
    let c = catalog();
    names.iter().map(|n| c.must_value(n)).collect()
}

/// [`LAMBDA_FUNCTIONS`] as catalog ids.
pub fn lambda_functions() -> &'static [ValueId] {
    static V: OnceLock<Vec<ValueId>> = OnceLock::new();
    V.get_or_init(|| ids_of(LAMBDA_FUNCTIONS))
}

/// [`LAMBDA_CONTEXT`] as catalog ids.
pub fn lambda_context() -> &'static [ValueId] {
    static V: OnceLock<Vec<ValueId>> = OnceLock::new();
    V.get_or_init(|| ids_of(LAMBDA_CONTEXT))
}

/// The array functions in `rule` that stand inside the per-element argument
/// of another, at any depth, each once, in the order found. The game
/// refuses a paste with one: "Cannot nest more than 1 level for some of
/// the values in this script" (seen 2026-12-09). An array function in the
/// array argument of another (`Filtered Array(Mapped Array(a, ..), ..)`)
/// is not one.
pub fn nested_lambdas_in_rule(prog: &Program, rule: &Rule) -> Vec<ExprId> {
    NestScan::default().rule(prog, rule)
}

/// [`nested_lambdas_in_rule`] for many rules of one program: the marks of
/// the expressions seen are kept between rules (a generation number says
/// which rule made one), so a program of N rules does not clear N tables
/// as long as its expressions.
#[derive(Default)]
pub struct NestScan {
    /// Per place (outside, inside a per-element argument): the generation
    /// of the rule that last saw each expression.
    seen: [Vec<u32>; 2],
    generation: u32,
    /// The program has fewer than two array functions with a per-element
    /// argument, so none can stand inside another's.
    none: bool,
    /// Work lists, kept between rules to be reused.
    todo: Vec<(ExprId, bool)>,
    roots: Vec<ExprId>,
}

impl NestScan {
    /// A scan of the rules of `prog`, and of no other program: it finds
    /// nothing without looking where `prog` has fewer than two array
    /// functions with a per-element argument (an inner one is a second).
    pub fn for_program(prog: &Program) -> NestScan {
        let lambdas = lambda_functions();
        let some = prog
            .exprs
            .iter()
            .filter(|e| matches!(e, Expr::Value(v, _) if lambdas.contains(v)))
            .nth(1)
            .is_some();
        NestScan {
            none: !some,
            ..NestScan::default()
        }
    }

    /// The array functions in `rule` inside another's per-element
    /// argument, as [`nested_lambdas_in_rule`] finds them.
    pub fn rule(&mut self, prog: &Program, rule: &Rule) -> Vec<ExprId> {
        if self.none {
            return Vec::new();
        }
        let lambdas = lambda_functions();
        self.generation = match self.generation.checked_add(1) {
            Some(g) => g,
            None => {
                self.seen.iter_mut().for_each(|v| v.fill(0));
                1
            }
        };
        let n = prog.exprs.len();
        for v in &mut self.seen {
            if v.len() < n {
                v.resize(n, 0);
            }
        }
        let mut found = Vec::new();
        let mut todo = std::mem::take(&mut self.todo);
        let mut roots = std::mem::take(&mut self.roots);
        todo.clear();
        roots.clear();
        todo.extend(rule.conditions.iter().map(|&c| (c, false)));
        stmt_exprs(&rule.actions, &mut roots);
        todo.extend(roots.iter().map(|&e| (e, false)));
        while let Some((e, in_slot)) = todo.pop() {
            let Some(done) = self.seen[usize::from(in_slot)].get_mut(e.0 as usize) else {
                continue;
            };
            if std::mem::replace(done, self.generation) == self.generation {
                continue;
            }
            match prog.expr(e) {
                Expr::Value(v, args) => {
                    let lambda = lambdas.contains(v);
                    if lambda && in_slot && !found.contains(&e) {
                        found.push(e);
                    }
                    for (i, &a) in args.iter().enumerate() {
                        todo.push((a, in_slot || (lambda && i >= 1)));
                    }
                }
                Expr::Player(p, _) => todo.push((*p, in_slot)),
                _ => {}
            }
        }
        (self.todo, self.roots) = (todo, roots);
        found
    }
}

/// How many array functions in all of `prog` stand inside the per-element
/// argument of another (see [`nested_lambdas_in_rule`]).
pub fn nested_lambda_count(prog: &Program) -> usize {
    let mut scan = NestScan::for_program(prog);
    prog.rules.iter().map(|r| scan.rule(prog, r).len()).sum()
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
