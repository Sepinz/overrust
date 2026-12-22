//! Shorter forms of the numbers 0 and 1 (`--experimental const-forms`),
//! a prototype of the size study (P1, `docs/research/phase3/size-study.md`).
//!
//! A number literal costs 2 elements; `Null`, `False` and `True` cost 1
//! (`overrust_workshop::count`). Where the game reads the short form as
//! the number, `0` can be written `False` or `Null` and `1` `True`, one
//! element less each time.
//!
//! What the game is known to do (check A11, 2026-11-29): `True`, `False`
//! and `Null` act as 1, 0 and 0 in `+`, `*` and `+=`, and `0 == False`,
//! `0 == Null`, `1 == True` hold. A number compared with a Bool compares
//! as a Bool: `7 == True` and `2 == True` hold, so `x == 1` is not
//! `x == True`. Everything else below is **not measured** and each use
//! is a context of its own, enabled separately:
//!
//! * `slot`: an argument of a parameter the catalog types `Number`
//!   (`Vector(10, 0, 5)`, `Wait(1)`, an index): the game converts what it
//!   is given to a number whatever the argument's own type, so the choice
//!   does not depend on any variable's type. Needs a Bool in a Number
//!   slot to read as 0 or 1 (OverPy writes these).
//! * `arith`: an operand of `Add`, `Subtract`, `Multiply`, `Divide`. Needs
//!   the other operand to be a number (the IR does not know the type of a
//!   variable), and `Subtract`/`Divide` with a Bool, which A11 did not
//!   measure.
//! * `modify`: `+= 1` and `-= 1` (A11 measured `+=`; the variable's type is
//!   not known to the IR either).
//! * `set`: `x = 0` as `x = Null`, `x = 1` as `x = True`. The variable
//!   then holds a Null or a Bool, which every later read sees: arrays,
//!   strings and comparisons may tell it from a number.
//! * `cmp-eq`: `x == 0` and `x != 0` as `x == Null` (mixed-type
//!   comparisons are not symmetric or transitive).
//! * `cmp-ord`: `x < 0`, `x > 0`, ... as `x < Null`. Measured: Null orders
//!   as 0 in every row of F1q and F1r (2026-12-12, game 2.26.0.0: `Null <
//!   0` False, `Null <= 0` True, `-1 < Null` True), though a **False does
//!   not**: `False < 0` is True and `-1 < False` False. So an ordered
//!   comparison is never given a False (or a True, not measured there):
//!   only the Null form of 0 is used in one.
//! * `cmp-one`: `x == 1` as `x == True`, for `==` and `!=` only. **Wrong**
//!   for `x == 7`; only here to count what OverPy's size mode can take. An
//!   ordered comparison keeps its 1 (`x < 1` as `x < True` would give the
//!   game a Bool to order, F1q, F1r).
//!
//! What orders in the game is not what is equal: `False == 0` holds and
//! `False < 0` holds with it. So no context writes `False` or `True` where
//! the game itself puts a number in an ordered comparison: the bounds of a
//! `For` (`start`, `stop`), and the arguments of the values that compare an
//! argument (`EXCLUDED`). The step of a `For Global Variable` was read as
//! `True` (E01 L1, 2026-12-21), which `--goal size` writes.
//!
//! The flag turns on `slot` only, in every slot the catalog types Number
//! that is not excluded. `--goal size` runs `slot` in the slots and with
//! the values that were read in game and no others (`read_slots::READ`:
//! `Wait(True)`, `Vector(x, False, z)`, `Skip If(c, True)`, ... each with
//! its run; one short form in a `Vector`); the flag is the wide form. The
//! study sets `OVERRUST_CONST_FORMS` (a comma-separated list of the names
//! above, or `all`) to measure each context on its own; that variable is for
//! the study and goes with the prototype.
//!
//! Array elements, `Custom String` arguments, and anything the program
//! displays or stores are never rewritten by `slot`: a `True` there would
//! show as "True", not 1.

use crate::boolvars::{BoolVars, is_bool};
use overrust_catalog::{BaseTy, catalog};
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};
use overrust_workshop::read_slots;

