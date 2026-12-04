# Qualification: Phase II S2, exact geometry values (first part)

_2026-12-04, branch `p2s/pure-values`, against phase2/main e134a7e.
First part of S2 ("exact pure values") of
[docs/design/simulator-fidelity.md](../design/simulator-fidelity.md)._

## What is new

The simulator computes five values from the Workshop documentation
(workshop.codes wiki), where it returned oracle values before:

| Value | Computed as | Open point (ledger entry, Unknown) |
|---|---|---|
| `Angle Between Vectors` | degrees, `atan2(\|a × b\|, a · b)`; the vectors need not be normalized | a zero vector gives 90 (`geom.zero-vector`) |
| `Angle Difference` | wrapped into (-180, 180], positive if the second angle is greater | a half turn is +180 (`geom.half-turn`) |
| `Closest Player To`, `Farthest Player From` | by distance to the position, optionally of a team | dead players count, a tie goes to the first in player order, no player gives null (`world.nearest-player`) |
| `Players Within Radius`, no line-of-sight check | the players of the team within the radius, in player order | a player at the radius (within 0.1%) and a dead player count, a negative radius holds nobody (`world.within-radius`) |

With a line-of-sight check `Players Within Radius` stays an oracle value:
there is no map geometry (S5).

An open point is recorded only when it decides a result; a negative
radius is recorded whenever it occurs. A distance or radius that is not
a number is recorded too, as a guard: none can arise from a program,
since values are 32-bit numbers with NaN and infinities made 0
(`value.rs`, `f32_num`). The order of `Players Within Radius` (player
order) is unmeasured and not recorded; the entry says so.

## Decisions

* **The analysis does not fold the angle values.** They stay world reads
  in `analysis/facts.rs`, as when they were oracle values: folding
  `Angle Between Vectors(Vector(0, 0, 0), X)` or `Angle Difference(0,
  180)` would let a W06xx finding rest on an unmeasured convention that
  the analysis does not record. The simulator, which records it, computes
  them.
* **On-change and recurring.** The two player values read where players
  stand: volatile for on-change conditions, never a function of
  variables only. The two angle values are pure in both. Tests pin each
  marking (`facts.rs`, `onchange.rs`, `recurring.rs`).
* **Not done:** `Direction From Angles` and the horizontal and vertical
  angles (the documentation gives no zero direction, and two articles
  disagree on the vertical sign), `Number Of Slots`, the hero lists. They
  wait for a row that measures the convention.

## In game

`verify/geometry.ow`, sitting row 2l, rows G1 to G7, played alone once
spawned and alive. G5 measures a player at the radius along a 3 m offset,
with controls 0.01 inside and outside (it tells `<=` from `<` within
float noise only). G6 passes only if the host is still dead when it
reads. G7 asks what the closest player of the empty team is.
`tests/geometry_mode.rs` plays the paste in the simulator with the host
alone: every row passes, and the paste equals the compile.

## Compiled output

**Compiled output changes, in every mode, for 12 of 424 inputs.** Base:
`bin/overrust-enum-0351a8c.exe` (phase2/main e134a7e's compiler; later
commits changed no crate). The 12 are `bench/out/opy_diff` 19 to 22
(`.m.ovr` and `.ow`) and four WallerTrevor zombies build programs; the
same 12 in the default, `--goal speed`, `--verbose-syntax` and
`--portable` modes. The cause is hoisting priced by the simulator's
profile: `speed` always profiles, and the default goal (`balanced`)
profiles when a move out of a loop costs elements (`lib.rs`, `hoist`).
These programs use `Players Within Radius` (38 times in 19.ow), whose
simulated results changed, so the profile changed and with it whether a
hoist pays (19.ow: `_hoist124 = Event Player.swap` is no longer made).
`analysis/facts.rs` is not the cause: with the angle values kept as
world reads the same 12 differ.

Every changed output was compiled by both builds and the two run against
each other with `overrust compare`: 48 of 48 behave the same. No W06xx
finding changed in any mode; decompile is identical (106 inputs); the
OverPy corpus compiles and migrates as before (95 and 99 succeed), the
four zombies programs with different output, exit 0 in both.

## Simulator outcomes

`tests/sim_bench.rs` over the OverPy corpus (793 runs, 5 repetitions),
against phase2/main 34a0611's simulator: 216 runs in 30 programs end with
a different fingerprint, all of them programs that use the five values.
No run ends differently or at another tick; simulated work is 0.04%
lower. These are simulator outcomes, not game measurements: rows G1 to
G7 are unanswered until the sitting.

## Checks

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` | clean |
| `cargo test --workspace --release` | 87 "test result: ok", 0 failed |
| `sim/geometry_tests.rs` (14), marking tests in `facts.rs`, `onchange.rs`, `recurring.rs` | pass |
| `tests/geometry_mode.rs`: G1 to G7 pass in the simulator, observed file, paste equals compile | pass |
| `verify/load` unit tests, `bench/test_simbench_report.py`, `verify/load/gen.py --check` | 73 OK, 5 OK, OK |
| Compile compare (4 modes, 424 inputs), decompile, OverPy corpus | as above |
| Behaviour of the 48 changed outputs | 48 same |

## Evidence

C:\OverRust-durable\evidence\s2-pure-values (SHA256SUMS): the corpus
runs before and after, `compare.txt`, `behaviour.txt`, the test log and
this branch's binary. The review of 65aad2e is in
C:\OverRust-durable\qual\s2-pure-values-review-2026-12-04.
