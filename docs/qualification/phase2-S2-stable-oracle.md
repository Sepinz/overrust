# Qualification: Phase II S2, stable oracle values and oracle lists

_2026-12-04, branch `p2s/stable-oracle`, measured against phase2/main
98fdc80 and rebased onto e238b8e (which adds `--explain` to the CLI
only: compiler and simulator unchanged; checks re-run after the rebase).
S2's "stable oracle values" and "oracle lists keep their length" of
[docs/design/simulator-fidelity.md](../design/simulator-fidelity.md)._

## What is new

A value the simulator does not compute gets a stand-in drawn from a hash
of the value, its arguments and the seed (`Sim::oracle_typed`). Before,
the tick and the event player were hashed too, so every stand-in changed
every tick: `Current Map` was another map each tick. Now each of the 109
oracle values has a class (`sim/oracle.rs`, listed in
[docs/fidelity.md](../fidelity.md)) that says how long a draw holds:

| Class | Values | Holds |
|---|---|---|
| static | 17: map, mode, slot counts, hero lists, icons, the angle values of a direction, `Nearest Walkable Position`, `Spawn Points` | the run |
| per hero | 2: `Max Health Of Type`, `Max Ammo` | while each player argument plays the same hero |
| slow | 30: statistics, the match's phase, objectives, flags, statuses, `Weapon`, `Entity Exists` | 312 ticks (about 5 s), each value at its own phase |
| per tick | 60: positions, facing, movement, input, health, ammo, charge, time, load | one tick, as before |

The class is the simulator's reading of what each value is, **not a
measurement**: the value stays `oracle:<value>`, unknown, in the ledger,
as before, and no ledger entry is added. A value given a player where it
expects a position is drawn per tick whatever its class (the hash sees
the player, not where the player stands). Numbers are hashed to 15 bits
of mantissa, so a stand-in no longer changes with an argument's last
bits (the f32 audit's finding); a coarser hash still splits at its
bucket edges.

List stand-ins keep a list's shape: `All Heroes` and `Allowed Heroes`
hold every hero; the three role lists split every hero into three, fixed
for the run by the seed (which hero has which role is not known); a list
of players is a subset of the players, as before; other lists hold 1 to
8 opaque elements (before: one).

For on-change conditions (`onchange.rs`) a static value with no position
parameter is stable, a per-hero one changes with events, the rest stay
volatile.

## Decisions

* **Per hero, not per life.** The design named a per-life class; nothing
  in the simulator marks a life, and the two values are a hero's maxima.
* **The class lives in code, not the ledger.** A run that reads a
  stand-in already records `oracle:<value>` (unknown); the class changes
  what the stand-in is, not what the run relies on.
* **No in-game row.** The classes describe what kind of value each one
  is; the stand-in's value stays unknown either way, so there is nothing
  to measure for this change.

## Simulator outcomes

`tests/sim_bench.rs` over the OverPy corpus (793 runs, 5 repetitions),
phase2/main 98fdc80 against this branch:

| | |
|---|---|
| runs with another fingerprint | 572, in 72 of 100 programs |
| runs that change what runs (actions or values) | 476, in 61 programs |
| runs that end differently or at another tick | 28, in 6 programs |
| simulated work | 1 058 482 770 to 1 075 131 726 (+1.57%) |
| speed | 19.70 to 18.77 ns a value (one run each, same machine) |

The 28 changed endings were traced with a scratch test (not committed)
that prints where each run stops and the busiest rules:

* **Programs 11 and 15** (one program, two copies; 16 of the 28 runs).
  Rule "Game: Clean Up HUD Text" loops `Wait Until(Is Game In Progress)`,
  `Destroy All HUD Text`, `Wait Until(Is Between Rounds)`, `Destroy All
  HUD Text`, which spins without waiting when both hold. With a per-tick
  draw it first spun at tick 4 (skirmish, full), 1 (duel) or 0 (brawl);
  with `Is Between Rounds` held, it spins at tick 0 (skirmish, duel) or
  at the slow redraw that turns it true (tick 76 full, 388 brawl).
* **Programs 0 and 1** (brawl, 4 runs) overran the tick budget at tick
  281 in the base, in the Doomfist rule "Decay best defense shields",
  whose condition and loops read `Max Health Of Type`: a fresh draw each
  tick before, held per hero now. They run to the end.
* **Program 27** (4 runs) has a game-over branch that loops on purpose,
  `While(Global.toolate < 9)` with no wait (a "crash the server"
  ending). It reaches it at tick 352 instead of 356 (skirmish) and, in
  brawl, at tick 322 where it did not within the run before.
* **Program 93** (4 runs) overruns the tick budget in rule "Forward /
  Backward CPs in Menus", a `Loop If Condition Is True` without a wait
  whose condition reads `Throttle Of` (per tick, the same within a
  tick): at tick 611 in full (before: ran to the end) and 87 in brawl
  (before: tick 308, in another subroutine). Which held value led the
  run there was not traced.

Each run appears twice: the every-tick and on-change counting modes end
alike.

In game the two match values do not hold together, and a hero's maximum
does not change by itself; a stand-in knows neither. These endings are
outcomes of stand-ins, not findings about the programs, and not game
measurements.

## Compiled output

**The default compile output changes for 30 of 427 inputs; `--goal
speed` for 72.** Base: `overrust-p2main-98fdc80.exe`, built from
phase2/main 98fdc80. The 30 are the same in the default,
`--verbose-syntax` and `--portable` modes: `bench/out/opy_diff` 0, 1,
11, 15, 29, 31 to 34 and 93 (`.m.ovr` and `.ow`) and ten OverPy corpus
programs (the two Overwatch 1 Classic mains, the two `scrimtime.opy`,
five zombie survival snapshots, `parkour-framework/test2.opy`). With
`--goal speed` 72 differ, 45 of them only there; 3 of the 30 differ in
the default mode only. The cause is hoisting priced by the simulator's
profile, as in S2 pure values: `speed` always profiles, the default goal
(`balanced`) profiles when a move out of a loop costs elements
(`lib.rs`, `hoist`); these programs read oracle values whose stand-ins
now hold, so their profiles changed. The analysis (`analysis/facts.rs`)
is unchanged by the branch.

Every changed output was compiled by both builds and the two run against
each other with `overrust compare`: 162 of 162 behave the same. No W06xx finding changed
in any mode; decompile is identical (108 inputs); the OverPy corpus
compiles and migrates as before (95 and 99 compile, 96 and 97 migrate),
the ten programs above with different output, exit 0 in both.

## Checks

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` | clean |
| `cargo test --workspace --release` | 87 "test result: ok", 0 failed |
| `sim/oracle_tests.rs` (6), `oracle.rs` tests (3: every oracle value has a class, every class names one, numbers hash alike to the last bits) | pass |
| `docs/fidelity.md` regenerated (`BLESS=1`), fidelity tests | pass |
| `verify/load` unit tests, `bench/test_simbench_report.py`, `verify/load/gen.py --check` | 73 OK, 5 OK, OK |
| Compile compare (4 modes, 427 inputs), decompile (108), OverPy corpus | as above |
| Behaviour of the 162 changed outputs | 162 same |
| Corpus runs (793) | as above |

## Evidence

C:\OverRust-durable\evidence\s2-stable-oracle (SHA256SUMS): the corpus
runs before and after (`so-base.tsv`, `so-new.tsv`), `compare.txt`,
`behaviour.txt`, the qualification log, the scripts, and the two
binaries (`overrust-p2main-98fdc80.exe` built from phase2/main 98fdc80,
`overrust-s2so-2aa2b04.exe` from this branch).
