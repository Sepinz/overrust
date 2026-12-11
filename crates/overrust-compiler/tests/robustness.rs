//! Robustness: the compiler must never panic, whatever the input.
//!
//! A dependency-free mutation fuzzer: it takes the golden-test sources and
//! repeatedly deletes, duplicates, swaps and inserts fragments, then compiles
//! the result. Any panic fails the test and prints the offending input.
//! The seed is fixed so failures are reproducible; set `FUZZ_ITERS` to run
//! longer (e.g. `FUZZ_ITERS=200000 cargo test --release --test robustness`).

use overrust_compiler::{Options, compile_str};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// xorshift64*: tiny, deterministic, good enough for fuzzing.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

const FRAGMENTS: &[&str] = &[
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    ";",
    ",",
    ":",
    "::",
    "=",
    "==",
    "+=",
    "&&",
    "||",
    "!",
    "-",
    "..",
    "..=",
    "|x|",
    "|e, i|",
    "=>",
    "_",
    "0",
    "1.5",
    "-3",
    "\"s\"",
    "\"{}\"",
    "\"\\\"\"",
    "rule",
    "on",
    "when",
    "fn",
    "let",
    "const",
    "global",
    "player",
    "enum",
    "if",
    "else",
    "while",
    "for",
    "in",
    "loop",
    "break",
    "continue",
    "return",
    "match",
    "step",
    "true",
    "null",
    "mod",
    "settings",
    "#[subroutine]",
    "#[disabled]",
    "#[index(3)]",
    "wait(1)",
    "format!(\"{} {}\", 1)",
    "event_player()",
    "all_players()",
    "Hero::Ana",
    "x",
    "score",
    "kills",
    ".len()",
    ".filter(|p| p.is_alive())",
    "/*",
    "*/",
    "//",
    "\n",
    " ",
    "€",
    "\u{0}",
];

fn mutate(rng: &mut Rng, src: &str) -> String {
    let mut s: Vec<char> = src.chars().collect();
    for _ in 0..1 + rng.below(4) {
        let len = s.len();
        match rng.below(5) {
            0 if len > 0 => {
                let a = rng.below(len);
                let b = (a + 1 + rng.below(16)).min(len);
                s.drain(a..b);
            }
            1 if len > 0 => {
                let a = rng.below(len);
                let b = (a + 1 + rng.below(32)).min(len);
                let chunk: Vec<char> = s[a..b].to_vec();
                let at = rng.below(s.len() + 1);
                s.splice(at..at, chunk);
            }
            2 if len > 1 => {
                let (a, b) = (rng.below(len), rng.below(len));
                s.swap(a, b);
            }
            _ => {
                let frag = FRAGMENTS[rng.below(FRAGMENTS.len())];
                let at = rng.below(len + 1);
                s.splice(at..at, frag.chars());
            }
        }
    }
    s.into_iter().collect()
}

fn corpus() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dirs = [root.join("tests/cases"), root.join("tests/behaviour")];
    let mut out: Vec<String> = dirs
        .iter()
        .flat_map(|d| std::fs::read_dir(d).unwrap().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "ovr"))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    out.sort();
    out
}

fn last_input_path() -> std::path::PathBuf {
    std::env::temp_dir().join("overrust-fuzz-last.ovr")
}

/// Compiled output with the names generated for unnamed rules (`file:line`)
/// masked: formatting moves lines, and with them those names.
fn mask_rule_lines(out: Option<String>, file: &str) -> Option<String> {
    let out = out?;
    let pat = format!("rule(\"{file}:");
    let mut res = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(i) = rest.find(&pat) {
        res.push_str(&rest[..i + pat.len()]);
        rest = rest[i + pat.len()..].trim_start_matches(|c: char| c.is_ascii_digit());
        res.push('N');
    }
    res.push_str(rest);
    Some(res)
}