pub const SLOT: u32 = 1;
pub const ARITH: u32 = 2;
pub const MODIFY: u32 = 4;
pub const SET: u32 = 8;
pub const CMP_EQ: u32 = 16;
pub const CMP_ORD: u32 = 32;
pub const CMP_ONE: u32 = 64;

const NAMES: &[(&str, u32)] = &[
    ("slot", SLOT),
    ("arith", ARITH),
    ("modify", MODIFY),
    ("set", SET),
    ("cmp-eq", CMP_EQ),
    ("cmp-ord", CMP_ORD),
    ("cmp-one", CMP_ONE),
];

/// The contexts the flag enables, unless the study overrides them.
pub fn contexts() -> u32 {
    match std::env::var("OVERRUST_CONST_FORMS") {
        Ok(s) => s
            .split(',')
            .map(str::trim)
            .map(|n| {
                if n == "all" {
                    NAMES.iter().fold(0, |a, (_, b)| a | b)
                } else {
                    NAMES.iter().find(|(x, _)| *x == n).map_or(0, |(_, b)| *b)
                }
            })
            .fold(0, |a, b| a | b),
        Err(_) => SLOT,
    }
}

/// Actions and values whose Number arguments the `slot` context leaves alone, each
/// for the reason given with it (see `Cx::allowed`).
///
/// The simulator reads every Number slot as a number (`Sim::number_slots`,
/// `num.bool-argument`), so `Ammo(p, 1)` and `Ammo(p, True)` are one draw
/// and `String Slice` reads its bounds alike: the exclusions of the first
/// prototype that stood for a gap in the simulator are gone where the game
/// was read with a True or False in the slot (`String Slice`, F4d). The
/// rest stay, each for a reason that is the game's, not the simulator's.
const EXCLUDED: &[&str] = &[
    // Slots not read in game: the simulator takes them as numbers like any
    // other (`num.bool-argument-other`, derived), but these four stand in
    // for values it does not compute, so no run can vouch for them.
    "ammo",
    "max_ammo",
    "objective_position",
    "direction_from_angles",
    // A precaution, not seen to matter: they pass an argument through
    // unchanged, so the result could be the Bool.
    "min",
    "max",
    // `Number(x)` is its argument (the game takes only a literal in it):
    // a False there would be the value.
    "number",
    // A precaution, not seen to matter: the destination ends up in a
    // variable.
    "chase_global_var_at_rate",
    "chase_global_var_over_time",
    "chase_player_var_at_rate",
    "chase_player_var_over_time",
    // They compare their argument with a distance, an angle or the time
    // since the action began (`<=`, `<`, `>=`): a False is not 0 in an
    // ordered comparison (F1q, F1r, 2026-12-12).
    "players_within_radius",
    "is_in_view_angle",
    "wait_until",
    // F4i (2026-12-12; r9 run 16): the control failed, `Set Player Score`
    // did not take in Team Deathmatch, so a False or True there was not
    // read.
    "set_player_score",
    // A precaution, not seen to matter: an effect's arguments are kept
    // and recorded as written.
    "create_effect",
    "play_effect",
    "create_projectile_effect",
    "create_beam_effect",
];

/// Where an expression sits.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Other,
    Slot,
    Arith,
    Modify,
    Set,
    CmpEq,
    CmpOrd,
}

struct Cx {
    on: u32,
    /// Only the slots and values of `read_slots::READ` (`--goal size`).
    read_only: bool,
    /// Study only: `OVERRUST_CONST_FORMS_ONLY=ident,ident` limits the
    /// `slot` context to arguments of these actions and values.
    only: Option<Vec<String>>,
    sp: &'static Special,
    changed: u32,
}

/// Rewrites `prog` in the contexts `on`, in every slot the catalog types
/// Number that is not excluded; returns how many literals were shortened.
/// This is what `--experimental const-forms` does.
pub fn run(prog: &mut Program, on: u32) -> u32 {
    run_with(prog, on, false)
}

/// What `--goal size` does: the `slot` context in the slots and with the
/// values that were read in game (`overrust_workshop::read_slots::READ`)
/// and nowhere else.
pub fn run_read(prog: &mut Program) -> u32 {
    run_with(prog, SLOT, true)
}

