//! v0.9's server-load passes against generated programs made of the
//! patterns they rewrite.
//!
//! The differential tests rarely produce a `Filtered Array` of players, a
//! loop that builds an array or an `Each Player` rule with a hero
//! condition. These programs are made of nothing else, mixed with the
//! near misses that must be left alone (a different predicate, a wait in
//! the loop, a random operand, an action that is not idempotent), and with
//! a driver that changes the world under them: bots join, leave, die and
//! change hero.
//!
//! Every program is compiled unoptimised (the reference) and with each
//! experimental flag on its own and all together; each build must do the
//! same as the reference in every simulated world (`sim::compare`): the
//! same actions on the game with the same arguments at the same tick, and
//! the same final variables.
//!
//! `SERVERLOAD_PROGRAMS` sets how many programs run (default 300);
//! `SERVERLOAD_SEED=n` runs one and prints it.

use overrust_compiler::experimental::{Experimental, FLAGS};
use overrust_compiler::goal::Goal;
use overrust_compiler::passes::Passes;
use overrust_compiler::{Options, compile_str};
use overrust_syntax::Diagnostics;
use overrust_workshop::ir::Program;
use overrust_workshop::parse_workshop;
use overrust_workshop::sim::compare::difference;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Config, Outcome, simulate};

/// The outcome without the compiler's own locals (`__i`, `__iter`, ...):
/// builds may keep them in different variables, and their final values
/// are not behaviour.
fn run(p: &Program, cfg: &Config) -> Outcome {
    let mut o = simulate(p, cfg);
    o.globals.retain(|(n, _)| !n.starts_with("__"));
    for vars in &mut o.players {
        vars.retain(|(n, _)| !n.starts_with("__"));
    }
    o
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

const TEAMS: &[&str] = &["Team::AllTeams", "Team::Team1", "Team::Team2"];
const HEROES: &[&str] = &[
    "Hero::Ana",
    "Hero::Mercy",
    "Hero::Reinhardt",
    "Hero::Tracer",
];
const PREDICATES: &[&str] = &[
    "is_alive(p)",
    "is_dead(p)",
    "is_on_objective(p)",
    "!is_alive(p)",
    "!is_dead(p)",
    // Near misses: not a built-in player list.
    "is_alive(p) && is_on_ground(p)",
    "health(p) > 100",
];

struct Gen {
    r: Rng,
    rules: usize,
}

impl Gen {
    fn team(&mut self) -> &'static str {
        self.r.pick(TEAMS)
    }

    /// A player list, filtered by a predicate: O9's pattern and its near
    /// misses.
    fn players(&mut self) -> String {
        let t = self.team();
        if self.r.chance(30) {
            return format!("all_players({t})");
        }
        let pred = self.r.pick(PREDICATES);
        format!("all_players({t}).filter(|p| {pred})")
    }

    /// A Bool: cheap and expensive operands of `&&` and `||` (O2), some
    /// with a random value that must not move.
    fn cond(&mut self, d: u32) -> String {
        if d > 0 && self.r.chance(40) {
            let op = self.r.pick(&["&&", "||"]);
            let (a, b) = (self.cond(d - 1), self.cond(d - 1));
            return format!("({a} {op} {b})");
        }
        match self.r.below(7) {
            0 => format!("g{} > {}", self.r.below(3), self.r.below(5)),
            1 => format!("{}.len() > {}", self.players(), self.r.below(3)),
            2 => "random_integer(0, 3) == 1".into(),
            3 => format!(
                "distance_between(vector(g0, 0, 0), vector({}, 0, 0)) < 3",
                self.r.below(5)
            ),
            4 => format!("{}.any(|p| is_alive(p))", self.players()),
            5 => "total_time_elapsed() > 2".into(),
            _ => format!("g{} == g{}", self.r.below(3), self.r.below(3)),
        }
    }

    /// A loop over an array that filters, counts or searches it (O6), or a
    /// near miss: a wait inside, the array changed inside, a random step.
    fn array_loop(&mut self, out: &mut String) {
        let src = if self.r.chance(50) {
            self.players()
        } else {
            "nums".to_string()
        };
        let is_players = src != "nums";
        let pred = if is_players {
            self.r
                .pick(&["is_alive(x)", "is_dead(x)", "health(x) > 100"])
                .to_string()
        } else {
            format!("x > {}", self.r.below(4))
        };
        match self.r.below(6) {
            0 => {
                // Filter into an array.
                let arr = if is_players { "pacc" } else { "acc" };
                out.push_str(&format!("    {arr} = [];\n"));
                out.push_str(&format!("    for x in {src} {{\n        if {pred} {{\n            {arr}.push(x);\n        }}\n    }}\n"));
                out.push_str(&format!("    small_message(all_players(Team::AllTeams), format!(\"filtered {{}}\", {arr}.len()));\n"));
            }
            1 => {
                // Count.
                out.push_str("    n = 0;\n");
                out.push_str(&format!("    for x in {src} {{\n        if {pred} {{\n            n += 1;\n        }}\n    }}\n"));
                out.push_str(
                    "    small_message(all_players(Team::AllTeams), format!(\"count {}\", n));\n",
                );
            }
            2 => {
                // Any.
                out.push_str("    found = false;\n");
                out.push_str(&format!("    for x in {src} {{\n        if {pred} {{\n            found = true;\n        }}\n    }}\n"));
                out.push_str(
                    "    small_message(all_players(Team::AllTeams), format!(\"any {}\", found));\n",
                );
            }
            3 => {
                // Near miss: a wait in the loop.
                out.push_str("    n = 0;\n");
                out.push_str(&format!("    for x in {src} {{\n        if {pred} {{\n            n += 1;\n        }}\n        wait(0.016);\n    }}\n"));
                out.push_str("    small_message(all_players(Team::AllTeams), format!(\"slow count {}\", n));\n");
            }
            4 => {
                // Near miss: the array is changed in the loop.
                out.push_str("    acc = [];\n");
                out.push_str("    for x in nums {\n        if x > 1 {\n            acc.push(x);\n            nums.push(x - 1);\n        }\n        if nums.len() > 12 {\n            break;\n        }\n    }\n");
                out.push_str("    small_message(all_players(Team::AllTeams), format!(\"grown {}\", acc.len()));\n");
            }
            _ => {
                // Map.
                out.push_str("    acc = [];\n");
                out.push_str("    for x in nums {\n        acc.push(x * 2 + g0);\n    }\n");
                out.push_str("    small_message(all_players(Team::AllTeams), format!(\"mapped {}\", acc));\n");
            }
        }
    }

    /// An `Each Player` rule with a hero, team or slot condition (O3), or
    /// none, using player values or not (O4).
    fn player_rule(&mut self, out: &mut String) {
        let k = self.rules;
        self.rules += 1;
        let cond = match self.r.below(5) {
            0 => format!("hero_of(event_player()) == {}", self.r.pick(HEROES)),
            1 => format!(
                "team_of(event_player()) == {}",
                self.r.pick(&["Team::Team1", "Team::Team2"])
            ),
            2 => format!("slot_of(event_player()) == {}", self.r.below(3)),
            3 => format!("g{} > {}", self.r.below(3), self.r.below(4)),
            _ => format!(
                "hero_of(event_player()) == {} && g{} >= {}",
                self.r.pick(HEROES),
                self.r.below(3),
                self.r.below(3)
            ),
        };
        out.push_str(&format!(
            "rule \"p{k}\" on each_player(team: All, player: All) when {cond} {{\n"
        ));
        match self.r.below(6) {
            // No player value, idempotent: one run is as good as N (O4).
            0 => out.push_str(&format!("    g2 = {};\n", self.r.below(4) + 10)),
            // No player value, not idempotent.
            1 => out.push_str("    g1 += 1;\n"),
            // A wait: the rule can be running when the hero changes.
            2 => out.push_str(
                "    pv += 1;\n    wait(0.5);\n    small_message(event_player(), format!(\"late {}\", pv));\n",
            ),
            // Scaling and status, issued twice (O7).
            3 => out.push_str(
                "    start_scaling_player(event_player(), 1.5, true);\n    start_scaling_player(event_player(), 1.5, true);\n    pv += 1;\n",
            ),
            4 => out.push_str(
                "    set_status(event_player(), null, Status::Burning, 2);\n    set_status(event_player(), null, Status::Burning, 2);\n",
            ),
            _ => out.push_str("    pv += 1;\n    small_message(event_player(), format!(\"hi {}\", pv));\n"),
        }
        out.push_str("}\n");
    }

    /// HUDs with constant and changing arguments (O8).
    fn huds(&mut self, out: &mut String) {
        let header = self.r.pick(&["\"fixed\"", "format!(\"g0 {}\", g0)"]);
        let visible = self.r.pick(&["all_players(Team::AllTeams)", "null"]);
        out.push_str(&format!(
            "    create_hud_text(visible_to: {visible}, header: {header}, location: HudLocation::Right);\n"
        ));
    }

    /// The driver: changes the world over time in the scripted world.
    fn driver(&mut self, out: &mut String) {
        out.push_str("rule \"driver\" {\n");
        for step in 0..6 {
            match self.r.below(5) {
                0 => out.push_str(&format!(
                    "    create_dummy_bot({}, {}, {}, vector({step}, 0, 0), vector(0, 0, 1));\n",
                    self.r.pick(HEROES),
                    self.r.pick(&["Team::Team1", "Team::Team2"]),
                    self.r.below(3) + 2
                )),
                1 => out.push_str(&format!(
                    "    start_forcing_player_to_be_hero(players_in_slot({}, {}), {});\n",
                    self.r.below(3),
                    self.r.pick(&["Team::Team1", "Team::Team2"]),
                    self.r.pick(HEROES)
                )),
                2 => out.push_str(&format!(
                    "    kill(players_in_slot({}, {}), null);\n",
                    self.r.below(3),
                    self.r.pick(&["Team::Team1", "Team::Team2"])
                )),
                3 => out.push_str(&format!(
                    "    destroy_dummy_bot({}, {});\n",
                    self.r.pick(&["Team::Team1", "Team::Team2"]),
                    self.r.below(3) + 2
                )),
                _ => out.push_str(&format!("    g{} += 1;\n", self.r.below(3))),
            }
            out.push_str(&format!(
                "    wait({});\n",
                self.r.pick(&["0.3", "0.7", "1"])
            ));
        }
        out.push_str("}\n");
    }
}

