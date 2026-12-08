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

Not affected (correct before): a tail `match` (number, `Option<Player>`,
enum; also a `#[subroutine]` one), `&&` and `||` in a tail, `let x = if
c { f() } else { 0 }` and `if let` / `match` used as a value (they go
through `branch_value`).

Not expressible: a tail `if` whose branch is `{ stmt; expr }` (E0462
before and after: a branch of a value `if` is one expression), and a tail
`if let` (also E0462; `let v = if let ..; v` works and was correct).

## Tests

* `tests/behaviour/tail_if.ovr`: 53 checks counting the side effects of
  the taken and the untaken branch for every shape above, run in every
  optimisation mode by `simulate::behaviour_checks_pass_in_every_mode`.
  On `phase2/main` it fails (21 checks in each mode).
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
sessions) were compiled with the compiler of `2e4b799` and with this
branch, default and `--no-opt`, output and diagnostics compared: **none
changed**. The only differences are the two new files. No program in the
repository had a tail `if` whose branches have statements, so no
published example, std function or benchmark was affected.

## Session 1's numbers

PENDING: Session 1 to fill in (a rebuild of the pins, the in-game
check of the example above, and the size and work of the programs it
changes, if any).

| | base `2e4b799` | this branch |
|---|---|---|
| 113-program pin | PENDING | PENDING |
| in-game: `hits` after `out = g()` with `c = 0` | PENDING | PENDING |