fn simulate(text: &str) -> overrust_workshop::sim::Outcome {
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    let cfg = overrust_workshop::sim::Config {
        ticks: 120,
        max_actions_per_tick: 5_000,
        ..Default::default()
    };
    overrust_workshop::sim::simulate(&p, &cfg)
}

/// How two runs differ. A run stopped for running too many actions in a
/// tick is compared up to that tick only: optimised code runs fewer.
fn behaviour_difference(
    a: &overrust_workshop::sim::Outcome,
    b: &overrust_workshop::sim::Outcome,
) -> Option<String> {
    use overrust_workshop::sim::Stop;
    let stop_tick = |o: &overrust_workshop::sim::Outcome| o.stop.map_or(u32::MAX, Stop::tick);
    let until = stop_tick(a).min(stop_tick(b));
    let ea: Vec<_> = a.effects.iter().filter(|e| e.tick < until).collect();
    let eb: Vec<_> = b.effects.iter().filter(|e| e.tick < until).collect();
    for (x, y) in ea.iter().zip(&eb) {
        if !x.same(y) {
            return Some(format!(
                "tick {} {} became tick {} {}",
                x.tick,
                x.describe(),
                y.tick,
                y.describe()
            ));
        }
    }
    (ea.len() != eb.len()).then(|| format!("{} effects became {}", ea.len(), eb.len()))
}

fn compiles_without_panic(src: &str) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        // The language server's analysis lowers even trees with syntax
        // errors; its index must stay inside the source.
        let mut sm = overrust_syntax::SourceMap::new();
        let root = sm.add("fuzz.ovr", src);
        let a = overrust_compiler::analyze(&mut sm, root, &overrust_compiler::MemLoader::default());
        let end = sm.file(root).end();
        for r in &a.index.refs {
            assert!(
                r.span.lo <= r.span.hi && r.span.hi <= end,
                "index span {:?} outside the source",
                r.span
            );
            assert!(
                r.decl.is_none_or(|d| d.hi <= end),
                "declaration {:?} outside the source",
                r.decl
            );
        }
        let (c, _) = compile_str("fuzz.ovr", src, Options::default());
        // The Workshop parser reads back exactly what the compiler wrote.
        if let Some(text) = c.output {
            let mut d = overrust_syntax::Diagnostics::new();
            let mut p = overrust_workshop::parse_workshop(&text, 0, &mut d);
            assert!(!d.has_errors(), "Workshop parser: {:?}", d.list);
            p.omit_trailing_end = true;
            let again = overrust_workshop::emit(&p, Default::default());
            assert!(again == text, "Workshop round trip changed the text");
            // The decompiled program compiles, and is no bigger.
            let d = overrust_compiler::decompile::decompile(&p);
            let (c2, _) = compile_str("d.ovr", &d.source, Options::default());
            assert!(
                c2.output.is_some(),
                "decompiled program does not compile: {:?}\n{}",
                c2.diags.list.iter().map(|x| &x.message).collect::<Vec<_>>(),
                d.source
            );
            assert!(
                c2.counts.elements <= c.counts.elements,
                "decompiling grew the program from {} to {} elements",
                c.counts.elements,
                c2.counts.elements
            );
        }
        // Every experimental optimisation, and the portable output.
        let all = Options {
            experimental: overrust_compiler::experimental::Experimental::all(),
            portable: true,
            goal: overrust_compiler::goal::Goal::Speed,
            ..Options::default()
        };
        let size = Options {
            goal: overrust_compiler::goal::Goal::Size,
            ..Options::default()
        };
        let (all_c, _) = compile_str("fuzz.ovr", src, all);
        // The optimised programs behave like the unoptimised one. Not for
        // random values: the simulator draws them from one stream, so
        // dropping an unused `random_*` call shifts every later draw.
        if !src.contains("element_count!") && !src.contains("random") {
            let plain = Options {
                optimize: false,
                ..Options::default()
            };
            if let (Some(a), Some(b), Some(x), Some(z)) = (
                compile_str("fuzz.ovr", src, plain).0.output,
                compile_str("fuzz.ovr", src, Options::default()).0.output,
                all_c.output,
                compile_str("fuzz.ovr", src, size).0.output,
            ) {
                let base = simulate(&a);
                for other in [b, x, z] {
                    if let Some(d) = behaviour_difference(&base, &simulate(&other)) {
                        panic!("optimising changed the behaviour: {d}");
                    }
                }
            }
        }
        // The formatter never produces a different program.
        match overrust_syntax::format::format(src) {
            Ok(out) => {
                let (a, _) = compile_str("fuzz.ovr", src, Options::default());
                let (b, _) = compile_str("fuzz.ovr", &out, Options::default());
                assert_eq!(
                    mask_rule_lines(a.output, "fuzz.ovr"),
                    mask_rule_lines(b.output, "fuzz.ovr"),
                    "formatting changed the program"
                );
            }
            Err(overrust_syntax::format::FormatError::Unstable(e)) => panic!("formatter: {e}"),
            Err(overrust_syntax::format::FormatError::Syntax(_)) => {}
        }
    }))
    .is_ok()
}