fn run_with(prog: &mut Program, on: u32, read_only: bool) -> u32 {
    let mut b = Builder::from_program(std::mem::take(prog));
    let mut cx = Cx {
        on,
        read_only,
        only: std::env::var("OVERRUST_CONST_FORMS_ONLY")
            .ok()
            .map(|v| v.split(',').map(str::to_string).collect()),
        sp: Special::get(),
        changed: 0,
    };
    let mut rules = std::mem::take(&mut b.prog.rules);
    for r in &mut rules {
        for c in &mut r.conditions {
            *c = cx.expr(&mut b, *c, At::Other);
        }
        cx.block(&mut b, &mut r.actions);
    }
    b.prog.rules = rules;
    *prog = b.prog;
    cx.changed
}

/// A positive 0 as `false`, a 1 as `true`; any other expression none.
fn literal_01(b: &Builder, e: ExprId) -> Option<bool> {
    match b.get(e) {
        Expr::Num(n) if *n == 0.0 && n.is_sign_positive() => Some(false),
        Expr::Num(n) if *n == 1.0 => Some(true),
        _ => None,
    }
}

fn number_slot(ty: overrust_catalog::Ty) -> bool {
    ty.base == BaseTy::Number && ty.depth == 0
}

/// The first row of `READ` that covers argument `i` of the call of `f`: its
/// parameters all hold a literal 0 or 1, and the values were read together.
fn read_row_with(
    b: &Builder,
    f: &overrust_catalog::Func,
    args: &[ExprId],
    i: usize,
) -> Option<usize> {
    read_slots::READ.iter().position(|r| {
        if r.ident != f.ident {
            return false;
        }
        let at: Option<Vec<usize>> = r
            .params
            .iter()
            .map(|n| f.params.iter().position(|p| p.name == *n))
            .collect();
        let Some(at) = at else { return false };
        if !at.contains(&i) {
            return false;
        }
        let vals: Option<Vec<bool>> = at
            .iter()
            .map(|&k| args.get(k).and_then(|&a| literal_01(b, a)))
            .collect();
        vals.is_some_and(|v| r.tuples.contains(&v.as_slice()))
    })
}

impl Cx {
    fn block(&mut self, b: &mut Builder, stmts: &mut [Stmt]) {
        for s in stmts {
            match s {
                Stmt::Action { id, args, .. } => self.action(b, *id, args),
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    *cond = self.expr(b, *cond, At::Other);
                    self.block(b, then);
                    for (c, body) in elifs {
                        *c = self.expr(b, *c, At::Other);
                        self.block(b, body);
                    }
                    if let Some(e) = els {
                        self.block(b, e);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    *cond = self.expr(b, *cond, At::Other);
                    self.block(b, body);
                }
                Stmt::For {
                    player,
                    start,
                    stop,
                    step,
                    body,
                    ..
                } => {
                    // The control variable may be assigned the start as it is
                    // written: a `False` there would be what the variable
                    // holds, and the loop orders it against the stop, where
                    // a False is not 0 (F1q, F1r). Neither is rewritten. The
                    // step is, as `True`, in the global form (E01 L1).
                    let step_at = if self.read_only
                        && player.is_none()
                        && self.for_step_ok(b, [*start, *stop, *step])
                    {
                        At::Slot
                    } else {
                        At::Other
                    };
                    if let Some(p) = player {
                        *p = self.expr(b, *p, At::Other);
                    }
                    *start = self.expr(b, *start, At::Other);
                    *stop = self.expr(b, *stop, At::Other);
                    *step = self.expr(b, *step, step_at);
                    self.block(b, body);
                }
            }
        }
    }

