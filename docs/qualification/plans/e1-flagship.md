# Qualification plan: E1 flagship mode

_2026-12-17. Written by the qualification session (Session 2) before E1 is
built, so the measures are registered ahead of the work they judge
([phase3.md](../../design/phase3.md), E4: "metrics are registered before
the work they measure"). E1 is "an original team objective mode built on
the koth port, `entity` and `ui`, played in game, the basis of the
tutorial and published on workshop.codes" (phase3.md, E1; M2 exit
criterion). Until E1 exists, every step below runs on `examples/koth-std`
as a stand-in, so the harness is proven before it judges E1._

The released reference is 1.0.0-rc.5 (`f18f98b3`, the binary
`rc5.exe`, sha256 `8f05f776…`). The Phase III competitive baseline
(`phase3/bench`, `2cccb6b`) is not changed by anything here.

## What is judged

Four parts, each with a verdict of PASS, KNOWN (only recorded and
accepted limits) or FAIL, and the evidence for each number. A number
without a reproduction command does not count.

### 1. Correctness

| Check | How | Pass when |
|---|---|---|
| C1 Own tests | `overrust test` on E1, every goal (default, `--goal size`, `--no-opt`) | every test passes in every goal; each rule of the mode is reached by at least one test or scenario (coverage from `trace`) |
| C2 Goals agree | `overrust compare` of the default build against `--goal size`, `--no-opt` and `--experimental all`, over the scenarios of C3 | no behavioural difference |
| C3 Scenarios | scripted simulator runs: full lobby, one player, bots joining and leaving mid-round, a capture, contested hill, overtime, match end, a player leaving while capturing | final state and the event log match the scenario's written expectation (assertions, not snapshots) |
| C4 Hazards | `overrust analyze` | no hazard, or each one explained in the friction log |
| C5 Release identity | compile with rc.5 and with the candidate compiler that ships E1 | output identical, or every difference explained by a qualified change |
| C6 Test adequacy | plant single faults in E1's *source* (a wrong comparison, a missed reset, an off-by-one timer, a wrong team), 15 or more, and run C1+C3 | at least 80% caught; each survivor classified (equivalent, or a missing test that is then added) |
| C7 Qualification oracles | `verify/qual` checks that take a program (`frozen`, determinism, termination, budgets) on E1 | no new finding |
| C8 In game (needs the owner's approval for a sitting) | paste each goal, Script Diagnostics against `stats`, a played round with the scenario checklist | element counts equal; no Workshop error; the checklist holds |

### 2. Resources

Reported for each goal, against the Workshop limits, against koth-std and
against the original koth where the comparison is fair. Headroom is
reported, not targeted, until the owner sets targets.

- elements (of 32,768), rules, conditions, actions;
- global and player variables (of 128 each), with shared temporaries and
  hoisted ones separated (`stats --variables`);
- subroutines (of 128) and the room left for a test's build (E0476);
- the largest rule against the 98 KB limit (W0503's model, and the
  in-game reading when a sitting happens);
- texts, effects and other entity counts at their peak in C3's scenarios
  (the game keeps 128 texts);
- elements per library call (`stats --by-function`, `std-costs.md`).

### 3. Performance

- Server work in the registered work units (the T1 criterion), per
  scenario: total, per second, the peak tick and the costliest rule
  (`overrust cost`, `trace`). The fitted price table appears only as a
  labelled secondary column, never as the verdict.
- The same for `--goal size`, so the size/work trade-off is visible.
- In-game load: only in an approved sitting, and only as an observation
  with its conditions written down, not as a model input.

### 4. Developer experience

- compile time (release binary, quiet machine, median of 20) and
  `check` time;
- the editor: first syntax and semantic diagnostics after an edit, with
  the repository's `edit_latency` harness (release build);
- zero warnings at the default lint level, or each warning justified;
- `overrust fmt` is idempotent on E1;
- the debugger stops, steps and shows variables in one of E1's tests
  (real editor, isolated profile);
- the friction log from building E1 (Session 1's) is reviewed: each item
  is a filed defect, a documented limit, or a library change;
- a newcomer path: the tutorial built on E1 compiles as written, step by
  step.

## How it runs

A harness, `verify/modequal/`, takes a mode folder and writes
`report.md` plus `report.json` with every number and the command that
made it. It is proven on koth-std first and its report is kept as the
reference. E1 is judged by the same harness, unchanged, when Session 1
names a commit. Each substantial M2 or M3 change to E1, `entity`, `ui` or
the compiler is judged again; differences from the previous report are
listed first.

## Reference numbers (koth-std, rc.5, default goal)

From `rc5.exe stats examples/koth-std/main.ovr` on 2026-12-17: 838
elements (2.6%), 21 rules, 33 conditions, 145 actions, 25 of 128 global
variables (2 shared temporaries, 1 hoisted), 6 of 128 player variables,
heaviest rule "Capture progress" at 122 elements. Timings in that output
come from a busy machine and are not a reference.

## Not covered

Balance and fun are judged by play, not by this plan. Publishing on
workshop.codes and any in-game sitting need the owner's approval.
