//! O6 (`--experimental loop-builtins`) against generated typed programs.
//!
//! `serverload_patterns.rs` gives O6 a few loop shapes over a number array
//! and player lists. These programs are made of loops over arrays of every
//! element type the language has (numbers, bools, vectors, heroes, user
//! enums, strings, players and arrays of structs), from every kind of
//! source (global and player arrays, the player lists, `.filter`, `.map`
//! and `.slice` results, array literals, inlined function and subroutine
//! results), in every shape the pass rewrites (filter, map, count, any and
//! all, with and without `break`, negated conditions, conditions reading
//! other globals, player properties and the time), and the near misses it
//! must leave alone or keep correct (another statement in the body, the
//! loop variable read after the loop, the accumulator read in the
//! condition or aliasing the source, the source written in the body,
//! nested loops, a wait, a call or a random value in the body, a map that
//! makes an array, a player or an id, a break in the middle, loops inside
//! `if`, `while` and subroutines, a rule with a counted jump). A driver
//! changes the world under them: bots join, leave, die and change hero,
//! and the globals and arrays the loops read change.
//!
//! Every program is compiled unoptimised (the reference), with
//! `loop-builtins` alone and with every experimental flag; each build must
//! do the same as the reference in every simulated world (`sim::compare`).
//! Each loop site is a rule (or a subroutine) of its own, named after its
//! shape, so the `For` actions the flag removes are counted per shape: the
//! coverage test prints them, fails if the flag changes fewer than 30% of
//! the programs, and fails if it rewrites a near miss it must leave alone.
//!
//! `LOOP_BUILTINS_PROGRAMS` sets how many programs run (default 300);
//! `LOOP_BUILTINS_SEED=n` prints one and runs it.

use std::collections::BTreeMap;

use overrust_compiler::experimental::Experimental;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, Outcome, simulate};

/// The outcome with only the variables the program declares: the
/// compiler's own (`__i`, a pooled subroutine result such as `f_ret`) are
/// scratch shared with other values, and differ between builds.
fn run(p: &Program, cfg: &Config, declared: &[String]) -> Outcome {
    let mut o = simulate(p, cfg);
    o.globals.retain(|(n, _)| declared.contains(n));
    for vars in &mut o.players {
        vars.retain(|(n, _)| declared.contains(n));
    }
    o
}

/// The names of the `global` and `player` variables `text` declares.
fn declared(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let rest = l
                .trim_start()
                .strip_prefix("global ")
                .or_else(|| l.trim_start().strip_prefix("player "))?;
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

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
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len())]
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

/// What the pass may do with a site.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Expect {
    /// A shape it rewrites when it can prove the array's type.
    Either,
    /// A near miss it must leave as a loop.
    Keep,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Num,
    Bool,
    Vec,
    Hero,
    Mode,
    Str,
    Player,
}

const TYS: &[Ty] = &[
    Ty::Num,
    Ty::Bool,
    Ty::Vec,
    Ty::Hero,
    Ty::Mode,
    Ty::Str,
    Ty::Player,
];

impl Ty {
    fn name(self) -> &'static str {
        match self {
            Ty::Num => "num",
            Ty::Bool => "bool",
            Ty::Vec => "vec",
            Ty::Hero => "hero",
            Ty::Mode => "mode",
            Ty::Str => "str",
            Ty::Player => "player",
        }
    }
}

const TEAMS: &[&str] = &["Team::AllTeams", "Team::Team1", "Team::Team2"];
const SIDES: &[&str] = &["Team::Team1", "Team::Team2"];
const HEROES: &[&str] = &[
    "Hero::Ana",
    "Hero::Mercy",
    "Hero::Reinhardt",
    "Hero::Tracer",
];

const HEAD: &str = "\
struct Zone { center: Vector, radius: Number }
enum Mode { Calm, Busy, Wild }
global g0: Number = 1;
global g1: Number = 0;
global g2: Number = 2;
global gb: Bool = false;
global gh: Hero = Hero::Ana;
global gv: Vector = vector(1, 0, 0);
global nums: [Number] = [3, 1, 4, 1, 5, 9, 2, 6];
global flags: [Bool] = [true, false, true, true];
global vecs: [Vector] = [vector(1, 0, 0), vector(0, 2, 0), vector(-3, 0, 1), vector(2, 2, 2)];
global heroes: [Hero] = [Hero::Ana, Hero::Mercy, Hero::Tracer, Hero::Ana];
global modes: [Mode] = [Mode::Calm, Mode::Wild, Mode::Busy];
global names: [String] = [\"ana\", \"bob\", \"cy\"];
global ps: [Player] = [];
global zones: [Zone] = [];
global r_num: [Number] = [];
global r_bool: [Bool] = [];
global r_vec: [Vector] = [];
global r_hero: [Hero] = [];
global r_mode: [Mode] = [];
global r_str: [String] = [];
global r_player: [Player] = [];
global r_any: [Any] = [];
global cnt: Number = 0;
global anyf: Bool = false;
global allf: Bool = true;
global gi: Number = 0;
global calls: Number = 0;
player q_nums: [Number] = [];
player q_ps: [Player] = [];
player q_num: [Number] = [];
player q_bool: [Bool] = [];
player q_vec: [Vector] = [];
player q_hero: [Hero] = [];
player q_mode: [Mode] = [];
player q_str: [String] = [];
player q_player: [Player] = [];
player q_cnt: Number = 0;
player q_any: Bool = false;
player q_all: Bool = true;
player q_j: Number = 0;
fn big_nums() -> [Number] { nums.filter(|y| y > 2) }
fn living(t: Team) -> [Player] { all_living_players(t) }
fn is_big(v: Number) -> Bool { v > g2 }
#[subroutine] fn pick_nums() -> [Number] { nums.slice(0, g2 + 1) }
#[subroutine] fn bump() { calls += 1; }
rule \"setup\" {
    zones.push(Zone { center: vector(1, 0, 0), radius: 3 });
    zones.push(Zone { center: vector(-2, 0, 4), radius: 1 });
    ps = all_players(Team::AllTeams);
}
rule \"pfeed\" on each_player(team: All, player: All) {
    loop {
        q_nums = nums.slice(1, 5);
        q_ps = all_living_players(Team::AllTeams);
        wait(0.45);
    }
}
";

