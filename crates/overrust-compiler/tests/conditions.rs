//! Rule conditions, tested by generated programs in every compile mode.
//!
//! When a rule with `when` conditions fires depends on the game's
//! scheduling, which no model here predicts. The oracle is the program
//! itself: a driver rule changes globals over time, condition rules count
//! their firings and sum what they see, and a report rule prints the
//! totals. Every compile mode (`common::modes`) must print exactly what the
//! reference build prints: unoptimised, every local in its own variable.
//! A difference is an optimisation or lowering that changed when a
//! condition holds or what a rule saw.
//!
//! `CONDITIONS_PROGRAMS` sets how many programs run (default 1000);
//! `CONDITIONS_SEED=n` runs one and prints it. A failing program is reduced
//! line by line, and conjunct by conjunct, to a small one that differs in
//! the same mode (`CONDITIONS_MINIMIZE=0` skips that).

use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::{Config, simulate};

mod common;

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
    fn small(&mut self) -> i64 {
        self.below(15) as i64 - 5
    }
}

const GLOBALS: usize = 4;
const FUNCS: usize = 3;

struct Gen {
    r: Rng,
    /// False while writing the functions: a function body calls none.
    calls: bool,
}

impl Gen {
    fn global(&mut self) -> String {
        format!("g{}", self.r.below(GLOBALS))
    }

    /// A value a closure may read: a global or a constant.
    fn captured(&mut self) -> String {
        if self.r.below(2) == 0 {
            self.global()
        } else {
            self.konst()
        }
    }

    fn konst(&mut self) -> String {
        let n = self.r.small();
        if n < 0 {
            format!("({n})")
        } else {
            n.to_string()
        }
    }

    fn expr(&mut self, d: u32) -> String {
        if d == 0 {
            return if self.r.below(2) == 0 {
                self.konst()
            } else {
                self.global()
            };
        }
        let d = d - 1;
        match self.r.below(13) {
            0 => self.konst(),
            1 | 2 => self.global(),
            3 => format!("({} + {})", self.expr(d), self.expr(d)),
            4 => format!("({} - {})", self.expr(d), self.expr(d)),
            5 => format!("({} * {})", self.expr(d), self.expr(0)),
            6 => format!("min({}, {})", self.expr(d), self.expr(d)),
            7 => format!("max({}, {})", self.expr(d), self.expr(d)),
            8 => format!("abs({})", self.expr(d)),
            9 => format!(
                "(if {} {{ {} }} else {{ {} }})",
                self.cond(d),
                self.expr(d),
                self.expr(d)
            ),
            10 => match self.r.below(3) {
                0 => "ga.len()".to_string(),
                1 => {
                    let k = self.r.below(3);
                    format!("(if ga.len() > {k} {{ ga[{k}] }} else {{ 0 }})")
                }
                _ => format!("ga.filter(|x| x > {}).len()", self.captured()),
            },
            _ if self.calls => format!("f{}({})", self.r.below(FUNCS), self.expr(d)),
            _ => self.global(),
        }
    }

    fn cond(&mut self, d: u32) -> String {
        if d == 0 {
            return format!("{} < {}", self.global(), self.konst());
        }
        let d = d - 1;
        match self.r.below(9) {
            0 => format!("{} < {}", self.expr(d), self.expr(d)),
            1 => format!("{} == {}", self.expr(d), self.expr(d)),
            2 => format!("{} != {}", self.expr(d), self.expr(d)),
            3 => format!("{} >= {}", self.expr(d), self.expr(d)),
            4 => format!("!({})", self.cond(d)),
            5 => format!("({} && {})", self.cond(d), self.cond(d)),
            6 => format!("({} || {})", self.cond(d), self.cond(d)),
            7 => format!("ga.any(|x| x > {})", self.captured()),
            _ => format!("ga.all(|x| x > {})", self.captured()),
        }
    }

    /// A value kept small, so that sums stay exact.
    fn clamped(&mut self, d: u32) -> String {
        format!("min(max({}, -1000), 1000)", self.expr(d))
    }

    fn funcs(&mut self, out: &mut String) {
        self.calls = false;
        for k in 0..FUNCS {
            let body = match self.r.below(3) {
                0 => format!("x * 2 + {}", self.global()),
                1 => format!("max(x, {}) - 1", self.konst()),
                _ => format!(
                    "(if x > {} {{ x }} else {{ {} }})",
                    self.konst(),
                    self.expr(1)
                ),
            };
            out.push_str(&format!(
                "fn f{k}(x: Number) -> Number {{\n    {body}\n}}\n"
            ));
        }
    }

