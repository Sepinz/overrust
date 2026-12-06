//! Numbers the game's parser cannot read as one literal.
//!
//! The game refuses a long literal: `3e38` written out in 39 digits gave
//! "Expected a value after '0000…'" (sitting 2026-12-06, row 2b). A number
//! at 1e15 or beyond, or nonzero below 1e-6, becomes a product (or
//! quotient) of literals each at most 15 digits long, in the program
//! itself, so that the element count, the text and a reading of the text
//! all agree.

use crate::ir::{Expr, Program};
use crate::special::Special;

/// Whether `n` is written as one literal.
pub fn fits_one_literal(n: f64) -> bool {
    n == 0.0 || !n.is_finite() || (1e-6..1e15).contains(&n.abs())
}

/// Rewrites every number that does not fit one literal into
/// `m * 10^14 * .. * 10^k` (or `/` for a small number), left to right.
pub fn split_long_numbers(p: &mut Program) {
    let sp = Special::get();
    for i in 0..p.exprs.len() {
        let Expr::Num(n) = p.exprs[i] else { continue };
        if fits_one_literal(n) {
            continue;
        }
        let sci = format!("{n:e}");
        let Some((m, e)) = sci.split_once('e') else {
            continue;
        };
        let (Ok(m), Ok(mut e)) = (m.parse::<f64>(), e.parse::<i32>()) else {
            continue;
        };
        let op = if e < 0 { sp.divide } else { sp.multiply };
        let mut acc = p.add(Expr::Num(m));
        while e != 0 {
            let k = e.abs().min(14);
            let step = p.add(Expr::Num(10f64.powi(k)));
            acc = p.add(Expr::Value(op, [acc, step].as_slice().into()));
            e -= k * e.signum();
        }
        // The node keeps its id: every reference to it now reads the
        // product.
        p.exprs[i] = p.exprs[acc.0 as usize].clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::write_num;
    use crate::ir::ExprId;

    fn split(n: f64) -> String {
        let mut p = Program::default();
        let id: ExprId = p.add(Expr::Num(n));
        split_long_numbers(&mut p);
        show(&p, id)
    }

    fn show(p: &Program, id: ExprId) -> String {
        let sp = Special::get();
        match &p.exprs[id.0 as usize] {
            Expr::Num(n) => {
                let mut s = String::new();
                write_num(&mut s, *n);
                s
            }
            Expr::Value(v, a) => format!(
                "({} {} {})",
                show(p, a[0]),
                if *v == sp.multiply { "*" } else { "/" },
                show(p, a[1])
            ),
            _ => unreachable!(),
        }
    }

    #[test]
    fn long_numbers_become_products_of_short_literals() {
        assert_eq!(
            split(3e38),
            "(((3 * 100000000000000) * 100000000000000) * 10000000000)"
        );
        assert_eq!(split(-1.5e20), "((-1.5 * 100000000000000) * 1000000)");
        assert_eq!(split(2.5e-9), "(2.5 / 1000000000)");
        assert_eq!(split(1e15), "((1 * 100000000000000) * 10)");
        for n in [0.0, 999.0, 0.5, 1e-6, 999999999999999.0] {
            let mut s = String::new();
            write_num(&mut s, n);
            assert_eq!(split(n), s);
        }
    }
}
