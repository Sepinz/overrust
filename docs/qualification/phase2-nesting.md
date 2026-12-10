# Qualification: Phase II, array operations inside array operations

_2026-12-09, branch `p2/lambda-nesting` on `phase2/main` `5918007`._

## Status

Checked in game on 2026-12-10 (`verify/nesting/observed.txt`): the paste
the compiler writes for `struct_arrays.ovr` imports and passes (checks 53,
failures 0), and `verify/nesting.ow` imports with all rows passing. The
rule the game showed is in "What is not known" below; the compiler's
enforcement stands as written.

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

A function in the array argument of another (`Filtered Array(Mapped
Array(a, ..), ..)`) and functions side by side are left alone: the game
imported them (`c1` to `c3`). A *nest* in an array argument is not: a1 and
a2 (below) were refused, so the pass moves a nest wherever it stands,
including inside another function's array argument, and
`nested_lambdas_in_rule` counts it there.

The final check (`overrust_workshop::check::nested_lambdas_in_rule`)
runs after the pass in every build: a debug build asserts, and a release
build reports E0535 as an internal error, so no refused paste is written.
`tests/nesting_all.rs` compiles every OverRust program in the repository
in six modes (default, unoptimised, `--experimental all`, portable, speed
and size) and reads every committed paste, and counts none nested.

## What the game showed

The batch of 2026-12-10 (`verify/nesting/observed.txt`):

* `c0` to `c3` imported: a function in the array argument of another
  (`c1`, `c2`) and two side by side (`c3`) are fine.
* Refused with "Cannot nest more than 1 level": every case with an array
  function inside the per-element argument of another, one level (`s1` to
  `s10`), two (`d1` to `d3`), reading the outer element or not (`r1`,
  `r2`), in a rule condition, `If`, `Else If`, `While`, `Wait Until` and a
  HUD text (`p1` to `p6`), **and** a nest inside the array argument of
  another function (`a1`, `a2`).

So the rule is the conservative one the compiler enforces: no array
function with a per-element argument may stand anywhere inside the
per-element argument of another, at any depth, in any place, whether or not
it reads the outer element. Nothing the pass moves was shown to be
allowed, and E0535's cases (an inner function that reads the outer element
or index, one that draws a random value, and the places no action can come
before) stand: those programs would be refused by the game as well.

## What is not known

* Which other array functions with a per-element argument the rule covers:
  the five in the catalog (`Filtered Array`, `Mapped Array`, `Sorted
  Array`, `Is True For Any/All`) are all that were tried.
* Whether a nest inside a *non*-array function's argument (a value the
  catalog gives per-element behaviour to) is refused: none exists in the
  catalog.

## The probes

`verify/nesting.ow` (from `verify/nesting.ovr`, rows N1 to N8) is the
check of the fix: it writes eight operations inside closures of others,
and every row must read PASS in game.

