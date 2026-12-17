# Migrating real OverPy modes: a study of two programs (E2)

_2026-12-17, branch `phase3/e2-migrate` from `main` (`f18f98b3`,
1.0.0-rc.5). All figures come from a release build of that commit
(`cargo build --release -p overrust-cli`). No compiler source was changed;
every compiler or tool problem met is logged here instead. The programs
are third-party code: this document holds only aggregates and short
descriptions. The migrated and refactored sources stay outside the
repository (see "Where the work lives")._

## Summary

- Two MIT-licensed programs from the OverPy corpus were migrated with
  `overrust migrate`, checked against OverPy's own output with
  `overrust compare`, and then refactored by hand onto OverRust idioms
  (enums, `const`, typed variables, `#[each]`, helpers, `std::timer`,
  `std::entity`) with behaviour kept.
- **`migrate` works.** Both programs compiled without hand edits, and the
  raw migrated source behaves the same as OverPy's build in all five
  simulator worlds, for 10 s and for 300 s.
- **The raw migration is not idiomatic and can be larger.** On the bigger
  program it is **+156 elements (3810 → 3966, +4.1%)** at the default
  goal, almost all of it from one translation (switch fall-through, F1).
  It drops every `#!define` name (104 on that program), types every
  variable `Any`, and hides one real type error behind `as Any`.
- **The refactor pays off in size where std is not used for HUDs.**
  Against OverPy's build: Pick Your Boss Battle **−211 elements (−5.5%)**,
  ow-ahehn **−131 elements (−8.7%)** in the variant with plain HUD
  actions. Rules fall by a quarter to a third, global variables fall.
- **`std::entity::Hud::create` is the expensive piece:** ow-ahehn on
  `Hud::create` is **+760 elements (+56%)** against the same refactor
  with plain `create_hud_text` (about 20 elements per text, F4).
- **Work per second is about the same, with two measured exceptions**
  (both on Pick Your Boss Battle): a `Countdown` condition costs **+17%
  condition values per second** in brawl against the chased variable it
  replaced (F6), and computing HUD strings live instead of storing them
  costs **+31% reevaluations per second** in the full world (R2).
- **Defects found: 6 confirmed in the originals** (4 in ow-ahehn, 2 in
  Pick Your Boss Battle), each kept in the refactor and pinned by a
  gameplay `#[test]` or a simulator run, plus 4 more found by reading
  that were not tested.
- **The biggest friction was in the tools, not the language:** `compare`
  cannot check a refactor that renames variables or moves a timer to
  `Countdown` (F5), so a 40-line script was needed to finish the check.

## Programs opened

Session 2 treats these as development data. Each repository is pinned by
commit in `bench/opy_corpus.tsv`; its licence was checked before any
other file was read (see "Licence check").

| repository | commit | path | licence | what was read |
|---|---|---|---|---|
| Equivocatorrr/Pick-Your-Boss-Battle | `93b520443ef3721f0a91b77b67174bd6cb52ba2d` | `Pick Your Boss Battle.opy` | MIT (Philip Haynes) | whole program; migrated and refactored |
| anyingiit/ow-ahehn | `65e9dffa8b76437be4084074654668f67a93a65b` | `main.opy` | MIT (anyingiit) | whole program; migrated and refactored |
| OWBastion/plants-vs-zombies | `fda2b9a1134bff0744e54fff242c0988033f0f09` | (file list only) | Apache-2.0 | file names, line counts and the licence-notice lines; program text not read |
| CaptCaptain/SurviveTheDisastersOW | `22705aaf3f947dc460414bf13e1d8151653ea4c5` | (file list only) | BSD-2-Clause | file names, line counts and the licence-notice lines; program text not read |

The GPL-3.0 repositories (bkan0n/workshop-skills, WallerTrevor/zombies,
Zezombye/overpy, VivareVeritas/overformat) were not opened at all.

### Licence check

For each permissive repository, `HEAD` of the clone equals the pinned
commit, and the sha256 of the licence file in the working tree equals
`licence_sha256` in the manifest. This held for all 16 permissive
repositories. The hash of the same file taken with `git show
<commit>:<file>` does **not** match. The cause is almost certainly
line-ending conversion: the manifest hashed the checked-out file, not
the blob. The manifest should say which one it hashes. Neither chosen
program has a per-file licence notice that differs from its repository
licence.

