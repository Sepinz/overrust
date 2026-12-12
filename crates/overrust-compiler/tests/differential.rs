//! Whole programs, judged against a model of Rust's semantics.
//!
//! Each program has two rules that run at the same time, each with its own
//! state, inlined functions and a subroutine; the second is sometimes a
//! player rule, whose state and locals are player variables and which runs
//! once for each player. Bodies are random statements: `let`, assignment
//! and compound assignment, arrays and 2D arrays that are copied, pushed
//! and written (arrays are values: a copy never sees a later change),
//! assignments whose index and value both call functions, `if`, `match`
//! statements and expressions, `while`, `loop`, `for` over ranges and
//! over arrays the body changes, `break` and `continue` under nested
//! branches, waits, subroutine calls, `*`, `min`, `max`, `abs`, closures
//! (`filter`, `map`, `any`, `all`), and calls of functions that change
//! globals and arrays, return early, or are a single expression. The
//! interpreter below runs the same program the way Rust would. Every
//! variable, array element and top-level local is then checked in the
//! simulator, in every optimisation mode and with every local in a
//! variable of its own.
//!
//! This is aimed at classes of bugs, not single cases: evaluation order,
//! aliasing between copies, side effects that run too often or too early,
//! and locals that share a Workshop variable while both are live (the two
//! rules wait, so their locals interleave). `DIFFERENTIAL_PROGRAMS` sets
//! the number of programs (default 16); `DIFFERENTIAL_SEED` runs one seed
//! and prints its program; with `DIFFERENTIAL_MINIMIZE=1` a failing seed is
//! also reduced to a small program that fails the same way (a failing run
//! of many seeds reduces the first one). Programs that would panic in Rust (an index
//! out of bounds) or leave the integers an `f32` holds exactly (Workshop
//! numbers are `f32`) are replaced by new ones.

use std::collections::HashMap;
use std::fmt::Write as _;

use overrust_compiler::experimental::{Experimental, FLAGS};
use overrust_compiler::passes::{PASSES, Passes};

mod common;
use common::modes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

/// Small deterministic generator (xorshift), so failures reproduce.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, xs: &'a [String]) -> &'a String {
        &xs[self.below(xs.len())]
    }
    fn small(&mut self) -> i64 {
        self.below(9) as i64 - 3
    }
}

#[derive(Clone, Copy)]
enum Op {
    Add,
    Sub,
}

#[derive(Clone)]
enum E {
    Const(i64),
    Var(String),
    Len(String),
    /// `if a.len() > k { a[k] } else { 0 }`
    At(String, usize),
    Bin(Op, Box<E>, Box<E>),
    /// `e * k`
    Scale(Box<E>, i64),
    If(Box<B>, Box<E>, Box<E>),
    Call(usize, Vec<E>),
    /// `match e { 0 => a, 1 => b, _ => c }`
    Match(Box<E>, Box<E>, Box<E>, Box<E>),
    /// `m[i][j]`, guarded: 0 when out of range.
    Cell(String, usize, usize),
    Mul(Box<E>, Box<E>),
    /// `min(a, b)` when the flag is set, else `max(a, b)`.
    MinMax(bool, Box<E>, Box<E>),
    Abs(Box<E>),
    /// `a.filter(|x| x > v).len()`, `v` a variable or constant.
    Count(String, Box<E>),
}

#[derive(Clone)]
enum B {
    Lit(bool),
    Lt(E, E),
    Eq(E, E),
    Not(Box<B>),
    And(Box<B>, Box<B>),
    Or(Box<B>, Box<B>),
    /// `a.all(|x| x > v)` when the flag is set, else `a.any(|x| x > v)`.
    Each(bool, String, Box<E>),
}

#[derive(Clone)]
enum A {
    Var(String),
    Lit(Vec<E>),
    /// `a.map(|x| x + v)`
    Map(String, Box<E>),
    /// `a.filter(|x| x > v)`
    Filter(String, Box<E>),
}

#[derive(Clone)]
enum S {
    Let(String, E),
    LetArr(String, A),
    Set(String, E),
    AddTo(String, E),
    SubFrom(String, E),
    Times(String, i64),
    SetArr(String, A),
    Push(String, E),
    /// `if a.len() > k { a[k] = e; }`
    SetAt(String, usize, E),
    /// `if a.len() > 0 { a[min(max(i, 0), a.len() - 1)] op= e; }`, with
    /// `+=` when the flag is set: the value runs first, then the index.
    SetIdx(String, bool, E, E),
    /// `for x in a { body }`: over `a` as it was when the loop started.
    ForIn(String, String, Vec<S>),
    Expr(E),
    If(B, Vec<S>, Vec<S>),
    Match(E, Vec<S>, Vec<S>, Vec<S>),
    /// `let c = 0; while c < n { body; c += 1; }`
    While(String, i64, Vec<S>),
    For(String, i64, Vec<S>),
    Return(E),
    Wait,
    /// `if b { break; }`
    Break(B),
    /// `if b { c += 1; continue; }`, counting the loop's counter `c` up
    /// first when it has one.
    Continue(B, Option<String>),
    /// `let c = 0; loop { if c >= n { break; } body; c += 1; }`
    Loop(String, i64, Vec<S>),
    /// A call of the rule's subroutine `k`.
    CallSub(usize),
    /// `m = [a, b, ..]`
    SetRows(String, Vec<A>),
    /// `if m.len() > i { if m[i].len() > j { m[i][j] = e; } }`
    SetCell(String, usize, usize, E),
    /// `if m.len() > i { m[i].push(e); }`
    PushRow(String, usize, E),
}

#[derive(Clone)]
struct Func {
    params: Vec<String>,
    body: Vec<S>,
    result: E,
}

/// What the code being generated may name.
#[derive(Clone)]
struct Ctx {
    /// Numbers it may assign.
    nums: Vec<String>,
    /// Numbers it may only read (parameters, loop counters).
    ro: Vec<String>,
    /// Arrays it may change.
    arrs: Vec<String>,
    /// Arrays it may only read.
    ro_arrs: Vec<String>,
    /// Functions it may call: `fns[..calls]`.
    calls: usize,
    in_fn: bool,
    in_loop: bool,
    /// Inside a loop `break` and `continue` may leave: `Some(counter)`,
    /// where `counter` is the `while`/`loop` counter `continue` must
    /// count up first.
    brk: Option<Option<String>>,
    /// Subroutines it may call: `subs[..subs]`.
    subs: usize,
    in_sub: bool,
    /// 2D arrays it may change, and only read.
    grids: Vec<String>,
    ro_grids: Vec<String>,
}

struct Gen<'a> {
    r: &'a mut Rng,
    prefix: String,
    next_name: usize,
    arity: Vec<usize>,
}

