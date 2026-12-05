//! Rule conditions' results kept between checks: a speedup only.
//!
//! A check evaluates every condition of a rule instance, and most checks
//! see the same inputs as the instance's previous check. A condition built
//! only of values that are functions of variables, the players (the world)
//! and the event player is kept here with what its evaluation did besides
//! its result: the values it counted, and in order the variables it read
//! (the order tracker may record them), the reliance it recorded and the
//! work it counted by class. While none of the variables it reads has been
//! written and the world has not changed since, the next check of the same
//! instance replays all of that through the same counters instead of
//! evaluating: the outcome, the accounting and the fidelity ledger are
//! those of evaluating. Any condition reading something else (the oracle,
//! random values, time, entities, event values, scripted queries) is
//! always evaluated.
//!
//! Nothing here is state of the simulated game.

use super::eval::{Life, Op};
use super::fidelity::Dep;
use super::order;
use super::script::Query;
use super::work::Class;
use crate::ir::{Expr, ExprId, Program};

/// Something an evaluation did besides counting values, replayed in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Echo {
    /// A variable read (`Sim::used`).
    Used(order::Var, bool),
    /// Reliance recorded directly (`Sim::rely`).
    Rely(Dep),
    /// Work of a class (`Sim::count_class`).
    Class(Class, u64),
}

/// An invalidation a test leaves out on purpose (`Sim::faulty`), to show
/// that debug builds catch a missed one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum Fault {
    /// An action changed a player (`world.rs`), the generation not bumped.
    WorldAction,
    /// A global variable written, not stamped.
    GlobalWrite,
    /// A player variable written, not stamped.
    PlayerWrite,
}

/// Debug builds: the state a kept result was evaluated in, found afresh
/// rather than through the write clock and the world generation, so a
/// replay can be checked against it (`Sim::verify`).
#[cfg(debug_assertions)]
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    /// [`super::Sim::world_print`].
    pub(crate) world: u64,
    /// The values of the variables the condition reads, in `Reads` order
    /// (globals, the event player's, then every player's).
    pub(crate) vars: Vec<super::value::Value>,
}

/// The variables a kept condition reads.
struct Reads {
    globals: Box<[u16]>,
    /// Of the event player.
    mine: Box<[u16]>,
    /// Of any player.
    anyone: Box<[u16]>,
}

/// A kept result.
pub(crate) struct Entry {
    /// The write clock and the world generation when evaluated.
    stamp: u64,
    world: u64,
    pub(crate) truthy: bool,
    /// Values evaluated.
    pub(crate) values: u64,
    pub(crate) echoes: Vec<Echo>,
    #[cfg(debug_assertions)]
    pub(crate) seen: Option<Seen>,
}

pub(crate) struct Memo {
    /// By rule: the index of its first condition in `reads`.
    base: Vec<usize>,
    /// By condition: what it reads; `None` when it is always evaluated.
    reads: Vec<Option<Reads>>,
    /// By condition, then instance (0: global, 1 + k: player k).
    entries: Vec<Vec<Option<Entry>>>,
    /// Increases at every variable write.
    clock: u64,
    globals: Vec<u64>,
    /// By player, then variable.
    players: Vec<Vec<u64>>,
    /// By variable: the last write for any player.
    any_player: Vec<u64>,
    /// Results replayed (tests).
    #[cfg(test)]
    pub(crate) hits: u64,
}

impl Memo {
    /// `None` when no condition of the program can be kept.
    pub(crate) fn new(prog: &Program, ops: &[Op]) -> Option<Memo> {
        let mut base = Vec::with_capacity(prog.rules.len());
        let mut reads = Vec::new();
        for r in &prog.rules {
            base.push(reads.len());
            reads.extend(r.conditions.iter().map(|&c| Reads::of(prog, ops, c)));
        }
        if reads.iter().all(Option::is_none) {
            return None;
        }
        Some(Memo {
            base,
            entries: reads.iter().map(|_| Vec::new()).collect(),
            reads,
            clock: 0,
            globals: Vec::new(),
            players: Vec::new(),
            any_player: Vec::new(),
            #[cfg(test)]
            hits: 0,
        })
    }

