//! Folding leaves numbers at the game's ceiling alone (n-ledger.ow N4a,
//! N4b, 2026-12-12, game 2.26.0.0): `3e38 * 10`, `3e38` and `1e30` all act
//! as one value M, so `3e38 / 1e30` is 1 (not 3e8) and `3e38 > 1e30` is
//! False. The rows are the paste's, written as constants. The ceiling begins
//! somewhere above 1e8 (and at or below 1e30), so nothing above 1e8 is
//! folded, operand or result.

use overrust_compiler::opt::fold_expr;
use overrust_workshop::build::Builder;
use overrust_workshop::sim::{Value, eval_expr};

fn num(v: &Value) -> f64 {
    match v {
        Value::Num(n) => *n,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_quotient_of_two_numbers_beyond_the_ceiling_is_not_folded() {
    let mut b = Builder::new();
    let sp = b.sp;
    let big = b.num(3e38);
    let e30 = b.num(1e30);
    let q = b.value(sp.divide, &[big, e30]);
    let folded = fold_expr(&mut b, q);
    assert_eq!(folded, q, "3e38 / 1e30 stayed an expression");
    // The simulator, which follows the game: 1, not 3e8.
    assert_eq!(num(&eval_expr(&b.prog, folded)), 1.0);
}

#[test]
fn a_comparison_of_two_numbers_beyond_the_ceiling_is_not_folded() {
    let mut b = Builder::new();
    let big = b.num(3e38);
    let e30 = b.num(1e30);
    let gt = b.compare(big, "Gt", e30);
    let folded = fold_expr(&mut b, gt);
    assert_eq!(folded, gt);
    assert!(matches!(eval_expr(&b.prog, folded), Value::Bool(false)));
    let eq = b.compare(big, "Eq", e30);
    assert_eq!(fold_expr(&mut b, eq), eq);
    assert!(matches!(eval_expr(&b.prog, eq), Value::Bool(true)));
}

#[test]
fn a_product_that_overflows_is_not_folded_and_numbers_below_still_fold() {
    let mut b = Builder::new();
    let sp = b.sp;
    let big = b.num(3e38);
    let ten = b.num(10.0);
    let m = b.value(sp.multiply, &[big, ten]);
    assert_eq!(fold_expr(&mut b, m), m);
    // Small numbers fold as before.
    let (a, c) = (b.num(6.0), b.num(7.0));
    let p = b.value(sp.multiply, &[a, c]);
    let f = fold_expr(&mut b, p);
    assert_ne!(f, p);
    assert_eq!(num(&eval_expr(&b.prog, f)), 42.0);
}

#[test]
fn nothing_above_1e8_is_folded_but_1e8_and_below_still_is() {
    let mut b = Builder::new();
    let sp = b.sp;
    let (two_e8, ten) = (b.num(2e8), b.num(10.0));
    // 2e8 * 10: an operand above 1e8.
    let m = b.value(sp.multiply, &[two_e8, ten]);
    assert_eq!(fold_expr(&mut b, m), m);
    // 50000 * 50000 = 2.5e9: operands small, result above 1e8.
    let (a, c) = (b.num(50000.0), b.num(50000.0));
    let p = b.value(sp.multiply, &[a, c]);
    assert_eq!(fold_expr(&mut b, p), p);
    // A result of exactly 1e8 (5e7 + 5e7, 1e4 * 1e4) folds.
    let (k, one) = (b.num(5e7), b.num(5e7));
    let q = b.value(sp.add, &[k, one]);
    assert_ne!(fold_expr(&mut b, q), q);
    let (d, e) = (b.num(10000.0), b.num(10000.0));
    let r = b.value(sp.multiply, &[d, e]);
    let f = fold_expr(&mut b, r);
    assert_ne!(f, r);
    assert_eq!(num(&eval_expr(&b.prog, f)), 1e8);
    // A comparison with an operand above 1e8 stays.
    let (big, small) = (b.num(5e8), b.num(1.0));
    let gt = b.compare(big, "Gt", small);
    assert_eq!(fold_expr(&mut b, gt), gt);
}