#[test]
fn mutated_sources_never_panic() {
    let iters: usize = std::env::var("FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    // `FUZZ_REPLAY=path` checks one saved input, with the panic shown.
    if let Some(path) = std::env::var_os("FUZZ_REPLAY") {
        let src = std::fs::read_to_string(path).expect("FUZZ_REPLAY file");
        assert!(compiles_without_panic(&src), "replayed input failed");
        return;
    }
    let corpus = corpus();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    // Silence the default hook so expected-free runs stay quiet; we report ourselves.
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut failure = None;
    for i in 0..iters {
        let base = &corpus[i % corpus.len()];
        let src = mutate(&mut rng, base);
        // Leave the current input on disk so a hang can be diagnosed.
        let _ = std::fs::write(last_input_path(), &src);
        if !compiles_without_panic(&src) {
            failure = Some(src);
            break;
        }
    }
    std::panic::set_hook(prev);
    if let Some(src) = failure {
        // Re-run with the hook restored to show the panic message.
        let _ = compiles_without_panic(&src);
        panic!("compiler panicked on input:\n-----\n{src}\n-----");
    }
}

#[test]
fn mutated_workshop_text_never_panics() {
    let iters: usize = std::env::var("FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let texts: Vec<String> = corpus()
        .iter()
        .filter_map(|s| compile_str("fuzz.ovr", s, Options::default()).0.output)
        .collect();
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let parse = |t: &str| {
        catch_unwind(AssertUnwindSafe(|| {
            let mut d = overrust_syntax::Diagnostics::new();
            let p = overrust_workshop::parse_workshop(t, 0, &mut d);
            let _ = overrust_workshop::emit(&p, Default::default());
            let _ = overrust_workshop::count::count(&p);
        }))
        .is_ok()
    };
    let mut failure = None;
    for i in 0..iters {
        let t = mutate(&mut rng, &texts[i % texts.len()]);
        if !parse(&t) {
            failure = Some(t);
            break;
        }
    }
    std::panic::set_hook(prev);
    if let Some(t) = failure {
        let _ = parse(&t);
        panic!("Workshop parser panicked on input:\n-----\n{t}\n-----");
    }
}

/// Half-written and broken OverPy (what an editor sends while typing)
/// gets diagnostics, never a panic; what compiles also migrates.
#[test]
fn mutated_overpy_never_panics() {
    let iters: usize = std::env::var("FUZZ_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/overpy");
    let mut corpus: Vec<String> = std::fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "opy"))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    corpus.sort();
    assert!(!corpus.is_empty());
    let run = |src: &str| {
        catch_unwind(AssertUnwindSafe(|| {
            let mut sm = overrust_syntax::SourceMap::new();
            let file = sm.add("main.opy", src);
            let mut d = overrust_syntax::Diagnostics::new();
            let mut load = |_: &Path| Err::<String, String>("no includes".into());
            let p = overrust_compiler::overpy::compile(
                &mut sm,
                file,
                Path::new("main.opy"),
                &mut load,
                &mut d,
            );
            if !d.has_errors() {
                let _ = overrust_workshop::emit(&p, Default::default());
                let _ = overrust_compiler::decompile::decompile(&p);
            }
        }))
        .is_ok()
    };
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut failure = None;
    for i in 0..iters {
        let base = &corpus[i % corpus.len()];
        // Every prefix of a file is what the editor sees while typing it.
        let src = if i % 4 == 0 {
            let cut = rng.below(base.len() + 1);
            base.char_indices()
                .map(|(k, _)| k)
                .chain([base.len()])
                .find(|&k| k >= cut)
                .map_or(base.as_str(), |k| &base[..k])
                .to_string()
        } else {
            mutate(&mut rng, base)
        };
        if !run(&src) {
            failure = Some(src);
            break;
        }
    }
    std::panic::set_hook(prev);
    if let Some(src) = failure {
        let _ = run(&src);
        panic!("OverPy front end panicked on input:\n-----\n{src}\n-----");
    }
}

