# Qualification: constant-only enums used as values

_2026-12-07, branch `p2/enum-values` on `phase2/main` `816ae18`. A
correctness fix found while qualifying Phase II B2 (second part)._

## What was wrong

A constant-only enum (`HudLocation::Left`, `Icon::ArrowDown`,
`ChaseRateReevaluation::None`) has no value in the game. It may stand
only where an action or value asks for that enum by name. The compiler
also accepted one where a value is taken, and wrote it bare:

| Source | Written before |
|---|---|
| `small_message(all_players(), HudLocation::Left)` | `Small Message(All Players(All Teams), Left)` |
| `chase_global_var_at_rate(c, ChaseRateReevaluation::DestinationAndRate)` | `Chase Global Variable At Rate(c, Destination and Rate, 0, Destination and Rate)` |
| `w = [Icon::ArrowDown, Icon::ArrowUp]` | `Global.w = Array(Arrow: Down, Arrow: Up)` |
| `if HudLocation::Left == w { .. }` | `If(Left == Global.w)` |
| `global g: Any = HudLocation::Right;` | `Global.g = Right` |

Neither the game nor the Workshop parser reads that text back. The
200000-iteration mutation fuzzer found it on `p2/option-2`, after that
branch's new test files changed the fuzzer's seeds. The base compiler
writes the same text for the input, so the bug predates both branches.

## The fix

E0451 for a constant-only enum used as a value. The check runs on each
statement as it is emitted, and on a rule's conditions
(`crates/overrust-compiler/src/lower/bare.rs`). Every path is therefore
caught in one place:

* an `Any` argument, `as Any`, or a user function's parameter or return;
* an assignment or a variable's initial value;
* an array literal, an `if` or `match` value, `==`, or `format!`.

Some enums are not affected:

* Enums with a value form (Hero, Button, Color, Team, Map, GameMode) are
  wrapped (`Hero(Ana)`) before the check.
* Game strings are written quoted.
* A constant given to the argument that asks for it is unchanged.

Where the argument check already refused the constant in the same
statement, no second error is given.

## Review

A rust-reviewer agent read the change three times.

| Round | Commit | Found | Outcome |
|---|---|---|---|
| 1 | `19b7e11` (on `p2/option-2`) | The narrow fix checked call arguments only. `as Any`, user functions, assignment, arrays, `if` and `match`, `==` and `format!` still wrote the bare text (shown by compiling). | Reverted there (`dd78ba7`). Rewritten here as one check at statement emission (`e489e92`). |
| 2 | `e489e92` | MEDIUM: an error in a global or player initial value was placed at offset 0, and could hide a second one. LOW: the walk had no memo, so shared values could be walked again. | Fixed in `1fe690d`, with tests. |
| 3 | `1fe690d` | Nothing above LOW; approved. | See the limits below. |

Limits:

* One error is given per statement. The constant in an `if` condition
  is shown only after one in its body is fixed. In a struct's initial
  value, the second field is shown only after the first is fixed.
* A constant given to a function and refused inside it is reported in
  the function, not at the call.
* A constant stored in a local and refused later (`place(if .. {
  HudLocation::Left } ..)` in `tests/cases/enum-constants.err.ovr`) is
  reported twice: where it is stored and where it is used.

## Evidence

C:\OverRust-durable\qual\p2-enum-values-2026-12-07b (SHA256SUMS).

* Base: `bin/overrust-p2main-816ae18-s1.exe`.
* New: `bin/overrust-p2enum-1fe690d-s1.exe`.
* Folder `p2-enum-values-2026-12-07` is void (`VOID.txt`): it was
  stopped on purpose for the round 2 findings.

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 92 suites, 1017 tests, all ok |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| `tests/cases/enum_value_slot.err.ovr` | Each path is refused, with its line: arguments, `as Any`, a function's parameter and return, a struct field, assignment, two initial values, an array, `if`, `match`, `==`, `format!`, an `if` condition and a rule condition. Value-form enums, game strings and named arguments are accepted. |
| Compiled output, four modes, 435 inputs | 0 differ |
| Decompile, 109 inputs | 0 differ |
| OverPy corpus, 121 programs, compile and migrate, with and without scripts | 0 differ |
| `overrust simulate` and cost, 435 inputs and the corpus | 1 differs: `tests/cases/enum-constants.err.ovr`, which fails before and after, now with the added errors |
| Behaviour and measure | 0 changed outputs |

No program that compiled before is refused: the compiled output of every
input is the same.