/// Where a site runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Global,
    Player,
}

/// An array to loop over: its expression, a statement that sets it just
/// before the loop (if any), and whether it is a variable that can be
/// indexed.
struct Src {
    expr: String,
    setup: Option<String>,
    var: bool,
}

struct Site {
    /// The shape (`filter`, `any+break`, `keep: wait in body`, ...).
    kind: String,
    ty: Ty,
    /// Where the array of a shape comes from (empty for near misses).
    src: &'static str,
    /// Everything: shape, element type, negation, where it sits.
    label: String,
    expect: Expect,
}

struct Gen {
    r: Rng,
    sites: Vec<Site>,
    items: String,
    rules: String,
}

impl Gen {
    fn src(&mut self, ty: Ty, scope: Scope) -> Src {
        let plain = |e: &str| Src {
            expr: e.to_string(),
            setup: None,
            var: false,
        };
        let var = |e: &str| Src {
            expr: e.to_string(),
            setup: None,
            var: true,
        };
        let t = self.r.pick(TEAMS);
        match ty {
            Ty::Num => match self.r.below(9) {
                0 | 1 => var("nums"),
                2 => plain("[3, g0, 7, g1]"),
                3 => plain("nums.slice(1, 4)"),
                4 => plain("nums.filter(|y| y > 1)"),
                5 => plain("nums.map(|y| y + g0)"),
                6 => plain("big_nums()"),
                7 => Src {
                    expr: "picked".into(),
                    setup: Some("let picked = pick_nums();".into()),
                    var: true,
                },
                _ if scope == Scope::Player => Src {
                    expr: "q_nums".into(),
                    setup: self
                        .r
                        .chance(50)
                        .then(|| "q_nums = nums.slice(0, g2 + 1);".to_string()),
                    var: true,
                },
                _ => plain("nums.sorted(|y| y)"),
            },
            Ty::Bool => match self.r.below(4) {
                0 | 1 => var("flags"),
                2 => plain("[g0 > 1, gb, true]"),
                _ => plain(&format!("all_players({t}).map(|p| is_alive(p))")),
            },
            Ty::Vec => match self.r.below(5) {
                0 | 1 => var("vecs"),
                2 => plain("[gv, vector(g0, 0, 0)]"),
                3 => plain("vecs.slice(0, 3)"),
                _ => plain(&format!("all_players({t}).map(|p| position_of(p))")),
            },
            Ty::Hero => match self.r.below(4) {
                0 | 1 => var("heroes"),
                2 => plain("[Hero::Ana, gh, Hero::Mercy]"),
                _ => plain(&format!("all_players({t}).map(|p| hero_of(p))")),
            },
            Ty::Mode => match self.r.below(3) {
                0 | 1 => var("modes"),
                _ => plain("[Mode::Calm, Mode::Busy]"),
            },
            Ty::Str => match self.r.below(3) {
                0 | 1 => var("names"),
                _ => plain("[\"ana\", \"dee\"]"),
            },
            Ty::Player => match self.r.below(10) {
                0 | 1 => plain(&format!("all_players({t})")),
                2 => plain(&format!("all_living_players({t})")),
                3 => plain(&format!("all_dead_players({t})")),
                4 => var("ps"),
                5 => plain(&format!("all_players({t}).filter(|p| is_alive(p))")),
                6 => plain(&format!("players_on_hero({}, {t})", self.r.pick(HEROES))),
                7 => plain(&format!("living({t})")),
                8 if scope == Scope::Player => Src {
                    expr: "q_ps".into(),
                    setup: self
                        .r
                        .chance(50)
                        .then(|| format!("q_ps = all_players({t});")),
                    var: true,
                },
                _ => plain(&format!("all_players({t}).sorted(|p| slot_of(p))")),
            },
        }
    }

