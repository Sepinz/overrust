# Test plan: the std libraries not yet qualified

Scope: `std::timer`, `std::round`, `std::zone` (first), then `std::players`,
`std::hud`, `std::math`, `std::vec`, `std::array`, and `modifiers` when it
exists. `std::entity` and `std::ui` are qualified by verify/lib (lib-qual-2);
here they appear only in interaction tests. Candidate: origin/phase3/rc5-docs
dec9ee20; binary `C:\OverRust-durable\bin\left-rounds\r8-dec9ee20.exe`
(sha256 4b2af84e...). Black box: expected values come from the contracts
(contracts/), written from the docs, never from the library source.

## Layers

| Layer | What | Where | Verdict |
|---|---|---|---|
| 1 Properties | seeded random inputs and operation sequences; math/vec/array checked twice per case (constant arguments the compiler may fold, and variables the simulator evaluates) against `refs.py`; timer/round sequences against a shadow kept from the docs' words; zone geometry with 12 placed players | `gen_props.py` | regression |
| 2 Limits | every documented limit, and 0 to 3 steps below and above it (ticks for time, cm and m for distance, 32-bit steps at 1e8, slots at the text and entity caps, players per team, array lengths); the exact boundary is a probe where float rounding or an unknown ledger row decides it | `gen_limits.py` | `limit_*` regression, `probe_*` reported |
| 3 Interaction | `modes/arena.ovr`: round + timer + zone + ui + entity + hud + math + vec in one mode with the E1-E3 and U1-U2 glue rules; 7 scenarios (budgets add up, holding scores, contested, round end resets, death, leave sweeps both pools, cooldown) | `interact.py`, `modes/arena_tests.ovr` | regression; lists the ledger rows each test rests on |
| 4 Budgets | elements, rules, conditions, actions, global and player variables, subroutines per mode (arena, koth-std, the ui and entity examples) against the game's limits and `budgets.json`; texts and entities in use read in game terms by I1 | `budgets.py` | regression (growth is a finding) |
| 5 Identity | each mode compiles to the same bytes with and without a test appendix that writes the mode's globals, repeats its calls, and `use`s a module the mode does not; default and `--goal size` | `identity.py`, `modes/*_tests.ovr` | regression |
| 6 Game | what the simulator cannot settle: pastes S1 (clock, numbers), S2 (zone and players with bots) | `pastes/` (SHEET.md) | prepared, not run |

`test_stdq.py` checks the harness: determinism (same seed, same bytes), the
references, that every `probe_`/`limit_` row names a contract row and every
cited question is listed, the paste hashes and the filter string, and (with
`$OVERRUST`) that mutants of the expected side fail (the checker can fail) and
that the identity check sees a real change.

## Per library

### std::timer (contracts/timer.md)
* Properties: 6 sequences x 30 steps per seed of start/of/stop/extend (while
  running)/cooldown start/reset/stopwatch restart/waits of 1-100 ticks, every
  step checking is_running/is_done, remaining, seconds_left, cooldown
  is_ready/remaining/fraction, stopwatch elapsed (skipping 0.05 s around a
  boundary, which layer 2 owns).
* Limits: T2 (s <= 0), T3 (N = 0, 1, 3, 10, 60 s ± 1..3 ticks), T4 (the
  0.001 s drop ± 1..3 tenths of a millisecond), T5 (the end ± 1..3 ticks), T7,
  C2, C3 (fraction with seconds 1..7 around 4 s used), C4, S1 (show at
  125..128 texts).
* Not settleable anywhere: the 32,768 s clock limit (contract only).
* Game: S1 K0-K4, K6, K9, K10.

### std::round (contracts/round.md)
* Properties: 4 sequences x 30 steps per seed, all transitions, every step
  checking the three phase predicates, number and phase_time.
* Limits: R1, R3, R4 (0..3 `next()`), probes R5 (orders), R6 (no initialiser).

### std::zone (contracts/zone.md)
* Properties: 12 cases per seed of a random circle (on its own plane) and box
  with 12 placed players: contains (circle, box), holders per team, players,
  held_by_one.
* Limits: Z2 (radius ± 1..3 cm and m), Z4 (holder counts 0/0..2/3), Z3, Z5,
  Z6 (each face ± 1..3 cm), S2 (show at 125..128 entities); probes Z1 (height),
  Z3b (dead), Z7 (radius 0, negative), Z8.
* Game: S2 Z0-Z2, Z6.

### std::players, std::hud, std::math, std::vec, std::array
* players: P1-P5 limits (dead nearest, empty team, last alive, radius ± 1..3 cm),
  P6 probe; S2 Z3-Z5 in game. P1 fails today: the defect (Q-P1).
* hud: S1 limits (one text, none at the cap); H3 is a docs question.
* math/vec/array: 10 + 8 + 4 functions, 20-25 cases each per seed, fold and run;
  limits M9, M11 (1e8), V5, A1; probes M1, M3-M8, V3, V7, A2; S1 K5, K7 in game.

### modifiers
Pending: contracts/modifiers.md lists the rows and the checks to run once it
lands (stack model properties, limits at each documented bound, an arena-style
interaction with timer/entity/round, budgets, identity, a paste S3).

## Hooks for the next library or candidate

* New std module: add a `<lib>_program` to `gen_props.ALL`, a `<lib>_limits`
  to `gen_limits.programs()`, a contract with `| Row |` tables, and its
  questions; `test_stdq` then enforces the links.
* New candidate: rerun `run.py all` with its binary; `budgets.py` flags growth;
  re-bless only after review.
* Session 1's own glue rules change: arena.ovr copies them verbatim; diff the
  docs' blocks against it.

## Running

```sh
export OVERRUST=C:/OverRust-durable/bin/left-rounds/r8-dec9ee20.exe
python -I verify/lib/stdq/run.py all --out <scratch dir> --seed 1     # every layer, report.json
python -I verify/lib/stdq/run.py props --out <dir> --seed 2           # one layer, another seed
python -I verify/lib/stdq/test_stdq.py                                # the harness's own tests
python -I verify/lib/stdq/pastes/build.py                             # rebuild the pastes (never runs the game)
python -I verify/lib/stdq/flagship/hooks.py --spec <spec.json> --out <dir>
```

Every overrust run has a time limit (120 s; `cost` 600 s) and is killed on
expiry.

## Results on rc5-docs dec9ee20 (r8-dec9ee20), 2026-12-17

| Layer | Result |
|---|---|
| Properties, seeds 1-5 | all pass (per seed: 500 math, 320 vec, 20 array, 180 timer, 120 round steps, 12 zone cases x 12 players) |
| Limits | 147 regression rows: 145 pass, 2 fail (`limit_p1_*`, the nearest_enemy defect); 49 probes: 33 hold, 16 do not (each is a question) |
| Interaction | 7 of 7 pass; they rest on cond.sampled (contradicted), cond.volatile (unknown), entity.reevaluation (assumed) |
| Identity | identical for arena, koth-std, the ui and entity examples, default and `--goal size` |
| Budgets | all within the game's limits; budgets.json blessed from this run |
| Pastes | S1, S2 built; simulator smoke test passes every control row (bots scenario) |

Evidence copy: `C:\OverRust-durable\evidence\phase3-lib\stdq-2026-12-17\`.
