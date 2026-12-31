//! What expressions read and what actions do, as the checks need them.

use crate::graph::Memo;
use crate::ir::{Expr, ExprId, Program, VarScope};
use crate::sim::eval::{Op, ops};
use crate::sim::exec::Ins;
use overrust_catalog::{ActionId, Catalog, catalog};

/// A variable: its scope and index.
pub(crate) type Var = (VarScope, u16);

/// Flags of an expression, computed once per expression.
pub(crate) const RANDOM: u8 = 1;
/// Reads game state that actions can change (positions, health, players,
/// the last created entity, the oracle's values).
pub(crate) const WORLD: u8 = 2;
/// Reads a variable.
pub(crate) const VARS: u8 = 4;
/// Reads the event player or an event value.
pub(crate) const EVENT: u8 = 8;
/// Reads something constant within a tick but not known in advance
/// (`Total Time Elapsed`, workshop settings).
pub(crate) const UNKNOWN: u8 = 16;

/// Per-expression flags and the number of values each evaluates.
pub(crate) struct ExprFacts {
    pub flags: Vec<u8>,
    pub values: Vec<u32>,
}

impl ExprFacts {
    /// One pass over the arena: a node's arguments always come before it.
    pub fn new(p: &Program) -> ExprFacts {
        let table = ops();
        let mut flags = vec![0u8; p.exprs.len()];
        let mut values = vec![0u32; p.exprs.len()];
        for (i, e) in p.exprs.iter().enumerate() {
            let (f, v) = match e {
                Expr::Num(_) => (0, 1),
                Expr::Text(_) | Expr::Literal(..) | Expr::VarRef(..) | Expr::SubRef(_) => (0, 0),
                Expr::Global(_) => (VARS, 1),
                Expr::Player(pl, _) => {
                    let k = pl.0 as usize;
                    if k < i {
                        (VARS | flags[k], values[k].saturating_add(1))
                    } else {
                        (VARS, 1)
                    }
                }
                Expr::Value(id, args) => {
                    let mut f = op_flags(table[id.0 as usize]);
                    let mut v = 1u32;
                    for a in args.iter() {
                        let k = a.0 as usize;
                        if k < i {
                            f |= flags[k];
                            v = v.saturating_add(values[k]);
                        }
                    }
                    (f, v)
                }
            };
            flags[i] = f;
            values[i] = v;
        }
        ExprFacts { flags, values }
    }

    pub fn flags(&self, e: ExprId) -> u8 {
        self.flags.get(e.0 as usize).copied().unwrap_or(WORLD)
    }

    pub fn values(&self, e: ExprId) -> u32 {
        self.values.get(e.0 as usize).copied().unwrap_or(1)
    }
}

/// The flags a value contributes by itself (its arguments add theirs).
fn op_flags(op: Op) -> u8 {
    match op {
        Op::RandInt | Op::RandReal | Op::RandValue | Op::Randomized => RANDOM,
        Op::EventPlayer | Op::EventValue(_) | Op::Role(_) => EVENT,
        Op::Setting | Op::TotalTime => UNKNOWN,
        Op::GlobalVar | Op::PlayerVar => VARS,
        Op::Number
        | Op::Unary(_)
        | Op::Abs
        | Op::Binary(_)
        | Op::Round
        | Op::Atan(_)
        | Op::Bool(_)
        | Op::Null
        | Op::And
        | Op::Or
        | Op::Not
        | Op::Compare
        | Op::IfThenElse
        | Op::First
        | Op::Array
        | Op::EmptyArray
        | Op::Append
        | Op::Remove
        | Op::Contains
        | Op::Slice
        | Op::CountOf
        | Op::FirstOf
        | Op::LastOf
        | Op::IndexOf
        | Op::ValueIn
        | Op::Filtered
        | Op::Mapped
        | Op::Sorted
        | Op::ForAll
        | Op::ForAny
        | Op::CurElem
        | Op::CurIdx
        | Op::Vector
        | Op::Const(_)
        | Op::Component(_)
        | Op::Towards
        | Op::Direction
        | Op::Distance
        | Op::Dot
        | Op::Cross
        | Op::Normalize
        | Op::Magnitude
        | Op::CustomString
        | Op::LocalString
        | Op::StringContains
        | Op::StringLength
        | Op::Str(_)
        | Op::CustomColor => 0,
        // Not folded: the simulator computes them, but a zero vector or a
        // half turn rests on an unmeasured convention (`geom.zero-vector`,
        // `geom.half-turn`) that the analysis would not record.
        Op::AngleBetween | Op::AngleDiff => WORLD,
        _ => WORLD,
    }
}

/// The number a `Number` slot reads from a literal: `True` is 1, `False` and
/// `Null` are 0 (`num.bool-argument`; `short-numbers` writes the first two
/// for 1 and 0, and hand-written text has all three). `None` for anything else.
pub(crate) fn number(p: &Program, e: ExprId) -> Option<f64> {
    match p.expr(e) {
        Expr::Num(n) => Some(*n),
        Expr::Value(v, _) => match ops()[v.0 as usize] {
            Op::Bool(b) => Some(f64::from(u8::from(b))),
            Op::Null => Some(0.0),
            _ => None,
        },
        _ => None,
    }
}

