# Status

_Last updated: 2026-11-28._

## Working

* Full pipeline: parse → type check/lower → optimise → allocate → count →
  emit, plus the `overrust compile | check | stats` CLI.
* Language: globals, player variables, `#[index]`, consts, enums, inlined
  functions, `#[subroutine]`, rules with events, filters and `when`,
  `if/while/loop/for/match/break/continue/return`, locals, compound
  assignment, array push/remove, closures over arrays, method sugar, named
  and default arguments, `format!`, string concatenation and auto-splitting,
  `settings {}`, `mod` files.
* Optimisations: constant folding (Workshop semantics), constant vector
  arithmetic, named vector constants, `x[0]` → `First Of`, boolean
  simplification, constant `if`/`while` elimination, dead code after
  `Abort`, zero initialisers for globals dropped, and atomicity-aware local
  allocation.
* 36 tests: unit tests, golden tests (3 programs, 4 diagnostic cases) and a
  mutation fuzzer (200,000 iterations clean).

## Measured

Release build, Windows, one run each (not yet a rigorous benchmark):

| Input | Lines | Time | Notes |
|---|---|---|---|
| `features.ovr` | 50 | ~1 ms | 143 elements |
| `bench/gen/big.ovr` (generated) | 16,500 | ~18 ms | 1,502 rules, 87,605 elements; 2 pooled slots for 1,500 locals |

Binary size: about 800 KB (`lto = "fat"`, `strip`).

## Needs in-game verification (human)

These are assumptions the compiler currently relies on:

1. **The emitted text imports.** Paste `tests/cases/*.ow` into the Workshop.
   Check especially `Event Player.p.kills = 10` (a player variable on a
   player stored in a variable) and `For Player Variable(...)`.
2. **Element counts.** Compare `overrust stats` with the in-game counter on
   the same programs to calibrate `workshop/src/count.rs`.
3. **Atomicity.** Do `Damage`, `Kill`, `Heal` and similar fire event rules
   synchronously, mid-rule? If so, they must be yield points (ARCHITECTURE D8).
4. **Player variable reset.** Are a new player's variables 0 when they
   take a slot someone left? If yes, zero player initialisers can be
   dropped too.
5. **Negative modulo** (`-7 % 3`): result in game? Then fold it.

## Known limitations

* `continue` is emitted as the Workshop `Continue`, which misbehaves after
  an `If` in the same loop. The fix is to lower it to a forward `Skip`.
* Subroutines take no parameters; inlined functions have no early `return`.
* `assigned_later` (whether a `let` can be a pure constant) scans by name
  across the function and is conservative.
* Expression functions duplicate expensive arguments when inlined.
* A single-use local is still stored in a variable (it could be substituted).
* No localisation: output uses English Workshop names.
* `E0500` (out of variables) does not yet point at the locals responsible.

## Roadmap (in priority order)

1. In-game verification of the list above (needs the user).
2. Benchmarks against OverPy 9.7.x (compile time, RSS, element count of
   equivalent programs); harness in `bench/`.
3. `continue` → `Skip`; single-use local substitution; common
   subexpression hoisting into ephemeral locals when it saves elements.
4. Workshop text parser → decompiler (`overrust decompile`) and round-trip
   tests against emitted output.
5. Language server (diagnostics, hover with Workshop signatures,
   completion from the catalog, go-to-definition).
6. Formatter.
7. OverPy import (translate `.opy` to `.ovr`).
8. Offline simulator for tests of game logic.
