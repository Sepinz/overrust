# Qualification: Phase II A2, allocation (first part)

_2026-12-03, branch `p2/layout`, package A item 2 of
[docs/design/phase2.md](../design/phase2.md#a-data-layout-and-calls-p2layout)._

## E0500 names where the variables go

Before this change, running out of variables gave the count and nothing
more. Now:

* The error points at the rule or subroutine that holds the most
  variables of its own.
* A note gives what the declarations take and what the shared pool
  takes.
* One note per body, for the three bodies that hold the most, lists the
  locals they keep across a wait. Compiler temporaries are counted, not
  named, and a local read by an action that keeps re-evaluating (HUD
  text, effects) is marked `(shown)`.

For example, 125 declared globals, a rule with four locals across a
wait, and a subroutine that waits give:

```
error[E0500]: out of global variables: locals need 8 slots but only 3 of 128 are free
   --> e0500.ovr:134:1
    |
134 | rule "busy" {
    | ^^^^^^^^^^^^^
    |
    = note: declared global variables take 125; locals that live across no wait share 0 slots
    = note: rule "busy" keeps 5 slots of its own: a, b, c, d, and 1 compiler temporary
    = note: fn slow keeps 3 slots of its own: slow_x, slow_ret, kept
    = help: end locals before a `wait()`, read values again after it, or declare fewer variables; ...
```

Tests: `crates/overrust-compiler/tests/out_of_variables.rs` (below the
limit, the order and names of the bodies, the `(shown)` mark).

## Deferred, with the measurements

**Folding the hoisting pool into the shared pool.** Hoisting takes
only globals that are free anyway, so its temporaries never cause E0500.
A merged pool would only let a nearly full program hoist more. Over the
1,068 programs that compile (the OverPy corpus, and the repository's
tests, examples and in-game pastes), hoisting uses 2,267 temporaries in
867 programs. The bound on what sharing could save is the sum of
`min(hoist temporaries, pooled temporaries)`, which is 60. The scripts
are kept with the evidence (`wip/session1/a2/count_hoist*.py`).

**Refined liveness** (a local assigned again starts a new range; a loop
extends a range only when the loop reads the local before writing it).
This acts on OverRust locals. The corpus is OverPy, which has no locals,
so the gain cannot be measured there. Splitting ranges also changes what
the debugger shows for a local. Both refinements wait for a corpus of
native OverRust programs that shows the gain.
