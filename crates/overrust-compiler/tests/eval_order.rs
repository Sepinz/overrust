//! Evaluation order, judged against Rust's rules on random expressions.
//!
//! Each case is an expression built from a global `g`, constants, calls
//! that change `g` (inlined functions with statements), arithmetic,
//! comparisons, `&&`, `||`, `!`, `if`, arrays, catalog calls, user
//! function arguments and subroutine calls. Some functions read an
//! argument never, twice, in one branch only or in a closure once per
//! element: Rust still evaluates it once, before the body. The expected value and the final `g` are worked out
//! here the way Rust evaluates: operands left to right, each once, and the
//! right side of `&&`/`||` and the branches of `if` only when taken. The
//! program checks both in the simulator, in every optimisation mode.
//! `tests/behaviour/eval_order.ovr` has the hand-written cases.

use overrust_compiler::experimental::Experimental;
use overrust_compiler::goal::Goal;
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
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

enum Num {
    G,
    K(i64),
    /// `bump()`: `g += 1`, then 100.
    Bump,
    /// `next()`: `g += 1`, then `g`.
    Next,
    Add(Box<Num>, Box<Num>),
    Sub(Box<Num>, Box<Num>),
    /// Catalog `min(a, b)`.
    Min(Box<Num>, Box<Num>),
    /// Expression function `add(a, b)`.
    AddFn(Box<Num>, Box<Num>),
    /// Function with statements `add_s(a, b)`.
    AddS(Box<Num>, Box<Num>),
    /// `plus_bump(a)`: `a + bump()`, an expression function with a call.
    PlusBump(Box<Num>),
    If(Box<Bool>, Box<Num>, Box<Num>),
    /// `[a, b][i]`.
    Pick(Box<Num>, Box<Num>, usize),
    /// `five(a)`: an expression function that never reads its argument.
    Five(Box<Num>),
    /// `five_s(a)`: the same, with statements.
    FiveS(Box<Num>),
    /// `choose(c, a)`: `if c { a } else { 0 }`, the argument read in one
    /// branch only.
    Choose(Box<Bool>, Box<Num>),
    /// `twice(a)`: `a + a`, the argument read twice.
    Twice(Box<Num>),
    /// `over(a)`: `ARR.filter(|e| e > a).len()`, the argument read in a
    /// closure, once per element.
    Over(Box<Num>),
    /// `splus(a, b)`: a subroutine.
    SubPlus(Box<Num>, Box<Num>),
    /// `tail_if(c, a)`: `if c { bump() } else { a }`, a function that ends
    /// with an `if` whose branch has effects.
    TailIf(Box<Bool>, Box<Num>),
    /// `tail_chain(c, d)`: `if c { bump() } else if d { next() } else { 0 }`.
    TailChain(Box<Bool>, Box<Bool>),
    /// `tail_match(k)`: `match k { 100 => bump(), 101 => next(), _ => 0 }`.
    TailMatch(Box<Num>),
}

enum Bool {
    Yes,
    Nope,
    /// `bump_true()`: `g += 1`, then `true`.
    BumpTrue,
    Lt(Box<Num>, Box<Num>),
    Eq(Box<Num>, Box<Num>),
    And(Box<Bool>, Box<Bool>),
    Or(Box<Bool>, Box<Bool>),
    Not(Box<Bool>),
    /// `both(a, b)`: `a && b` in an expression function, so both
    /// arguments run.
    Both(Box<Bool>, Box<Bool>),
    /// `tail_bool(c, d)`: `if c { bump_true() } else { d }`.
    TailTest(Box<Bool>, Box<Bool>),
}

/// The array `over` filters (`arr` in the program).
const ARR: [i64; 3] = [5, 50, 105];

