# Qualification: Phase II A3, re-entrant calls

_2026-12-03, branch `p2/reentry`, package A item 3 of
[docs/design/phase2.md](../design/phase2.md#a-data-layout-and-calls-p2layout)._

## What changed

Subroutine parameters and locals are pinned variables, one set per
subroutine (per player for `#[subroutine(player)]`). Until now a call
that could re-enter its own subroutine, directly or through others, was
refused when the caller read one of them after the call (E0464):
`n * fact(n - 1)`. Now the caller saves those values on a stack:

```
If(Global.fact_n <= 1);
    Global.fact_ret = 1;
    Abort;
End;
Global._t = Global.fact_n;
Modify Global Variable(_stack, Append To Array, Global._t);        // push
Global.fact_n -= 1;                                                 // argument
Call Subroutine(fact);
Global._t = Global._stack[Count Of(Global._stack) - 1];             // pop
Global._stack = Array Slice(Global._stack, 0, Count Of(Global._stack) - 1);
Global.fact_ret = Global._t * Global.fact_ret;
```

(The actions of `fact` as compiled. `n` is copied to `_t` before the
call, so only `_t` is read after it and only `_t` is saved.)

* **Where.** The push goes before the argument writes (the call's own
  arguments overwrite the slots it saves). The pop is exactly the n + 1
  actions right after the call: one `Value In Array` per value, counted
  from the end, then one `Array Slice`. With more than one value the push
  appends `Array(v1, ..., vn)`, which `Append To Array` flattens (X1).
* **What.** The values the caller reads after the call, or anywhere in
  the outermost loop around it: parameters, locals, compiler temporaries,
  `for` counters and the fields of struct locals. Two analyses must both
  say a value is read: the existing source-level `read_after` analysis
  (which follows `return`s and arms) and a scan of the emitted actions
  (which sees what lowering and the optimiser left). Only scalars: a live
  array keeps E0464, since how the game nests an array in an array is
  not measured.
* **Which calls.** Only calls that can re-enter their own cycle, and only
  when something is live. Every other call compiles as before: the 292
  corpus programs and 35 rc.1 test cases compile byte for byte the same
  (below).
* **Storage.** One variable, `_stack`, per scope (global, and player for
  player subroutines), created on first use and pinned to its own slot.
  A program with no spill has none.
* **Cost per spilling call.** 1 action before it, n + 1 after it. The
  stack holds 1,000 values, so depth × values per frame must stay under
  1,000. The depth is not known at compile time; simulated games report
  an array past 1,000 elements (W0652).
* **Only measured behaviour:** `Append To Array` (X1), the 1,000-element
  cap (L4), in-range `Value In Array` (A6) and `Array Slice`.

### Diagnostics

* **E0464** now concerns arrays only: "the array `xs` is live across a
  call that re-enters its subroutine ... array values are not saved",
  with a help to use it before the call, pass it as an argument, or keep
  it in a global or player variable.
* **W0110** (new): a recursive subroutine that spills and waits, and is
  entered from two or more rules on the same stack. Their pushes and pops
  interleave, and each would restore the other's values.
* **W0109 and W0106** used to treat any recursion as a wait. They now use
  the waits that really happen (`real_wait_points`), so `fib` called from
  two rules no longer warns.

### Debug info

Agreed with Session 2 before the change. `DebugInfo.spills` lists every
spilling call:

```
DebugSpill { origin, nth, body, callee, stack: (scope, slot),
             values: [DebugSpilled { binding, path }] }
```

`origin` is the call's source span; the call action, its push and its
pop all map to it. `nth` tells apart calls that share an origin (counted
in action order among `Call Subroutine` actions with that origin).
`values` is in push order, each with the source binding and, for a
struct field, its path. A debugger walks the frames from the innermost
outwards and reads each caller's values from the top of the stack.
Between the push and the call (the argument writes) the innermost frame's
own values are already on the stack; Session 2 handles that window.

`DebugSpilled.copy_of` (added 2026-12-03, agreed with Session 2): a
compiler temporary that is an exact copy of a binding at the call
(`fact`'s `_t = n`) names that binding, with `path` naming its leaf
(`""` for a scalar), so the debugger shows the saved value as `n`. Exact
means the temporary's last write before the push, in the same block, is
a plain read of the binding's variable, and the actions between it and
the push are plain actions. None of them is a call or control flow, and
none writes the binding. Otherwise `copy_of` is `None`. It is set only
when `binding` is `None`; a direct spill of the same binding wins in the
debugger. Debug info only: compiled output is unchanged. Tests in
`tests/spill.rs`: `fact` (copy of `n`), a computed temporary (none), a
value saved itself (none), and a struct parameter's field `p.x` (copy of
`p`, path `x`).

## A bug in 1.0.0-rc.1

A `for` loop's counter is read by the loop itself, after the body. The
read analysis did not count that read, so rc.1 accepted this program and
lost the counter in the inner call:

```
#[subroutine(global)]
fn rep() {
    calls += 1;
    if depth >= 2 { return; }
    depth += 1;
    for i in 0..2 { rep(); }
    depth -= 1;
}
```

rc.1 gives `calls == 4`; the right answer is 7. A3 records the counter
as a read, so it is saved and the answer is 7 (behaviour check and
`tests/spill.rs::a_for_counter_is_saved_across_the_call`). Evidence:
`wip/session1/a3/forcount.ovr` and `forcount_rc1.ovr` in the durable
store. A fix release for rc.1 needs approval.

## Tests

* `tests/behaviour/recursion_spill.ovr` (17 checks, in the simulator in
  every optimisation mode): `fact`, `fib`, mutual recursion (`even` and
  `odd`), a `for` loop with a total around the call, the `for` counter
  alone, early returns from nested `if`s after the call, a struct local,
  a call in the argument of another, a non-recursive call inside the
  recursion, waits inside the recursion, a player subroutine run by every
  player, one that waits while every player is inside it, and the same calls twice in a row (the stack is balanced).
* `tests/behaviour/recursion_reads_after.ovr` (15 checks): every program
  of the old E0464 cases that control flow could not save, with results
  worked out by hand.
* `tests/spill.rs` (13 tests; the four `copy_of` tests are under Debug
  info above): the push is before the argument writes and
  the pop right after the call; only values read after the call are
  saved; calls that do not re-enter cost nothing; a live array keeps
  E0464; W0110 and its absence with one rule; no W0109 for recursion that
  does not wait; the debug-info origins of call, push and pop; the stacks
  are empty when the behaviour program ends (both modes); the `for`
  counter.
* `tests/cases/recursion-flow.err.ovr` now holds the two array cases.

## Byte-for-byte comparison

`overrust-p2main-55a97ca.exe` (phase2/main before A3) against the A3
build, both with and without optimisation, on 327 inputs (192 programs
derived from the corpus, 100 corpus programs and 35 rc.1 test cases):
every output is identical except `recursion-flow.err.ovr`, which
phase2/main refuses and A3 compiles. On the repository's 87 `.ovr`
files × 2 modes: 132 identical, 38 refused by both (error cases), 4
different: the two new behaviour files, which phase2/main refuses.
Evidence: `qual/a3-reentry-2026-12-03/` (`base`, `a3`, `base-noopt`,
`a3-noopt`, `repo-compare.txt`).

## Mutations

Each mutation is applied to the source, the `spill`, `simulate` and
`golden` tests are run, and the source is restored
(`qual/a3-reentry-2026-12-03/mutations/`: `mutate.py`, a log per
mutation, `summary.txt`).

| | Mutation | Caught by |
|---|---|---|
| M1 | the pop reads the values in reverse order | behaviour, stacks empty |
| M2 | the pop slices one value too few | behaviour, push/pop shape, `for` counter, stacks empty |
| M3 | the push goes right before the call, after the argument writes | behaviour, push/pop shape, stacks empty |
| M4 | the source analysis does not count the `for` counter as a read | behaviour, `for` counter, stacks empty |
| M5 | the scan of the emitted actions ignores loops around the call | behaviour, `for` counter, stacks empty |
| M6 | player subroutines use the global stack | behaviour (`pslow`), stacks empty |
| M7 | nothing is saved | 6 tests |

M6 first survived: a player subroutine that never waits runs to the end
at once, so a shared stack gives the right answer. The check `pslow`
(a player subroutine that waits while every player is in it) was added,
and M6 is caught. M4 is the rc.1 bug above.

## Workspace

After merging phase2/main (a5b172e, with Session 2's numerics) into
the branch: `cargo fmt --check` and `cargo clippy --workspace
--all-targets -- -D warnings` are clean, and `cargo test --release
--workspace` runs 70 suites: 698 passed, 0 failed, 1 ignored
(`qual/a3-reentry-2026-12-03/merged-bb931c8.log`; before the merge,
`workspace.log`: 68 suites, 689 passed).

## Open

* **Arrays.** A live array keeps E0464 until Session 2's array paste
  measures how arrays nest in an array.
* **In game.** A spill row (fact, mutual recursion, a player subroutine)
  through Session 2's verify run; the behaviour so far is the simulator's.
* **Debugger.** Session 2 reads `DebugInfo.spills` in the DAP server.
* **Depth.** No static check of depth × frame size against 1,000;
  W0652 in simulated games only.
