# Qualification: Phase II B2, `Option<Player>` (third part)

_2026-12-09, branch `p2/b2-nocopy` on `phase2/main` `5bd6247`. Package B
item 2 of [docs/design/phase2.md](../design/phase2.md); earlier parts are
[phase2-B2.md](phase2-B2.md) and [phase2-B2-part2.md](phase2-B2-part2.md)._

## What is new

`if let Some(x) = v`, `let Some(x) = v else { .. }` and `match v {
Some(x) => .. }` (as a statement or a value) copied `v` into a new
variable before the test, so that `x` kept its value whatever the body did
to `v`. They no longer copy when the copy could not be told from `v`.
`x` then reads `v` itself, and the test reads it too.

The sites that copied were `if_let`, `let_else` and `option_scrutinee`
(`match` and `if let` as a value) in `lower/option.rs`. `?` also copies
(`try_value`); it is left as it is, because its value is used by the rest
of the expression it stands in, which the check below does not cover.

## The rule

`x` reads `v` itself when all of these hold:

* `v` is a plain name (parentheses allowed) of a global, a player
  variable or a local that is a variable of its own. Not a field, an
  element, a call, nor a name that stands for another value (an inlined
  function's parameter, a closure's element): such a name can read a
  variable that the body writes under its own name.
* The scope of `x` does not write `v`, or `x`:
  an assignment to it or an element of it, `push`/`remove`, a call of a
  function that does (followed through the functions it calls), a call of
  a subroutine or of a closure (which may write anything).
* The scope of `x` does not wait (`wait`, `wait_until`, a subroutine, or
  a function that does), since other rules then run and write any global
  or player variable. A local is held to the same rule, in doubt.
* It starts no rule and holds no loop of its own, nor calls a function
  that has one.
* It calls no catalog action that keeps reading its arguments after it
  runs (`create_*`, `chase_*`, `start_*`, anything with a `reevaluation`
  parameter): it would read the variable itself after the scope ends
  (the case ARCHITECTURE.md D13 pins locals for). Any such action in the
  scope, or in a function it calls, keeps the copy, whether or not it is
  given `x`.
* It calls no catalog action that writes a variable it is given by name
  (`set_global_var`, `modify_player_var`, `chase_*_var_*`, the `For`
  forms). `stmts_write` now counts one that names the variable.
* It has no method call that cannot be resolved where the scope is
  analysed and whose name is a method of some struct. The analysis runs
  before the scope's own `let`s are bound, so `s.m()` on a struct made in
  the scope (or in a called function) is not known; it counts as writing,
  waiting and looping.
* It is a statement or value that the game evaluates once: not a rule or
  `while` condition, an `else if` condition, a closure, or an argument
  the game keeps evaluating.

The scope of `x` is the `then` block for `if let` (the `else` may do
anything), the arm that names `x` for `match` (the other arms may do
anything), and the rest of the enclosing block for `let .. else`. For a
value, it is the arm's expression: it must call no function of the
program or closure, wait for nothing and change no array.

The analysis is the one the `for x in array` check already used
(`block_may_write`, `block_may_wait`), cut to run on a run of
statements, with a loop check added. If any of it cannot be decided, the
copy stays.

## Tests

* `tests/option_direct.rs`: 13 tests that compile small rules and look for
  the copy: where it must be gone (each form), and where it must stay (a
  write, a write through a call, a function, a subroutine, a wait, a
  loop, an `if` that holds a wait, a parameter, and the rest of a block
  for `let .. else`).
* `tests/behaviour/option_direct.ovr`: 23 checks, run by
  `tests/simulate.rs` in every optimisation mode. The cases where the copy
  must stay: a write to the source, a function and a subroutine that clear
  it, a wait during which another rule clears it (`if let` and `let ..
  else`), a player variable cleared in the body, a later write in the
  block, a `match` arm that writes. With the rule forced to say "no
  change" everywhere, 8 of them fail.
* `tests/cases/option_direct.ovr` and its `.ow`: the compiled form of each
  case, copy or not.

No existing golden (`tests/cases/*.ow`) changed. `tests/simulate.rs` is
unchanged; it picks up the new program like every other. Four lines of
`tests/data/closure_params_pins.tsv` (the pinned output hashes of programs
that use no closure parameter) changed, those of `behaviour/option.ovr`,
`option_match.ovr`, `option_try.ovr` and `payload_enums.ovr`: the first two
lose copies (the table below), the other two only number their temporaries
differently (the compiled text has the same lines, with `_tmp2` and `_tmp3`
exchanged, and the same cost). They were written with `PIN_WRITE=1`, and
only these four lines were taken from the result.

