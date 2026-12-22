//! Which values are numbers whenever they are evaluated, for the rewrite
//! that needs one (`cmpord`: `x < 0` as `x < Null`). Workshop variables are
//! untyped, and an ordered comparison compares by type first (a Bool is
//! below every number, `num.order-false`), so a declared type is no proof:
//! an `Any`, a cast or a library can store anything under it. Like
//! `boolvars`, this reads only the final program.
//!
//! **Values.** A number is a number literal; arithmetic and the math values
//! of numbers (`MATH`: not of a vector, whose sum is a vector, nor of a
//! Bool, which `Min` hands on); an `If-Then-Else` between numbers; a count
//! or a clock that names no player and no mode's objective (`WORLD`,
//! `TEAM_COUNTS` of a literal team); `Count Of` and `Index Of Array Value`
//! of what is an array by how it is made; `Current Array Index` inside an
//! array function; and a read of a variable that holds only numbers.
//! Everything else is refused, whatever the catalog says it returns:
//!
//! * a value about a player (`Health`, `Score Of`, ...): what it gives for
//!   a player who left, never spawned or is Null is not read for its type.
//!   A text shows Null as 0, so a "0" on screen does not tell (render.ow);
//! * an element of an array (`Value In Array`, `First Of`, `Current Array
//!   Element`): it holds anything, and a read out of range gives a 0 whose
//!   type is not read;
//! * `Count Of` a variable: of a value that is no array it showed 0, which
//!   a Null would too, and an unset variable is no array.
//!
//! **Variables.** One holds only numbers when every write to it in the
//! whole program stores one: a whole `Set` of a number, a `Modify` by a
//! number with an arithmetic operation, a chase to a number, a `For` whose
//! start and step are numbers. It starts as the number 0 (the Workshop's
//! own documentation; docs/research/workshop.md), for a player who joins
//! as well (check P1). A write at an index makes it an array; any other
//! action that names it refuses it. The proof is the largest set that
//! agrees with itself: each write stores a number if every variable of the
//! set held one until then, so by induction over the writes all do.
//!
//! **Players.** A variable of a player who is not there reads as a 0 whose
//! type is not read (`var.leaver`). So one counts only as `Event Player.x`
//! where the event player is there: at once (not in an argument the game
//! evaluates again later) in an `Ongoing - Each Player` rule, whose
//! instance ends when its player leaves (check L5), or in a subroutine
//! only called from such rules; and in a program that destroys no dummy
//! bot, which a rule could do to its own player.

use overrust_catalog::{ActionId, BaseTy, catalog};
use overrust_syntax::FxHashMap;
use overrust_workshop::Special;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Program, Rule, Stmt, VarScope};

/// Why a value is not proved a number.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub(crate) enum Why {
    /// By what it is: a Bool, Null, a text, a vector, a player, an array.
    NotNumber,
    /// An element of an array.
    Element,
    /// A variable written at an index: an array.
    IndexWrite,
    /// A variable an array operation changes (`Append To Array`, ...).
    ArrayWrite,
    /// `Count Of` or `Index Of` what may not be an array.
    MaybeNoArray,
    /// A variable of a player who may not be there.
    MaybeNoPlayer,
    /// A catalog value about a player.
    PlayerValue,
    /// Another catalog value typed Number, not known to give one always.
    OtherNumber,
    /// Another value of any type.
    AnyValue,
    /// The variable of a `For` whose step is written `True`: the sitting
    /// does not tell whether the variable then holds a Bool (E01 L1).
    ShortStep,
    /// A variable another action names.
    OtherWrite,
}

impl Why {
    /// Its name in the research report.
    #[cfg(feature = "research")]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Why::NotNumber => "not_number",
            Why::Element => "array_element",
            Why::IndexWrite => "written_at_index",
            Why::ArrayWrite => "array_operation",
            Why::MaybeNoArray => "count_of_maybe_no_array",
            Why::MaybeNoPlayer => "player_maybe_missing",
            Why::PlayerValue => "player_value",
            Why::OtherNumber => "other_number_value",
            Why::AnyValue => "any_value",
            Why::ShortStep => "for_step_true",
            Why::OtherWrite => "other_write",
        }
    }
}

/// Where a value is evaluated.
#[derive(Clone, Copy, Debug)]
pub(crate) struct At {
    /// `Event Player` is a player who is there.
    pub live: bool,
    /// Inside the closure of an array function.
    pub closure: bool,
}