### Why these two

Candidates were ranked by metadata and by black-box tool reports
(`overrust stats` run on each file by path, OverPy's own element count).
The aim was a real, substantial mode that would use std's areas (round,
timer, zone, entity, ui).

- **Pick Your Boss Battle** (1308 lines, 3810 elements in OverPy's build,
  89 rules, 22 subroutines): a full mode. It has a boss vote, a
  perk-and-boon picking wheel with a countdown, a wager board, timers and
  many HUD lines. It is the largest permissive program that `migrate` and
  OverPy both handle without repository scripts.
- **ow-ahehn** (278 lines, 1499 elements, 24 rules): a hit-list mode with
  whitelist and blacklist variants, a power counter and a HUD-heavy
  layout. It is small enough to probe completely, and it tests `migrate`
  on non-ASCII strings.

Rejected: plants-vs-zombies needs a `#!postCompileHook` JavaScript file
from the repository, and repository code was not to be run.
SurviveTheDisastersOW fails to parse in OverRust (`3PC`, E0901, 61
errors; logged as T4). Programs under `references/` folders were skipped
because they may be third-party. A 593-element program was skipped as
too small.

## Method

1. **Three builds per program.** (a) OverPy's output, from OverPy's own
   build through `bench/opy_reference.js`, saved as `.ow`. (b) `overrust
   migrate` output compiled as is. (c) The hand refactor.
2. **Behaviour.** `overrust compare <opy.ow> <ovr> --scenario all` and
   `--scenario bots`, at 10 s and at 300 s. Where `compare` could not be
   used (F5), `effects_diff.py` was used instead. It runs `overrust
   simulate --json` on both sides in all five worlds and compares every
   effect in order (tick, action, evaluated arguments), leaving out only
   `Chase … At Rate` and `Stop Chasing`. As a control, it reports
   migrated against OverPy as the same, as `compare` does.
3. **Sensitivity.** One constant was changed in each refactor (ow-ahehn:
   the power limit, and one death-cause value; Pick Your Boss Battle: the
   ultimate-charge multiplier). Each mutant must differ, and each did. For
   ow-ahehn a probe (forced heroes from the list, kills, held hotkeys,
   resurrects) was added to both migrated and refactored. They compare the
   same in all worlds at 90 s, and the duel world reaches power 3 and the
   batch-kill message.
4. **Gameplay tests.** `#[test]`s in a `tests.ovr` next to each refactor:
   5 for ow-ahehn and 4 for Pick Your Boss Battle, all passing.
5. **Measurement.** Elements, rules, conditions, actions and variable
   slots come from `overrust stats --json`, at the default goal and at
   `--goal size`. Work per second comes from `overrust cost --json`
   (on-change-strict model, 60 s, all worlds). Lines of source count
   non-blank, non-comment lines.

## Numbers

### Pick Your Boss Battle

| build | elements | rules | conditions | actions | global vars | player vars | subroutines | lines |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| OverPy's build | 3810 | 89 | 148 | 418 | 27 | 11 | 22 | 1018 (.opy) |
| `migrate`, default goal | 3966 | 89 | 148 | 558 | 28 | 11 | 23 | 1580 |
| `migrate`, `--goal size` | 3872 | 98 | 148 | 485 | 28 | 11 | 23 | 1580 |
| refactored, default goal | **3599** | 67 | 148 | 362 | 24 | 16 | 1 | 1030 + 58 tests |
| refactored, `--goal size` | 3595 | 69 | 148 | 364 | 24 | 16 | 1 | |
| refactored with chased timers instead of `Countdown` | 3577 | 67 | 148 | 364 | 24 | 16 | 1 | |

Work per second (60 s, on-change-strict):