    /// The condition's index, if it can be kept.
    #[inline]
    pub(crate) fn index(&self, rule: usize, i: usize) -> Option<usize> {
        let k = self.base.get(rule)? + i;
        self.reads.get(k)?.as_ref().map(|_| k)
    }

    pub(crate) fn wrote_global(&mut self, i: u16) {
        self.clock += 1;
        let i = usize::from(i);
        if self.globals.len() <= i {
            self.globals.resize(i + 1, 0);
        }
        self.globals[i] = self.clock;
    }

    pub(crate) fn wrote_player(&mut self, p: u8, i: u16) {
        self.clock += 1;
        let (p, i) = (usize::from(p), usize::from(i));
        if self.players.len() <= p {
            self.players.resize(p + 1, Vec::new());
        }
        let row = &mut self.players[p];
        if row.len() <= i {
            row.resize(i + 1, 0);
        }
        row[i] = self.clock;
        if self.any_player.len() <= i {
            self.any_player.resize(i + 1, 0);
        }
        self.any_player[i] = self.clock;
    }

    /// The kept result of condition `k` for instance `ev`, if its inputs
    /// have not changed since: no variable it reads written, the world
    /// still generation `world` (`Sim::world_gen`).
    pub(crate) fn valid(&mut self, k: usize, ev: Option<u8>, world: u64) -> Option<&mut Entry> {
        let slot = ev.map_or(0, |p| usize::from(p) + 1);
        let e = self.entries.get_mut(k)?.get_mut(slot)?.as_mut()?;
        if e.world != world {
            return None;
        }
        if e.stamp == self.clock {
            // Nothing written since.
            return Some(e);
        }
        let r = self.reads[k].as_ref()?;
        let after = |s: &[u64], i: &u16| s.get(usize::from(*i)).is_some_and(|&w| w > e.stamp);
        if r.globals.iter().any(|i| after(&self.globals, i))
            || r.anyone.iter().any(|i| after(&self.any_player, i))
        {
            return None;
        }
        if let Some(p) = ev
            && let Some(mine) = self.players.get(usize::from(p))
            && r.mine.iter().any(|i| after(mine, i))
        {
            return None;
        }
        Some(e)
    }

    /// A list for recording echoes, reusing the one of the entry it will
    /// replace.
    pub(crate) fn recycle(&mut self, k: usize, ev: Option<u8>) -> Vec<Echo> {
        let slot = ev.map_or(0, |p| usize::from(p) + 1);
        let mut v = self
            .entries
            .get_mut(k)
            .and_then(|e| e.get_mut(slot))
            .and_then(Option::take)
            .map(|e| e.echoes)
            .unwrap_or_default();
        v.clear();
        v
    }

    /// Keeps condition `k`'s result for instance `ev`, evaluated with the
    /// current inputs, in world generation `world`.
    pub(crate) fn keep(
        &mut self,
        k: usize,
        ev: Option<u8>,
        world: u64,
        truthy: bool,
        values: u64,
        echoes: Vec<Echo>,
    ) {
        let slot = ev.map_or(0, |p| usize::from(p) + 1);
        let stamp = self.clock;
        let Some(row) = self.entries.get_mut(k) else {
            return;
        };
        if row.len() <= slot {
            row.resize_with(slot + 1, || None);
        }
        row[slot] = Some(Entry {
            stamp,
            world,
            truthy,
            values,
            echoes,
            #[cfg(debug_assertions)]
            seen: None,
        });
    }

    /// The variables condition `k` reads: globals, the event player's,
    /// any player's.
    #[cfg(debug_assertions)]
    pub(crate) fn reads(&self, k: usize) -> (&[u16], &[u16], &[u16]) {
        match self.reads.get(k) {
            Some(Some(r)) => (&r.globals, &r.mine, &r.anyone),
            _ => (&[], &[], &[]),
        }
    }

    /// Debug builds: notes the state the result of condition `k` for
    /// instance `ev`, just kept, was evaluated in.
    #[cfg(debug_assertions)]
    pub(crate) fn note(&mut self, k: usize, ev: Option<u8>, seen: Seen) {
        let slot = ev.map_or(0, |p| usize::from(p) + 1);
        if let Some(Some(e)) = self.entries.get_mut(k).and_then(|r| r.get_mut(slot)) {
            e.seen = Some(seen);
        }
    }
}

