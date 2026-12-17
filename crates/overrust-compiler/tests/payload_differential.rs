//! Differential test of enums with payloads (Phase II B3, second part):
//! random programs that build, copy, take apart and compare values of one
//! enum in every kind of place (two globals, array elements, a struct
//! field, locals), through inline functions and subroutines. A small
//! model of Rust's semantics (below) computes the expected state after
//! every statement, and the program checks it: the signature of every
//! place and the accumulator. The simulator must pass every check in every
//! compile mode (`common::modes`).
//!
//! The model stores only the fields of a value's own variant, as Rust does;
//! the compiler leaves the slots a variant does not use stale, and a
//! wrong read of one fails a check.
//!
//! `PAYLOAD_PROGRAMS` sets how many programs run (default 40),
//! `PAYLOAD_SEED=n` runs one and prints it.

use overrust_compiler::compile_str;
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

mod common;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
    fn chance(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
}

/// A value of `S { A, B(Number), C { x, y }, D(Number, Number) }`.
#[derive(Clone, Copy, PartialEq, Debug)]
struct V {
    tag: u8,
    f: [i64; 2],
}

const A: V = V { tag: 0, f: [0, 0] };

fn sig(v: V) -> i64 {
    match v.tag {
        0 => 0,
        1 => 1000 + v.f[0],
        2 => 2000 + v.f[0] * 10 + v.f[1],
        _ => 3000 + v.f[0] * 10 + v.f[1],
    }
}

fn weight(v: V) -> i64 {
    match v.tag {
        0 => 1,
        1 => v.f[0],
        2 => v.f[0] * 2 + v.f[1],
        _ => v.f[0] * 3 + v.f[1],
    }
}

fn advance(v: V) -> V {
    match v.tag {
        0 => V { tag: 1, f: [7, 0] },
        1 => V {
            tag: 2,
            f: [v.f[0], 1],
        },
        2 => V {
            tag: 3,
            f: [v.f[0], v.f[1]],
        },
        _ => V {
            tag: 1,
            f: [v.f[0] + v.f[1], 0],
        },
    }
}

/// An argument of a constructor.
#[derive(Clone, Copy)]
enum Arg {
    Lit(i64),
    AccMod10,
}

#[derive(Clone, Copy)]
struct Ctor {
    tag: u8,
    args: [Arg; 2],
    /// Named fields written in the other order.
    swapped: bool,
}

const PLACES: [&str; 8] = ["g0", "g1", "arr[0]", "arr[1]", "arr[2]", "w.s", "l0", "l1"];

enum Stmt {
    Assign(usize, Ctor),
    Copy(usize, usize),
    AccMatch(usize),
    MatchArms {
        place: usize,
        dst: usize,
    },
    IfLet(usize),
    IfEq(usize, bool),
    Weight(usize, bool),
    Step(usize, usize, bool),
    /// Every place, locals included, lives across a wait.
    Wait,
}

struct Model {
    places: [V; 8],
    acc: i64,
}

impl Model {
    fn new() -> Self {
        let mut places = [A; 8];
        places[3] = V { tag: 1, f: [2, 0] };
        places[4] = V { tag: 2, f: [1, 2] };
        places[7] = V { tag: 3, f: [1, 2] };
        Model { places, acc: 0 }
    }

    fn arg(&self, a: Arg) -> i64 {
        match a {
            Arg::Lit(n) => n,
            Arg::AccMod10 => self.acc % 10,
        }
    }

    fn build(&self, c: Ctor) -> V {
        let (x, y) = (self.arg(c.args[0]), self.arg(c.args[1]));
        match c.tag {
            0 => A,
            1 => V { tag: 1, f: [x, 0] },
            2 => V { tag: 2, f: [x, y] },
            _ => V { tag: 3, f: [x, y] },
        }
    }

    fn run(&mut self, s: &Stmt) {
        match *s {
            Stmt::Assign(p, c) => self.places[p] = self.build(c),
            Stmt::Copy(d, s) => self.places[d] = self.places[s],
            Stmt::AccMatch(p) => self.acc = (self.acc + weight(self.places[p])) % 1000,
            Stmt::MatchArms { place, dst } => {
                let v = self.places[place];
                match v.tag {
                    0 => self.acc = (self.acc + 3) % 1000,
                    1 => {
                        self.places[dst] = V {
                            tag: 1,
                            f: [v.f[0] + 1, 0],
                        };
                        self.acc = (self.acc * 2 + v.f[0]) % 1000;
                    }
                    2 => {
                        self.places[place] = A;
                        self.acc = (self.acc + v.f[0]) % 1000;
                    }
                    _ => self.acc = (self.acc + v.f[0] * 7) % 1000,
                }
            }
            Stmt::IfLet(p) => {
                let v = self.places[p];
                self.acc = match v.tag {
                    1 => (self.acc + v.f[0]) % 1000,
                    2 => (self.acc + v.f[0] * v.f[1]) % 1000,
                    _ => (self.acc + 1) % 1000,
                };
            }
            Stmt::IfEq(p, ne) => {
                if (self.places[p].tag == 0) != ne {
                    self.acc = (self.acc + 5) % 1000;
                }
            }
            Stmt::Weight(p, _) => self.acc = (self.acc + weight(self.places[p])) % 1000,
            Stmt::Step(d, s, _) => self.places[d] = advance(self.places[s]),
            Stmt::Wait => {}
        }
    }
}