impl Gen<'_> {
    fn name(&mut self, kind: &str) -> String {
        self.next_name += 1;
        format!("{}{kind}{}", self.prefix, self.next_name)
    }

    fn readable(c: &Ctx) -> Vec<String> {
        c.nums.iter().chain(&c.ro).cloned().collect()
    }

    fn arrays(c: &Ctx) -> Vec<String> {
        c.arrs.iter().chain(&c.ro_arrs).cloned().collect()
    }

    fn expr(&mut self, c: &Ctx, d: u32) -> E {
        let leaf = d == 0 || self.r.below(3) == 0;
        if leaf {
            let vars = Self::readable(c);
            let arrs = Self::arrays(c);
            let grids: Vec<String> = c.grids.iter().chain(&c.ro_grids).cloned().collect();
            return match self.r.below(7) {
                0 | 1 if !vars.is_empty() => E::Var(self.r.pick(&vars).clone()),
                2 if !arrs.is_empty() => E::Len(self.r.pick(&arrs).clone()),
                3 if !arrs.is_empty() => E::At(self.r.pick(&arrs).clone(), self.r.below(3)),
                4 if !grids.is_empty() => E::Cell(
                    self.r.pick(&grids).clone(),
                    self.r.below(2),
                    self.r.below(2),
                ),
                _ => E::Const(self.r.small()),
            };
        }
        let arrs = Self::arrays(c);
        match self.r.below(12) {
            8 => E::Mul(Box::new(self.expr(c, d - 1)), Box::new(self.expr(c, d - 1))),
            9 => E::MinMax(
                self.r.below(2) == 0,
                Box::new(self.expr(c, d - 1)),
                Box::new(self.expr(c, d - 1)),
            ),
            10 => E::Abs(Box::new(self.expr(c, d - 1))),
            11 if !arrs.is_empty() => {
                E::Count(self.r.pick(&arrs).clone(), Box::new(self.captured(c)))
            }
            7 => E::Match(
                Box::new(self.expr(c, d - 1)),
                Box::new(self.expr(c, d - 1)),
                Box::new(self.expr(c, d - 1)),
                Box::new(self.expr(c, d - 1)),
            ),
            0 | 1 => E::Bin(
                Op::Add,
                Box::new(self.expr(c, d - 1)),
                Box::new(self.expr(c, d - 1)),
            ),
            2 => E::Bin(
                Op::Sub,
                Box::new(self.expr(c, d - 1)),
                Box::new(self.expr(c, d - 1)),
            ),
            3 => E::Scale(Box::new(self.expr(c, d - 1)), [2, -1, 3][self.r.below(3)]),
            4 => E::If(
                Box::new(self.cond(c, d - 1)),
                Box::new(self.expr(c, d - 1)),
                Box::new(self.expr(c, d - 1)),
            ),
            _ if c.calls > 0 => {
                let f = self.r.below(c.calls);
                let args = (0..self.arity[f]).map(|_| self.expr(c, d - 1)).collect();
                E::Call(f, args)
            }
            _ => self.expr(c, 0),
        }
    }

    /// A value a closure may read: a variable or a constant.
    fn captured(&mut self, c: &Ctx) -> E {
        let vars = Self::readable(c);
        if !vars.is_empty() && self.r.below(2) == 0 {
            E::Var(self.r.pick(&vars).clone())
        } else {
            E::Const(self.r.small())
        }
    }

    fn cond(&mut self, c: &Ctx, d: u32) -> B {
        if d == 0 {
            return B::Lit(self.r.below(2) == 0);
        }
        let arrs = Self::arrays(c);
        if !arrs.is_empty() && self.r.below(7) == 0 {
            let a = self.r.pick(&arrs).clone();
            return B::Each(self.r.below(2) == 0, a, Box::new(self.captured(c)));
        }
        match self.r.below(6) {
            0 | 1 => B::Lt(self.expr(c, d - 1), self.expr(c, d - 1)),
            2 => B::Eq(self.expr(c, d - 1), self.expr(c, d - 1)),
            3 => B::Not(Box::new(self.cond(c, d - 1))),
            4 => B::And(Box::new(self.cond(c, d - 1)), Box::new(self.cond(c, d - 1))),
            _ => B::Or(Box::new(self.cond(c, d - 1)), Box::new(self.cond(c, d - 1))),
        }
    }

    fn array(&mut self, c: &Ctx) -> A {
        let arrs = Self::arrays(c);
        if !arrs.is_empty() && self.r.below(2) == 0 {
            let a = self.r.pick(&arrs).clone();
            match self.r.below(4) {
                0 => A::Map(a, Box::new(self.captured(c))),
                1 => A::Filter(a, Box::new(self.captured(c))),
                _ => A::Var(a),
            }
        } else {
            A::Lit((0..1 + self.r.below(3)).map(|_| self.expr(c, 1)).collect())
        }
    }

    /// A block of up to `n` statements; locals it declares stay in it.
    fn block(&mut self, c: &Ctx, n: usize, d: u32) -> Vec<S> {
        let mut c = c.clone();
        (0..1 + self.r.below(n))
            .map(|_| self.stmt(&mut c, d))
            .collect()
    }

    fn stmt(&mut self, c: &mut Ctx, d: u32) -> S {
        let k = self.r.below(26);
        let nest = d > 0;
        match k {
            0 => {
                let e = self.expr(c, 2);
                let n = self.name("l");
                c.nums.push(n.clone());
                S::Let(n, e)
            }
            1 if !c.in_fn => {
                let a = self.array(c);
                let n = self.name("b");
                c.arrs.push(n.clone());
                S::LetArr(n, a)
            }
            2 | 3 if !c.nums.is_empty() => {
                let v = self.r.pick(&c.nums).clone();
                let e = self.expr(c, 2);
                match self.r.below(3) {
                    0 => S::Set(v, e),
                    1 => S::AddTo(v, e),
                    _ => S::SubFrom(v, e),
                }
            }
            4 if !c.nums.is_empty() && !c.in_loop => {
                S::Times(self.r.pick(&c.nums).clone(), [2, -1][self.r.below(2)])
            }
            5 if !c.arrs.is_empty() => {
                let v = self.r.pick(&c.arrs).clone();
                S::SetArr(v, self.array(c))
            }
            6 if !c.arrs.is_empty() => {
                let v = self.r.pick(&c.arrs).clone();
                S::Push(v, self.expr(c, 2))
            }
            7 if !c.arrs.is_empty() => {
                let v = self.r.pick(&c.arrs).clone();
                S::SetAt(v, self.r.below(3), self.expr(c, 2))
            }
            8 if c.calls > 0 => {
                let f = self.r.below(c.calls);
                let args = (0..self.arity[f]).map(|_| self.expr(c, 1)).collect();
                S::Expr(E::Call(f, args))
            }
            9 | 10 if nest => {
                let b = self.cond(c, 2);
                let t = self.block(c, 3, d - 1);
                let e = if self.r.below(2) == 0 {
                    Vec::new()
                } else {
                    self.block(c, 3, d - 1)
                };
                S::If(b, t, e)
            }
            11 if nest => {
                let e = self.expr(c, 2);
                S::Match(
                    e,
                    self.block(c, 2, d - 1),
                    self.block(c, 2, d - 1),
                    self.block(c, 2, d - 1),
                )
            }
            12 if nest && !c.in_fn => {
                let n = self.name("c");
                let mut inner = c.clone();
                inner.ro.push(n.clone());
                inner.in_loop = true;
                inner.brk = Some(Some(n.clone()));
                let body = self.block(&inner, 3, d - 1);
                S::While(n, 1 + self.r.below(3) as i64, body)
            }
            13 if nest && !c.in_fn => {
                let n = self.name("i");
                let mut inner = c.clone();
                inner.ro.push(n.clone());
                inner.in_loop = true;
                inner.brk = Some(None);
                let body = self.block(&inner, 3, d - 1);
                S::For(n, 1 + self.r.below(3) as i64, body)
            }
            14 if c.in_fn && !c.in_loop && !c.in_sub => S::Return(self.expr(c, 2)),
            15 if !c.in_fn => S::Wait,
            16 | 17 if !c.arrs.is_empty() => {
                let v = self.r.pick(&c.arrs).clone();
                let add = self.r.below(2) == 0;
                let val = self.expr(c, 2);
                S::SetIdx(v, add, self.expr(c, 2), val)
            }
            18 if nest && !c.in_fn => {
                let arrs = Self::arrays(c);
                if arrs.is_empty() {
                    return S::Wait;
                }
                let a = self.r.pick(&arrs).clone();
                let n = self.name("x");
                let mut inner = c.clone();
                inner.ro.push(n.clone());
                inner.in_loop = true;
                inner.brk = Some(None);
                let body = self.block(&inner, 3, d - 1);
                S::ForIn(n, a, body)
            }
            19 if c.brk.is_some() => S::Break(self.cond(c, 2)),
            20 if c.brk.is_some() => {
                let counter = c.brk.clone().flatten();
                S::Continue(self.cond(c, 2), counter)
            }
            21 if nest && !c.in_fn => {
                let n = self.name("c");
                let mut inner = c.clone();
                inner.ro.push(n.clone());
                inner.in_loop = true;
                inner.brk = Some(Some(n.clone()));
                let body = self.block(&inner, 3, d - 1);
                S::Loop(n, 1 + self.r.below(3) as i64, body)
            }
            22 if c.subs > 0 => S::CallSub(self.r.below(c.subs)),
            23 if !c.grids.is_empty() => {
                let m = self.r.pick(&c.grids).clone();
                let rows = (0..1 + self.r.below(2)).map(|_| self.array(c)).collect();
                S::SetRows(m, rows)
            }
            24 if !c.grids.is_empty() => {
                let m = self.r.pick(&c.grids).clone();
                S::SetCell(m, self.r.below(2), self.r.below(2), self.expr(c, 2))
            }
            25 if !c.grids.is_empty() => {
                let m = self.r.pick(&c.grids).clone();
                S::PushRow(m, self.r.below(2), self.expr(c, 2))
            }
            _ => {
                let e = self.expr(c, 2);
                let n = self.name("l");
                c.nums.push(n.clone());
                S::Let(n, e)
            }
        }
    }
}

