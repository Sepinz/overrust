//! Random programs for the passes that move code between bodies under
//! `--goal size` (M3-a): `inline-subs`, which writes a subroutine called
//! once in place of its call, and F2, which makes a function called twice
//! or more a subroutine. Each program is compiled with and without them
//! and both builds run in the simulator, in the scripted world and in each
//! scenario: they must act alike.
//!
//! The generators aim at what moving code changes: `Abort` and `Abort If`
//! under nested `If`, chains of `Else If` and `Else` (a subroutine returns
//! where a rule would end), loops with and without them, `Loop` and `Loop
//! If` (which restart the subroutine), `Break` and `Continue` outside a
//! loop of the body, waits that test the rule's conditions, the condition
//! actions, a subroutine that calls another, counted jumps in the body and
//! in the caller over the call, `return`, and the control actions written
//! in the source (`abort()`, `abort_if()`, `skip_if()` in a function, in
//! the rule over a call or in a function the call is inlined from,
//! `r#break()` in a function's own loop or the caller's), functions
//! that wait while another rule calls them, and a function called from
//! player rules and a `left` rule, maybe under a `skip_if()` over its
//! calls (its `_left` copy is a subroutine of its own; the `bots` world
//! runs the `left` rule). Every path leaves a trace in
//! an array the program shows, so a path that runs a statement it should
//! not, or skips one, shows.
//!
//! `SUBS_RANDOM_PROGRAMS` sets the number of programs of each kind
//! (default 40); `SUBS_RANDOM_SEED` runs one seed and prints its program.

use overrust_compiler::goal::Goal;
use overrust_compiler::{Options, compile_program, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, simulate};
use std::fmt::Write as _;

/// Small deterministic generator (xorshift), so failures reproduce.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