fn arg_text(a: Arg) -> String {
    match a {
        Arg::Lit(n) => n.to_string(),
        Arg::AccMod10 => "acc % 10".to_string(),
    }
}

fn ctor_text(c: Ctor) -> String {
    let (x, y) = (arg_text(c.args[0]), arg_text(c.args[1]));
    match c.tag {
        0 => "S::A".to_string(),
        1 => format!("S::B({x})"),
        2 if c.swapped => format!("S::C {{ y: {y}, x: {x} }}"),
        2 => format!("S::C {{ x: {x}, y: {y} }}"),
        _ => format!("S::D({x}, {y})"),
    }
}

fn stmt_text(s: &Stmt) -> String {
    let p = |i: usize| PLACES[i];
    match *s {
        Stmt::Assign(d, c) => format!("{} = {};", p(d), ctor_text(c)),
        Stmt::Copy(d, s) => format!("{} = {};", p(d), p(s)),
        Stmt::AccMatch(i) => format!(
            "acc = (acc + match {} {{ S::A => 1, S::B(a) => a, S::C {{ x, y }} => x * 2 + y, S::D(a, b) => a * 3 + b }}) % 1000;",
            p(i)
        ),
        Stmt::MatchArms { place, dst } => format!(
            "match {} {{
        S::A => {{ acc = (acc + 3) % 1000; }}
        S::B(a) => {{ {} = S::B(a + 1); acc = (acc * 2 + a) % 1000; }}
        S::C {{ x, .. }} => {{ {} = S::A; acc = (acc + x) % 1000; }}
        S::D(a, _) => {{ acc = (acc + a * 7) % 1000; }}
    }}",
            p(place),
            p(dst),
            p(place)
        ),
        Stmt::IfLet(i) => format!(
            "if let S::B(t) = {0} {{ acc = (acc + t) % 1000; }} else if let S::C {{ x, y }} = {0} {{ acc = (acc + x * y) % 1000; }} else {{ acc = (acc + 1) % 1000; }}",
            p(i)
        ),
        Stmt::IfEq(i, ne) => format!(
            "if {} {} S::A {{ acc = (acc + 5) % 1000; }}",
            p(i),
            if ne { "!=" } else { "==" }
        ),
        Stmt::Weight(i, false) => format!("acc = (acc + weight({})) % 1000;", p(i)),
        Stmt::Weight(i, true) => format!("acc = (acc + sub_weight({})) % 1000;", p(i)),
        Stmt::Step(d, s, false) => format!("{} = advance({});", p(d), p(s)),
        Stmt::Step(d, s, true) => format!("{} = sub_advance({});", p(d), p(s)),
        Stmt::Wait => "wait(0.05);".to_string(),
    }
}

fn gen_ctor(r: &mut Rng) -> Ctor {
    let arg = |r: &mut Rng| {
        if r.chance(3) {
            Arg::AccMod10
        } else {
            Arg::Lit(r.below(10) as i64)
        }
    };
    Ctor {
        tag: r.below(4) as u8,
        args: [arg(r), arg(r)],
        swapped: r.chance(2),
    }
}

fn gen_stmt(r: &mut Rng) -> Stmt {
    let p = |r: &mut Rng| r.below(8) as usize;
    match r.below(11) {
        10 => Stmt::Wait,
        0..=2 => Stmt::Assign(p(r), gen_ctor(r)),
        3 => Stmt::Copy(p(r), p(r)),
        4 => Stmt::AccMatch(p(r)),
        5 => Stmt::MatchArms {
            place: p(r),
            dst: p(r),
        },
        6 => Stmt::IfLet(p(r)),
        7 => Stmt::IfEq(p(r), r.chance(2)),
        8 => Stmt::Weight(p(r), r.chance(2)),
        _ => Stmt::Step(p(r), p(r), r.chance(2)),
    }
}

const PRELUDE: &str = r#"enum S { A, B(Number), C { x: Number, y: Number }, D(Number, Number) }
struct W { id: Number, s: S }
global acc: Number = 0;
global fails: Number = 0;
global g0: S;
global g1: S;
global arr: [S] = [];
global w: W = W { id: 1, s: S::A };

