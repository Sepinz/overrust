# Qualification: Phase II A1, non-waiting calls are not yields

_2026-12-02, branch `p2/layout`, package A item 1 of
[docs/design/phase2.md](../design/phase2.md#a-data-layout-and-calls-p2layout).
Experimental results stay on the branch until this note is reviewed;
nothing here is merged into `main`._

## What changed

Before A1, every subroutine call counted as a yield. A caller's local
that was live across any call became persistent, with a variable of
its own, and every parameter and result slot was pinned. A1 does the
following:

* **Records calls separately from waits.** After lowering, the call
  graph is closed transitively. A subroutine *may wait* if it waits
  itself, is recursive, or reaches one that does. Only calls to those
  still count as yields.
* **Pools the parameters and results of subroutines that never wait.**
  They join the shared temporary pool instead of being pinned. The one
  exception is a slot read by an action that evaluates its arguments
  again (`reeval`).
* **Colours each subroutine's temporaries above what is live across its
  calls.** Each subroutine gets an offset: the longest path over call
  edges, weighted by the colours the caller holds during the call.
  Nested and repeated calls therefore never overwrite a caller's
  values.
* **Stops a substitution from reading a pooled result after another
  callee's parameter is written.** In `pair(x, f())` the two may share a
  slot. The statement that receives the read is exempt, because an
  action reads its arguments before it writes.
* **Settles unnamed temporaries the same way as named locals.** Before
  A1 they were never ephemeral (a pre-existing bug).
* **Keeps the names of pooled parameter slots.** When slots are shared
  the names are joined, for example `mix_x_lerp_b_dist2_ax`.

W0106 and W0109 now run after the call graph is known, and so does the
recursion check (E0464).

## Correctness

| Check | Result |
|---|---|
| `cargo test --workspace` (debug), phase2/main `ae200e6` baseline | 65 suites ok |
| `cargo test --workspace` (debug), A1 at `9befa24` | 65 suites ok |
| compiler and CLI suites after the substitution fix | all ok |
| `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` | clean |
| generators at 2,000 programs, fuzz 200,000 | all 9 suites ok (differential, structs, eval order, conditions, loop builtins, accounting, debug, server load, robustness) |
| mutation: alloc offsets removed | 8 behaviour checks fail (caught) |

Four new checks in `tests/behaviour/subroutines.ovr` cover locals across
a non-waiting call, nested calls, two calls in one expression, and a
local across a waiting call. They pass in every optimisation mode. The
loop-builtins differential now compares only the variables the source
declares (`DebugInfo::state` through `difference_declared`), because
pooled slots are scratch space.

The raw logs are in the evidence store (`C:\OverRust-durable\wip\session1`):
`baseline-tests-phase2main.txt`, `a1-tests.txt`, `a1-measure.txt` and
`a1-gen2000.txt`.

## Effect

Measured with `overrust stats` against the rc.1 binary (`a1e7b8b`) on
1,097 programs: the OverPy corpus (rebuilt and verified on 2026-12-02),
and the repository's tests, examples and in-game pastes.

| | rc.1 | A1 |
|---|---|---|
| programs that change | | 1 |
| elements | 10,586,391 | 10,586,391 |
| global variables | 442 | 441 |
| player variables | 7 | 7 |

The only change is in `verify/calls.ovr`, which needs one global
variable fewer. The corpus is the wrong shape for A1: OverPy programs
have no subroutines with parameters, and the repository's programs call
few of them.

A1 targets code that calls small helper functions, so this note adds
the golden case `tests/cases/sub_pool.ovr`: four helpers that never
wait, called from six rules whose locals are live across the calls.

| `sub_pool.ovr` | rc.1 | A1 |
|---|---|---|
| elements | 444 | 444 |
| global variables (`stats`) | 45 | 12 |

The simulated effects and the declared variables (`out`, `seed`) end the
same under both builds.

## Known costs and open items

* `tests/cases/sub_params.ovr` uses 8 global variables, against 7 in
  rc.1. Its helper `plus` is called from a subroutine that waits, so
  the caller's local stays persistent, and the copied result can no
  longer share its slot. This is accepted.
* `overrust compare` used to check the end values of pooled parameter
  slots, because they have readable names. Builds of the same program
  could therefore look different when they were not. This is fixed on
  phase2/main: `DebugInfo::state` (`p2/declared-state`, `387d1b7`) lists
  the declared variables, and Session 2's compare checks only those for
  OverRust sources (`0b90dfa`). With that fix, `sub_pool` compares the
  same under rc.1 and A1.
* `verify/calls.ow` and `verify/audit.ow` were regenerated. Both are
  in-game pastes, so they go into the next in-game sitting for
  re-verification.
* The hoisting pool (`_hoist12`, `_hoist13` in `sub_pool.ow`) is still
  separate. Folding it into the pool is A2.
