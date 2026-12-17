//! Randomized differential tests of the kept condition results
//! (`memo.rs`): programs drawn from a seed, whose conditions read what
//! actions change, run with the memo and without it. Whatever the memo
//! keeps, the run must be the one that evaluates every condition: the same
//! effects, final values, work counts and random sequence.

use super::*;
use crate::parse_workshop;
use overrust_syntax::Diagnostics;

/// A small deterministic generator (xorshift64*), so a failure names its
/// seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// The player at index `k` of the world, for a global rule.
fn who(k: usize) -> String {
    format!("Value In Array(All Players(All Teams), {k})")
}

/// A condition of an `Each Player` rule, reading one group of what a
/// player is (who, health, position), several, or a variable.
fn condition(r: &mut Rng) -> String {
    let n = r.below(7);
    let k = r.below(5);
    let d = 5 + r.below(40);
    let h = 20 + r.below(130);
    match r.below(31) {
        0 => "Is Alive(Event Player) == True".into(),
        1 => "Is Dead(Event Player) == True".into(),
        2 => format!("Health(Event Player) > {h}"),
        3 => format!("Max Health(Event Player) > {}", 50 * (1 + r.below(3))),
        4 => "Normalized Health(Event Player) > 0.5".into(),
        5 => format!("Distance Between(Event Player, Vector(0, 0, 0)) < {d}"),
        6 => "Hero Of(Event Player) != Hero(Mercy)".into(),
        7 => "Team Of(Event Player) == Team 1".into(),
        8 => format!("Slot Of(Event Player) < {k}"),
        9 => format!("Count Of(All Living Players(All Teams)) > {n}"),
        10 => format!("Count Of(All Players(Team 2)) > {n}"),
        11 => format!("Is Alive({}) == True", who(k)),
        12 => format!("Distance Between({}, Event Player) < {d}", who(k)),
        13 => "Count Of(Players On Hero(Hero(Ana), All Teams)) == 0".into(),
        14 => "Is Dummy Bot(Event Player) == False".into(),
        15 => "Closest Player To(Vector(0, 0, 0), All Teams) == Event Player".into(),
        16 => format!("Global.a > {n}"),
        17 => format!("Event Player.p < {}", 5 + n * 5),
        18 => format!("Position Of({}) != Position Of(Event Player)", who(k)),
        19 => format!("Health({}) + Global.b > {h}", who(k)),
        20 => format!("Is Alive(Event Player) == (Count Of(All Dead Players(All Teams)) < {n})"),
        21 => "Is Dummy Bot(Global.t) == True".into(),
        22 => "Is Dummy Bot(Event Player) == True".into(),
        23 => format!(
            "Count Of(Filtered Array(All Players(All Teams), Health(Current Array Element) > {h})) > {k}"
        ),
        24 => "First Of(Sorted Array(All Players(All Teams), Health(Current Array Element))) == Event Player".into(),
        25 => "Farthest Player From(Vector(0, 0, 0), All Teams) == Event Player".into(),
        26 => format!("Players In Slot({k}, Team 1) == Event Player"),
        27 => format!("Global.t.q < {}", 3 + n),
        28 => format!("Is Alive(Global.t) == (Health(Global.t) > {h})"),
        29 => "Is Alive(Value In Array(All Players(All Teams), 63)) == False".into(),
        _ => format!("Max Health(Global.t) > {h}"),
    }
}

/// A global rule's condition: the world through array positions only.
fn global_condition(r: &mut Rng) -> String {
    let k = r.below(5);
    let n = r.below(9);
    match r.below(6) {
        0 => format!("Is Dead({}) == True", who(k)),
        1 => format!("Global.a > {}", 2 + n),
        2 => format!("Count Of(All Living Players(All Teams)) > {n}"),
        3 => format!("Health({}) < 100", who(k)),
        4 => format!("Distance Between({}, Vector(0, 0, 0)) > 5", who(k)),
        _ => format!("Hero Of({}) == Hero(Ana)", who(k)),
    }
}