// ---------------------------------------------------------------- source

fn esrc(e: &E, p: &str, out: &mut String) {
    match e {
        E::Const(n) if *n < 0 => write!(out, "({n})").unwrap(),
        E::Const(n) => write!(out, "{n}").unwrap(),
        E::Var(v) => out.push_str(v),
        E::Len(a) => write!(out, "{a}.len()").unwrap(),
        E::At(a, k) => write!(out, "(if {a}.len() > {k} {{ {a}[{k}] }} else {{ 0 }})").unwrap(),
        E::Bin(op, a, b) => {
            out.push('(');
            esrc(a, p, out);
            out.push_str(match op {
                Op::Add => " + ",
                Op::Sub => " - ",
            });
            esrc(b, p, out);
            out.push(')');
        }
        E::Scale(a, k) => {
            out.push('(');
            esrc(a, p, out);
            write!(
                out,
                " * {})",
                if *k < 0 {
                    format!("({k})")
                } else {
                    k.to_string()
                }
            )
            .unwrap();
        }
        E::If(c, a, b) => {
            out.push_str("(if ");
            bsrc(c, p, out);
            out.push_str(" { ");
            esrc(a, p, out);
            out.push_str(" } else { ");
            esrc(b, p, out);
            out.push_str(" })");
        }
        E::Match(s, a, b, rest) => {
            out.push_str("(match ");
            esrc(s, p, out);
            out.push_str(" { 0 => ");
            esrc(a, p, out);
            out.push_str(", 1 => ");
            esrc(b, p, out);
            out.push_str(", _ => ");
            esrc(rest, p, out);
            out.push_str(" })");
        }
        E::Cell(m, i, j) => write!(
            out,
            "(if {m}.len() > {i} {{ if {m}[{i}].len() > {j} {{ {m}[{i}][{j}] }} else {{ 0 }} }} else {{ 0 }})"
        )
        .unwrap(),
        E::Mul(a, b) => {
            out.push('(');
            esrc(a, p, out);
            out.push_str(" * ");
            esrc(b, p, out);
            out.push(')');
        }
        E::MinMax(min, a, b) => {
            out.push_str(if *min { "min(" } else { "max(" });
            esrc(a, p, out);
            out.push_str(", ");
            esrc(b, p, out);
            out.push(')');
        }
        E::Abs(a) => {
            out.push_str("abs(");
            esrc(a, p, out);
            out.push(')');
        }
        E::Count(a, v) => {
            write!(out, "{a}.filter(|x| x > ").unwrap();
            esrc(v, p, out);
            out.push_str(").len()");
        }
        E::Call(f, args) => {
            write!(out, "{p}f{f}(").unwrap();
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                esrc(a, p, out);
            }
            out.push(')');
        }
    }
}

fn bsrc(b: &B, p: &str, out: &mut String) {
    let bin = |out: &mut String, x: &E, op: &str, y: &E| {
        out.push('(');
        esrc(x, p, out);
        out.push_str(op);
        esrc(y, p, out);
        out.push(')');
    };
    match b {
        B::Lit(v) => write!(out, "{v}").unwrap(),
        B::Lt(x, y) => bin(out, x, " < ", y),
        B::Eq(x, y) => bin(out, x, " == ", y),
        B::Not(x) => {
            out.push_str("!(");
            bsrc(x, p, out);
            out.push(')');
        }
        B::And(x, y) | B::Or(x, y) => {
            out.push('(');
            bsrc(x, p, out);
            out.push_str(if matches!(b, B::And(..)) {
                " && "
            } else {
                " || "
            });
            bsrc(y, p, out);
            out.push(')');
        }
        B::Each(all, a, v) => {
            write!(out, "{a}.{}(|x| x > ", if *all { "all" } else { "any" }).unwrap();
            esrc(v, p, out);
            out.push(')');
        }
    }
}

fn asrc(a: &A, p: &str, out: &mut String) {
    match a {
        A::Var(v) => out.push_str(v),
        A::Lit(xs) => {
            out.push('[');
            for (i, x) in xs.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                esrc(x, p, out);
            }
            out.push(']');
        }
        A::Map(a, v) => {
            write!(out, "{a}.map(|x| x + ").unwrap();
            esrc(v, p, out);
            out.push(')');
        }
        A::Filter(a, v) => {
            write!(out, "{a}.filter(|x| x > ").unwrap();
            esrc(v, p, out);
            out.push(')');
        }
    }
}

fn ssrc(s: &S, p: &str, ind: usize, out: &mut String) {
    let pad = "    ".repeat(ind);
    let e = |e: &E| {
        let mut t = String::new();
        esrc(e, p, &mut t);
        t
    };
    let a = |a: &A| {
        let mut t = String::new();
        asrc(a, p, &mut t);
        t
    };
    let block = |b: &[S], out: &mut String| {
        for s in b {
            ssrc(s, p, ind + 1, out);
        }
    };
    match s {
        S::Let(n, x) => writeln!(out, "{pad}let {n} = {};", e(x)).unwrap(),
        S::LetArr(n, x) => writeln!(out, "{pad}let {n}: Array<Number> = {};", a(x)).unwrap(),
        S::Set(n, x) => writeln!(out, "{pad}{n} = {};", e(x)).unwrap(),
        S::AddTo(n, x) => writeln!(out, "{pad}{n} += {};", e(x)).unwrap(),
        S::SubFrom(n, x) => writeln!(out, "{pad}{n} -= {};", e(x)).unwrap(),
        S::Times(n, k) => writeln!(out, "{pad}{n} *= {k};").unwrap(),
        S::SetArr(n, x) => writeln!(out, "{pad}{n} = {};", a(x)).unwrap(),
        S::Push(n, x) => writeln!(out, "{pad}{n}.push({});", e(x)).unwrap(),
        S::SetAt(n, k, x) => {
            writeln!(out, "{pad}if {n}.len() > {k} {{ {n}[{k}] = {}; }}", e(x)).unwrap()
        }
        S::SetIdx(n, add, ix, x) => writeln!(
            out,
            "{pad}if {n}.len() > 0 {{ {n}[min(max({}, 0), {n}.len() - 1)] {}= {}; }}",
            e(ix),
            if *add { "+" } else { "" },
            e(x)
        )
        .unwrap(),
        S::ForIn(x, arr, b) => {
            writeln!(out, "{pad}for {x} in {arr} {{").unwrap();
            block(b, out);
            writeln!(out, "{pad}}}").unwrap();
        }
        S::Expr(x) => writeln!(out, "{pad}{};", e(x)).unwrap(),
        S::If(c, t, f) => {
            let mut cs = String::new();
            bsrc(c, p, &mut cs);
            writeln!(out, "{pad}if {cs} {{").unwrap();
            block(t, out);
            if f.is_empty() {
                writeln!(out, "{pad}}}").unwrap();
            } else {
                writeln!(out, "{pad}}} else {{").unwrap();
                block(f, out);
                writeln!(out, "{pad}}}").unwrap();
            }
        }
        S::Match(x, a0, a1, rest) => {
            writeln!(out, "{pad}match {} {{", e(x)).unwrap();
            for (label, b) in [("0", a0), ("1", a1), ("_", rest)] {
                writeln!(out, "{pad}    {label} => {{").unwrap();
                for s in b.iter() {
                    ssrc(s, p, ind + 2, out);
                }
                writeln!(out, "{pad}    }}").unwrap();
            }
            writeln!(out, "{pad}}}").unwrap();
        }
        S::While(c, n, b) => {
            writeln!(out, "{pad}let {c} = 0;").unwrap();
            writeln!(out, "{pad}while {c} < {n} {{").unwrap();
            block(b, out);
            writeln!(out, "{pad}    {c} += 1;").unwrap();
            writeln!(out, "{pad}}}").unwrap();
        }
        S::For(i, n, b) => {
            writeln!(out, "{pad}for {i} in 0..{n} {{").unwrap();
            block(b, out);
            writeln!(out, "{pad}}}").unwrap();
        }
        S::Return(x) => writeln!(out, "{pad}return {};", e(x)).unwrap(),
        S::Wait => writeln!(out, "{pad}wait(0.016);").unwrap(),
        S::Break(c) => {
            let mut cs = String::new();
            bsrc(c, p, &mut cs);
            writeln!(out, "{pad}if {cs} {{ break; }}").unwrap();
        }
        S::Continue(c, counter) => {
            let mut cs = String::new();
            bsrc(c, p, &mut cs);
            match counter {
                Some(n) => writeln!(out, "{pad}if {cs} {{ {n} += 1; continue; }}").unwrap(),
                None => writeln!(out, "{pad}if {cs} {{ continue; }}").unwrap(),
            }
        }
        S::Loop(c, n, b) => {
            writeln!(out, "{pad}let {c} = 0;").unwrap();
            writeln!(out, "{pad}loop {{").unwrap();
            writeln!(out, "{pad}    if {c} >= {n} {{ break; }}").unwrap();
            block(b, out);
            writeln!(out, "{pad}    {c} += 1;").unwrap();
            writeln!(out, "{pad}}}").unwrap();
        }
        S::CallSub(k) => writeln!(out, "{pad}{p}s{k}();").unwrap(),
        S::SetRows(m, rows) => {
            let rs: Vec<String> = rows.iter().map(a).collect();
            writeln!(out, "{pad}{m} = [{}];", rs.join(", ")).unwrap();
        }
        S::SetCell(m, i, j, x) => writeln!(
            out,
            "{pad}if {m}.len() > {i} {{ if {m}[{i}].len() > {j} {{ {m}[{i}][{j}] = {}; }} }}",
            e(x)
        )
        .unwrap(),
        S::PushRow(m, i, x) => writeln!(
            out,
            "{pad}if {m}.len() > {i} {{ {m}[{i}].push({}); }}",
            e(x)
        )
        .unwrap(),
    }
}