fn num(r: &mut Rng, depth: u32) -> Num {
    let leaf = depth == 0 || r.below(4) == 0;
    if leaf {
        return match r.below(4) {
            0 => Num::G,
            1 => Num::K(r.below(5) as i64),
            2 => Num::Bump,
            _ => Num::Next,
        };
    }
    let d = depth - 1;
    let k = r.below(18);
    match k {
        9 => return Num::Five(Box::new(num(r, d))),
        10 => return Num::FiveS(Box::new(num(r, d))),
        11 => return Num::Choose(Box::new(boolean(r, d)), Box::new(num(r, d))),
        12 => return Num::Twice(Box::new(num(r, d))),
        13 => return Num::Over(Box::new(num(r, d))),
        14 => return Num::SubPlus(Box::new(num(r, d)), Box::new(num(r, d))),
        15 => return Num::TailIf(Box::new(boolean(r, d)), Box::new(num(r, d))),
        16 => return Num::TailChain(Box::new(boolean(r, d)), Box::new(boolean(r, d))),
        17 => return Num::TailMatch(Box::new(num(r, d))),
        _ => {}
    }
    if k == 6 {
        let c = Box::new(boolean(r, d));
        return Num::If(c, Box::new(num(r, d)), Box::new(num(r, d)));
    }
    if k == 5 {
        return Num::PlusBump(Box::new(num(r, d)));
    }
    let a = Box::new(num(r, d));
    let b = Box::new(num(r, d));
    match k {
        1 => Num::Sub(a, b),
        2 => Num::Min(a, b),
        3 => Num::AddFn(a, b),
        4 => Num::AddS(a, b),
        7 => Num::Pick(a, b, r.below(2) as usize),
        _ => Num::Add(a, b),
    }
}

fn boolean(r: &mut Rng, depth: u32) -> Bool {
    if depth == 0 || r.below(4) == 0 {
        return match r.below(3) {
            0 => Bool::Yes,
            1 => Bool::Nope,
            _ => Bool::BumpTrue,
        };
    }
    let d = depth - 1;
    match r.below(7) {
        6 => Bool::TailTest(Box::new(boolean(r, d)), Box::new(boolean(r, d))),
        5 => Bool::Both(Box::new(boolean(r, d)), Box::new(boolean(r, d))),
        0 => Bool::Lt(Box::new(num(r, d)), Box::new(num(r, d))),
        1 => Bool::Eq(Box::new(num(r, d)), Box::new(num(r, d))),
        2 => Bool::And(Box::new(boolean(r, d)), Box::new(boolean(r, d))),
        3 => Bool::Or(Box::new(boolean(r, d)), Box::new(boolean(r, d))),
        _ => Bool::Not(Box::new(boolean(r, d))),
    }
}

/// Whether a subroutine call sits where the expression evaluates it only
/// on some paths (a branch of `if`, the right side of `&&`/`||`). OverRust
/// refuses those (E0466: the call is an action), so cases avoid them.
fn sub_in_branch(e: &Num, branch: bool) -> bool {
    match e {
        Num::SubPlus(a, b) => branch || sub_in_branch(a, branch) || sub_in_branch(b, branch),
        Num::G | Num::K(_) | Num::Bump | Num::Next => false,
        Num::If(c, t, f) => {
            bsub_in_branch(c, branch) || sub_in_branch(t, true) || sub_in_branch(f, true)
        }
        Num::Add(a, b)
        | Num::Sub(a, b)
        | Num::Min(a, b)
        | Num::AddFn(a, b)
        | Num::AddS(a, b)
        | Num::Pick(a, b, _) => sub_in_branch(a, branch) || sub_in_branch(b, branch),
        Num::Choose(c, a) | Num::TailIf(c, a) => {
            bsub_in_branch(c, branch) || sub_in_branch(a, branch)
        }
        Num::TailChain(c, d) => bsub_in_branch(c, branch) || bsub_in_branch(d, branch),
        Num::PlusBump(a)
        | Num::Five(a)
        | Num::FiveS(a)
        | Num::Twice(a)
        | Num::Over(a)
        | Num::TailMatch(a) => sub_in_branch(a, branch),
    }
}

fn bsub_in_branch(e: &Bool, branch: bool) -> bool {
    match e {
        Bool::Yes | Bool::Nope | Bool::BumpTrue => false,
        Bool::Lt(a, b) | Bool::Eq(a, b) => sub_in_branch(a, branch) || sub_in_branch(b, branch),
        Bool::And(a, b) | Bool::Or(a, b) => bsub_in_branch(a, branch) || bsub_in_branch(b, true),
        Bool::Both(a, b) | Bool::TailTest(a, b) => {
            bsub_in_branch(a, branch) || bsub_in_branch(b, branch)
        }
        Bool::Not(a) => bsub_in_branch(a, branch),
    }
}