fn seeds() -> Vec<u64> {
    if let Some(s) = std::env::var("SUBS_RANDOM_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return vec![s];
    }
    let n = std::env::var("SUBS_RANDOM_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(40u64);
    (1..=n).collect()
}

fn program(text: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(text, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{text}", d.list);
    p
}

/// The worlds both builds run in: the scripted one and each scenario, the
/// one where a dummy bot leaves (which fires `left` rules) included.
fn worlds() -> Vec<(String, Config)> {
    let mut w: Vec<(String, Config)> = ScenarioSet::parse("skirmish,duel,full,brawl,bots")
        .expect("scenarios")
        .list()
        .into_iter()
        .map(|s| (s.name.to_string(), s.config(400)))
        .collect();
    w.push((
        "scripted".into(),
        Config {
            ticks: 400,
            scripted: true,
            ..Config::default()
        },
    ));
    w
}

/// Both programs act alike in every world; the first difference if not.
fn differs(a: &Program, b: &Program) -> Option<String> {
    for (name, cfg) in worlds() {
        let (x, y) = (simulate(a, &cfg), simulate(b, &cfg));
        if let Some(d) = difference(&x, &y) {
            return Some(format!("world {name}: {d}"));
        }
    }
    None
}

fn size() -> Options {
    Options {
        goal: Goal::Size,
        ..Options::default()
    }
}

fn unoptimised() -> Options {
    Options {
        optimize: false,
        ..Options::default()
    }
}

// ---- Workshop text: a subroutine called once (`inline-subs`)

/// Conditions over the globals the caller sets.
const CONDS: &[&str] = &[
    "Global.a == 1",
    "Global.b == 2",
    "Global.b != 0",
    "Global.c > 0",
    "Count Of(Global.t) > 6",
];

struct Gen {
    rng: Rng,
    /// The next mark a statement appends to the trace.
    mark: u32,
    /// The body calls subroutine `u`.
    nested: bool,
}

impl Gen {
    fn cond(&mut self) -> &'static str {
        CONDS[self.rng.below(CONDS.len())]
    }

    fn trace(&mut self, out: &mut String) {
        self.mark += 1;
        let _ = write!(
            out,
            "Modify Global Variable(t, Append To Array, {}); ",
            self.mark
        );
    }

    /// A block of Workshop actions; `in_loop` keeps `Abort` out of loops
    /// only sometimes (a loop with one keeps the subroutine).
    fn block(&mut self, depth: u32, out: &mut String) {
        let n = 1 + self.rng.below(4);
        for _ in 0..n {
            self.stmt(depth, out);
        }
    }

    /// `If`, a chain of up to three `Else If`s, maybe an `Else`.
    fn branch(&mut self, depth: u32, out: &mut String) {
        let c = self.cond();
        let _ = write!(out, "If({c}); ");
        self.block(depth + 1, out);
        while self.rng.chance(40) && out.matches("Else If").count() < 6 {
            let c = self.cond();
            let _ = write!(out, "Else If({c}); ");
            self.block(depth + 1, out);
        }
        if self.rng.chance(60) {
            out.push_str("Else; ");
            self.block(depth + 1, out);
        }
        out.push_str("End; ");
    }

    /// A loop of the body: three runs at most.
    fn body_loop(&mut self, out: &mut String) {
        out.push_str("Global.w = 0; While(Global.w < 3); Global.w += 1; ");
        self.trace(out);
        if self.rng.chance(20) {
            let c = self.cond();
            let _ = write!(out, "Abort If({c}); ");
        }
        if self.rng.chance(30) {
            let c = self.cond();
            let _ = write!(out, "If({c}); Break; End; ");
        }
        out.push_str("End; ");
    }

    /// What refers to the subroutine itself or to the calling rule
    /// (`crate::control`): the subroutine stays.
    fn refers_to_the_call(&mut self, out: &mut String) {
        self.trace(out);
        let c = self.cond();
        let _ = match self.rng.below(7) {
            // Restarts the subroutine, once (the caller resets `l`).
            0 => write!(out, "Global.l += 1; Loop If(Global.l < 2); "),
            1 => write!(out, "Global.l += 1; If(Global.l < 2); Loop; End; "),
            2 => write!(out, "Wait(0.016, Abort When False); "),
            3 => write!(out, "Wait(0.016, Restart When True); "),
            4 => write!(
                out,
                "Abort If Condition Is False; Loop If Condition Is False; "
            ),
            // Outside a loop of the body: the caller's `For`.
            5 => write!(out, "If({c}); Break; End; "),
            _ => write!(out, "If({c}); Continue; End; "),
        };
    }

    fn stmt(&mut self, depth: u32, out: &mut String) {
        let k = if depth >= 3 { 3 } else { self.rng.below(12) };
        match k {
            0..=3 => self.trace(out),
            4 => self.branch(depth, out),
            5 => {
                self.trace(out);
                out.push_str("Abort; ");
            }
            6 => {
                let c = self.cond();
                let _ = write!(out, "Abort If({c}); ");
            }
            7 => self.body_loop(out),
            8 => out.push_str("Wait(0.016, Ignore Condition); "),
            9 => {
                let c = self.cond();
                let _ = write!(out, "Skip If({c}, 1); ");
                self.trace(out);
            }
            10 if self.rng.chance(40) => self.refers_to_the_call(out),
            _ => {
                // A subroutine of its own, called once from here.
                if !self.nested && depth == 0 {
                    self.nested = true;
                    out.push_str("Call Subroutine(u); ");
                } else {
                    self.trace(out);
                }
            }
        }
    }
}

/// A program whose subroutine `s` is called once, in a loop of the caller
/// that sets the globals its conditions read; `s` may call `u`, called
/// from nowhere else, and the caller may jump over the call.
fn workshop_program(seed: u64) -> String {
    let mut g = Gen {
        rng: Rng::new(seed),
        mark: 0,
        nested: false,
    };
    let mut body = String::new();
    g.block(0, &mut body);
    let mut inner = String::new();
    g.nested = true;
    g.block(1, &mut inner);
    let after = if g.rng.chance(50) {
        "Modify Global Variable(t, Append To Array, 1000); "
    } else {
        ""
    };
    // A counted jump of the caller: over the call, onto it, or past it and
    // what follows.
    let jump = match g.rng.below(10) {
        0 => "Skip If(Global.a == 1, 1); ",
        1 => "Skip If(Global.b == 2, 0); ",
        2 if !after.is_empty() => "Skip If(Global.c > 0, 2); ",
        _ => "",
    };
    format!(
        "variables {{ global: 0: a 1: b 2: c 3: t 4: w 5: i 6: l }}\nsubroutines {{ 0: s 1: u }}\n\
         rule(\"r\") {{ event {{ Ongoing - Global; }} actions {{ Wait(0.1, Ignore Condition); Global.t = Empty Array; \
         For Global Variable(i, 0, 8, 1); Global.a = Global.i % 2; Global.b = Global.i % 3; Global.c = Global.i % 4 - 1; \
         Global.l = 0; {jump}Call Subroutine(s); {after}Small Message(All Players(All Teams), Custom String(\"{{0}} {{1}}\", Global.i, Global.t)); End; \
         Small Message(All Players(All Teams), Custom String(\"done {{0}}\", Count Of(Global.t))); }} }}\n\
         rule(\"s\") {{ event {{ Subroutine; s; }} actions {{ {body}}} }}\n\
         rule(\"u\") {{ event {{ Subroutine; u; }} actions {{ {inner}Modify Global Variable(t, Append To Array, 2000); }} }}\n"
    )
}

#[test]
fn a_subroutine_written_in_place_of_its_call_acts_as_it_did() {
    let mut inlined = 0;
    let mut runs = 0;
    for seed in seeds() {
        let text = workshop_program(seed);
        if std::env::var("SUBS_RANDOM_SEED").is_ok() {
            println!("{text}");
        }
        let prog = program(&text);
        let reference = compile_program(prog.clone(), unoptimised())
            .output
            .expect("compiles");
        let reference = program(&reference);
        let opts = size();
        let out = compile_program(prog.clone(), opts)
            .output
            .expect("compiles");
        inlined += usize::from(!out.contains("rule(\"s\")"));
        runs += 1;
        if let Some(d) = differs(&reference, &program(&out)) {
            panic!("seed {seed}: {d}\n--- program\n{text}\n--- compiled\n{out}");
        }
    }
    // The generator must reach the pass: most bodies can be inlined.
    if std::env::var("SUBS_RANDOM_SEED").is_err() {
        assert!(
            inlined * 3 >= runs,
            "only {inlined} of {runs} builds inlined"
        );
    }
}

// ---- OverRust: functions called twice or more (F2)

struct Fns {
    rng: Rng,
    mark: u32,
    /// `helper(k)` may be called (not inside `helper`).
    helper: bool,
}

const OVR_CONDS: &[&str] = &["k > 1", "a == 1", "log.len() > 5", "k == 2", "a != 0"];

impl Fns {
    fn cond(&mut self) -> &'static str {
        OVR_CONDS[self.rng.below(OVR_CONDS.len())]
    }

    fn trace(&mut self, out: &mut String) {
        self.mark += 1;
        let _ = write!(out, "log.push({}); ", self.mark);
    }

    fn block(&mut self, depth: u32, out: &mut String, raw: bool) {
        for _ in 0..1 + self.rng.below(4) {
            self.stmt(depth, out, raw);
        }
    }

    /// `if`, maybe with an `else`.
    fn branch(&mut self, depth: u32, out: &mut String, raw: bool) {
        let c = self.cond();
        let _ = write!(out, "if {c} {{ ");
        self.block(depth + 1, out, raw);
        out.push_str("} ");
        if self.rng.chance(50) {
            out.push_str("else { ");
            self.block(depth + 1, out, raw);
            out.push_str("} ");
        }
    }

    /// A control action written in the source.
    fn raw_control(&mut self, out: &mut String) {
        let c = self.cond();
        match self.rng.below(3) {
            0 => {
                let _ = write!(out, "if {c} {{ abort(); }} ");
            }
            1 => {
                let _ = write!(out, "abort_if({c}); ");
            }
            _ => {
                let _ = write!(out, "skip_if({c}, 1); ");
                self.trace(out);
            }
        }
    }

    /// A statement of a function body; `raw`: control actions written in
    /// the source may appear.
    fn stmt(&mut self, depth: u32, out: &mut String, raw: bool) {
        let k = if depth >= 3 { 0 } else { self.rng.below(10) };
        match k {
            0..=3 => self.trace(out),
            4 => self.branch(depth, out, raw),
            5 => {
                let c = self.cond();
                let _ = write!(out, "if {c} {{ ");
                self.trace(out);
                out.push_str("return; } ");
            }
            6 if raw => self.raw_control(out),
            7 => {
                // The function's own loop, with a `break` of its own.
                let c = self.cond();
                let _ = write!(
                    out,
                    "let mut i = 0; while i < 3 {{ i += 1; if {c} {{ r#break(); }} "
                );
                self.trace(out);
                out.push_str("} ");
            }
            8 if self.helper => out.push_str("helper(k); "),
            // A wait: rule "B" calls the same functions meanwhile.
            9 if self.rng.chance(30) => {
                out.push_str("wait(0.016); ");
                self.trace(out);
            }
            _ => self.trace(out),
        }
    }
}