// ----------------------------------------------------------------- model

/// The longest array a program may build.
const MAX_LEN: usize = 24;

/// The largest number a program may compute.
const MAX_NUM: i64 = 1 << 20;

#[derive(Default)]
struct Env {
    nums: HashMap<String, i64>,
    arrs: HashMap<String, Vec<i64>>,
    grids: HashMap<String, Vec<Vec<i64>>>,
}

enum Flow {
    Next,
    Ret(i64),
    Break,
    Continue,
}

struct Model<'a> {
    fns: &'a [Func],
    subs: &'a [Vec<S>],
    env: Env,
    /// Set when the program would index out of bounds (a Rust panic):
    /// such a program is not used.
    invalid: bool,
}

impl Model<'_> {
    // Once a program is invalid its blocks stop early, so a function's
    // result can name a local that never ran; the program is discarded.
    fn num(&self, v: &str) -> i64 {
        match self.env.nums.get(v) {
            Some(x) => *x,
            None if self.invalid => 0,
            None => panic!("unbound {v}"),
        }
    }
    fn arr(&self, v: &str) -> &Vec<i64> {
        static EMPTY: Vec<i64> = Vec::new();
        match self.env.arrs.get(v) {
            Some(x) => x,
            None if self.invalid => &EMPTY,
            None => panic!("unbound {v}"),
        }
    }

    /// The value of `e`. Workshop numbers are `f32`: a program whose
    /// values leave the integers `f32` holds exactly is not used.
    fn eval(&mut self, e: &E) -> i64 {
        let v = self.eval_exact(e);
        if v.abs() > MAX_NUM {
            self.invalid = true;
        }
        v
    }

    fn eval_exact(&mut self, e: &E) -> i64 {
        match e {
            E::Const(n) => *n,
            E::Var(v) => self.num(v),
            E::Len(a) => self.arr(a).len() as i64,
            E::At(a, k) => self.arr(a).get(*k).copied().unwrap_or(0),
            E::Bin(op, a, b) => {
                let x = self.eval(a);
                let y = self.eval(b);
                match op {
                    Op::Add => x + y,
                    Op::Sub => x - y,
                }
            }
            E::Scale(a, k) => self.eval(a) * k,
            E::Mul(a, b) => {
                let x = self.eval(a);
                x.saturating_mul(self.eval(b))
            }
            E::MinMax(min, a, b) => {
                let x = self.eval(a);
                let y = self.eval(b);
                if *min { x.min(y) } else { x.max(y) }
            }
            E::Abs(a) => self.eval(a).abs(),
            E::Count(a, v) => {
                let v = self.eval(v);
                self.arr(a).iter().filter(|&&x| x > v).count() as i64
            }
            E::If(c, a, b) => {
                if self.test(c) {
                    self.eval(a)
                } else {
                    self.eval(b)
                }
            }
            E::Match(s, a, b, rest) => match self.eval(s) {
                0 => self.eval(a),
                1 => self.eval(b),
                _ => self.eval(rest),
            },
            E::Cell(m, i, j) => self.env.grids[m]
                .get(*i)
                .and_then(|r| r.get(*j))
                .copied()
                .unwrap_or(0),
            E::Call(f, args) => {
                let vals: Vec<i64> = args.iter().map(|a| self.eval(a)).collect();
                let func = &self.fns[*f];
                for (p, v) in func.params.iter().zip(vals) {
                    self.env.nums.insert(p.clone(), v);
                }
                match self.block(&func.body) {
                    Flow::Ret(v) => v,
                    _ => self.eval(&func.result),
                }
            }
        }
    }

    fn test(&mut self, b: &B) -> bool {
        match b {
            B::Lit(v) => *v,
            B::Lt(x, y) => {
                let a = self.eval(x);
                a < self.eval(y)
            }
            B::Eq(x, y) => {
                let a = self.eval(x);
                a == self.eval(y)
            }
            B::Not(x) => !self.test(x),
            B::And(x, y) => self.test(x) && self.test(y),
            B::Or(x, y) => self.test(x) || self.test(y),
            B::Each(all, a, v) => {
                let v = self.eval(v);
                let xs = self.arr(a);
                if *all {
                    xs.iter().all(|&x| x > v)
                } else {
                    xs.iter().any(|&x| x > v)
                }
            }
        }
    }

    fn array(&mut self, a: &A) -> Vec<i64> {
        match a {
            A::Var(v) => self.arr(v).clone(),
            A::Lit(xs) => xs.iter().map(|x| self.eval(x)).collect(),
            A::Map(a, v) => {
                let v = self.eval(v);
                self.arr(a).iter().map(|x| x + v).collect()
            }
            A::Filter(a, v) => {
                let v = self.eval(v);
                self.arr(a).iter().copied().filter(|&x| x > v).collect()
            }
        }
    }

    fn block(&mut self, b: &[S]) -> Flow {
        for s in b {
            if self.invalid {
                break;
            }
            match self.stmt(s) {
                Flow::Next => {}
                f => return f,
            }
            if self.env.nums.values().any(|v| v.abs() > MAX_NUM) {
                self.invalid = true;
            }
        }
        Flow::Next
    }

    fn stmt(&mut self, s: &S) -> Flow {
        match s {
            S::Let(n, e) | S::Set(n, e) => {
                let v = self.eval(e);
                self.env.nums.insert(n.clone(), v);
            }
            // Rust evaluates the right side of a compound assignment of
            // primitives first, then reads the variable.
            S::AddTo(n, e) => {
                let v = self.eval(e);
                let x = self.num(n);
                self.env.nums.insert(n.clone(), x + v);
            }
            S::SubFrom(n, e) => {
                let v = self.eval(e);
                let x = self.num(n);
                self.env.nums.insert(n.clone(), x - v);
            }
            S::Times(n, k) => {
                let x = self.num(n);
                self.env.nums.insert(n.clone(), x * k);
            }
            S::LetArr(n, a) | S::SetArr(n, a) => {
                let v = self.array(a);
                self.env.arrs.insert(n.clone(), v);
            }
            S::Push(n, e) => {
                let v = self.eval(e);
                let a = self.env.arrs.get_mut(n).unwrap();
                a.push(v);
                // Loops that push can double an array many times over:
                // keep programs small.
                if a.len() > MAX_LEN {
                    self.invalid = true;
                }
            }
            S::SetAt(n, k, e) => {
                if self.arr(n).len() > *k {
                    let v = self.eval(e);
                    match self.env.arrs.get_mut(n).unwrap().get_mut(*k) {
                        Some(x) => *x = v,
                        // The value shrank the array: Rust would panic.
                        None => self.invalid = true,
                    }
                }
            }
            S::SetIdx(n, add, ix, e) => {
                if !self.arr(n).is_empty() {
                    let v = self.eval(e);
                    let i = self.eval(ix);
                    let len = self.arr(n).len() as i64;
                    if len == 0 {
                        self.invalid = true;
                        return Flow::Next;
                    }
                    let k = i.max(0).min(len - 1) as usize;
                    let a = self.env.arrs.get_mut(n).unwrap();
                    a[k] = if *add { a[k] + v } else { v };
                }
            }
            S::ForIn(x, arr, b) => {
                for v in self.arr(arr).clone() {
                    if self.invalid {
                        return Flow::Next;
                    }
                    self.env.nums.insert(x.clone(), v);
                    match self.block(b) {
                        Flow::Ret(r) => return Flow::Ret(r),
                        Flow::Break => break,
                        Flow::Next | Flow::Continue => {}
                    }
                }
            }
            S::Expr(e) => {
                self.eval(e);
            }
            S::If(c, t, f) => {
                return if self.test(c) {
                    self.block(t)
                } else {
                    self.block(f)
                };
            }
            S::Match(e, a0, a1, rest) => {
                return match self.eval(e) {
                    0 => self.block(a0),
                    1 => self.block(a1),
                    _ => self.block(rest),
                };
            }
            S::While(c, n, b) | S::For(c, n, b) | S::Loop(c, n, b) => {
                for i in 0..*n {
                    self.env.nums.insert(c.clone(), i);
                    match self.block(b) {
                        Flow::Ret(v) => return Flow::Ret(v),
                        Flow::Break => break,
                        Flow::Next | Flow::Continue => {}
                    }
                }
            }
            S::Break(c) => {
                if self.test(c) {
                    return Flow::Break;
                }
            }
            S::Continue(c, _) => {
                if self.test(c) {
                    return Flow::Continue;
                }
            }
            S::CallSub(k) => {
                let subs = self.subs;
                self.block(&subs[*k]);
            }
            S::SetRows(m, rows) => {
                let v: Vec<Vec<i64>> = rows.iter().map(|a| self.array(a)).collect();
                self.env.grids.insert(m.clone(), v);
            }
            S::SetCell(m, i, j, e) => {
                let fits = |g: &Vec<Vec<i64>>| g.get(*i).is_some_and(|r| r.len() > *j);
                if fits(&self.env.grids[m]) {
                    let v = self.eval(e);
                    match self
                        .env
                        .grids
                        .get_mut(m)
                        .unwrap()
                        .get_mut(*i)
                        .and_then(|r| r.get_mut(*j))
                    {
                        Some(x) => *x = v,
                        None => self.invalid = true,
                    }
                }
            }
            S::PushRow(m, i, e) => {
                if self.env.grids[m].len() > *i {
                    let v = self.eval(e);
                    match self.env.grids.get_mut(m).unwrap().get_mut(*i) {
                        Some(r) => {
                            r.push(v);
                            if r.len() > MAX_LEN {
                                self.invalid = true;
                            }
                        }
                        None => self.invalid = true,
                    }
                }
            }
            S::Return(e) => return Flow::Ret(self.eval(e)),
            S::Wait => {}
        }
        Flow::Next
    }
}