impl Gen {
    /// A second driver: players change team and slot (the filters of O3).
    fn mover(&mut self, out: &mut String) {
        out.push_str(
            "rule \"mover\" {
",
        );
        for _ in 0..3 {
            out.push_str(&format!(
                "    wait({});
    move_player_to_team(players_in_slot({}, {}), {}, {});
",
                self.r.pick(&["0.4", "0.9"]),
                self.r.below(3),
                self.r.pick(&["Team::Team1", "Team::Team2"]),
                self.r.pick(&["Team::Team1", "Team::Team2"]),
                self.r.pick(&["-1", "0", "1", "2"])
            ));
        }
        out.push_str(
            "}
",
        );
    }
}

fn program(seed: u64) -> String {
    let mut g = Gen {
        r: Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
        rules: 0,
    };
    let mut out = String::from(
        "global g0: Number = 1;\nglobal g1: Number = 0;\nglobal g2: Number = 0;\n\
         global nums: [Number] = [3, 1, 4, 1, 5, 9, 2, 6];\nglobal acc: [Number] = [];\nglobal pacc: [Player] = [];\n\
         global n: Number = 0;\nglobal found: Bool = false;\nplayer pv: Number = 0;\n",
    );
    g.driver(&mut out);
    g.mover(&mut out);
    for k in 0..g.r.below(3) + 1 {
        out.push_str(&format!("rule \"loop{k}\" {{\n    wait({});\n", k + 1));
        g.array_loop(&mut out);
        if g.r.chance(50) {
            let c = g.cond(2);
            out.push_str(&format!("    if {c} {{\n        g0 += 1;\n    }}\n"));
        }
        out.push_str("}\n");
    }
    for _ in 0..g.r.below(4) + 1 {
        g.player_rule(&mut out);
    }
    let c = g.cond(2);
    out.push_str(&format!(
        "rule \"cond\" when {c} {{\n    g1 += 2;\n    small_message(all_players(Team::AllTeams), format!(\"cond {{}}\", g1));\n}}\n"
    ));
    out.push_str("rule \"huds\" {\n");
    for _ in 0..g.r.below(3) {
        g.huds(&mut out);
    }
    out.push_str(&format!(
        "    small_message(all_players(Team::AllTeams), format!(\"players {{}}\", {}.len()));\n}}\n",
        g.players()
    ));
    out
}