/// Adds an echo, merging work of the same class in a row.
#[inline]
pub(crate) fn push(log: &mut Vec<Echo>, e: Echo) {
    if let (Echo::Class(c, n), Some(Echo::Class(last, m))) = (e, log.last_mut())
        && *last == c
    {
        *m += n;
        return;
    }
    log.push(e);
}

impl Reads {
    /// What condition `e` reads, if it can be kept.
    fn of(prog: &Program, ops: &[Op], e: ExprId) -> Option<Reads> {
        let mut r = (Vec::new(), Vec::new(), Vec::new());
        if !walk(prog, ops, e, &mut r) {
            return None;
        }
        let set = |mut v: Vec<u16>| {
            v.sort_unstable();
            v.dedup();
            v.into_boxed_slice()
        };
        Some(Reads {
            globals: set(r.0),
            mine: set(r.1),
            anyone: set(r.2),
        })
    }
}

type Lists = (Vec<u16>, Vec<u16>, Vec<u16>);

/// Whether `e` depends only on its arguments, variables, the world and the
/// event player; collects the variables it reads.
fn walk(prog: &Program, ops: &[Op], e: ExprId, r: &mut Lists) -> bool {
    match prog.expr(e) {
        Expr::Num(_) | Expr::Text(_) | Expr::Literal(..) | Expr::VarRef(..) | Expr::SubRef(_) => {
            true
        }
        Expr::Global(v) => {
            r.0.push(v.0);
            true
        }
        Expr::Player(p, v) => player(prog, ops, *p, v.0, r),
        Expr::Value(v, args) => {
            let op = ops[usize::from(v.0)];
            let var = |i: usize| match args.get(i).map(|&a| prog.expr(a)) {
                Some(Expr::VarRef(_, var)) => Some(var.0),
                _ => None,
            };
            match op {
                // Its argument is not evaluated.
                Op::GlobalVar => {
                    r.0.extend(var(0));
                    true
                }
                Op::PlayerVar => match (args.first(), var(1)) {
                    (Some(&who), Some(x)) => player(prog, ops, who, x, r),
                    (Some(&who), None) => walk(prog, ops, who, r),
                    _ => true,
                },
                _ if kept(op) => args.iter().all(|&a| walk(prog, ops, a, r)),
                _ => false,
            }
        }
    }
}

fn player(prog: &Program, ops: &[Op], who: ExprId, var: u16, r: &mut Lists) -> bool {
    let me = matches!(prog.expr(who), Expr::Value(v, a)
        if a.is_empty() && matches!(ops[usize::from(v.0)], Op::EventPlayer));
    if me {
        r.1.push(var);
        true
    } else {
        r.2.push(var);
        walk(prog, ops, who, r)
    }
}

/// Values whose result is a function of their arguments, the world
/// (players' positions, health, life, teams, slots and heroes, who has
/// left, who is a bot), the event player and the array element being
/// visited (`eval.rs`). Not: the oracle, random values, time, entities,
/// event values, scripted queries but `Is Dummy Bot`, the objective (per
/// tick), and `Players Within Radius` (an oracle with a line-of-sight
/// check).
fn kept(op: Op) -> bool {
    use Op::*;
    match op {
        Number | First | Setting | Unary(_) | Arc(_) | Binary(_) | Round | Atan(_) | Bool(_)
        | Null | And | Or | Not | Compare | IfThenElse | EventPlayer | CurElem | CurIdx
        | ValueIn | Array | EmptyArray | Append | Remove | Contains | Slice | CountOf | FirstOf
        | LastOf | IndexOf | Filtered | Mapped | Sorted | ForAll | ForAny | Vector | Const(_)
        | Component(_) | Towards | Direction | Distance | Dot | Cross | Normalize | Magnitude
        | AngleBetween | AngleDiff | Nearest(_) | PositionOf | Health | MaxHealth
        | NormalizedHealth | IsAlive | IsDead | SlotOf | TeamOf | OppositeTeam | HeroOf
        | InSlot | OnHero | CountOnHero | HeroPlayed | CustomString | LocalString
        | StringContains | StringLength | CustomColor => true,
        Players(l) | CountPlayers(l) => matches!(l, Life::Any | Life::Alive | Life::Dead),
        // Who is a bot: in the test and bot worlds, `Script::bot`; false in
        // the others (`Sim::call`).
        Script(q) => matches!(q, Query::IsBot),
        Oracle | RandInt | RandReal | RandValue | Randomized | Last(_) | Count(_)
        | WithinRadius | Role(_) | EventValue(_) | OnObjective | Str(_) | TotalTime | GlobalVar
        | PlayerVar => false,
    }
}