// --------------------------------------------------------------- program

struct RuleCase {
    src: String,
    checks: usize,
}

/// Generates one rule with its globals, functions and subroutine.
fn gen_rule(r: &mut Rng, idx: usize) -> RuleAst {
    let prefix = format!("r{idx}_");
    let globals: Vec<String> = (0..3).map(|i| format!("{prefix}g{i}")).collect();
    let garrs: Vec<String> = (0..2).map(|i| format!("{prefix}a{i}")).collect();
    let grid = format!("{prefix}m0");
    let mut g = Gen {
        r,
        prefix: prefix.clone(),
        next_name: 0,
        arity: Vec::new(),
    };
    let mut fns: Vec<Func> = Vec::new();
    for f in 0..3 {
        let params: Vec<String> = (0..1 + g.r.below(2))
            .map(|i| format!("{prefix}f{f}_p{i}"))
            .collect();
        // Some functions may change the global arrays; some are a single
        // expression, whose arguments must still be evaluated at the call.
        let writes = g.r.below(2) == 0;
        let c = Ctx {
            nums: globals.clone(),
            ro: params.clone(),
            arrs: if writes { garrs.clone() } else { Vec::new() },
            ro_arrs: if writes { Vec::new() } else { garrs.clone() },
            calls: f,
            in_fn: true,
            in_loop: false,
            brk: None,
            subs: 0,
            in_sub: false,
            grids: if writes {
                vec![grid.clone()]
            } else {
                Vec::new()
            },
            ro_grids: if writes {
                Vec::new()
            } else {
                vec![grid.clone()]
            },
        };
        let body = if g.r.below(4) == 0 {
            Vec::new()
        } else {
            g.block(&c, 3, 2)
        };
        let mut c2 = c.clone();
        // Locals declared at the top of the body are in scope at the end.
        for s in &body {
            if let S::Let(n, _) = s {
                c2.nums.push(n.clone());
            }
        }
        let result = g.expr(&c2, 2);
        g.arity.push(params.len());
        fns.push(Func {
            params,
            body,
            result,
        });
    }
    let c = Ctx {
        nums: globals.clone(),
        ro: Vec::new(),
        arrs: garrs.clone(),
        ro_arrs: Vec::new(),
        calls: fns.len(),
        in_fn: false,
        in_loop: false,
        brk: None,
        subs: 0,
        in_sub: false,
        grids: vec![grid.clone()],
        ro_grids: Vec::new(),
    };
    // One subroutine: statements on the globals, run by `Call Subroutine`.
    let sub_ctx = Ctx {
        in_fn: true,
        in_sub: true,
        ..c.clone()
    };
    let subs = vec![g.block(&sub_ctx, 3, 2)];
    let c = Ctx { subs: 1, ..c };
    let mut top = c.clone();
    let body: Vec<S> = (0..10).map(|_| g.stmt(&mut top, 2)).collect();

    // Initial values.
    let init_n: Vec<i64> = globals.iter().map(|_| g.r.small()).collect();
    let init_a: Vec<Vec<i64>> = garrs
        .iter()
        .map(|_| (0..g.r.below(3)).map(|_| g.r.small()).collect())
        .collect();

    let init_m: Vec<Vec<i64>> = (0..g.r.below(3))
        .map(|_| (0..g.r.below(3)).map(|_| g.r.small()).collect())
        .collect();
    // The second rule is sometimes a player rule: its state is player
    // variables, its locals take player variables, and it runs once for
    // each player.
    let player = idx == 1 && g.r.below(2) == 0;
    RuleAst {
        idx,
        player,
        globals,
        garrs,
        grid,
        fns,
        subs,
        body,
        init_n,
        init_a,
        init_m,
    }
}

/// One generated rule, kept so that a failing program can be reduced.
#[derive(Clone)]
struct RuleAst {
    idx: usize,
    player: bool,
    globals: Vec<String>,
    garrs: Vec<String>,
    grid: String,
    fns: Vec<Func>,
    subs: Vec<Vec<S>>,
    body: Vec<S>,
    init_n: Vec<i64>,
    init_a: Vec<Vec<i64>>,
    init_m: Vec<Vec<i64>>,
}