    fn driver(&mut self, out: &mut String) {
        self.calls = true;
        out.push_str("rule \"Driver\" {\n");
        for _ in 0..2 + self.r.below(9) {
            let w = [0.016, 0.05, 0.1, 0.25, 0.4][self.r.below(5)];
            out.push_str(&format!("    wait({w});\n"));
            for _ in 0..1 + self.r.below(3) {
                let s = match self.r.below(6) {
                    0 | 1 => format!("{} = {};", self.global(), self.clamped(2)),
                    2 => format!("{} += {};", self.global(), self.konst()),
                    3 => format!("ga.push({});", self.clamped(1)),
                    4 => format!("ga = [{}, {}];", self.konst(), self.clamped(1)),
                    _ => format!("{} = {};", self.global(), self.konst()),
                };
                out.push_str(&format!("    {s}\n"));
            }
        }
        out.push_str("}\n");
    }

    fn cond_rule(&mut self, j: usize, out: &mut String) {
        let event = if self.r.below(3) == 0 {
            " on each_player(team: All, player: All)"
        } else {
            ""
        };
        let conds: Vec<String> = (0..1 + self.r.below(3)).map(|_| self.cond(2)).collect();
        out.push_str(&format!(
            "rule \"C{j}\"{event} when {} {{\n",
            conds.join(" && ")
        ));
        out.push_str(&format!("    hits{j} += 1;\n"));
        out.push_str(&format!("    sum{j} += {};\n", self.clamped(2)));
        match self.r.below(4) {
            0 => {
                out.push_str("    wait(0.1, WaitBehavior::AbortWhenFalse);\n");
                out.push_str(&format!("    late{j} += 1;\n"));
            }
            1 => {
                out.push_str("    wait(0.1, WaitBehavior::RestartWhenTrue);\n");
                out.push_str(&format!("    late{j} += {};\n", self.clamped(1)));
            }
            _ => {}
        }
        out.push_str("}\n");
    }
}