fn build(text: &str, opts: Options) -> Result<Option<Program>, String> {
    let (c, _) = compile_str("serverload.ovr", text, opts);
    let Some(ow) = c.output else {
        let errs: Vec<String> = c
            .diags
            .list
            .iter()
            .filter(|d| d.code.starts_with('E'))
            .map(|d| format!("{} {}", d.code, d.message))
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
    Ok(Some(p))
}

/// The worlds every build runs in: the scenarios, and the scripted world
/// where the driver's bots join, leave, die and change hero.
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

/// The default build without the passes promoted in v0.9: what each
/// flag changes is counted against this.
fn before_v09_defaults() -> Options {
    Options {
        passes: Passes::default()
            .without("living-players")
            .without("loop-builtins"),
        ..Options::default()
    }
}

fn modes() -> Vec<(String, Options)> {
    // The default build runs `living-players` and the conservative
    // `loop-builtins` since v0.9.
    let mut v: Vec<(String, Options)> = vec![("default".into(), Options::default())];
    v.extend(FLAGS.iter().map(|(name, _, _)| {
        (
            format!("--experimental {name}"),
            Options {
                experimental: Experimental::only(name),
                ..Options::default()
            },
        )
    }));
    v.push((
        "--experimental all".into(),
        Options {
            experimental: Experimental::all(),
            ..Options::default()
        },
    ));
    for (label, experimental) in [
        ("--goal size", Experimental::default()),
        ("--goal size --experimental all", Experimental::all()),
    ] {
        v.push((
            label.into(),
            Options {
                goal: Goal::Size,
                experimental,
                ..Options::default()
            },
        ));
    }
    v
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
    let expected: Vec<_> = worlds.iter().map(|(_, c)| run(&want, c)).collect();
    // The reference must do something in every world, or there is
    // nothing to compare.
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
            if let Some(d) = difference(exp, &run(&got, cfg)) {
                return Some(format!("{label}, world {name}: {d}"));
            }
        }
    }
    None
}