/// The rule's source and the checks of its result, computed by the model;
/// `None` when the program would panic in Rust.
fn render(ast: &RuleAst) -> Option<RuleCase> {
    let RuleAst {
        idx,
        player,
        globals,
        garrs,
        grid,
        fns,
        subs,
        body,
        init_n,
        init_a,
        init_m,
    } = ast.clone();
    let prefix = format!("r{idx}_");
    // Checked: the globals and the rule's top-level locals.
    let mut nums = globals.clone();
    let mut arrs = garrs.clone();
    for s in &body {
        match s {
            S::Let(n, _) => nums.push(n.clone()),
            S::LetArr(n, _) => arrs.push(n.clone()),
            _ => {}
        }
    }

    let mut m = Model {
        fns: &fns,
        subs: &subs,
        env: Env::default(),
        invalid: false,
    };
    for (n, v) in globals.iter().zip(&init_n) {
        m.env.nums.insert(n.clone(), *v);
    }
    for (n, v) in garrs.iter().zip(&init_a) {
        m.env.arrs.insert(n.clone(), v.clone());
    }
    m.env.grids.insert(grid.clone(), init_m.clone());
    m.block(&body);
    if m.invalid {
        return None;
    }

    let mut src = String::new();
    let kw = if player { "player" } else { "global" };
    for n in &globals {
        writeln!(src, "{kw} {n}: Number = 0;").unwrap();
    }
    for n in &garrs {
        writeln!(src, "{kw} {n}: Array<Number> = [];").unwrap();
    }
    writeln!(src, "{kw} {grid}: Array<Array<Number>> = [];").unwrap();
    for (f, func) in fns.iter().enumerate() {
        // Every other function is generic over its parameters' type, which
        // every call gives as Number: it must behave as the plain one.
        let generic = (idx + f) % 2 == 1 && !func.params.is_empty();
        let pty = if generic { "T" } else { "Number" };
        let tp = if generic { "<T>" } else { "" };
        let ps: Vec<String> = func.params.iter().map(|p| format!("{p}: {pty}")).collect();
        writeln!(src, "fn {prefix}f{f}{tp}({}) -> Number {{", ps.join(", ")).unwrap();
        for s in &func.body {
            ssrc(s, &prefix, 1, &mut src);
        }
        let mut e = String::new();
        esrc(&func.result, &prefix, &mut e);
        writeln!(src, "    {}\n}}", as_tail(&e)).unwrap();
    }
    for (k, b) in subs.iter().enumerate() {
        // A player rule's subroutine reads the event player's variables,
        // also when no call was generated (which would make it global).
        let attr = if player {
            "#[subroutine(player)]"
        } else {
            "#[subroutine]"
        };
        writeln!(src, "{attr}\nfn {prefix}s{k}() {{").unwrap();
        for s in b {
            ssrc(s, &prefix, 1, &mut src);
        }
        writeln!(src, "}}").unwrap();
    }
    if player {
        writeln!(
            src,
            "rule \"R{idx}\" on each_player(team: All, player: All) {{"
        )
        .unwrap();
    } else {
        writeln!(src, "rule \"R{idx}\" {{").unwrap();
    }
    for (n, v) in globals.iter().zip(&init_n) {
        writeln!(src, "    {n} = {v};").unwrap();
    }
    for (n, v) in garrs.iter().zip(&init_a) {
        let xs: Vec<String> = v.iter().map(i64::to_string).collect();
        if xs.is_empty() {
            writeln!(src, "    {n} = [];").unwrap();
        } else {
            writeln!(src, "    {n} = [{}];", xs.join(", ")).unwrap();
        }
    }
    let rows: Vec<String> = init_m
        .iter()
        .map(|r| {
            let xs: Vec<String> = r.iter().map(i64::to_string).collect();
            format!("[{}]", xs.join(", "))
        })
        .collect();
    writeln!(src, "    {grid} = [{}];", rows.join(", ")).unwrap();
    writeln!(src, "    wait(0.016);").unwrap();
    for s in &body {
        ssrc(s, &prefix, 1, &mut src);
    }
    let mut checks = 0;
    for n in nums.iter() {
        writeln!(src, "    check({n} == {}, \"{n}\");", m.num(n)).unwrap();
        checks += 1;
    }
    for n in arrs.iter() {
        let v = m.arr(n);
        writeln!(src, "    check({n}.len() == {}, \"{n}.len\");", v.len()).unwrap();
        checks += 1;
        for (i, x) in v.iter().enumerate() {
            writeln!(src, "    check({n}[{i}] == {x}, \"{n}[{i}]\");").unwrap();
            checks += 1;
        }
    }
    let gm = &m.env.grids[&grid];
    writeln!(
        src,
        "    check({grid}.len() == {}, \"{grid}.len\");",
        gm.len()
    )
    .unwrap();
    checks += 1;
    for (i, r) in gm.iter().enumerate() {
        writeln!(
            src,
            "    check({grid}[{i}].len() == {}, \"{grid}[{i}].len\");",
            r.len()
        )
        .unwrap();
        checks += 1;
        for (j, x) in r.iter().enumerate() {
            writeln!(
                src,
                "    check({grid}[{i}][{j}] == {x}, \"{grid}[{i}][{j}]\");"
            )
            .unwrap();
            checks += 1;
        }
    }
    writeln!(src, "}}").unwrap();
    if player {
        checks *= Config::default().players.len();
    }
    Some(RuleCase { src, checks })
}

const PRELUDE: &str = r#"global checks: Number = 0;
global failures: Number = 0;

fn check(ok: Bool, name: String) {
    checks += 1;
    if !ok {
        failures += 1;
        small_message(all_players(), format!("FAIL {}", name));
    }
}
"#;

/// `e` as a function's last line: a result that is one parenthesised `if`
/// or `match` is written bare, so that it ends the function as a statement
/// (the tail forms, whose branches may call functions with effects).
fn as_tail(e: &str) -> &str {
    let inner = e.strip_prefix('(').and_then(|r| r.strip_suffix(')'));
    let Some(inner) = inner else { return e };
    if !(inner.starts_with("if ") || inner.starts_with("match ")) {
        return e;
    }
    // A branch that is itself a bare `if` is not a value branch.
    if inner.contains("{ if ") || inner.contains("{ match ") {
        return e;
    }
    // The first `(` must close at the very end.
    let mut depth = 0i32;
    for (i, ch) in e.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && i + 1 != e.len() {
                    return e;
                }
            }
            _ => {}
        }
    }
    inner
}

/// The two rules of program `seed`, each generated again until Rust would
/// run it without panicking.
fn program_ast(seed: u64) -> [RuleAst; 2] {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
    let mut one = |idx| {
        std::iter::repeat_with(|| gen_rule(&mut r, idx))
            .find(|a| render(a).is_some())
            .unwrap()
    };
    let a = one(0);
    let b = one(1);
    [a, b]
}

fn program(seed: u64) -> String {
    assemble(&program_ast(seed)).unwrap()
}

/// The whole program text; `None` when a rule would panic in Rust.
fn assemble(rules: &[RuleAst; 2]) -> Option<String> {
    let a = render(&rules[0])?;
    let b = render(&rules[1])?;
    let n = a.checks + b.checks;
    Some(format!(
        "{PRELUDE}\n{}\n{}\nrule \"Report\" {{\n    wait(8);\n    if checks == {n} && failures == 0 {{\n        small_message(all_players(), \"DONE ok\");\n    }} else {{\n        small_message(all_players(), format!(\"DONE bad: {{}} checks\", checks));\n    }}\n}}\n",
        a.src, b.src
    ))
}

// Reducing a failing program.
//
// A failing seed is cut down by removing statements, replacing compound
// statements by their bodies and expressions by 0 or by one of their
// parts, keeping each change after which the program still fails the same
// way (and the model still runs it). The model recomputes every expected
// value, so the reduced program is judged as strictly as the original.

/// How a program failed, so that reducing keeps the same failure.
#[derive(Clone, PartialEq, Debug)]
enum Failure {
    Wrong,
    Unfinished,
    /// Rejected with this first error code.
    Rejected(String),
}

fn failure(lines: &[String]) -> Option<Failure> {
    if lines.iter().any(|l| l.contains("): wrong ")) {
        Some(Failure::Wrong)
    } else if lines.iter().any(|l| l.contains("did not finish")) {
        Some(Failure::Unfinished)
    } else {
        let line = lines.first()?;
        let code = line
            .split([' ', ';'])
            .find(|w| {
                w.len() == 5 && w.starts_with('E') && w[1..].bytes().all(|b| b.is_ascii_digit())
            })
            .unwrap_or("")
            .to_string();
        Some(Failure::Rejected(code))
    }
}

/// The program's text and how it fails; `None` text when the model
/// rejects it (a reduction can leave a name undeclared or index out of
/// range).
fn attempt(rules: &[RuleAst; 2]) -> Option<(String, Option<Failure>)> {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    catch_unwind(AssertUnwindSafe(|| {
        let text = assemble(rules)?;
        let f = failure(&judge(0, &text));
        Some((text, f))
    }))
    .ok()
    .flatten()
}

fn has_blocks(s: &S) -> bool {
    matches!(
        s,
        S::ForIn(..) | S::While(..) | S::For(..) | S::Loop(..) | S::If(..) | S::Match(..)
    )
}

/// The blocks directly inside `s`.
fn blocks_mut(s: &mut S) -> Vec<&mut Vec<S>> {
    match s {
        S::ForIn(_, _, b) | S::While(_, _, b) | S::For(_, _, b) | S::Loop(_, _, b) => vec![b],
        S::If(_, t, e) => vec![t, e],
        S::Match(_, a, b, c) => vec![a, b, c],
        _ => Vec::new(),
    }
}

