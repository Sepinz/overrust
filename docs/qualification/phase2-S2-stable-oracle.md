# Qualification: Phase II S2, stable oracle values and oracle lists

_2026-12-04, branch `p2s/stable-oracle`, rebased onto phase2/main
e238b8e (which adds `--explain` to the CLI only; compiler and simulator
as at 98fdc80, the base measured against). Second round, after the
review of b781d68. S2's "stable oracle values" and "oracle lists keep
their length" of
[docs/design/simulator-fidelity.md](../design/simulator-fidelity.md)._

## What is new

A value the simulator does not compute gets a stand-in drawn from a hash
of the value, its arguments and the seed (`Sim::oracle_typed`). Before,
the tick and the event player were hashed too, so every stand-in changed
every tick: `Current Map` was another map each tick. Now each of the 109
oracle values has a class (`sim/oracle.rs`, listed in
[docs/fidelity.md](../fidelity.md)) that says how long a draw holds:

| Class | Values | Holds | On-change |
|---|---|---|---|
| static | 16: map, mode, slot counts, hero lists, icons, the angle values of a direction, `Nearest Walkable Position`, `Spawn Points`; no action sets them | the run | stable (volatile with a vector parameter) |
| per player | 3: `Max Health Of Type`, `Max Ammo`, `Allowed Heroes` | while each player argument plays the same hero and no setter acts on it | volatile |
| not while the game is in progress | 5: setup, assembling heroes, waiting for players, between rounds, match complete | false throughout | event |
| slow | 25: statistics, the round, objectives, flags, statuses, `Weapon`, `Entity Exists` | 312 ticks (about 5 s), each value at its own tick, the same for every player | volatile |
| per tick | 60: positions, facing, movement, input, health, ammo, charge, time, load | one tick, as before | volatile |

The setters of the per-player values are `Set Max Health`, `Set Max
Ammo`, `Add Health Pool To Player`, `Remove All Health Pools From
Player`, `Remove Health Pool From Player` (it names a pool, not a
player, so it redraws for every player), `Set Player Allowed Heroes` and
`Reset Player Hero Availability`. Each one that acts on a player draws
that player's per-player stand-ins again. The phases are false because
the simulator's `Is Game In Progress` is always true and the
documentation's match phases exclude one another; that is read from the
documentation, not measured.

The classes are the simulator's reading of what each value is, **not a
measurement**. The value stays `oracle:<value>`, unknown, in the ledger,
as before, and no ledger entry is added. The ledger does not say that a
draw held: a rule gated on a static or slow stand-in now fires, or not,
for the whole run, by the seed, where before it fired on some ticks by
luck. A value given a player (or players) where it expects a position is
drawn per tick whatever its class.

