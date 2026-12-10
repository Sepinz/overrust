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
* A method call is never resolved to one method. It stands for every
  method of its name, of every struct (and a free function of that name),
  and writes, waits or loops if any of them does. A catalog action called
  as a method (`a.set_player_var(v, x)`) is analysed as the call form,
  with the receiver as its first argument.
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

* `tests/option_direct.rs`: 18 tests that compile small rules and look for
  the copy: where it must be gone (each form), and where it must stay (a
  write, a write through a call, a function, a subroutine, a wait, a
  loop, an `if` that holds a wait, a parameter, and the rest of a block
  for `let .. else`).
* `tests/behaviour/option_direct.ovr`: 27 checks, run by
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

## Review findings, round 2 (2026-12-10), fixed

The re-review of `d5879d3` confirmed the three fixes and found three more
breaks, all from how a call is resolved before the scope is lowered.

* **N1**, a catalog `Var`-writing action in method syntax was not seen
  (`event_player().set_player_var(mark, null)`); it also hid the write from
  the live `for x in arr` read (probe `for1.ovr`, rule F5).
* **N2**, a re-evaluating catalog action in method syntax was not seen
  (`event_player().start_facing(.., x, ..)`).
* **N3**, the receiver's struct type was looked up in the analysing scope,
  before the scope is lowered. A struct local shadowed in the scope by
  another type resolved to the outer type, and a called function's
  parameter was looked up among the caller's names, so a write or wait in
  the real method was missed.

The fix is not to resolve. A method call is the union of every method of
its name (in `user_callees`, used by the write, wait and loop checks, in
the scope and in the bodies of the functions it calls), and a catalog
action in method syntax is analysed like the call form. Where no method
of that name writes, waits or loops, the direct read stays. The first
form of the fix, treating every such call as fully opaque, made
`behaviour/payload_enums.ovr` gain 4 elements and 0.25 work over the base
(`for s in states { sum += s.left(); }` copied `states`); the union keeps
it as it was. Probes and tests: `m1`, `msyntax`, `shadowstruct`,
`leakscope`, `for1` F5 in `tests/option_direct.rs`; three more checks in
`tests/behaviour/option_direct.ovr` (a shadowed struct's method, a method
in a called function, `set_player_var` in method syntax).

Output changed for existing programs by the write fix on `for` reads
(`measure5.txt`, 142 programs, both goals, against `5bd6247`): none; the
only programs that differ are the six that use an option test.

## Review findings, round 3 (2026-12-10), fixed

**P1**, a path call `Self::m()` inside a called method's body was resolved
by `path_fn` against `cur_impl`, the impl of the code being lowered, not
the impl the body belongs to; from a rule, or from another impl, the
write in `Self::clear()` was missed (probe `selfpath.ovr`: `n` was 1, not
2). `user_callees` now takes `Self::m(..)`, and `Type::m(..)` where `Type`
is not a plain struct name, as every method named `m` of every struct.
`B::clear()` with `B` a struct name is context-free and resolves as
before. Tests: `a_self_path_in_a_called_method_is_every_method_of_its_name`
and a behaviour check.

The effects walk was then read for every other lookup that depends on the
state of the lowerer where the walk starts rather than on the body walked.
Checked, with the result:

* `path_fn` / `cur_impl` (the finding), also reached by `callee_of` for
  a path call: now the union, above. `cur_impl` is read nowhere else in
  the walk.
* `callee_of` for a method call (`peek_struct` of the receiver, which
  looks the receiver up in the current scope): no longer used for method
  calls; `user_callees` gives the union by name (round 2).
* `root_sym` of an assignment target or receiver: for `p.v` it returns
  the root of `p` when `p` is a struct *here*, else the field. In a called
  body `p` may be a player (`p.mark = None`) while the rule has a struct
  `p`: the write was missed. Replaced in `stmts_write` by `roots_include`,
  which counts both the field name and the root of the base. Test:
  `an_assignment_through_a_name_that_is_a_struct_here_but_a_player_there_counts`.
  `root_sym` itself is still used where the loop lowers its own iterated
  array, which is the current scope's.
* `mut_self` (a `&mut self` receiver): used `callee_of`; now any of the
  union is `&mut self`.
* `is_closure_call` (`lookup` of the callee name in the current scope):
  can only say yes more often than it should in a called body (a name the
  rule binds as a closure); a closure parameter of the called function is
  `calls_own_closure`, which reads that function's own parameter list.
* `calls_own_closure`, `fns[fi].sub`, `decl_of`: of the function, not of
  the scope.
* `item` (global items): not scoped.
* `Self` in struct literals or field types, `cur_fn`, `fn_exit`,
  `inline_stack` and other lowerer state: not read in `effects.rs`; the
  analysis does no type resolution beyond the two lookups above.
* Local names in called bodies: only through `root_sym` and
  `is_closure_call`, above.

Output changed for existing programs: none (`measure5.txt`).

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
| `behaviour/option_direct.ovr` (new) | both | -34 (of 1055) | -1.60, -3.00, -3.00 |

Over the repository, with the review fixes (`measure5.txt`): 6 programs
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
| `cargo test --release --workspace --locked` | 113 suites, 1288 tests passed, 0 failed, 5 ignored (`-j 2`; log: `C:/OverRust-durable/evidence/b2-nocopy-tests-2026-12-09.log`) |