/// An action that changes the world: one player, or the roster.
fn mutation(r: &mut Rng) -> String {
    let p = who(if r.below(8) == 0 { 63 } else { r.below(5) });
    let x = r.below(40);
    let h = 20 + r.below(130);
    match r.below(17) {
        0 => format!("Damage({p}, Null, {});", 10 + r.below(60)),
        1 => format!("Heal({p}, Null, {});", 10 + r.below(60)),
        2 => format!("Teleport({p}, Vector({x}, 0, Global.a));"),
        3 => format!("Set Player Health({p}, {h});"),
        4 => format!("Set Max Health({p}, {});", 50 * (1 + r.below(4))),
        5 => format!("Kill({p}, Null);"),
        6 => format!("Resurrect({p});"),
        7 => format!("Respawn({p});"),
        8 => format!("Start Forcing Player To Be Hero({p}, Hero(Mercy));"),
        9 => format!("Stop Forcing Player To Be Hero({p});"),
        10 => format!("Move Player To Team({p}, Team {}, -1);", 1 + r.below(2)),
        // Alive changes, health does not.
        11 => format!("Kill({p}, Null); Set Max Health({p}, 0);"),
        12 => format!(
            "Start Damage Over Time({p}, Null, 2, {});",
            10 + r.below(40)
        ),
        13 => format!("Start Heal Over Time({p}, Null, 2, {});", 10 + r.below(40)),
        // A bot comes, in a free slot or a taken one (its player leaves).
        14 => format!(
            "Create Dummy Bot(Hero(Ana), Team {}, {}, Vector(0, 0, 0), Forward);",
            1 + r.below(2),
            if r.below(3) == 0 { r.below(4) } else { 5 }
        ),
        15 => format!("Destroy Dummy Bot(Team {}, 5);", 1 + r.below(2)),
        _ => format!("Teleport({p}, Vector(0, 0, 0));"),
    }
}

