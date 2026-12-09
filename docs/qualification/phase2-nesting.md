# Qualification: Phase II, array operations inside array operations

_2026-12-09, branch `p2/lambda-nesting` on `phase2/main` `5918007`._

## Status

**Unverified in game.** The compiler no longer writes the nesting the game
named, but whether `struct-arrays.ow` then imports is not known: lines
495, 543 and 544 of the refused paste hold only the array-argument form,
which this pass leaves alone. `verify/nesting/c1` and `c2` decide whether
that is enough; `verify/nesting.ow` and the other probes follow.

## The finding

In the in-game sitting of 2026-12-09 the game refused to import
`verify/struct-arrays.ow` (compiled from
`crates/overrust-compiler/tests/behaviour/struct_arrays.ovr`): "Error:
Cannot nest more than 1 level for some of the values in this script." No
line was given. `packed.ow`, `arrays.ow` and the others imported in the
same sitting.

The refused file has an array function with a per-element argument
(`Filtered Array`, `Mapped Array`, `Sorted Array`, `Is True For Any`,
`Is True For All`; the catalog's values with a `condition`, `mapping` or
`value_rank` parameter) inside that argument of another, at lines 469,
474, 495, 543 and 544:

```text
Is True For Any(_tmp4, zones_radius[(Count Of(Sorted Array(Mapped Array(..), ..)) > 0) ? Last Of(Sorted Array(..)) : ..] == Current Array Element)
```

The source is user code, not a lowering fault: `radii.any(|r|
zones.max_by(|z| z.radius).radius == r)` and `radii.filter(|r| r ==
zones.find(|z| z.owner == two).radius)`. `max_by` and `find` on an array
of structs are `Sorted Array` and `Filtered Array` over the indices, and
they stand in the closure of `any` and `filter`. Nothing else in the
compiler produced a nesting here: the struct-array lowering, the loop
builtins and the hoisting keep their own closures out of each other
(hoisting leaves lambda bodies alone). The same would have been refused
for plain arrays, `a.any(|x| b.max_by(|y| y) == x)`.

A function in the array argument of another, `Filtered Array(Mapped
Array(a, ..), ..)`, is common in Workshop code and is believed to be
accepted, but **no paste that the game has imported contains one**: of
every `.ow` in `verify/` and `bench/`, only `struct-arrays.ow` (refused)
has any, 12 of its 65 array functions (`max_by`, `find`, `filter` and
`sort_by` of an array of structs are `Last Of(Sorted Array(Mapped Array(
..), ..))` and the like). The three other lines named in the report (495,
a `while` condition; 543 and 544, the conditions of `Pick condition`)
hold only that form, and no nesting in a per-element argument. So the
refusal may come from the nesting this change moves out, or from the one
it leaves; `nesting/c1` and `c2` (the array argument alone) say which, and
come first (below).

## The rule now enforced

The compiler writes no array function with a per-element argument inside
the per-element argument of another, at any depth. This is the
conservative reading of the message; the exact rule is not known.

A last pass (`crates/overrust-compiler/src/unnest.rs`), run on the final
program in every mode (also with `--no-opt`, and on Workshop or OverPy
input), takes each such inner part:

* If it does not read the outer `Current Array Element` or `Index`, the
  largest subexpression around it that does not is assigned to a
  temporary global, `_nestN`, in the action just before the statement,
  and read there. Evaluated once per statement instead of once per
  element, it has the same value: no value has a side effect or an error
  (check A5), and nothing runs between the assignment and the reader, so
  the temporaries are shared by every rule. The same inner value in
  several places of one statement has one temporary; inner values nested
  three deep are assigned inner first. `If` and `Else If` conditions are
  assigned before the `If`, since they are evaluated in turn with
  nothing run between. The temporaries are the lowest free global slots.
* Otherwise it is the error **E0535**, and no program is written. The
  Workshop's `Current Array Element` is always the innermost, so an inner
  operation whose array argument reads the outer element cannot be moved
  out (and, for the same reason, cannot be written inside either; E0406
  already refuses the closure parameter's use). A random draw (`random`,
  `shuffled`, `Random Value In Array`, `Randomized Array`) in the inner
  one would be one draw instead of one per element. A place with no
  action before it or one evaluated again and again also gets the
  error: a rule condition, a `while` condition, `wait_until`, the range
  of a `for` loop, the arguments of a HUD, effect or other action that
  keeps re-evaluating them (a temporary would be read after other rules
  reused it), and a rule that skips by counting actions (an extra
  action moves where the skip lands). A program that runs out of global
  slots gets E0500.

