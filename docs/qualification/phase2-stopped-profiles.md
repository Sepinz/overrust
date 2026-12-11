# Qualification: profiles count only runs the simulator did not stop

_2026-12-07, branch `p2/stopped-profiles` on `phase2/main` `d39ec60`._

## What changed

Profile-guided choices take a profile of the program in every default
world. Hoisting uses it under `--goal balanced` (when a move costs elements)
and `--goal speed`. `--experimental outline` and `condition-order` use it
too. `envelope()` scales each world's profile to the first one's duration
(`k = first.seconds / p.seconds`). A run the simulator stopped part-way
covers only the time before the stop. A run stopped in its first tick
(0.016 s) was therefore counted about 625 times over, and its counts could
decide on their own.

This became visible after `cf51ed0` (Session 2's first global pass with no
player present). Since that merge, the island-party programs stop in their
first tick in the default worlds. Their profile turned one overloaded tick
into a hot loop, and blocked hoists that save elements.

`profile_all` now keeps only complete runs. When none is complete,
`envelope_of` gives no profile, and each pass decides as it does without
one:

* hoisting decides by elements;
* outlining sees no run-time weights;
* condition order makes no change.

`709930c` also stops hoisting from profiling a second time when
the first profile came back empty. The simulation is deterministic, so a
second profile would come back the same.

Tests:

* `a_stopped_run_gives_no_profile`: a program with an endless no-wait loop
  gets no profiles, with and without threads, and compiles under Balanced
  and Speed with `outline`.
* `profiles_without_threads_are_the_same` now also checks that no complete
  run is dropped.

## Review

A rust-reviewer agent read `1bf6aed` and found nothing critical or high.

* **MEDIUM, fixed after the run:** with every run stopped, hoisting profiled
  a second time for nothing. Output is unchanged; see the follow-up compare.
* **MEDIUM, kept:** a program that stops in every world is optimised without
  run-time costs, and nothing tells the user. A diagnostic would change
  every such program's findings, so it is left for later.
* **LOW, kept:** the stop is a cliff. A run that stops at tick 300 of 313
  loses all its counts. Keeping long partial runs, or using one unscaled
  when there is no complete run, is possible later.
* **LOW, kept:**
  * The new test does not compare its output with a compile without a
    profile.
  * No test has some worlds stopping and others not.
* **CHANGELOG:** accurate. For condition order, "as without a profile"
  means no reordering.

## Evidence

Base: `bin/overrust-p2main-d39ec60-s1.exe`. New:
`bin/overrust-p2prof-1bf6aed-s1.exe`. The run is in
C:\OverRust-durable\qual\p2-stopped-profiles-2026-12-07 (SHA256SUMS).

**Suite:**

* fmt, clippy, MSRV 1.88: pass.
* Release tests: 92 suites, 1015 passed.
* Generators at 2000 programs each: pass.
* Fuzz at 200,000 iterations: pass.
* promo-check exits 1, as on the base: its pastes predate the branch.

**Corpus:** 435 inputs in each of default, goal-speed, verbose-syntax and
portable. Output differs for 6 inputs in every mode:

* the island-party family: `61` and `77` as `.m.ovr` and `.ow`;
* `z_islandparty.opy` and its decompiler result.

W06xx findings and decompile are unchanged. OverPy compile differs for the
2 `z_islandparty` inputs; OverPy migrate does not.

**Behaviour:** 24 changed outputs, and 0 behave differently in the
simulator.

**Load:**

* Elements: −36 over the 6 programs in each of default and goal-speed, and
  −12 over the 2 OverPy ones.
* The change is the hoists the stopped profile used to block. For example,
  `Custom String("BY TEHFOOT")`, appended twice in a one-off setup rule, is
  now set once into a global.
* Work/s rises by 31.2 or 62.5. These programs stop in their first tick in
  both base and new. That figure is one or two extra assignments in a
  0.016 s run (1 / 0.016 = 62.5), not a rate the game would sustain. No
  program that runs the whole way changes.

**Follow-up** (`followup-709930c/` in the run folder): the binary after the
re-profile fix, compared with the qualified `1bf6aed`. It gives the same
output for every input, and the same release test count.
