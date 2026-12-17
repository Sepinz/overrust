# Qualifying a mode

A harness that judges one OverRust game mode against the registered plan,
[docs/qualification/plans/e1-flagship.md](../../docs/qualification/plans/e1-flagship.md): correctness (C1 to
C7; C8 is in game), resources, performance and the developer-experience items that a program can check. It is
proven on `examples/koth-std` (the reference report is in `reference/koth-std-rc5/`) and judges E1, unchanged,
once Session 1 names a commit.

    python -I verify/modequal/run.py --mode examples/koth-std --out DIR
    python -I verify/modequal/run.py --mode examples/flagship --out DIR --compare-exe rc5.exe --exe candidate.exe
    python -I verify/modequal/test_modequal.py              # the harness's own tests

Python's standard library only (3.11 or later, for `tomllib`). Every process has a time limit (`--limit`,
120 s; 300 to 600 s for traces, `cost`, `analyze` and the test runs) and runs in a Windows Job Object that
kills its whole tree when the limit passes or the harness ends (`proc.py`, copied unchanged from
`verify/qual`). At most `--workers` (4) at once. The free disk where the output goes is checked at the start
and every minute (`--min-disk`, 5 GB); below it the run stops. Nothing is built: the compiler is a binary
(`--exe`, default `rc5.exe` from the durable folder).

DIR gets `report.md`, `report.json` and `build/`, the files the commands wrote (the copy of the mode with its
scenarios, the faults of C6, compiled texts). Every number in the report carries the id of the command that
produced it (`[c12]`); the commands are listed in full at the end, as typed from the repository root, and
`report.json` holds them too. Exit code: 0 PASS, 1 KNOWN, 2 FAIL, 3 a harness error (low disk, a process left
running).

| Option | |
|---|---|
| `--mode PATH` | a folder (with `main.ovr`, or a package with `overrust.toml` and `src/main.ovr`) or one `.ovr` file |
| `--scenarios DIR` | the folder with `scenarios.toml`; by default `<mode>/scenarios/`, then `verify/modequal/modes/<name>/` |
| `--compare-exe PATH` | the other compiler for C5 (release identity); without it C5 is not run |
| `--faults N` | faults planted for C6 (default 60, at least 15) |
| `--dx-runs N` | timed runs of `compile` and `check` (default 20) |
| `--quiet-machine` | say the machine is quiet; otherwise the timings are marked "busy machine" |
| `--lsp-latency PATH` | a built `edit_latency` example (`crates/overrust-lsp/examples/edit_latency.rs`): measure the language server of `--exe` |
| `--skip C6`, `--skip dx` | leave a slow part out (reported as not run) |

## Verdicts

Each check and each part is PASS (nothing found), KNOWN (only recorded limits: a simulator gap written in
`scenarios.toml`, a check not run, an output difference awaiting a qualified change, a mode with no tests of its
own) or FAIL. A part takes its worst check; the run takes its worst part.

## Scenarios

The simulator's natural way to script a game is a `#[test]` function: its world has players (`players: N`,
alternating teams), dummy bots that join and leave (`create_dummy_bot`, `destroy_dummy_bot`), waits, events the
test causes (`kill`, `damage`, `heal`, `teleport`), and assertions on the final state. So a mode's scenarios are
`#[test]` functions in `scenarios.ovr`, and `scenarios.toml` beside it names each one (`[[scenario]] test = ...,
covers = ...`) and says what its event log must show:

```toml
[[scenario]]
test = "scen_capture"
covers = "a capture"
max_texts = 17                      # optional: most texts alive at once
[[scenario.log]]
action = "Big Message"              # the Workshop action, exactly
text = "Team 1 captured the hill!"  # a substring of its arguments, as `trace --values` prints them
count = 1                           # or min / max; after / before (seconds); thread
```

The harness appends `scenarios.ovr` to a copy of the mode's entry file (the mode is never edited), so the
scenarios read and write the mode's globals and player variables by name. The final-state assertions run in
every flag set; the event log is read from `overrust trace --test NAME --values --message-format json` (default
and `--no-opt`). Also in `scenarios.toml`: `[[gap]]` (what the simulator cannot express of a plan scenario),
`[explained]` (C4 findings, `"W0608@main.ovr:257" = "why"`), `[warnings]` (justified warnings),
`[mode] against = [...]` (programs to compare resources with) and `[debug] test / line`.