/// Rust's evaluation.
fn eval(e: &Num, g: &mut i64, pure: bool) -> i64 {
    match e {
        Num::G => *g,
        Num::K(k) => *k,
        Num::Bump => {
            *g += i64::from(!pure);
            100
        }
        Num::Next => {
            *g += i64::from(!pure);
            *g + i64::from(pure)
        }
        Num::Five(a) | Num::FiveS(a) => {
            eval(a, g, pure);
            5
        }
        Num::Choose(c, a) => {
            let c = test(c, g, pure);
            let x = eval(a, g, pure);
            if c { x } else { 0 }
        }
        Num::TailIf(c, a) => {
            let c = test(c, g, pure);
            let x = eval(a, g, pure);
            if c {
                *g += i64::from(!pure);
                100
            } else {
                x
            }
        }
        Num::TailChain(c, d) => {
            let c = test(c, g, pure);
            let d = test(d, g, pure);
            if c {
                *g += i64::from(!pure);
                100
            } else if d {
                *g += i64::from(!pure);
                *g + i64::from(pure)
            } else {
                0
            }
        }
        Num::TailMatch(k) => match eval(k, g, pure) {
            100 => {
                *g += i64::from(!pure);
                100
            }
            101 => {
                *g += i64::from(!pure);
                *g + i64::from(pure)
            }
            _ => 0,
        },
        Num::Twice(a) => 2 * eval(a, g, pure),
        Num::Over(a) => {
            let x = eval(a, g, pure);
            ARR.iter().filter(|&&e| e > x).count() as i64
        }
        Num::Add(a, b) | Num::AddFn(a, b) | Num::AddS(a, b) | Num::SubPlus(a, b) => {
            let x = eval(a, g, pure);
            x + eval(b, g, pure)
        }
        Num::Sub(a, b) => {
            let x = eval(a, g, pure);
            x - eval(b, g, pure)
        }
        Num::Min(a, b) => {
            let x = eval(a, g, pure);
            x.min(eval(b, g, pure))
        }
        Num::PlusBump(a) => {
            let x = eval(a, g, pure);
            *g += i64::from(!pure);
            x + 100
        }
        Num::If(c, t, f) => {
            if test(c, g, pure) {
                eval(t, g, pure)
            } else {
                eval(f, g, pure)
            }
        }
        Num::Pick(a, b, i) => {
            let x = eval(a, g, pure);
            let y = eval(b, g, pure);
            if *i == 0 { x } else { y }
        }
    }
}

fn test(e: &Bool, g: &mut i64, pure: bool) -> bool {
    match e {
        Bool::Yes => true,
        Bool::Nope => false,
        Bool::BumpTrue => {
            *g += i64::from(!pure);
            true
        }
        Bool::Lt(a, b) => {
            let x = eval(a, g, pure);
            x < eval(b, g, pure)
        }
        Bool::Eq(a, b) => {
            let x = eval(a, g, pure);
            x == eval(b, g, pure)
        }
        Bool::And(a, b) => test(a, g, pure) && test(b, g, pure),
        Bool::Or(a, b) => test(a, g, pure) || test(b, g, pure),
        Bool::Not(a) => !test(a, g, pure),
        Bool::Both(a, b) => {
            let x = test(a, g, pure);
            let y = test(b, g, pure);
            x && y
        }
        Bool::TailTest(c, d) => {
            let c = test(c, g, pure);
            let d = test(d, g, pure);
            if c {
                *g += i64::from(!pure);
                true
            } else {
                d
            }
        }
    }
}

