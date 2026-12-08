# Qualification: a tail `if` ran the side effects of both branches

_2026-12-08, branch `p2/tail-if-effects` on `phase2/main` `2e4b799`. A
miscompile found on `phase2/main` and confirmed on 1.0.0-rc.1 and on
`v1.0.0-rc.2` (checked with `git show v1.0.0-rc.2:<file>`: the same
`if_value`, `value_if_val` and struct `if` code)._

## The fault

```
global c: Number = 0;
global hits: Number = 0;
global out: Number = 0;
fn f() -> Number { hits += 1; 5 }
fn g() -> Number { if c == 1 { f() } else { 0 } }
rule "go" { out = g(); }
```

compiled to `Global.hits += 1; Global.out = (Global.c == 1) ? 5 : 0;`:
the statements of the branch not taken ran every time.

Root cause: an inlined function's tail `if` (`if_value` in
`lower/call.rs`) lowered both branches into the current block and built
`If-Then-Else` from their values, so every statement a branch produced
stayed in the block, ahead of the select. The `if` expression
(`let x = if ..`) takes each branch's statements apart with
`take_since` and hands them to `branch_value`, which keeps the select
when they change only locals and otherwise emits an `If` statement that
stores the value in a temporary. The tail `if` skipped that.

## The fix

* `if_value` (tail `if`, `else if` chains by recursion) now marks, takes
  each branch's statements and calls `branch_value`.
* Struct values had the same fault in two places, a struct-returning
  tail `if` (`value_if_val`) and a struct-valued `if` expression (also in
  a rule). Both now call a new `branch_leaves` (`lower/order.rs`), which
  does for each field of a struct what `branch_value` does for one value.
* When no branch has statements (or only ones that change their own
  locals) the select is built exactly as before.

## Shapes checked

Affected, and fixed: a tail `if` (`else` or `else if` chain; effect in
the then, the else, or only in a later condition); the same nested in
another inlined function's tail; with arguments and with a closure in the
condition; a `bool` tail `if`; a method (`impl` fn) tail; a
`#[subroutine]` tail `if`; a struct-returning tail `if` and chain; a
struct-valued `if` expression.

Not affected by the first fault (they already took each branch's
statements apart): a tail `match`, `&&` and `||`, `let x = if ..`, `if
let` and `match` used as a value. They were wrong by the second fault
below when a branch changed the caller's own local.

Not expressible: a tail `if` whose branch is `{ stmt; expr }` (E0462
before and after: a branch of a value `if` is one expression), and a tail
`if let` (also E0462; `let v = if let ..; v` works).

## Which releases have which forms

1.0.0-rc.1 and `v1.0.0-rc.2` have the same code (`git show` of
`lower/call.rs`, `lower/structs.rs`) and are affected in: `if` as a value
and as a function's tail, `else if` chains, `match` as a value, `&&` and
`||`, and the struct-valued `if` and struct-returning tail `if`. These
forms exist only on phase2, so only phase2 fixes them: `if let` as a
value, a function ending with a `match`, and the `Option<Player>`
matches. A port to rc.2 needs only the first list.

## Second fault (review round 1, HIGH): the caller's local

`branch_value` (and `&&` / `||`, and the struct form) kept a branch's
statements, unconditionally, when `Effects::local_only` said they wrote
only locals. It counted every local as the branch's own, so a branch that
wrote the caller's `let mut ctr` through `&mut self` took that path:

```
rule "a" { let mut ctr = Counter { n: 0 };
           let v = if c == 1 { ctr.take(3) } else { 0 };
           out = v * 100 + ctr.n; }
```
compiled (2e4b799, rc.2) to `ctr_n = 0; ctr_n += 1; out = ((c == 1) ? 3 : 0)
* 100 + ctr_n`: with `c == 0` it gave 1, Rust gives 0. Now a `Mark`
records how many locals existed, and a branch is plain only if every
variable it writes was made after the mark. Wrong before, right now (the
"caller local" checks in `tests/behaviour/tail_if.ovr`, each failing on
2e4b799 and on the first commit of this branch): `let x = if`, a tail
`if` in a method, `match` as a value, a tail `match`, `&&`, a tail `&&`,
`||` (right side skipped), `if let` as a value, a nested call, and an
array push through `&mut self` (a struct field). The caller-local forms
are in the golden `tests/cases/tail_if_caller_local.ovr`.

## Tests