/// The variables an expression reads, appended to `out`, one more than once
/// perhaps.
pub(crate) fn reads(p: &Program, e: ExprId, out: &mut Vec<Var>) {
    let mut stack = vec![e];
    let mut been = Memo::default();
    while let Some(e) = stack.pop() {
        if !been.enter(e) {
            continue;
        }
        match p.expr(e) {
            Expr::Global(v) => out.push((VarScope::Global, v.0)),
            Expr::Player(pl, v) => {
                out.push((VarScope::Player, v.0));
                stack.push(*pl);
            }
            Expr::Value(_, args) => stack.extend(args.iter().copied()),
            _ => {}
        }
    }
}

/// The catalog ids the checks dispatch on.
pub(crate) struct Acts {
    pub wait: ActionId,
    pub wait_until: ActionId,
    pub abort: ActionId,
    pub abort_if: ActionId,
    pub abort_if_false: ActionId,
    pub abort_if_true: ActionId,
    pub r#loop: ActionId,
    pub loop_if: ActionId,
    pub loop_if_false: ActionId,
    pub loop_if_true: ActionId,
    pub skip: ActionId,
    pub skip_if: ActionId,
    pub call: ActionId,
    pub start_rule: ActionId,
    pub set_gv: ActionId,
    pub set_pv: ActionId,
    pub mod_gv: ActionId,
    pub mod_pv: ActionId,
    pub chases: [ActionId; 4],
    /// Actions that change nothing a value can read (messages, sounds,
    /// played effects, the inspector).
    pub inert: Vec<ActionId>,
}

impl Acts {
    pub fn get() -> &'static Acts {
        static A: std::sync::OnceLock<Acts> = std::sync::OnceLock::new();
        A.get_or_init(|| {
            let c = catalog();
            let sp = crate::Special::get();
            let inert = [
                "small_message",
                "big_message",
                "play_effect",
                "log_to_inspector",
                "disable_inspector_recording",
                "enable_inspector_recording",
                "communicate",
            ]
            .iter()
            .filter_map(|a| c.action_by_ident(a))
            .collect();
            Acts {
                wait: sp.wait,
                wait_until: c.must_action("wait_until"),
                abort: sp.abort,
                abort_if: sp.abort_if,
                abort_if_false: c.must_action("abort_if_condition_is_false"),
                abort_if_true: c.must_action("abort_if_condition_is_true"),
                r#loop: sp.r#loop,
                loop_if: sp.loop_if,
                loop_if_false: c.must_action("loop_if_condition_is_false"),
                loop_if_true: c.must_action("loop_if_condition_is_true"),
                skip: sp.skip,
                skip_if: sp.skip_if,
                call: sp.call_subroutine,
                start_rule: sp.start_rule,
                set_gv: sp.set_global_var,
                set_pv: sp.set_player_var,
                mod_gv: sp.modify_global_var,
                mod_pv: sp.modify_player_var,
                chases: [
                    c.must_action("chase_global_var_at_rate"),
                    c.must_action("chase_global_var_over_time"),
                    c.must_action("chase_player_var_at_rate"),
                    c.must_action("chase_player_var_over_time"),
                ],
                inert,
            }
        })
    }

    /// Whether `ins` is `Loop` or one of its conditional forms.
    pub fn restarts(&self, ins: &Ins<'_>) -> bool {
        let loops = [
            self.r#loop,
            self.loop_if,
            self.loop_if_false,
            self.loop_if_true,
        ];
        matches!(ins, Ins::Act { id, .. } if loops.contains(id))
    }

    /// Control flow and variable writes: everything else acts on the game.
    pub fn acts_on_world(&self, id: ActionId, args: &[ExprId], p: &Program) -> bool {
        let control = [
            self.wait,
            self.wait_until,
            self.abort,
            self.abort_if,
            self.abort_if_false,
            self.abort_if_true,
            self.r#loop,
            self.loop_if,
            self.loop_if_false,
            self.loop_if_true,
            self.skip,
            self.skip_if,
            self.call,
            self.start_rule,
        ];
        if control.contains(&id) || self.inert.contains(&id) {
            return false;
        }
        // Variable writes, chases included (a chase moves its variable
        // only between ticks).
        !args.iter().any(|&a| matches!(p.expr(a), Expr::VarRef(..)))
    }
}

/// The variables an action writes (its variable arguments).
pub(crate) fn writes(p: &Program, args: &[ExprId], out: &mut Vec<Var>) {
    for &a in args {
        if let Expr::VarRef(s, v) = p.expr(a) {
            out.push((*s, v.0));
        }
    }
}

/// The index of a variant of the `Operation` enum, by identifier.
pub(crate) fn operation(c: &Catalog, ident: &str) -> Option<u16> {
    let e = c.enum_(crate::Special::get().operation);
    e.variants
        .iter()
        .position(|v| v.ident == ident)
        .map(|i| i as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_geometry_values_are_not_folded() {
        for op in [
            Op::AngleBetween,
            Op::AngleDiff,
            Op::Nearest(false),
            Op::Nearest(true),
            Op::WithinRadius,
        ] {
            assert_eq!(op_flags(op), WORLD);
        }
    }
}
