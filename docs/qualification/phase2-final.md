# Qualification: Phase II, final

_2026-12-11. `phase2/main` `8a6aec7` (582 commits after `main`; the checks
below ran on `a368301`, and the fixes since were merged with the full gate)
against the
released 1.0.0-rc.3 (`main` `ccab570`), and for compile time and memory against
1.0.0-rc.1 (`bed4d81`), as the plan's "Qualification of each package" asks.
Evidence: `C:/OverRust-durable/qual/p2-final-2026-12-11/` (sealed, `SHA256SUMS`)._

Phase II is on `phase2/main` only. Nothing here is merged into `main`, tagged
or published: that is the owner's decision.

## Result

| Check | Result |
|---|---|
| `cargo fmt --check`, `clippy -D warnings`, MSRV 1.88 | pass |
| `cargo test --release --workspace` | 123 suites, 1472 passed, 0 failed (`a368301`); 124 suites, 1478 passed, 0 failed (`8a6aec7`) |
| `cargo test --workspace` (debug) | 82 suites passed, then `robustness` overflowed its stack on 5,000 nested parentheses; fixed (`07f0602`, below): 1487 passed, 0 failed |
| Differential generators, 2,000 programs each | pass |
| Fuzzing, 200,000 iterations | pass |
| Promotion-audit pastes (`gen-promo.py --check`) | pass after regenerating four pastes whose names changed letter case only (`266ebc2`) |
| Compile time and memory against rc.1 | **target missed**: 4–22% slower (0.1–0.9 ms), memory 3–8% higher, after a fix that halved the gap; accepted by the owner, now the baseline (below) |

## Against rc.3

Every difference was traced; none is unexplained.

* **Outputs.** 253 of 479 inputs compile differently in the default mode (259
  under `--goal speed`). Run against each other with one simulator
  (`overrust compare`), 754 of the 782 changed outputs behave the same. The 28
  that differ are 7 programs in 4 modes:
  * 5 programs (20) differ only in the compiler's own slots for parameters and
    return values (`sub_five_ret`, `clamp01_x`, ...), which Phase II's
    allocation shares differently. Every global the programs declare ends with
    the same value (checked variable by variable).
  * `init_joined.ovr` and `verify/language-detect.ovr` (8) are the intended fix
    of a joined player's initialiser ([phase2-init-joined](phase2-init-joined.md)):
    rc.3 shows `FAIL the initialiser runs before a joined rule` and string
    lengths `0 0 0 0`; Phase II shows `DONE ok` and `5 7 7 6`.
* **Elements and work, one simulator** (`samesim.py`: both outputs costed by
  Phase II's `cost --no-opt`; `measure.py`'s per-build figures are inflated by
  576 commits of simulator changes):

  | Mode | Programs | Elements | Work/s (skirmish, full, brawl) |
  |---|---|---|---|
  | default | 194 | -7,179 (8 grew) | +9.9, +299.1, +142.8 |
  | `--goal speed` | 200 | -9,301 (15 grew) | -4,957.0, -19,426.3, -12,707.9 |
  | OverPy compile | 53 | -3,456 (1 grew) | -22.4, +31.4, -20.8 |

  Goal-speed programs with more work in a scenario: 15.
  * 6 (copies of `doom_sumo` and `9.ow`/`13.ow`): ray casts in an If branch are
    no longer moved into a temporary, by design (`597af67`: the profile does
    not count how often a branch runs, and crediting it had added work
    elsewhere); +25.6, +19.6, +145.2 work/s, about 0.4 %.
  * 6 (copies of `island party`, `61.ow`, `77.ow`): every profiling run stops
    on the simulator's tick budget in the first tick, so there is no profile
    and hoisting decides by elements, as
    [phase2-stopped-profiles](phase2-stopped-profiles.md) (`3cbc3c0`) records
    for exactly these programs: a string appended several times in a one-off
    setup rule is set once into a global. +46.9 or +31.2 work/s is one to
    three assignments in a 0.016 s run, not a sustained rate. rc.3 scaled
    such a run about 625 times instead.
  * `init_joined.ovr` (the fix above), `structs.ovr` and `hud-std.ovr`: under
    1.2 work/s.