/// Three functions called two or three times each from a rule, a helper
/// they may call, and a rule that works every tick.
fn ovr_program(seed: u64) -> String {
    let mut g = Fns {
        rng: Rng::new(seed),
        mark: 0,
        helper: false,
    };
    let mut src = String::from(
        "global a: Number = 0;\nglobal log: Array<Number> = [];\nglobal busy: Number = 0;\n\
         rule \"busy\" { while true { busy += 1; busy = busy * 2 % 97; busy += 3; busy = busy * 5 % 89; \
         busy += 7; busy = busy * 3 % 83; busy += 5; busy = busy * 7 % 79; busy += 2; busy = busy * 4 % 73; wait(0.016); } }\n",
    );
    let raws = ovr_functions(&mut g, &mut src);
    ovr_rule_a(&mut g, &mut src, raws);
    // Another rule calling the functions at the same time: where one
    // waits, the other's arguments must not take its parameters' place.
    let _ = writeln!(
        src,
        "rule \"B\" {{\n    wait(0.1);\n    f{}(7);\n    f{}(8);\n    small_message(all_players(), format!(\"B {{}}\", log));\n}}",
        g.rng.below(3),
        g.rng.below(3)
    );
    if g.rng.chance(35) {
        ovr_left(&mut g, &mut src);
    }
    src
}