    fn action(&mut self, b: &mut Builder, id: overrust_catalog::ActionId, args: &mut [ExprId]) {
        if catalog()
            .action(id)
            .tags
            .has(overrust_catalog::Tags::LITERAL)
        {
            return;
        }
        let sp = self.sp;
        let params = &catalog().action(id).params;
        let last = args.len().saturating_sub(1);
        let sets = [
            sp.set_global_var,
            sp.set_player_var,
            sp.set_global_var_at_index,
            sp.set_player_var_at_index,
        ];
        let mods = [
            sp.modify_global_var,
            sp.modify_player_var,
            sp.modify_global_var_at_index,
            sp.modify_player_var_at_index,
        ];
        let additive = mods.contains(&id)
            && last > 0
            && matches!(b.get(args[last - 1]), Expr::Literal(en, v)
                if *en == sp.operation
                    && matches!(catalog().enum_(*en).variants[*v as usize].ident, "Add" | "Subtract"));
        let orig: Vec<ExprId> = args.to_vec();
        for (i, a) in args.iter_mut().enumerate() {
            let at = if sets.contains(&id) && i == last {
                At::Set
            } else if additive && i == last {
                At::Modify
            } else if params.get(i).is_some_and(|p| number_slot(p.ty))
                && self.slot_ok(b, catalog().action(id), &orig, i)
            {
                At::Slot
            } else {
                At::Other
            };
            *a = self.expr(b, *a, at);
        }
    }

    /// Whether the step of a `For Global Variable` may be written short.
    fn for_step_ok(&self, b: &Builder, [start, stop, step]: [ExprId; 3]) -> bool {
        let c = catalog();
        let Some(f) = c.action_by_ident("for_global_var").map(|id| c.action(id)) else {
            return false;
        };
        // The variable, then the start, the stop and the step.
        self.slot_ok(b, f, &[start, start, stop, step], 3)
    }

    /// Whether argument `i` of a call of `f` may be written short: in
    /// `read_only` mode, when it is in a row of `READ` whose parameters all
    /// hold a literal 0 or 1 and whose values were read together (the first
    /// such argument alone, for a callee read one short form at a time);
    /// else whenever the callee is not excluded.
    fn slot_ok(&self, b: &Builder, f: &overrust_catalog::Func, args: &[ExprId], i: usize) -> bool {
        if !self.read_only {
            return self.allowed(f.ident);
        }
        if !read_slots::ONE_AT_A_TIME.contains(&f.ident) {
            return read_row_with(b, f, args, i).is_some();
        }
        // Read with ordinary numbers beside the short form, so not beside
        // one that is there already.
        let short = |&e: &ExprId| {
            is_bool(&b.prog, e, &BoolVars::default())
                || matches!(b.get(e), Expr::Value(v, _) if *v == self.sp.null)
        };
        !args.iter().any(short)
            && (0..args.len())
                .filter_map(|k| read_row_with(b, f, args, k).map(|row| (row, k)))
                .min()
                .is_some_and(|(_, k)| k == i)
    }

    fn allowed(&self, ident: &str) -> bool {
        if EXCLUDED.contains(&ident) {
            return false;
        }
        self.only
            .as_ref()
            .is_none_or(|l| l.iter().any(|x| x == ident))
    }

    fn expr(&mut self, b: &mut Builder, e: ExprId, at: At) -> ExprId {
        match b.get(e).clone() {
            Expr::Num(n) => self.literal(b, e, n, at),
            Expr::Value(v, args) => {
                // Settings take literals only: no argument is rewritten
                // (the catalog's `[literal]`, not a list of names).
                if catalog().value(v).tags.has(overrust_catalog::Tags::LITERAL) {
                    return e;
                }
                let sp = self.sp;
                let mut new = Vec::with_capacity(args.len());
                let params = &catalog().value(v).params;
                let cmp_kind = (v == sp.compare && args.len() == 3).then(|| match b.get(args[1]) {
                    Expr::Literal(en, var) if *en == sp.operator => {
                        match catalog().enum_(*en).variants[*var as usize].ident {
                            "Eq" | "Ne" => At::CmpEq,
                            _ => At::CmpOrd,
                        }
                    }
                    _ => At::Other,
                });
                let arith = [sp.add, sp.subtract, sp.multiply, sp.divide].contains(&v);
                for (i, &a) in args.iter().enumerate() {
                    let child = if let Some(k) = cmp_kind {
                        if i == 1 { At::Other } else { k }
                    } else if arith {
                        At::Arith
                    } else if params.get(i).is_some_and(|p| number_slot(p.ty))
                        && self.slot_ok(b, catalog().value(v), &args, i)
                    {
                        At::Slot
                    } else {
                        At::Other
                    };
                    new.push(self.expr(b, a, child));
                }
                if new[..] == args[..] {
                    e
                } else {
                    b.value(v, &new)
                }
            }
            Expr::Player(p, v) => {
                let np = self.expr(b, p, At::Other);
                if np == p {
                    e
                } else {
                    b.add(Expr::Player(np, v))
                }
            }
            _ => e,
        }
    }

