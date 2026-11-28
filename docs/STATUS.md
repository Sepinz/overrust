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
* Optimisations (default, safe): constant folding (only when 32- and 64-bit
  arithmetic agree), constant vector arithmetic, boolean simplification
  (never merging `random*` values), constant `if`/`while` elimination, dead
  code after `Abort`, per-rule local slot sharing, and, verified in game on
  2026-11-28: omitting the `End` of blocks that close a rule (A7),
  dropping zero initialisers of globals (A2), named vector constants (A3),
  `x[0]` → `First Of` (A4), folding division/modulo by zero (A5) and
  out-of-range indexing (A6), writing integer constants into format
  strings (A8), and folding negative modulo with truncation (I1).
* Experimental optimisations (`--experimental`, off by default until the
  verification mode confirms them): cross-rule shared temporaries (A1).
* `continue` never emits the Workshop `Continue`, which hangs inside an
  `If` (found in game, 2026-11-28): the statements after an `if` that
  continues move into the branches that fall through.
* `x = x op y` (also `a[i] = a[i] + y`, and `y op x` for commutative
  operators) is emitted as one Modify action. Not when the index is random.
* A function may end in an `if … { a } else { b }` value; such functions
  are pure and usable in conditions.
* A player is accepted wherever a vector is expected (its position), as in
  the Workshop.
* Locals read by actions the game keeps re-evaluating (HUDs, in-world
  text, effects, `chase_*`, `start_*`) are pinned to their own slot.
* `element_count!()` evaluates to the program's final element count.
* In-game verification mode in `verify/` (see its README).
* Tests: unit tests, golden tests (programs, experimental output, pinning,
  diagnostic cases, verification mode up to date) and a mutation fuzzer.

## Measured

Release build, Windows, one run each (not yet a rigorous benchmark):

| Input | Lines | Time | Notes |
|---|---|---|---|
| `features.ovr` | 50 | ~1 ms | 143 elements |
| `bench/gen/big.ovr` (generated) | 16,500 | ~18 ms | 1,502 rules, 87,605 elements; 2 pooled slots for 1,500 locals |

Binary size: about 800 KB (`lto = "fat"`, `strip`).

## Needs in-game verification (human)

All open assumptions are now checked by one custom game: `verify/verify.ow`
(instructions in `verify/README.md`). It reports PASS/FAIL per assumption,
a report code, and measurements (negative modulo, precision, element count).
Until a check passes, the matching optimisation stays behind
`--experimental`.

Measured in game on 2026-11-28 (verification run, 20 of 20 checks
passed): `-7 % 3` is -1 (truncated), `16777216 + 1` is 16777216 (32-bit
numbers), `sqrt(-4)` is 0, `0.1 * 3` displays as 0.30. Still open: A1
Damage and Heal (their events never fired with no source), and how the
I5 element count compares with the editor's.

Still checked only by hand: whether every golden output imports without
errors (paste `tests/cases/*.ow`).

## Known limitations

* Subroutines take no parameters; inlined functions have no early `return`.
* `assigned_later` (whether a `let` can be a pure constant) scans by name
  across the function and is conservative.
* Expression functions duplicate expensive arguments when inlined.
* A single-use local is still stored in a variable (it could be substituted).
* Without `--experimental shared-temps`, every loop counter and temporary
  has variables of its own per rule, so very large modes (about 1,000
  rules with loops) run out of the 128 globals (E0500). Verification check
  A1 decides whether sharing becomes the default.
* `!is_alive(p)` is not rewritten to `is_dead(p)`: whether the two agree
  for players that do not exist is unverified.
* No localisation: output uses English Workshop names.
* `E0500` (out of variables) does not yet point at the locals responsible.

## Roadmap (in priority order)

1. Settle A1 (Damage/Heal events never fired with no source; the
   verification mode now also tries the bot and the host as sources), then
   decide on `shared-temps`.
2. Benchmarks against OverPy 9.7.x (compile time, RSS, element count of
   equivalent programs); harness in `bench/`.
3. Single-use local substitution; common
   subexpression hoisting into ephemeral locals when it saves elements.
4. Workshop text parser → decompiler (`overrust decompile`) and round-trip
   tests against emitted output.
5. Language server (diagnostics, hover with Workshop signatures,
   completion from the catalog, go-to-definition).
6. Formatter.
7. OverPy import (translate `.opy` to `.ovr`).
8. Offline simulator for tests of game logic.