    /// A condition on the element `@`, sometimes reading other globals or
    /// the time.
    fn cond(&mut self, ty: Ty, scope: Scope) -> String {
        let k = self.r.below(5);
        let base = match ty {
            Ty::Num => match self.r.below(8) {
                0 => format!("@ > {k}"),
                1 => "@ % 2 == 0".into(),
                2 => "@ > g0".into(),
                3 => "@ * g2 < 10".into(),
                4 => "@ == g1".into(),
                5 => "@ < total_time_elapsed()".into(),
                6 => "is_big(@)".into(),
                _ => "@ <= number_of_players(Team::AllTeams)".into(),
            },
            Ty::Bool => self
                .r
                .pick(&["@", "@ == gb", "@ && g0 > 1", "@ != (g1 > 0)"])
                .into(),
            Ty::Vec => self
                .r
                .pick(&[
                    "@.x > 0",
                    "distance_between(@, gv) < 3",
                    "@.y == 0",
                    "@ == vector(0, 2, 0)",
                ])
                .into(),
            Ty::Hero => self
                .r
                .pick(&[
                    "@ == Hero::Ana",
                    "@ != gh",
                    "@ == Hero::Mercy || @ == Hero::Tracer",
                    // A lambda: never rewritten, must stay correct.
                    "all_players(Team::AllTeams).any(|p| hero_of(p) == @)",
                ])
                .into(),
            Ty::Mode => self.r.pick(&["@ == Mode::Calm", "@ != Mode::Wild"]).into(),
            Ty::Str => self.r.pick(&["@ == \"ana\"", "@ != \"bob\""]).into(),
            Ty::Player => match self.r.below(10) {
                0 => "is_alive(@)".into(),
                1 => "is_dead(@)".into(),
                2 => "health(@) > 100".into(),
                3 => format!("hero_of(@) == {}", self.r.pick(HEROES)),
                4 => format!("team_of(@) == {}", self.r.pick(SIDES)),
                5 => "slot_of(@) < 2".into(),
                6 => "heroes.contains(hero_of(@))".into(),
                7 if scope == Scope::Player => "@ == event_player()".into(),
                8 if scope == Scope::Player => {
                    "distance_between(position_of(@), position_of(event_player())) < 6".into()
                }
                _ => "distance_between(position_of(@), gv) < 5".into(),
            },
        };
        let base = match self.r.below(10) {
            0 => format!("{base} && g0 > {}", self.r.below(4)),
            1 => format!("{base} || total_time_elapsed() > {}", self.r.below(8)),
            2 if scope == Scope::Player => {
                format!("{base} && is_alive(event_player())")
            }
            _ => base,
        };
        if self.r.chance(35) {
            format!("!({base})")
        } else {
            base
        }
    }

    /// A value made from the element `@`, and its type.
    fn map(&mut self, ty: Ty) -> (Ty, String) {
        let opts: &[(Ty, &str)] = match ty {
            Ty::Num => &[
                (Ty::Num, "@ * 2 + g0"),
                (Ty::Num, "abs(@ - g1)"),
                (Ty::Num, "if @ > 2 { 1 } else { 0 }"),
                (Ty::Num, "min(@, g2)"),
                (Ty::Vec, "vector(@, 0, g0)"),
                (Ty::Bool, "@ > g0"),
            ],
            Ty::Bool => &[
                (Ty::Bool, "!@"),
                (Ty::Bool, "@ == gb"),
                (Ty::Num, "if @ { 1 } else { 0 }"),
            ],
            Ty::Vec => &[
                (Ty::Num, "@.x + @.y"),
                (Ty::Num, "distance_between(@, gv)"),
                (Ty::Vec, "@ + gv"),
                (Ty::Vec, "@ * 2"),
                (Ty::Bool, "@.y > 0"),
            ],
            Ty::Hero => &[
                (Ty::Hero, "@"),
                (Ty::Bool, "@ == Hero::Ana"),
                (Ty::Num, "if @ == gh { 1 } else { 2 }"),
            ],
            Ty::Mode => &[(Ty::Mode, "@"), (Ty::Bool, "@ == Mode::Calm")],
            Ty::Str => &[(Ty::Str, "@"), (Ty::Bool, "@ == \"ana\"")],
            Ty::Player => &[
                (Ty::Player, "@"),
                (Ty::Num, "health(@)"),
                (Ty::Num, "slot_of(@)"),
                (Ty::Vec, "position_of(@)"),
                (Ty::Bool, "is_alive(@)"),
                (Ty::Hero, "hero_of(@)"),
            ],
        };
        let (t, e) = opts[self.r.below(opts.len())];
        (t, e.to_string())
    }

    fn acc(ty: Ty, scope: Scope) -> String {
        match scope {
            Scope::Global => format!("r_{}", ty.name()),
            Scope::Player => format!("q_{}", ty.name()),
        }
    }

