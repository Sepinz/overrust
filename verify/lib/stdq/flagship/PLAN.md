# Qualification plan: the flagship mode (E1)

E1 (docs/design/phase3.md): "an original team objective mode built on the
koth port, `entity` and `ui`, played in game, the basis of the tutorial and
published on workshop.codes". On 2026-12-17 there is **no flagship branch**
(`git branch -r`); `hooks.py` is exercised on the stand-in
`examples/koth-std` with `spec.example.json`. Nothing here is run in game
without the owner's approval.

## 0. Register first

Before the mode is measured, its specification is registered (phase3.md E4:
"metrics and modes are registered before the work they measure"): a
`spec.json` in the shape of `spec.example.json`, committed with its date,
holding (a) the correctness scenarios as spec rows with the test file that
checks each, (b) the budgets, (c) the load scenarios and targets. Q-F1 asks
Session 1 where the specification is. The qualification compares the mode
with that registered file only; a target changed after a measurement is
reported as changed, never silently.

## 1. What to measure

| Area | Measure | Tool | Pass when |
|---|---|---|---|
| Correctness | each spec row as an `overrust test` scenario appended to the mode (setup → play → score → win, the objective's capture and contest, overtime if any, death, a bot's join and leave mid-round, round reset, the text and entity caps reached by a full lobby) | `hooks.py` correctness | every scenario passes; each lists the ledger rows it rests on (unknown or contradicted rows are named in the report, as interaction I2-I6 do for `cond.sampled`) |
| Library contracts in use | every std call the mode makes is inside its contract (no probe-only behaviour relied on: e.g. `extend` on a done countdown, `contains` of the dead, a 3D circle on uneven ground) | review against contracts/ plus `overrust stats --by-function` call list | none relied on, or the reliance is a question answered by Session 1 |
| Identity | the mode compiles to the same bytes with and without its tests, default and `--goal size` | `hooks.py` identity, `identity.py` | identical |
| Elements | `stats` elements; heaviest rules | `hooks.py` resources | within the spec's budget and 32,768 |
| Variables | global and player variables, struct fields counted (friction F1, F3) | same | within budget and 128 each |
| Subroutines | used | same | within budget and 128 |
| Texts and entities | the peak in use: fixed HUD + per-player texts x 12 + bars; ring/icons + per-player effects x 12; read by a scenario's asserts with a full lobby (`text_count()`, `entity_count()`, `texts_free`, `entities_free`) | scenario tests | below 128 each with the spec's reserve |
| Server load, primary | `overrust cost` per scenario (skirmish, full, brawl, and the `bots` world), 60 s: the registered work units (T1's units: an action 1, a value 0.25), per condition model, with the busiest tick | `hooks.py` load `registered` | within the spec's target; clipping none |
| Server load, secondary | the same runs with `--prices fitted-2026-12-13`: load and both intervals, and the classes not priced | `hooks.py` load `fitted_experimental` | reported only, labelled experimental and not validated (owner decision 2026-12-13); never a pass/fail |
| In game | a played match: the paste imports, Script Diagnostics clean, the spec's scenarios by eye, `Server Load Average`/`Peak` sampled each second in a full lobby (the E8 reading verify/lib's README asks for) | a sheet like pastes/SHEET.md | with the owner's approval only |

## 2. How to compare with the specification

* Each spec row maps to one or more scenario tests (`spec_rows` in the spec);
  the report lists rows without a test as **uncovered**.
* Numbers are compared with the registered budget and, for regressions, with
  the previous qualified build (`budgets.json` style): a growth is a finding
  to explain, not a failure to re-bless.
* Against the koth port (its base): `overrust compare examples/koth-std/main.ovr
  <flagship>` is not expected to be equal (a new mode); instead the report
  puts the two `stats` and `cost` side by side, as the friction log did.
* Probes from contracts/ that the mode's behaviour depends on are run in the
  mode's context (e.g. a hill on a slope: Q-Z1) and listed.

## 3. Harness hooks to add once Session 1 has a branch

1. `spec.json` beside the mode (registered first, section 0), and its scenario
   test files under `verify/lib/stdq/flagship/scenarios/`.
2. Add the mode to `identity.CASES` (with its scenario appendix) and to
   `budgets.json` (bless after review): then `run.py all` covers it.
3. A `bots`-world scenario set: bots join and leave mid-round (as arena I6).
4. `hooks.py --overrust <build> --spec <spec> --out <dir>` per candidate
   build; its JSON report goes to the evidence folder with the binary sha256.
5. The in-game sheet for the played match, written from the spec once it is
   registered, PREPARED, NOT RUN.

## 4. Stand-in run (2026-12-17, r8-dec9ee20, examples/koth-std)

`hooks.py` with `spec.example.json`: 0 failures. Scenario 2 of 2 tests pass;
identical with and without them; 838 elements, 25 global and 6 player
variables, 2 subroutines. `full` world, 30 s: 148.9 work units per second
(actions and their values); fitted, on-change-strict, 5.66 load
(interval 2.88-8.45, with the assumed-0 bounds 2.17-9.15), not validated.
These are the hooks' smoke test, not a qualification of koth.
