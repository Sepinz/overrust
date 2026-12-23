//! Checks the game makes when a mode is pasted, made before pasting.

use crate::ir::{EventHeader, Expr, ExprId, Program, Reading, Rule, Src, Stmt, SubIdx};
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

/// Whether `v` is one of [`EVENT_VALUES`].
pub fn is_event_value(v: ValueId) -> bool {
    event_values().contains(&v)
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
                if is_event_value(*v) && !found.contains(v) {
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

/// The values that are Workshop settings (`Workshop Setting Integer`, ...).
pub const SETTING_VALUES: &[&str] = &[
    "workshop_setting_integer",
    "workshop_setting_real",
    "workshop_setting_toggle",
    "workshop_setting_combo",
    "workshop_setting_hero",
];

/// [`SETTING_VALUES`] as catalog ids.
pub fn setting_values() -> &'static [ValueId] {
    static V: OnceLock<Vec<ValueId>> = OnceLock::new();
    V.get_or_init(|| ids_of(SETTING_VALUES))
}

/// What the game did with a text that has something twice, by which of the
/// two places are enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// It refused the text at import.
    Refused,
    /// It imported the text and used the enabled place.
    Imported,
    /// This form was never tried.
    Untried,
}

/// A later rule that defines a subroutine an earlier rule defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubroutineRepeat {
    pub sub: SubIdx,
    /// The earlier rule and the later one, by index into the rules.
    pub first: usize,
    pub again: usize,
    /// Two enabled rules are refused at import ("Multiple rules define the
    /// same subroutine", sitting 2026-12-17, game 2.26.0.1 - 156318.1). A
    /// disabled rule and then an enabled one import, and a call runs the
    /// enabled one (sitting 2026-12-21, the same build, paste
    /// e00a-w0513-sub). A disabled rule that comes second was never tried.
    pub seen: Seen,
}

/// The rules that define a subroutine again. Each is paired with the first
/// enabled rule before it that defines it, when there is one, and with the
/// first rule that defines it otherwise. So each rule after the first makes
/// one pair, and the pairs of enabled rules are the measured refusal.
pub fn subroutines_defined_twice(rules: &[Rule]) -> Vec<SubroutineRepeat> {
    let mut first: Vec<Firsts> = vec![Firsts::default(); 256];
    let mut found = Vec::new();
    for (i, r) in rules.iter().enumerate() {
        if let EventHeader::Subroutine(sub) = r.event {
            let at = &mut first[usize::from(sub.0)];
            if let Some(first) = at.pair(i, !r.disabled) {
                let seen = match (rules[first].disabled, r.disabled) {
                    (false, false) => Seen::Refused,
                    (true, false) => Seen::Imported,
                    (_, true) => Seen::Untried,
                };
                found.push(SubroutineRepeat {
                    sub,
                    first,
                    again: i,
                    seen,
                });
            }
        }
    }
    found
}

/// The first place of something, and its first enabled place.
#[derive(Clone, Copy, Default)]
struct Firsts {
    any: Option<usize>,
    enabled: Option<usize>,
}

impl Firsts {
    /// Records place `i` and gives the earlier place it repeats, if any:
    /// the first enabled one, else the first.
    fn pair(&mut self, i: usize, enabled: bool) -> Option<usize> {
        let found = self.enabled.or(self.any);
        self.any.get_or_insert(i);
        if enabled {
            self.enabled.get_or_insert(i);
        }
        found
    }
}

/// What a place that writes a setting is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    /// An enabled action of an enabled rule.
    Action,
    /// An enabled condition of an enabled rule.
    Condition,
    /// A disabled action of an enabled rule.
    DisabledAction,
    /// A disabled condition, anything in a disabled rule, or a disabled
    /// action the reader dropped (whether it comes after another place is
    /// not known).
    Disabled,
}

impl PlaceKind {
    /// Whether its rule and its action or condition are enabled.
    pub fn enabled(self) -> bool {
        matches!(self, PlaceKind::Action | PlaceKind::Condition)
    }
}

/// One place a Workshop setting is written.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingRef {
    /// The rule it is in, by index.
    pub rule: usize,
    /// The statement it is in; [`Src::NONE`] in a condition.
    pub src: Src,
    /// The setting's name as written: the text of its `Custom String`, or
    /// the name argument as Workshop text would show it otherwise.
    pub name: String,
    /// The setting's identity: its kind, category and name, written out.
    /// Two places with the same write the same setting (whatever their
    /// default, range or sort order).
    pub identity: String,
    pub kind: PlaceKind,
}

