# Qualification: Phase II A4, `sum` and `sum_by`

_2026-12-09, branch `p2/a4-sum`, against phase2/main 5bd6247. Completes
package A item 4 of [docs/design/phase2.md](../design/phase2.md); the rest
of A4 is in [phase2-A4.md](phase2-A4.md) and
[phase2-A4-picks.md](phase2-A4-picks.md)._

## What is new

| Call | Result |
|---|---|
| `a.sum()` | the sum of an array of numbers |
| `a.sum_by(\|x\| expr)` | the sum of `expr` over the elements; `\|x, i\|` also gives the index |
| `zones.sum_by(\|z\| z.radius)` | the same over an array of structs, or a selection of one (`filter`, `sort_by`, `slice`, ...) |

An empty array, or an empty selection, gives 0. `sum()` of an array of
structs is E0335 (name a field with `sum_by`), a closure that does not
give a number is E0313, and `sum` where a loop cannot run is E0537 (below).
A user function named `sum` or `sum_by` (and `std::array::sum_by`) still
wins over the method on a plain array, as for every method.

## How it is compiled

The Workshop has no element that adds up an array, and `Mapped Array` has
no way to carry a total from one element to the next, so a sum is a loop
into a temporary:

```
Global._tmp0 = 0;
For Global Variable(_tmp1, 0, Count Of(Global.xs), 2);
    Global._tmp0 += Global.xs[Global._tmp1];
    Global._tmp0 += Global.xs[Global._tmp1 + 1];
End;
```

* **Index order.** The total is built one `+=` at a time, element 0
  first, so the result does not depend on how the game orders anything,
  and is the 32-bit sum a `for` loop gives. (`behaviour/sum.ovr`:
  `[2^24, 1, 1].sum()` is 16777216 and `[1, 1, 2^24].sum()` is 16777218.)
  A tree or a halving pass would add in another order and give other
  floats.
* **The closure is a statement of the loop.** The element is bound to
  `Value In Array(a, _i)` (for a struct, each field to
  `Value In Array(column, _i)`, or `column[selection[_i]]` for a
  selection) and the closure's body is the term added in the loop body.
  It is not an argument of an array function, so nothing nests: an inner
  `filter`, `any` or `sum_by` in it is one level, and may read the outer
  element, which the nesting pass would refuse (E0535) in a `map` or
  `filter` closure. `sum_by(|z| zones.filter(|q| q.owner == z.owner).len())`
  compiles.
* **Two elements an iteration for a bare `sum()`.** A read past the end of
  an array gives 0 (check A6, passed in game), which adds nothing, so
  `_i` steps by 2 and the body adds `a[_i]` then `a[_i + 1]`, still in
  index order, with no tail for an odd length. A closure's term is not 0
  past the end (`|x| x + 1` is 1), so `sum_by` adds one element an
  iteration, and the sum of a struct array does too.
* **`Modify`, not `Set`.** `_sum += t` reads the total itself: one
  value cheaper per element than `_sum = _sum + t` (8 against 7 per
  element in the first build, measured at the busiest tick).
* **The array is read in place** when it is a variable the closure cannot
  write (the same test `for` uses, `expr_calls_writer`); otherwise (a
  computed array, or a closure that calls something that may write it) it
  is copied once to a temporary first.

## Where a loop cannot go: E0537

A loop is a statement, so `sum` is refused, with the new error E0537 and
the advice to compute it in a `let` first, in:

* a rule condition (`when xs.sum() > 3`);
* a `while` condition and an `else if` condition;
* the closure of an array function (`xs.any(|x| x == ys.sum())`);
* an argument the game keeps evaluating, where a loop would run once and
  leave the value stale (the text of a HUD, an effect).

It goes where a statement can come first: a `let`, an `if` condition, an
operand, a call argument, a `for` range, a function or subroutine body,
a player rule, and either side of `&&` and `||`. (A `big_message` text is
evaluated once, so it is allowed.) `random()` and `shuffled()` of structs
are refused in the same places for the same reason (E0335); E0537 is new
rather than E0335 because the cure differs from E0535's and the message
names the loop. The existing code E0535 would be wrong: nothing is
nested.

## What it costs (measured with `overrust cost`)

Work per run of the statement, from the simulator's counts (class
`action` and `value`, and `array_element`, the elements that `Filtered`,
`Mapped` and `Sorted Array` visit), as the difference of the per-second
work (on-change-strict) of a rule that runs the statement 4 times a
second and one that runs `out = 0`, divided by 4; 20 and 40 elements, and
the slope between them per element. Programs and the table:
`C:\OverRust-durable\evidence\a4-sum-2026-12-09` (`programs/`,
`cost-table.txt`; `node programs/m2.js` regenerates it).

| Statement | actions per element | values per element | array elements per element |
|---|---|---|---|
| `xs.sum()` (built in, 2 elements an iteration) | 1.50 | **5.86** | 0 |
| `for i in 0..n { acc += xs[i] }` (one an iteration; the built-in `sum_by(\|x\| x)`) | 1.94 | 6.78 | 0 |
| the same with `step 2` and `xs[i]`, `xs[i + 1]` (what `sum()` compiles to) | 1.50 | 5.86 | 0 |
| `while i < n { acc += xs[i]; i += 1 }` | 3.88 | 9.69 | 0 |
| halving with `slice` and `map` until one is left (adds in a different order) | 0.39 | 6.25 | 0.97 |
| `xs.sum_by(\|x\| x * 2)` (built in) | 1.94 | 8.72 | 0 |
| `for x in xs { acc += x * 2 }` | 1.94 | 8.72 | 0 |
| `xs.map(\|x\| x * 2).sum()` | 1.50 | 8.77 | 0.97 |
| `zones.sum_by(\|z\| z.r)` (built in) | 1.94 | 6.78 | 0 |
| `for z in zones { acc += z.r }` | 1.94 | 6.78 | 0 |
| `zones.map(\|z\| z.r).sum()` | 1.50 | 9.74 | 1.94 |
| `zones.filter(\|z\| z.o == 1).sum_by(\|z\| z.r)` (built in) | 1.94 | 15.50 | 1.94 |
| `zones.filter(\|z\| z.o == 1).map(\|z\| z.r).sum()` | 1.50 | 15.55 | 2.91 |