/// `helper`, `f0` to `f2` and `g`; for each `f`, whether it (or the
/// helper) has control actions written in the source.
fn ovr_functions(g: &mut Fns, src: &mut String) -> [bool; 3] {
    let mut helper = String::new();
    let raw = g.rng.chance(30);
    g.block(2, &mut helper, raw);
    let _ = writeln!(src, "fn helper(k: Number) {{ {helper}}}");
    g.helper = true;
    let mut raws = [raw; 3];
    for (f, r) in raws.iter_mut().enumerate() {
        let mut body = String::new();
        let raw = g.rng.chance(25);
        *r |= raw;
        g.block(0, &mut body, raw);
        // Enough of its own that a subroutine saves elements.
        let shown = "small_message(all_players(), format!(\"{} {}\", k, log.len())); \
             small_message(all_players(), format!(\"{} {}\", k * 2, a));";
        let _ = writeln!(src, "fn f{f}(k: Number) {{ {shown} {body}}}");
    }
    // A function with a counted jump of its own that calls `f0`: inlined
    // into the rule, the jump counts the actions of `f0`'s copy.
    let _ = writeln!(
        src,
        "fn g(k: Number) {{ skip_if(a == 1, {}); f0(k); log.push(900); }}",
        1 + g.rng.below(2)
    );
    raws
}