/// Program `seed`: globals, functions, the driver, condition rules and
/// the report.
fn program(seed: u64) -> String {
    let mut g = Gen {
        r: Rng(0x2545_F491_4F6C_DD1D ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
        calls: true,
    };
    let rules = 2 + g.r.below(3);
    let mut out = String::new();
    for k in 0..GLOBALS {
        let init = g.r.small();
        out.push_str(&format!("global g{k}: Number = {init};\n"));
    }
    out.push_str("global ga: Array<Number> = [];\n");
    for j in 0..rules {
        out.push_str(&format!(
            "global hits{j}: Number = 0;\nglobal sum{j}: Number = 0;\nglobal late{j}: Number = 0;\n"
        ));
    }
    g.funcs(&mut out);
    g.driver(&mut out);
    for j in 0..rules {
        g.cond_rule(j, &mut out);
    }
    out.push_str("rule \"Report\" {\n    wait(8);\n");
    for j in 0..rules {
        out.push_str(&format!(
            "    small_message(all_players(), format!(\"OBS {j} {{}} {{}} {{}}\", hits{j}, sum{j}, late{j}));\n"
        ));
    }
    out.push_str("}\n");
    out
}

/// What the program prints, or the errors it is rejected with. Programs
/// over the element limit or out of variables are `Ok(None)`: they say
/// nothing about correctness.
fn observe(text: &str, opts: Options) -> Result<Option<Vec<String>>, String> {
    let (c, _) = compile_str("conditions.ovr", text, opts);
    let Some(ow) = c.output else {
        let errs: Vec<String> = c
            .diags
            .list
            .iter()
            .map(|d| format!("{} {}", d.code, d.message))
            .filter(|e| e.starts_with('E'))
            .collect();
        if errs
            .iter()
            .all(|e| e.starts_with("E0500 ") || e.starts_with("E0501 "))
        {
            return Ok(None);
        }
        return Err(errs.join("; "));
    };
    let mut d = Diagnostics::new();
    let p = parse_workshop(&ow, 0, &mut d);
    assert!(!d.has_errors(), "{:?}", d.list);
    Ok(Some(
        simulate(&p, &Config::default())
            .effects
            .iter()
            .filter(|e| overrust_catalog::catalog().action(e.action).ident == "small_message")
            .map(|e| e.args.get(1).map(|a| a.to_string()).unwrap_or_default())
            .filter(|m| m.starts_with("OBS "))
            .collect(),
    ))
}

fn reference() -> Options {
    Options {
        optimize: false,
        isolate_locals: true,
        ..Options::default()
    }
}

/// The first mode whose output differs from the reference, with the
/// difference; `None` when every mode agrees (or the reference is out of
/// elements or variables).
fn differs(text: &str) -> Option<(String, String)> {
    let want = match observe(text, reference()) {
        Ok(Some(w)) => w,
        Ok(None) => return None,
        Err(e) => return Some(("reference".into(), format!("does not compile: {e}"))),
    };
    if want.is_empty() {
        return Some(("reference".into(), "printed nothing".into()));
    }
    for (label, opts) in common::modes() {
        match observe(text, opts) {
            Ok(Some(got)) if got != want => {
                return Some((label, format!("printed {got:?}, reference {want:?}")));
            }
            Err(e) => return Some((label, format!("does not compile: {e}"))),
            _ => {}
        }
    }
    None
}

/// The candidates one step smaller than `text`: each line removed, and
/// each conjunct of each `when` removed.
fn smaller(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for i in 0..lines.len() {
        let mut v = lines.clone();
        v.remove(i);
        out.push(v.join("\n") + "\n");
    }
    for (i, l) in lines.iter().enumerate() {
        let Some((head, rest)) = l.split_once(" when ") else {
            continue;
        };
        let Some(conds) = rest.strip_suffix(" {") else {
            continue;
        };
        let parts: Vec<&str> = conds.split(" && ").collect();
        // Only top-level conjuncts split cleanly; a split inside brackets
        // leaves an unbalanced part, which the reference then rejects.
        for k in 0..parts.len() {
            let mut p = parts.clone();
            p.remove(k);
            let line = if p.is_empty() {
                format!("{head} {{")
            } else {
                format!("{head} when {} {{", p.join(" && "))
            };
            let mut v: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
            v[i] = line;
            out.push(v.join("\n") + "\n");
        }
    }
    out
}

/// Reduces a program that differs in mode `label` to a smaller one that
/// still does, the reference still compiling it.
fn minimize(text: &str, label: &str) -> String {
    let mut cur = text.to_string();
    loop {
        let found = smaller(&cur).into_iter().find(|c| {
            c.len() < cur.len()
                && matches!(differs(c), Some((l, _)) if l == label && l != "reference")
        });
        match found {
            Some(c) => cur = c,
            None => return cur,
        }
    }
}

fn report(seed: u64, text: &str) -> Option<String> {
    let (label, what) = differs(text)?;
    let mut line = format!("seed {seed} ({label}): {what}");
    if label != "reference" && std::env::var("CONDITIONS_MINIMIZE").map_or(true, |v| v != "0") {
        let small = minimize(text, &label);
        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("conditions-seed-{seed}.ovr"));
        std::fs::write(&path, &small).unwrap();
        line.push_str(&format!(
            "\nreduced to {} lines: {}\n{small}",
            small.lines().count(),
            path.display()
        ));
    }
    Some(line)
}

#[test]
fn conditions_agree_in_every_mode() {
    if let Some(seed) = std::env::var("CONDITIONS_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        let text = program(seed);
        println!("{text}");
        if let Some(r) = report(seed, &text) {
            panic!("{r}");
        }
        return;
    }
    let programs: u64 = std::env::var("CONDITIONS_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1000);
    // Every seed runs in parallel; the lowest failing seed is then
    // reported and minimised, as the serial loop did.
    let seeds: Vec<u64> = (1..=programs).collect();
    let found = common::par_map(&seeds, |&seed| differs(&program(seed)));
    let mut bad = Vec::new();
    for (&seed, found) in seeds.iter().zip(found) {
        if let Some((label, what)) = found {
            if bad.is_empty() {
                bad.push(report(seed, &program(seed)).unwrap_or_default());
            } else {
                bad.push(format!("seed {seed} ({label}): {what}"));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} failures:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// The generator is worth something only if conditions actually change:
/// some rules fire, some do not, and the condition-order pass has
/// conditions to reorder.
#[test]
fn conditions_are_exercised() {
    let mut fired = 0;
    let mut silent = 0;
    for seed in 1..=60 {
        let Ok(Some(obs)) = observe(&program(seed), reference()) else {
            continue;
        };
        for o in obs {
            if o.split(' ').nth(2) == Some("0") {
                silent += 1;
            } else {
                fired += 1;
            }
        }
    }
    println!("rules that fired {fired}, rules that never did {silent}");
    assert!(fired > 20 && silent > 5, "fired {fired}, silent {silent}");
}