* **OverPy.** 93 of 121 corpus programs compile with `--allow-scripts
  --allow-hooks` (rc.3 has neither flag). Without them, 94 -> 88: the 6 lost
  call `Map.EICHENWALDE_HALLOWEEN`, which the game does not have (E0944). No
  OverPy pair behaves differently.
* **Decompile.** 12 of 177 differ, all locale pastes rc.3 could not read at all
  and Phase II reads (with W0708 where a value cannot be read back safely).
* **Workshop languages.** rc.3 has no `--workshop-language`. Every Phase II
  compilation in the 14 languages succeeds and reads back with no W0708, except
  the `.err` test cases and 6 programs refused with E0520 for a measured reason
  (`Küre` is Orb in tr-TR, so Sphere cannot be written; two Thai names are
  shared by two actions; a game string missing from a table).

## Items

Each item's status, with its qualification note, is in
[the Phase II design](../design/phase2.md) (A to F) and, for the simulator,
in [simulator-fidelity.md](../design/simulator-fidelity.md) ("Where each
package stands"). Summary:

| Item | Status |
|---|---|
| A1 non-waiting calls | done |
| A2 allocation | partly: E0500 names the bodies and locals; folding the hoisting pool and refined liveness are deferred (two of three parts) |
| A3 re-entrant calls | done for scalar values; an array live across a recursive call keeps E0464 |
| A4 arrays of structs | done; the in-game check of the `sum` rows (`verify/struct-arrays.ow`) is not yet read |
| A5 packed structs | done, opt-in (`#[packed]`) |
| B1 typed handles | done |
| B2 `Option<T>` | `Option<Player>` only, and no option in an array, until `nulls.ow` is read |
| B3 exhaustive `match`, enums with payloads | done; a `match` or `if let` that produces an enum value, and `let` patterns, are left |
| B4 closure parameters | done |
| B5 `#[each]` | done; not on methods, structs or enums, nor `{param}` inside string bodies |
| B6 constant tables | experimental (`--experimental const-tables`): in-game load A/B did not show neutrality |
| C1 probe pastes, C3 reading any client's text | done, in the languages whose tables were read |
| C2 `--workshop-language` | done for `compile`; the playground is open (it writes English) |
| C4 `tr!` translations | done; per-viewer choice (`--per-player-language`) opt-in |
| D1 `Texture` names, game strings, entities | deferred (below) |
| D2 `debug()`, `arrayToString`, `buttonToString` | done; D10 read in game 2026-12-11 |
| D3 post-compile hooks, D5 directives and `migrate`, D6 corpus re-run | done |
| D4 `compressed`, string-width functions | done; `compressed` K1 to K16 passed in game (2026-12-11) |
| E1 language-server cache, E2 features, E3 diagnostics | done |
| E4 speed | done for the quadratic `let` case and hoisting; the 3% analysis target is not settled (measured 1.8% and 4.3%) |
| F generics and traits | done, static dispatch; no associated types, const generics, generic enums, `where`, `dyn` |
| S1 to S8 simulator (Session 2) | as `simulator-fidelity.md` lists; S5 movement and an accepted load model (S7) not in Phase II |

## Not done, and why

* **D1, `Texture` names, the game-string list and string entities from OverPy:**
  deferred (decision of 2026-12-10). Only OverPy's own table says which id each
  of its names means, and it may not be copied. `Texture.NAME` stays E0949.
* **`createCasedProgressBarIwt` with lowercase letters:** OverPy draws them with
  look-alike glyphs whose widths were not measured (E0977).
* **`--per-player-language`** stays opt-in: two clients in different languages
  at once have not been read.
* **Experimental passes stay experimental:** `const-tables` (load A/B of
  2026-12-10 did not demonstrate neutrality), O7 no-churn (decision of
  2026-12-07).

## In-game reads

The follow-up check of 2026-12-11 (pastes from `a368301`, evidence
`C:/OverRust-durable/evidence/followup-2026-12-11`):

* **2q** `debug.ow` row D10: the host's name, as predicted. PASS.
* **2p** `translations.ow` row L3: `L3 world: en-US` in front of the camera.
  PASS, on an English client only; two clients in different languages at
  once remain unread, so `--per-player-language` stays opt-in.
* **2s** `compressed.ow`: the first run did not start. Its one rule of rows
  measured 101 KB in game, over the limit of under 98 KB. The rows are now
  three rules (`p2/compressed-split`, `739dd15`), with a test. The rerun
  (paste from `8a6aec7`) imported and started cleanly, largest rule 43 KB,
  and K1 to K16 all passed (`verify/compressed-observed.txt`, evidence
  `followup-2026-12-11/rerun-2s`): `text.punctuation` is measured for the
  26 marks the encoding uses.

Phase II rows never read in game (their features rest on the simulator and
the tests; none is a known fault):

* **2d** `recursion-spill.ow` (A3, recursion saving values on a stack; on by
  default).
* **2d** the five `sum` rows of `struct-arrays.ow` (A4): the read of
  2026-12-10 was of a build before them (53 checks, no failure).
* **2n** `nulls.ow` (B2): `Option` stays limited to `Option<Player>` until
  it is read.
* **2p** `translations.ow` with two clients in different languages at once:
  `--per-player-language` stays opt-in.

## Findings of this qualification, and what became of them

* **Debug stack overflow** (`p2/debug-stack`, merged `07f0602`). In a debug
  build the parser overflowed a 2 MiB stack on 5,000 nested parentheses
  before its nesting limit (256, E0104) could stop it: Phase II's new
  expression forms (turbofish paths, closure-body checks, `if let`) had
  grown `parse_primary`'s frame to about 5 KB. Its bulky arms are now
  functions of their own (frame 440 bytes); a new test
  (`nesting_stack.rs`) overflows before the fix and passes after. Release
  builds and the CLI (512 MiB stack) were never affected.
* **`compressed.ow` too large for the game** (`p2/compressed-split`, merged
  `2ccb9c9`): split into three rules, with a test (above).
* **Promotion-audit pastes out of date** (`266ebc2`): names written in the
  game's own letter case; nothing else changed.
* **Compile time** (`p2/compile-speed`, merged `8a6aec7`). Medians of 30
  in-process compiles (`bench/run.py`, two passes, the main checkout's harness),
  milliseconds:

  | Workload | rc.1 | `a368301` | `8a6aec7` | vs rc.1 |
  |---|---|---|---|---|
  | trivial | 1.28 | 1.43 | 1.40 | +9% |
  | rules10 | 1.65 | 1.88 | 1.86 | +12% |
  | rules100 | 2.99 | 3.57 | 3.41 | +14% |
  | rules1000 | 17.23 | 20.45 | 17.95 | +4% |
  | koth | 4.07 | 5.02 | 4.96 | +22% |

  Whole-process time is 2–7% above rc.1, and peak working set 0.4–1.1 MB
  (3–8%) above. The fix (hoisting groups occurrences by one sort, the
  nested-lambda scan reuses its marks across rules, the size check's nesting
  pass is kept instead of run twice) changed no output: 62 inputs in three
  modes, byte for byte, with the same diagnostics and exit codes. What remains
  is the cost of Phase II's features: a larger syntax tree (new expression
  forms), the default `long-strings` pass, the nesting pass of the size
  check on large programs, and on koth the simulator profile run (about
  +0.6 ms, the runtime work). The criterion "within noise of rc.1" is not
  met. On 2026-12-11 the owner accepted this cost for Phase II: these
  measurements are the new baseline (`bench/results/2026-12-11-phase2.md`),
  and no further performance change (the syntax tree's size included) is
  part of Phase II; later optimisation work may revisit it if real use
  justifies it.

The compiler does not check a rule's size as the game measures it (it
checks elements, 32,768); a rule whose text is very large can be refused at
import. This is recorded in `verify/README.md`, not added as a check.