#[test]
fn pathological_inputs_do_not_crash() {
    let deep_parens = format!(
        "rule {{ let x = {}1{}; }}",
        "(".repeat(5000),
        ")".repeat(5000)
    );
    let deep_blocks = format!("rule {{ {} }}", "if true { ".repeat(3000));
    let deep_unary = format!("rule {{ let x = {}1; }}", "-".repeat(5000));
    let long_chain = format!("rule {{ let x = 1{}; }}", " + 1".repeat(20000));
    let many_rules = "rule { }\n".repeat(5000);
    for (name, src) in [
        ("deep_parens", deep_parens),
        ("deep_blocks", deep_blocks),
        ("deep_unary", deep_unary),
        ("long_chain", long_chain),
        ("many_rules", many_rules),
        ("empty", String::new()),
        // Regression: used to loop forever in match-arm recovery.
        (
            "match arm stray paren",
            "rule { match 1 { 2 => f(a b, 1), _ => g(), } }".into(),
        ),
        ("unterminated string", "rule { let s = \"abc".into()),
        ("unterminated comment", "/* /* */".into()),
        // Regression (FUZZ_ITERS=200000): the analysis lowered a struct
        // assignment with more values than places and indexed past them.
        (
            "struct values past the places",
            "struct Point}struct Zone s:r,r N\nglobal zone:Zone\nglobal last:Point\nfn mid)->t{zone}fn a P{last=mid(".into(),
        ),
        // Regression (FUZZ_ITERS=200000): generic functions whose type
        // arguments were garbled by the fuzzer overflowed the stack.
        (
            "garbled generic functions",
            r##"global out: Number = 0;

fn largest<T>    out = largest::<Number, Boo(a: T, b: T) -> T {
    if a > b { a } else { b }
}

fn zero<T>() -> T {
    0 as T
}

fn plain(x: Number) -> Number {
    x
}

#[subroutine]
fn shared<T>(x: T) -> T {
    x
}

fn takes<T>(f: fn(T) -> Bool) -> Bool {
   lf(1)
}

rule "Errout = largest(1, true);
    out = largest::<Number, Bool>(1, 2);
    out = :<Number>(1);
     et z = zero();
    out = largest([], []).len();
}
"##
                .into(),
        ),
        // The same cause without generics: a default that calls its own
        // function was evaluated before the function was on the stack.
        (
            "a default that calls its function",
            "fn f(x: Number = f()) -> Number { x }\nfn a(x = b()) -> Number { x }\nfn b(y = a()) -> Number { y }\nrule \"R\" { wait(1); }".into(),
        ),
    ] {
        // Run on a big stack only for the generous chain case; the others must
        // be handled by the depth limits.
        let ok = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || compiles_without_panic(&src))
            .unwrap()
            .join()
            .unwrap_or(false);
        assert!(ok, "{name} crashed the compiler");
    }
}