What the figures decide:

* **A loop against the alternatives.** The loop costs fewer values per
  element than a `while` (9.69), than materialising the terms with `map`
  and then summing (a tie for a closure over plain numbers, 8.77 against
  8.72 values, though `map` adds about one array element an element; for a
  field of a struct array the gain is real, 9.74 against 6.78 values, plus
  1 to 2 array elements an element), and than the only loop-free fold there is (halving: 6.25
  values and one array element per element, and a different order of
  addition). Against the halving fold the unrolled loop is 6% cheaper in
  values and does no array visits.
* **`Modify` against `Set`** is 1 value an element (8 to 7).
* **Two elements an iteration** is 0.92 values and 0.44 actions an
  element cheaper than one (13.6% of the values, 23% of the actions), at
  8 more elements of program per `sum()` (28 against 20 for the one-element
  loop of the same statement; `overrust stats`). It is used for a bare
  `sum()`, whose term is exact past the end, and not for `sum_by`.
* **Hoisting `Count Of(xs)` into a local** before the loop gives the
  same work (a handwritten `let n = xs.len(); for i in 0..n`, 150 values
  at 20 and 290 at 40 at the busiest tick, as without it); the generic
  hoist pass already does it where it pays, so the sum lowering does not.
* **Elements** (`overrust stats`, the program with `out = 0` has 7):
  `xs.sum()` +21, `xs.sum_by(|x| x * 2)` +16, `zones.sum_by(|z| z.r)`
  +13, `zones.filter(..).sum_by(|z| z.r)` +29. The same statements by
  `map` and `sum`: +28 and +30.

The prices of the classes are provisional (load sitting 2,
[phase2-load2-refit.md](phase2-load2-refit.md): a value about 9.15 per
value, an action 0 within error, `array_element` 0 within error), so
these are counts of work, not a load. No sum has been run in game.

## Evidence

| Check | Result |
|---|---|
| `tests/behaviour/sum.ovr`, simulator, every optimisation mode | 43 of 43 checks, `DONE ok` |
| `tests/behaviour/struct_arrays.ovr` (and `verify/struct-arrays.ow`), five new rows | 58 of 58 checks, `DONE ok` |
| `tests/sum.rs`, `tests/cases/sum.err.ovr` and `sum.ovr` (golden) | shape of the loop, no nesting, E0537 where it cannot go and where it can, wrong uses |
| struct-array differential (`tests/v03`), two new queries (`filter(..).sum_by(..)` and `sum_by(\|zq, zi\| .. + zi)`), compared with the Rust model | 300 programs and the 100 packed ones, every mode agrees (18 of the first 40 programs use `sum_by`) |
| fmt, clippy `--workspace --all-targets -D warnings`, release workspace suite | ok; 113 suites, 1283 passed, 0 failed, 5 ignored (`C:OverRust-durableevidence4-sum-tests-2026-12-10.log`). `closure_params_neutral` pins: the two programs that changed (`struct_arrays.ovr`, `struct-arrays.err.ovr`) re-pinned, the three new ones added; every other program compiles as before |

## Known limits

* **Helpers (E0537).** A `let` in an inlined helper is a statement that
  runs once. `sum` in a helper called from a live argument is refused,
  naming the helper (`wait_until(total() > 3, 10)`, a HUD text). The same
  hole is **pre-existing for other statement-producing helpers** and is
  not fixed here (to be fixed separately): with
  ```
  fn tot_f() -> Number { let t = ys.filter(|y| y > 1).len(); t + 1 }
  wait_until(tot_f() > 3, 10);
  ```
  the `filter` is computed once into `t`, and the condition reads it
  stale (probe p21 of the review).
* **Constants.** A sum of a literal array of numbers is folded at compile
  time (`[4, 5, 6].sum()` is 15, in 32 bits, in index order); any other
  sum in a `const` is E0537, without the `let` advice.
* **`Any` elements.** A literal array with a string, `null` or a bool, and
  a closure whose body is such a literal, are E0313. Where the element type
  is genuinely `Any` (an `[Any]` parameter) it compiles: the elements must
  be numbers, and a vector in one gives a vector in a number slot.
* **`skip_if`** counts the loop's actions, as it does for any `for` loop
  (pre-existing).
* **Concurrent writes.** A `sum_by` closure that waits (through a call)
  sees writes other rules make to a global array while it runs, as a `for`
  over a global array does.

## Not done

* In-game check: row 2d of the sitting now has five `sum`/`sum_by` rows
  (`verify/struct-arrays.ow`, regenerated). It needs the game: the
  unrolled `sum()` relies on a read past the end giving 0 (A6, passed),
  and the loop adds 32-bit floats in game as the simulator models.
* The cost in game load of a sum is not measured.
* `sum` of other types (an array of vectors), and a `sum` that skips a
  `Mapped Array` for a plain array in a condition, are not offered:
  a condition cannot hold a loop.
