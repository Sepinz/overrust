//! The constant folder against the simulator.
//!
//! Lowering folds constants in every mode, so comparing optimised with
//! unoptimised programs cannot catch a folding mistake. This test checks
//! folding directly: random well-typed expressions over numbers, booleans,
//! vectors and arrays (with unknown values mixed in, so that only parts
//! fold) must evaluate to the same value before and after folding.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::opt::fold_expr_with;
use overrust_workshop::ExprId;
use overrust_workshop::build::Builder;
use overrust_workshop::sim::eval_expr;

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

struct Gen<'a> {
    b: &'a mut Builder,
    r: &'a mut Rng,
}

impl Gen<'_> {
    fn val(&mut self, ident: &str, args: &[ExprId]) -> ExprId {
        let v = overrust_catalog::catalog().must_value(ident);
        self.b.value(v, args)
    }

    /// A number the folder cannot know: a player's health.
    fn unknown(&mut self) -> ExprId {
        let all = self.val("all_players", &[]);
        let k = self.b.num(self.r.below(4) as f64);
        let p = self.val("value_in_array", &[all, k]);
        self.val("health", &[p])
    }

    fn literal(&mut self) -> ExprId {
        const NUMS: [f64; 12] = [
            0.0, 1.0, -1.0, 2.0, 3.0, 0.5, -7.0, 10.0, 0.25, 100.0, -0.5, 4.0,
        ];
        let n = NUMS[self.r.below(NUMS.len() as u64) as usize];
        self.b.num(n)
    }

    fn num(&mut self, depth: u32) -> ExprId {
        if depth == 0 {
            return match self.r.below(4) {
                0 => self.unknown(),
                _ => self.literal(),
            };
        }
        let d = depth - 1;
        match self.r.below(14) {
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
            9 => {
                let (c, a, b) = (self.boolean(d), self.num(d), self.num(d));
                self.val("if_then_else", &[c, a, b])
            }
            10 => {
                let comp = ["x_component_of", "y_component_of", "z_component_of"]
                    [self.r.below(3) as usize];
                let v = self.vector(d);
                self.val(comp, &[v])
            }
            11 => {
                let a = self.array(d);
                let i = self.num(d);
                self.val("value_in_array", &[a, i])
            }
            12 => {
                let a = self.array(d);
                let f = ["count_of", "first_of", "last_of"][self.r.below(3) as usize];
                self.val(f, &[a])
            }
            _ => self.literal(),
        }
    }

    fn boolean(&mut self, depth: u32) -> ExprId {
        if depth == 0 {
            return self.b.bool(self.r.below(2) == 0);
        }
        let d = depth - 1;
        match self.r.below(5) {
            0 | 1 => {
                let ops = ["Eq", "Ne", "Lt", "Le", "Gt", "Ge"];
                let op = ops[self.r.below(6) as usize];
                let (a, b) = (self.num(d), self.num(d));
                self.b.compare(a, op, b)
            }
            2 => {
                let (a, b) = (self.boolean(d), self.boolean(d));
                let op = if self.r.below(2) == 0 { "and" } else { "or" };
                self.val(op, &[a, b])
            }
            3 => {
                let a = self.boolean(d);
                self.val("not", &[a])
            }
            _ => {
                let ops = ["Eq", "Ne"];
                let op = ops[self.r.below(2) as usize];
                let (a, b) = (self.vector(d), self.vector(d));
                self.b.compare(a, op, b)
            }
        }
    }

    fn vector(&mut self, depth: u32) -> ExprId {
        if depth == 0 {
            let (x, y, z) = (self.literal(), self.literal(), self.literal());
            return self.val("vector", &[x, y, z]);
        }
        let d = depth - 1;
        match self.r.below(5) {
            0 => {
                let (x, y, z) = (self.num(d), self.num(d), self.num(d));
                self.val("vector", &[x, y, z])
            }
            1 | 2 => {
                let op = ["add", "subtract"][self.r.below(2) as usize];
                let (a, b) = (self.vector(d), self.vector(d));
                self.val(op, &[a, b])
            }
            3 => {
                let op = ["multiply", "divide"][self.r.below(2) as usize];
                let (a, s) = (self.vector(d), self.num(d));
                self.val(op, &[a, s])
            }
            _ => {
                let c = ["up", "down", "left", "right", "forward", "backward"]
                    [self.r.below(6) as usize];
                self.val(c, &[])
            }
        }
    }

    fn array(&mut self, depth: u32) -> ExprId {
        let n = self.r.below(4);
        let items: Vec<ExprId> = (0..n).map(|_| self.num(depth.saturating_sub(1))).collect();
        if items.is_empty() && self.r.below(2) == 0 {
            return self.val("empty_array", &[]);
        }
        self.val("array", &items)
    }
}

fn describe(b: &Builder, e: ExprId) -> String {
    overrust_workshop::emit::emit_expr(&b.prog, e, Default::default())
}

#[test]
fn folding_preserves_values() {
    let iters: u64 = std::env::var("FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(20_000);
    let mut r = Rng(0xF01D_5EED_1234_5678);
    let mut failures = Vec::new();
    for i in 0..iters {
        let mut b = Builder::new();
        let depth = 1 + (i % 4) as u32;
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
        let f = fold_expr_with(&mut b, e, Experimental::all());
        let after = eval_expr(&b.prog, f);
        if !before.same(&after) {
            failures.push(format!(
                "{}\n    folds to {}\n    value {before} becomes {after}",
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
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
