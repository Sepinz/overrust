# Qualification: Phase II A4, `find`, `min_by` and `max_by`

_2026-12-04, branch `p2/array-methods` (5cec2ae, review fixes cc3ed5e),
against phase2/main 34a0611. Completes package A item 4 of
[docs/design/phase2.md](../design/phase2.md) except `sum`; the rest of
A4 is in [phase2-A4.md](phase2-A4.md)._

## What is new

| Method | Plain array | Array of structs |
|---|---|---|
| `a.find(\|x\| cond)` | `First Of(Filtered Array(a, cond))` | the first element that matches |
| `a.min_by(\|x\| key)` | `First Of(Sorted Array(a, key))` | the element with the least key |
| `a.max_by(\|x\| key)` | `Last Of(Sorted Array(a, key))` | the element with the greatest key |

Closures take the element and, optionally, its index, as for `filter`.
Each takes exactly one argument (E0463); without the check the catalog
would fill a missing condition with its default.

## Decisions

* **No element gives 0, not an `Option`.** When the array is empty or
  nothing matches, a plain array gives what `First Of` of an empty array
  gives (check A4 of `verify.ow`, passed in game: `First Of(x)` equals
  `x[0]`, also for an empty array), and an array of structs gives every field 0,
  as `first()` does. phase2-A4.md had deferred these methods to package
  B's `Option`; `first()` has no `Option` either, so B should change them
  together if it adds one.
* **Ties.** Of several elements with the same least or greatest key,
  `min_by` and `max_by` give the one the game's sort puts first or last.
  How the game orders ties is not checked; the behaviour program uses
  distinct keys.
* **`sum`** has no Workshop element and needs a loop or a fold over
  `Mapped Array`; it is left for later.
* **A user function named `find`** still wins over the method on a plain
  array, the existing rule for every method; on an array of structs the
  method wins, as for `first` and `filter`.

## How it is compiled (arrays of structs)

The selection (`Filtered Array` or `Sorted Array` of the index array) is
stored in a temporary, `k` is its `First Of` or `Last Of`, and when the
selection is empty `k` becomes one past the end of the columns, where
every field reads 0 (A6). Where nothing can be stored (a rule or `while`
condition, a closure) the selection is repeated for each field read and
for the emptiness test. That is correct, since the key is deterministic,
but dearer; docs/language.md says so and suggests a `let`.

## Evidence

C:\OverRust-durable\qual\a4-picks-2026-12-04 (SHA256SUMS). Base:
`bin/overrust-s8-2011a83.exe` (phase2/main 34a0611's compiler; 0fb94e1
changed one test file only). New: `bin/overrust-a4p-cc3ed5e.exe`.
The runs of 5cec2ae were stopped when the review fixes came and are kept
in `prev-5cec2ae/` with a note.

| Check | Result |
|---|---|
| Behaviour (`tests/behaviour/struct_arrays.ovr`, simulator, every optimisation mode) | 53 of 53 checks, `DONE ok` (was 33) |
| Error cases (`tests/cases/struct-arrays.err.ovr`) | E0463 for each wrong argument count, on arrays of structs and of numbers |
| Compiled output, four modes (default, `--goal speed`, `--verbose-syntax`, `--portable`), 422 OverRust inputs | identical except `struct_arrays.ovr`, which the base cannot compile; no W06xx finding differs |
| Decompile, 105 `.ow` files | identical |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts and hooks | identical |
| `overrust simulate` (422 inputs, 121 corpus programs) and `overrust cost` | identical except `struct_arrays.ovr` and `struct-arrays.err.ovr`, the two inputs that use the new methods |
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 84 suites, 880 tests, all ok |
| Review (rust-reviewer agent) | approved, no critical or high findings; fixed: the E0335 help list, missing tests (a selection's `min_by`, an empty array of numbers, a `while` condition, `&&` and `\|\|`, a push between picks, players); documented: the repeated selection in conditions |

New behaviour checks cover `find`, `min_by` and `max_by` of whole
arrays, of selections and of empty selections, on numbers and on
players, in a rule condition, in a `while` condition, inside another
closure, on both sides of `&&` and `||`, and after a push.

## Not done

* In-game check: row 2d of the sitting (`verify/struct-arrays.ow`, which
  now includes these methods).
* `sum`.
* Non-array receivers (`5.find(..)`) are accepted as `filter` accepts
  them, through the catalog's conversions; not changed here.
