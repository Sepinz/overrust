# Qualification: Phase II A4, methods on arrays of structs

_2026-12-03, branch `p2/layout`, package A item 4 of
[docs/design/phase2.md](../design/phase2.md#a-data-layout-and-calls-p2layout)._

## What is new

An array of structs is stored as one array per field (a column). The
array methods now work on it as on an array of numbers:

| Method | Result |
|---|---|
| `filter`, `sort_by`, `shuffled`, `slice` | an array of the same struct |
| `first`, `last`, `random` | one element |
| `any`, `all`, `contains`, `index_of` | a value |
| `map` (to a value that is not a struct) | an array of that value |

Closures take the element and, optionally, its index: `zones.filter(|z, i| i >= 2)`.

## How it is compiled

* A method runs over the indices of the array,
  `Mapped Array(column 0, Current Array Index)`. In the closure, each
  field reads `Value In Array(column, Current Array Element)`, so every
  field comes from the same element.
* Since 2026-12-26, `any`, `all` and `map` whose closure reads the first field
  only run over that field's column: `Is True For Any(column 0, .. Current
  Array Element ..)`. Not for another field (a write past the end can leave
  the columns of different lengths, and the first one's length is the
  array's), a random column, or a field that may hold arrays.
* A selection (the result of `filter`, `sort_by`, `shuffled` or
  `slice`) is an array of indices into the original columns. Each of its
  columns is `Mapped Array(selection, Value In Array(column, Current Array Element))`.
* A method of a selection runs over the selection's indices against the
  original columns. Chained filters stay linear, and a selection is
  never copied column by column.
* `first`, `last` and `random` of an empty selection read past the end
  of the columns, which gives 0 for every field, as for an empty array of
  numbers. The game gives 0 for a read past the end (check A6). Reads at
  a negative index are not measured, and none is generated.
* `random` and `shuffled` are drawn once into a temporary, so every field
  comes from the same draw. They are refused in rule conditions and
  inside closures (E0335), where a temporary cannot be set.

## Errors

`crates/overrust-compiler/tests/cases/struct-arrays.err.ovr`:

* a closure that keeps an element of an outer closure (E0406)
* `random` in a closure
* `map` to a struct
* an argument that is not a closure
* `sorted()`
* `random` in a `when` condition

## Evidence

| Check | Result |
|---|---|
| Behaviour (`tests/behaviour/struct_arrays.ovr`, simulator, every optimisation mode) | 33 of 33 checks, `DONE ok` |
| Golden cases, including the error cases | ok |
| v0.3 differential generator, extended with `filter().len()`, `map()[i]`, `filter().first()/last()` of a field, `any()` and `index_of(a[i])` | 300 programs, every mode agrees with the model |
| Mutation: remove the empty-selection guard | fails in every mode |
| Release workspace suite (merged with phase2/main 72c0927) | 67 suites, all ok |

## Not done

* In-game check. The evidence above is the simulator's. The compiled
  composition (index arrays read through `Current Array Element` inside
  `Mapped Array`) is new, so it gets a row in the next in-game sitting.
* `find`, `min_by` and `max_by` need `Option` (package B). _Superseded
  2026-12-04:_ they are done without `Option`, giving what `first()`
  gives when there is no element; see
  [phase2-A4-picks.md](phase2-A4-picks.md).
