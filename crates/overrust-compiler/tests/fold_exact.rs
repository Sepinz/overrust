//! Constant folding is exact in the game's 32-bit numbers.
//!
//! `fold_semantics.rs` checks that folding keeps values, on literals the
//! 32-bit format holds exactly, and allows a few 32-bit steps of rounding.
//! This test is stricter where folding is most likely to slip: literals the
//! format cannot hold (0.1, 1e-5, 16777217), sums that cancel, products that
//! overflow. Every number a folded expression gives must be the very number
//! the simulator gives for the expression as written, which the game
//! computes at run time: the same 32-bit value, not a neighbour.
//!
//! Shipping folds are checked (`Experimental::default()`); with
//! `FOLD_EXPERIMENTAL=1`, the experimental ones too.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::opt::fold_expr_with;
use overrust_workshop::ExprId;
use overrust_workshop::build::Builder;
use overrust_workshop::sim::{Value, eval_expr};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Literals chosen to stress 32-bit rounding: inexact decimals, the edge
/// of exact integers (2^24), halves, tiny and huge magnitudes.
const NUMS: [f64; 22] = [
    0.1,
    0.2,
    0.3,
    0.7,
    1e-5,
    1e-7,
    0.000_123,
    std::f64::consts::PI,
    2.5,
    -2.5,
    16_777_216.0,
    16_777_217.0,
    8_388_607.5,
    123_456.789,
    1e15,
    1e30,
    -1e30,
    3.4e38,
    1.0,
    0.0,
    -3.0,
    7.0,
];

struct Gen<'a> {
    b: &'a mut Builder,
    r: &'a mut Rng,
}

impl Gen<'_> {
    fn val(&mut self, ident: &str, args: &[ExprId]) -> ExprId {
        let v = overrust_catalog::catalog().must_value(ident);
        self.b.value(v, args)
    }

    fn literal(&mut self) -> ExprId {
        let n = NUMS[self.r.below(NUMS.len() as u64) as usize];
        self.b.num(n)
    }

    fn num(&mut self, depth: u32) -> ExprId {
        if depth == 0 {
            return self.literal();
        }
        let d = depth - 1;
        match self.r.below(10) {
            0..=6 => {
                let ops = [
                    "add", "subtract", "multiply", "divide", "modulo", "min", "max",
                ];
                let op = ops[self.r.below(ops.len() as u64) as usize];
                let (a, b) = (self.num(d), self.num(d));
                self.val(op, &[a, b])
            }
            7 => {
                let (a, b) = (self.num(d), self.num(d));
                self.val("raise_to_power", &[a, b])
            }
            8 => {
                let a = self.num(d);
                self.val("abs", &[a])
            }
            _ => {
                let comp = ["x_component_of", "y_component_of", "z_component_of"]
                    [self.r.below(3) as usize];
                let v = self.vector(d);
                self.val(comp, &[v])
            }
        }
    }

    fn vector(&mut self, depth: u32) -> ExprId {
        let d = depth.saturating_sub(1);
        match self.r.below(4) {
            0 if depth > 0 => {
                let op = ["add", "subtract"][self.r.below(2) as usize];
                let (a, b) = (self.vector(d), self.vector(d));
                self.val(op, &[a, b])
            }
            1 if depth > 0 => {
                let op = ["multiply", "divide"][self.r.below(2) as usize];
                let (a, s) = (self.vector(d), self.num(d));
                self.val(op, &[a, s])
            }
            _ => {
                let (x, y, z) = (self.num(d), self.num(d), self.num(d));
                self.val("vector", &[x, y, z])
            }
        }
    }

    fn boolean(&mut self, depth: u32) -> ExprId {
        let ops = ["Eq", "Ne", "Lt", "Le", "Gt", "Ge"];
        let op = ops[self.r.below(6) as usize];
        let (a, b) = (self.num(depth), self.num(depth));
        self.b.compare(a, op, b)
    }
}

/// The same value, bit for bit in every number.
fn identical(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.to_bits() == y.to_bits(),
        (Value::Vector(x), Value::Vector(y)) => (0..3).all(|k| x[k].to_bits() == y[k].to_bits()),
        (Value::Bool(x), Value::Bool(y)) => x == y,
        _ => false,
    }
}

fn describe(b: &Builder, e: ExprId) -> String {
    overrust_workshop::emit::emit_expr(&b.prog, e, Default::default())
}

#[test]
fn folds_are_exact_in_32_bits() {
    let iters: u64 = std::env::var("FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(20_000);
    // `FOLD_EXPERIMENTAL=1` checks the experimental folds too.
    let flags = if std::env::var_os("FOLD_EXPERIMENTAL").is_some() {
        Experimental::all()
    } else {
        Experimental::default()
    };
    let mut r = Rng(0xE7AC_7F01_D000_0001);
    let (mut folded, mut failures) = (0u64, Vec::new());
    for i in 0..iters {
        let mut b = Builder::new();
        let depth = 1 + (i % 3) as u32;
        let e = {
            let mut g = Gen {
                b: &mut b,
                r: &mut r,
            };
            match i % 3 {
                0 => g.num(depth),
                1 => g.boolean(depth),
                _ => g.vector(depth),
            }
        };
        let before = eval_expr(&b.prog, e);
        let f = fold_expr_with(&mut b, e, flags);
        if f != e {
            folded += 1;
        }
        let after = eval_expr(&b.prog, f);
        if !identical(&before, &after) {
            failures.push(format!(
                "{}\n    folds to {}\n    value {before:?} becomes {after:?}",
                describe(&b, e),
                describe(&b, f)
            ));
            if failures.len() >= 10 {
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} folds are not exact:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // The test must exercise folding, not only expressions it refuses.
    assert!(
        folded > iters / 4,
        "only {folded} of {iters} expressions folded"
    );
}