The hash takes whole numbers exactly, other numbers to 15 bits of
mantissa, and -0 as 0. A stand-in no longer changes with an argument's
last bits (the f32 audit's finding); a coarser hash still splits at its
bucket edges.

List stand-ins keep a list's shape, **by assumption**:
* `All Heroes` holds every hero, and `Allowed Heroes` does too until it
  is set, then a drawn non-empty subset.
* The three role lists split every hero into three by the seed.
* A list of players is a subset of the players, as before.
* Other lists hold 1 to 8 opaque elements (before: one; 8 is arbitrary).

## Decisions

* **Per player, not per life or per hero.** The design named a per-life
  class; nothing in the simulator marks a life. The draw is keyed on the
  player (its slot, as an argument), the hero, and the setters, since
  the program can set all three values.
* **Phases follow `Is Game In Progress`.** A held `Is Between Rounds`
  drawn true beside an always-true `Is Game In Progress` froze programs
  11 and 15 in a state the game cannot reach (review H2).
* **The class lives in code, not the ledger.** A run that reads a
  stand-in already records `oracle:<value>`. Recording "held" too would
  mark nearly every run; the note and `docs/fidelity.md` say instead
  that held draws decide gated rules by the seed.
* **No in-game row.** The classes describe kinds of values whose results
  stay unknown either way; the phase rule rests on the documentation.

## Review of b781d68, and what changed

| Finding | Change |
|---|---|
| H1: per-hero and static values that actions set | per-player class, redrawn by the setters above; volatile for on-change |
| H2: held phase values freeze runs in an unreachable state | phases false while the game is in progress; 11 and 15 now run to the end |
| M3: hash of -0, NaN, large whole numbers, beyond f32 | whole numbers exact, -0 and NaN as 0, beyond f32 range hashed apart; tested |
| M4: players fed through non-vector parameters or arrays | `Allowed Heroes` (the only static value with a player parameter) is per player; players within arrays where a vector is expected read a position |
| M5: per-player keying and arrays of players | keyed on the player, its hero and its setters, players within arrays included; documented and tested |
| M6: held draws not in the ledger | stated here and in `docs/fidelity.md` |
| M7: list shapes read as facts | labelled assumptions in `docs/fidelity.md`, `oracle.rs` and the test names |
| L8, L9 | figures and wording below; no binary named "from this branch" that is not |

## Simulator outcomes

`tests/sim_bench.rs` over the OverPy corpus: 793 runs, 5 repetitions,
phase2/main 98fdc80 against bc25639. Each world runs under two counting
modes, every-tick and on-change; for the changed endings both modes end
alike, so the 28 runs are 14 worlds.

| | |
|---|---|
| runs with another fingerprint | 572, in 72 of 100 programs |
| runs that change what runs (actions or values) | 486, in 61 programs |
| runs that end differently or at another tick | 28 (14 worlds), in 6 programs |
| actions | 18 604 630 to 12 898 286 (-30.7%) |
| values | 1 039 878 140 to 1 056 996 950 (+1.6%) |
| array elements | 66 020 886 to 79 866 444 (+21.0%) |
| reevaluations | 610 695 116 to 600 590 372 (-1.7%) |
| simulated work (actions and values) | 1 058 482 770 to 1 069 895 236 (+1.08%) |

The changed endings were traced with a scratch test (kept with the
evidence, not committed) that prints where each run stops and its
busiest rules:

* **Programs 11 and 15** (one program, two copies; 16 runs). Rule "Game:
  Clean Up HUD Text" loops `Wait Until(Is Game In Progress)` and `Wait
  Until(Is Between Rounds)` with no other wait. It spun when a stand-in
  for `Is Between Rounds` was true (base: action limit at tick 0 to 4).
  With the phases false the runs end normally.
* **Programs 0 and 1** (4 runs). The Doomfist rule "Decay best defense
  shields" loops `While(Health > defense[3]) Set Player Health(defense[3])`.
  Here `defense[3]` is `Health` less (`Max Health` less a drawn `Max
  Health Of Type`), with the stand-in drawn between -100 and 100. When
  `defense[3]` is negative, health stays clamped at 0 and the loop
  cannot end. The base reached it at tick 281 in brawl; now it is
  reached at tick 64 in program 0 full and program 1 brawl, and program
  0 brawl runs to the end. The rule's own health pool actions draw the
  stand-in again. This explanation is from reading the code against the
  stopping line; the drawn values were not printed.
* **Program 27** (4 runs) has a game-over branch that loops on purpose,
  `While(Global.toolate < 9)` with no wait. It reaches it at tick 352
  instead of 356 (skirmish), and in brawl at tick 322, where before it
  did not within the run.
* **Program 93** (2 runs, full) overruns the tick budget at tick 611
  (before: ran to the end) in "Forward / Backward CPs in Menus", a `Loop
  If Condition Is True` without a wait whose condition reads `Throttle
  Of`. **Not traced further**: which held value led the run there is
  unknown. Program 93 brawl now ends as in the base.

In game the phase values exclude one another and a hero's maximum does
not change by itself; the stand-ins now follow the first and redraw on
the setters, but cannot know the values. These endings are outcomes of
stand-ins, not findings about the programs, and not game measurements.

## Compiled output

**The default compile output changes for 30 of 427 inputs; `--goal
speed` for 63.** Base: `overrust-p2main-98fdc80.exe`, built from
phase2/main 98fdc80, whose compiler e238b8e keeps. The same 30 change in
the default, `--verbose-syntax` and `--portable` modes:
`bench/out/opy_diff` 0, 1, 11, 15, 31 to 34, 67 and 83 (`.m.ovr` and
`.ow`), and ten OverPy corpus programs (the two Overwatch 1 Classic
mains, the two `scrimtime.opy`, four zombie survival snapshots, and
`z_uno.opy` with its decompiler copy). With `--goal speed`, 63 differ,
39 of them only there; 6 of the 30 differ in the default mode only.

The cause is hoisting priced by the simulator's profile, as in S2 pure
values: `speed` always profiles, and the default goal (`balanced`)
profiles when a move out of a loop costs elements (`lib.rs`, `hoist`).
These programs read oracle values whose stand-ins now hold, so their
profiles changed. The branch changes only `sim/`.

Programs 11 and 15 are now priced from runs that reach the end rather
than from an action limit at tick 0 to 4. Program 0 (full) and program 1
(brawl) are priced from runs that stop at tick 64, in the loop described
above.

Every changed output was compiled by both builds and the two run against
each other with `overrust compare`: 153 of 153 behave the same. That
check runs both outputs under the same stand-ins, so it shows that the
compiler kept behaviour, not that the stand-ins are right. No W06xx
finding changed in any mode, and decompile is identical (108 inputs).
The OverPy corpus compiles and migrates as before: 95 and 99 compile,
96 and 97 migrate. The ten programs above give different output, with
exit 0 in both builds.

## Checks

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` | clean |
| `cargo test --workspace --release` | 87 "test result: ok", 0 failed |
| `sim/oracle_tests.rs` (10), `oracle.rs` tests (6: classes, setters, hash edges, slow-draw edges), `onchange.rs` marking of oracle values | pass |
| `docs/fidelity.md` regenerated (`BLESS=1`), so its class list is `oracle_values()`; the fidelity test compares the two | pass |
| `verify/load` unit tests, `bench/test_simbench_report.py`, `verify/load/gen.py --check` | 73 OK, 5 OK, OK |
| Compile compare (4 modes, 427 inputs), decompile (108), OverPy corpus | as above |
| Behaviour of the 153 changed outputs | 153 same |
| Corpus runs (793) | as above |

## Evidence

C:\OverRust-durable\evidence\s2-stable-oracle-r2 (SHA256SUMS): the corpus
runs (`so-base.tsv` at 98fdc80, `so-fix1.tsv` at bc25639), `corpus.txt`,
`compare.txt`, `behaviour.txt`, the qualification log, the scripts, the
scratch stop test, `overrust-p2main-98fdc80.exe` (built from phase2/main
98fdc80) and `overrust-s2so-bc25639.exe` (built from bc25639, the
branch's code; later commits change docs only). The first round
(b781d68) is in C:\OverRust-durable\evidence\s2-stable-oracle.