    fn counter(&mut self, scope: Scope, which: usize) -> &'static str {
        let player = scope == Scope::Player && self.r.chance(70);
        match (which, player) {
            (0, false) => "cnt",
            (0, true) => "q_cnt",
            (1, false) => "anyf",
            (1, true) => "q_any",
            (_, false) => "allf",
            (_, true) => "q_all",
        }
    }

    /// The loop header over `s`, and how the body names the element.
    fn header(&mut self, s: &Src, scope: Scope, read_after: bool) -> (String, String) {
        if s.var && (read_after || self.r.chance(25)) {
            let (head, i) = if read_after || self.r.chance(30) {
                match scope {
                    Scope::Player if self.r.chance(50) => ("for event_player().q_j", "q_j"),
                    _ => ("for global gi", "gi"),
                }
            } else {
                ("for i", "i")
            };
            let e = &s.expr;
            return (format!("{head} in 0..{e}.len()"), format!("{e}[{i}]"));
        }
        let x = self.r.pick(&["x", "e", "it"]);
        (format!("for {x} in {}", s.expr), x.to_string())
    }

    /// An assignment that may sit between the start value and the loop;
    /// `read` is a Number that reads the target.
    fn between(&mut self, read: &str) -> String {
        match self.r.below(8) {
            0 => format!("    g2 = g0 + {};\n", self.r.below(3) + 1),
            // Reads the target: the start value is no longer just before.
            1 => format!("    g1 = {read};\n"),
            _ => String::new(),
        }
    }

    /// One of the shapes the pass rewrites, over a `ty` array: its kind,
    /// label and the kind of array it loops over.
    fn shape(&mut self, ty: Ty, scope: Scope, out: &mut String) -> (String, String, &'static str) {
        let s = self.src(ty, scope);
        let from = src_kind(&s);
        if let Some(st) = &s.setup {
            out.push_str(&format!("    {st}\n"));
        }
        let read_after = s.var && self.r.chance(10);
        let (head, x) = self.header(&s, scope, read_after);
        let c = self.cond(ty, scope).replace('@', &x);
        let brk = self.r.chance(40);
        let b = if brk { " break;" } else { "" };
        let bk = if brk { "+break" } else { "" };
        // (kind, label, target, a Number that reads it, start, loop)
        let (kind, label, t, read, init, body) = match self.r.below(6) {
            0 => {
                let t = Self::acc(ty, scope);
                (
                    "filter".to_string(),
                    format!("filter {}", ty.name()),
                    t.clone(),
                    format!("{t}.len()"),
                    format!("{t} = [];"),
                    format!("{head} {{ if {c} {{ {t}.push({x}); }} }}"),
                )
            }
            1 | 2 => {
                let (rt, f) = self.map(ty);
                let f = f.replace('@', &x);
                let t = Self::acc(rt, scope);
                (
                    "map".to_string(),
                    format!("map {}->{}", ty.name(), rt.name()),
                    t.clone(),
                    format!("{t}.len()"),
                    format!("{t} = [];"),
                    format!("{head} {{ {t}.push({f}); }}"),
                )
            }
            3 => {
                let t = self.counter(scope, 0);
                (
                    "count".to_string(),
                    format!("count {}", ty.name()),
                    t.to_string(),
                    format!("{t} + 1"),
                    format!("{t} = 0;"),
                    format!("{head} {{ if {c} {{ {t} += 1; }} }}"),
                )
            }
            4 => {
                let t = self.counter(scope, 1);
                (
                    format!("any{bk}"),
                    format!("any{bk} {}", ty.name()),
                    t.to_string(),
                    format!("if {t} {{ 1 }} else {{ 0 }}"),
                    format!("{t} = false;"),
                    format!("{head} {{ if {c} {{ {t} = true;{b} }} }}"),
                )
            }
            _ => {
                let t = self.counter(scope, 2);
                (
                    format!("all{bk}"),
                    format!("all{bk} {}", ty.name()),
                    t.to_string(),
                    format!("if {t} {{ 1 }} else {{ 0 }}"),
                    format!("{t} = true;"),
                    format!("{head} {{ if {c} {{ {t} = false;{b} }} }}"),
                )
            }
        };
        out.push_str(&format!("    {init}\n"));
        out.push_str(&self.between(&read));
        out.push_str(&format!("    {body}\n"));
        let shown = if read_after {
            let i = if head.contains("q_j") { "q_j" } else { "gi" };
            format!("{t}, {i}")
        } else {
            t
        };
        out.push_str(&format!("    @show({shown});\n"));
        let neg = if c.starts_with('!') { " !c" } else { "" };
        let after = if read_after { " var-after" } else { "" };
        (kind, format!("{label}{neg}{after}"), from)
    }

    /// A near miss: its kind, element type, whether it must stay a loop.
    fn near_miss(&mut self, scope: Scope, out: &mut String) -> (String, Ty, Expect) {
        let ty = TYS[self.r.below(TYS.len())];
        let s = self.src(ty, scope);
        if let Some(st) = &s.setup {
            out.push_str(&format!("    {st}\n"));
        }
        let (head, x) = self.header(&s, scope, false);
        let c = self.cond(ty, scope).replace('@', &x);
        let acc = Self::acc(ty, scope);
        let cn = self.counter(scope, 0);
        let (kind, expect, code, shown) = match self.r.below(13) {
            0 => (
                "extra statement",
                Expect::Keep,
                format!("{cn} = 0;\n    {head} {{ if {c} {{ {cn} += 1; g1 += 1; }} }}"),
                format!("{cn}, g1"),
            ),
            1 => (
                "accumulator in condition",
                Expect::Keep,
                if self.r.chance(50) {
                    format!(
                        "{acc} = [];\n    {head} {{ if !{acc}.contains({x}) {{ {acc}.push({x}); }} }}"
                    )
                } else {
                    format!("{cn} = 0;\n    {head} {{ if ({c}) && {cn} < 3 {{ {cn} += 1; }} }}")
                },
                format!("{acc}, {cn}"),
            ),
            2 => {
                let c2 = self.cond(ty, scope).replace('@', "x");
                (
                    "accumulator is source",
                    Expect::Keep,
                    format!(
                        "{acc} = {};\n    if {acc}.len() < 12 {{ for x in {acc} {{ if {c2} {{ {acc}.push(x); }} }} }}",
                        s.expr
                    ),
                    acc.clone(),
                )
            }
            3 => (
                "source written",
                Expect::Keep,
                "if nums.len() < 12 { for x in nums { if x > g0 { nums.push(x - 1); } } }"
                    .to_string(),
                "nums".to_string(),
            ),
            4 => (
                "wait in body",
                Expect::Keep,
                format!("{cn} = 0;\n    {head} {{ if {c} {{ {cn} += 1; }} wait(0.016); }}"),
                cn.to_string(),
            ),
            5 => (
                "call in body",
                Expect::Keep,
                format!("{head} {{ if {c} {{ bump(); }} }}"),
                "calls".to_string(),
            ),
            6 => (
                "random value",
                Expect::Keep,
                if ty == Ty::Num && self.r.chance(50) {
                    format!("{acc} = [];\n    {head} {{ {acc}.push({x} + random_real(0, 1)); }}")
                } else {
                    format!(
                        "{cn} = 0;\n    {head} {{ if ({c}) && random_integer(0, 2) == 1 {{ {cn} += 1; }} }}"
                    )
                },
                format!("{acc}, {cn}"),
            ),
            7 => {
                let (e, what) = match self.r.below(4) {
                    0 => (format!("[{x}, {x}]"), "map to array"),
                    1 => (
                        "closest_player_to(gv, Team::AllTeams)".to_string(),
                        "map to player",
                    ),
                    2 => (
                        "players_in_slot(g1, Team::Team1)".to_string(),
                        "map to player",
                    ),
                    _ => ("last_created_entity()".to_string(), "map to id"),
                };
                (
                    what,
                    Expect::Keep,
                    format!("r_any = [];\n    {head} {{ r_any.push({e}); }}"),
                    "r_any".to_string(),
                )
            }
            8 => (
                "break in the middle",
                Expect::Keep,
                if self.r.chance(50) {
                    format!("{cn} = 0;\n    {head} {{ if {c} {{ break; }} {cn} += 1; }}")
                } else {
                    format!("{cn} = 0;\n    {head} {{ if {c} {{ {cn} += 1; break; }} }}")
                },
                cn.to_string(),
            ),
            9 => (
                "counted jump",
                Expect::Keep,
                format!(
                    "skip_if(g0 < -1000, 1);\n    small_message(all_players(Team::AllTeams), \"not skipped\");\n    {cn} = 0;\n    {head} {{ if {c} {{ {cn} += 1; }} }}"
                ),
                cn.to_string(),
            ),
            10 => (
                "index search",
                Expect::Keep,
                format!(
                    "cnt = -1;\n    for global gi in 0..nums.len() {{ if nums[gi] == {} {{ cnt = gi; break; }} }}",
                    self.r.below(7)
                ),
                "cnt, gi".to_string(),
            ),
            11 => (
                "var after break",
                Expect::Keep,
                format!(
                    "anyf = false;\n    for global gi in 0..nums.len() {{ if nums[gi] > {} {{ anyf = true; break; }} }}",
                    self.r.below(7)
                ),
                "anyf, gi".to_string(),
            ),
            _ => {
                // Nested: the inner loop may become a value, the outer not.
                let inner = self.r.pick(&["nums", "[1, g0, 5]", "nums.slice(0, 3)"]);
                (
                    "nested",
                    Expect::Either,
                    format!(
                        "r_num = [];\n    {head} {{ cnt = 0; for y in {inner} {{ if y > g1 {{ cnt += 1; }} }} r_num.push(cnt); }}"
                    ),
                    "r_num, cnt".to_string(),
                )
            }
        };
        out.push_str(&format!("    {code}\n    @show({shown});\n"));
        let kind = match expect {
            Expect::Keep => format!("keep: {kind}"),
            Expect::Either => kind.to_string(),
        };
        (kind, ty, expect)
    }

    /// A rule (and maybe a subroutine) holding one loop site.
    fn site(&mut self) {
        let k = self.sites.len();
        let player_rule = self.r.chance(35);
        let in_sub = !player_rule && self.r.chance(15);
        let scope = if player_rule {
            Scope::Player
        } else {
            Scope::Global
        };
        let mut body = String::new();
        let (kind, ty, from, label, expect) = if self.r.chance(8) {
            let kind = self.structs(&mut body);
            (
                kind.to_string(),
                Ty::Num,
                "",
                kind.to_string(),
                Expect::Either,
            )
        } else if self.r.chance(65) {
            let ty = TYS[self.r.below(TYS.len())];
            let (kind, label, from) = self.shape(ty, scope, &mut body);
            (kind, ty, from, label, Expect::Either)
        } else {
            let (kind, ty, expect) = self.near_miss(scope, &mut body);
            let label = format!("{kind} {}", ty.name());
            (kind, ty, "", label, expect)
        };
        // Locals are named per site: the reference keeps each `let` in a
        // variable of its name, the optimised builds may move one to a
        // temporary, so two sites' locals of one name would be compared
        // with each other.
        let body = rename_locals(&body, k);
        // Where the site sits: straight in the rule, in an `if` or a
        // `while`, or in a subroutine.
        let (wrapped, place) = match self.r.below(8) {
            0 => (
                format!("    if g0 > 0 || gb {{\n{}    }}\n", indent(&body)),
                " in if",
            ),
            1 => (
                format!(
                    "    let w{k} = 0;\n    while w{k} < 2 {{\n{}        w{k} += 1;\n    }}\n",
                    indent(&body)
                ),
                " in while",
            ),
            _ => (body, ""),
        };
        let place = if in_sub { " in sub" } else { place };
        let who = if player_rule {
            "event_player()"
        } else {
            "all_players(Team::AllTeams)"
        };
        let wrapped = show(&wrapped, who, k);
        let wait = self.r.pick(&["0.2", "0.25", "0.35", "0.5"]);
        let label = format!("{label}{place}");
        let head = if player_rule {
            format!("rule \"s{k} {label}\" on each_player(team: All, player: All) {{\n")
        } else {
            format!("rule \"s{k} {label}\" {{\n")
        };
        if in_sub {
            self.items
                .push_str(&format!("#[subroutine]\nfn s{k}_sub() {{\n{wrapped}}}\n"));
            self.rules.push_str(&format!(
                "{head}    loop {{\n        wait({wait});\n        s{k}_sub();\n    }}\n}}\n"
            ));
        } else {
            self.rules.push_str(&format!(
                "{head}    loop {{\n        wait({wait});\n{}    }}\n}}\n",
                indent(&wrapped)
            ));
        }
        self.sites.push(Site {
            kind,
            ty,
            src: from,
            label,
            expect,
        });
    }

    /// A loop over an array of structs (one Workshop array per field).
    fn structs(&mut self, out: &mut String) -> &'static str {
        match self.r.below(3) {
            0 => {
                out.push_str(&format!(
                    "    r_num = [];\n    for z in zones {{ if z.radius > {} {{ r_num.push(z.radius); }} }}\n    @show(r_num);\n",
                    self.r.below(3)
                ));
                "struct filter"
            }
            1 => {
                out.push_str("    cnt = 0;\n    for z in zones { if z.center.x > g1 { cnt += 1; } }\n    @show(cnt);\n");
                "struct count"
            }
            _ => {
                out.push_str(
                    "    r_vec = [];\n    for z in zones { r_vec.push(z.center); }\n    @show(r_vec);\n",
                );
                "struct map"
            }
        }
    }

    /// The driver: changes the world and the arrays over time.
    fn driver(&mut self) -> String {
        let mut out = String::from("rule \"driver\" {\n");
        for step in 0..10 {
            let s = self.r.below(3);
            let side = self.r.pick(SIDES);
            let h = self.r.pick(HEROES);
            let line = match self.r.below(16) {
                0 | 1 => format!(
                    "create_dummy_bot({h}, {side}, {}, vector({step}, 0, 0), vector(0, 0, 1));",
                    s + 2
                ),
                2 => format!("destroy_dummy_bot({side}, {});", s + 2),
                3 => format!("kill(players_in_slot({s}, {side}), null);"),
                4 => format!("resurrect(players_in_slot({s}, {side}));"),
                5 => format!("start_forcing_player_to_be_hero(players_in_slot({s}, {side}), {h});"),
                6 => format!("g{s} += 1;"),
                7 => "gb = !gb;\n    gv = vector(g0, 0, g1);".into(),
                8 => format!("gh = {h};"),
                9 => "if nums.len() < 14 { nums.push(g0 + 3); }\n    nums[1] = g1 + 2;".into(),
                10 => "nums.remove_at(0);\n    flags[0] = !flags[0];".into(),
                11 => "vecs.push(vector(g0, 0, 1));\n    vecs.remove_at(0);".into(),
                12 => format!("heroes.push(gh);\n    heroes[0] = {h};"),
                13 => "ps = all_living_players(Team::AllTeams);\n    modes.push(Mode::Busy);".into(),
                14 => "zones.push(Zone { center: vector(g0, 0, 0), radius: g1 });\n    zones[0].radius += 1;".into(),
                _ => "names.push(\"dee\");\n    flags.push(gb);".into(),
            };
            out.push_str(&format!(
                "    {line}\n    wait({});\n",
                self.r.pick(&["0.3", "0.5", "0.7", "1"])
            ));
        }
        out.push_str("}\nrule \"mover\" {\n");
        for _ in 0..3 {
            out.push_str(&format!(
                "    wait({});\n    move_player_to_team(players_in_slot({}, {}), {}, {});\n",
                self.r.pick(&["0.4", "0.9", "1.3"]),
                self.r.below(3),
                self.r.pick(SIDES),
                self.r.pick(SIDES),
                self.r.pick(&["-1", "0", "1", "2"])
            ));
        }
        out.push_str("}\n");
        out
    }
}

