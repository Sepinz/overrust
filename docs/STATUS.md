# Status

_Last updated: 2026-11-28._

## Working

* Full pipeline: parse → type check/lower → optimise → allocate → count →
  emit, plus the `overrust compile | check | stats | fmt` CLI.
* Source printer and formatter (`overrust fmt`, `--check`): comments,
  literal spellings, parentheses and single blank lines survive; a
  statement with a comment inside an expression is kept as written,
  re-indented. The formatter reparses its output and refuses to write
  anything whose tree or comments differ from the input. Tested on every
  `.ovr` file in the repository (same compiled output, idempotent), on
  generated trees (the printer adds exactly the parentheses a tree needs)
  and in the fuzzer. 46 ms for the 200 KB, 1,000-rule workload.
* Workshop text parser (`overrust-workshop/src/parse.rs`): reads pasted
  Workshop text, in infix and function form, into the compiler's IR.
  Names with spaces and punctuation are joined against the catalog,
  ignoring case. Missing arguments take the catalog defaults, and an
  unclosed block ends with its rule. Every program in the repository,
  compiled in five output modes, parses back to identical text with the
  same element count. Fuzzed programs also round-trip. Mutated Workshop
  text never crashes it. It reads every OverPy, WrightKit and OSTW
  benchmark output, and the element counts it gives them match
  `bench/wsstats.py` exactly on all 20 files. It parses the 1,000-rule
  outputs in 5 to 8 ms.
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
  2026-11-28: omitting the `End` of `If`/`Else` blocks that close a rule (A7; loops
  always keep theirs, since their `End` jumps back),
  dropping zero initialisers of globals (A2) and of player variables
  (P1), named vector constants (A3),
  `x[0]` → `First Of` (A4), folding division/modulo by zero (A5) and
  out-of-range indexing (A6), writing integer constants into format
  strings (A8), and folding negative modulo with truncation (I1).
* Cross-rule shared temporaries: locals not live across a wait share
  variables across rules (verified in game, check A1, 2026-11-28).
* Experimental optimisations (`--experimental`):
  * `is-dead` (check A9): `!is_alive(p)` → `Is Dead(p)`.
  * `outline` (check A10): action sequences that repeat move into generated
    subroutines when that saves elements (`src/outline.rs`). Measured:
    1,000-rule benchmark 24,638 → 14,609 elements, King of the Hill 786 →
    785, verify mode 2,195 → 2,133. A property test outlines random
    programs, inlines the calls back and requires the original program.
* `--portable`: output WrightKit also reads (every `End`, no `^=`);
  `bench/wright_check.py` checks every test program in that mode.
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
* `overrust decompile` turns Workshop text (from OverRust, OverPy, OSTW,
  WrightKit or by hand) into formatted OverRust: operators, `+=`,
  `.push`, `if/else if`, `while`, counting loops, `format!`, enum paths,
  trailing defaults dropped. Where the Workshop mixes types (OSTW writes
  `Empty Array` for 0) it adds `as Any`. Decompiling and recompiling
  every benchmark output never adds elements; OSTW's outputs shrink
  (rules100: 2,724 to 2,606).
* `for global i in a..b` and `for p.i in a..b` count in a declared
  variable; `e as T` casts; `r#loop()` names keyword-named actions.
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
numbers), `sqrt(-4)` is 0, `0.1 * 3` displays as 0.30. `Damage` and
`Heal` with no source change health but fire no event; with a player as
the source they fire, after the rule waits (A1 passed, 22 of 22 checks).
Still open: how the I5 element count compares with the editor's, and the
calibration pack (`verify/calibration/`, five pastes) that measures the
real cost of twelve constructs. Every element figure in this repository
comes from the cost model until then. WrightKit's model agrees with ours
on the calibration files but counts 9 fewer on King of the Hill.

Still checked only by hand: whether every golden output imports without
errors (paste `tests/cases/*.ow`).

Assumed by the Workshop parser, not yet checked in game: the game reads
names regardless of case (OSTW writes `Visible To And String`), and its
own exports nest mixed infix operators with the usual precedence
(`||` < `&&` < comparisons < `+ -` < `* / %` < `^`). Our emitter
parenthesises every nested operator, so our own output does not depend
on either.

## Known limitations

* Subroutines take no parameters; inlined functions have no early `return`.
* `assigned_later` (whether a `let` can be a pure constant) scans by name
  across the function and is conservative.
* Expression functions duplicate expensive arguments when inlined.
* A single-use local is still stored in a variable (it could be substituted).
* No localisation: output uses English Workshop names.
* `E0500` (out of variables) does not yet point at the locals responsible.
* The Workshop parser drops disabled conditions (with a warning): the IR
  has no place for them. It does not read localised (non-English) text.
* The decompiler drops action comments (W0704) and disabled actions.
* OSTW's 1,000-rule benchmark output declares global variables in slots
  128 to 171, beyond the Workshop's 128. The parser reports them.

## Roadmap (in priority order)

Order chosen by dependency: each step builds on the one before it.

1. In game: calibration pack, checks A9 to A11, I5 element count. Then
   promote the flags that pass and re-tune outlining with real costs.
2. ~~Source printer~~ and ~~formatter~~: done (2026-11-28).
3. ~~Workshop text parser~~ and ~~decompiler~~: done (2026-11-28).
4. Simulator: an interpreter for the IR. Differential tests run each
   program with and without every optimisation and compare the traces,
   which is the strongest correctness check available outside the game.
5. More optimisations, each judged by the simulator and the calibrated
   cost model: common subexpressions into ephemeral locals (needs an
   effect model of actions), single-use local substitution, `True`/`False`
   for 1/0 where only numbers are read (check A11), faster outlining.
6. Language server (diagnostics, hover with Workshop signatures,
   completion from the catalog, go-to-definition, formatting).
7. OverPy import (translate `.opy` to `.ovr`).
8. Large original game mode as a stress test, feeding missing features
   and optimisation opportunities back into the compiler.