/// A program of seed `seed`: a clock, rules that change the world, and
/// rules that read it.
fn program(seed: u64) -> String {
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut src = String::from(
        "variables { global: 0: a 1: b 2: n 3: t player: 0: p 1: q }\n\
         rule(\"hold\") { event { Ongoing - Global; } actions { Wait(0.2, Ignore Condition); Global.t = Value In Array(All Players(All Teams), 2); } }\n\
         rule(\"cycle\") { event { Ongoing - Global; } actions { Wait(0.4, Ignore Condition); Create Dummy Bot(Hero(Ana), Team 2, 5, Vector(0, 0, 0), Forward); Wait(0.4, Ignore Condition); Destroy Dummy Bot(Team 2, 5); Loop; } }\n\
         rule(\"crowded\") { event { Ongoing - Global; } conditions { Count Of(All Players(Team 2)) > Count Of(All Players(Team 1)); } actions { Global.b += 1; Wait(0.05, Ignore Condition); Loop If Condition Is True; } }\n\
         rule(\"tick\") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a += 1; Loop; } }\n",
    );
    for i in 0..2 + r.below(4) {
        let waits = ["0.1", "0.3", "0.5"];
        let mut body = String::new();
        for _ in 0..1 + r.below(3) {
            body += &mutation(&mut r);
            body += &format!(" Wait({}, Ignore Condition); ", r.pick(&waits));
        }
        src += &format!(
            "rule(\"mutate {i}\") {{ event {{ Ongoing - Global; }} conditions {{ Global.a > {}; }} actions {{ {body} Loop If Condition Is True; }} }}\n",
            r.below(8)
        );
    }
    for i in 0..3 + r.below(6) {
        let n = 1 + r.below(3);
        let each = (0..n).map(|_| condition(&mut r)).collect::<Vec<_>>();
        let filter = r.pick(&[
            "All; All",
            "All; All",
            "Team 1; All",
            "Team 2; All",
            "All; Slot 1",
        ]);
        src += &format!(
            "rule(\"each {i}\") {{ event {{ Ongoing - Each Player; {filter}; }} conditions {{ {} }} actions {{ Event Player.p += 1; Global.n += 1; Wait(0.05, Ignore Condition); Loop If Condition Is True; }} }}\n",
            each.iter()
                .map(|c| format!("{c};"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    for i in 0..1 + r.below(3) {
        let c = global_condition(&mut r);
        src += &format!(
            "rule(\"global {i}\") {{ event {{ Ongoing - Global; }} conditions {{ {c}; }} actions {{ Global.b += 1; }} }}\n"
        );
    }
    src
}

fn parse(src: &str) -> Program {
    let mut d = Diagnostics::new();
    let p = parse_workshop(src, 0, &mut d);
    assert!(!d.has_errors(), "{:?}\n{src}", d.list);
    p
}

/// The worlds a program runs in: players moved and hurt by its actions
/// only, deaths and respawns of the world's own, bots coming and going,
/// the test world.
fn worlds() -> Vec<(&'static str, Config)> {
    let base = Config {
        ticks: 300,
        ..Config::from_start()
    };
    vec![
        ("plain", base.clone()),
        (
            "deaths",
            Config {
                death_period: 40,
                ..base.clone()
            },
        ),
        (
            "bots",
            Config {
                bots: true,
                ..base.clone()
            },
        ),
        (
            "test world",
            Config {
                scripted: true,
                ..base.clone()
            },
        ),
        // More than 63 players: the ones past the last bit read as all.
        (
            "crowd",
            Config {
                players: (0..70)
                    .map(|k| SimPlayer::new(k % 6, 1 + k % 2, 0, [f64::from(k), 0.0, 0.0]))
                    .collect(),
                ..base
            },
        ),
    ]
}

/// The outcome of a run, and how many kept results it replayed.
fn run(p: &Program, cfg: &Config, kept: bool) -> (String, u64) {
    let mut sim = Sim::<false>::new(p, cfg);
    sim.watch_conditions();
    if !kept {
        sim.memo = None;
    }
    sim.run_ticks(cfg, None);
    let hits = sim.memo.as_deref().map_or(0, |m| m.hits);
    (format!("{:?}", sim.outcome()), hits)
}

#[test]
fn random_programs_run_the_same_with_kept_results_as_without() {
    let mut hits = 0;
    for seed in 1..=24 {
        let src = program(seed);
        let p = parse(&src);
        for (name, cfg) in worlds() {
            if name == "crowd" && seed > 6 {
                continue;
            }
            let (kept, h) = run(&p, &cfg, true);
            let (plain, _) = run(&p, &cfg, false);
            assert_eq!(kept, plain, "seed {seed}, {name} world:\n{src}");
            hits += h;
            // Every replay checked against an evaluation (panics if not).
            let _ = check_memo(&p, &cfg);
        }
    }
    assert!(hits > 10_000, "the memo replayed only {hits} results");
}

#[test]
fn a_teleport_does_not_end_results_that_read_who_is_alive() {
    // `Is Alive` reads who a player is; the teleport moves it, every
    // tick: the result stands, where the position-reading one is redone.
    let src = "variables { global: 0: a player: 0: p }\n\
        rule(\"move\") { event { Ongoing - Global; } actions { Wait(0.05, Ignore Condition); Teleport(Value In Array(All Players(All Teams), 0), Vector(Global.a, 0, 0)); Global.a += 1; Loop; } }\n\
        rule(\"alive\") { event { Ongoing - Each Player; All; All; } conditions { Is Alive(Event Player) == True; Event Player.p < 1000; } actions { Event Player.p += 1; } }\n";
    let p = parse(src);
    let cfg = Config {
        ticks: 200,
        ..Config::from_start()
    };
    let (kept, hits) = run(&p, &cfg, true);
    let (plain, _) = run(&p, &cfg, false);
    assert_eq!(kept, plain);
    // 12 players' checks for 200 ticks, bar the first of each.
    assert!(hits > 1500, "{hits}");

    let src = src.replace(
        "Is Alive(Event Player) == True;",
        "Distance Between(Event Player, Vector(0, 0, 0)) >= 0;",
    );
    let p = parse(&src);
    let (kept, moved) = run(&p, &cfg, true);
    let (plain, _) = run(&p, &cfg, false);
    assert_eq!(kept, plain);
    // Only the teleported player's checks are redone: still most are kept,
    // fewer than when the position is not read.
    assert!(moved < hits, "{moved} >= {hits}");
}

/// A global player variable holds a bot; the bot is destroyed: a kept
/// `Is Dummy Bot` of it must end (`Script::query` reads who has left).
#[test]
fn a_destroyed_bot_ends_the_kept_result_that_it_is_one() {
    let src = "variables { global: 0: t 1: b }
        rule(\"make\") { event { Ongoing - Global; } actions { Wait(0.3, Ignore Condition); Create Dummy Bot(Hero(Ana), Team 2, 5, Vector(0, 0, 0), Forward); Wait(0.2, Ignore Condition); Global.t = Players In Slot(5, Team 2); Wait(1, Ignore Condition); Destroy Dummy Bot(Team 2, 5); } }
        rule(\"watch\") { event { Ongoing - Global; } conditions { Is Dummy Bot(Global.t) == True; } actions { Global.b += 1; Wait(0.05, Ignore Condition); Loop If Condition Is True; } }
";
    let p = parse(src);
    let cfg = Config {
        ticks: 300,
        bots: true,
        ..Config::from_start()
    };
    let (kept, hits) = run(&p, &cfg, true);
    let (plain, _) = run(&p, &cfg, false);
    assert_eq!(kept, plain);
    assert!(hits > 20, "{hits}");
    // The bot was counted while it was there, and not after.
    let mut sim = Sim::<false>::new(&p, &cfg);
    sim.run_ticks(&cfg, None);
    let out = sim.outcome();
    let b = out
        .globals
        .iter()
        .find(|(n, _)| n == "b")
        .map(|(_, v)| v.to_num());
    assert!(b.is_some_and(|b| b > 5.0 && b < 100.0), "{b:?}");
}