| build | full: actions | full: values | full: condition values | full: reevaluations | brawl: condition values | brawl: reevaluations |
|---|---:|---:|---:|---:|---:|---:|
| OverPy's build | 3552 | 31430 | 56898 | 9724 | 51539 | 10996 |
| `migrate` (both goals) | 3552 | 31427 | 56898 | 9724 | 51539 | 10996 |
| refactored | 3576 | 32505 | 57865 | 12829 | 60343 | 13333 |
| refactored, chased timers | 3576 | 31475 | 56919 | 12735 | 51560 | 13240 |

### ow-ahehn

| build | elements | rules | conditions | actions | global vars | player vars | lines |
|---|---:|---:|---:|---:|---:|---:|---:|
| OverPy's build | 1499 | 24 | 25 | 156 | 14 | 7 | 237 (.opy) |
| `migrate` (both goals) | 1473 | 24 | 26 | 151 | 15 | 7 | 795 |
| refactored on `Hud::create` (both goals) | 2128 | 15 | 26 | 415 | 8 | 9 | 298 + 111 tests |
| refactored, plain `create_hud_text` (both goals) | **1368** | 15 | 26 | 139 | 8 | 9 | 295 |

Work is the same within noise for all four builds: full world 331
actions/s, about 1341 values/s and 23.5k condition values/s. Reevaluation
is 18745/s for OverPy's build and the migrated build, and 18183/s for both
refactors (−3%).

OverPy reports 1467 elements for ow-ahehn by its own count. OverRust
reads OverPy's `.ow` as 1499. OverRust compiling the `.opy` directly
gives 1499 and 3811.

### Behaviour checks

| pair | result |
|---|---|
| OverPy's build vs `migrate`, both programs | same in skirmish, duel, full, brawl, bots at 10 s and 300 s (`compare`) |
| OverPy's build vs ow-ahehn refactor (both variants) | same in all five worlds at 300 s (`compare`) |
| ow-ahehn migrated + probe vs refactored + probe | same in all worlds at 90 s; both mutants differ in duel |
| OverPy's build vs Pick Your Boss Battle refactor (both variants) | same in all five worlds at 300 s, by `effects_diff.py`: 1283, 176, 4860, 25433 and 1283 effects. `compare` cannot judge it (F5) |
| Pick Your Boss Battle mutant (multiplier 2 → 3) | differs in `full` at effect 490 |

## Defects found in the originals

Each confirmed defect is kept in the refactor, marked `DEFECT`, and pinned
by a test, so a later fix is a deliberate change.

| id | program | defect | how found | confirmed by |
|---|---|---|---|---|
| A1 | ow-ahehn | The mode-name HUD adds a string to `null`, so it shows the mode as "0". OverPy warns (`w_string_concat`); `migrate` silenced the type error with `as Any`. | typing the refactor | simulator: the HUD text differs from the intended one |
| A2 | ow-ahehn | Drawing by role rounds the list size up to a multiple of 3, so a list of 1 holds 3 heroes. | reading, then a test | `#[test]` |
| A3 | ow-ahehn | The death cause is not reset when no case matches, so the "assassinated" message repeats for unrelated deaths. | reading, then a test | `#[test]` |
| A4 | ow-ahehn | The HUD lists only 32 heroes (the 2020 roster), but the draw uses every hero; the simulator drew three heroes with no HUD line. | test | `#[test]` |
| P1 | Pick Your Boss Battle | The ultimate-charge boon and perk remember the highest charge and never lower it. Once an ultimate is spent, the boost never fires again. | reading, then a test | `#[test]` on the shared guard (the simulator does not model ultimate charge, T2) |
| P2 | Pick Your Boss Battle | A self-resurrect boon is described as "+3", but each resurrect spends a whole boon; two deaths take one boon to −1. | reading, then a test | `#[test]` |

Found by reading, not tested:

- **ow-ahehn:** after the change-hero hotkey, the respawn time stays at
  0.5 s for good. The batch-kill classification relies on the attacker of
  a kill with no killer, which is not known in game.
- **Pick Your Boss Battle:** the perk and boon `switch`es have no `break`,
  so one pick runs up to 14 string-update subroutines (P4; display only).
  The invisibility rule's condition reads a chased variable, which OverPy
  warns about for Overwatch 2 (`w_ow2_rule_condition_chase`); the refactor
  reads a `Countdown` instead. OverRust's static analysis reports W0608 on
  three globals read after a wait in each-player rules. Since only one
  player (the boss) runs those paths, they look benign.