/// Whether two states of a player are the same, to the bit.
pub(crate) fn same(a: &super::SimPlayer, b: &super::SimPlayer) -> bool {
    let bits = |p: &super::SimPlayer| {
        (
            (p.slot, p.team, p.hero, p.alive),
            [p.health, p.max_health].map(f64::to_bits),
            p.position.map(f64::to_bits),
        )
    };
    bits(a) == bits(b)
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::{Echo, Memo, push};
    use crate::parse_workshop;
    use overrust_syntax::Diagnostics;

    fn parse(src: &str) -> Program {
        let mut d = Diagnostics::new();
        let p = parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        p
    }

    /// Variables written now and then, players hurt, moved, killed and
    /// brought back, and conditions on all of it, global and per player.
    const BUSY: &str = r#"variables { global: 0: a 1: b 2: c player: 0: p }
rule("tick") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a += 1; Loop; } }
rule("count") { event { Ongoing - Global; } conditions { Global.a > 3; Count Of(All Living Players(All Teams)) > 2; } actions { Global.b += 1; } }
rule("hurt") { event { Ongoing - Global; } conditions { Global.a > 5; } actions {
    Damage(Value In Array(All Players(All Teams), 1), Null, 30);
    Teleport(Value In Array(All Players(All Teams), 2), Vector(Global.a, 0, 0));
    Wait(0.2, Ignore Condition);
    Loop If Condition Is True;
} }
rule("revive") { event { Ongoing - Global; } conditions { Is Dead(Value In Array(All Players(All Teams), 1)) == True; } actions {
    Wait(0.5, Ignore Condition);
    Resurrect(Value In Array(All Players(All Teams), 1));
} }
rule("each") { event { Ongoing - Each Player; All; All; } conditions {
    Is Alive(Event Player) == True;
    Event Player.p < 30;
    Distance Between(Event Player, Vector(0, 0, 0)) < 10;
    Normalized Health(Event Player) > 0.5;
    Is Dummy Bot(Event Player) == False;
} actions { Event Player.p += 1; Wait(0.05, Ignore Condition); Loop If Condition Is True; } }
rule("time") { event { Ongoing - Global; } conditions { Total Time Elapsed > 2; Global.c == 0; } actions { Global.c = Random Integer(1, 9); } }
"#;

    fn busy_cfg() -> Config {
        Config {
            ticks: 400,
            ..Config::default()
        }
    }

    /// The outcome and the profile of a run, with or without the memo;
    /// how often it replayed a result.
    fn runs(p: &Program, cfg: &Config, kept: bool) -> (String, String, u64) {
        let mut sim = Sim::<false>::new(p, cfg);
        sim.watch_conditions();
        if !kept {
            sim.memo = None;
        }
        sim.run_ticks(cfg, None);
        let hits = sim.memo.as_deref().map_or(0, |m| m.hits);
        let plain = format!("{:?}", sim.outcome());
        let mut sim = Sim::<false>::new(p, cfg);
        sim.watch_conditions();
        if !kept {
            sim.memo = None;
        }
        let (o, prof) = profile_run(sim, cfg);
        (plain, format!("{o:?} {prof:?}"), hits)
    }

    #[test]
    fn replaying_a_kept_result_does_what_evaluating_did() {
        let p = parse(BUSY);
        let cfg = busy_cfg();
        let (plain, profiled, hits) = runs(&p, &cfg, true);
        let (plain0, profiled0, _) = runs(&p, &cfg, false);
        assert!(hits > 1000, "{hits}");
        assert_eq!(plain, plain0);
        assert_eq!(profiled, profiled0);
        // Every replay checked against an evaluation (panics if not).
        let _ = check_memo(&p, &cfg);
    }

    /// Bots joining and leaving, heroes forced and players moved while
    /// kept conditions read Is Dummy Bot, the roster and the hero; two
    /// rules write a variable a condition reads in the same tick, so the
    /// order tracker relies on their order.
    const BOTS: &str = r#"variables { global: 0: a 1: b 2: n player: 0: p }