fn check(ok: Bool, n: Number) {
    if !ok {
        fails += 1;
        small_message(all_players(), format!("FAIL {}", n));
    }
}

fn sig(s: S) -> Number {
    match s { S::A => 0, S::B(a) => 1000 + a, S::C { x, y } => 2000 + x * 10 + y, S::D(a, b) => 3000 + a * 10 + b }
}

fn weight(s: S) -> Number {
    match s { S::A => 1, S::B(a) => a, S::C { x, y } => x * 2 + y, S::D(a, b) => a * 3 + b }
}

#[subroutine(global)]
fn sub_weight(s: S) -> Number {
    match s { S::A => 1, S::B(a) => a, S::C { x, y } => x * 2 + y, S::D(a, b) => a * 3 + b }
}

fn advance(s: S) -> S {
    let mut r = S::A;
    match s {
        S::A => r = S::B(7),
        S::B(a) => r = S::C { x: a, y: 1 },
        S::C { x, y } => r = S::D(x, y),
        S::D(a, b) => r = S::B(a + b),
    }
    r
}

#[subroutine(global)]
fn sub_advance(s: S) -> S {
    let mut r = S::A;
    match s {
        S::A => r = S::B(7),
        S::B(a) => r = S::C { x: a, y: 1 },
        S::C { x, y } => r = S::D(x, y),
        S::D(a, b) => r = S::B(a + b),
    }
    r
}
"#;

fn checks(m: &Model, k: &mut usize) -> String {
    let mut out = format!("    check(acc == {}, {});\n", m.acc, *k);
    *k += 1;
    for (i, v) in m.places.iter().enumerate() {
        out.push_str(&format!(
            "    check(sig({}) == {}, {});\n",
            PLACES[i],
            sig(*v),
            *k
        ));
        *k += 1;
    }
    out
}

/// The program for `seed`.
fn program(seed: u64) -> String {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut model = Model::new();
    let mut body = String::new();
    let mut k = 0;
    for _ in 0..(6 + r.below(8)) {
        let s = gen_stmt(&mut r);
        body.push_str(&format!("    {}\n", stmt_text(&s)));
        model.run(&s);
        body.push_str(&checks(&model, &mut k));
    }
    format!(
        "{PRELUDE}
rule \"Run\" {{
    wait(0.1);
    arr.push(S::A);
    arr.push(S::B(2));
    arr.push(S::C {{ x: 1, y: 2 }});
    let mut l0 = S::A;
    let mut l1 = S::D(1, 2);
{body}    small_message(all_players(), \"DONE ok\");
}}
"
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

/// What went wrong, one line per mode.
fn judge(seed: u64, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (label, opts) in common::modes() {
        let (c, _) = compile_str("payload.ovr", text, opts);
        let Some(ow) = c.output else {
            let errs: Vec<String> = c
                .diags
                .list
                .iter()
                .map(|d| format!("{} {}", d.code, d.message))
                .filter(|e| e.starts_with('E'))
                .collect();
            // A program too big for the Workshop is not a finding.
            if errs
                .iter()
                .all(|e| e.starts_with("E0500 ") || e.starts_with("E0501 "))
            {
                continue;
            }
            out.push(format!(
                "seed {seed} ({label}): rejected: {}",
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
            out.push(format!(
                "seed {seed} ({label}): wrong checks {}",
                fails.join(", ")
            ));
        } else if !msgs.iter().any(|m| m == "DONE ok") {
            out.push(format!("seed {seed} ({label}): did not finish: {msgs:?}"));
        }
    }
    out
}

#[test]
fn enum_programs_run_as_rust_does() {
    if let Some(seed) = std::env::var("PAYLOAD_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        let text = program(seed);
        println!("{text}");
        let bad = judge(seed, &text);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        return;
    }
    let programs: u64 = std::env::var("PAYLOAD_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(40);
    let seeds: Vec<u64> = (1..=programs).collect();
    let bad: Vec<String> = common::par_map(&seeds, |&seed| judge(seed, &program(seed)))
        .into_iter()
        .flatten()
        .collect();
    assert!(
        bad.is_empty(),
        "{} failures (PAYLOAD_SEED=n shows one program):\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// The generator reaches every variant and every statement kind.
#[test]
fn the_generator_covers_the_language() {
    let all: String = (1..=40).map(program).collect();
    for needle in [
        "S::A;",
        "S::B(",
        "S::C {",
        "S::D(",
        "match ",
        "if let",
        " == S::A",
        " != S::A",
        "wait(0.05);",
        "sub_weight(",
        "sub_advance(",
        "advance(",
        "arr[1] =",
        "w.s =",
        "l0 =",
    ] {
        assert!(all.contains(needle), "no `{needle}` in 40 programs");
    }
}
