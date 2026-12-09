# Qualification: Phase II B4, closure parameters on `fn`

_2026-12-08, branch `p2/closure-params`, on phase2/main `d3f8383`. Package
B item 4 of [docs/design/phase2.md](../design/phase2.md)._

## What is new

A function can take a closure and the call substitutes it. Nothing is
stored at run time.

```rust
fn count_where(arr: [Number], pred: fn(Number) -> Bool) -> Number {
    arr.filter(pred).len()
}
let big = count_where(scores, |s| s > limit);
```

* **Type.** `fn(A, B) -> R`, as in Rust (`fn(Player)` gives nothing).
  `Any` stands for any type and the closure sees the type it is called
  with, so `std::array::count_where(arr, pred: fn(Any) -> Bool)` serves
  numbers, players and vectors.
* **Arguments.** A closure literal `|x| expr` (`|x| { expr }` too), or the
  name of a closure parameter of the enclosing function (forwarding). A
  named `fn` is not accepted: E0530 says to write `|x| f(x)`.
* **Inside.** `pred(x)`, and `arr.filter(pred)` (any array method,
  arrays of structs too), or passing `pred` to another closure-taking
  function. Anything else is E0531.
* **Always inlined.** A closure-taking function that is a `#[subroutine]`
  (a method too) or calls itself is E0534.
* **How.** The parameter is a binding to the closure (`Binding::Closure`).
  The caller's scopes are kept on a stack while the call is lowered; a
  call `pred(x)` evaluates `x`, swaps the caller's scopes in, binds the
  closure's parameters, lowers the body, and swaps back. The function sees
  none of the closure's names and the closure none of the function's, so
  there is no renaming to get wrong.

## Rules

* **Evaluation.** As for calling a closure in Rust: the arguments of
  `pred(x)` once, then the body, as often as the call is reached. A
  closure called twice runs twice, one never reached runs nothing (a call
  in an `if` branch runs only when the branch does). The function's own
  arguments are evaluated at its call. An argument the function reads
  after a closure that may run statements (the closure's body calls a
  function with statements, or another closure) is copied first; a
  closure that runs nothing leaves the function's arguments as they were,
  so the output equals the code written out by hand
  (`tests/closure_params.rs`).
* **Capture.** Reads only. A closure reads the caller's locals and `self`
  where it is called. Its body is an expression, so it cannot assign, and
  `push`, `remove`, `remove_at` or a `&mut self` method on a captured local
  is E0533. Changing a global, or the locals of a function the closure
  calls, is allowed. Writes are refused because
  the closure would change a variable of code that is no longer running
  its own statements, and "when" would depend on how often the function
  calls it.
* **Self-reference.** A closure given to a `&mut self` method may not read
  what the method changes (E0533): the method runs the closure after its
  changes, so the closure would read the changed value. It is judged on
  what the closure lowers to, so `self` in an inlined method, a player
  variable's field path (`p.st.n`) and an inlined function the closure
  calls are all seen, whichever place the receiver stands on. A call of a
  `#[subroutine]` in such a closure is refused outright, since a call
  carries no reads (global or player scope alike). A player variable is
  judged as a variable: another player's copy is refused too. Any field of the
  receiver's struct counts, also one the method leaves alone (kept
  conservative: `c.run(|x| x + c.other)` is refused). Read the value into
  a `let` before the call.
* **Cap.** One call may lower 256 closure bodies in all (E0534), counting
  those of array methods (`arr.filter(p)`).
* **Hygiene.** A caller `i` and a function `i` are different variables; a
  closure parameter may be named like a function local or parameter
  (`tests/behaviour/closure_params.ovr`).
* **Limits kept.** Inside a closure given to an array method, the
  element of an outer closure is out of reach (E0406, as for plain
  closures), also when the closure reaches the array method through a
  function. The same error is given when the element is passed as an
  argument into a closure whose body has an array closure of its own.
* **Conditions.** A single-expression closure-taking function can be used
  in a rule condition, as any single-expression function can.

## Errors

| Code | |
|---|---|
| E0530 | closure type mismatch: arity, result type, argument type, not a closure, a closure given no value used as one |
| E0531 | a closure parameter used as a value |
| E0532 | a runtime closure (stored, in an array, returned), or a closure type outside a parameter |
| E0533 | a closure that changes a captured local |
| E0534 | a closure-taking function that cannot inline (`#[subroutine]`, recursion) |

The codes start at E0530 to stay clear of E0497 to E0499 (payload enums)
and the rest of the E05xx block in use. E0403 is no longer reported.

## Tests

* `crates/overrust-syntax` parser tests: the type, braced bodies.
* `crates/overrust-compiler/tests/closure_params.rs`: each error, the
  closure equal to code written by hand, names, the formatter.
* `tests/behaviour/closure_params.ovr`: 29 checks in the simulator, every
  optimisation mode: captured locals and globals, hygiene, forwarding,
  nesting three deep, evaluation count, a branch, a void closure, a loop
  variable, a struct argument, a struct array, a method, a rule condition.
* `std/tests/array.ovr`: `std::array` over numbers and players.
* `tests/cases/closure_params.ovr` and `closure_params.err.ovr` (golden).
* `tests/closure_params_neutral.rs`: 113 programs of the repository
  compile to what `d3f8383` compiled them to, in the default and portable
  forms (hashes in `tests/data/closure_params_pins.tsv`).

## Open points

* Closure bodies are one expression. A body with statements is not
  supported; `|x| { expr }` is only a braced expression.
* A closure result that is a struct is not supported.
* A named function cannot be passed.
* Found while testing, fixed elsewhere: a function whose final value is
  `if c { f() } else { 0 }` ran the statements of `f` whatever `c` was.
  The fix (`p2/tail-if-effects`, in `phase2/main` `879ec50`) is merged
  into this branch, and `a_tail_if_runs_the_closure_only_when_taken` now
  runs.
* Found while testing, not changed: the language server's index of a
  program that imports std holds name references inside the std source,
  past the end of the program's own, which `tests/robustness.rs` rejects
  ("index span outside the source"). No program in `tests/cases` or
  `tests/behaviour` imported std before, so none showed it; the closure
  parameter golden case declares its functions instead, and `std::array`
  is tested by `std/tests/array.ovr`.

## Evidence

Qualification `p2-b4-2026-12-09` (`C:\OverRust-durable\qual`, SHA256SUMS)
at `65b39c4` (this branch with `phase2/main` `879ec50` merged), against
`phase2/main` `879ec50`. Inputs: every `.ovr` of this tree and the OverPy
corpus.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 104 suites, 1154 passed, 0 failed |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output, four modes, 454 inputs | 4 differ, all closure-parameter programs the base refuses: `std/array.ovr`, `std/tests/array.ovr`, `behaviour/closure_params.ovr`, `cases/closure_params.ovr` |
| Decompile, 114 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate (with and without scripts) | 0 differ |
| Behaviour (`overrust test` on the behaviour programs) | 0 changed |
| `simulate` and cost | only the same programs (and `closure_params.err.ovr`'s error output) |
| `overrust test`, the files with tests, default and `--fidelity strict` | 16 of 16 the same; `std/tests/array.ovr` is new (4 passed) |
| Size and work | nothing to compare: no program both builds compile changes |

A void run (`p2-b4-2026-12-08`, VOID.txt): the output pins
(`closure_params_pins.tsv`) dated from before the merge, so
`option_match.ovr`, whose warnings `phase2/main` changed, failed the pin
test. The pins were rewritten after the merge (`65b39c4`); the
cross-binary compare above shows the branch changes nothing else.