fn count() -> u64 {
    std::env::var("SERVERLOAD_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300)
}

#[test]
fn server_load_passes_keep_behaviour_on_generated_programs() {
    if let Some(seed) = std::env::var("SERVERLOAD_SEED")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    {
        let text = program(seed);
        println!("{text}");
        if let Some(d) = differs(&text) {
            panic!("seed {seed}: {d}");
        }
        return;
    }
    let seeds: Vec<u64> = (1..=count()).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let failures: Vec<String> = std::thread::scope(|s| {
        let hs: Vec<_> = seeds
            .chunks(seeds.len().div_ceil(threads).max(1))
            .map(|chunk| {
                s.spawn(move || {
                    chunk
                        .iter()
                        .filter_map(|&seed| {
                            differs(&program(seed)).map(|d| format!("seed {seed}: {d}"))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert!(
        failures.is_empty(),
        "{} of {} programs behave differently (rerun one with SERVERLOAD_SEED=n):\n{}",
        failures.len(),
        seeds.len(),
        failures
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// How many generated programs each flag changes: a pass that never
/// fires is not being tested.
#[test]
fn server_load_patterns_are_exercised() {
    let n = 60u64;
    let mut report = Vec::new();
    for (label, opts) in modes() {
        let changed = (1..=n)
            .filter(|&seed| {
                let text = program(seed);
                // The default build against the build before v0.9's
                // promotions; each flag against the default build.
                let base = if label == "default" {
                    before_v09_defaults()
                } else {
                    Options::default()
                };
                let a = compile_str("p.ovr", &text, base).0.output;
                let b = compile_str("p.ovr", &text, opts).0.output;
                a.is_some() && a != b
            })
            .count();
        report.push(format!("{label}: {changed}/{n}"));
    }
    println!("{}", report.join("\n"));
    // Every program must compile: a generator that writes errors tests
    // nothing.
    for seed in 1..=n {
        let text = program(seed);
        if let Err(e) = build(&text, Options::default()) {
            panic!("seed {seed} does not compile: {e}\n{text}");
        }
    }
}