`verify/nesting/*.ow` (38 pastes, `verify/nesting/gen.py`) were the
cases that decided the rule; the compiler cannot write them. One
paste each, because the game refuses a whole paste on the first bad
value; each shows `probe <id>   reads <v>   expected <v>`. The simulator
agrees with every expected value (`tests/nesting_probes.rs`). The table in
[verify/README.md](../../verify/README.md#nesting-checks-nestingow-and-probes-nesting)
says what each id decides. Run on 2026-12-10.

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

## Values of another type in a place (`p2/cast-spill`)

The same sitting refused `verify/numerics.ow`: "Encountered a value of an
incompatible type after 'Value(' on line 183", the line
`Global._tmp0 = Absolute Value(Vector(Global._hoist26, 4, 0));` from
`abs(vector(..) as Number)`. Through a variable
(`_tmp0 = Vector(..); _tmp0 = Absolute Value(_tmp0)`) it imported, so the
import check looks at the declared return type of a value in a slot, and a
variable has none. But the game imported `verify/render.ow` in the same
sitting, which holds a `Vector` and a `String` where an array goes, and a
`Number` where a `Bool` goes, so it does not refuse every mismatch.

The pass (`unnest.rs`) therefore moves a value into a temporary only for
the pairs the game has been seen to refuse, as it moves a nested closure.
Every other pair is left as written. The table, from every `.ow` in
`verify/`, `bench/` and `examples/`, the copies of the sitting of
2026-12-09 and the probes `t1` to `t11` run in game on 2026-12-10
(`verify/nesting/observed.txt`):

| Slot type, value type | Where | Status | The pass |
|---|---|---|---|
| Number, Vector | `Absolute Value(Vector(..))`: numerics.ow line 183; probe `t1` again | **refused** (2026-12-09, 2026-12-10) | moves; E0536 where it cannot |
| Number, String | `Absolute Value(Custom String("5"))`: probe `t4` | **refused** (2026-12-10) | moves; E0536 where it cannot |
| String, Number | `String Replace(.., "[X]", 2)` from `(2 + 0) as Any` (folded to the literal `2`), migrated OverPy `Update Every Frame(2)`, sitting of 2026-12-10: "Encountered a value of an incompatible type after 'Global._hoist71,'" | **refused** (2026-12-10) for a bare literal. The probe of the same day (`String Replace(Custom String("a[X]"), Custom String("[X]"), R)`, one paste each) refused R = `2` and imported `2 + 0`, `Update Every Frame(2)`, a global holding 2 and `Custom String("{0}", 2)` (each shows "A2") | moves a bare literal only; E0536 where it cannot |
| Number, Bool | `Absolute Value(1 == 1)`: probe `t2` | accepted (reads 1) | leaves |
| Number, array | `Absolute Value(Empty Array)`: probe `t3` | accepted (reads 0) | leaves |
| Number, Vector through a value declared `Any` | `Multiply` (`t5`), `Value In Array` (`t6`): never checked | accepted (read 5, 5) | leaves |
| Array, Vector | `First Of(Up)`, render.ow V6, V13, V21 | accepted | leaves |
| Array, String | `Mapped Array(Input Binding String(..), ..)`, render.ow V19 | accepted | leaves |
| Array, Number | `First Of(Count Of(..))`: probe `t7` | accepted (reads 5) | leaves |
| Array, Bool | `First Of(.. > ..)`: probe `t8` | accepted (reads True) | leaves |
| Array, Player | `Count Of(Host Player)`: probe `t9` | accepted, but it reads 0, not 1: a Player where an array goes is **not** a one-element array (a simulator fidelity point for Session 2; the compiler is unchanged) | leaves |
| Bool, Number | `If-Then-Else(Count Of(..), ..)`, `Or(Count Of(..), ..)`, render.ow V9, V12; as an `If` condition (`t10`) and a `While` condition (`t11`) | accepted | leaves |
| Vector, Player | the Workshop's own defaults (`Event Player` as a position) | accepted | leaves |
| every other pair | none | unknown | leaves, as written |

The game's rule, as far as seen: a value declared a `Vector` or a `String`
is refused where a `Number` goes, a `Number` literal is refused where a
`String` goes, and everything else tried is accepted. The pass takes the
conservative reading of the last: any `Number` (a literal, which the folder
makes of `(2 + 0) as Any`, or a value declared `Number`) in a `String`
place is moved into a `_nestN` temporary, since the game's check is by
type until a probe says otherwise. The literal needs its own case in `pair`
because it is an `Expr::Num`, which has no declared type to look up.

Measured against `d2dd90d`: of the 92 migrated corpus programs 2 change
(`11.m.ovr`, `15.m.ovr`: two moved literals each, +4 elements); no committed
`.ovr` program changes.

An earlier version of this branch also moved every unknown pair, on the
reasoning that moving is safe. It was not free: on the migrated OverPy
corpus it changed 37 of 464 inputs, six that compiled then failed with
E0500 (out of variables), and added up to 1,310 elements and 1,281 work
per second to a program, because each moved value takes a global slot
and an action. The policy now is to move only what has been seen refused.
The pass writes no warning for the others: a warning per unknown pair
would fire for every such value an OverPy program writes, and says nothing
the programmer can act on. Measured with this policy, on all 92
`*.m.ovr` in `bench/out/opy_diff` (the migrated corpus held on this
machine), against `5bd6247`: 0 outputs differ, 0 exit codes change.

The probes `verify/nesting/t1` to `t11` were what said which pairs needed
moving: `t1` and `t4` are the two refused (the table). The simulator's
reading of a mismatched value may differ from the game's, so only the
import is decided; if another pair is found refused, add it to `pair` in
`unnest.rs`.

Where a refused pair cannot be moved (nothing can come before it: a
rule, `while` or `Wait Until` condition, a `for` range, a HUD or effect, a
rule that skips by counting, a part of a closure that reads the element),
it is the error **E0536**. The temporaries are pooled: a moved value is
assigned in the action just before its reader, so one set of slots serves
every statement of every rule (`used` restarts at each statement), and a
program uses at most as many `_nestN` as its busiest statement needs. A
program that has no value of the refused pair needs none.

Only a cast can put such a value where it is in OverRust source, so only
OverRust source is checked (Workshop and OverPy input is passed as
written). No committed `.ovr` program changes against `5bd6247`, in default
and `--experimental all` (`verify/numerics.ovr` now reads its vector from a
variable itself, so the paste shows no move; probe `t1` and the unit tests
do). Stdlib wrappers and struct packing emit no
mismatched value.