koth-std's scenarios are in `modes/koth-std/`: the plan's eight (full lobby, one player, bots joining and
leaving, a capture, contested, overtime, match end, leaving while capturing) and seven more that the C6
survivors asked for (the hill moving, streaks, bot churn, time up with a lead or a draw, the leaderboard).

## The checks

| | How |
|---|---|
| C1 | `test --message-format json` with default flags, `--goal size` and `--no-opt`. Coverage: the rules that started a thread and the subroutines called in `trace --test` of every test and scenario (each must be reached); line coverage from the source map, as a secondary figure |
| C2 | each scenario's test build (`compile --test NAME`) and the mode alone, default against size, `--no-opt` and `--experimental all`, by `overrust compare` in the simulator's five worlds; and in the test world, the game actions of `trace --test` against `trace --test --no-opt` |
| C3 | the scenarios' assertions in four flag sets, their log expectations, and their peak texts and entities |
| C4 | `analyze --simulate`: a proven, simulated or possible finding fails unless `[explained]`; heuristic ones (`--all`) are listed to be explained and do not fail |
| C5 | the mode compiled by both compilers in four flag sets: identical (PASS), differing text with the same behaviour by `compare` (KNOWN, until a qualified change explains it), different behaviour (FAIL); the first diff lines are shown |
| C6 | single faults in the mode's source (comparisons, `&&`/`\|\|`, `!`, numbers ±1, dropped resets and steps, teams, `min`/`max`, `+`/`-`; never in comments or strings), drawn round-robin over the kinds; each judged by the tests and scenarios (assertions and logs). PASS at 80% caught of the faults that compile, counting every survivor; a survivor is "equivalent" (same compiled text), "no difference seen" in `compare`'s worlds (possibly equivalent: read it), or "missing test" |
| C7 | `verify/qual`'s CLI takes a compiler and generates its own programs, so its per-program oracles are applied here: frozen (the mode compiles to the same bytes with and without its tests, four flag sets), determinism (again, another folder and path, a copy; test verdicts twice), budgets (no test build refused for room, E0476) and termination (no command of the run ran out of time) |

Resources: `stats --json --variables --by-function` in four flag sets against 32,768 elements, 128 globals,
128 player variables and 128 subroutines (shared temporaries and hoisted ones apart), the heaviest rule, the
largest rule against 98 KB (W0503's model ported to the compiled text, `rulesize.py`, with its 1.05 margin), W0503
itself, the peak texts and entities in the scenarios, elements per std call, and the `against` programs.

Performance: the registered work units (T1): actions + 0.25 x (values + condition values) per second,
conditions on-change-strict, from `cost --json` in the five worlds, default and `--goal size`; reevaluation
apart; the busiest tick as a bound; the costliest rule. The fitted table (`--prices fitted-2026-12-13`) is a
secondary column, never the verdict. Per scenario (test world): actions, the busiest tick and the busiest thread,
from `trace`.

Developer experience: compile and check time (median of `--dx-runs`, "busy machine" unless `--quiet-machine`),
warnings at the default lint level, `fmt` idempotence (through standard input, so the source is never
written), the CLI debugger (`debug --test` with a breakpoint on the line the first scenario runs most: it must
stop twice, step and show variables) and the editor latency hook.

## What it cannot do

- C8, and anything where the simulator and the game differ: every result is the simulator's.
- `trace` takes `--no-opt` but not `--goal` or `--experimental`: the size and experimental builds are judged by
  their test verdicts and by `compare` in the simulator's worlds, not by their test-world event log.
- The scenarios' work in units: `cost` runs its own worlds and `trace` counts actions only.
- The rule size is a port of the model to text, not the compiler's figure (W0503 gives none) nor the game's.
- The peak texts and entities are rebuilt from the trace; a scenario's `text_count()` assertion is exact.
- The editor's debugger (DAP), the friction log review and the tutorial path are for people; the editor latency
  needs a release build of `edit_latency`, which the default run does not make:

      cargo build --release -j 4 -p overrust-cli -p overrust-lsp --examples
      python -I verify/modequal/run.py --mode ... --out DIR --lsp-latency target/release/examples/edit_latency.exe

- The process guard on Linux and macOS has never been run (as in `verify/qual`).

## koth-std on rc.5

See `reference/koth-std-rc5/report.md` (the run is also in the durable evidence folder,
`evidence/phase3-e1qual/koth-std-rc5/`, with its `build/`).