    fn literal(&mut self, b: &mut Builder, e: ExprId, n: f64, at: At) -> ExprId {
        let zero = n == 0.0 && n.is_sign_positive();
        let one = n == 1.0;
        if !zero && !one {
            return e;
        }
        let want = |flag| self.on & flag != 0;
        let new = match (at, zero) {
            (At::Slot, true) if want(SLOT) => b.bool(false),
            (At::Slot, false) if want(SLOT) => b.bool(true),
            (At::Arith, true) if want(ARITH) => b.null(),
            (At::Arith, false) if want(ARITH) => b.bool(true),
            (At::Modify, false) if want(MODIFY) => b.bool(true),
            (At::Set, true) if want(SET) => b.null(),
            (At::Set, false) if want(SET) => b.bool(true),
            (At::CmpEq, true) if want(CMP_EQ) => b.null(),
            (At::CmpOrd, true) if want(CMP_ORD) => b.null(),
            // Not in an ordered comparison: a True there is not measured,
            // and a False orders below every number (F1q, F1r).
            (At::CmpEq, false) if want(CMP_ONE) => b.bool(true),
            _ => return e,
        };
        self.changed += 1;
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overrust_catalog::{Func, Ty};
    use overrust_syntax::Diagnostics;
    use overrust_workshop::parse::parse_workshop;

    fn filler(ty: Ty) -> &'static str {
        if ty.depth > 0 {
            return "Empty Array";
        }
        match ty.base {
            BaseTy::Number | BaseTy::Any => "7",
            BaseTy::Bool => "True",
            BaseTy::String => "Custom String(\"abc\")",
            BaseTy::Vector => "Vector(1, 2, 3)",
            BaseTy::Player => "Host Player",
            BaseTy::Players => "All Players(All Teams)",
            BaseTy::Team => "All Teams",
            BaseTy::Hero => "Hero(Ana)",
            BaseTy::Var => "A",
            _ => "Null",
        }
    }

    /// The call of `f` with `set[k].1` in the parameter named `set[k].0`,
    /// 7 in the other Number slots, the catalog's default elsewhere.
    fn call(f: &Func, set: &[(&str, &str)]) -> String {
        let args: Vec<String> = f
            .params
            .iter()
            .map(|p| match set.iter().find(|(n, _)| *n == p.name) {
                Some((_, lit)) => (*lit).to_string(),
                None if number_slot(p.ty) => "7".to_string(),
                None => p.default.unwrap_or_else(|| filler(p.ty)).to_string(),
            })
            .collect();
        format!("{}({})", f.wname, args.join(", "))
    }

    /// The arguments of the call `body` (an action or `Global.A = value`),
    /// before and after `run_read`.
    fn rewritten(f: &Func, is_action: bool, set: &[(&str, &str)]) -> Option<Vec<usize>> {
        let c = call(f, set);
        let body = if f.ident.starts_with("for_") {
            format!("{c}; End;")
        } else if is_action {
            format!("{c};")
        } else {
            format!("Global.A = {c};")
        };
        let src = format!(
            "variables {{ global: 0: A 1: B }}\nrule(\"t\") {{ event {{ Ongoing - Global; }} actions {{ {body} }} }}"
        );
        let mut d = Diagnostics::new();
        let mut p = parse_workshop(&src, 0, &mut d);
        if d.has_errors() {
            return None;
        }
        let args_of = |p: &Program| -> Vec<ExprId> {
            let args = match p.rules[0].actions.first() {
                Some(Stmt::Action { args, .. }) => args,
                // In the order of the parameters; the start stands for the
                // control variable, which is no expression.
                Some(Stmt::For {
                    player,
                    start,
                    stop,
                    step,
                    ..
                }) => {
                    let head = player.iter().copied();
                    return head.chain([*start, *start, *stop, *step]).collect();
                }
                _ => return vec![],
            };
            if is_action {
                return args.to_vec();
            }
            match p.expr(args[1]) {
                Expr::Value(_, a) => a.to_vec(),
                _ => vec![],
            }
        };
        let before = args_of(&p);
        // Only a number literal can be written short here; a call among the
        // arguments (a default `Vector(0, 1, 0)`) is rewritten, if at all,
        // by its own row.
        let literal: Vec<bool> = before
            .iter()
            .map(|&e| matches!(p.expr(e), Expr::Num(_)))
            .collect();
        run_read(&mut p);
        let after = args_of(&p);
        if before.len() != after.len() {
            return None;
        }
        Some(
            (0..before.len())
                .filter(|&i| literal[i] && before[i] != after[i])
                .collect(),
        )
    }

