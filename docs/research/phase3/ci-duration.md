# Phase III survey: CI duration

_2026-12-12. **[M]** measured (CI logs, local timings), **[E]** estimated.
Logs and the log parser are kept with the Phase III evidence._

## Setup

- `ci.yml`: `cargo test --workspace` in the **debug** profile, without
  `--locked`, on windows, ubuntu and macos, then
  `cargo test --release -p overrust-compiler --test perf_baseline`. No
  `*_PROGRAMS` overrides. `Swatinem/rust-cache` hits on all three.
- `release.yml`: the `verify` job runs the whole suite again on ubuntu with no
  cache: 79.6 min on the rc.4 tag **[M]**, for a commit CI was testing at the
  same time. The four binary builds take 1.6–5.2 min **[M]**.

## Job times [M]

| Run | Linux | Windows | macOS |
|---|---|---|---|
| main `b28c11e` (48895440385) | 97.2 min | 143.1 min | 86.7 min |
| other rc.4 runs | 80.4–80.8 | 76.7–144.4 | 109.2–109.5 |
| rc.3 (48209239482) | 26.9 | 30.9 | 32.3 |

Compiling before the first test took 25–132 s; the test step 86–140 min.

## Where the time goes [M] (seconds, run 48895440385)

| Test binary | Linux | Windows | macOS | rc.3 Linux |
|---|---|---|---|---|
| conditions | 2259 | 3144 | 2376 | 315 |
| serverload_patterns | 1038 | 1427 | 595 | 78 |
| structs_differential | 1034 | 1670 | 919 | 514 |
| debug_neutral | 316 | 490 | 264 | 161 |
| accounting_neutral | 301 | 466 | 305 | 130 |
| differential | 163 | 242 | 142 | 133 |
| simulate | 127 | 185 | 127 | – |
| payload_differential | 120 | 181 | 107 | – |
| perf_baseline (debug) | 102 | 134 | 102 | – |
| loop_builtins_typed | 53 | 84 | 30 | – |
| robustness | 42 | 60 | 29 | – |

The top three are 76% of the Linux test step; the other ~115 binaries take
about 4 minutes together.

## Root causes

1. **Serial execution.** `cargo test` runs one binary at a time and the seed
   loops inside the heavy tests are serial (only `serverload_patterns` uses
   threads): a 4-core runner mostly uses one core.
2. **More compile modes.** Each generated program is compiled and simulated
   in every mode of `common::modes()`: 6 fixed modes, each experimental flag,
   and every subset of `PASSES`. Phase II took passes 5 → 6 (subsets 31 → 63)
   and flags 12 → 14: 49 → 83 modes (×1.7), same program counts.
3. **Debug-only simulator checks** (commit 3dc9e0a: `verify_kept`, `seen`,
   world hashing on every replayed condition). With optimised code, turning
   debug assertions off makes `conditions` 3.9× faster: these checks are ~74%
   of its time. They are real verification and stay.
4. **Unoptimised code** [M, `conditions`, seconds per program]: dev 1.30;
   opt-level 1 with assertions and overflow checks 0.21; opt-level 3 with
   them 0.19; opt-level 3 without assertions 0.05. `structs_differential`:
   1.33 vs 0.27 (4.9×). Building the five heavy test binaries locally: 19 s
   dev, 53 s optimised.
5. **The suite runs twice per tag** (CI and release `verify`), and
   `perf_baseline` runs twice in CI.
6. **High variance** between equivalent runs (Windows 77–144 min).

## Plan, ranked

1. **A `ci` profile** (`inherits = "release"`, `lto = false`,
   `codegen-units = 16`, `debug-assertions = true`, `overflow-checks = true`,
   `debug = "line-tables-only"`, `incremental = false`) and
   `cargo test --workspace --locked --profile ci`. Same assertions, same
   counts, same checks; drop the duplicate debug `perf_baseline` run.
   Expected: Linux ~18–22 min, Windows ~25–30, macOS ~20–25 [E].
2. **cargo-nextest** so binaries run in parallel; keep `cargo test --doc` as
   its own step; check per-process temp-file names (minimisers write
   `conditions-seed-N.ovr`). Expected: ~9–16 min per OS [E].
3. **Parallel seed loops** inside the heavy tests (`std::thread::scope`
   chunking as in `serverload_patterns`), failures sorted by seed so reports
   and minimised files stay deterministic. Expected: ~6–12 min per OS [E].
4. **Release reuses CI**: `verify` requires a successful `push` CI run for
   exactly `$GITHUB_SHA` with every required job passed, else waits or runs
   the suite. Pull-request runs do not count (they test a merge commit).
   Saves ~80 min per tag and strengthens the check (three OSes, not one).
5. **Cancel superseded pull-request runs** (`concurrency` with
   `cancel-in-progress` only for pull requests; never on main).
6. Optional, separately reviewed: cheaper world hashing in the debug memo
   check, with its own planted-fault proof.

Not recommended: docs-only path filters (tests read `docs/reference`,
`docs/overpy-matrix.md`, `docs/qualification/*`, `docs/std.md`); sccache
(compile is ≤2 min with a cache hit); moving generators to nightly or one OS
(less verification per commit); paid larger macOS runners.