## Friction, ranked by cost

### F1. `migrate` turns switch fall-through into duplicated if/else chains: +155 elements

OverPy compiles a fall-through `switch` to one Skip table. `migrate`
rewrites each case as an if/else-if branch that repeats every call it
falls through to. On Pick Your Boss Battle this takes "Pick Perks Player
UI" from 330 to 448 elements and "Pick Boons Player UI" from 300 to 337:
**+155 of the +156 elements** the raw migration costs, and most of the
+140 actions. `--goal size` wins back 94 elements by outlining, at the
price of 9 more rules. Behaviour is right.

### F2. `migrate` expands every `#!define`: 104 names lost

All 104 defines of Pick Your Boss Battle become literals. Array slots lose
their names (a perk becomes slot 11), and tuning values become bare
numbers. Restoring them took 30 `const`s and 3 enums, the largest part of
the refactor's reading time. There is no cost in elements (constants fold
either way). The cost is the readability of every migrated program that
uses defines.

### F3. `migrate` emits `Any` everywhere and hides type errors with `as Any`

All 38 + 22 variables are typed `Any`. Conditions are wrapped as `(…) !=
false` (15 + 10). An `#[index(n)]` sits on every variable, and default
arguments are written out. The `as Any` casts silenced the one real type
error in the two programs (A1): the error only came back when the
refactor removed the cast. Measured cost: one shipped defect hidden. A
migrated `as Any` should carry a `TODO` comment, or a lint should flag it.

### F4. `std::entity::Hud::create` costs about 20 elements per text

The checked creation reads the text count before and after each create.
For ow-ahehn's 38 texts that is **+760 elements and +276 actions (1368 →
2128, +56%)**, which takes the refactor from 131 elements below OverPy's
build to 629 above it. Work per second is unchanged (it runs once). A
mode with many static HUD texts cannot afford it. An unchecked form, or
one check per batch, would remove the cost.

`std::ui` did not fit either program. It ties font to slot (`top` is a
header, `right_for` is the body text). It fixes reevaluation at
VisibleToAndString and gives unused colours as White where OverPy gives
null, so on ow-ahehn's three right-side lines it differs from the
original in argument 6. On Pick Your Boss Battle every HUD needs String
reevaluation, VisibleAlways spectators and body text on the left. None of
those can be expressed.

### F5. `compare` cannot check a refactor that renames a variable or moves a timer to `Countdown`

`compare` counts `Chase … At Rate` as an effect and compares the variable
name argument. Renaming `Timer` to `pick_timer` makes it report a
difference at effect 0. A `Countdown` stores an end time and chases
nothing, so the effect streams can never line up. The check needed a
40-line script (`effects_diff.py`, method step 2) and two extra full
simulator passes per world.

One more problem with no known cause: on the variant with chased timers
and the original names, `compare` reports `full` as different at effect
489 and prints argument 9 as `Enum(EnumId(26), 1) and Enum(EnumId(26),
1)`, the same value on both sides. `effects_diff.py` finds every effect
argument equal there. Either `compare` compares something it does not
print, or it reports the wrong argument.

### F6. `Countdown`: +17% condition values per second, and it cannot hold a value before it starts

Pick Your Boss Battle's two timers moved to `Countdown`. Measured against
the same refactor with chased variables: **+22 elements**, and condition
values per second **+8783 in brawl (+17%), +2733 in skirmish (+16%),
+946 in full (+2%)**. Almost all of it is the invisibility rule, whose
condition becomes a comparison with the elapsed time, which changes every
tick. A chased variable reaches 0 once. The payload respawn timer could
not move at all: the board must show "30 s" before the timer runs, and a
`Countdown` has no value before `start` (koth's F2 met the missing pause
too).

### F7. Language gaps met in the refactor

Each one cost a workaround but no elements:

- A catalog enum such as `HudLocation` cannot be named as a parameter
  type (E0301), so the HUD helpers take `Any`.
