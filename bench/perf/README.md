# Simulator performance: Phase III record (2026-12-13)

This file records what was tried to speed up the simulator in Phase III, what landed, what was
rejected and why, and what is left. The owner's decision on 2026-12-13 was:
- OverRust stays dependency-free;
- no complexity is added without a consistent, measurable benefit;
- the remaining opportunities are documented here, not pursued.

Every change was required to leave output byte-identical. Identity runs compare `compile` in three
goals, `simulate` in four worlds, `cost`, `test` and `compare` on all of our own programs (363–458
programs × 11 commands). They also compare compile hashes on the licensed corpus, black box.

The full reports are in `C:\OverRust-durable\evidence\phase3-sim\`: `perf-report.md`, `skip-report.md`.

## Landed (phase3/main 979dbfe, from phase3/sim-perf)

| Change | Commit | Effect (rules1000, interleaved A/B, median ratio) |
|---|---|---|
| Thread start and Set/Modify Variable stop allocating | 077f02b | `simulate` 0.95, compile 0.96–0.97 |
| Profiling runs reuse one list of observed conditions | e364044 | `cost` 0.778 (IQR 0.750–0.778), about 22% less CPU ±3% |
| Tests for the frame stack and the value fallback; asserted reuse invariant | a089f5b | — |

- **Identity:** 0 of 3,797 runs differ. The independent review added 24 targeted runs (deep nesting, Start Rule restarts, waits mid-call, recursion to the cap), and 0 differ.
- **Tests:** full workspace suite, including `perf_baseline`.
- **Caveat on timing:** other sessions' builds were running during the timings, and the timer resolution is 15.6 ms.
- **Headline:** about 22% for `cost` on rules1000; `simulate` and `compile` gain 3–5%.

## Deferred: mimalloc (owner decision: not now)

Patch: [`patches/0002-mimalloc-allocator-NEW-DEPENDENCY.patch`](patches/0002-mimalloc-allocator-NEW-DEPENDENCY.patch)
(sha256 `766c2ff5…6c5377`). It adds the `mimalloc` crate (a C allocator built with `cc`) and two
lines in `crates/overrust-cli/src/main.rs`. It was measured on 96695bc, before the landed changes.

| Workload (rules1000) | Metric | Base | mimalloc | Ratio | Spread |
|---|---|---|---|---|---|
| `cost` | wall, 20 rounds | 424.3 ms | 321.0 ms | 0.751 | IQR 0.726–0.760 |
| `compile --goal speed` | wall, 20 | 88.2 ms | 80.7 ms | 0.914 | IQR 0.908–0.919 |
| `compile` (default) | wall, 20 | 32.6 ms | 28.6 ms | 0.877 | IQR 0.872–0.885 |
| `simulate` brawl 300 s | CPU, 10, noisy | 7.10 s | 4.47 s | 0.81 | wide (machine load) |

**Identity:** 0 of 3,797 runs differ.

**Before it is reconsidered, as an optional build feature (not the default), measure:**
- peak memory (working set) on `simulate`, `cost` and compile, for rules1000 and for a bot-wave program;
- release binary size, with and without the feature;
- performance on Linux and macOS as well as Windows, re-measured on top of the landed changes;
- a build that keeps `wasm32` working (mimalloc must be gated off it; not tested);
- supply-chain review: the crate, its C sources, and the `cc` build dependency.

The workspace forbids `unsafe`, so a hand-written allocator is not an alternative.

## Rejected (kept as patches, not merged)

| Attempt | Patch | Result | Why rejected |
|---|---|---|---|
| Skip kept conditions in bulk ("sleeping" instances) | [`0003`](patches/0003-sim-sleeping-instances-correct-not-faster.patch) | Output identical: 4,898 runs, 49 long runs, corpus hashes, 10,136 side-by-side fuzz runs | Not faster: rules1000 0.89× to 1.11× depending on run length, and 35 programs 0–15% slower. Most instances are player-event instances the design can't skip, and Ongoing conditions read variables written every few ticks, so the wake/sleep cycles cost what they save. The fuzz check caught 7 of 8 injected bugs; the one it missed slept through the join window. |
| Flatten `Memo::entries` into one array | [`0004`](patches/0004-memo-flatten-REJECTED-widen-cliff.patch) | Output identical; about 2.5% faster with 12 or fewer players | A performance cliff: `Table::widen` rebuilds the whole table whenever a row grows past 13 slots. Bot-wave programs get 2.5–3.3× slower (100 Each Player rules, 204 players: 1.02 s against 0.31 s). |
| Plain runs do only counters and result in the condition check (917b745 alone) | branch `phase3/sim-skip-2`, local only | Output identical | Mixed: about 2% faster on four programs, but 2.5% slower on `many_player` (IQR 1.015–1.036). |
| Skip `start_threads` when no request is pending; larger initial echo capacity | — | Ratio 1.000 | No effect. |

## Remaining opportunities (documented, not pursued)

The estimates come from the profiles in `perf-report.md`. None is planned. Each would have to show a
consistent gain across workloads (rules1000, rules300, koth, bot-wave, many-player) before it is
worth the complexity.

1. **The echo lists in a shared arena** (`Memo::keep` makes 10.6% of the run phase's allocations). Estimate −5% or less, and only if done without the widen cliff above.
2. **`Watch::check`**: 3–4% of `cost`. It sits in the cost model's code.
3. **Compile-phase allocations**: `lower::scan::expr_tree`, `touch_locals_in` and the parser make up 40% of a rules1000 compile's allocations. That code is in the compiler, which Session 1 owns. Compile already takes about 30 ms.
4. **Hoisting the `Sim::conditions` bookkeeping for rules the watch does not follow**: −3% to −5% estimated, but the trial above (917b745) was mixed.
5. **mimalloc** as an optional feature, after the measurements listed above.

The simulator's remaining time is dominated by the per-tick condition walk, which the program's own
semantics require. The bulk-skip experiment showed that avoiding it is not cheaper on realistic
programs.