/// Values that are a number where each of their operands is.
const MATH: &[&str] = &[
    "number",
    "abs",
    "add",
    "subtract",
    "multiply",
    "divide",
    "modulo",
    "raise_to_power",
    "sqrt",
    "min",
    "max",
    "round_to_integer",
    "sin_deg",
    "sin_rad",
    "cos_deg",
    "cos_rad",
    "tan_deg",
    "tan_rad",
    "asin_deg",
    "asin_rad",
    "acos_deg",
    "acos_rad",
    "atan_deg",
    "atan_rad",
    "random_integer",
    "random_real",
];

/// Counts and clocks of the server, and the settings that are numbers:
/// nothing they could be asked of is missing.
const WORLD: &[&str] = &[
    "total_time_elapsed",
    "server_load",
    "server_load_average",
    "server_load_peak",
    "entity_count",
    "text_count",
    "workshop_setting_integer",
    "workshop_setting_real",
];

/// Counts of players of a team written as a constant.
const TEAM_COUNTS: &[&str] = &[
    "number_of_players",
    "number_of_living_players",
    "number_of_dead_players",
    "number_of_slots",
];

/// Lists of players of a team written as a constant.
const TEAM_LISTS: &[&str] = &["all_players", "all_living_players", "all_dead_players"];

/// Values that give an array where their first argument is one.
const ARRAY_OF_ARRAY: &[&str] = &[
    "append_to_array",
    "remove_from_array",
    "array_slice",
    "filtered_array",
    "mapped_array",
    "sorted_array",
    "randomized_array",
];

/// Values that evaluate their second argument for each element.
const CLOSURES: &[&str] = &[
    "filtered_array",
    "mapped_array",
    "sorted_array",
    "is_true_for_all",
    "is_true_for_any",
];

/// Operations of `Modify` that give a number from two.
const OPERATIONS: &[&str] = &[
    "Add",
    "Subtract",
    "Multiply",
    "Divide",
    "Modulo",
    "RaiseToPower",
    "Min",
    "Max",
];

/// Actions that evaluate their arguments once, as they run. Any other may
/// keep them and evaluate them again (a HUD text, a chase, `Wait Until`).
const AT_ONCE: &[&str] = &[
    "set_global_var",
    "set_player_var",
    "set_global_var_at_index",
    "set_player_var_at_index",
    "modify_global_var",
    "modify_player_var",
    "modify_global_var_at_index",
    "modify_player_var_at_index",
    "abort_if",
    "loop_if",
    "skip_if",
];

type Var = (VarScope, u16);

/// A write to a variable: the value stored (or combined with a number),
/// or why it is none.
struct Write {
    var: Var,
    value: Result<(ExprId, At), Why>,
}

/// What is proved of a program.
pub(crate) struct Proof {
    /// The variables that may hold something else, and why.
    out: FxHashMap<Var, Why>,
    /// Per rule, whether its `Event Player` is a player who is there.
    live: Vec<bool>,
}

/// Whether argument `i` of the value `ident` is a closure.
pub(crate) fn is_closure(ident: &str, i: usize) -> bool {
    i == 1 && CLOSURES.contains(&ident)
}

/// Whether the action evaluates its arguments once, as it runs.
pub(crate) fn at_once(id: ActionId) -> bool {
    AT_ONCE.contains(&catalog().action(id).ident)
}

impl Proof {
    pub(crate) fn new(p: &Program) -> Proof {
        let mut proof = Proof {
            out: FxHashMap::default(),
            live: live_rules(p),
        };
        let mut writes = Vec::new();
        for (r, &live) in p.rules.iter().zip(&proof.live) {
            collect(p, &r.actions, live, &mut writes);
        }
        // Each round but the last refuses a variable, so there are at most
        // as many as the Workshop's 256 variables.
        loop {
            let before = proof.out.len();
            for w in &writes {
                if proof.out.contains_key(&w.var) {
                    continue;
                }
                let why = match w.value {
                    Ok((e, at)) => proof.refused(p, e, at),
                    Err(why) => Some(why),
                };
                if let Some(why) = why {
                    proof.out.insert(w.var, why);
                }
            }
            if proof.out.len() == before {
                return proof;
            }
        }
    }

    /// Whether the event player of rule `r` is there.
    pub(crate) fn live(&self, r: usize) -> bool {
        self.live[r]
    }