- `reevaluation` must be a literal (E0451), so a helper cannot pass it
  through. Pick Your Boss Battle keeps its one HUD with no reevaluation
  as a separate rule, outside its `#[each]` group.
- An enum cannot index an array (E0402). Every `perks[Perk::X]` is
  written `perks[Perk::X as Number]` (11 places), or goes through an
  accessor.
- `std::round::Round`'s three fixed phases do not fit a five-phase mode
  (lobby, boss vote, picking, starting, playing). A local `Phase` enum
  replaced three bool flags (koth's F1, again).

### F8. Simulator limits met while writing tests

- Ultimate charge is an oracle, so `set_ultimate_charge(p, 100)` reads
  back as an arbitrary value. The P1 test pins the guard function both
  rules share instead of a played game.
- The game mode's own respawn revives a killed player before a
  self-resurrect test can act. The test must disable built-in respawning.
- `players_in_slot(1, Team1)` gave `null` in a 4-player test; picking
  from `all_players()` worked.
- A full picking flow takes 125 s of simulated time. The test runs at
  that speed and does not time out.

### R1/R2. Trade-offs of the refactor itself (not friction)

- R1. Removing the 22 string-building subroutines and their stored strings
  (they are computed live in the HUDs through a `match` that folds per
  `#[each]` alternative) saves most of the elements and rules.
- R2. The cost of R1 is work: reevaluations per second rise **+31% in the
  full world (9724 → 12735 with chased timers)**, mainly from the Scale,
  Wager and Health Absorption HUDs. A mode with a tight reevaluation
  budget would keep stored strings.

## Tooling problems logged (no fix on this branch)

- **T1.** Logged as F5 above.
- **T2.** Logged as F8 above.
- **T3.** The licence manifest hashes the working-tree file, not the
  committed blob, and does not say so.
- **T4.** The parser rejects `3PC`-style tokens that OverPy accepts
  (E0901, 61 errors on one corpus program).
- **T5.** In the default worlds a forced `start_holding_button` in a probe
  is overridden by the worlds' random input. This is an observation, not
  a defect, but a probe must use the duel world or a test to drive
  buttons.

## Suggestions, ranked

1. **`migrate`: translate fall-through `switch` without duplicating
   cases.** Use a Skip table or a shared tail (F1, +155 elements, 4.1% of
   a 3.8k-element mode).
2. **`compare`: a mode that ignores chase actions and maps renamed
   variables,** and print the argument that really differs (F5). Without
   it, any refactor of a timer or a rename needs a hand-written check.
3. **`std::entity`: an unchecked `Hud::create`, or one check per batch**
   (F4, about 20 elements per text, +56% on a HUD-heavy mode).
4. **`migrate`: keep `#!define`s as `const` and enum-like groups,** and
   type variables where the uses agree (F2, F3).
5. **`migrate`: never emit a bare `as Any` over a type error.** Emit a
   comment with OverPy's warning, or keep the error (F3: it hid A1).
6. **`std::timer::Countdown`: a value before `start`** (a `set` or
   `hold`), and a cheaper `is_done` condition, for example a rule that
   fires once at the end time instead of comparing every tick (F6, +17%
   condition values).
7. **Language:** allow catalog enums as parameter types, a `const`
   parameter for `reevaluation`, and enum indices without `as Number`
   (F7).
8. **`std::ui`: separate font from position, and accept reevaluation,
   spectators and null colours** (F4).
9. **Simulator:** model ultimate charge, and document the default
   respawn in tests (F8).
10. **Manifest:** state that `licence_sha256` is the checked-out file's
    hash (T3).

## Where the work lives

Under `C:/OverRust-durable/e2/<program>/`, outside the repository, as the
licence rule requires: the original (`orig/`), OverPy's build (`opy.ow`),
the raw migration (`migrated/`), the refactor with its tests and variants
(`refactored/`), the probes (ahehn `probe/`), measurements
(`measure.jsonl`), the licence file, and an `ATTRIBUTION.md` (repository,
commit, authors, licence). The measuring scripts (`measure.py`,
`effects_diff.py`) and the last verification log are in
`C:/OverRust-durable/e2/`. Whether the migrated projects are published is
the owner's decision.