* `tests/behaviour/tail_if.ovr`: 122 checks counting the side effects of
  the taken and the untaken branch for every shape above, and for random
  drawn once on the taken path, a wait, player variables, a subroutine
  call in a tail branch (accepted; the expression forms refuse it with
  E0466, left as it is), a tail `if` in a player rule, in a struct and an
  array literal, and operand order (`x + t()` reads x before, `t() + x`
  after), run in every optimisation mode by
  `simulate::behaviour_checks_pass_in_every_mode`. It fails on
  `phase2/main`.
* `tests/behaviour/tail_if_field_array.ovr`: element assignment through
  a struct's array field in a branch (6 checks); apart from tail_if.ovr
  because a `#[packed]` struct refuses it (E0478), so the packed run
  skips it.
* `tests/cases/tail_if_branch_local.ovr`: a branch that writes only locals
  of its own (a `let mut` with a `for`, a local struct) stays `? :` in
  `let v = if`, a tail `if`, `&&`, `||`, a struct `if` and a struct tail
  `if`: no `If` statement in the output. It catches `local_only_since`
  turning into "never plain".
* `tests/cases/tail_if_caller_local.ovr` also holds else-if chains (and
  a condition that writes), a write in the else only, struct `if`s, a
  tail `||`, loops in a branch, three levels, field arrays (remove,
  element and field assignment) and a local array of structs.
* `tests/cases/tail_if_effects.err.ovr`: E0460 for an effectful tail `if`
  in a `while` or `when` condition, and an error (not a panic) when the
  two branches of a struct `if` are different structs.
* `tests/cases/tail_if_effects.ovr` / `.ow`: golden output; the pure
  functions (`pure_if`, `pure_match`, `pure_struct`) stay `? :`.
* `tests/eval_order.rs`: the generator has new functions, a tail `if`
  with a side-effecting branch (`tail_if`, `tail_chain`, `tail_match`,
  `tail_bool`), and fails on `phase2/main`.
* `tests/differential.rs`: a function whose result is one `if` or `match`
  is now written as a tail one (`as_tail`), so branches that call
  functions with effects are generated too. It did not find the fault on
  `phase2/main` in 60 programs (calls with effects in a tail branch are
  rare there); eval_order is the test that does.

## Programs whose output changed

All 113 `.ovr` programs of the repository on `2e4b799` (examples, std,
std tests, bench, verify, `tests/cases`, `tests/behaviour`, debug
sessions) were compiled with `overrust-p2main-2e4b799-s1.exe` and with
this branch, default and `--no-opt`, output and diagnostics compared:
**none changed**. The only differences are the new test files. No program in the
repository had a tail `if` whose branches have statements, so no
published example, std function or benchmark was affected.

## Evidence

Session 1, 2026-12-08. The compiler at `a478b11`, against `phase2/main`
`2e4b799`: C:\OverRust-durable\qual\p2-tail-if-2026-12-08b
(SHA256SUMS). Base `bin/overrust-p2main-2e4b799-s1.exe`, new
`bin/overrust-p2tif-a478b11-s1.exe`. `b770d8b` adds tests and docs only
(no file under `src/` changes), and its suite was run again.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok (`a478b11` and `b770d8b`) |
| Release workspace suite | 99 suites, 1,096 tests, all ok (`a478b11`); again at `b770d8b`: 99 suites, 1,096 tests, all ok (the new checks are inside existing tests) |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output, four modes, 440 inputs | 0 differ |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts | 0 differ |
| `overrust simulate` and cost, 440 inputs and the corpus | 0 differ |
| Behaviour and measure | 0 changed outputs |
| `overrust test`, the 8 files with tests, default and `--fidelity strict` | 16 of 16 the same (the strict failures of `std/tests/players.ovr` and `examples/streaks.ovr` are the same on base and new) |

The fault itself, `overrust simulate` in its default world:

| | base `2e4b799` | this branch |
|---|---|---|
| The example above, `c = 0` (Rust: `hits` 0) | `hits` = 1 | `hits` = 0 |
| The caller-local example, `c = 0` (Rust: `out` 0) | `out` = 1 | `out` = 0 |
| `tests/behaviour/tail_if.ovr` (122 checks) | 79 fail | 7 fail (below) |
| `tests/behaviour/tail_if_field_array.ovr` (6 checks) | 3 fail | ok |

The 7 are the checks that need players from the first tick (options,
player variables, a player rule); `overrust simulate` seats its four
players over the first ticks. `simulate::behaviour_checks_pass_in_every_mode`
seats them at tick 0 and passes all 122 in every optimisation mode. On
the base, 72 checks fail for the faults described here.

Not measured: the example in game. The fixed output uses `If`, `Else`
and a temporary variable, the form `let x = if ..` already produced on
rc.2; no element or work count changes for any program in the
repository, since none changes.