/// What kind of array a source is, for the coverage report.
fn src_kind(s: &Src) -> &'static str {
    let e = s.expr.as_str();
    if e.starts_with('[') {
        "array literal"
    } else if e.contains(".map(") {
        "`.map` result"
    } else if e.contains(".filter(") {
        "`.filter` result"
    } else if e.contains(".sorted(") {
        "`.sorted` result"
    } else if e.contains(".slice(") {
        "`.slice` result"
    } else if e == "picked" {
        "subroutine result"
    } else if e.contains('(') && !e.starts_with("all_") && !e.starts_with("players_on") {
        "inlined fn result"
    } else if e.contains('(') {
        "built-in player list"
    } else if e.starts_with("q_") && s.setup.is_some() {
        "player var, set just before"
    } else if e.starts_with("q_") {
        "player var, set elsewhere"
    } else if e == "ps" {
        "global, set after init"
    } else {
        "global, initialised"
    }
}

/// The locals the sites declare (`let`, `for` and closure names).
const LOCALS: &[&str] = &["x", "e", "it", "i", "y", "z", "picked"];

/// `code` with each of [`LOCALS`] renamed `name{k}`, except as a field
/// (`v.x`, where `x` is a vector component).
fn rename_locals(code: &str, k: usize) -> String {
    let mut out = String::with_capacity(code.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String, field: bool| {
        out.push_str(word);
        if !field && LOCALS.contains(&word.as_str()) {
            out.push_str(&k.to_string());
        }
        word.clear();
    };
    // The two characters before the current one, and whether the current
    // word follows a `.` that follows a value (not the `..` of a range).
    let (mut p1, mut p2) = (' ', ' ');
    let mut field = false;
    let mut in_str = false;
    for ch in code.chars() {
        if !in_str && (ch.is_ascii_alphanumeric() || ch == '_') {
            if word.is_empty() {
                field = p1 == '.' && (p2.is_ascii_alphanumeric() || matches!(p2, '_' | ')' | ']'));
            }
            word.push(ch);
        } else {
            flush(&mut word, &mut out, field);
            if ch == '"' {
                in_str = !in_str;
            }
            out.push(ch);
        }
        p2 = p1;
        p1 = ch;
    }
    flush(&mut word, &mut out, field);
    out
}

fn indent(s: &str) -> String {
    s.lines().map(|l| format!("    {l}\n")).collect()
}

/// Replaces each `@show(a, b);` with a message of those values.
fn show(code: &str, who: &str, k: usize) -> String {
    code.lines()
        .map(|l| {
            let t = l.trim_start();
            match t.strip_prefix("@show(").and_then(|r| r.strip_suffix(");")) {
                Some(args) => {
                    let pad = &l[..l.len() - t.len()];
                    let holes = vec!["{}"; args.split(',').count()].join(" ");
                    format!("{pad}small_message({who}, format!(\"s{k} {holes}\", {args}));\n")
                }
                None => format!("{l}\n"),
            }
        })
        .collect()
}

struct Generated {
    text: String,
    sites: Vec<Site>,
}

fn program(seed: u64) -> Generated {
    let mut g = Gen {
        r: Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
        sites: Vec::new(),
        items: String::new(),
        rules: String::new(),
    };
    for _ in 0..g.r.below(4) + 3 {
        g.site();
    }
    let driver = g.driver();
    Generated {
        text: format!("{HEAD}{}{driver}{}", g.items, g.rules),
        sites: g.sites,
    }
}

fn build(text: &str, opts: Options) -> Result<Option<Program>, String> {
    let (c, _) = compile_str("typed.ovr", text, opts);
    let Some(ow) = c.output else {
        let errs: Vec<String> = c
            .diags
            .list
            .iter()
            .filter(|d| d.code.starts_with('E'))
            .map(|d| format!("{} {}", d.code, d.message))
            .collect();
        // Over a Workshop limit: nothing to compare.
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
    Ok(Some(p))
}

fn worlds() -> Vec<(String, Config)> {
    let mut w: Vec<(String, Config)> = ScenarioSet::parse("all")
        .expect("scenarios")
        .list()
        .into_iter()
        .map(|s| (s.name.to_string(), s.config(500)))
        .collect();
    w.push((
        "scripted".into(),
        Config {
            ticks: 500,
            scripted: true,
            ..Config::default()
        },
    ));
    w
}

fn loop_builtins() -> Options {
    Options {
        experimental: Experimental {
            loop_builtins: true,
            ..Default::default()
        },
        ..Options::default()
    }
}

fn modes() -> Vec<(&'static str, Options)> {
    vec![
        // The default since v0.9: the conservative form only.
        ("default", Options::default()),
        ("--experimental loop-builtins", loop_builtins()),
        (
            "--experimental all",
            Options {
                experimental: Experimental::all(),
                ..Options::default()
            },
        ),
    ]
}

/// The default build without `loop-builtins`: what the pass changes is
/// measured against this, since the pass is a default (v0.9).
fn without_pass() -> Options {
    Options {
        passes: Passes::default().without("loop-builtins"),
        ..Options::default()
    }
}

fn reference() -> Options {
    Options {
        optimize: false,
        isolate_locals: true,
        ..Options::default()
    }
}

/// The first mode and world in which the program does something else
/// than its reference build.
fn differs(text: &str) -> Option<String> {
    let want = match build(text, reference()) {
        Ok(Some(p)) => p,
        Ok(None) => return None,
        Err(e) => return Some(format!("the reference does not compile: {e}")),
    };
    let worlds = worlds();
    let names = declared(text);
    let expected: Vec<_> = worlds.iter().map(|(_, c)| run(&want, c, &names)).collect();
    if let Some(((name, _), _)) = worlds
        .iter()
        .zip(&expected)
        .find(|(_, o)| o.effects.is_empty())
    {
        return Some(format!("the reference does nothing in world {name}"));
    }
    for (label, opts) in modes() {
        let got = match build(text, opts) {
            Ok(Some(p)) => p,
            Ok(None) => continue,
            Err(e) => return Some(format!("{label}: does not compile: {e}")),
        };
        for ((name, cfg), exp) in worlds.iter().zip(&expected) {
            if let Some(d) = difference(exp, &run(&got, cfg, &names)) {
                return Some(format!("{label}, world {name}: {d}"));
            }
        }
    }
    None
}

fn count() -> u64 {
    std::env::var("LOOP_BUILTINS_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300)
}

fn seed() -> Option<u64> {
    std::env::var("LOOP_BUILTINS_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
}

/// Runs `f` on every seed, spread over the machine's threads.
fn each_seed<T: Send>(seeds: &[u64], f: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let f = &f;
    std::thread::scope(|s| {
        let hs: Vec<_> = seeds
            .chunks(seeds.len().div_ceil(threads).max(1))
            .map(|chunk| s.spawn(move || chunk.iter().map(|&k| f(k)).collect::<Vec<_>>()))
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

#[test]
fn loop_builtins_keep_behaviour_on_typed_programs() {
    if let Some(seed) = seed() {
        let g = program(seed);
        println!("{}", g.text);
        if let Some(d) = differs(&g.text) {
            panic!("seed {seed}: {d}");
        }
        return;
    }
    let seeds: Vec<u64> = (1..=count()).collect();
    let failures: Vec<String> = each_seed(&seeds, |seed| {
        differs(&program(seed).text).map(|d| format!("seed {seed}: {d}"))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(
        failures.is_empty(),
        "{} of {} programs behave differently (rerun one with LOOP_BUILTINS_SEED=n):\n{}",
        failures.len(),
        seeds.len(),
        failures
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The `For` actions of each site's rules: `s{k} ...` and `s{k}_sub`.
fn loops_per_site(workshop: &str, sites: usize) -> Vec<usize> {
    let mut out = vec![0; sites];
    let mut cur: Option<usize> = None;
    for line in workshop.lines() {
        if let Some(name) = line
            .strip_prefix("rule(\"")
            .and_then(|r| r.strip_suffix("\")"))
        {
            cur = name
                .strip_prefix('s')
                .and_then(|r| r.split([' ', '_']).next())
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|&n| n < sites);
        } else if let Some(k) = cur {
            let t = line.trim_start();
            if t.starts_with("For Global Variable(") || t.starts_with("For Player Variable(") {
                out[k] += 1;
            }
        }
    }
    out
}

#[derive(Default)]
struct Tally {
    sites: usize,
    rewritten: usize,
    loops: usize,
    removed: usize,
}

/// Every program compiles, the flag changes enough of them, and never a
/// near miss it must leave alone.
#[test]
fn loop_builtins_typed_coverage() {
    let seeds: Vec<u64> = match seed() {
        Some(s) => vec![s],
        None => (1..=count()).collect(),
    };
    /// A site's rules: `For` actions without the flag, and how many the
    /// flag removed.
    struct Counted {
        kind: String,
        ty: Ty,
        src: &'static str,
        label: String,
        expect: Expect,
        loops: usize,
        removed: usize,
    }
    struct One {
        seed: u64,
        error: Option<String>,
        limit: bool,
        changed: bool,
        changed_default: bool,
        sites: Vec<Counted>,
    }
    let results = each_seed(&seeds, |seed| {
        let g = program(seed);
        let mut one = One {
            seed,
            error: None,
            limit: false,
            changed: false,
            changed_default: false,
            sites: Vec::new(),
        };
        match build(&g.text, reference()) {
            Err(e) => {
                one.error = Some(e);
                return one;
            }
            Ok(None) => {
                one.limit = true;
                return one;
            }
            Ok(Some(_)) => {}
        }
        let off = compile_str("p.ovr", &g.text, without_pass()).0.output;
        let dflt = compile_str("p.ovr", &g.text, Options::default()).0.output;
        let on = compile_str("p.ovr", &g.text, loop_builtins()).0.output;
        let (Some(off), Some(dflt), Some(on)) = (off, dflt, on) else {
            one.limit = true;
            return one;
        };
        one.changed = off != on;
        one.changed_default = off != dflt;
        let before = loops_per_site(&off, g.sites.len());
        let after = loops_per_site(&on, g.sites.len());
        one.sites = g
            .sites
            .into_iter()
            .zip(before.iter().zip(&after))
            .map(|(s, (&b, &a))| Counted {
                kind: s.kind,
                ty: s.ty,
                src: s.src,
                label: s.label,
                expect: s.expect,
                loops: b,
                removed: b.saturating_sub(a),
            })
            .collect();
        one
    });

    let errors: Vec<String> = results
        .iter()
        .filter_map(|o| o.error.as_ref().map(|e| format!("seed {}: {e}", o.seed)))
        .collect();
    let limits = results.iter().filter(|o| o.limit).count();
    let compiled = results.len() - errors.len() - limits;
    let changed = results.iter().filter(|o| o.changed).count();
    let changed_default = results.iter().filter(|o| o.changed_default).count();

    let mut by_kind: BTreeMap<String, Tally> = BTreeMap::new();
    let mut by_ty: BTreeMap<String, Tally> = BTreeMap::new();
    let mut by_src: BTreeMap<String, Tally> = BTreeMap::new();
    let mut by_label: BTreeMap<String, Tally> = BTreeMap::new();
    let mut wrong: Vec<String> = Vec::new();
    for o in &results {
        for s in &o.sites {
            let mut keys = vec![
                (&mut by_kind, s.kind.clone()),
                (&mut by_label, s.label.clone()),
            ];
            if !s.src.is_empty() {
                keys.push((&mut by_ty, s.ty.name().to_string()));
                keys.push((&mut by_src, s.src.to_string()));
            }
            for (map, key) in keys {
                let t = map.entry(key).or_default();
                t.sites += 1;
                t.loops += s.loops;
                t.removed += s.removed;
                t.rewritten += usize::from(s.removed > 0);
            }
            if s.expect == Expect::Keep && s.removed > 0 {
                wrong.push(format!("seed {}: `{}` was rewritten", o.seed, s.label));
            }
        }
    }
    let table = |title: &str, m: &BTreeMap<String, Tally>| {
        let mut s = format!("{title}: sites rewritten / sites (For loops removed / For loops)\n");
        for (k, t) in m {
            s.push_str(&format!(
                "  {k:<44} {:>5} / {:<5} ({} / {})\n",
                t.rewritten, t.sites, t.removed, t.loops
            ));
        }
        s
    };
    let mut report = format!(
        "{} programs: {compiled} compiled, {} do not, {limits} over a limit; --experimental loop-builtins changed {changed} ({}%), the default form {changed_default} ({}%)\n",
        results.len(),
        errors.len(),
        changed * 100 / compiled.max(1),
        changed_default * 100 / compiled.max(1)
    );
    report.push_str(&table("by shape", &by_kind));
    report.push_str(&table("rewritable shapes by element type", &by_ty));
    report.push_str(&table("rewritable shapes by array source", &by_src));
    if std::env::var("LOOP_BUILTINS_DETAIL").is_ok() {
        report.push_str(&table("by label", &by_label));
    }
    println!("{report}");

    assert!(
        errors.is_empty(),
        "the generator wrote {} programs that do not compile:\n{}",
        errors.len(),
        errors
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        wrong.is_empty(),
        "near misses rewritten:\n{}",
        wrong
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    if seeds.len() >= 50 {
        assert!(
            limits * 10 <= results.len(),
            "too many programs over a limit"
        );
        assert!(
            changed * 10 >= compiled * 3,
            "loop-builtins changed only {changed} of {compiled} programs\n{report}"
        );
        for shape in [
            "filter",
            "map",
            "count",
            "any",
            "any+break",
            "all",
            "all+break",
        ] {
            assert!(
                by_kind.get(shape).is_some_and(|t| t.rewritten > 0),
                "no `{shape}` loop was rewritten\n{report}"
            );
        }
    }
}