/// Rule `A`: seven calls of the `f`s, maybe a counted jump of its own
/// over one, a call of `g`, calls in a loop of its own.
fn ovr_rule_a(g: &mut Fns, src: &mut String, raws: [bool; 3]) {
    // A counted jump makes the whole rule keep its actions as written, so
    // one program in five has one of its own (`jumps`), and one in five
    // calls `g`.
    let (jumps, calls_g) = match g.rng.below(5) {
        0 => (true, false),
        1 => (false, true),
        _ => (false, false),
    };
    let jump_at = g.rng.below(7);
    src.push_str("rule \"A\" {\n    wait(0.1);\n");
    for step in 0..7 {
        let f = g.rng.below(3);
        let jump = match (jumps && step == jump_at, g.rng.below(2)) {
            // The rule's own counted jump, over the call.
            (true, 0) => "skip_if(a == 1, 1);\n    ",
            (true, _) => "skip_if(a != 1, 2);\n    ",
            _ => "",
        };
        let _ = writeln!(
            src,
            "    a = {};\n    {jump}f{f}({});",
            step % 2,
            1 + g.rng.below(3)
        );
        if calls_g && step == jump_at {
            let _ = writeln!(src, "    g({});", 1 + g.rng.below(3));
        }
        if g.rng.chance(10) && !raws[f] {
            // A call in a loop of the caller, with its `break` or
            // `continue` there (not of a function with a counted jump:
            // E0487).
            let _ = writeln!(
                src,
                "    let mut j = 0;\n    while j < 2 {{ j += 1; f{f}(j); if a == 1 {{ r#continue(); }} log.push(500); }}"
            );
        }
    }
    src.push_str("    small_message(all_players(), format!(\"{}\", log));\n}\n");
}

/// A function `fl` that only a player rule and a `left` rule call, twice
/// each: it keeps its locals on the player, so the `left` rule's calls
/// run a copy of their own (`fl_left`), a subroutine with callers of its
/// own. Half of those `left` rules have a counted jump over the calls. A
/// dummy bot leaves after a second.
fn ovr_left(g: &mut Fns, src: &mut String) {
    let mut body = String::new();
    g.block(0, &mut body, false);
    let _ = writeln!(
        src,
        "fn fl(k: Number) {{ small_message(all_players(), format!(\"fl {{}} {{}}\", k, log.len())); \
         small_message(all_players(), format!(\"fl {{}} {{}}\", k * 2, a)); {body}}}"
    );
    src.push_str(
        "rule \"Bot\" { create_dummy_bot(Hero::Ana, Team::Team2, 5, vector(0, 0, 0), vector(0, 0, 1)); \
         wait(1); destroy_dummy_bot(Team::Team2, 5); }\n\
         rule \"P\" on each_player(team: All, player: All) { wait(0.2); fl(slot_of(event_player())); fl(40); }\n",
    );
    let jump = if g.rng.chance(50) {
        format!(
            "skip_if(a == {}, {});\n    ",
            g.rng.below(2),
            1 + g.rng.below(2)
        )
    } else {
        String::new()
    };
    let _ = writeln!(
        src,
        "rule \"L\" on left(team: All, player: All) {{\n    {jump}fl(30);\n    fl(31);\n    \
         small_message(all_players(), format!(\"L {{}}\", log));\n}}"
    );
}

#[test]
fn functions_made_subroutines_act_as_their_copies_did() {
    let (mut made, mut left, mut n) = (0, 0, 0);
    for seed in seeds() {
        let src = ovr_program(seed);
        if std::env::var("SUBS_RANDOM_SEED").is_ok() {
            println!("{src}");
        }
        let compile = |opts: Options| {
            let (c, _) = compile_str("t.ovr", &src, opts);
            c.output
                .unwrap_or_else(|| panic!("seed {seed}: {:?}\n{src}", c.diags.list))
        };
        let reference = program(&compile(unoptimised()));
        let out = compile(size());
        made += usize::from((0..3).any(|f| out.contains(&format!("rule(\"f{f}\")"))));
        left += usize::from(out.contains("rule(\"fl_left\")"));
        n += 1;
        if let Some(d) = differs(&reference, &program(&out)) {
            panic!("seed {seed}: {d}\n--- program\n{src}\n--- compiled\n{out}");
        }
    }
    // The generator must reach the pass.
    if std::env::var("SUBS_RANDOM_SEED").is_err() {
        assert!(
            made * 4 >= n,
            "only {made} of {n} programs had a function made a subroutine"
        );
        assert!(left > 0, "no program had a copy for a `left` rule made");
    }
}
