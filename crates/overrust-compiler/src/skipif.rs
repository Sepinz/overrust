//! `If` of one action as `Skip If` (`--experimental skip-if`), a prototype
//! of the size study (P1, `docs/research/phase3/size-study.md`).
//!
//! ```text
//! If(c); A; End;   =>   Skip If(!c, True); A;
//! ```
//!
//! `If` and `End` are two actions; `Skip If` is one, and its count
//! written `True` costs nothing as a top-level argument (a number costs
//! 1): one element saved per `If`, none where the `If` closes the rule
//! and its `End` is omitted already. The pass keeps a rule's rewrite only
//! if the rule is smaller by the cost model.
//!
//! The body must be exactly one plain action (a block spans several), the
//! `If` has no `Else If` or `Else`, and the rule has no counted jump of
//! its own (`Special::counted_jumps`): removing an action would move where
//! such a jump lands. It runs after the nesting pass, which cannot add a
//! temporary inside a rule with a counted jump (it reports an error).
//!
//! `!c` is written without a `Not` (which would cost the saving). `Is Alive`
//! as `Is Dead` is still left out, but no longer for want of evidence: A9
//! did not cover a Null player, a player who left or hero select, and
//! f5-alive.ow F5a to F5e (2026-12-12, game 2.26.0.0) did: `Is Alive ==
//! !Is Dead` held for Null (Alive True, Dead False), the
//! host at hero select and a bot about to leave. The rewrite is safe on
//! that evidence; enabling it is a choice for a later change, since it
//! changes this pass's output.
//!
//! * `!x` is `x`: `If(!x)` runs when `x` is falsy, `Skip If(x)` skips when
//!   it is truthy, for any type;
//! * `a == b` is `a != b` and back (valid for every type, as `opt` uses);
//! * with `OVERRUST_SKIP_IF=ordered` (study only, for the ceiling): `<` is
//!   `>=` and `>` is `<=`, which is not proved for every type:
//!   mixed-type comparisons are neither symmetric nor transitive
//!   (`False < 0` and `False == 0` both hold), and the game's tolerance
//!   in comparing numbers is not measured. OverPy's size mode writes it.
//!
//! The count `True` is a Bool where a parameter wants a Number, the same
//! unmeasured fact as `const-forms` (its `slot` context).

use overrust_catalog::catalog;
use overrust_workshop::Special;
use overrust_workshop::build::Builder;
use overrust_workshop::count::Counter;
use overrust_workshop::ir::{Expr, ExprId, Program, Stmt};

/// Whether `<` and `>` may be flipped (the study's ceiling).
fn ordered() -> bool {
    std::env::var("OVERRUST_SKIP_IF").is_ok_and(|v| v.split(',').any(|x| x == "ordered"))
}

/// Rewrites `prog`; returns how many `If`s became a `Skip If`.
pub fn run(prog: &mut Program) -> u32 {
    let sp = Special::get();
    let flip = ordered();
    let mut b = Builder::from_program(std::mem::take(prog));
    let mut rules = std::mem::take(&mut b.prog.rules);
    let mut done = 0;
    for r in &mut rules {
        if r.disabled || sp.counted_jumps(&r.actions) {
            continue;
        }
        let before = Counter::new(&b.prog).rule(r).elements;
        let saved = r.actions.clone();
        let mut n = 0;
        block(&mut b, &mut r.actions, flip, &mut n);
        if n == 0 {
            continue;
        }
        if Counter::new(&b.prog).rule(r).elements < before {
            done += n;
        } else {
            r.actions = saved;
        }
    }
    b.prog.rules = rules;
    *prog = b.prog;
    done
}

fn block(b: &mut Builder, stmts: &mut Vec<Stmt>, flip: bool, n: &mut u32) {
    let sp = Special::get();
    let old = std::mem::take(stmts);
    for s in old {
        match s {
            Stmt::If {
                cond,
                mut then,
                mut elifs,
                mut els,
                src,
            } => {
                for body in std::iter::once(&mut then)
                    .chain(elifs.iter_mut().map(|(_, b2)| b2))
                    .chain(els.iter_mut())
                {
                    block(b, body, flip, n);
                }
                let single = elifs.is_empty()
                    && els.is_none()
                    && matches!(
                        then.as_slice(),
                        [Stmt::Action {
                            disabled: false,
                            ..
                        }]
                    );
                match single.then(|| negate(b, cond, flip)).flatten() {
                    Some(neg) => {
                        let one = b.bool(true);
                        stmts.push(Stmt::Action {
                            id: sp.skip_if,
                            args: Box::new([neg, one]),
                            disabled: false,
                            comment: None,
                            src,
                        });
                        stmts.append(&mut then);
                        *n += 1;
                    }
                    None => stmts.push(Stmt::If {
                        cond,
                        then,
                        elifs,
                        els,
                        src,
                    }),
                }
            }
            Stmt::While {
                cond,
                mut body,
                src,
            } => {
                block(b, &mut body, flip, n);
                stmts.push(Stmt::While { cond, body, src });
            }
            Stmt::For {
                player,
                var,
                start,
                stop,
                step,
                mut body,
                src,
            } => {
                block(b, &mut body, flip, n);
                stmts.push(Stmt::For {
                    player,
                    var,
                    start,
                    stop,
                    step,
                    body,
                    src,
                });
            }
            a @ Stmt::Action { .. } => stmts.push(a),
        }
    }
}

/// `!c` without a `Not`, or none.
fn negate(b: &mut Builder, c: ExprId, flip: bool) -> Option<ExprId> {
    let sp = Special::get();
    let Expr::Value(v, args) = b.get(c).clone() else {
        return None;
    };
    if v == sp.not {
        return Some(args[0]);
    }
    if v == sp.compare && args.len() == 3 {
        let Expr::Literal(en, var) = *b.get(args[1]) else {
            return None;
        };
        if en != sp.operator {
            return None;
        }
        let neg = match catalog().enum_(en).variants[var as usize].ident {
            "Eq" => "Ne",
            "Ne" => "Eq",
            "Lt" if flip => "Ge",
            "Ge" if flip => "Lt",
            "Gt" if flip => "Le",
            "Le" if flip => "Gt",
            _ => return None,
        };
        return Some(b.compare(args[0], neg, args[2]));
    }
    None
}