    /// `--goal size` rewrites a slot only where a row of `READ` says the
    /// game was given that value there, and nowhere else: every callee
    /// with a Number slot, each slot at 0 and at 1 (the others at 7), and
    /// every tuple of 0 and 1 over the parameters of each multi-parameter
    /// row.
    #[test]
    fn read_only_touches_nothing_outside_the_rows_read_in_game() {
        let cat = catalog();
        let mut swept = 0;
        let mut bad = Vec::new();
        let callees = cat
            .actions
            .iter()
            .map(|f| (f, true))
            .chain(cat.values.iter().map(|f| (f, false)));
        for (f, is_action) in callees {
            if f.tags.has(overrust_catalog::Tags::LITERAL) {
                continue;
            }
            let rows: Vec<_> = read_slots::READ
                .iter()
                .filter(|r| r.ident == f.ident)
                .collect();
            // Single slots, at 0 and at 1.
            for p in f.params.iter().filter(|p| number_slot(p.ty)) {
                for v in [false, true] {
                    let lit = if v { "1" } else { "0" };
                    let Some(got) = rewritten(f, is_action, &[(p.name, lit)]) else {
                        continue;
                    };
                    swept += 1;
                    let want = rows
                        .iter()
                        .any(|r| r.params == [p.name] && r.tuples.contains(&[v].as_slice()));
                    let at = f.params.iter().position(|q| q.name == p.name).unwrap();
                    if got != if want { vec![at] } else { vec![] } {
                        bad.push(format!("{} {} = {lit}: {got:?}", f.ident, p.name));
                    }
                }
            }
            // The rows of several parameters, over all their 0/1 tuples.
            for r in rows.iter().filter(|r| r.params.len() > 1) {
                for bits in 0..(1u32 << r.params.len()) {
                    let vals: Vec<bool> = (0..r.params.len()).map(|k| bits >> k & 1 == 1).collect();
                    let set: Vec<(&str, &str)> = r
                        .params
                        .iter()
                        .zip(&vals)
                        .map(|(n, v)| (*n, if *v { "1" } else { "0" }))
                        .collect();
                    let Some(got) = rewritten(f, is_action, &set) else {
                        continue;
                    };
                    swept += 1;
                    let at: Vec<usize> = r
                        .params
                        .iter()
                        .map(|n| f.params.iter().position(|q| q.name == *n).unwrap())
                        .collect();
                    let want = r.tuples.contains(&vals.as_slice());
                    if got != if want { at } else { vec![] } {
                        bad.push(format!("{} {:?} = {vals:?}: {got:?}", f.ident, r.params));
                    }
                }
            }
        }
        assert!(swept > 250, "only {swept} cases swept");
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn every_row_names_a_number_slot_of_a_callee_that_exists() {
        for r in read_slots::READ {
            let cat = catalog();
            let f = cat
                .action_by_ident(r.ident)
                .map(|a| cat.action(a))
                .or_else(|| cat.value_by_ident(r.ident).map(|v| cat.value(v)))
                .unwrap_or_else(|| panic!("no callee {}", r.ident));
            for n in r.params {
                let p = f.params.iter().find(|p| p.name == *n);
                assert!(p.is_some_and(|p| number_slot(p.ty)), "{} {n}", r.ident);
            }
            assert!(r.tuples.iter().all(|t| t.len() == r.params.len()));
            assert!(!r.run.is_empty());
        }
    }
}