fn src(e: &Num) -> String {
    match e {
        Num::G => "g".into(),
        Num::K(k) => k.to_string(),
        Num::Bump => "bump()".into(),
        Num::Next => "next()".into(),
        Num::Add(a, b) => format!("({} + {})", src(a), src(b)),
        Num::Sub(a, b) => format!("({} - {})", src(a), src(b)),
        Num::Min(a, b) => format!("min({}, {})", src(a), src(b)),
        Num::AddFn(a, b) => format!("add({}, {})", src(a), src(b)),
        Num::AddS(a, b) => format!("add_s({}, {})", src(a), src(b)),
        Num::PlusBump(a) => format!("plus_bump({})", src(a)),
        Num::If(c, t, f) => format!("(if {} {{ {} }} else {{ {} }})", bsrc(c), src(t), src(f)),
        Num::Pick(a, b, i) => format!("[{}, {}][{i}]", src(a), src(b)),
        Num::Five(a) => format!("five({})", src(a)),
        Num::FiveS(a) => format!("five_s({})", src(a)),
        Num::Choose(c, a) => format!("choose({}, {})", bsrc(c), src(a)),
        Num::Twice(a) => format!("twice({})", src(a)),
        Num::Over(a) => format!("over({})", src(a)),
        Num::SubPlus(a, b) => format!("splus({}, {})", src(a), src(b)),
        Num::TailIf(c, a) => format!("tail_if({}, {})", bsrc(c), src(a)),
        Num::TailChain(c, d) => format!("tail_chain({}, {})", bsrc(c), bsrc(d)),
        Num::TailMatch(k) => format!("tail_match({})", src(k)),
    }
}

fn bsrc(e: &Bool) -> String {
    match e {
        Bool::Yes => "yes".into(),
        Bool::Nope => "nope".into(),
        Bool::BumpTrue => "bump_true()".into(),
        Bool::Lt(a, b) => format!("({} < {})", src(a), src(b)),
        Bool::Eq(a, b) => format!("({} == {})", src(a), src(b)),
        Bool::And(a, b) => format!("({} && {})", bsrc(a), bsrc(b)),
        Bool::Or(a, b) => format!("({} || {})", bsrc(a), bsrc(b)),
        Bool::Not(a) => format!("!{}", bsrc(a)),
        Bool::Both(a, b) => format!("both({}, {})", bsrc(a), bsrc(b)),
        Bool::TailTest(c, d) => format!("tail_bool({}, {})", bsrc(c), bsrc(d)),
    }
}

/// The calls change `g`.
const CALLS: &str = r#"
fn bump() -> Number {
    g += one;
    100
}

fn next() -> Number {
    g += one;
    g
}

fn bump_true() -> Bool {
    g += one;
    yes
}
"#;

/// The same values without changing anything: each call only computes in
/// locals of its own, which stay variables (read twice), so the
/// optimiser's handling of locals is what gets tested.
const PURE_CALLS: &str = r#"
fn bump() -> Number {
    let q = one * 100;
    q + q - q
}

fn next() -> Number {
    let q = g + one;
    q + q - q
}

fn bump_true() -> Bool {
    let q = one > 0;
    q && q
}
"#;

const PRELUDE: &str = r#"
global checks: Number = 0;
global failures: Number = 0;
global ten: Number = 0;
global one: Number = 0;
global yes: Bool = false;
global nope: Bool = true;
global g: Number = 0;
global r: Number = 0;
global b: Bool = false;
global arr: Array<Number> = [];

fn check(ok: Bool, name: String) {
    checks += 1;
    if !ok {
        failures += 1;
        small_message(all_players(), format!("FAIL {}", name));
    }
}

@CALLS@
fn add(a: Number, b: Number) -> Number {
    a + b
}

fn add_s(a: Number, b: Number) -> Number {
    let t = a + b;
    t
}

fn plus_bump(a: Number) -> Number {
    a + bump()
}

fn five(_a: Number) -> Number {
    5
}

fn five_s(_a: Number) -> Number {
    let q = one;
    5 + q - q
}

fn choose(c: Bool, a: Number) -> Number {
    if c { a } else { 0 }
}

fn twice(a: Number) -> Number {
    a + a
}

fn over(a: Number) -> Number {
    arr.filter(|e| e > a).len()
}

fn both(a: Bool, b: Bool) -> Bool {
    a && b
}

fn tail_if(c: Bool, a: Number) -> Number {
    if c { bump() } else { a }
}

fn tail_chain(c: Bool, d: Bool) -> Number {
    if c { bump() } else if d { next() } else { 0 }
}