    /// Why `e` is not proved a number where it is evaluated; `None`: it is
    /// one.
    pub(crate) fn refused(&self, p: &Program, e: ExprId, at: At) -> Option<Why> {
        match p.expr(e) {
            Expr::Num(_) => None,
            Expr::Global(v) => self.out.get(&(VarScope::Global, v.0)).copied(),
            Expr::Player(who, v) => {
                let known = at.live && is_event_player(p, *who);
                let of = self.out.get(&(VarScope::Player, v.0)).copied();
                of.or((!known).then_some(Why::MaybeNoPlayer))
            }
            Expr::Value(v, args) => self.refused_value(p, *v, args, at),
            Expr::Literal(..) | Expr::Text(_) | Expr::VarRef(..) | Expr::SubRef(_) => {
                Some(Why::NotNumber)
            }
        }
    }

    fn refused_value(
        &self,
        p: &Program,
        v: overrust_catalog::ValueId,
        args: &[ExprId],
        at: At,
    ) -> Option<Why> {
        let f = catalog().value(v);
        let first = |list: &[ExprId]| list.iter().find_map(|&a| self.refused(p, a, at));
        match f.ident {
            // The rounding mode is no operand.
            "round_to_integer" => first(&args[..args.len().min(1)]),
            i if MATH.contains(&i) => first(args),
            "if_then_else" => first(args.get(1..).unwrap_or(&[])),
            i if WORLD.contains(&i) => None,
            i if TEAM_COUNTS.contains(&i) && args.iter().all(|&a| is_team(p, a)) => None,
            "count_of" | "index_of_array_value" => {
                let array = args.first().is_some_and(|&a| is_array(p, a));
                (!array).then_some(Why::MaybeNoArray)
            }
            "current_array_index" if at.closure => None,
            "value_in_array"
            | "first_of"
            | "last_of"
            | "random_value_in_array"
            | "current_array_element" => Some(Why::Element),
            "null" => Some(Why::NotNumber),
            _ if f.ret.depth > 0 => Some(Why::NotNumber),
            _ => Some(match f.ret.base {
                BaseTy::Any => Why::AnyValue,
                BaseTy::Number if f.params.iter().any(|q| q.ty.base == BaseTy::Player) => {
                    Why::PlayerValue
                }
                BaseTy::Number => Why::OtherNumber,
                _ => Why::NotNumber,
            }),
        }
    }
}

fn is_event_player(p: &Program, e: ExprId) -> bool {
    matches!(p.expr(e), Expr::Value(v, _) if *v == Special::get().event_player)
}

/// A team written as a constant (`Team(Team 1)`, `All Teams`).
fn is_team(p: &Program, e: ExprId) -> bool {
    match p.expr(e) {
        Expr::Value(v, a) => {
            *v == Special::get().team && a.iter().all(|&x| matches!(p.expr(x), Expr::Literal(..)))
        }
        Expr::Literal(..) => true,
        _ => false,
    }
}

/// Whether `e` is an array by how it is made.
fn is_array(p: &Program, e: ExprId) -> bool {
    let Expr::Value(v, args) = p.expr(e) else {
        return false;
    };
    match catalog().value(*v).ident {
        "array" | "empty_array" => true,
        i if TEAM_LISTS.contains(&i) => args.iter().all(|&a| is_team(p, a)),
        i if ARRAY_OF_ARRAY.contains(&i) => args.first().is_some_and(|&a| is_array(p, a)),
        _ => false,
    }
}

