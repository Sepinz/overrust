# Architecture

This document records how the compiler is built and **why**. Change the
code and this file together.

## Pipeline

```
.ovr source ──parse──▶ AST ──lower──▶ Workshop IR ──optimise──▶ IR
            (syntax)       (compiler)               (compiler/opt)
   ──allocate──▶ IR with real variable slots ──count/emit──▶ Workshop text
     (compiler/alloc)                              (workshop)
```

| Crate | Role |
|---|---|
| `overrust-json` | The JSON value, parser and writer (no dependencies) that the command line, the language server and the debug adapter share |
| `overrust-syntax` | Source map, spans, interner, diagnostics + rendering, lexer, AST, parser, printer, formatter |
| `overrust-catalog` | The Workshop's actions, values, events and enums, as `.def` data files |
| `overrust-workshop` | Workshop IR, hash-consing builder, element counter, text emitter, text parser |
| `overrust-compiler` | Name resolution, type checking, lowering, optimisation, allocation |
| `overrust-debug` | The source-level debugger and tracer on the simulator (`overrust debug`, `trace`, `dap`) |
| `overrust-pkg` | Packages: manifest, lockfile, version resolution, Git fetching and the cache |
| `overrust-lsp` | The language server (`overrust lsp`): protocol, documents, editor features |
| `overrust-cli` | The `overrust` binary |