fn tail_match(k: Number) -> Number {
    match k {
        100 => bump(),
        101 => next(),
        _ => 0,
    }
}

fn tail_bool(c: Bool, d: Bool) -> Bool {
    if c { bump_true() } else { d }
}

#[subroutine(global)]
fn splus(a: Number, b: Number) -> Number {
    a + b
}

rule "Setup" {
    ten = 10;
    one = 1;
    yes = true;
    nope = false;
    arr = [5, 50, 105];
}
"#;

/// One program of `n` cases; returns it and each case's source.
fn program(r: &mut Rng, n: usize, pure: bool) -> (String, Vec<String>) {
    let calls = if pure { PURE_CALLS } else { CALLS };
    let mut text = PRELUDE.replace("@CALLS@", calls);
    text.push_str("rule \"Cases\" {\n    wait(0.1);\n");
    let mut cases = Vec::new();
    for i in 0..n {
        let mut g = 10;
        if r.below(3) == 0 {
            let mut e = boolean(r, 3);
            while bsub_in_branch(&e, false) {
                e = boolean(r, 3);
            }
            let want = test(&e, &mut g, pure);
            let s = bsrc(&e);
            let not = if want { "" } else { "!" };
            text.push_str(&format!(
                "    g = ten;\n    b = {s};\n    check({not}b && g == {g}, \"{i}\");\n"
            ));
            cases.push(s);
        } else {
            let mut e = num(r, 3);
            while sub_in_branch(&e, false) {
                e = num(r, 3);
            }
            let want = eval(&e, &mut g, pure);
            let s = src(&e);
            text.push_str(&format!(
                "    g = ten;\n    r = {s};\n    check(r == {want} && g == {g}, \"{i}\");\n"
            ));
            cases.push(s);
        }
    }
    text.push_str("}\n\n");
    text.push_str(&format!(
        "rule \"Report\" {{\n    wait(0.5);\n    if checks == {n} && failures == 0 {{\n        small_message(all_players(), \"DONE ok\");\n    }}\n}}\n"
    ));
    (text, cases)
}

fn modes() -> Vec<(&'static str, Options)> {
    vec![
        ("optimised", Options::default()),
        (
            "unoptimised",
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
        (
            "--experimental all",
            Options {
                experimental: Experimental::all(),
                ..Options::default()
            },
        ),
        (
            "--goal size",
            Options {
                goal: Goal::Size,
                ..Options::default()
            },
        ),
        (
            "--goal speed",
            Options {
                goal: Goal::Speed,
                ..Options::default()
            },
        ),
        (
            "--goal size --experimental all",
            Options {
                goal: Goal::Size,
                experimental: Experimental::all(),
                ..Options::default()
            },
        ),
    ]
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

fn run_programs(pure: bool) {
    let programs: u64 = std::env::var("EVAL_ORDER_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12);
    let mut failures = Vec::new();
    for seed in 1..=programs {
        let mut r = Rng(0x9E37_79B9_7F4A_7C15 ^ seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
        let (text, cases) = program(&mut r, 25, pure);
        for (label, opts) in modes() {
            let (c, _) = compile_str("cases.ovr", &text, opts);
            let Some(out) = c.output else {
                failures.push(format!(
                    "seed {seed} ({label}): does not compile: {:?}",
                    c.diags.list
                ));
                continue;
            };
            let msgs = messages(&out);
            for m in &msgs {
                if let Some(i) = m.strip_prefix("FAIL ") {
                    let i: usize = i.trim().parse().unwrap_or(usize::MAX);
                    let case = cases.get(i).map_or("?", String::as_str);
                    failures.push(format!("seed {seed} ({label}) case {i}: {case}"));
                }
            }
            if !msgs.iter().any(|m| m == "DONE ok") && !msgs.iter().any(|m| m.starts_with("FAIL")) {
                failures.push(format!("seed {seed} ({label}): did not finish: {msgs:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn random_expressions_evaluate_as_rust_does() {
    run_programs(false);
}

/// Without side effects every mode must agree too: this judges how the
/// optimiser moves and shares the locals of inlined functions.
#[test]
fn random_expressions_without_side_effects() {
    run_programs(true);
}