## Review findings (2026-12-09), fixed

An adversarial review of `dc65ae1` found three miscompiles; each has a
probe, now a test in `tests/option_direct.rs` (and, where the simulator
shows the difference, a check in `tests/behaviour/option_direct.ovr`).

* **H1**, re-evaluated actions outlive the scope: `chase_global_var_over_time(pos,
  position_of(x), 1)` in an `if let` read the variable itself after
  `target = None`, giving (0, 0, 0). Same for `create_hud_text`. Fixed
  by the rule above (the copy stays). Compile-checked, not simulated.
* **H2**, actions with a `Var` parameter wrote unseen: `set_global_var(target,
  null)` in scope, then `x` read null. Fixed in `stmts_write`, which
  `block_may_write` uses, so the existing live `for x in arr` read of a
  variable such a call writes now copies too. That gap predates this
  branch. Output changed by that fix on the 142 repository programs
  (default and speed goals, compared with `5bd6247`): none beyond the
  option programs already listed. The copy it brings back is only seen
  in programs that pass an iterated array to such an action in the loop.
* **H3**, methods of structs bound in the scope were not resolved, so
  their writes and waits were missed (`n` was 1, not 2). Fixed by being
  cautious, as above. `method_wait` crossed a wait the same way.

## Measured saving

Evidence: `C:\OverRust-durable\qual\p2-b2-nocopy-2026-12-09`
(`measure.py`, `measure.txt`; base `bin/overrust-base-5bd6247.exe`).
Every tracked `.ovr` and `.opy` of the repository (140 programs), in the
default and the speed goal, was compiled by both builds; the programs
whose output differs were costed by both (elements, and work per second
as actions + 0.25 * values, in the three scenarios).

| Program | Goal | Elements | Work/s (skirmish, full, brawl) |
|---|---|---|---|
| `behaviour/option.ovr` | default | -9 | -0.90, -2.30, -2.30 |
| | speed | -7 | -0.95, -2.35, -2.35 |
| `behaviour/option_match.ovr` | default | -48 | -1.45, -1.45, -1.45 |
| | speed | -48 | -1.45, -1.45, -1.45 |
| `behaviour/option_try.ovr` | both | 0 | 0 (temporaries renumbered) |
| `behaviour/payload_enums.ovr` | both | 0 | 0 (two slots swapped) |
| `cases/option_direct.ovr` (new) | both | -10 (192 to 182) | -0.62 in each scenario |
| `behaviour/option_direct.ovr` (new) | both | -34 (of 899) | -1.60, -3.00, -3.00 |

Over the repository, with the review fixes (`measure2.txt`): 6 programs
differ, -101 elements in the default goal (-99 in speed), work per second
-4.57, -7.38, -7.38 (-4.62, -7.42, -7.42 in speed); the first draft
saved -57 and -2.35, -3.75, -3.75 on the four programs then tracked, which
the fixes leave as they were. No
program has more elements or more work in either goal, and none changed
its exit code. No other program uses an option test, so no other output
changed (those two that differ only renumber a temporary).

A note on the first draft of the new case, which had five tests of one
`target` in one rule: the hoisting pass then took its own temporaries
(`_hoist`) for what the tests read, and the profile showed 0.1 more values
per second (a hoisted `Health(target)` that the game evaluates when
`target` is `None`). That is the hoist pass's trade, which the no-copy
change makes possible, not the change's. The case was split into one rule
per form, which keeps it a test of the change; programs of the repository
are unaffected.

## Residual risk

* Actions that fire events (`kill`, `damage`, `heal`) are assumed not to
  run a triggered rule inside the action. If the game ran one
  synchronously, that rule could write a global or player variable in
  the scope. `event.kill-death` is unknown in the fidelity ledger, so
  this is untested in game.
* `start_rule` is treated as running another rule, and kept as a copy.

## Limits

* Only a plain name. `if let Some(x) = self.field`, `arr[i]` and a call
  keep the copy.
* A body with a loop, any call of a function (even one that writes
  nothing, in a value arm) or any wait keeps the copy: the analysis does
  not look for the writes that would matter inside them.
* `?` still copies.
* The rest-of-block check of `let .. else` is made where `block` lowers a
  block; in an inlined function's body (lowered statement by statement)
  it is never made, so the copy stays there.

## Gate

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --release --workspace --locked` | 113 suites, 1283 tests passed, 0 failed, 5 ignored (`-j 2`; log: `C:/OverRust-durable/evidence/b2-nocopy-tests-2026-12-09.log`) |