The direction of dependencies is strict: `json`, `syntax` and `catalog` are
leaves and know nothing of each other (`json` knows no OverRust at all, so
the language server, the debug adapter and the command line use it without
reaching each other's crates); `workshop` depends on `catalog`, and on `syntax` only for
spans and diagnostics; `compiler` ties them together. The language server, decompiler and
simulator reuse the lower crates without the CLI. The VS Code extension
(`editors/vscode`) is a thin client of `overrust lsp`.

## Decisions

### D1. No external dependencies (so far)
The binary stays small (about 4 MB with everything in v0.7.0), builds fast, and has no supply-chain
surface. The few things we would take from crates (a fast hasher, colours,
arg parsing) are small to write. Revisit only for something hard, such as
a fuzzing harness that needs `cargo-fuzz`. The LSP transport turned out
not to be hard (D24). The VS Code extension is JavaScript and uses
Microsoft's `vscode-languageclient`, as every VS Code extension does; it is
not part of the binary.

### D2. Catalog as data, parsed at startup
The Workshop's ~500 functions and their signatures live in
`catalog/*.def`, a small line-based format ([catalog/FORMAT.md](../catalog/FORMAT.md)).
They are embedded with `include_str!` and parsed once into a `OnceLock`
(well under 1 ms). A data file is easier to review and update after game
patches than generated Rust, and the same data drives the type checker,
argument defaults, the emitter and (later) the decompiler and editor
completions. Declarations are leaked to `&'static` because the catalog lives
for the process.

### D3. Spans in one global offset space
Each file gets a base offset in the `SourceMap`, so a `Span` is two `u32`s
with no file id. AST nodes stay small and span arithmetic is trivial.
`Span::DUMMY` (`u32::MAX`) marks whole-program diagnostics.

### D4. Arena AST, hash-consed IR
The AST is an `ExprId` arena. The Workshop IR is **hash-consed**: building
the same expression twice yields the same `ExprId`. Equality checks are then
O(1), memoised folding is free, and common-subexpression detection (a future
optimisation) is a lookup.

### D5. Lower directly to Workshop IR
There is no separate high-level IR. The Workshop is a small, structured
target (rules of actions with `If/While/For` blocks), and the
lowerer already does the interesting work: typing, inlining, string
splitting and context resolution. A middle IR would add code without
enabling anything we need yet. Revisit if we add data-flow optimisations
that need a CFG.

### D6. Types are checked, not inferred globally
Each expression's type is computed bottom-up with an optional expected
type passed down. That expected type resolves bare enum variants, empty
arrays and numeric literal types. This gives good error messages cheaply
and keeps lowering single-pass. `Any` is the escape hatch.

### D7. Functions are inlined; subroutines are explicit
The Workshop's subroutines take no parameters and share the caller's Event
Player. Lowering arbitrary functions to subroutines would need
argument-passing variables and a calling convention that costs elements and
server time. Plain `fn`s are therefore inlined (the Workshop's natural
model), and `#[subroutine]` is an explicit opt-in when code size matters
more than speed.

### D8. Local allocation exploits wait-atomicity
The Workshop executes a rule's actions without interleaving until a `Wait`
(or similar). So a local whose live range contains no yield point can share
its slot with such locals in *every other rule*. Live ranges are
`[definition, last use)` in statement order, extended to the end of any
enclosing loop that a local outlives, because the next iteration reads it
again. Ranges are coloured per rule, the ephemeral pool takes the maximum
over rules, and persistent locals get exclusive slots. A 1,500-rule
benchmark uses 2 pooled slots in total.
This rests on one assumption, verified in game (check A1, 2026-11-28): no
action other than wait-like ones runs another rule's actions synchronously.
`Damage`, `Heal` and `Kill` fire their events only after the rule waits,
and neither a condition change nor `Start Rule` interrupts the rule.

### D9. Emit what the game exports
The emitter writes the infix form the game itself exports (`Global.x += 1`,
`a[i]`, `c ? a : b`), with conditions as `x == True` when not comparisons.
Output then diffs cleanly against in-game exports, and the decompiler can
reuse the same grammar. `--verbose-syntax` gives the function-call form.

### D10. Correctness over cleverness in folding
Folding declines whenever the game's result is not certain. A numeric
fold happens only if the literals are exact in 32-bit floats and the result
is the same in 32- and 64-bit arithmetic, so the outcome does not depend on
the game's number precision. Division and modulo by zero, out-of-range
indexing, `First Of` and named vectors fold because their behaviour was
observed in game (checks A3 to A6). Modulo folds with truncation, as
measured (I1), but not with a negative divisor. Mixed-type comparisons and
`-0` are never folded, and expressions
containing `random*` values are never treated as equal. Every rule has a
unit test.

### D11. Diagnostics are data
Diagnostics are structs with stable codes, a primary span and label,
secondary spans, notes and help. Rendering is separate, so the same data
serves the CLI, golden tests and a future LSP. The parser recovers at
statement and item boundaries, caps nesting at 256 levels (operator and
postfix chains included) and stops reporting after 50 syntax errors per file.

### D12. Unverified optimisations are opt-in
Every optimisation that depends on game behaviour not yet observed in game
sits behind a named flag (`--experimental <name>`, list with
`--experimental help`). Each flag maps to one check in the verification
mode (`verify/`), whose `A` ids are the flags' ids. A flag becomes a default
only after its check passes in game. All eight (A1 to A8) passed on
2026-11-28 and became defaults. The flags now listed (`outline`,
`condition-order`, `long-strings`, `f32-fold`) waited on checks A10's
server cost, S12, A15 and A16. A15 passed and `long-strings` is a
default pass since Phase II; A16 failed, so `f32-fold` stays a flag.

### D13. Re-evaluated arguments pin their locals
Some actions keep reading their arguments after they ran: HUD and in-world
text, effects, beams, `chase_*`, `start_*`, anything with a `reevaluation`
parameter. A local passed to them (directly or inside an expression) is
pinned: it gets a slot no other local in the rule uses and is never pooled,
so the display keeps showing that local's value. This costs variables only
in rules that display locals.

### D14. `element_count!()` is filled in after counting
The macro lowers to a placeholder that costs exactly as much as a number
literal, so substituting the final count afterwards does not change the
count. The verification mode uses it to compare OverRust's prediction with
the game's counter.

### D15. One printer, checked by reparsing
`syntax/print.rs` turns an AST into OverRust text through a small
Wadler-style layout engine (`syntax/doc.rs`, width 100). The formatter,
the decompiler and `migrate`, all use it. The lexer
records every comment's span; the printer places comments between
statements, items and match arms, and after them on the same line. A
construct with a comment anywhere else (inside an expression, between `}`
and `else`) is written as it was, re-indented, rather than risk moving
the comment. Parentheses the source wrote are `Paren` nodes and stay;
the printer adds the ones a generated tree needs. `canonical()` prints a
tree in one fixed spelling, so equal output means equal shape: the
formatter compares the canonical print of its input and of its reparsed
output, and the comment lists, and returns an error instead of output if
either differs. A printer bug therefore cannot change a file.

### D16. The Workshop parser produces the compiler's IR
`workshop/parse.rs` reads Workshop text into the same `Program` the
compiler builds. It uses the same hash-consing `Builder`, so the counter,
emitter, simulator and decompiler work on pasted code unchanged. Function and infix forms become the same nodes:
`Global Variable(x)` is `Global.x`, and `Set Global Variable(x, v)` is
`Global.x = v`. Workshop names contain spaces, `-`, `.` and `: `, so the
lexer yields single words. The parser joins neighbours while the result is
still a prefix of a catalog name, and backs up to the longest complete
one. Lone words are variable names. The emitter and parser are tested as
a pair: emit, parse, emit must give the same text and the same count.

### D18. A simulator judges the optimiser
`workshop/sim` interprets the IR. Rule bodies are flattened into the
Workshop's own action list, so `Skip` and the jumps of `If`, `While`,
`For`, `Break` and `Continue` behave as in the game. Threads (one per rule
instance or started subroutine) carry a stack of call frames and suspend at
waits; each tick checks conditions, starts, aborts and restarts rules, and
resumes due threads. Actions that act on the game are recorded with their
evaluated arguments: that record is the program's behaviour.

Values the simulator does not model come from an oracle: a hash of the
value, its arguments, the event player and the tick, shaped by its return
type. Equivalent computations see equal values; moving a read across a
wait changes it. The hash rounds numbers, so floating-point reassociation
by the folder does not change oracle results. The string functions
(`String Slice`, `Char In String`, `Index Of String Char`, `String
Split`, `String Replace`) are computed when their texts are known, since
programs branch on them; only the rest falls back to the oracle.

Two runs compare equal when nothing in the game could tell them apart:
numbers and booleans by value, `Null` and 0 as a Number argument or a
final variable, a single player and a list of that one player as a
Players argument, and the colour of a hidden outline is not compared.
When both runs hit the action limit in the same tick, only the ticks
before it are compared, since what each run does in that tick depends on
how many actions it spends, not on what it means.

The optimiser sees untyped IR, so a rewrite that holds only for Bools
(`!!x` to `x`, `True && x` to `x`, `!x` as `x == False`) needs proof that
its operand is one. A value whose return type is Bool is; so is an
operand the OverRust type checker found to be exactly `Bool`, which
lowering records in `Program::bools`. Workshop and OverPy input leave
that list empty, so their `!!5` stays `!!5` (True, not 5).

Lowering is shared by every mode, so differential testing cannot judge
it. Two things can: the folder is checked against the simulator's
evaluation of random expressions, and `tests/behaviour` programs check
their own results against hand-computed values. Planted bugs in the
folder and in lowering are caught by these tests (checked when they were
written).

The simulator also counts work: actions executed and values evaluated,
overall and in the busiest tick. The simulator evaluates conditions
every tick, but counts a condition's work only when what it reads
changes: the game re-checks a condition when a variable it reads changes
(A18, A19, measured 2026-12-01), and stops at the first false condition
(S12). This is the measurement execution-cost-aware optimisations are
judged by; its prices are not yet fitted (Phase II S7, load sitting 2).

### D19. Outlining is priced in elements and in calls
Outlining saves elements and adds a `Call Subroutine` to every run of the
moved code. Before outlining, the compiler profiles the finished program
in the simulator (`sim::profile`: runs per entry of each rule's action
list) and turns the counts into a weight tree that mirrors the
statements. Outlining edits the tree in step with the code: a call runs as
often as the occurrence it replaces was entered, and the new subroutine's
statements as often as at all call sites together, so one profile serves
every step. A candidate's score is the elements it saves minus its calls
per second times a price (`ELEMENTS_PER_CALL_PER_SECOND`). The profile
comes from a model world, so it ranks code as hot or cold rather than
predicting exact rates; the price awaits calibration in game.

### D20. Three measures, one exchange rate
Elements (the editor's limit), simulated work (actions and values per
second in the simulator) and server load (the game's own `Server Load`)
are reported separately (`overrust cost`) and never folded into one
number for display. A decision that trades one for another needs an
exchange rate, and the goal (`--goal`) supplies it: elements per
simulated action per second, with a value evaluation worth 0.25 actions.
Both numbers are estimates until `verify/runtime/` measures server load;
the goals then become calibrated rather than chosen. Optimisations that
improve both measures run under every goal.

### D21. Moves are checked by an effect model, priced by a profile
Substitution and hoisting move evaluations in time. Each move is allowed
by a small, conservative effect model (assignments touch only their
variable; waits and calls are barriers; any action other than an
assignment, a flow action or a message may change the world) and priced
by the simulator's profile. Hoisting runs on the final IR, after
allocation, so it also improves decompiled and imported code, and its
temporaries are shared by every rule because no hoisted range contains a
wait (check A1). Profiling costs time, so it runs only when a decision
depends on it. Reproducibility: for a program whose hoisting is profile-driven (a stake over 1% of its elements, or a hot loop), the default goal's output depends on the simulator's version, so any simulator change can change its compiled output (behaviour-preserving, as `compare` shows).

### D22. The simulator is checked against the game, not the compiler
Differential tests compare the compiler with itself through the
simulator; a belief both share passes them. Two defences: the simulator
models the world wherever actions change what values read (so moving a
world read across a world change shows), and `verify/observed.txt`
records what the game itself showed for the verification mode, which the
simulator must reproduce (`tests/conformance.rs`). Every new in-game
measurement is added there.

### D23. Decisions must pay in every scenario
How often a rule runs depends on the game, and the simulator's single
default world was a single guess. Profile-guided decisions now profile
the program in several scenarios (few or many players, quiet or heavy
combat) and take the envelope: costs at the most any scenario shows,
savings at the least. That is a bound, not an average, so it can reject a
move that would pay on average; when execution frequency is uncertain,
the conservative answer is to keep the code as written. Condition
ordering, which changes no elements, uses each scenario's exact cost and
changes an order only when no scenario gets worse. The scenarios are
named and selectable, so a mode with a known typical game can say so.

### D24. The editor asks the compiler
The language server has no resolver or checker of its own. Diagnostics
come from a full `compile()`, so the editor shows exactly what `overrust
check` shows. Hover, definition, references, highlights and rename read
a **semantic index** that lowering records as it resolves names
(`compiler/src/index.rs`): each name's span, its declaration, its kind,
and the type or signature the checker found. A second resolver would
drift from the compiler; this one cannot. `analyze()` lowers even a tree
with syntax errors (dropping its checking diagnostics, which would be
spurious), so navigation keeps working while a line is half typed; the
fuzzer runs it on every mutated program and checks the index stays in
the source. Inlined functions are lowered only where they are called, so
`analyze()` also lowers each one once on its own, keeping only what it
adds to the index: otherwise the names in a function nothing calls yet
would be missing, and a rename would leave them behind.

The server keeps what it computed. An analysis, and the compile for
diagnostics, are cached by program (its root file) with the hash of every
file the compiler read to make them and of the program's package list
(`lsp/src/cache.rs`); open documents are read from memory and other files
from disk, so an edit in the editor, a save from elsewhere and a checkout
all invalidate the same way, and a change recompiles its own program only.
A thread reads the client's messages while the loop serves them
(`lsp/src/session.rs`): a document change is applied at once but its
diagnostics are compiled after the typing pauses (debounce); the
whole-document requests a client repeats after each edit (semantic tokens,
hints, folding, lenses, outline) wait for a quiet moment and are answered
ContentModified when a change to their program came first; `$/cancelRequest`
answers a request that has not started without running it. Every request and
every compile for diagnostics runs under `catch_unwind` and the release profile
unwinds, so a panic is logged to the client and fails that request only.
A compile that has started is not interrupted: cancellation is of work not
yet begun.

A rename replaces the text of each recorded span, so each span must cover
exactly the name. A name read inside a format string (`"{score}"`) is
located at its own characters: the lowerer maps each decoded character
of the literal back to the bytes it was written as
(`lexer::unescape_spans`), which also places errors about braces and
placeholders on the brace or placeholder itself. `tests/name_spans.rs`
holds every program in the test corpus to this. As a second line of
defence, a rename is refused when any use is not written as the name
(`{\u{73}core}` spells `score` with an escape), and when the new name is
already an item, or a local, parameter or enum variant of an item that
holds the declaration or any of its uses (renaming a global to the name
of a local of a function that reads it would make that function read the
local).

The transport is JSON-RPC with `Content-Length` framing, hand-written in
about 900 lines with its own JSON parser (depth-limited): D1 holds.
Positions are UTF-16 unless the client offers UTF-8. A file belongs to the
program whose root declares it with `mod`, found by walking up sibling
files, so opening a module checks the whole program. Every request
re-analyses the program: 25 to 30 ms on the 16,500-line stress file, so no
cache yet (`cargo run --release -p overrust-lsp --example latency`).

### D17. The decompiler builds an AST and lets the compiler type it
`decompile.rs` turns the IR into the syntax tree and prints it with the
shared printer, so its output is formatted by construction. One Workshop
action becomes one statement, which keeps the recompiled count no higher
than the input's. The Workshop is untyped and OverRust is not, so a
program can read back with type errors (OSTW passes `Empty Array` where a
number is expected). The decompiler does not reimplement type checking:
it gives each expression a private span, runs the compiler's own lowering,
wraps every expression an error points at in `as Any`, and repeats (at
most 16 rounds). Names that clash with keywords, catalog functions or
enum names get a `_` suffix.

### D25. OverPy is a second front end to the same IR
`compiler/src/overpy/` reads OverPy (lexer with indentation, a token
preprocessor for `#!include` and `#!define`, a parser, lowering) and
produces the Workshop IR the OverRust lowering produces. From there an
OverPy project takes the same path: optimiser, emitter, simulator,
profiler. Migration is the decompiler applied to that IR, so it needs no
OverPy-to-OverRust translator of its own and keeps exactly what the
program does; macros and defines appear expanded. The front end is
written from OverPy's documentation and from the output OverPy writes
for probe programs (`bench/opy_eval.js`), never from its source. Its
correctness is measured, not assumed: `bench/opy_diff.py` compiles a
corpus of public OverPy programs with OverPy and with OverRust, and
compiles the migrated source, and `overrust compare` runs each against
OverPy's build in the simulator.

## Testing

* Unit tests next to the code: lexer, parser, folding, colouring,
  rendering, catalog integrity.
* `catalog` tests check that every catalog default parses and that every
  function the compiler relies on exists.
* **Golden tests** (`crates/overrust-compiler/tests/cases`): each `.ovr`
  compiles to the adjacent `.ow`; each `.err.ovr` produces the diagnostics
  in `.err.txt`. `BLESS=1 cargo test` updates expectations, so review the
  diff.
* **Robustness** (`tests/robustness.rs`): a deterministic mutation fuzzer
  over the golden corpus (3,000 iterations by default; set `FUZZ_ITERS`),
  plus pathological inputs (deep nesting, 20,000-term chains, unterminated
  literals). It has already found a parser hang and a stack overflow.
  Every input that parses is also formatted: the formatter must not fail
  its own check, and the formatted program must compile to the same text.
* The fuzzer also parses each compiled output back (it must round-trip
  exactly) and feeds mutated Workshop text to the parser.
* **Against a model of Rust** (`tests/differential.rs`): random programs
  are run by an interpreter with Rust's evaluation order and value
  semantics, and the simulator must agree in every optimisation mode
  (16 programs by default; set `DIFFERENTIAL_PROGRAMS`, or
  `DIFFERENTIAL_SEED` to print and run one).
* **Workshop round trip** (`tests/workshop_roundtrip.rs`): every `.ovr` file
  in the repository, compiled with default, portable, function-form,
  experimental and unoptimised settings, parses back to identical text
  with an identical element count.
* **Decompile round trip** (`tests/decompile_roundtrip.rs`): every `.ovr`
  file, compiled unoptimised, decompiles to a program that compiles to
  the same text (variables matched by slot); optimised, experimental and
  portable output must not grow. The fuzzer decompiles and recompiles
  every program it compiles.
* **Simulation** (`tests/simulate.rs`): every repository program, compiled
  with each optimisation setting, behaves like its unoptimised build for
  ten simulated seconds (same game actions at the same ticks, same final
  declared variables); so does its decompiled form. The programs in
  `tests/behaviour` must report `DONE ok` in every mode.
* **Folding semantics** (`tests/fold_semantics.rs`): random expressions
  evaluate to the same value before and after constant folding.
* **Differential tests run in three worlds** (two, four and twelve
  players): behaviour that differs only with many or few players shows.
* **Language server** (`overrust-lsp/tests/protocol.rs`): the server is
  driven through its real transport: diagnostics and quick fixes, hover,
  definition, references, rename, completion, signature help, formatting,
  symbols, multi-file programs, edits, shutdown; and every request at
  positions across every prefix of a program, which must be answered
  without an error. `overrust-lsp/tests/features.rs` covers each editor
  feature (semantic tokens, workspace symbols, hints, folding, call
  hierarchy, the lens, quick fixes), `tests/session.rs` a panic in a request
  and in a compile, stale and cancelled requests and the debounce, and
  `tests/cache.rs` when a program is analysed again.
  `editors/vscode/test/server.js` drives the release
  binary with VS Code's own JSON-RPC library, so framing and UTF-16
  columns are checked by code the server does not share;
  `test/grammar.js` tokenizes the repository's programs with the
  extension's grammar.
* **Examples** (`tests/examples.rs`): every program in `examples/`
  compiles with no diagnostic at all, is formatted, and reads back.
* **Performance baseline** (`tests/perf_baseline.rs`): elements and
  simulated work of reference programs per goal must not get worse.
* **Conformance** (`tests/conformance.rs`): the simulator runs the
  verification mode and must show what the game showed
  (`verify/observed.txt`); the server-load mode must read back and run to
  its end.
* Every goal (`size`, `speed`) is a variant of the simulation tests and of
  the fuzzer. Each new optimisation was checked by planting a bug in it
  and seeing these tests fail.
* **Formatter corpus** (`tests/format_corpus.rs`): every `.ovr` file in the
  repository formats, formats to the same text again, and compiles to
  the same output (with and without experimental flags).
