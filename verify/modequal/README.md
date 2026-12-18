# Qualifying a mode

A harness that judges one OverRust game mode against the registered plan,
[docs/qualification/plans/e1-flagship.md](../../docs/qualification/plans/e1-flagship.md): correctness (C1 to
C7, and C9, live arguments; C8 is in game), resources, performance and the developer-experience items that a program can check. It is
proven on `examples/koth-std` (the reference report is in `reference/koth-std-rc5/`) and judges E1, unchanged,
once Session 1 names a commit.

    python -I verify/modequal/run.py --mode examples/koth-std --out DIR
    python -I verify/modequal/run.py --mode examples/flagship --out DIR --compare-exe rc5.exe --exe candidate.exe
    python -I verify/modequal/run.py --mode examples/flagship/main.ovr --out DIR --only C9   # C9 alone
    python -I verify/modequal/live.py PROGRAM.ovr... [--exe rc4.exe]                       # C9 on programs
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
| `--compare-source FILE` | C5: the mode's entry file as `--compare-exe` can build it, for when the mode's tests use newer language (an earlier `tests.ovr`, say). `--exe` must build it to the mode's own bytes, or C5 fails. Without it, a source the other compiler cannot build is KNOWN, not a failure |
| `--cost-seconds N` | performance: how long each `cost` run lasts, passed explicitly (default 60). Before M3-c, `cost` ran 10 s, which for a mode with a 15 s warmup measured the warmup only. A run that ends inside a wait begun at the start makes Performance KNOWN, with a note |
| `--faults N` | faults planted for C6 (default 60, at least 15) |
| `--dx-runs N` | timed runs of `compile` and `check` (default 20) |
| `--quiet-machine` | say the machine is quiet; otherwise the timings are marked "busy machine" |
| `--lsp-latency PATH` | a built `edit_latency` example (`crates/overrust-lsp/examples/edit_latency.rs`): measure the language server of `--exe` |
| `--skip C6`, `--skip dx` | leave a slow part out (reported as not run) |
| `--only C9` | run only C9 (four compiles, seconds): no tests, traces or measurements; the other parts are reported as not run and the verdict is C9's |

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
| C9 | live arguments: no argument the game re-evaluates reads a compiler temporary (`live.py`, below) |

### C9 Live arguments

Defect C1 (rc.4 and rc.5, reported by Session 1): a helper inlined into an argument the game re-evaluates (HUD
and in-world text, effects, icons, beams, progress bars) is frozen when its inlining needs a temporary (a `match` on
a parameter bound to a plain global, an early `return`): the compiler sets a variable before the creating action
and the action reads it, so the shown value never changes. No diagnostic; `compare` and the tests see only the
creation. C9 reads the compiled text and its source map (`compile --source-map`, docs/source-maps.md) in the four
flag sets:

- **Which arguments are re-evaluated.** The seven creations and the parameters each part of their option covers
  are ported from the simulator's table, `crates/overrust-workshop/src/sim/reeval.rs` (`CREATIONS`, tested there
  against the catalog's parameter names; a part may cover more than its name, e.g. an in-world text's scale goes
  with `Position`). The other actions with a re-evaluation option (`Create Projectile Effect`, `Set Objective
  Description`, `Start Facing`/`Accelerating`/`Throttle In Direction`, damage and healing modifications, `Start
  Assist`, the four `Chase` actions, and the Bool options of `Start Forcing Player Position`, `Start Scaling
  Player`/`Barriers`, `Start Modifying Hero Voice Lines`, `Add Health Pool To Player`) are read from the parameter
  names of `catalog/actions.def`. A missing option takes the catalog's default.
- **Which reads are temporaries.** For each such action, the variables (global or player, by name) its arguments
  read outside `Evaluate Once(...)` that an earlier action of the same thread wrote: earlier in the rule's actions,
  or in a subroutine called before it. The write is a compiler temporary when the variable is not one the program
  declares (`global`/`player`, with the fields of struct variables, `hill_center`), and the source map puts the
  write in the creating action's own source statement or in code inlined into it (its origin chain ends with the
  action's), or in a subroutine that statement called, or gives the write no source line (optimiser glue).
  Names are not used: c1's temporary is the parameter's own name (`Global.o`), and an author's ephemeral `let`
  is pooled as `_tmp0`. `stats --variables` gives counts only, and `explain` per-line elements, so neither
  identifies a variable.
- **Verdict.** A finding whose argument the action's option re-evaluates FAILS; one whose argument the
  program's option leaves out is KNOWN (the optimiser's O8 drops only parts whose arguments are all constant,
  so a variable-reading argument outside the option was left out by the author). Each finding names the rule,
  the action and its output and source lines, the argument, the option, the variable and the write.

The controls are in `c9/` with their expected outcomes (`c9/expected.toml`), run with rc.5 and rc.4 in every
flag set by `test_modequal.py` (`LiveControls`): c1 and c2 of the report (`p1_match_param`, `p2_early_return`)
a `#[subroutine]` result in a player rule (`p3_player_sub`), and an early `return` followed by a `match` tail (`p4_prefix_match_tail`, added after rc.6's mutant M12 froze it unseen by the workspace tests) FAIL; the c1 shape with the string left out of
the option (`k1_opted_out`) is KNOWN; the author's own global written earlier in the rule (`n1_author_global`),
the author's own `let` of a helper's value (`n2_author_let`) and pure one-expression helpers (`n3_pure_helper`)
PASS.

What C9 can miss or mis-flag:

- It trusts the source map. An optimisation that merges statements gives the result "the origin of one of them,
  or none" (docs/source-maps.md): a temporary attributed to another statement is missed; one with no origin is
  flagged as glue, which could flag a deliberate unmapped snapshot. OverPy input has no origins, so for it only
  declared-variable reads are excluded and the glue rule is off.
- A `let` of the author's (its own statement) is never flagged, even when the value it holds is a helper's
  temporary: by the language a `let` is a value taken once.
- Reads and writes are matched by variable name and scope; a player variable written for one player and read
  for another counts. Writes in another thread (`Start Rule`, other rules), and a write after the action that a
  loop brings before it on the next pass, are not considered.
- The declarations are found by a regular expression over the mode's files and the repository's std, which can
  differ from the std built into the compiler under test; a helper that writes a declared variable (a side effect)
  is not flagged even when the action then reads it.
- A `#[subroutine]` result read by a re-evaluated argument is flagged (`p3_player_sub`): it is frozen the same
  way, though language.md says the caller reads the result once.
- The part-to-parameter table for the non-creation actions is not modelled by the simulator; `Add Health Pool To
  Player`'s Bool option is taken to cover its maximum health and recoverable flag.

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

The reference predates C9; `--only C9` on koth-std and flagship (phase3/dev at `fdf8eaff`, rc.5 and
`dev-9d1b43ed.exe`) finds nothing in any flag set. See `reference/koth-std-rc5/report.md` (the run is also in the durable evidence folder,
`evidence/phase3-e1qual/koth-std-rc5/`, with its `build/`).

## Phases

`phases.py --overrust BIN --mode main.ovr --bounds WARMUP_END,PLAY_END,SESSION_END` gives the work per second of the warmup, of active play and of the full session, each over a stated window (it differences `cost` runs at each bound). Use it for any mode with a warmup: a single `cost --seconds N` is one mean over 0 to N. Lightline: `--bounds 15,255,521`.