/// A name as the game compares Workshop settings' names: "ignoring case
/// and spacing" (its message at import, sitting 2026-12-17).
pub fn setting_name_key(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A place that writes a Workshop setting again: the same setting (kind,
/// category and name) as an earlier place (`same`), which the game refuses
/// at import ("Each Workshop Setting may only be referenced once and must
/// have a unique Name (ignoring case and spacing)", sitting 2026-12-17,
/// the same setting at six places); or another setting whose name is the
/// same ignoring case and spacing, which that message says is refused but
/// which no sitting has seen refused: five settings of different kinds
/// named alike imported on 2026-12-05 (an earlier build).
#[derive(Clone, Debug, PartialEq)]
pub struct SettingRepeat {
    pub first: SettingRef,
    pub again: SettingRef,
    pub same: bool,
    /// The same setting at two enabled places is refused (above), and so is
    /// an action and then a disabled action of the same rule (sitting
    /// 2026-12-21, game 2.26.0.1 - 156318.1, paste e00b-w0513-set). Other
    /// forms with a disabled place, and two settings named alike, were
    /// never tried.
    pub seen: Seen,
}

/// At most this many places are listed: a program over it repeats a
/// setting many times over, and is refused already.
const MOST_PLACES: usize = 10_000;

/// Every place `rules` write a Workshop setting, in the order the text
/// has them. With `reading` (a program as read from text, see
/// [`Reading`]), the disabled conditions and the statements the reader
/// dropped, which the text has too, are counted as well. Disabled rules,
/// conditions and actions are listed, marked as such
/// ([`SettingRef::kind`]).
pub fn setting_refs(prog: &Program, rules: &[Rule], reading: Option<&Reading>) -> Vec<SettingRef> {
    let settings = setting_values();
    if !prog
        .exprs
        .iter()
        .any(|e| matches!(e, Expr::Value(v, _) if settings.contains(v)))
    {
        return Vec::new();
    }
    let holds = holds_setting(prog, settings);
    let mut out = Vec::new();
    for (i, r) in rules.iter().enumerate() {
        let seen = reading.and_then(|x| x.rules.get(i));
        let disabled = seen.map_or(&[][..], |s| &s.disabled_conditions[..]);
        let on = !r.disabled;
        let condition = if on {
            PlaceKind::Condition
        } else {
            PlaceKind::Disabled
        };
        let conditions = r.conditions.iter().map(|&c| (c, condition));
        for (c, kind) in conditions.chain(disabled.iter().map(|&c| (c, PlaceKind::Disabled))) {
            let at = Place {
                rule: i,
                src: Src::NONE,
                kind,
            };
            setting_refs_in(prog, &holds, c, at, &mut out);
        }
        let mut roots = Vec::new();
        stmt_roots(&r.actions, on, &mut roots);
        // What the reader dropped comes last here, wherever the text has it.
        let in_order = roots.len();
        if let Some(s) = seen {
            stmt_roots(&s.lost, on, &mut roots);
        }
        for (k, (e, src, enabled)) in roots.into_iter().enumerate() {
            let kind = match (on, enabled) {
                (true, true) => PlaceKind::Action,
                (true, false) if k < in_order => PlaceKind::DisabledAction,
                _ => PlaceKind::Disabled,
            };
            let at = Place { rule: i, src, kind };
            setting_refs_in(prog, &holds, e, at, &mut out);
        }
        if out.len() >= MOST_PLACES {
            break;
        }
    }
    out
}

/// The places of `refs` that write a setting again ([`SettingRepeat`]),
/// in order. A place of a setting written before is paired with that
/// setting's first enabled place, when there is one before it, and with its
/// first place otherwise. The first place of another setting whose
/// name is alike is paired with the first place of the first setting of
/// that name.
pub fn repeated_settings(refs: &[SettingRef]) -> Vec<SettingRepeat> {
    use std::collections::HashMap;
    let mut by_identity: HashMap<&str, Firsts> = HashMap::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut found = Vec::new();
    for (i, r) in refs.iter().enumerate() {
        let key = setting_name_key(&r.name);
        let firsts = by_identity.entry(&r.identity).or_default();
        let known = firsts.any.is_some();
        let pair = match firsts.pair(i, r.kind.enabled()) {
            Some(f) => Some((f, true)),
            None if !known => by_name.get(&key).map(|&f| (f, false)),
            None => None,
        };
        by_name.entry(key).or_insert(i);
        if let Some((f, same)) = pair {
            let first = &refs[f];
            let refused = same && (r.kind.enabled() || disabled_after(first, r));
            let refused = refused && first.kind.enabled();
            found.push(SettingRepeat {
                first: first.clone(),
                again: r.clone(),
                same,
                seen: if refused {
                    Seen::Refused
                } else {
                    Seen::Untried
                },
            });
        }
    }
    found
}

/// Whether `again` is a disabled action after the action `first` of the
/// same rule: the form paste e00b-w0513-set tried.
fn disabled_after(first: &SettingRef, again: &SettingRef) -> bool {
    first.rule == again.rule
        && first.kind == PlaceKind::Action
        && again.kind == PlaceKind::DisabledAction
}

/// The warning for two different Workshop settings whose names are alike
/// ignoring case and spacing (see [`SettingRepeat`]).
pub const NAME_CLASH: &str = "W0512";

/// The warning for a subroutine defined twice, or a setting written
/// twice, where a place involved is disabled and the game was not seen
/// with that form ([`Seen::Untried`]).
pub const DISABLED_REPEAT: &str = "W0513";

/// For each expression, whether a setting is in it.
fn holds_setting(prog: &Program, settings: &[ValueId]) -> Vec<bool> {
    let n = prog.exprs.len();
    let mut holds = vec![false; n];
    // Children are usually made before their parents, so this settles in
    // one or two rounds.
    loop {
        let mut changed = false;
        for (i, e) in prog.exprs.iter().enumerate() {
            if holds[i] {
                continue;
            }
            let h = match e {
                Expr::Value(v, args) => {
                    settings.contains(v) || args.iter().any(|a| holds[a.0 as usize])
                }
                Expr::Player(p, _) => holds[p.0 as usize],
                _ => false,
            };
            if h {
                holds[i] = true;
                changed = true;
            }
        }
        if !changed {
            return holds;
        }
    }
}

/// The settings written in `root`, each place once (an expression shared
/// by two places of the text is written at both).
/// Where an expression is: its rule, its statement, and what it is.
#[derive(Clone, Copy)]
struct Place {
    rule: usize,
    src: Src,
    kind: PlaceKind,
}

fn setting_refs_in(
    prog: &Program,
    holds: &[bool],
    root: ExprId,
    at: Place,
    out: &mut Vec<SettingRef>,
) {
    let settings = setting_values();
    let mut todo = vec![root];
    while let Some(e) = todo.pop() {
        if !holds.get(e.0 as usize).copied().unwrap_or(false) || out.len() >= MOST_PLACES {
            continue;
        }
        match prog.expr(e) {
            Expr::Value(v, args) if settings.contains(v) => {
                let text = |i: usize| {
                    args.get(i)
                        .map_or_else(String::new, |&a| setting_name(prog, a))
                };
                let name = text(1);
                let identity = format!("{}\u{0}{}\u{0}{name}", catalog().value(*v).ident, text(0));
                out.push(SettingRef {
                    rule: at.rule,
                    src: at.src,
                    name,
                    identity,
                    kind: at.kind,
                });
            }
            // Pushed in reverse, so the first argument is looked at first.
            Expr::Value(_, args) => todo.extend(args.iter().rev().copied()),
            Expr::Player(p, _) => todo.push(*p),
            _ => {}
        }
    }
}

/// A setting's name: the text of `Custom String("name")`, or the argument
/// written out.
fn setting_name(prog: &Program, e: ExprId) -> String {
    let sp = crate::special::Special::get();
    if let Expr::Value(v, args) = prog.expr(e)
        && *v == sp.custom_string
        && let Some(Expr::Text(t)) = args.first().map(|&a| prog.expr(a))
        && args[1..]
            .iter()
            .all(|&a| matches!(prog.expr(a), Expr::Value(n, _) if *n == sp.null))
    {
        return t.to_string();
    }
    let mut s = String::new();
    write_expr(prog, e, &mut s);
    s
}

/// `e` written out, enough to tell two expressions apart.
fn write_expr(prog: &Program, e: ExprId, out: &mut String) {
    use std::fmt::Write;
    match prog.expr(e) {
        Expr::Num(n) => {
            let _ = write!(out, "{n}");
        }
        Expr::Value(v, args) => {
            out.push_str(catalog().value(*v).ident);
            out.push('(');
            for (i, &a) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_expr(prog, a, out);
            }
            out.push(')');
        }
        Expr::Literal(en, v) => {
            let _ = write!(out, "{}:{v}", en.0);
        }
        Expr::Text(t) => {
            let _ = write!(out, "{t:?}");
        }
        Expr::Global(v) => {
            let _ = write!(out, "Global.{}", v.0);
        }
        Expr::Player(p, v) => {
            write_expr(prog, *p, out);
            let _ = write!(out, ".{}", v.0);
        }
        Expr::VarRef(s, v) => {
            let _ = write!(out, "{s:?}{}", v.0);
        }
        Expr::SubRef(s) => {
            let _ = write!(out, "Sub{}", s.0);
        }
    }
}

/// The expressions of `stmts`, each with the statement it belongs to.
fn stmt_roots(stmts: &[Stmt], on: bool, out: &mut Vec<(ExprId, Src, bool)>) {
    for s in stmts {
        let src = s.src();
        match s {
            Stmt::Action { args, disabled, .. } => {
                let on = on && !disabled;
                out.extend(args.iter().map(|&a| (a, src, on)));
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                ..
            } => {
                out.push((*cond, src, on));
                stmt_roots(then, on, out);
                for (c, b) in elifs {
                    out.push((*c, src, on));
                    stmt_roots(b, on, out);
                }
                if let Some(b) = els {
                    stmt_roots(b, on, out);
                }
            }
            Stmt::While { cond, body, .. } => {
                out.push((*cond, src, on));
                stmt_roots(body, on, out);
            }
            Stmt::For {
                player,
                start,
                stop,
                step,
                body,
                ..
            } => {
                out.extend(player.iter().map(|&p| (p, src, on)));
                out.extend([(*start, src, on), (*stop, src, on), (*step, src, on)]);
                stmt_roots(body, on, out);
            }
        }
    }
}

/// The expressions the statements `stmts` hold themselves, blocks included.
pub fn stmt_exprs(stmts: &[Stmt], out: &mut Vec<ExprId>) {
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

    #[test]
    fn names_compare_without_case_and_spacing() {
        assert_eq!(setting_name_key("S1 Value"), "s1value");
        assert_eq!(setting_name_key(" s1\tvALUE "), "s1value");
        assert_ne!(setting_name_key("S1 value"), setting_name_key("S1 values"));
    }

    fn refs(actions: &str) -> (Program, Vec<SettingRef>) {
        let text = format!(
            "variables\n{{\n\tglobal:\n\t\t0: a\n}}\n\nrule(\"g\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n{actions}\n\t}}\n}}\n"
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let r = setting_refs(&p, &p.rules, Some(&p.reading));
        (p, r)
    }

    #[test]
    fn every_place_of_a_shared_expression_counts() {
        // The reader shares one node for the two identical settings; the
        // text writes it twice, and so does the emitter.
        let s =
            "Workshop Setting Integer(Custom String(\"c\"), Custom String(\"N\"), 0, 0, 100, 0)";
        let (_, r) = refs(&format!("\t\tGlobal.a = {s} + {s};"));
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].name, "N");
        let rep = repeated_settings(&r);
        assert_eq!(rep.len(), 1);
        assert!(rep[0].same);
    }

    #[test]
    fn a_repeat_is_paired_with_its_own_setting() {
        let a =
            "Workshop Setting Integer(Custom String(\"c\"), Custom String(\"N\"), 0, 0, 100, 0)";
        let b = "Workshop Setting Toggle(Custom String(\"c\"), Custom String(\"n\"), True, 0)";
        let (_, r) = refs(&format!(
            "\t\tGlobal.a = {a};\n\t\tGlobal.a = {b};\n\t\tGlobal.a = {b};"
        ));
        let rep = repeated_settings(&r);
        assert_eq!(rep.len(), 2);
        assert!(!rep[0].same);
        assert_eq!(rep[0].first.name, "N");
        assert!(rep[1].same);
        assert_eq!(rep[1].first.name, "n");
    }

    /// The category is part of a setting's identity: the same kind and
    /// name in two categories are two settings (W0512 at most, never
    /// E0507's "the same setting"). Session 2's mutant X5 dropped it.
    #[test]
    fn the_same_name_in_another_category_is_another_setting() {
        let a =
            "Workshop Setting Integer(Custom String(\"c\"), Custom String(\"N\"), 0, 0, 100, 0)";
        let b =
            "Workshop Setting Integer(Custom String(\"d\"), Custom String(\"N\"), 0, 0, 100, 0)";
        let (_, r) = refs(&format!("\t\tGlobal.a = {a};\n\t\tGlobal.a = {b};"));
        assert_eq!(r.len(), 2);
        assert_ne!(r[0].identity, r[1].identity);
        let rep = repeated_settings(&r);
        assert_eq!(rep.len(), 1);
        assert!(!rep[0].same);
        let (_, same) = refs(&format!("\t\tGlobal.a = {a};\n\t\tGlobal.a = {a};"));
        assert!(repeated_settings(&same)[0].same);
    }

    #[test]
    fn a_setting_named_by_another_value_is_named_as_written() {
        let s = "Workshop Setting Toggle(Custom String(\"c\"), Custom String(\"{0}\", 1), True, 0)";
        let (_, r) = refs(&format!("\t\tGlobal.a = {s};"));
        assert_eq!(r.len(), 1);
        assert!(r[0].name.starts_with("custom_string("), "{}", r[0].name);
    }

    #[test]
    fn subroutines_defined_twice_pairs_each_repeat_with_the_first() {
        let rule = |name: &str, disabled: bool| Rule {
            name: name.into(),
            event: EventHeader::Subroutine(SubIdx(3)),
            conditions: Vec::new(),
            actions: Vec::new(),
            disabled,
            origin: None,
        };
        let pair = |first, again| SubroutineRepeat {
            sub: SubIdx(3),
            first,
            again,
            seen: Seen::Refused,
        };
        let rules = [rule("a", false), rule("b", false), rule("c", false)];
        assert_eq!(subroutines_defined_twice(&rules), [pair(0, 1), pair(0, 2)]);
        assert!(subroutines_defined_twice(&rules[..1]).is_empty());
    }

    #[test]
    fn a_repeat_is_paired_with_the_first_enabled_rule() {
        let rule = |disabled: bool| Rule {
            name: "s".into(),
            event: EventHeader::Subroutine(SubIdx(0)),
            conditions: Vec::new(),
            actions: Vec::new(),
            disabled,
            origin: None,
        };
        let found = subroutines_defined_twice(&[rule(true), rule(false), rule(true), rule(false)]);
        let pairs: Vec<_> = found.iter().map(|r| (r.first, r.again, r.seen)).collect();
        assert_eq!(
            pairs,
            [
                (0, 1, Seen::Imported),
                (1, 2, Seen::Untried),
                (1, 3, Seen::Refused)
            ]
        );
    }

    #[test]
    fn a_repeat_with_a_disabled_place_is_marked() {
        use PlaceKind::{Action, Condition, Disabled, DisabledAction};
        let at = |rule: usize, kind: PlaceKind| SettingRef {
            rule,
            src: Src::NONE,
            name: "n".into(),
            identity: "k\0c\0n".into(),
            kind,
        };
        let rep = repeated_settings(&[at(0, Disabled), at(1, Action), at(2, Condition)]);
        let pairs: Vec<_> = rep
            .iter()
            .map(|r| (r.first.rule, r.again.rule, r.same, r.seen))
            .collect();
        assert_eq!(
            pairs,
            [(0, 1, true, Seen::Untried), (1, 2, true, Seen::Refused)]
        );
        // With a disabled action: refused after an action of its own rule,
        // the one form tried.
        let seen = |first, again| repeated_settings(&[first, again])[0].seen;
        assert_eq!(seen(at(0, Action), at(0, DisabledAction)), Seen::Refused);
        for (first, again) in [
            (at(0, Action), at(1, DisabledAction)),
            (at(0, Condition), at(0, DisabledAction)),
            (at(0, DisabledAction), at(0, Action)),
            (at(0, DisabledAction), at(0, DisabledAction)),
            (at(0, Action), at(0, Disabled)),
            (at(0, Action), at(1, Disabled)),
        ] {
            assert_eq!(seen(first, again), Seen::Untried);
        }
    }
}