rule("tick") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a += 1; Loop; } }
rule("mix") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a -= 1; Global.a += 1; Loop; } }
rule("join") { event { Ongoing - Global; } conditions { Global.a > 2; } actions {
    Create Dummy Bot(Hero(Ana), Team 1, 5, Vector(0, 0, 0), Forward);
    Wait(0.4, Ignore Condition);
    Destroy Dummy Bot(Team 1, 5);
    Wait(0.3, Ignore Condition);
    Loop If Condition Is True;
} }
rule("force") { event { Ongoing - Global; } conditions { Global.a > 4; } actions {
    Start Forcing Player To Be Hero(Value In Array(All Players(All Teams), 0), Hero(Mercy));
    Wait(0.5, Ignore Condition);
    Stop Forcing Player To Be Hero(Value In Array(All Players(All Teams), 0));
    Move Player To Team(Value In Array(All Players(Team 2), 0), Team 1, -1);
    Wait(0.5, Ignore Condition);
    Loop If Condition Is True;
} }
rule("count") { event { Ongoing - Global; } conditions { Count Of(All Players(All Teams)) > 9; Global.a > 1; } actions { Global.n += 1; } }
rule("each") { event { Ongoing - Each Player; All; All; } conditions {
    Is Dummy Bot(Event Player) == False;
    Event Player.p < 50;
    Hero Of(Event Player) != Hero(Mercy);
    Count Of(Players On Hero(Hero(Ana), All Teams)) == 0;
} actions { Event Player.p += 1; Wait(0.05, Ignore Condition); Loop If Condition Is True; } }
rule("bot") { event { Ongoing - Each Player; All; All; } conditions { Is Dummy Bot(Event Player) == True; Global.a > 0; } actions { Global.b += 1; } }
"#;

    #[test]
    fn kept_results_hold_while_bots_come_and_go() {
        let p = parse(BOTS);
        for (bots, scripted) in [(true, false), (false, true)] {
            let cfg = Config {
                bots,
                scripted,
                ..busy_cfg()
            };
            let (plain, profiled, hits) = runs(&p, &cfg, true);
            let (plain0, profiled0, _) = runs(&p, &cfg, false);
            assert!(hits > 100, "{hits}");
            assert_eq!(plain, plain0);
            assert_eq!(profiled, profiled0);
            let _ = check_memo(&p, &cfg);
        }
    }

    #[test]
    fn what_a_condition_reads_decides_whether_it_is_kept() {
        let p = parse(BUSY);
        let m = Memo::new(&p, eval::ops()).unwrap();
        let kept = |rule: usize| {
            (0..p.rules[rule].conditions.len())
                .map(|i| m.index(rule, i).is_some())
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(1), [true, true]);
        assert_eq!(kept(4), [true; 5]);
        // Time is not kept; the variable beside it is.
        assert_eq!(kept(5), [false, true]);
        let k = m.index(4, 1).unwrap();
        let r = m.reads[k].as_ref().unwrap();
        assert_eq!(
            (&*r.globals, &*r.mine, &*r.anyone),
            (&[][..], &[0][..], &[][..])
        );
    }

    #[test]
    fn a_write_or_a_change_of_the_world_ends_a_kept_result() {
        let p = parse(BUSY);
        let mut m = Memo::new(&p, eval::ops()).unwrap();
        let k = m.index(1, 0).unwrap();
        m.keep(k, None, 0, true, 3, Vec::new());
        assert!(m.valid(k, None, 0).is_some());
        // Another variable, another player's: still kept.
        m.wrote_global(1);
        m.wrote_player(0, 0);
        assert!(m.valid(k, None, 0).is_some());
        // Another instance: nothing kept.
        assert!(m.valid(k, Some(0), 0).is_none());
        // The world changed.
        assert!(m.valid(k, None, 1).is_none());
        // The variable it reads.
        m.wrote_global(0);
        assert!(m.valid(k, None, 0).is_none());
        // A player variable of the event player, not of another player.
        let mine = m.index(4, 1).unwrap();
        m.keep(mine, Some(2), 0, true, 4, Vec::new());
        m.wrote_player(1, 0);
        assert!(m.valid(mine, Some(2), 0).is_some());
        m.wrote_player(2, 0);
        assert!(m.valid(mine, Some(2), 0).is_none());
    }

    #[test]
    fn work_of_one_class_in_a_row_is_one_echo() {
        let mut log = Vec::new();
        push(&mut log, Echo::Class(Class::ArrayElement, 2));
        push(&mut log, Echo::Class(Class::ArrayElement, 3));
        push(&mut log, Echo::Class(Class::CustomString, 1));
        push(&mut log, Echo::Class(Class::ArrayElement, 1));
        assert_eq!(
            log,
            [
                Echo::Class(Class::ArrayElement, 5),
                Echo::Class(Class::CustomString, 1),
                Echo::Class(Class::ArrayElement, 1)
            ]
        );
    }

    /// Every way a kept condition's inputs change: a chase, health and
    /// maximum health set, deaths and respawns not caused by an action,
    /// Kill and Respawn, an element modified, another player's variable,
    /// bots leaving outside the test world.
    const PATHS: &str = r#"variables { global: 0: a 1: arr 2: who 3: c 4: n 5: m player: 0: p 1: q }