/// Replaces the `k`-th statement of `v` (preorder, counting `k` down) by
/// what `f` makes of it. False when `v` has fewer statements.
fn at_stmt(v: &mut Vec<S>, k: &mut usize, f: &mut dyn FnMut(S) -> Vec<S>) -> bool {
    let mut i = 0;
    while i < v.len() {
        if *k == 0 {
            let s = v.remove(i);
            let new = f(s);
            v.splice(i..i, new);
            return true;
        }
        *k -= 1;
        for b in blocks_mut(&mut v[i]) {
            if at_stmt(b, k, f) {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Applies `f` to the `k`-th expression node of `e`, preorder.
fn at_e(e: &mut E, k: &mut usize, f: &mut dyn FnMut(&mut E)) -> bool {
    if *k == 0 {
        f(e);
        return true;
    }
    *k -= 1;
    match e {
        E::Bin(_, a, b) => at_e(a, k, f) || at_e(b, k, f),
        E::Scale(a, _) => at_e(a, k, f),
        E::If(c, a, b) => at_b(c, k, f) || at_e(a, k, f) || at_e(b, k, f),
        E::Call(_, args) => args.iter_mut().any(|a| at_e(a, k, f)),
        E::Match(s, a, b, c) => at_e(s, k, f) || at_e(a, k, f) || at_e(b, k, f) || at_e(c, k, f),
        E::Mul(a, b) | E::MinMax(_, a, b) => at_e(a, k, f) || at_e(b, k, f),
        E::Abs(a) | E::Count(_, a) => at_e(a, k, f),
        E::Const(_) | E::Var(_) | E::Len(_) | E::At(..) | E::Cell(..) => false,
    }
}

fn at_b(b: &mut B, k: &mut usize, f: &mut dyn FnMut(&mut E)) -> bool {
    match b {
        B::Lit(_) => false,
        B::Lt(x, y) | B::Eq(x, y) => at_e(x, k, f) || at_e(y, k, f),
        B::Not(x) => at_b(x, k, f),
        B::And(x, y) | B::Or(x, y) => at_b(x, k, f) || at_b(y, k, f),
        B::Each(_, _, v) => at_e(v, k, f),
    }
}

fn at_a(a: &mut A, k: &mut usize, f: &mut dyn FnMut(&mut E)) -> bool {
    match a {
        A::Var(_) => false,
        A::Lit(xs) => xs.iter_mut().any(|x| at_e(x, k, f)),
        A::Map(_, v) | A::Filter(_, v) => at_e(v, k, f),
    }
}

fn at_s_e(s: &mut S, k: &mut usize, f: &mut dyn FnMut(&mut E)) -> bool {
    match s {
        S::Let(_, e)
        | S::Set(_, e)
        | S::AddTo(_, e)
        | S::SubFrom(_, e)
        | S::Push(_, e)
        | S::SetAt(_, _, e)
        | S::Expr(e)
        | S::Return(e)
        | S::SetCell(_, _, _, e)
        | S::PushRow(_, _, e) => at_e(e, k, f),
        S::LetArr(_, a) | S::SetArr(_, a) => at_a(a, k, f),
        S::SetIdx(_, _, x, y) => at_e(x, k, f) || at_e(y, k, f),
        S::If(c, t, e) => at_b(c, k, f) || at_ss_e(t, k, f) || at_ss_e(e, k, f),
        S::Match(x, a, b, c) => {
            at_e(x, k, f) || at_ss_e(a, k, f) || at_ss_e(b, k, f) || at_ss_e(c, k, f)
        }
        S::ForIn(_, _, b) | S::While(_, _, b) | S::For(_, _, b) | S::Loop(_, _, b) => {
            at_ss_e(b, k, f)
        }
        S::Break(c) | S::Continue(c, _) => at_b(c, k, f),
        S::SetRows(_, rows) => rows.iter_mut().any(|a| at_a(a, k, f)),
        S::Times(..) | S::Wait | S::CallSub(_) => false,
    }
}

fn at_ss_e(v: &mut [S], k: &mut usize, f: &mut dyn FnMut(&mut E)) -> bool {
    v.iter_mut().any(|s| at_s_e(s, k, f))
}

/// Part `i` of `e`, if it has one.
fn part(e: E, i: usize) -> Option<E> {
    let parts: Vec<E> = match e {
        E::Bin(_, a, b) | E::If(_, a, b) | E::Mul(a, b) | E::MinMax(_, a, b) => vec![*a, *b],
        E::Scale(a, _) | E::Abs(a) => vec![*a],
        E::Call(_, args) => args,
        E::Match(s, a, b, c) => vec![*s, *a, *b, *c],
        _ => Vec::new(),
    };
    parts.into_iter().nth(i)
}

/// The reductions tried, in order: remove a statement, replace a compound
/// statement by its bodies, an expression by 0, or by its part 0 to 3.
const REDUCTIONS: usize = 7;

/// Applies reduction `pass` at site `k`; false when there is no site `k`.
fn reduce(p: &mut [RuleAst; 2], pass: usize, k: usize) -> bool {
    let mut k = k;
    let mut drop_stmt = |_: S| Vec::new();
    let mut unwrap_stmt = |mut s: S| {
        if !has_blocks(&s) {
            return vec![s];
        }
        blocks_mut(&mut s)
            .into_iter()
            .flat_map(std::mem::take)
            .collect()
    };
    let mut to_zero = |e: &mut E| *e = E::Const(0);
    let mut to_part = |e: &mut E| {
        let old = std::mem::replace(e, E::Const(0));
        if let Some(x) = part(old, pass - 3) {
            *e = x;
        }
    };
    for r in p.iter_mut() {
        let mut lists: Vec<&mut Vec<S>> = vec![&mut r.body];
        lists.extend(r.fns.iter_mut().map(|f| &mut f.body));
        lists.extend(r.subs.iter_mut());
        for v in lists {
            let found = match pass {
                0 => at_stmt(v, &mut k, &mut drop_stmt),
                1 => at_stmt(v, &mut k, &mut unwrap_stmt),
                2 => at_ss_e(v, &mut k, &mut to_zero),
                _ => at_ss_e(v, &mut k, &mut to_part),
            };
            if found {
                return true;
            }
        }
        if pass >= 2 {
            for f in &mut r.fns {
                let found = if pass == 2 {
                    at_e(&mut f.result, &mut k, &mut to_zero)
                } else {
                    at_e(&mut f.result, &mut k, &mut to_part)
                };
                if found {
                    return true;
                }
            }
        }
    }
    false
}

/// Reduces failing program `seed`. Returns the smallest program found that
/// fails the same way, or `None` if `seed` does not fail.
fn minimize(seed: u64) -> Option<String> {
    let mut cur = program_ast(seed);
    let (mut text, kind) = attempt(&cur)?;
    let kind = kind?;
    // The model panics on programs a reduction broke; those are skipped.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    loop {
        let before = text.len();
        for pass in 0..REDUCTIONS {
            let mut k = 0;
            loop {
                let mut cand = cur.clone();
                if !reduce(&mut cand, pass, k) {
                    break;
                }
                match attempt(&cand) {
                    Some((t, Some(f))) if f == kind && t.len() < text.len() => {
                        cur = cand;
                        text = t;
                    }
                    _ => k += 1,
                }
            }
        }
        if text.len() == before {
            break;
        }
    }
    std::panic::set_hook(hook);
    Some(text)
}

/// Reduces `seed` and writes the result next to the test's other output.
fn write_minimized(seed: u64) -> String {
    let Some(text) = minimize(seed) else {
        return format!("seed {seed} no longer fails");
    };
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("differential-seed-{seed}.ovr"));
    std::fs::write(&path, &text).unwrap();
    let lines = judge(seed, &text);
    format!(
        "reduced seed {seed} to {} lines: {}\n{}",
        text.lines().count(),
        path.display(),
        lines.join("\n")
    )
}

fn messages(text: &str) -> Vec<String> {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    simulate(&p, &Config::default())
        .effects
        .iter()
        .filter(|e| overrust_catalog::catalog().action(e.action).ident == "small_message")
        .map(|e| e.args.get(1).map(|a| a.to_string()).unwrap_or_default())
        .collect()
}

/// What went wrong with one program, one line per mode that failed.
fn judge(seed: u64, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (label, opts) in modes() {
        let (c, _) = compile_str("differential.ovr", text, opts);
        let Some(ow) = c.output else {
            let errs: Vec<String> = c
                .diags
                .list
                .iter()
                .map(|d| format!("{} {}", d.code, d.message))
                .collect();
            // A program over the element limit, or out of variables with
            // every local in its own, says nothing about correctness; the
            // generator can make one now and then.
            let errors: Vec<&String> = errs.iter().filter(|e| e.starts_with('E')).collect();
            if !errors.is_empty()
                && errors
                    .iter()
                    .all(|e| e.starts_with("E0501 ") || e.starts_with("E0500 "))
            {
                continue;
            }
            out.push(format!(
                "seed {seed} ({label}): does not compile: {}",
                errs.join("; ")
            ));
            continue;
        };
        let msgs = messages(&ow);
        let fails: Vec<&str> = msgs
            .iter()
            .filter_map(|m| m.strip_prefix("FAIL "))
            .collect();
        if !fails.is_empty() {
            out.push(format!("seed {seed} ({label}): wrong {}", fails.join(", ")));
        } else if !msgs.iter().any(|m| m == "DONE ok") {
            out.push(format!("seed {seed} ({label}): did not finish: {msgs:?}"));
        }
    }
    out
}

#[test]
fn random_programs_run_as_rust_does() {
    if let Some(seed) = std::env::var("DIFFERENTIAL_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        let text = program(seed);
        println!("{text}");
        let bad = judge(seed, &text);
        if !bad.is_empty() && std::env::var("DIFFERENTIAL_MINIMIZE").is_ok_and(|v| v != "0") {
            println!("{}", write_minimized(seed));
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        return;
    }
    let programs: u64 = std::env::var("DIFFERENTIAL_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(16);
    // Every seed is judged in parallel; results are read in seed order, so
    // the report and the minimised seed are those of a serial run.
    let seeds: Vec<u64> = (1..=programs).collect();
    let judged = common::par_map(&seeds, |&seed| {
        // A panic in the generator or the model is the test's own bug;
        // it is reported against its seed instead of ending the run.
        std::panic::catch_unwind(|| program(seed))
            .map(|text| judge(seed, &text))
            .map_err(|e| {
                e.downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default()
            })
    });
    let mut bad = Vec::new();
    let mut first = None;
    for (&seed, lines) in seeds.iter().zip(judged) {
        let lines = match lines {
            Ok(lines) => lines,
            Err(msg) => {
                bad.push(format!(
                    "seed {seed}: the generator or model panicked: {msg}"
                ));
                continue;
            }
        };
        if !lines.is_empty() && first.is_none() {
            first = Some(seed);
        }
        bad.extend(lines);
    }
    // The first failing program, reduced (`DIFFERENTIAL_MINIMIZE=0` skips).
    let reduced = match first {
        Some(seed) if std::env::var("DIFFERENTIAL_MINIMIZE").map_or(true, |v| v != "0") => {
            write_minimized(seed)
        }
        _ => String::new(),
    };
    assert!(
        bad.is_empty(),
        "{} failures:\n{}\n{reduced}",
        bad.len(),
        bad.join("\n")
    );
}

/// Watches a run as closely as the debugger does: every action's
/// arguments evaluated, every write and park recorded.
#[derive(Default)]
struct Recorder {
    actions: u64,
    writes: HashMap<overrust_workshop::sim::debug::VarRef, overrust_workshop::sim::Value>,
    parks: u64,
    ticks: u32,
}

impl overrust_workshop::sim::debug::Observer for Recorder {
    fn action(
        &mut self,
        p: &mut overrust_workshop::sim::debug::Paused<'_, '_>,
    ) -> overrust_workshop::sim::debug::Control {
        self.actions += 1;
        let _ = p.current();
        let _ = (p.thread(), p.text_count(), p.event_values());
        overrust_workshop::sim::debug::Control::Go
    }
    fn wrote(
        &mut self,
        var: overrust_workshop::sim::debug::VarRef,
        old: &overrust_workshop::sim::Value,
        new: &overrust_workshop::sim::Value,
    ) {
        assert!(!overrust_workshop::sim::debug::identical(old, new));
        self.writes.insert(var, new.clone());
    }
    fn parked(
        &mut self,
        _: &overrust_workshop::sim::debug::ThreadView<'_>,
        _: overrust_workshop::sim::debug::Parked,
    ) {
        self.parks += 1;
    }
    fn tick(&mut self, tick: u32) {
        assert_eq!(tick, self.ticks);
        self.ticks += 1;
    }
}

/// A run watched by an observer that evaluates every action's arguments
/// is the run unwatched: same effects, variables, work and stop. The
/// observer sees every action the run counts, and the last write it sees
/// to each named variable is that variable's final value.
#[test]
fn watching_a_run_changes_nothing() {
    use overrust_workshop::sim::debug::{VarRef, observe};
    let programs: u64 = std::env::var("DIFFERENTIAL_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(16);
    let mut texts: Vec<String> = (1..=programs).map(program).collect();
    for f in ["checks", "eval_order", "places", "structs", "subroutines"] {
        let path = format!("{}/tests/behaviour/{f}.ovr", env!("CARGO_MANIFEST_DIR"));
        texts.push(std::fs::read_to_string(path).unwrap());
    }
    for (k, text) in texts.iter().enumerate() {
        let (c, _) = compile_str("watched.ovr", text, Options::default());
        let ow = c
            .output
            .unwrap_or_else(|| panic!("program {k} does not compile"));
        let mut d = Diagnostics::new();
        let p = parse_workshop(&ow, 0, &mut d);
        for cfg in [
            Config::default(),
            Config {
                scripted: true,
                ..Config::default()
            },
        ] {
            let plain = simulate(&p, &cfg);
            let mut rec = Recorder::default();
            let (seen, _) = observe(&p, &cfg, None, &mut rec);
            assert_eq!(plain.effects.len(), seen.effects.len(), "program {k}");
            for (a, b) in plain.effects.iter().zip(&seen.effects) {
                assert!(
                    a.tick == b.tick && a.describe() == b.describe(),
                    "program {k}"
                );
            }
            assert_eq!(
                format!("{:?}", plain.globals),
                format!("{:?}", seen.globals)
            );
            assert_eq!(
                format!("{:?}", plain.players),
                format!("{:?}", seen.players)
            );
            assert_eq!(plain.cost, seen.cost, "program {k}");
            assert_eq!(plain.stop, seen.stop, "program {k}");
            assert_eq!(rec.actions, plain.cost.actions, "program {k}");
            assert_eq!(rec.ticks, cfg.ticks);
            assert!(rec.parks > 0);
            for (i, name) in p.global_names.iter().enumerate() {
                let (Some(name), Some(v)) = (name, rec.writes.get(&VarRef::Global(i as u16)))
                else {
                    continue;
                };
                let fin = &plain.globals.iter().find(|(n, _)| n == name).unwrap().1;
                assert!(
                    overrust_workshop::sim::debug::identical(fin, v),
                    "program {k}: {name} ended as {fin}, last written {v}"
                );
            }
        }
    }
}

/// How many generated programs each default pass changes. A pass the
/// generator never exercises is not tested by the differential run, so
/// this keeps the generator honest: each pass must change a share of the
/// programs.
#[test]
fn every_pass_is_exercised() {
    let programs = 200;
    let mut changed = vec![0usize; PASSES.len()];
    for seed in 1..=programs {
        let text = program(seed);
        let full = compile_str("p.ovr", &text, Options::default()).0.output;
        for (i, pass) in PASSES.iter().enumerate() {
            let opts = Options {
                passes: Passes::default().without(pass.name),
                ..Options::default()
            };
            if compile_str("p.ovr", &text, opts).0.output != full {
                changed[i] += 1;
            }
        }
    }
    for (flag, _, _) in FLAGS {
        let exp = Experimental::only(flag);
        let n = (1..=programs)
            .filter(|&seed| {
                let text = program(seed);
                let full = compile_str("p.ovr", &text, Options::default()).0.output;
                let opts = Options {
                    experimental: exp,
                    ..Options::default()
                };
                compile_str("p.ovr", &text, opts).0.output != full
            })
            .count();
        println!("experimental {flag} {n}/{programs}");
    }
    let report: Vec<String> = PASSES
        .iter()
        .zip(&changed)
        .map(|(p, n)| format!("{} {n}/{programs}", p.name))
        .collect();
    println!("{}", report.join(", "));
}