One in a function's array argument is left alone, as are all functions
side by side.

The final check (`overrust_workshop::check::nested_lambdas_in_rule`)
runs after the pass in every build: a debug build asserts, and a release
build reports E0535 as an internal error, so no refused paste is written.
`tests/nesting_all.rs` compiles every OverRust program in the repository
in six modes (default, unoptimised, `--experimental all`, portable, speed
and size) and reads every committed paste, and counts none nested.

## What is not known

* **Whether a function in the array argument of another is accepted.**
  If `nesting/c1` is refused, this change is not enough: every
  `Filtered Array(Mapped Array(..), ..)` the struct-array lowering writes
  (and `max_by`, `find`, `sort_by` on any array) is refused, and the
  indices array would have to be kept in a temporary. That would be a
  larger change, and is not made here.
* The exact rule. "More than 1 level" could mean: any per-element
  argument inside another (what is enforced); depth 2 or more only
  (then one level is fine, and the compiler moves more than it needs);
  or any array function inside a per-element argument counted through the
  array argument too. Whether an inner function whose array argument
  reads the outer element is allowed is also open (E0535 now).
* Whether the fix itself imports: `nesting.ow` is the first check.
* Where a conditions-only place, as `p1` to `p6`, is refused for the
  same reason.

## The probes

`verify/nesting.ow` (from `verify/nesting.ovr`, rows N1 to N8) is the
check of the fix: it writes eight operations inside closures of others,
and every row must read PASS in game.

`verify/nesting/*.ow` (27 pastes, `verify/nesting/gen.py`) are the
cases that would decide the rule; the compiler cannot write them. One
paste each, because the game refuses a whole paste on the first bad
value; each shows `probe <id>   reads <v>   expected <v>`. The simulator
agrees with every expected value (`tests/nesting_probes.rs`). The table in
[verify/README.md](../../verify/README.md#nesting-checks-nestingow-and-probes-nesting)
says what each id decides, and in which order to read them. Not yet run.

If the results show depth 1 is allowed, the pass would move only from
depth 2 on, and E0535 for `r1` and `r2` could go if they import. If a
case in the array argument (`a1`, `a2`) is refused, the pass must move
those as well. Both are small changes to `unnest.rs`.

## Effect

`verify/struct-arrays.ow` (from `struct_arrays.ovr`): two statements
changed, each now has an assignment to `_nest36` just before it
(`If(!Is True For Any(_tmp4, _nest36 == Current Array Element))` and the
`find` line); the elements went from 2,898 to 2,902 (+4) and the actions
from 414 to 416 (+2), the copies of the inner expression in each
statement having become one. No other program in the repository changed:
`overrust compile` of every committed `.ovr` (default, `--experimental
all` and `--no-opt=hoist`) writes `_nest` only for `struct_arrays.ovr`,
and no golden file changed (the `closure_params_pins.tsv` digest of
`struct_arrays.ovr` was updated). `verify/nesting.ovr` is 685 elements.

## Qualification

`p2/lambda-nesting`: qualification `p2-nest-2026-12-09`
(`C:\OverRust-durable\qual`, SHA256SUMS) at `4bbd447`, against
`phase2/main` `b7f8d33` (`BASE.txt`). Review: H1 (E0535 panicked in
debug builds) and M1–M3, L1, L3 fixed in `8fdc33a`.

| Check | Result |
|---|---|
| fmt, clippy, MSRV 1.88 | ok |
| Tests (release) | 112 suites, 1265 passed, 0 failed |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output, four modes, 464 inputs | 2 differ: `struct_arrays.ovr` and `verify/nesting.ovr` (written nested by the base) |
| Decompile 156 inputs | 0 differ |
| Simulate 464 inputs and the corpus | 0 differ |
| Behaviour | 8 changed outputs (those 2 programs), 0 behave differently |
| Every `.ovr` in 14 languages | 28 differ: the same 2 programs, each reading back with no W0708 (`NOTE-langs.txt`) |
| Size and work | 2 programs, elements +23, work per second −17.2; 0 programs with more work |

Whether the game now imports `struct-arrays.ow` is not yet known: see
Status above and the probes of `verify/nesting/`.