rule("setup") { event { Ongoing - Global; } actions {
    Global.arr = Array(0, 0, 0);
    Global.who = Value In Array(All Players(All Teams), 2);
    Chase Global Variable Over Time(c, 10, 3, Destination and Duration);
} }
rule("tick") { event { Ongoing - Global; } actions {
    Wait(0.1, Ignore Condition);
    Global.a += 1;
    Modify Global Variable At Index(arr, 1, Add, 1);
    Loop;
} }
rule("chased") { event { Ongoing - Global; } conditions { Global.c > 5; } actions { Global.n += 1; } }
rule("element") { event { Ongoing - Global; } conditions { Global.arr[1] > 4; } actions { Global.m += 1; } }
rule("theirs") { event { Ongoing - Global; } conditions { Global.who.q > 6; } actions { Global.m += 10; } }
rule("count q") { event { Ongoing - Each Player; All; All; } conditions { Event Player == Global.who; } actions {
    Wait(0.1, Ignore Condition); Event Player.q += 1; Loop;
} }
rule("health") { event { Ongoing - Global; } conditions { Global.a > 3; } actions {
    Set Player Health(Value In Array(All Players(All Teams), 0), 40);
    Wait(0.3, Ignore Condition);
    Set Max Health(Value In Array(All Players(All Teams), 1), 150);
    Wait(0.3, Ignore Condition);
    Kill(Value In Array(All Players(All Teams), 3), Null);
    Wait(0.4, Ignore Condition);
    Respawn(Value In Array(All Players(All Teams), 3));
    Set Max Health(Value In Array(All Players(All Teams), 1), 100);
    Wait(0.3, Ignore Condition);
    Loop If Condition Is True;
} }
rule("bots") { event { Ongoing - Global; } conditions { Global.a > 1; } actions {
    Create Dummy Bot(Hero(Ana), Team 2, 5, Vector(0, 0, 0), Forward);
    Wait(0.5, Ignore Condition);
    Destroy Dummy Bot(Team 2, 5);
    Wait(0.5, Ignore Condition);
    Loop If Condition Is True;
} }
rule("each") { event { Ongoing - Each Player; All; All; } conditions {
    Is Alive(Event Player) == True;
    Health(Event Player) > 50;
    Max Health(Event Player) != 150;
    Is Dummy Bot(Event Player) == False;
    Count Of(All Living Players(All Teams)) > 3;
} actions { Event Player.p += 1; Wait(0.05, Ignore Condition); Loop If Condition Is True; } }
"#;

    #[test]
    fn every_way_inputs_change_ends_a_kept_result() {
        let p = parse(PATHS);
        let worlds = [
            (
                "deaths",
                Config {
                    death_period: 60,
                    ..busy_cfg()
                },
            ),
            (
                "bots",
                Config {
                    bots: true,
                    ..busy_cfg()
                },
            ),
            (
                "test world",
                Config {
                    scripted: true,
                    ..busy_cfg()
                },
            ),
        ];
        for (name, cfg) in worlds {
            // Debug builds check every replay against the state found
            // afresh (`Sim::verify_kept`): a missed invalidation panics.
            let (plain, profiled, hits) = runs(&p, &cfg, true);
            let (plain0, profiled0, _) = runs(&p, &cfg, false);
            assert!(hits > 100, "{name}: {hits}");
            assert_eq!(plain, plain0, "{name}");
            assert_eq!(profiled, profiled0, "{name}");
            let _ = check_memo(&p, &cfg);
        }
    }

    /// Runs `src`, an invalidation left out or not, the debug checks on or
    /// off: the outcome, or the panic's message.
    #[cfg(debug_assertions)]
    fn faulted(
        src: &str,
        fault: Option<super::Fault>,
        verify: bool,
        memo: bool,
    ) -> Result<String, String> {
        let p = parse(src);
        let cfg = busy_cfg();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut sim = Sim::<false>::new(&p, &cfg);
            sim.fault = fault;
            sim.verify = verify;
            if !memo {
                sim.memo = None;
            }
            sim.watch_conditions();
            sim.run_ticks(&cfg, None);
            format!("{:?}", sim.outcome())
        }))
        .map_err(|e| {
            e.downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default()
        })
    }

    /// Left out, the invalidation changes the outcome; with the debug
    /// checks on, the run panics instead, naming what was missed.
    #[cfg(debug_assertions)]
    fn caught(src: &str, fault: super::Fault, memo: bool, what: &str) {
        let right = faulted(src, None, true, memo).expect("runs without the fault");
        let wrong = faulted(src, Some(fault), false, memo).expect("runs unchecked");
        assert_ne!(right, wrong, "{fault:?} left out changes nothing here");
        let err = faulted(src, Some(fault), true, memo).expect_err("the check catches it");
        assert!(
            err.contains("missed invalidation") && err.contains(what),
            "{fault:?}: {err}"
        );
    }

    /// A condition on the world that reads no array of players: only the
    /// memo's own check can see the missed generation.
    #[cfg(debug_assertions)]
    const HURT: &str = r#"variables { global: 0: a player: 0: p }