/// Every write of `stmts`, in every block, disabled or not.
fn collect(p: &Program, stmts: &[Stmt], live: bool, out: &mut Vec<Write>) {
    let here = At {
        live,
        closure: false,
    };
    for s in stmts {
        match s {
            Stmt::Action { id, args, .. } => action_writes(p, *id, args, here, out),
            Stmt::If {
                then, elifs, els, ..
            } => {
                collect(p, then, live, out);
                for (_, b) in elifs {
                    collect(p, b, live, out);
                }
                collect(p, els.as_deref().unwrap_or(&[]), live, out);
            }
            Stmt::While { body, .. } => collect(p, body, live, out),
            Stmt::For {
                player,
                var,
                start,
                step,
                body,
                ..
            } => {
                let scope = match player {
                    Some(_) => VarScope::Player,
                    None => VarScope::Global,
                };
                let var = (scope, var.0);
                let short = matches!(p.expr(*step), Expr::Value(v, _)
                    if *v == Special::get().r#true);
                out.push(Write {
                    var,
                    value: Ok((*start, here)),
                });
                out.push(Write {
                    var,
                    value: if short {
                        Err(Why::ShortStep)
                    } else {
                        Ok((*step, here))
                    },
                });
                collect(p, body, live, out);
            }
        }
    }
}

fn action_writes(p: &Program, id: ActionId, args: &[ExprId], here: At, out: &mut Vec<Write>) {
    let ident = catalog().action(id).ident;
    let last = args.last().copied();
    // A chase evaluates its destination again as it goes.
    let later = At {
        live: false,
        ..here
    };
    for (i, &a) in args.iter().enumerate() {
        let Expr::VarRef(scope, v) = p.expr(a) else {
            continue;
        };
        let var = (*scope, v.0);
        let mut push = |value| out.push(Write { var, value });
        match ident {
            "set_global_var" | "set_player_var" => {
                push(last.map(|e| (e, here)).ok_or(Why::OtherWrite));
            }
            "modify_global_var" | "modify_player_var" => push(match last {
                Some(e) if arithmetic(p, args.get(i + 1).copied()) => Ok((e, here)),
                _ => Err(Why::ArrayWrite),
            }),
            "set_global_var_at_index"
            | "set_player_var_at_index"
            | "modify_global_var_at_index"
            | "modify_player_var_at_index" => push(Err(Why::IndexWrite)),
            "chase_global_var_at_rate"
            | "chase_global_var_over_time"
            | "chase_player_var_at_rate"
            | "chase_player_var_over_time" => {
                // The destination, then the rate or duration.
                for k in [i + 1, i + 2] {
                    push(args.get(k).map(|&e| (e, later)).ok_or(Why::OtherWrite));
                }
            }
            // It leaves the variable as the chase had it.
            "stop_chasing_global_var" | "stop_chasing_player_var" => {}
            _ => push(Err(Why::OtherWrite)),
        }
    }
}

/// Whether `op` is a `Modify` operation that gives a number from two.
fn arithmetic(p: &Program, op: Option<ExprId>) -> bool {
    matches!(op.map(|o| p.expr(o)), Some(Expr::Literal(en, v))
        if *en == Special::get().operation
            && OPERATIONS.contains(&catalog().enum_(*en).variants[*v as usize].ident))
}

/// Per rule, whether its `Event Player` is there (see the module's notes).
fn live_rules(p: &Program) -> Vec<bool> {
    let destroys = p
        .rules
        .iter()
        .any(|r| names_action(&r.actions, &["destroy_dummy_bot", "destroy_all_dummy_bots"]));
    // Per subroutine, whether every reference to it is a call from a rule
    // whose event player is there; refused until nothing changes.
    let mut subs = [!destroys; 256];
    let live = |r: &Rule, subs: &[bool; 256]| match &r.event {
        EventHeader::Player { event, .. } => {
            !destroys && catalog().event(*event).ident == "ongoing_each_player"
        }
        EventHeader::Subroutine(s) => subs[usize::from(s.0)],
        EventHeader::Global(_) => false,
    };
    loop {
        let before = subs;
        for r in &p.rules {
            let from_live = live(r, &subs);
            sub_references(p, &r.actions, &mut |id, sub| {
                if !from_live || id != Special::get().call_subroutine {
                    subs[usize::from(sub)] = false;
                }
            });
        }
        if subs == before {
            return p.rules.iter().map(|r| live(r, &subs)).collect();
        }
    }
}

/// The blocks inside `s`.
fn blocks(s: &Stmt) -> Vec<&[Stmt]> {
    match s {
        Stmt::Action { .. } => Vec::new(),
        Stmt::If {
            then, elifs, els, ..
        } => std::iter::once(then.as_slice())
            .chain(elifs.iter().map(|(_, b)| b.as_slice()))
            .chain(els.as_deref())
            .collect(),
        Stmt::While { body, .. } | Stmt::For { body, .. } => vec![body],
    }
}

fn names_action(stmts: &[Stmt], idents: &[&str]) -> bool {
    stmts.iter().any(|s| {
        matches!(s, Stmt::Action { id, .. } if idents.contains(&catalog().action(*id).ident))
            || blocks(s).iter().any(|b| names_action(b, idents))
    })
}

fn sub_references(p: &Program, stmts: &[Stmt], f: &mut impl FnMut(ActionId, u8)) {
    for s in stmts {
        if let Stmt::Action { id, args, .. } = s {
            for &a in args.iter() {
                if let Expr::SubRef(sub) = p.expr(a) {
                    f(*id, sub.0);
                }
            }
        }
        for b in blocks(s) {
            sub_references(p, b, f);
        }
    }
}