rule("hurt") { event { Ongoing - Each Player; All; All; } conditions { Health(Event Player) > 40; } actions {
    Damage(Event Player, Null, 10); Event Player.p += 1; Wait(0.1, Ignore Condition); Loop If Condition Is True;
} }
"#;

    #[test]
    #[cfg(debug_assertions)]
    fn a_change_of_the_world_left_unbumped_is_caught() {
        caught(HURT, super::Fault::WorldAction, true, "the world changed");
    }

    #[test]
    #[cfg(debug_assertions)]
    fn a_kept_array_of_players_left_stale_is_caught() {
        // No memo: the array kept per world generation is checked alone.
        let src = r#"variables { global: 0: m 1: n }
rule("kill") { event { Ongoing - Global; } actions {
    Wait(0.2, Ignore Condition);
    Global.m = Count Of(All Living Players(All Teams));
    Kill(Value In Array(All Living Players(All Teams), 1), Null);
    Global.n = Count Of(All Living Players(All Teams));
} }
"#;
        caught(src, super::Fault::WorldAction, false, "kept players");
    }

    #[test]
    #[cfg(debug_assertions)]
    fn a_global_write_left_unstamped_is_caught() {
        let src = r#"variables { global: 0: a 1: b }
rule("tick") { event { Ongoing - Global; } actions { Wait(0.1, Ignore Condition); Global.a += 1; Loop; } }
rule("watch") { event { Ongoing - Global; } conditions { Global.a > 5; } actions { Global.b += 1; } }
"#;
        caught(src, super::Fault::GlobalWrite, true, "a variable it reads");
    }

    #[test]
    #[cfg(debug_assertions)]
    fn a_player_write_left_unstamped_is_caught() {
        let src = r#"variables { global: 0: b player: 0: p }
rule("tick") { event { Ongoing - Each Player; All; All; } actions { Wait(0.1, Ignore Condition); Event Player.p += 1; Loop; } }
rule("watch") { event { Ongoing - Each Player; All; All; } conditions { Event Player.p > 5; } actions { Global.b += 1; } }
"#;
        caught(src, super::Fault::PlayerWrite, true, "a variable it reads");
    }
}
